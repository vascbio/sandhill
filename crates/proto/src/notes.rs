//! The project notes (`docs/design/rho-ideas-plan.md`, idea A; Juanjose,
//! 2026-12-17, Q1436–Q1440): what AI conversations found, decided and
//! left open, one section for each piece of work, in `.sandhill/notes.md`.
//! An agent suggests a section with `notes_suggest`, which writes nothing;
//! the user's Add to Notes on its card writes it.

use std::collections::BTreeMap;

use super::*;

/// The notes, relative to the project folder.
pub const NOTES_FILE: &str = ".sandhill/notes.md";

/// The daemon tells a project's windows that its notes changed: `{}`.
pub const NOTES_CHANGED: &str = "notes_changed";

/// The most a title holds, in characters.
pub const NOTES_TITLE_MAX: usize = 120;
/// The most an item (a finding, a file, an open question) holds.
pub const NOTES_ITEM_MAX: usize = 600;
/// The most items in each part of a section.
pub const NOTES_ITEMS_MAX: usize = 12;

/// A section of the notes, as an agent suggests it and as Add to Notes
/// writes it: Sandhill's own headings, Found, Decided, Files and Still
/// open.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotesSection {
    #[serde(default)]
    pub title: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub found: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decided: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub still_open: Vec<String>,
}

impl NotesSection {
    /// The section as it is written and shown: each title and item on one
    /// line, with no Markdown heading marks at its start, within the
    /// limits; empty items left out. An agent's words can't start a
    /// section of their own this way.
    pub fn tidy(&self) -> NotesSection {
        let items = |list: &[String]| -> Vec<String> {
            list.iter()
                .map(|item| one_line(item, NOTES_ITEM_MAX))
                .filter(|item| !item.is_empty())
                .take(NOTES_ITEMS_MAX)
                .collect()
        };
        let title = one_line(&self.title, NOTES_TITLE_MAX);
        let mut title = title.trim_start_matches(['#', ' ']);
        // Nor a closing run of `#`, which a heading drops.
        loop {
            let bare = title.trim_end_matches('#');
            if bare.len() < title.len() && (bare.is_empty() || bare.ends_with(' ')) {
                title = bare.trim_end();
            } else {
                break;
            }
        }
        NotesSection {
            title: title.to_string(),
            found: items(&self.found),
            decided: items(&self.decided),
            files: items(&self.files)
                .into_iter()
                .map(|file| file.trim_matches('`').trim().to_string())
                .filter(|file| !file.is_empty())
                .collect(),
            still_open: items(&self.still_open),
        }
    }

    /// Nothing worth keeping: no finding, decision or open question.
    pub fn is_empty(&self) -> bool {
        self.found.is_empty() && self.decided.is_empty() && self.still_open.is_empty()
    }
}

/// `text` on one line: every run of white space (line breaks included) one
/// space, trimmed, and cut to `max` characters with "…".
fn one_line(text: &str, max: usize) -> String {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if joined.chars().count() <= max {
        return joined;
    }
    let mut cut: String = joined.chars().take(max.saturating_sub(1)).collect();
    cut.truncate(cut.trim_end().len());
    cut.push('…');
    cut
}

/// What became of a suggestion's card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotesDecision {
    /// Add to Notes wrote it.
    Added,
    /// Dismiss took it away.
    Dismissed,
}

/// Who added a section through Sandhill, and when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotesAdded {
    pub title: String,
    pub agent: String,
    pub at_ms: i64,
}

/// A section that names files that changed, or went, after it was added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotesStale {
    pub title: String,
    /// Relative to the project folder.
    pub files: Vec<String>,
}

/// The notes as the new conversation page shows them. Returned by
/// [`Call::NotesSummary`], [`Call::NotesAdd`] and [`Call::NotesDismiss`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NotesSummary {
    /// The sections' titles, in the file's order; none when the project
    /// has no notes.
    #[serde(default)]
    pub titles: Vec<String>,
    /// The latest section added through Sandhill that is still there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest: Option<NotesAdded>,
    /// Every "Still open" item, the newest section's first.
    #[serde(default)]
    pub open: Vec<String>,
    /// The sections that may be out of date.
    #[serde(default)]
    pub stale: Vec<NotesStale>,
    /// The cards already decided, by key (`<conversation>/<step>`).
    #[serde(default)]
    pub decided: BTreeMap<String, NotesDecision>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tidy_keeps_each_part_on_one_line_without_heading_marks() {
        let section = NotesSection {
            title: "## Dexamethasone\nagainst untreated".into(),
            found: vec!["1,163 genes changed\n## Forged section".into(), "  ".into()],
            decided: vec![],
            files: vec!["`analysis.qmd`".into(), "``".into()],
            still_open: vec!["x".repeat(700)],
        }
        .tidy();
        assert_eq!(section.title, "Dexamethasone against untreated");
        assert_eq!(section.found, ["1,163 genes changed ## Forged section"]);
        assert_eq!(section.files, ["analysis.qmd"]);
        assert_eq!(section.still_open[0].chars().count(), NOTES_ITEM_MAX);
        assert!(section.still_open[0].ends_with('…'));
        assert!(!section.is_empty());
        assert!(NotesSection::default().tidy().is_empty());
    }

    #[test]
    fn a_suggestion_reads_with_missing_parts() {
        let section: NotesSection = serde_json::from_value(
            serde_json::json!({"title": "PCA", "found": ["PC1 splits the cell lines"]}),
        )
        .unwrap();
        assert_eq!(section.found.len(), 1);
        assert!(section.decided.is_empty() && section.still_open.is_empty());
    }
}
