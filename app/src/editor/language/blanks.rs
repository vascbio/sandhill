//! Completion blanks (`docs/design/completion-blanks-plan.md`, phase 1;
//! Juanjose, 2026-12-04): an accepted template (R's `for`, `if`, `while`,
//! `fun`, a roxygen tag with a template) writes its names as blanks, the
//! first selected, so typing replaces it. nsh's editor walks them
//! (`EditorApi::snippet_walk`); Sandhill takes the walk's keys and decides
//! at the press:
//!
//! - Tab goes to the next blank, Shift+Tab back; with the list open, it
//!   closes and what was typed stays (Q604 A). Tab reaching the template's
//!   end (or its body) ends the walk, so the next Tab is an ordinary one.
//! - Escape closes an open list and the walk goes on; otherwise one Escape
//!   stops the walk and closes the signature hint. The blanks stay as
//!   written, and the one selected becomes a caret at its end, as Escape
//!   does in the editor.
//! - A blank nobody typed into never runs: Return in the Console, ⌘↵ and
//!   ⇧↵ select the first such blank instead ([`select_untouched`]).
//!
//! Blanks still waiting show their name in the muted text colour on a
//! faint wash ([`marks`]); the one selected is the editor's selection.

use nsh_base::editor::{EditorSnippetKey, EditorSnippetKeys, EditorSnippetWalk};
use nsh_base::{Editor, EditorApi, EditorCommand, EditorDecoration};
use nsh_core::element::{Style, StyleRefinement};
use nsh_core::prelude::*;

use super::signature::SignatureHint;
use crate::look::{self, palette};

/// The walk's keys for every editor of a project window, whose signature
/// hint is `hint`: given to them with `provide_context`.
pub fn walk_keys(hint: SignatureHint) -> EditorSnippetKeys {
    EditorSnippetKeys::new(move |key, api: &EditorApi| match key {
        EditorSnippetKey::Next | EditorSnippetKey::Previous => {
            // What was typed stays: the list closes rather than accepts.
            if api.completion_open() {
                api.hide_completions();
            }
            api.snippet_step(key == EditorSnippetKey::Previous);
        }
        EditorSnippetKey::Escape => {
            if api.completion_open() {
                api.hide_completions();
                return;
            }
            api.end_snippet();
            // The editor's own Escape, which the walk's took over: the
            // blank selected collapses to a caret at its end, so a run
            // after it never runs the bare name (a blank in two places
            // is two selections, hence twice).
            for _ in 0..2 {
                if api.selections().iter().any(|s| s.anchor != s.head) {
                    api.run(EditorCommand::SingleSelection);
                }
            }
            if hint.shown.with_untracked(Option::is_some) {
                hint.dismiss();
            }
        }
    })
}

/// The first blank of `walk` nobody has typed into, by its place in
/// [`EditorSnippetWalk::blanks`].
pub fn first_untouched(walk: &EditorSnippetWalk) -> Option<usize> {
    walk.blanks.iter().position(|blank| !blank.typed)
}

/// Before a run from `api` (Return in the Console, ⌘↵, ⇧↵): while a blank
/// nobody typed into is left, it is selected and true says nothing runs.
/// Its name could be a real function (`colData`, `design`), so running it
/// would not fail clearly; Escape first keeps the names as written.
pub fn select_untouched(api: &EditorApi) -> bool {
    let Some(index) = api.snippet_walk().as_ref().and_then(first_untouched) else {
        return false;
    };
    api.hide_completions();
    api.snippet_select(index);
    true
}

/// The marks of the blanks still waiting in the editor `api`: their name
/// in the muted text colour on a faint wash of the text colour, no border
/// or accent. The blank selected is the editor's ordinary selection, and
/// a blank typed into is ordinary code. Read in the editor's
/// `decorations` closure, which runs again as the walk changes.
pub fn marks(api: ComponentRef<Editor>) -> Vec<EditorDecoration> {
    let Some(walk) = api
        .api::<EditorApi>()
        .and_then(|api| api.snippet_walk_tracked())
    else {
        return Vec::new();
    };
    let p = palette();
    let style = Style::from(
        StyleRefinement::default()
            .text_color(p.muted)
            .bg(p.ink(look::BLANK_WASH)),
    );
    walk.blanks
        .iter()
        .filter(|blank| !blank.typed && !blank.current)
        .flat_map(|blank| blank.ranges.iter())
        .filter(|range| range.start != range.end)
        .map(|range| {
            let mut mark = EditorDecoration::default();
            mark.range = *range;
            mark.style = Some(style.clone());
            mark
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_base::editor::EditorSnippetBlank;

    fn blank(typed: bool) -> EditorSnippetBlank {
        EditorSnippetBlank {
            typed,
            ..Default::default()
        }
    }

    #[test]
    fn the_first_blank_nobody_typed_into_is_found() {
        let walk = EditorSnippetWalk {
            blanks: vec![blank(true), blank(false), blank(false)],
        };
        assert_eq!(first_untouched(&walk), Some(1));
        let done = EditorSnippetWalk {
            blanks: vec![blank(true)],
        };
        assert_eq!(first_untouched(&done), None);
    }
}
