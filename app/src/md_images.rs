//! Pictures in rendered Markdown (`docs/decisions/files.md`): Markdown
//! files and notebook and Quarto text cells show `https://` pictures,
//! notebook attachments, and the project's own pictures, read through the
//! daemon as previews are (so a server's project works too); none from
//! outside the project. Today's `app/src/editor/md_images.rs`.
//!
//! nsh's text view draws the pictures; this only rewrites each picture's
//! address before the Markdown reaches it: a project file becomes the
//! private copy the daemon sent, an attachment its `data:` address.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use nsh_core::prelude::*;
use serde_json::Value;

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
}

impl Default for MdImages {
    fn default() -> Self {
        MdImages {
            files: Rc::default(),
            changes: signal(0),
        }
    }
}

impl MdImages {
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
    use super::{attachment, percent_decode, project_path, rewrite_images};
    use serde_json::json;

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
    fn attachments_become_data_addresses() {
        let att = json!({"a b.png": {"image/png": ["iVBO", "Rw0K\n"]}});
        assert_eq!(
            attachment(&att, "a%20b.png").unwrap(),
            "data:image/png;base64,iVBORw0K"
        );
        assert!(attachment(&att, "missing.png").is_err());
    }
}
