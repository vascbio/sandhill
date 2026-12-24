//! Running a script from its editor, as RStudio and today's app do
//! (`app/src/workbench/runs.rs`'s `run_statement`): ⌘↵ (or ⇧↵, or the
//! action row's Run line) runs the selection, else the whole statement
//! around the caret's line, and moves the caret to the next statement. The
//! code runs in the script's kernel, started if need be; the Console
//! follows that kernel and shows the runs.

use nsh_base::{EditorApi, EditorPosition, EditorSelection};

use super::statements;
use crate::workbench::Workbench;

/// What ⌘↵ runs in `text` with the caret on `line`, and the line the caret
/// goes to next.
pub fn statement_at(text: &str, language: &str, line: usize) -> (Option<String>, usize) {
    let (here, target) = statement_lines(text, language, line);
    let code = here.map(|s| {
        text.split('\n')
            .skip(s.from)
            .take(s.to - s.from + 1)
            .collect::<Vec<_>>()
            .join("\n")
    });
    (code, target)
}

/// The statement around `line` of `text`, and the line of the next.
pub fn statement_lines(
    text: &str,
    language: &str,
    line: usize,
) -> (Option<statements::Statement>, usize) {
    let all = statements::statements(text, language);
    let here = all.iter().find(|s| s.from <= line && line <= s.to).copied();
    let after = here.map_or(line, |s| s.to);
    let lines = text.split('\n').count();
    let target = all
        .iter()
        .find(|s| s.from > after)
        .map_or((after + 1).min(lines.saturating_sub(1)), |s| s.from);
    (here, target)
}

/// ⌘↵ in the script's editor `api`, written in `language` (`r`, `python`).
/// While a template's blanks are walked (2026-12-04), a blank nobody typed
/// into is selected and nothing runs; otherwise the whole statement runs,
/// never just the selected blank, and the walk ends.
pub fn run_statement(wb: &Workbench, api: &EditorApi, language: &str) {
    if crate::editor::language::blanks::select_untouched(api) {
        return;
    }
    let walking = api.snippet_walk().is_some();
    if walking {
        api.end_snippet();
    }
    let selected = if walking {
        String::new()
    } else {
        api.selected_text()
    };
    if !selected.is_empty() {
        if !selected.trim().is_empty() {
            wb.run_script_code(selected);
        }
        return;
    }
    let text = api.value();
    let line = api.selections().last().map_or(0, |s| s.head.line as usize);
    let (code, target) = statement_at(&text, language, line);
    if let Some(code) = code.filter(|c| !c.trim().is_empty()) {
        wb.run_script_code(code);
    }
    let at = EditorPosition::new(target as u32, 0);
    api.set_selections(vec![EditorSelection::caret(at)]);
    api.reveal_position(at, false);
}

/// Binds ⌘↵ and ⇧↵ for the open script's editor `api`, again each time an
/// editor takes the keyboard (after the editor binds its own Return keys).
pub fn bind_keys(wb: &Workbench, language: String) {
    use nsh_core::prelude::*;
    let wb = wb.clone();
    let ticks = wb.find.focus_ticks;
    effect(move || {
        ticks.get();
        if wb.find.focused_order().is_none() {
            return;
        }
        for key in ["mod+enter", "shift+enter"] {
            let (wb, language) = (wb.clone(), language.clone());
            let options = KeyOptions {
                when: nsh_core::keymap::When::Always,
                ..Default::default()
            };
            on_key_with(key, options, move |_| {
                if let Some(api) = wb.find.focused_editor() {
                    run_statement(&wb, &api, &language);
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::statement_at;

    #[test]
    fn a_statement_runs_whole_and_the_caret_moves_past_it() {
        let text = "x <- c(1,\n  2)\n\n# a comment\ny <- x |>\n  sum()\n";
        assert_eq!(
            statement_at(text, "r", 1),
            (Some("x <- c(1,\n  2)".into()), 4)
        );
        assert_eq!(
            statement_at(text, "r", 4),
            (Some("y <- x |>\n  sum()".into()), 6)
        );
        // A comment runs nothing, and the caret moves on.
        assert_eq!(statement_at(text, "r", 3).0, None);
    }
}
