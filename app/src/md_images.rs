//! Pictures in rendered Markdown (`docs/decisions/files.md`): Markdown
//! files and notebook and Quarto text cells show `https://` pictures,
//! notebook attachments, and the project's own pictures, read through the
//! daemon as previews are (so a server's project works too); none from
//! outside the project. Today's `app/src/editor/md_images.rs`.
//!
//! nsh's text view draws the pictures; this only rewrites each picture's
//! address before the Markdown reaches it: a project file becomes the
//! private copy the daemon sent, an attachment its `data:` address. In
//! Restricted Mode nothing is asked of the web, however the picture is
//! written (Juanjose, 2026-12-25): what the Markdown makes is gone over, and
//! such a picture is the line that says so.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use nsh_base::TextViewElement;
use nsh_base::text_view::{Document, Parser};
use nsh_core::prelude::*;
use serde_json::{Value, json};

use crate::md_links::Texts;
use crate::media::cache::MediaFile;
use crate::workbench::Workbench;

/// At most this many pictures are drawn in one document (today's limit).
const MAX_IMAGES: usize = 50;

enum Slot {
    Loading,
    Ready(Rc<MediaFile>),
    Failed,
}

/// The project pictures fetched so far, one window's.
#[derive(Clone)]
pub struct MdImages {
    files: Rc<RefCell<HashMap<String, Slot>>>,
    /// Bumped when a picture arrives, so the Markdown is written again.
    changes: Signal<u64>,
    /// The texts shown now, whose links lead to one another's headings.
    texts: Texts,
}

impl Default for MdImages {
    fn default() -> Self {
        MdImages {
            files: Rc::default(),
            changes: signal(0),
            texts: Texts::default(),
        }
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
        let (this, here) = (self.clone(), wb.clone());
        let written =
            computed(move || this.rewrite(&here, &source(), &folder, attachments.as_ref()));
        let restricted = wb.restricted_signal();
        let markdown = move || (!restricted.get()).then(|| SharedString::from(written.get()));
        let document = move || (restricted.get()).then(|| without_web(&written.get()));
        let shows = move || {
            let written = written.get_untracked();
            match restricted.get_untracked() {
                true => without_web(&written),
                false => Parser::new().markdown(&written),
            }
        };
        let view = self.texts.linked(wb, place, view, shows);
        view.markdown(markdown).document(document)
    }

    /// `markdown` with its pictures' addresses resolved for a document in
    /// `folder` (absolute), with a notebook cell's `attachments`. Reading it
    /// in a reactive closure redraws once project pictures arrive.
    pub fn rewrite(
        &self,
        wb: &Workbench,
        markdown: &str,
        folder: &str,
        attachments: Option<&Value>,
    ) -> String {
        self.changes.get();
        let project = wb.project_path().unwrap_or_default();
        let mut count = 0;
        rewrite_images(markdown, |url| {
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
            let path = project_path(url, folder, &project).map_err(Refused::words)?;
            Ok(self.file(wb, path))
        })
    }

    /// The private copy of project picture `path`, once it has arrived
    /// (asked for the first time it's seen); empty until then.
    fn file(&self, wb: &Workbench, path: String) -> String {
        if let Some(slot) = self.files.borrow().get(&path) {
            return match slot {
                Slot::Ready(file) => file.path().display().to_string(),
                Slot::Loading | Slot::Failed => String::new(),
            };
        }
        let Some(daemon) = wb.daemon() else {
            return String::new();
        };
        self.files.borrow_mut().insert(path.clone(), Slot::Loading);
        let this = self.clone();
        wb.task(async move {
            let slot = match crate::media::load(&daemon, path.clone()).await {
                Ok(file) => Slot::Ready(Rc::new(file)),
                Err(err) => {
                    tracing::info!("markdown picture {path}: {err:#}");
                    Slot::Failed
                }
            };
            this.files.borrow_mut().insert(path, slot);
            this.changes.update(|n| *n += 1);
        });
        String::new()
    }
}

/// What `markdown` makes, with words in place of each picture that isn't on
/// this Mac or written in its address.
fn without_web(markdown: &str) -> Document {
    fn withhold(node: &mut Value) {
        if node["type"] == "image" && !stays(node["src"].as_str().unwrap_or_default()) {
            let alt = node["alt"].as_str().unwrap_or_default();
            let alt = if alt.is_empty() { "Image" } else { alt };
            let why = crate::window::restricted_text("load pictures from the web");
            let words = json!({"type": "text", "text": format!("{alt} ({why})")});
            *node = json!({"type": "emphasis", "content": [words]});
        }
        match node {
            Value::Object(fields) => fields.values_mut().for_each(withhold),
            Value::Array(items) => items.iter_mut().for_each(withhold),
            _ => {}
        }
    }
    let mut document = json!(Parser::new().markdown(markdown));
    withhold(&mut document);
    // A document reads back what it wrote.
    serde_json::from_value(document).unwrap_or_default()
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

    use super::{attachment, percent_decode, project_path, rewrite_images, stays, without_web};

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
            let made = json!(without_web(markdown)).to_string();
            assert!(!made.contains("\"src\""), "{markdown}: {made}");
            let says = "(Restricted Mode: trust this folder to load pictures from the web.)";
            assert!(made.contains(says), "{markdown}: {made}");
        }
        // All else is as it was.
        let rest = "# QC\n\n![A](</tmp/a: b.png> \"T\") ![](data:image/png;base64,iVBORw0K)\n\n[a link](https://x/y.png) `![A](https://x/y.png)`\n\n- [x] done\n\n| a |\n|--:|\n| 1 |\n\n```r\nx\n```\n";
        assert_eq!(without_web(rest), Parser::new().markdown(rest));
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
        /// Whatever stands around them, only the pictures from the web go.
        #[test]
        fn no_picture_is_left_to_the_web(
            parts in prop::collection::vec(prop::sample::select(vec![
                "![A](https://x/y.png)", "![](/tmp/a.png)", "![b][b]", "<img src=\"http://x/y\" alt=A>",
                "[b]: //x/y.png", "[^1]", "[^1]: ", "\n", "\n\n", "- ", "> ", "| a | b |\n|--|--|\n| ",
                " | ", "**", "`", "$", "```\n", "# ", "<details><summary>", "</summary>", "    ", "TP53",
            ]), 0..24),
        ) {
            let markdown = parts.concat();
            let (all, made) = (json!(Parser::new().markdown(&markdown)), json!(without_web(&markdown)));
            let (mut had, mut left) = (Vec::new(), Vec::new());
            sources(&all, &mut had);
            sources(&made, &mut left);
            had.retain(|src| stays(src));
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
