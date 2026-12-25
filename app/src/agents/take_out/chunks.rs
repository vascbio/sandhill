//! An agent's changes to chunks of a Quarto document, taken back out and
//! made again (`docs/design/done/quarto-page-plan.md`, phase 3). A chunk's id is
//! its place, which other chunks take as the document changes: it is found
//! by its code, all of it, which the change says. One that holds other code
//! by now, or that can't be told from its twin, is left as it is.

use sandhill_daemon::{
    cells::chunks::set_code,
    line_ends::{kept, shown},
    qmd,
    ties::{code_of, same_code},
};

use super::{Change, Why, cell_of, hunks};
use crate::{
    notebook::{Format, format_of},
    quarto_page::agent,
    workbench::Workbench,
};

/// What a change made of a chunk.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Edit {
    id: String,
    before: String,
    after: String,
}

/// A chunk's text before and after, by its key in the page.
pub(super) type Moved = Vec<(u64, String, String)>;

impl Edit {
    /// `change` to the document at `path`, when it is to one of its chunks.
    pub(super) fn of(path: &str, change: &Change) -> Option<Edit> {
        if format_of(path) != Some(Format::Quarto) {
            return None;
        }
        let id = cell_of(&change.diff)?;
        let hunks = hunks(&change.diff)?;
        let [all] = hunks.as_slice() else {
            return None;
        };
        Some(Edit {
            id,
            before: all.old.join("\n"),
            after: all.new.join("\n"),
        })
    }

    /// The code the chunk is found by, and what it becomes.
    fn codes(&self, again: bool) -> (&str, &str) {
        match again {
            true => (&self.before, &self.after),
            false => (&self.after, &self.before),
        }
    }

    /// `text` with it taken back, or made `again`.
    pub(super) fn in_text(&self, text: &str, again: bool) -> Result<String, Why> {
        let (from, to) = self.codes(again);
        let now = shown(text);
        let chunks = qmd::parse_chunks(&now);
        let mut same = (chunks.iter().enumerate())
            .filter(|(_, chunk)| same_code(&code_of(chunk), from))
            .map(|(at, _)| at);
        let at = same.next().filter(|_| same.next().is_none());
        let at = at.filter(|at| chunks[*at].cell_id == self.id);
        let change = set_code(&now, &chunks, at.ok_or(Why::Changed)?, to);
        let changed = change.map_err(|_| Why::Changed)?.apply(&now);
        Ok(kept(text, &changed, Some(text)))
    }
}

/// The chunks of the page shown with `back` taken back, the last first,
/// then `again` made. The one chunk with that code is it when it has the id
/// still, or the window knows that the agent changed it, wherever it moved.
pub(super) fn in_page(wb: &Workbench, back: &[Edit], again: &[Edit]) -> Result<Moved, Why> {
    let file = wb.page_path().ok_or(Why::Unable)?;
    wb.page.reread(wb);
    let chunks = wb.page.chunks.get_untracked();
    let mut codes: Vec<String> = chunks.iter().map(|chunk| chunk.code.clone()).collect();
    let steps = back.iter().rev().map(|edit| (edit, false));
    for (edit, forward) in steps.chain(again.iter().map(|edit| (edit, true))) {
        let (from, to) = edit.codes(forward);
        let same = (0..codes.len()).filter(|at| same_code(&codes[*at], from));
        let same: Vec<usize> = same.collect();
        let known = |at: usize| {
            let change = wb.agents.cell_ai.change(&file, &chunks[at].id);
            change.is_some()
        };
        let at = match same.as_slice() {
            [at] if chunks[*at].id == edit.id || known(*at) => *at,
            _ => return Err(Why::Changed),
        };
        to.clone_into(&mut codes[at]);
    }
    let moved = chunks.into_iter().zip(codes);
    let moved = moved.filter(|(chunk, code)| !same_code(&chunk.code, code));
    Ok(moved
        .map(|(chunk, code)| (chunk.key, chunk.code, code))
        .collect())
}

/// Makes those changes of the page, as one edit; it stays unsaved, as after
/// the agent's own.
pub(super) fn write(wb: &Workbench, moved: &Moved) -> Result<bool, Why> {
    match agent::set_codes(wb, moved) {
        Ok(()) => Ok(true),
        Err(_) => Err(Why::Changed),
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::chat::story::chunk_change;
    use super::*;

    fn doc(codes: &[&str]) -> String {
        let chunk = |code: &&str| format!("Text.\r\n\r\n```{{r}}\r\n{code}\r\n```\r\n\r\n");
        codes.iter().map(chunk).collect()
    }

    fn edit(id: &str, before: &str, after: &str) -> Edit {
        Edit::of("a.Rmd", &chunk_change(before, after, id)).unwrap()
    }

    #[test]
    fn a_chunk_is_found_by_all_its_code() {
        let long: String = (0..20).map(|n| format!("x{n} <- {n}\n")).collect();
        let changed = long.replace("x10 <- 10", "x10 <- 100");
        let edit = edit("chunk-2", &long, &changed);
        assert!(edit.before.starts_with("x0 <- 0\n") && edit.after.ends_with("x19 <- 19"));
        let lines = |code: &str| code.trim_end().replace('\n', "\r\n");
        let (old, new) = (doc(&["1", &lines(&long)]), doc(&["1", &lines(&changed)]));
        assert_eq!(edit.in_text(&new, false), Ok(old.clone()));
        assert_eq!(edit.in_text(&old, true), Ok(new));
    }

    #[test]
    fn another_chunk_is_never_taken_for_it() {
        let edit = edit("chunk-2", "x <- 1", "x <- 2");
        // Changed since, a twin, and another in its place.
        for now in [
            doc(&["1", "x <- 3"]),
            doc(&["x <- 2", "x <- 2"]),
            doc(&["x <- 2", "1"]),
        ] {
            assert_eq!(edit.in_text(&now, false), Err(Why::Changed));
        }
        assert_eq!(
            Edit::of("a.ipynb", &chunk_change("1", "2", "chunk-2")),
            None
        );
    }
}
