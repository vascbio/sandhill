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
//!   `tab-key N`: Tab there (the list and its documentation at once);
//! - `hover N LINE COLUMN`: the pointer resting on the name there (the
//!   explanation box after its pause);
//! - `run-line`: ⌘↵ in a script or a Quarto page (the statement at the
//!   caret runs); `fold-result N`: its Nth chunk's Fold or Unfold Result
//!   (from 1; the ⋯ menu is the Mac's own);
//! - `history REL`: File History… for REL; `history-pick N`: its Nth
//!   version (from 1, newest first); `history-restore`, `history-close`;
//! - `wrap N`: the Wrap button for editor N's file type;
//!   `colouring KEY|auto`: the colouring menu's choice;
//! - `h5ad-load`: an `.h5ad` summary's Load into Python…;
//! - `editor-scroll N X Y`: editor N scrolled to X, Y points;
//! - `restore-undo`, `restore-redo`: ⌘Z and ⇧⌘Z after a notebook restore;
//! - `outline`: the outline button pressed; `outline-pick TITLE`: its row
//!   titled TITLE pressed.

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
        "hover" => {
            let n: Vec<u32> = arg
                .split_whitespace()
                .filter_map(|v| v.parse().ok())
                .collect();
            let order = *n.first().unwrap_or(&0) as usize;
            let Some((api, _)) = find.editor(order) else {
                return Some(Err(format!("no editor {order}")));
            };
            let (line, column) = (
                n.get(1).copied().unwrap_or(0),
                n.get(2).copied().unwrap_or(0),
            );
            let text = api.value();
            let row = text.split('\n').nth(line as usize).unwrap_or("");
            let units: Vec<char> = row.chars().collect();
            let name = |c: &char| c.is_alphanumeric() || *c == '_' || *c == '.';
            let (mut a, mut b) = (column as usize, column as usize);
            while a > 0 && units.get(a - 1).is_some_and(name) {
                a -= 1;
            }
            while units.get(b).is_some_and(name) {
                b += 1;
            }
            let range = nsh_base::EditorRange::new(
                nsh_base::EditorPosition::new(line, a as u32),
                nsh_base::EditorPosition::new(line, b as u32),
            );
            let Some(bounds) = api.range_bounds(range).first().map(|b| b.page_bounds) else {
                return Some(Err("the name has no box".into()));
            };
            let mut event = nsh_base::EditorHoverEvent::default();
            event.position = nsh_base::EditorPosition::new(line, column);
            event.range = range;
            event.page_bounds = bounds;
            event.page_position = bounds.center();
            let nb = wb.notebook.get_untracked();
            let source = if nb.as_ref().is_some_and(|nb| nb.quarto_source()) {
                crate::quarto_page::language::at_line(wb, line)
            } else {
                nb.and_then(|nb| nb.cells.get(order).map(|c| c.id.clone()))
                    .and_then(|id| super::language::cell_source(wb, &id))
            };
            super::language::hover::hovered(wb, source, &event);
            Ok(())
        }
        "run-line" => match find.editor(0) {
            Some((api, _)) => {
                let language = wb
                    .notebook
                    .with_untracked(|n| n.as_ref().and_then(|n| n.language.clone()))
                    .unwrap_or_default();
                let page = |n: &crate::notebook::Notebook| n.quarto_source();
                if wb.notebook.with_untracked(|n| n.as_ref().is_some_and(page)) {
                    crate::quarto_page::code::run_statement(wb, &api);
                } else {
                    super::run::run_statement(wb, &api, &language);
                }
                Ok(())
            }
            None => Err("no script editor".into()),
        },
        "fold-result" => {
            let page = &wb.page;
            let nth = arg.parse::<usize>().ok().and_then(|n| n.checked_sub(1));
            let key = page
                .chunks
                .with_untracked(|chunks| Some(chunks.get(nth?)?.key));
            match key {
                Some(key) => {
                    crate::quarto_page::fold_result(wb, key);
                    Ok(())
                }
                None => Err(format!("no chunk {arg}")),
            }
        }
        "history" => {
            super::history::open(wb, arg);
            Ok(())
        }
        "history-pick" => {
            let n: usize = arg.parse().unwrap_or(1);
            let id = wb.history.versions.with_untracked(|v| match v {
                super::history::Loaded::Ready(v) => v.get(n.saturating_sub(1)).map(|v| v.id),
                _ => None,
            });
            match id {
                Some(id) => {
                    super::history::select(wb, id);
                    Ok(())
                }
                None => Err(format!("no version {n}")),
            }
        }
        "history-restore" => {
            super::history::restore(wb);
            Ok(())
        }
        "history-close" => {
            wb.history.close();
            Ok(())
        }
        "wrap" => {
            let ix: usize = arg.parse().unwrap_or(0);
            match wb
                .notebook
                .with_untracked(|n| n.as_ref().and_then(|n| crate::viewers::wrap_kind(n, ix)))
            {
                Some(kind) => {
                    let on = !crate::settings::editor_soft_wrap(kind);
                    crate::settings::save_editor_soft_wrap(kind, on);
                    wb.wrap_changes.update(|n| *n += 1);
                    tracing::info!("wrap: {kind} {on}");
                    Ok(())
                }
                None => Err("this document doesn't wrap".into()),
            }
        }
        "editor-scroll" => {
            let n: Vec<f32> = arg
                .split_whitespace()
                .filter_map(|v| v.parse().ok())
                .collect();
            match find.editor(n.first().copied().unwrap_or(0.0) as usize) {
                Some((api, _)) => {
                    api.set_scroll_offset(nsh_core::geometry::point(
                        nsh_core::geometry::px(n.get(1).copied().unwrap_or(0.0)),
                        nsh_core::geometry::px(n.get(2).copied().unwrap_or(0.0)),
                    ));
                    Ok(())
                }
                None => Err(format!("no editor {arg}")),
            }
        }
        "restore-undo" | "restore-redo" => {
            if wb.undo_restore(cmd == "restore-redo") {
                Ok(())
            } else {
                Err("nothing to take back (or typed since)".into())
            }
        }
        "h5ad-load" => {
            crate::h5ad::load_into_python(wb);
            Ok(())
        }
        "colouring" => {
            crate::viewers::set_colouring(wb, (arg != "auto").then_some(arg));
            Ok(())
        }
        "outline" => {
            let open = !wb.outline.open.get_untracked();
            wb.outline.open.set(open);
            Ok(())
        }
        "outline-pick" => match super::outline::items(wb)
            .into_iter()
            .find(|i| i.title == arg)
        {
            Some(item) => {
                wb.outline.open.set(false);
                super::outline::jump(wb, &item);
                Ok(())
            }
            None => Err(format!("no outline row {arg:?}")),
        },
        _ => return None,
    })
}
