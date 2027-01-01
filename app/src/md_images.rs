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
//! The files are followed (Juanjose, 2026-12-31): a figure drawn again, or
//! made only after the text that names it, shows as it is now. Of a document
//! only those of the pictures in view are (`editor::page_scroll`), so that a
//! notebook with dozens of figures asks for no more than are looked at. What
//! was drawn stays until all of the new picture is written, and what is read
//! stays where it is.
//!
//! Agents' answers fetch, draw and follow the project's pictures with this
//! too (`agents/pictures.rs`), and so does a picture or a PDF in a tab of its
//! own ([`MdImages::preview`]), which the Mac draws (`media/native.rs`).

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Result, ensure};
use nsh_base::TextViewElement;
use nsh_base::text_view::{Block, Document, Image, ImageLength, Inline, Parser};
use nsh_core::prelude::*;
use sandhill_daemon::pixels;
use sandhill_proto::{Call, FileStat};
use serde_json::Value;

use crate::daemon::{Daemon, runtime};
use crate::md_links::Texts;
use crate::media::{self, cache::MediaFile};
use crate::workbench::{Link, MediaState, Workbench};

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
pub const CLEAR: &str =
    "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";

/// How often the files that are followed are looked at.
const EVERY: Duration = Duration::from_secs(1);

/// A file larger than this has to be the same from one look to the next
/// before it is fetched, whatever it [`tells`]: one that is being written
/// would be copied at every look, and over a network that takes a while.
const LARGE: u64 = 4 * 1024 * 1024;

/// A file that changed this lately and can't be read may be being written:
/// R writes nothing for seconds at a time while it draws.
const LATELY: Duration = Duration::from_secs(10);

/// What there is of a picture of the project.
enum Slot {
    /// It is being read; its size, once the daemon said it.
    Coming(Option<Size<Points>>),
    /// Its copy, and its size unless this is a [`MdImages::preview`].
    Here(MediaFile, Option<Size<Points>>),
    /// It isn't there, or is no picture, and why.
    Failed(anyhow::Error),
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
    /// How its file was when it was last looked at, and since when.
    since: Option<(Stamp, Instant)>,
    /// It is being fetched.
    coming: bool,
    /// It failed, and is fetched once more though the file is the same.
    again: bool,
}

impl Picture {
    /// One that is being fetched for the first time.
    fn new() -> Self {
        Picture {
            slot: Slot::Coming(None),
            seen: None,
            since: None,
            coming: true,
            again: false,
        }
    }

    /// Whether it has to be fetched again, its file being as `now` when it is
    /// looked `at`. Of one that is gone the picture stays: it may be being
    /// written again. Unless the file `tells` by itself whether all of it is
    /// there, it has to be the same for as long as from one look to the next.
    fn changed(&mut self, now: Stamp, tells: bool, at: Instant) -> bool {
        if self.coming || now.is_none() || now == self.seen {
            return false;
        }
        let since = match self.since {
            Some((then, since)) if then == now => since,
            _ => at,
        };
        self.since = Some((now, since));
        tells || at.duration_since(since) >= EVERY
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
    fn came(&mut self, read: Result<(MediaFile, Option<Size<Points>>)>) {
        self.coming = false;
        match read {
            Ok((copy, own)) => {
                self.slot = Slot::Here(copy, own);
                self.again = false;
            }
            Err(why) => {
                if !matches!(self.slot, Slot::Here(..)) {
                    self.slot = Slot::Failed(why);
                }
                self.again = !self.again;
                if self.again {
                    self.seen = None;
                }
            }
        }
    }
}

/// What is done about a file that couldn't be read for its tab.
#[derive(Debug, PartialEq)]
enum Next {
    /// It may be being written: it is looked at again.
    Look,
    /// It is another one by now: it is read again.
    Read,
    /// The tab says why.
    Say,
}

/// What is done about a file that was as `read` when it couldn't be, was
/// `before` when it was last looked at, and is so `now`, at `clock` on this
/// Mac; it `tells` as in [`tells`]. It has been `looked` at for this long
/// since it was read: a server's clock may be another one.
fn next(read: Stamp, [before, now]: [Stamp; 2], tells: bool, looked: Duration, clock: i64) -> Next {
    match now {
        None => Next::Say,
        Some((changed, _)) if now == read => {
            let rested = clock - changed >= LATELY.as_millis() as i64;
            if rested || looked >= LATELY {
                Next::Say
            } else {
                Next::Look
            }
        }
        Some(_) if tells || now == before => Next::Read,
        Some(_) => Next::Look,
    }
}

/// Whether the file `path`, `bytes` long, tells when not all of it is
/// written: a PNG and a PDF have an end ([`whole`]), and half of an SVG can't
/// be read.
fn tells(path: &str, bytes: u64) -> bool {
    let extension = Path::new(path).extension().unwrap_or_default();
    let mut kinds = ["png", "svg", "pdf"].into_iter();
    bytes <= LARGE && kinds.any(|kind| extension.eq_ignore_ascii_case(kind))
}

/// Whether all of `file` is there, if that can be told: a PNG ends with a
/// chunk that says so, and a PDF with a line. A program that writes one in
/// place leaves half of it for a while, which is drawn as if it were all of
/// it.
fn whole(file: impl Read + Seek) -> io::Result<bool> {
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
    const PDF: &[u8] = b"%PDF-";
    let mut file = BufReader::new(file);
    let mut start = Vec::new();
    file.by_ref()
        .take(PNG.len() as u64)
        .read_to_end(&mut start)?;
    if start.starts_with(PDF) {
        // Readers look for that line in the last kilobyte: some programs
        // write a little after it.
        let end = file.seek(SeekFrom::End(0))?;
        file.seek(SeekFrom::Start(end.saturating_sub(1024)))?;
        let mut last = Vec::new();
        file.read_to_end(&mut last)?;
        return Ok(last.windows(5).any(|word| word == b"%%EOF"));
    }
    if start != PNG {
        // Not even its first bytes, or another kind of file.
        return Ok(!PNG.starts_with(&start) && !PDF.starts_with(&start));
    }
    loop {
        // Its length and its name; what it holds and its check sum follow.
        let mut chunk = Vec::new();
        file.by_ref().take(8).read_to_end(&mut chunk)?;
        let Some((length, name)) = chunk.split_first_chunk::<4>() else {
            return Ok(false);
        };
        if name == b"IEND" {
            return Ok(file.take(4).read_to_end(&mut chunk)? == 4);
        }
        if name.len() < 4 || !name.iter().all(u8::is_ascii_alphabetic) {
            return Ok(false);
        }
        file.seek_relative(i64::from(u32::from_be_bytes(*length)) + 4)?;
    }
}

/// Whether a text is made again for other words, or only because the picture
/// of a file in it came or changed: the web's pictures beside that one aren't
/// asked for again then.
#[derive(Clone)]
pub struct Words {
    /// Counts them, each time they are others.
    count: Memo<u64>,
    /// Which the text was made with last, and before that; 0 is none.
    made: Rc<Cell<[u64; 2]>>,
}

impl Words {
    /// Those of a text that is made of what `read` reads, beside its pictures.
    pub fn new(read: impl Fn() + 'static) -> Words {
        let last = Cell::new(0);
        let count = computed(move || {
            read();
            last.set(last.get() + 1);
            last.get()
        });
        Words {
            count,
            made: Rc::default(),
        }
    }

    /// The text is made, now.
    pub fn made(&self) {
        let [last, _] = self.made.get();
        self.made.set([self.count.get(), last]);
    }

    /// It was made for its words: for the first time, or for other ones.
    pub fn changed(&self) -> bool {
        let [now, before] = self.made.get();
        now != before
    }

    /// It was made again, for other words.
    pub fn others(&self) -> bool {
        self.changed() && self.made.get()[1] != 0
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
    /// They are drawn by a view that finds out by itself how large they are.
    sized: bool,
}

impl Default for MdImages {
    fn default() -> Self {
        MdImages {
            files: Rc::default(),
            changes: signal(0),
            texts: Texts::default(),
            followed: Rc::default(),
            looking: Rc::default(),
            sized: true,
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
    /// For the files of previews ([`Self::preview`]), which may be PDFs.
    pub fn of_previews() -> Self {
        MdImages {
            sized: false,
            ..MdImages::default()
        }
    }

    /// What there is now of the file `path`, for a tab of its own (tracked);
    /// it is asked for if it wasn't yet.
    pub fn preview(&self, wb: &Workbench, path: &str) -> MediaState {
        self.ask(wb, &[path.to_string()]);
        self.changes.get();
        match self.files.borrow().get(path).map(|picture| &picture.slot) {
            Some(Slot::Here(copy, _)) => MediaState::Ready(copy.path().display().to_string()),
            Some(Slot::Failed(why)) => {
                let elsewhere = crate::panes::files::external_label(wb);
                MediaState::Failed(media::why(why, elsewhere))
            }
            Some(Slot::Coming(_)) | None => MediaState::Loading,
        }
    }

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
        let words = Words::new(move || written.with(|_| _ = restricted.get()));
        let of = move |sources: &[SharedString]| {
            untracked(|| written.with(|(_, files)| drawn.with(|d| from(files, d, sources))))
        };
        let blocks = wb.page_scroll.pictures(place, words.clone(), of);
        let document = move || {
            words.made();
            (!plain()).then(shown)
        };
        let shows = move || untracked(shown);
        let view = self.texts.linked(wb, place, view, shows);
        view.image_blocks(Some(blocks))
            .markdown(markdown)
            .document(document)
    }

    /// Follows the files of the pictures in view on the open document's page,
    /// which is being made, while nothing else is in its place.
    pub fn follow_page(&self, wb: &Workbench) {
        let Some(in_view) = wb.page_scroll.in_view() else {
            return;
        };
        let here = wb.clone();
        self.follow(wb, move || match here.page_covered() {
            true => Vec::new(),
            false => in_view.get(),
        });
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
                let mut files = self.files.borrow_mut();
                files.insert(path.clone(), Picture::new());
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
                here.task(this.clone().read(daemon.clone(), path));
            }
            this.changes.update(|n| *n += 1);
        });
    }

    /// Draws each of `files` anew once it is made or changed, for as long as
    /// the text that shows them is there. One that wasn't among them until now
    /// is looked at at once: it may have changed since.
    pub fn follow(&self, wb: &Workbench, files: impl Fn() -> Vec<String> + 'static) {
        let shown = Shown::default();
        self.followed.borrow_mut().push(shown.clone());
        let (this, here, mine) = (self.clone(), wb.clone(), shown.clone());
        effect(move || {
            let files = files();
            let had = mine.replace(files.clone());
            let new: Vec<String> = (files.into_iter())
                .filter(|file| !had.contains(file))
                .collect();
            if new.is_empty() {
                return;
            }
            let (this, wb) = (this.clone(), here.clone());
            here.task(async move {
                if this.looking.replace(true) {
                    this.look_at(&wb, new).await;
                } else {
                    this.look(wb).await;
                }
            });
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
            self.look_at(&wb, files.into_iter().collect()).await;
            until_next_look().await;
        }
        self.looking.set(false);
    }

    /// Fetches those of the files `paths` that changed.
    async fn look_at(&self, wb: &Workbench, paths: Vec<String>) {
        let ready = wb.link.get_untracked() == Link::Ready;
        let Some(daemon) = wb.daemon().filter(|_| ready) else {
            return;
        };
        let stats = files_now(&daemon, paths).await;
        let (mut changed, at) = (Vec::new(), Instant::now());
        for stat in stats {
            self.with(&stat.path, |picture| {
                if picture.changed(stamp(&stat), tells(&stat.path, stat.size), at) {
                    picture.coming = true;
                    changed.push(stat.path.clone());
                }
            });
        }
        self.fetch(wb, daemon, changed);
    }

    /// Fetches the file `path`.
    async fn read(self, daemon: Rc<Daemon>, path: String) {
        let coming = |picture: &Picture| matches!(picture.slot, Slot::Coming(_));
        let first = self.files.borrow().get(&path).is_some_and(coming);
        let read = loop {
            let err = match self.copy(&daemon, &path, first).await {
                Ok(copy) => break Ok(copy),
                Err(err) => err,
            };
            tracing::info!("picture {path}: {err:#}");
            if !first || self.sized {
                break Err(err);
            }
            if let Some(why) = self.settled(&daemon, &path, err).await {
                break Err(why);
            }
        };
        self.with(&path, |picture| picture.came(read));
        self.changes.update(|n| *n += 1);
    }

    /// A copy of the file `path`, and its size. Half of one is no picture,
    /// unless it is the `first` one: then it shows until the rest is there.
    async fn copy(
        &self,
        daemon: &Daemon,
        path: &str,
        first: bool,
    ) -> Result<(MediaFile, Option<Size<Points>>)> {
        let copy = media::load(daemon, path.to_string()).await?;
        let from = copy.path().to_path_buf();
        // In a tab of its own the Mac draws it (`media/native.rs`).
        let drawn = (!self.sized).then(|| media::is_pdf(path));
        let looked = move || {
            let whole = whole(File::open(&from)?)?;
            ensure!(
                whole || first,
                media::Refused::Damaged("it isn't written to its end")
            );
            if let Some(pdf) = drawn {
                media::native::check(&from.display().to_string(), pdf)?;
            }
            Ok(pixels::of_file(File::open(&from)?))
        };
        // The copy's own size: the file may be another one than when the
        // daemon told its size.
        let own = match runtime().spawn_blocking(looked).await?? {
            Some([w, h]) => Some(size(px(w as f32), px(h as f32))),
            None if !self.sized => None,
            None => {
                let own = image_size(copy.path().display().to_string()).await;
                let own = own.map_err(anyhow::Error::msg)?;
                Some(size(px(own.width.0 as f32), px(own.height.0 as f32)))
            }
        };
        Ok((copy, own))
    }

    /// Waits for the file `path`, which couldn't be read for a tab of its own,
    /// for as long as it may be being written ([`next`]), and tells why it
    /// can't be read, `err` unless it is gone; none when it is another one by
    /// then. The tab is loading meanwhile.
    async fn settled(
        &self,
        daemon: &Daemon,
        path: &str,
        err: anyhow::Error,
    ) -> Option<anyhow::Error> {
        if let Some(media::Refused::Locked | media::Refused::Large(_)) = err.downcast_ref() {
            return Some(err);
        }
        let look = || async {
            let stats = files_now(daemon, vec![path.to_string()]).await;
            stats.into_iter().next()
        };
        let read = self.files.borrow().get(path).and_then(|file| file.seen);
        let (mut looks, since) = ([read; 2], Instant::now());
        // Until its tab is closed.
        while !self.followed.borrow().is_empty() {
            let now = looks[1];
            let clock = SystemTime::now().duration_since(UNIX_EPOCH);
            let clock = clock.unwrap_or_default().as_millis() as i64;
            let tells = now.is_some_and(|(_, bytes)| tells(path, bytes));
            match next(read, looks, tells, since.elapsed(), clock) {
                Next::Look => {}
                Next::Read => {
                    self.with(path, |picture| picture.told(now, None));
                    return None;
                }
                Next::Say if now.is_some() => break,
                Next::Say => {
                    // Not when the daemon couldn't be asked.
                    let gone = look().await.is_some_and(|stat| stamp(&stat).is_none());
                    return Some(match gone {
                        true => anyhow::Error::msg(media::Refused::Gone),
                        false => err,
                    });
                }
            }
            until_next_look().await;
            looks = [now, look().await.as_ref().and_then(stamp)];
        }
        Some(err)
    }

    fn with(&self, path: &str, change: impl FnOnce(&mut Picture)) {
        if let Some(picture) = self.files.borrow_mut().get_mut(path) {
            change(picture);
        }
    }

    fn drawn(&self, path: &str) -> Drawn {
        match &self.files.borrow().get(path)?.slot {
            Slot::Coming(size) => Some((CLEAR.to_string(), *size)),
            Slot::Here(copy, size) => Some((copy.path().display().to_string(), *size)),
            Slot::Failed(_) => None,
        }
    }
}

/// How each of the project's files `paths` is now; none of them when the
/// daemon can't be asked.
async fn files_now(daemon: &Daemon, paths: Vec<String>) -> Vec<FileStat> {
    let pixels = false;
    let stats = daemon.call::<Vec<FileStat>>(Call::StatFiles { paths, pixels });
    stats.await.unwrap_or_default()
}

async fn until_next_look() {
    let _ = runtime()
        .spawn(async { tokio::time::sleep(EVERY).await })
        .await;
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

/// Those of `files`, `drawn` so, that are drawn from one of `sources`.
fn from(files: &[String], drawn: &[Drawn], sources: &[SharedString]) -> Vec<String> {
    let is = |(n, drawn): (usize, &Drawn)| match drawn {
        Some((src, _)) => sources.iter().any(|from| from.as_str() == src),
        None => {
            let src = format!("{NUMBERED}{n}");
            sources.iter().any(|from| from.as_str() == src)
        }
    };
    let shown = drawn.iter().enumerate().map(is);
    let files = files.iter().zip(shown).filter(|(_, shown)| *shown);
    files.map(|(file, _)| file.clone()).collect()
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
    use std::io::Cursor;
    use std::time::{Duration, Instant};

    use anyhow::anyhow;
    use nsh_base::text_view::Parser;
    use proptest::prelude::*;
    use serde_json::{Value, json};

    use nsh_core::prelude::*;

    use super::{
        CLEAR, MediaFile, Next, Picture, Slot, addressed, attachment, from, made, next,
        percent_decode, project_path, rewrite_images, stays, tells, whole,
    };

    #[test]
    fn a_followed_picture_is_fetched_as_its_file_changes() {
        let own = Some(size(px(30.0), px(20.0)));
        let copy = || Ok((MediaFile::create().unwrap().0, own));
        let (first, second) = (Some((1, 10)), Some((2, 12)));
        let now = Instant::now();
        let changed = |picture: &mut Picture, file| picture.changed(file, true, now);
        let mut picture = Picture::new();
        assert!(!changed(&mut picture, first), "it is being fetched");
        // Named before it is made.
        picture.told(None, None);
        picture.came(Err(anyhow!("it isn't there")));
        assert!(matches!(&picture.slot, Slot::Failed(why) if why.to_string() == "it isn't there"));
        assert!(!changed(&mut picture, None));
        assert!(changed(&mut picture, first), "it was made");
        picture.coming = true;
        picture.told(first, own);
        assert!(
            matches!(picture.slot, Slot::Failed(_)),
            "its name until then"
        );
        picture.came(copy());
        assert!(matches!(picture.slot, Slot::Here(..)));
        assert!(!changed(&mut picture, first));
        // Gone, the picture stays; drawn again, it is fetched.
        assert!(!changed(&mut picture, None));
        assert!(changed(&mut picture, second));
        // It can't be read, or only half of it is there: the old one stays,
        // and one more try is made.
        for again in [true, false] {
            picture.coming = true;
            picture.told(second, None);
            picture.came(Err(anyhow!("it isn't written to its end")));
            assert!(matches!(picture.slot, Slot::Here(..)));
            assert_eq!(changed(&mut picture, second), again);
        }
    }

    /// A tab says why its file can't be read once that hasn't changed for ten
    /// seconds, and not while it may be being written.
    #[test]
    fn a_tab_waits_for_a_file_that_changed_lately() {
        let (read, other, third) = (Some((60_000, 10)), Some((61_000, 20)), Some((62_000, 30)));
        for (what, looks, tells, looked, clock, then) in [
            ("an old one", [read, read], true, 0, 3_600_000, Next::Say),
            (
                "one just written",
                [read, read],
                true,
                0,
                60_100,
                Next::Look,
            ),
            (
                "nearly ten seconds",
                [read, read],
                true,
                9,
                69_900,
                Next::Look,
            ),
            ("ten seconds", [read, read], true, 9, 70_000, Next::Say),
            (
                "the server's clock ahead",
                [read, read],
                true,
                9,
                1000,
                Next::Look,
            ),
            ("and ten seconds", [read, read], true, 10, 11_000, Next::Say),
            ("written again", [read, other], true, 1, 61_100, Next::Read),
            (
                "a large one, or a JPEG",
                [read, other],
                false,
                1,
                61_100,
                Next::Look,
            ),
            (
                "still written",
                [other, third],
                false,
                2,
                62_100,
                Next::Look,
            ),
            ("it rests", [third, third], false, 3, 63_100, Next::Read),
            ("gone", [read, None], true, 1, 61_100, Next::Say),
            ("never there", [None, None], true, 0, 61_100, Next::Say),
        ] {
            let read = if looks == [None; 2] { None } else { read };
            let now = next(read, looks, tells, Duration::from_secs(looked), clock);
            assert_eq!(now, then, "{what}");
        }
    }

    /// A JPEG that is written for a while is fetched once it stays the same
    /// from one look to the next, however many looks come between.
    #[test]
    fn a_file_that_does_not_tell_when_it_is_whole_has_to_rest() {
        let start = Instant::now();
        let mut picture = Picture::new();
        picture.told(Some((1, 10)), None);
        picture.came(Err(anyhow!("it is no picture")));
        for (millis, bytes, fetched) in [
            (0, 20, false),
            // It came into view meanwhile: looked at out of turn.
            (300, 20, false),
            (1000, 30, false),
            (2010, 40, false),
            (2400, 40, false),
            (3020, 40, true),
        ] {
            let at = start + Duration::from_millis(millis);
            let now = picture.changed(Some((2, bytes)), false, at);
            assert_eq!(now, fetched, "at {millis}");
        }
        let says = [
            "a.png", "/p/b.PNG", "c.svg", "d.Pdf", "e.jpg", "f.tiff", "png",
        ];
        let told = [true, true, true, true, false, false, false];
        assert_eq!(says.map(|path| tells(path, 1000)), told);
        // A large one would be copied at each look.
        assert_eq!(says.map(|path| tells(path, 5_000_000)), [false; 7]);
    }

    #[test]
    fn half_of_a_png_is_told_by_its_end() {
        let png = resvg::tiny_skia::Pixmap::new(300, 200).unwrap();
        let png = png.encode_png().unwrap();
        let told = |bytes: &[u8]| whole(Cursor::new(bytes)).unwrap();
        assert!(told(&png));
        for end in 0..png.len() {
            assert!(!told(&png[..end]), "{end} of {}", png.len());
        }
        // Another kind of picture says nothing of the sort.
        assert!(told(b"\xff\xd8\xff\xe0 half a JPEG"));
        assert!(told(b"<svg"));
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
    fn a_blocks_files_are_known_by_where_its_pictures_are_drawn_from() {
        let files = ["/p/a.png", "/p/b.png", "/p/c.png"].map(str::to_string);
        let own = Some(size(px(30.0), px(20.0)));
        let drawn = [
            Some(("/tmp/copy-1".to_string(), own)),
            // It can't be had; and it is on its way.
            None,
            Some((CLEAR.to_string(), None)),
        ];
        for (sources, wanted) in [
            (vec!["/tmp/copy-1"], vec!["/p/a.png"]),
            (vec!["https://x/y.png", "cid:1"], vec!["/p/b.png"]),
            (vec![CLEAR, "/tmp/copy-1"], vec!["/p/a.png", "/p/c.png"]),
            (vec!["cid:0", "cid:", "/tmp/copy-2"], vec![]),
        ] {
            let sources = sources.into_iter().map(SharedString::from);
            let sources: Vec<SharedString> = sources.collect();
            assert_eq!(from(&files, &drawn, &sources), wanted, "{sources:?}");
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
        /// A PNG is whole with all of its chunks, whatever they hold and
        /// whatever follows them, and not without the last of its bytes.
        #[test]
        fn a_png_is_whole_with_its_last_byte(
            chunks in prop::collection::vec(("[a-zA-Z]{4}", prop::collection::vec(any::<u8>(), 0..40)), 0..6),
            after in prop::collection::vec(any::<u8>(), 0..20),
            cut in any::<prop::sample::Index>(),
        ) {
            let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
            let chunks = chunks.iter().filter(|(name, _)| name != "IEND");
            for (name, data) in chunks {
                png.extend((data.len() as u32).to_be_bytes());
                png.extend(name.as_bytes());
                png.extend(data);
                png.extend([0; 4]);
            }
            png.extend(b"\0\0\0\0IEND\xaeB`\x82");
            let cut = cut.index(png.len());
            prop_assert!(!whole(Cursor::new(&png[..cut])).unwrap(), "{cut} of {}", png.len());
            png.extend(after);
            prop_assert!(whole(Cursor::new(&png)).unwrap());
        }

        /// A PDF is whole with its last line, whatever is before it and with
        /// the little that some programs write after it, and not without it.
        #[test]
        fn a_pdf_is_whole_with_its_last_line(
            body in prop::collection::vec(any::<u8>(), 0..3000),
            after in prop::collection::vec(any::<u8>(), 0..1000),
            cut in any::<prop::sample::Index>(),
        ) {
            let mut pdf = b"%PDF-1.7\n".to_vec();
            pdf.extend(body);
            pdf.extend(b"%%EOF");
            let cut = cut.index(pdf.len());
            prop_assert!(!whole(Cursor::new(&pdf[..cut])).unwrap(), "{cut} of {}", pdf.len());
            pdf.extend(after);
            prop_assert!(whole(Cursor::new(&pdf)).unwrap());
        }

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
