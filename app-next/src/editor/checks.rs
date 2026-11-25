//! The editor's commands for the check aid (`crate::checks`), so scripted
//! checks can drive what a person would type and click:
//!
//! - `find TEXT` / `find-replace TEXT`: ⌘F (⌥⌘F) with TEXT as the query;
//! - `find-next` / `find-previous` / `find-close`;
//! - `replace-with TEXT`, `replace-one`, `replace-all`;
//! - `caret N LINE COLUMN`: the caret in the document's Nth editor (from 0;
//!   a script's is 0, a notebook's are its cells' places), focused;
//! - `insert N TEXT`: TEXT typed at that editor's caret (`\n` a new line);
//! - `complete N`: the completion list in editor N, as a pause asks for it;
//!   `tab-key N`: Tab there (the list and its documentation at once).

use crate::workbench::Workbench;

/// Runs an editor command; `None` when `cmd` is not one.
pub fn run(wb: &Workbench, cmd: &str, arg: &str) -> Option<Result<(), String>> {
    let find = &wb.find;
    let unescape = |s: &str| s.replace("\\n", "\n");
    Some(match cmd {
        "find" | "find-replace" => {
            find.show(cmd == "find-replace", None);
            find.set_query(arg);
            Ok(())
        }
        "find-next" => {
            find.step(true);
            Ok(())
        }
        "find-previous" => {
            find.step(false);
            Ok(())
        }
        "find-close" => {
            find.hide();
            Ok(())
        }
        "replace-with" => {
            find.replacement.set(arg.to_string());
            Ok(())
        }
        "replace-one" => {
            find.replace(false);
            Ok(())
        }
        "replace-all" => {
            find.replace(true);
            Ok(())
        }
        "caret" => {
            let n: Vec<u32> = arg
                .split_whitespace()
                .filter_map(|v| v.parse().ok())
                .collect();
            match (n.first(), find.editor(*n.first().unwrap_or(&0) as usize)) {
                (Some(_), Some((api, view))) => {
                    let at = nsh_base::EditorPosition::new(
                        n.get(1).copied().unwrap_or(0),
                        n.get(2).copied().unwrap_or(0),
                    );
                    view.focus();
                    api.focus();
                    api.set_selections(vec![nsh_base::EditorSelection::caret(at)]);
                    Ok(())
                }
                _ => Err(format!("no editor {arg}")),
            }
        }
        "insert" => {
            let (n, text) = arg.split_once(' ').unwrap_or((arg, ""));
            match find.editor(n.parse().unwrap_or(0)) {
                Some((api, _)) => {
                    api.insert(unescape(text));
                    Ok(())
                }
                None => Err(format!("no editor {n}")),
            }
        }
        "complete" | "tab-key" => match find.editor(arg.parse().unwrap_or(0)) {
            Some((api, _)) => {
                if cmd == "tab-key" {
                    super::language::completion::tab(&wb.language, &api);
                } else {
                    api.show_completions();
                }
                Ok(())
            }
            None => Err(format!("no editor {arg}")),
        },
        _ => return None,
    })
}
