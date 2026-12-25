//! What an agent's step replaced, when only file history can say (Juanjose,
//! 2026-11-26; `docs/design/look-refresh-plan.md`, idea A): a whole file
//! written by an agent that doesn't report what it replaced, or a cell
//! changed with Sandhill's `edit_cell`. The text is the version file
//! history kept last before the step began, or the cell in it. A file
//! never opened or saved in Sandhill has none, and its counts stay as the
//! step alone says.

use std::collections::HashMap;

use sandhill_proto::{Call, FileVersionInfo, NotebookHistory};

use super::chat::story::{Change, Earlier, MadeFile, joined, total};
use crate::workbench::Workbench;

/// What file history said about one step's earlier text.
#[derive(Clone, Debug, PartialEq)]
pub enum Kept {
    /// Still being asked.
    Looking,
    /// The text, or `None` when it kept none.
    Found(Option<String>),
}

pub type Lookups = HashMap<Earlier, Kept>;

/// Asks file history once for each change that needs it. Called when a
/// line or a card is made, never while the conversation is read.
pub fn ask(wb: &Workbench, changes: &[Change]) {
    for (earlier, _) in changes.iter().filter_map(|c| c.earlier.as_ref()) {
        let asked = wb
            .agents
            .earlier
            .with_untracked(|all| all.contains_key(earlier));
        if !asked {
            wb.agents
                .earlier
                .update(|all| drop(all.insert(earlier.clone(), Kept::Looking)));
            look_up(wb, earlier.clone());
        }
    }
}

/// `changes` with what file history found, once it has answered for all
/// of them (a reactive read).
pub fn known(wb: &Workbench, changes: &[Change]) -> Option<Vec<Change>> {
    wb.agents.earlier.with(|all| resolve(changes, all))
}

/// The lines `changes` added and removed, nothing until file history has
/// answered (a reactive read).
pub fn counts(wb: &Workbench, changes: &[Change]) -> (Option<usize>, Option<usize>) {
    known(wb, changes).map_or((None, None), |changes| total(&changes))
}

/// `changes` with what file history has found so far; one still asked
/// keeps its `earlier`, so it shows no counts.
pub fn known_now(wb: &Workbench, changes: &[Change]) -> Vec<Change> {
    wb.agents.earlier.with_untracked(|all| {
        changes
            .iter()
            .map(|change| match &change.earlier {
                Some((earlier, _)) => match all.get(earlier) {
                    Some(Kept::Found(kept)) => change.known(kept.as_deref()),
                    _ => change.clone(),
                },
                None => change.clone(),
            })
            .collect()
    })
}

/// A file's changes as hunks for Review, with what file history has found
/// so far.
pub fn diff_now(wb: &Workbench, file: &MadeFile) -> String {
    joined(&known_now(wb, &file.changes))
}

/// The files Review shows, each from the project with its hunks.
pub fn review(wb: &Workbench, files: &[MadeFile]) -> Vec<(String, String)> {
    let project = wb.project_path().unwrap_or_default();
    let root = format!("{}/", project.trim_end_matches('/'));
    files
        .iter()
        .map(|f| {
            let rel = f.path.strip_prefix(&root).unwrap_or(&f.path).to_string();
            (rel, diff_now(wb, f))
        })
        .collect()
}

fn resolve(changes: &[Change], all: &Lookups) -> Option<Vec<Change>> {
    changes
        .iter()
        .map(|change| match &change.earlier {
            None => Some(change.clone()),
            Some((earlier, _)) => match all.get(earlier)? {
                Kept::Looking => None,
                Kept::Found(kept) => Some(change.known(kept.as_deref())),
            },
        })
        .collect()
}

fn look_up(wb: &Workbench, earlier: Earlier) {
    let path = if earlier.path.starts_with('/') {
        Some(earlier.path.clone())
    } else {
        wb.join(&earlier.path)
    };
    let (before_ms, cell) = (earlier.before_ms, earlier.cell.clone());
    let lookups = wb.agents.earlier;
    let found = move |kept: Option<String>| {
        lookups.update(|all| drop(all.insert(earlier.clone(), Kept::Found(kept))));
    };
    let (Some(daemon), Some(path)) = (wb.daemon(), path) else {
        return found(None);
    };
    let versions = daemon.call::<Vec<FileVersionInfo>>(Call::FileVersions { path: path.clone() });
    wb.task(async move {
        let kept = async {
            let id = kept_before(&versions.await.ok()?, before_ms)?;
            let text = daemon
                .call::<String>(Call::FileVersion {
                    path: path.clone(),
                    id,
                })
                .await
                .ok()?;
            match &cell {
                Some(cell) => cell_in(&path, &text, cell),
                None => Some(text),
            }
        }
        .await;
        found(kept);
    });
}

/// The version kept last before `before_ms`: one kept from then on may be
/// the step's own (the window saves the agent's edit, and a file is kept
/// again when it opens after a write).
pub fn kept_before(versions: &[FileVersionInfo], before_ms: i64) -> Option<i64> {
    versions
        .iter()
        .filter(|v| v.time_ms < before_ms)
        .max_by_key(|v| (v.time_ms, v.id))
        .map(|v| v.id)
}

/// Cell `cell`'s code in a document as file history keeps it: a Jupyter
/// notebook as its cells, a Quarto or R Markdown document as its text.
pub fn cell_in(path: &str, kept: &str, cell: &str) -> Option<String> {
    let notebook = path
        .rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("ipynb"));
    if notebook {
        NotebookHistory::from_version(kept)
            .ok()?
            .cells
            .into_iter()
            .find(|c| c.id.as_deref() == Some(cell))
            .map(|c| c.source.concat())
    } else {
        sandhill_daemon::qmd::parse_chunks(kept)
            .into_iter()
            .find(|c| c.cell_id == cell)
            .map(|c| c.code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandhill_proto::FileVersionReason;

    fn version(id: i64, time_ms: i64) -> FileVersionInfo {
        FileVersionInfo {
            id,
            time_ms,
            reason: FileVersionReason::Saved,
            added: 0,
            removed: 0,
        }
    }

    #[test]
    fn the_version_kept_before_the_step_not_the_save_after_it() {
        // Newest first, as the daemon lists them: the window saved the
        // agent's edit at 5 000, after the step began at 4 000.
        let versions = [version(3, 5_000), version(2, 3_000), version(1, 1_000)];
        assert_eq!(kept_before(&versions, 4_000), Some(2));
        assert_eq!(kept_before(&versions, 1_000), None);
        assert_eq!(kept_before(&[], 4_000), None);
    }

    #[test]
    fn a_cell_is_found_in_a_kept_notebook_or_quarto_document() {
        let notebook = r#"[{"id":"load","cell_type":"code","source":["x = 1\n","y = 2"]},
                          {"id":"plot","cell_type":"code","source":"plot(x)"}]"#;
        assert_eq!(
            cell_in("/p/a.ipynb", notebook, "load").as_deref(),
            Some("x = 1\ny = 2")
        );
        assert_eq!(cell_in("/p/a.ipynb", notebook, "none"), None);
        let quarto = "# Title\n\n```{r load}\nx <- 1\n```\n\nText\n\n```{r}\n#| label: fit\nfit <- lm(y ~ x)\n```\n";
        assert_eq!(
            cell_in("/p/a.qmd", quarto, "load").as_deref(),
            Some("x <- 1")
        );
        assert_eq!(
            cell_in("/p/a.qmd", quarto, "fit").as_deref(),
            Some("#| label: fit\nfit <- lm(y ~ x)")
        );
    }

    #[test]
    fn counts_wait_for_file_history_and_then_compare() {
        let earlier = Earlier {
            path: "a.ipynb".into(),
            before_ms: 4_000,
            cell: Some("load".into()),
        };
        let change = Change {
            added: None,
            removed: None,
            diff: "@@ -0,0 +1,2 @@ cell load\n+x = 2\n+y = x * 3\n".into(),
            earlier: Some((earlier.clone(), "x = 2\ny = x * 3".into())),
            made: false,
            gone: false,
        };
        let mut all = Lookups::new();
        assert_eq!(resolve(std::slice::from_ref(&change), &all), None);
        all.insert(earlier.clone(), Kept::Looking);
        assert_eq!(resolve(std::slice::from_ref(&change), &all), None);
        // The cell's code without a last line break still counts as the
        // same line.
        all.insert(earlier.clone(), Kept::Found(Some("x = 1\n".into())));
        let known = resolve(std::slice::from_ref(&change), &all).unwrap();
        assert_eq!(total(&known), (Some(2), Some(1)));
        assert!(
            known[0]
                .diff
                .starts_with("@@ -1 +1,2 @@ cell load\n-x = 1\n+x = 2"),
            "{}",
            known[0].diff
        );
        // None kept: as the step alone says, which for edit_cell is
        // nothing.
        all.insert(earlier, Kept::Found(None));
        let known = resolve(&[change], &all).unwrap();
        assert_eq!(total(&known), (None, None));
    }
}
