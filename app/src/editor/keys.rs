//! The editor's typing helpers for R and Python, as today's app has them:
//!
//! - Return inside an open call or list lines the new line up under the
//!   first argument, or one step in when the bracket ends its line (R 2,
//!   Python 4 spaces); after the call closes, the next line goes back to its
//!   statement's indent (`app/src/editor/indent.rs`, Juanjose 2026-11-16);
//! - in R, ⌥- types `<- ` and ⇧⌘M types `|> `, or `%>% ` when General
//!   chooses magrittr's pipe (Juanjose, 2026-12-04), and `+ ` in a ggplot
//!   chain, a space first after anything but a space
//!   (`app/src/editor/r_keys.rs`); the Console's input too;
//! - Tab completes after a name (`completion::tab`).
//!
//! The finding of the indent and of the operator is today's, unchanged,
//! with its tests.

use nsh_base::{EditorApi, EditorCommand};
use nsh_core::prelude::*;

use crate::workbench::Workbench;

/// How far back the brackets are counted.
const LOOK_BACK: usize = 20_000;

/// The indent of a new line after `before` (the text up to the caret), when
/// the caret is inside an open `(` or `[` (or a Python `{`); `None` leaves
/// Enter to the editor.
pub fn continuation(before: &str, python: bool) -> Option<String> {
    let mut start = before.len().saturating_sub(LOOK_BACK);
    while !before.is_char_boundary(start) {
        start += 1;
    }
    let text = &before[start..];
    let mut open: Vec<usize> = Vec::new();
    let mut quote: Option<(char, bool)> = None;
    let mut chars = text.char_indices().peekable();
    // The last bracket closed: where, and where it opened.
    let mut closed: Option<(usize, usize)> = None;
    while let Some((at, ch)) = chars.next() {
        if let Some((close, triple)) = quote {
            if ch == '\\' {
                chars.next();
            } else if ch == close {
                if !triple {
                    quote = None;
                } else if text[at..].starts_with(&close.to_string().repeat(3)) {
                    chars.next();
                    chars.next();
                    quote = None;
                }
            }
            continue;
        }
        match ch {
            '#' => {
                while chars.peek().is_some_and(|(_, c)| *c != '\n') {
                    chars.next();
                }
            }
            '"' | '\'' | '`' => {
                let triple = python && text[at..].starts_with(&ch.to_string().repeat(3));
                if triple {
                    chars.next();
                    chars.next();
                }
                quote = Some((ch, triple));
            }
            '(' | '[' | '{' => open.push(at),
            ')' | ']' | '}' => {
                if let Some(opened) = open.pop() {
                    closed = Some((at, opened));
                }
            }
            _ => {}
        }
    }
    if quote.is_some() {
        return None;
    }
    let indent_at = |at: usize| -> (usize, String) {
        let line_start = text[..at].rfind('\n').map_or(0, |n| n + 1);
        let indent = text[line_start..]
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        (line_start, indent)
    };
    let step = " ".repeat(if python { 4 } else { 2 });
    let Some(&at) = open.last() else {
        // A call over several lines closed on this one: the next line goes
        // back to where its statement began, one step in after Python's `:`.
        let this_line = text.rfind('\n').map_or(0, |n| n + 1);
        let (_, opened) =
            closed.filter(|(close, opened)| *close >= this_line && *opened < this_line)?;
        let (_, indent) = indent_at(opened);
        return Some(if python && text[this_line..].trim_end().ends_with(':') {
            format!("{indent}{step}")
        } else {
            indent
        });
    };
    // In R a `{` opens a block, which the editor indents itself.
    if !python && text[at..].starts_with('{') {
        return None;
    }
    let (line_start, indent) = indent_at(at);
    let rest = text[at + 1..].split('\n').next().unwrap_or("");
    let first = rest.trim_start();
    if first.is_empty() || first.starts_with('#') {
        return Some(format!("{indent}{step}"));
    }
    let column = text[line_start..at].chars().count() + 1 + (rest.len() - first.len());
    Some(" ".repeat(column))
}

/// What ⌥- (`assignment`) or ⇧⌘M types at `cursor`, with `pipe` the one
/// General chose (`settings::r_pipe`).
pub fn insertion(text: &str, cursor: usize, assignment: bool, pipe: &str) -> String {
    let leading = cursor > 0
        && !text[..cursor]
            .chars()
            .next_back()
            .is_none_or(char::is_whitespace);
    let operator = if assignment {
        "<-"
    } else if super::statements::ggplot_chain(text, cursor) {
        "+"
    } else {
        pipe
    };
    format!("{}{operator} ", if leading { " " } else { "" })
}

/// ⌥- or ⇧⌘M in an R editor: the operator typed at `api`'s caret. The
/// project's editors and the Console's input both use it.
pub fn type_operator(api: &EditorApi, assignment: bool) {
    if let Some((text, at)) = caret(api) {
        type_operator_in(api, &text, at, assignment);
    }
}

fn type_operator_in(api: &EditorApi, text: &str, at: usize, assignment: bool) {
    api.insert(insertion(text, at, assignment, crate::settings::r_pipe()));
}

/// The code around the caret of `api`, the editor that has the keyboard,
/// with its language (`r`, `python`) and the caret's byte in it: a script,
/// a cell, or the chunk of a Quarto page the caret is in.
fn code_at_caret(wb: &Workbench, api: &EditorApi) -> Option<(&'static str, String, usize)> {
    if on_page(wb) {
        return crate::quarto_page::code::caret_code(wb, api);
    }
    let language = focused_language(wb, api)?;
    let (text, at) = caret(api)?;
    Some((language, text, at))
}

fn on_page(wb: &Workbench) -> bool {
    let page = |nb: &crate::notebook::Notebook| nb.quarto_source();
    wb.notebook
        .with_untracked(|nb| nb.as_ref().is_some_and(page))
}

/// `r` or `python` for the editor `api` that has the keyboard (a Quarto
/// chunk's own language), else `None`.
fn focused_language(wb: &Workbench, api: &EditorApi) -> Option<&'static str> {
    if on_page(wb) {
        return crate::quarto_page::code::caret_language(wb, api);
    }
    let order = wb.find.focused_order()?;
    let nb = wb.notebook.get_untracked()?;
    let main = nb.language.clone().unwrap_or_default();
    let lang = nb.cell_language(order).unwrap_or(&main).to_string();
    super::language::code_language(&lang)
}

/// The text of `api` and its caret's byte, when it has a caret.
fn caret(api: &EditorApi) -> Option<(String, usize)> {
    let sel = api.selections().last().copied()?;
    if sel.anchor != sel.head {
        return None;
    }
    let text = api.value();
    let at = super::language::doc::position_byte(
        &text,
        lsp_types::Position::new(sel.head.line, sel.head.column),
    );
    Some((text, at))
}

/// Return: under an open call's first argument, else as the editor does.
fn enter(wb: &Workbench, api: &EditorApi) {
    let indent = code_at_caret(wb, api)
        .and_then(|(language, code, at)| continuation(&code[..at], language == "python"));
    match indent {
        Some(indent) => api.insert(format!("\n{indent}")),
        None => api.run(EditorCommand::Newline),
    }
}

/// Binds Tab, Return, ⌥- and ⇧⌘M for the project's editors, again each time
/// one takes the keyboard (after the editor binds its own keys, so these
/// win; the completion list's own Return and Tab, bound while it shows, win
/// over these).
pub fn bind(wb: &Workbench) {
    let wb = wb.clone();
    let ticks = wb.find.focus_ticks;
    effect(move || {
        ticks.get();
        // Only while an editor has the keyboard: other fields keep theirs.
        if wb.find.focused_order().is_none() {
            return;
        }
        let options = KeyOptions {
            when: nsh_core::keymap::When::Always,
            ..Default::default()
        };
        let w = wb.clone();
        on_key_with("tab", options, move |_| {
            let Some(api) = w.find.focused_editor() else {
                return;
            };
            match focused_language(&w, &api) {
                Some(_) => super::language::completion::tab(&w.language, &api),
                None => api.run(EditorCommand::Indent),
            }
        });
        let w = wb.clone();
        on_key_with("enter", options, move |_| {
            if let Some(api) = w.find.focused_editor() {
                enter(&w, &api);
            }
        });
        // ⌘Z and ⇧⌘Z: a notebook's last restored version taken back or
        // done again (nothing typed since), else the editor's own.
        for (key, redo) in [("mod+z", false), ("shift+mod+z", true)] {
            let w = wb.clone();
            on_key_with(key, options, move |_| {
                if w.undo_restore(redo) {
                    return;
                }
                if let Some(api) = w.find.focused_editor() {
                    api.run(if redo {
                        EditorCommand::Redo
                    } else {
                        EditorCommand::Undo
                    });
                }
            });
        }
        for (key, assignment) in [("alt+-", true), ("shift+mod+m", false)] {
            let w = wb.clone();
            on_key_with(key, options, move |_| {
                let Some(api) = w.find.focused_editor() else {
                    return;
                };
                if let Some(("r", code, at)) = code_at_caret(&w, &api) {
                    type_operator_in(&api, &code, at, assignment);
                }
            });
        }
    });
}

#[cfg(test)]
mod indent_tests {
    use super::continuation;

    #[test]
    fn new_lines_in_calls_line_up() {
        // Under the first argument.
        assert_eq!(
            continuation("x <- c(1, 2,", false).as_deref(),
            Some("       ")
        );
        assert_eq!(
            continuation("    df = pd.read_csv(path,", true).as_deref(),
            Some("                     ")
        );
        // One step in when the bracket ends its line.
        assert_eq!(continuation("  f(", false).as_deref(), Some("    "));
        assert_eq!(
            continuation("plot(  # axes\n", true).as_deref(),
            Some("    ")
        );
        // Further lines follow the first argument's line, not the last.
        assert_eq!(continuation("f(a,\n  b,", false).as_deref(), Some("  "));
        // Python dicts too; R blocks are the editor's.
        assert_eq!(
            continuation("d = {\"a\": 1,", true).as_deref(),
            Some("     ")
        );
        assert_eq!(continuation("f <- function(x) {", false), None);
        // Closed calls, strings and comments are not open brackets.
        assert_eq!(continuation("f(a)\n", false), None);
        assert_eq!(continuation("s = \"f(\"", true), None);
        assert_eq!(continuation("# f(", true), None);
        assert_eq!(continuation("x = \"\"\"f(", true), None);
        assert_eq!(continuation("f(\"a)\",", true).as_deref(), Some("  "));
        // After a call over several lines closes, back to its statement.
        assert_eq!(
            continuation("  d = dict(a=1,\n           b=2)", true).as_deref(),
            Some("  ")
        );
        assert_eq!(
            continuation("if f(a,\n     b):", true).as_deref(),
            Some("    ")
        );
        let later = "f(a,\n  b)\nif x:\n    y = 1";
        assert_eq!(continuation(later, true), None);
    }
}

#[cfg(test)]
mod key_tests {
    use super::insertion;
    #[test]
    fn assignment_respects_existing_whitespace() {
        assert_eq!(insertion("x", 1, true, "|>"), " <- ");
        assert_eq!(insertion("x ", 2, true, "|>"), "<- ");
        assert_eq!(insertion("", 0, true, "|>"), "<- ");
        assert_eq!(insertion("\n", 1, true, "|>"), "<- ");
    }
    #[test]
    fn ggplot_chain_is_statement_local() {
        for source in [
            "ggplot(df)",
            "ggplot(df) +\n  geom_point()",
            "plot +\n  layer",
        ] {
            assert_eq!(
                insertion(source, source.len(), false, "|>"),
                " + ",
                "{source}"
            );
        }
        for source in [
            "ggplot(df)\nx",
            "print('ggplot(')",
            "x # ggplot(",
            "data |>\n  transform()",
        ] {
            assert_eq!(
                insertion(source, source.len(), false, "|>"),
                " |> ",
                "{source}"
            );
        }
    }
    /// General's magrittr pipe (Juanjose, 2026-12-04): the same spacing,
    /// and a ggplot chain still gets `+`.
    #[test]
    fn magrittr_pipe_when_chosen() {
        assert_eq!(insertion("x", 1, false, "%>%"), " %>% ");
        assert_eq!(insertion("x ", 2, false, "%>%"), "%>% ");
        assert_eq!(insertion("", 0, false, "%>%"), "%>% ");
        assert_eq!(insertion("\n", 1, false, "%>%"), "%>% ");
        for source in [
            "df %>%\n  filter(x > 1)",
            "data |>\n  transform()",
            "ggplot(df)\nx",
        ] {
            assert_eq!(
                insertion(source, source.len(), false, "%>%"),
                " %>% ",
                "{source}"
            );
        }
        for source in ["ggplot(df)", "df %>%\n  ggplot(aes(x, y))"] {
            assert_eq!(
                insertion(source, source.len(), false, "%>%"),
                " + ",
                "{source}"
            );
        }
        // ⌥- is `<-` whichever pipe is chosen.
        assert_eq!(insertion("x", 1, true, "%>%"), " <- ");
    }
}
