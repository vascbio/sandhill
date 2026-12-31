//! Pictures in rendered Markdown (`docs/decisions/files.md`): Markdown
//! files and notebook text cells show `https://` pictures, notebook
//! attachments, and the project's own pictures, read through the daemon as
//! previews are (so a server's project works too); none from outside the
//! project. Today's `app/src/editor/md_images.rs`.
//!
//! nsh's text view draws the pictures; this gives it their addresses. An
//! attachment is its `data:` address. A picture of the project is a number
//! in the Markdown, and what the Markdown makes gets what is known of it by
//! then: how large it is, which the daemon says before the file comes, so
//! that the text around it stays where it is; then the private copy the
//! daemon sent, or its name when there is none. In Restricted Mode nothing
//! is asked of the web, however the picture is written (Juanjose,
//! 2026-12-25): such a picture is the line that says so.
//!
//! Agents' answers fetch and draw the project's pictures with this too
//! (`agents/pictures.rs`), and follow their files: a figure drawn again, or
//! made only after the answer that names it, shows as it is now.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;
use std::time::Duration;

use nsh_base::TextViewElement;
use nsh_base::text_view::{Block, Document, Image, ImageLength, Inline, Parser};
use nsh_core::prelude::*;
use sandhill_proto::{Call, FileStat};
use serde_json::Value;

use crate::daemon::{Daemon, runtime};
use crate::md_links::Texts;
use crate::media::{self, cache::MediaFile};
use crate::workbench::{Link, Workbench};

/// At most this many pictures are drawn in one document (today's limit).
pub const MAX_IMAGES: usize = 50;

/// What stands before a project picture's number in the Markdown. nsh loads
/// nothing from such an address (it names a part of an e-mail) and shows the
/// picture's name, as is right for one that can't be had.
pub const NUMBERED: &str = "cid:";

/// Drawn until the picture comes: one clear point, as large as its room. It
/// can't be refused, as an empty address is: the Mac says so late, when the
/// picture may have come and be drawn by the same view, and then only the
/// name of that one showed, until its text was made again (2026-12-31).
const CLEAR: &str =
    "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";

/// How often the files that are followed are looked at.
const EVERY: Duration = Duration::from_secs(1);

/// What there is of a picture of the project.
enum Slot {
    /// It is being read; its size, once the daemon said it.
    Coming(Option<Size<Points>>),
    Here(MediaFile, Size<Points>),
    /// It isn't there, or is no picture.
    Failed,
}

/// When a file was changed, and its bytes; none of one that isn't there.
type Stamp = Option<(i64, u64)>;

fn stamp(stat: &FileStat) -> Stamp {
    stat.mtime_ms.map(|at| (at, stat.size))
}

/// A picture of the project, as fetched last.
struct Picture {
    slot: Slot,
    /// Its file then.
    seen: Stamp,
    /// It is being fetched.
    coming: bool,
    /// It failed, and is fetched once more though the file is the same.
    again: bool,
}

impl Picture {
    /// Whether it has to be fetched again, its file being as `now`. Of one
    /// that is gone the picture stays: it may be being written again.
    fn changed(&self, now: Stamp) -> bool {
        !self.coming && now.is_some() && now != self.seen
    }

    /// The daemon said how the file is `now` and how large its picture is.
    /// What was drawn before stays until the new one is here.
    fn told(&mut self, now: Stamp, said: Option<Size<Points>>) {
        self.seen = now;
        if let Slot::Coming(size) = &mut self.slot {
            *size = said;
        }
    }

    /// It was fetched, or couldn't be.
    fn came(&mut self, read: Option<(MediaFile, Size<Points>)>) {
        self.coming = false;
        match read {
            Some((copy, own)) => {
                self.slot = Slot::Here(copy, own);
                self.again = false;
            }
            None => {
                if matches!(self.slot, Slot::Coming(_)) {
                    self.slot = Slot::Failed;
                }
                self.again = !self.again;
                if self.again {
                    self.seen = None;
                }
            }
        }
    }
}

/// The files that a text shows now.
type Shown = Rc<RefCell<Vec<String>>>;

/// Where a picture of the project is drawn from, and its size when known;
/// none when only its name shows.
pub type Drawn = Option<(String, Option<Size<Points>>)>;

/// The project pictures fetched so far, one window's.
#[derive(Clone)]
pub struct MdImages {
    files: Rc<RefCell<HashMap<String, Picture>>>,
    /// Bumped when more is known of a picture, so that its texts show it.
    changes: Signal<u64>,
    /// The texts shown now, whose links lead to one another's headings.
    texts: Texts,
    /// The files whose changes are followed, of each text that asks for it.
    followed: Rc<RefCell<Vec<Shown>>>,
    /// They are looked at once a second.
    looking: Rc<Cell<bool>>,
}

impl Default for MdImages {
    fn default() -> Self {
        MdImages {
            files: Rc::default(),
            changes: signal(0),
            texts: Texts::default(),
            followed: Rc::default(),
            looking: Rc::default(),
        }
    }
}

/// The same window's.
impl PartialEq for MdImages {
    fn eq(&self, other: &MdImages) -> bool {
        Rc::ptr_eq(&self.files, &other.files)
    }
}

impl MdImages {
    /// `view` showing the Markdown `source` gives, of a document in
    /// `folder`, with a notebook cell's `attachments`. `place` is the
    /// cell's, 0 for a file.
    pub fn show(
        &self,
        wb: &Workbench,
        view: TextViewElement,
        place: usize,
        folder: String,
        attachments: Option<Value>,
        source: impl Fn() -> String + 'static,
    ) -> TextViewElement {
        let here = wb.clone();
        let written = computed(move || {
            let project = here.project_path().unwrap_or_default();
            addressed(&source(), &folder, &project, attachments.as_ref())
        });
        let (this, here) = (self.clone(), wb.clone());
        let drawn = computed(move || written.with(|(_, files)| this.drawn_now(&here, files)));
        let restricted = wb.restricted_signal();
        // nsh reads the Markdown itself, unless there is something to put in.
        let plain = move || !restricted.get() && drawn.with(Vec::is_empty);
        let markdown =
            move || plain().then(|| written.with(|(text, _)| SharedString::from(text.clone())));
        let shown =
            move || written.with(|(text, _)| drawn.with(|d| made(text, d, restricted.get())));
        let document = move || (!plain()).then(shown);
        let shows = move || untracked(shown);
        let view = self.texts.linked(wb, place, view, shows);
        view.markdown(markdown).document(document)
    }

    /// How each of `files`, the project's, is drawn now (tracked); one that
    /// wasn't asked for yet is asked for.
    pub fn drawn_now(&self, wb: &Workbench, files: &[String]) -> Vec<Drawn> {
        self.ask(wb, files);
        self.changes.get();
        files.iter().map(|file| self.drawn(file)).collect()
    }

    /// Has the daemon send the `files` that weren't asked for yet.
    fn ask(&self, wb: &Workbench, files: &[String]) {
        let Some(daemon) = wb.daemon() else {
            return;
        };
        let mut new = Vec::new();
        for path in files {
            if !self.files.borrow().contains_key(path) {
                let picture = Picture {
                    slot: Slot::Coming(None),
                    seen: None,
                    coming: true,
                    again: false,
                };
                self.files.borrow_mut().insert(path.clone(), picture);
                new.push(path.clone());
            }
        }
        self.fetch(wb, daemon, new);
    }

    /// Fetches `files`: the size of each in one answer, then the files.
    fn fetch(&self, wb: &Workbench, daemon: Rc<Daemon>, files: Vec<String>) {
        if files.is_empty() {
            return;
        }
        let (this, here) = (self.clone(), wb.clone());
        wb.task(async move {
            let (paths, pixels) = (files.clone(), true);
            let stats = daemon.call::<Vec<FileStat>>(Call::StatFiles { paths, pixels });
            let stats = stats.await.unwrap_or_default();
            for path in files {
                let stat = stats.iter().find(|stat| stat.path == path);
                let said = stat.and_then(|stat| stat.pixels);
                let said = said.map(|[w, h]| size(px(w as f32), px(h as f32)));
                this.with(&path, |picture| picture.told(stat.and_then(stamp), said));
                here.task(this.clone().read(daemon.clone(), path, said));
            }
            this.changes.update(|n| *n += 1);
        });
    }

    /// Draws each of `files` anew once it is made or changed, for as long as
    /// the text that shows them is there.
    pub fn follow(&self, wb: &Workbench, files: impl Fn() -> Vec<String> + 'static) {
        let shown = Shown::default();
        self.followed.borrow_mut().push(shown.clone());
        let (this, here, mine) = (self.clone(), wb.clone(), shown.clone());
        effect(move || {
            let files = files();
            let any = !files.is_empty();
            *mine.borrow_mut() = files;
            if any && !this.looking.replace(true) {
                here.task(this.clone().look(here.clone()));
            }
        });
        let followed = self.followed.clone();
        cleanup(move || {
            let mut followed = followed.borrow_mut();
            followed.retain(|other| !Rc::ptr_eq(other, &shown));
        });
    }

    /// Looks at the files that are followed, once a second while there are
    /// any.
    async fn look(self, wb: Workbench) {
        loop {
            let files: BTreeSet<String> = (self.followed.borrow().iter())
                .flat_map(|shown| shown.borrow().clone())
                .collect();
            if files.is_empty() {
                break;
            }
            let ready = wb.link.get_untracked() == Link::Ready;
            if let Some(daemon) = wb.daemon().filter(|_| ready) {
                let (paths, pixels) = (files.into_iter().collect(), false);
                let stats = daemon.call::<Vec<FileStat>>(Call::StatFiles { paths, pixels });
                let mut changed = Vec::new();
                for stat in stats.await.unwrap_or_default() {
                    self.with(&stat.path, |picture| {
                        if picture.changed(stamp(&stat)) {
                            picture.coming = true;
                            changed.push(stat.path.clone());
                        }
                    });
                }
                self.fetch(&wb, daemon, changed);
            }
            let _ = runtime()
                .spawn(async { tokio::time::sleep(EVERY).await })
                .await;
        }
        self.looking.set(false);
    }

    /// Fetches the file `path`, whose picture is as large as `said`, or as
    /// the copy says.
    async fn read(self, daemon: Rc<Daemon>, path: String, said: Option<Size<Points>>) {
        let read = async {
            let copy = media::load(&daemon, path.clone()).await?;
            if let Some(said) = said {
                return Ok((copy, said));
            }
            let own = image_size(copy.path().display().to_string()).await;
            let own = own.map_err(anyhow::Error::msg)?;
            let own = size(px(own.width.0 as f32), px(own.height.0 as f32));
            anyhow::Ok((copy, own))
        };
        let read = read.await;
        if let Err(err) = &read {
            tracing::info!("markdown picture {path}: {err:#}");
        }
        self.with(&path, |picture| picture.came(read.ok()));
        self.changes.update(|n| *n += 1);
    }

    fn with(&self, path: &str, change: impl FnOnce(&mut Picture)) {
        if let Some(picture) = self.files.borrow_mut().get_mut(path) {
            change(picture);
        }
    }

    fn drawn(&self, path: &str) -> Drawn {
        match &self.files.borrow().get(path)?.slot {
            Slot::Coming(size) => Some((CLEAR.to_string(), *size)),
            Slot::Here(copy, size) => Some((copy.path().display().to_string(), Some(*size))),
            Slot::Failed => None,
        }
    }
}

/// `markdown` with its pictures' addresses resolved for a document in
/// `folder` (absolute) of `project`, with a notebook cell's `attachments`,
/// and the project's files among them, each at its number.
fn addressed(
    markdown: &str,
    folder: &str,
    project: &str,
    attachments: Option<&Value>,
) -> (String, Vec<String>) {
    let (mut count, mut files) = (0, Vec::new());
    let markdown = rewrite_images(markdown, |url| {
        count += 1;
        if count > MAX_IMAGES {
            return Err("Too many images (limit 50)");
        }
        if url.starts_with("https://") || url.starts_with("data:") {
            return Ok(url.to_string());
        }
        if let Some(name) = url.strip_prefix("attachment:") {
            return attachment(attachments.unwrap_or(&Value::Null), name);
        }
        files.push(project_path(url, folder, project).map_err(Refused::words)?);
        Ok(format!("{NUMBERED}{}", files.len() - 1))
    });
    (markdown, files)
}

/// What `markdown` makes: its numbered pictures as they are `drawn`, and,
/// when `restricted`, words in place of each other picture that isn't on
/// this Mac or written in its address.
fn made(markdown: &str, drawn: &[Drawn], restricted: bool) -> Document {
    let mut document = Parser::new().markdown(markdown);
    put(&mut document, drawn);
    let ours = |image: &Image| number(image).is_some_and(|n| n < drawn.len());
    each_text(&mut document, &mut |text| {
        for inline in text.iter_mut().filter(|_| restricted) {
            if let Inline::Image(image) = inline
                && !ours(image)
                && !stays(&image.src)
            {
                let alt = match image.alt.as_str() {
                    "" => "Image",
                    alt => alt,
                };
                let why = crate::window::restricted_text("load pictures from the web");
                let words = vec![Inline::text(format!("{alt} ({why})"))];
                *inline = Inline::Emphasis { content: words };
            }
        }
    });
    document
}

/// Puts the numbered pictures of `document` as they are `drawn`. One that
/// can't be had keeps its number, of which nsh shows the name.
pub fn put(document: &mut Document, drawn: &[Drawn]) {
    each_text(document, &mut |text| {
        for inline in text {
            if let Inline::Image(image) = inline
                && let Some(Some((src, size))) = number(image).and_then(|n| drawn.get(n))
            {
                draw(image, src, *size);
            }
        }
    });
}

/// Has `change` go over every text of `document` but its code: each
/// paragraph, heading, cell and so on, then what is bold, a link or the
/// like in it.
pub fn each_text(document: &mut Document, change: &mut dyn FnMut(&mut Vec<Inline>)) {
    fn text(content: &mut Vec<Inline>, change: &mut dyn FnMut(&mut Vec<Inline>)) {
        change(content);
        for inline in content {
            match inline {
                Inline::Strong { content }
                | Inline::Emphasis { content }
                | Inline::Strikethrough { content }
                | Inline::Underline { content }
                | Inline::Highlight { content, .. }
                | Inline::TextStyle { content, .. }
                | Inline::Superscript { content }
                | Inline::Subscript { content }
                | Inline::Small { content }
                | Inline::Link { content, .. } => text(content, change),
                Inline::Custom(node) => {
                    blocks(&mut node.children, change);
                    text(&mut node.content, change);
                }
                _ => {}
            }
        }
    }
    fn blocks(these: &mut [Block], change: &mut dyn FnMut(&mut Vec<Inline>)) {
        for block in these {
            match block {
                Block::Paragraph { content, .. } | Block::Heading { content, .. } => {
                    text(content, change);
                }
                Block::Blockquote { children, .. } => blocks(children, change),
                Block::List { items, .. } => {
                    for item in items {
                        blocks(&mut item.children, change);
                    }
                }
                Block::Table(table) => {
                    for cell in table.head.iter_mut().chain(table.rows.iter_mut().flatten()) {
                        text(&mut cell.content, change);
                    }
                }
                Block::Details {
                    summary, children, ..
                } => {
                    text(summary, change);
                    blocks(children, change);
                }
                Block::Custom(node) => {
                    blocks(&mut node.children, change);
                    text(&mut node.content, change);
                }
                _ => {}
            }
        }
    }
    blocks(&mut document.blocks, change);
    for note in &mut document.footnotes {
        blocks(&mut note.children, change);
    }
}

/// Which of the project's pictures `image` is, by its address in the
/// Markdown.
fn number(image: &Image) -> Option<usize> {
    image.src.strip_prefix(NUMBERED)?.parse().ok()
}

/// `image` drawn from `src`, `size` points large; a side its own `<img>`
/// says stays, and the other follows it.
fn draw(image: &mut Image, src: &str, size: Option<Size<Points>>) {
    image.src = src.to_string();
    let Some(size) = size.filter(|s| s.width.0 > 0.0 && s.height.0 > 0.0) else {
        return;
    };
    let (width, height) = (size.width.0, size.height.0);
    let points = |side: f32| Some(ImageLength::Points(px(side)));
    match (image.width, image.height) {
        (None, None) => {
            (image.width, image.height) = (points(width), points(height));
        }
        (Some(ImageLength::Points(asked)), None) => {
            image.height = points(asked.0 * height / width);
        }
        (None, Some(ImageLength::Points(asked))) => {
            image.width = points(asked.0 * width / height);
        }
        _ => {}
    }
}

/// Whether a picture at `src` is had without asking anyone: a path, or
/// written in the address itself.
fn stays(src: &str) -> bool {
    let src = src.trim_start();
    match src.split_once(':') {
        Some((scheme, _)) if !scheme.contains('/') => scheme.eq_ignore_ascii_case("data"),
        _ => !src.starts_with("//"),
    }
}

/// `markdown` with each picture's (`![alt](url "title")`) address replaced
/// by `resolve`'s answer; a refused one becomes its alt text and why. Code
/// blocks are left alone.
fn rewrite_images(
    markdown: &str,
    mut resolve: impl FnMut(&str) -> Result<String, &'static str>,
) -> String {
    let mut out = String::with_capacity(markdown.len());
    let mut fenced = false;
    for line in markdown.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fenced = !fenced;
            out.push_str(line);
            continue;
        }
        if fenced || !line.contains("![") {
            out.push_str(line);
            continue;
        }
        let mut rest = line;
        while let Some(start) = rest.find("![") {
            out.push_str(&rest[..start]);
            let after = &rest[start + 2..];
            let Some((alt, tail)) = image_parts(after) else {
                out.push_str("![");
                rest = after;
                continue;
            };
            let (url, title, used) = tail;
            match resolve(url) {
                Ok(address) => {
                    out.push_str("![");
                    out.push_str(alt);
                    out.push_str("](<");
                    out.push_str(&address);
                    out.push('>');
                    if let Some(title) = title {
                        out.push(' ');
                        out.push_str(title);
                    }
                    out.push(')');
                }
                Err(reason) => {
                    out.push('*');
                    out.push_str(if alt.is_empty() { "Image" } else { alt });
                    out.push_str(" (");
                    out.push_str(reason);
                    out.push_str(")*");
                }
            }
            rest = &after[used..];
        }
        out.push_str(rest);
    }
    out
}

/// After a picture's `![`: its alt text, then its address, its title (with
/// its quotes) and how many bytes the whole took after `![`.
#[allow(clippy::type_complexity)]
fn image_parts(after: &str) -> Option<(&str, (&str, Option<&str>, usize))> {
    let close = after.find("](")?;
    let alt = &after[..close];
    if alt.contains('\n') {
        return None;
    }
    let inside_start = close + 2;
    let inside = &after[inside_start..];
    let end = inside.find(')')?;
    let body = inside[..end].trim();
    let (url, title) = if let Some(stripped) = body.strip_prefix('<') {
        let gt = stripped.find('>')?;
        let title = stripped[gt + 1..].trim();
        (&stripped[..gt], (!title.is_empty()).then_some(title))
    } else {
        match body.split_once(char::is_whitespace) {
            Some((url, title)) => (url, Some(title.trim())),
            None => (body, None),
        }
    };
    Some((alt, (url, title, inside_start + end + 1)))
}

/// A notebook attachment (`attachment:name`) as a `data:` address.
fn attachment(attachments: &Value, name: &str) -> Result<String, &'static str> {
    let name = percent_decode(name).map_err(|_| "Not found")?;
    let bundle = attachments
        .get(&name)
        .and_then(Value::as_object)
        .ok_or("Not found")?;
    for mime in [
        "image/png",
        "image/jpeg",
        "image/svg+xml",
        "image/gif",
        "image/webp",
        "image/bmp",
        "image/tiff",
        "image/x-icon",
        "image/vnd.microsoft.icon",
    ] {
        if let Some(value) = bundle.get(mime) {
            let data: String = match value {
                Value::String(s) => s.clone(),
                Value::Array(parts) => parts.iter().filter_map(Value::as_str).collect(),
                _ => continue,
            };
            let data: String = data.split_whitespace().collect();
            return Ok(format!("data:{mime};base64,{data}"));
        }
    }
    Err("Not an image")
}

/// Why a picture's address leads to no file of the project.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refused {
    /// It has a scheme of its own, or starts at the home folder.
    Address,
    /// It is written wrong, or is no path.
    Path,
    Outside,
}

impl Refused {
    fn words(self) -> &'static str {
        match self {
            Refused::Address => "Only HTTPS or project images are allowed",
            Refused::Path => "Invalid image path",
            Refused::Outside => "Outside the project",
        }
    }
}

/// A picture's address as a path inside `project`, from a document in
/// `folder` (today's `project_path`): relative or project-absolute, never
/// outside the project, never another scheme.
pub fn project_path(url: &str, folder: &str, project: &str) -> Result<String, Refused> {
    fn absolute(path: &str) -> Option<Vec<&str>> {
        if !path.starts_with('/') {
            return None;
        }
        let mut parts = Vec::new();
        for part in path.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop()?;
                }
                _ => parts.push(part),
            }
        }
        Some(parts)
    }
    if url.starts_with("//") || url.starts_with('~') || url.contains(':') {
        return Err(Refused::Address);
    }
    let url = url.split(['?', '#']).next().unwrap_or_default();
    let path = percent_decode(url).map_err(|_| Refused::Path)?;
    if path.is_empty() || path.contains(['\0', '\\']) {
        return Err(Refused::Path);
    }
    let root = absolute(project).ok_or(Refused::Outside)?;
    let mut parts = if path.starts_with('/') {
        Vec::new()
    } else {
        absolute(folder).ok_or(Refused::Outside)?
    };
    if !path.starts_with('/') && !parts.starts_with(&root) {
        return Err(Refused::Outside);
    }
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.len() <= root.len() {
                    return Err(Refused::Outside);
                }
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    if !parts.starts_with(&root) || parts.len() <= root.len() {
        return Err(Refused::Outside);
    }
    Ok(format!("/{}", parts.join("/")))
}

fn percent_decode(text: &str) -> Result<String, ()> {
    if !sandhill_daemon::url::valid_escapes(text) {
        return Err(());
    }
    percent_encoding::percent_decode_str(text)
        .decode_utf8()
        .map(|text| text.into_owned())
        .map_err(|_| ())
}

#[cfg(test)]
mod tests {
    use nsh_base::text_view::Parser;
    use proptest::prelude::*;
    use serde_json::{Value, json};

    use nsh_core::prelude::*;

    use super::{
        CLEAR, MediaFile, Picture, Slot, addressed, attachment, made, percent_decode, project_path,
        rewrite_images, stays,
    };

    #[test]
    fn a_followed_picture_is_fetched_as_its_file_changes() {
        let own = size(px(30.0), px(20.0));
        let copy = || Some((MediaFile::create().unwrap().0, own));
        let (first, second) = (Some((1, 10)), Some((2, 12)));
        let mut picture = Picture {
            slot: Slot::Coming(None),
            seen: None,
            coming: true,
            again: false,
        };
        assert!(!picture.changed(first), "it is being fetched");
        // Named before it is made.
        picture.told(None, None);
        picture.came(None);
        assert!(matches!(picture.slot, Slot::Failed));
        assert!(!picture.changed(None));
        assert!(picture.changed(first), "it was made");
        picture.coming = true;
        picture.told(first, Some(own));
        assert!(matches!(picture.slot, Slot::Failed), "its name until then");
        picture.came(copy());
        assert!(matches!(picture.slot, Slot::Here(..)));
        assert!(!picture.changed(first));
        // Gone, the picture stays; drawn again, it is fetched.
        assert!(!picture.changed(None));
        assert!(picture.changed(second));
        // It can't be read: the old one stays, and one more try is made.
        for again in [true, false] {
            picture.coming = true;
            picture.told(second, None);
            picture.came(None);
            assert!(matches!(picture.slot, Slot::Here(..)));
            assert_eq!(picture.changed(second), again);
        }
    }

    #[test]
    fn percent_encoding_markdown_images() {
        assert_eq!(percent_decode("é+%2b%C3%A4").as_deref(), Ok("é++ä"));
        for bad in ["%", "%2", "%ZZ", "%+A", "%aé", "%FF"] {
            assert_eq!(percent_decode(bad), Err(()), "{bad}");
        }
    }

    #[test]
    fn resolves_project_paths_and_refuses_the_rest() {
        let p = "/home/me/proj";
        assert_eq!(
            project_path("img/a.png", "/home/me/proj/docs", p).unwrap(),
            "/home/me/proj/docs/img/a.png"
        );
        assert_eq!(
            project_path("../fig%201.png", "/home/me/proj/docs", p).unwrap(),
            "/home/me/proj/fig 1.png"
        );
        assert_eq!(
            project_path("/home/me/proj/x.png", "/home/me/proj", p).unwrap(),
            "/home/me/proj/x.png"
        );
        assert!(project_path("/etc/hosts", "/home/me/proj", p).is_err());
        assert!(project_path("../../x.png", "/home/me/proj/docs", p).is_err());
        assert!(project_path("file:///etc/hosts", "/home/me/proj", p).is_err());
        assert!(project_path("http://x/y.png", "/home/me/proj", p).is_err());
    }

    #[test]
    fn rewrites_pictures_outside_code_only() {
        let md = "A ![pic](img/a.png \"T\") and ![](https://x/y.png)\n```\n![code](z.png)\n```\n![bad](/etc/hosts)\n";
        let out = rewrite_images(md, |url| match url {
            "img/a.png" => Ok("/tmp/copy.png".into()),
            "/etc/hosts" => Err("Outside the project"),
            other => Ok(other.into()),
        });
        assert_eq!(
            out,
            "A ![pic](</tmp/copy.png> \"T\") and ![](<https://x/y.png>)\n```\n![code](z.png)\n```\n*bad (Outside the project)*\n"
        );
    }

    #[test]
    fn a_projects_picture_has_its_room_until_it_comes_and_else_its_name() {
        let text =
            "![A](a.png) and ![B](../b.png \"T\")\n\n![C](/etc/c.png) ![D](https://x/d.png)\n";
        let (markdown, files) = addressed(text, "/p/docs", "/p", None);
        assert_eq!(files, ["/p/docs/a.png", "/p/b.png"]);
        let own = Some(size(px(300.0), px(200.0)));
        let from = |src: &str, size| Some((src.to_string(), size));
        // How A is drawn, and what its part of the text says then.
        let image = |src: &str| json!({"type": "image", "src": src, "alt": "A"});
        let mut sized = [image(CLEAR), image("/tmp/copy-1")];
        for image in &mut sized {
            image["width"] = json!(300.0);
            image["height"] = json!(200.0);
        }
        let [room, here] = sized;
        for (a, says) in [
            (from(CLEAR, None), image(CLEAR)),
            (from(CLEAR, own), room),
            (from("/tmp/copy-1", own), here),
            // nsh shows its name.
            (None, image("cid:0")),
        ] {
            for restricted in [false, true] {
                let drawn = [a.clone(), from("/tmp/copy-2", own)];
                let made = json!(made(&markdown, &drawn, restricted));
                let (first, last) = (&made["blocks"][0]["content"], &made["blocks"][1]);
                assert_eq!(first[0], says, "{a:?}");
                let b = &first[2];
                assert_eq!(
                    (&b["src"], &b["title"]),
                    (&json!("/tmp/copy-2"), &json!("T"))
                );
                let last = last.to_string();
                assert!(last.contains("C (Outside the project)"), "{last}");
                assert_eq!(last.contains("https://x/d.png"), !restricted, "{last}");
            }
        }
    }

    #[test]
    fn nothing_is_asked_of_the_web_however_a_picture_is_written() {
        let web = [
            "![A](https://x/y.png)",
            "![A](<HTTPS://x/y.png> \"T\")",
            "![A][b]\n\n[b]: https://x/y.png",
            "![b]\n\n[b]: //x/y.png",
            "Words <img src=\"http://x/y.png\" alt=\"A\" width=\"30\"> after",
            "<p align=\"center\"><img src=' https://x/y.png'></p>",
            "[![A](https://x/y.png)](https://x)",
            "- one\n  - two ![A](https://x/y.png)",
            "| a |\n|---|\n| ![A](https://x/y.png) |",
            "> quoted ![A](https://x/y.png)\n\n**![A](ftp://x/y.png)**",
            "Note[^1]\n\n[^1]: ![A](https://x/y.png)",
        ];
        for markdown in web {
            let made = json!(made(markdown, &[], true)).to_string();
            assert!(!made.contains("\"src\""), "{markdown}: {made}");
            let says = "(Restricted Mode: trust this folder to load pictures from the web.)";
            assert!(made.contains(says), "{markdown}: {made}");
        }
        // All else is as it was.
        let rest = "# QC\n\n![A](</tmp/a: b.png> \"T\") ![](data:image/png;base64,iVBORw0K)\n\n[a link](https://x/y.png) `![A](https://x/y.png)`\n\n- [x] done\n\n| a |\n|--:|\n| 1 |\n\n```r\nx\n```\n";
        assert_eq!(made(rest, &[], true), Parser::new().markdown(rest));
    }

    /// The `src` of every picture in `node`.
    fn sources(node: &Value, found: &mut Vec<String>) {
        found.extend(node["src"].as_str().map(str::to_owned));
        match node {
            Value::Object(fields) => fields.values().for_each(|node| sources(node, found)),
            Value::Array(items) => items.iter().for_each(|node| sources(node, found)),
            _ => {}
        }
    }

    proptest! {
        /// Whatever stands around them, only the pictures from the web go,
        /// and in a trusted folder nothing does.
        #[test]
        fn no_picture_is_left_to_the_web(
            parts in prop::collection::vec(prop::sample::select(vec![
                "![A](https://x/y.png)", "![](/tmp/a.png)", "![b][b]", "<img src=\"http://x/y\" alt=A>",
                "![C](cid:0)", "![D](cid:1)",
                "[b]: //x/y.png", "[^1]", "[^1]: ", "\n", "\n\n", "- ", "> ", "| a | b |\n|--|--|\n| ",
                " | ", "**", "`", "$", "```\n", "# ", "<details><summary>", "</summary>", "    ", "TP53",
            ]), 0..24),
        ) {
            let markdown = parts.concat();
            let read = Parser::new().markdown(&markdown);
            prop_assert_eq!(&made(&markdown, &[], false), &read);
            // Of the project's two pictures one has come and one can't be had.
            let drawn = [Some(("/tmp/c".to_string(), None)), None];
            let (all, made) = (json!(read), json!(made(&markdown, &drawn, true)));
            let (mut had, mut left) = (Vec::new(), Vec::new());
            sources(&all, &mut had);
            sources(&made, &mut left);
            had.retain(|src| stays(src) || src.starts_with("cid:"));
            for src in had.iter_mut().filter(|src| *src == "cid:0") {
                *src = "/tmp/c".into();
            }
            prop_assert_eq!(left, had);
            prop_assert_eq!(made["blocks"].as_array().map(Vec::len), all["blocks"].as_array().map(Vec::len));
        }
    }

    #[test]
    fn attachments_become_data_addresses() {
        let att = json!({"a b.png": {"image/png": ["iVBO", "Rw0K\n"]}});
        assert_eq!(
            attachment(&att, "a%20b.png").unwrap(),
            "data:image/png;base64,iVBORw0K"
        );
        assert!(attachment(&att, "missing.png").is_err());
    }
}
