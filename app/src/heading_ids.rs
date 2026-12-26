//! The id by which a link names a heading (`[the results](#qc-results)`): the
//! one that Pandoc, and so Quarto, gives it, or the one written after it
//! (`## QC results {#sec-qc}`). One way for a Quarto page, which is the text
//! as typed, and for rendered Markdown, a file's or a notebook's.

use std::collections::HashSet;

use crate::quarto_page::attributes;

/// The ids of a text so far, down the page.
#[derive(Default)]
pub struct Ids(HashSet<String>);

impl Ids {
    /// An id that is written in the text.
    pub fn written(&mut self, id: String) -> String {
        self.0.insert(id.clone());
        id
    }

    /// The id of a heading that reads `shown` and has none written.
    pub fn heading(&mut self, shown: &str) -> String {
        let first = id(shown);
        let mut id = first.clone();
        for n in 1.. {
            if self.0.insert(id.clone()) {
                break;
            }
            id = format!("{first}-{n}");
        }
        id
    }
}

/// `title` without the `{...}` at its end, and the id that says.
pub fn split(title: &str) -> (&str, Option<String>) {
    let its = title.rfind('{').and_then(|at| {
        let (its, len) = attributes::read(&title[at..])?;
        (at + len == title.len()).then(|| (&title[..at], its.id))
    });
    its.unwrap_or((title, None))
}

/// What a heading reads, in lower case, from its first letter on, with `-`
/// for spaces and without punctuation but `_`, `-` and `.`.
fn id(shown: &str) -> String {
    // Pandoc reads dashes and an ellipsis in these.
    let shown = (shown.to_lowercase())
        .replace("---", "")
        .replace("--", "")
        .replace("...", "");
    let kept = |c: &char| c.is_whitespace() || c.is_alphanumeric() || matches!(c, '_' | '-' | '.');
    let kept: String = shown.chars().filter(kept).collect();
    let words: Vec<&str> = kept.split_whitespace().collect();
    let id = words.join("-");
    match id.trim_start_matches(|c: char| !c.is_alphabetic()) {
        "" => "section".into(),
        id => id.into(),
    }
}
