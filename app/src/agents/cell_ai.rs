//! A notebook working with the agent in the AI pane, as today's app does it
//! (`app/src/agents/cell_ai.rs`, `ghost.rs`, `notebook_ai.rs`):
//!
//! - the agent's cell changes shown as a diff under the cell, with Keep and
//!   Undo; cells it deleted kept as a line where they were, with Undo;
//! - (following the agent to the cells it adds or changes is
//!   `cells::follow_agent`);
//! - Fix and Explain under a cell's error, which ask the agent with the
//!   cell as a # chip;
//! - next-cell suggestions: after a cell the user ran finishes well, the
//!   agent suggests the cell to come next, faded under it, until Accept,
//!   Accept and Run, or ×; on with the notebook's Suggest button or
//!   General's switch (off at first: each one runs the agent once);
//! - "Ask AI about this notebook": Explain (read only) or Improve (per-cell
//!   edit_cell changes to review), each a new conversation.

use std::collections::{HashMap, HashSet};

use nsh_core::element::desktop::{MenuItem, popup_menu};
use nsh_core::prelude::*;
use sandhill_proto::{AgentOptions, Call, CellSuggestion};
use serde_json::{Value, json};

use crate::{
    icons::icon,
    look::{self, palette},
    notebook::{self, CellKind, Shown},
    welcome::widgets::{self, Kind, Size},
    workbench::{RunView, Workbench},
};

/// How much of a cell's output goes with a next-cell question.
const MAX_OUTPUT: usize = 4000;

/// A cell the agent changed, until the user keeps the change or undoes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// The cell's text before the agent's first change.
    before: String,
    /// The agent, as its tools name it ("Claude").
    by: String,
}

/// A cell the agent deleted, shown where it was until brought back or
/// dismissed.
#[derive(Clone, Debug, PartialEq)]
pub struct Deleted {
    file: String,
    ix: usize,
    cell: notebook::Cell,
    source: String,
    /// Its language, to make a Quarto chunk again.
    language: String,
    by: String,
}

/// The suggestion for the cell after `after` (a cell id).
#[derive(Clone, Debug, PartialEq)]
pub struct Ghost {
    file: String,
    after: String,
    state: GhostState,
}

#[derive(Clone, Debug, PartialEq)]
enum GhostState {
    Thinking,
    Ready { code: String, agent: String },
    Failed(String),
}

/// What the AI pane keeps of the agent's work on the open notebook.
#[derive(Clone, Copy, PartialEq)]
pub struct CellAi {
    /// By (file, cell id).
    changes: Signal<HashMap<(String, String), Change>>,
    deleted: Signal<Vec<Deleted>>,
    ghost: Signal<Option<Ghost>>,
    /// Cells the agent ran, whose runs ask for no suggestion.
    agent_ran: Signal<HashSet<String>>,
}

impl Default for CellAi {
    fn default() -> Self {
        Self {
            changes: signal(HashMap::new()),
            deleted: signal(Vec::new()),
            ghost: signal(None),
            agent_ran: signal(HashSet::new()),
        }
    }
}

fn open_path(wb: &Workbench) -> Option<String> {
    wb.notebook
        .with_untracked(|nb| nb.as_ref().map(|nb| nb.path.clone()))
}

fn cell_index(wb: &Workbench, id: &str) -> Option<usize> {
    wb.notebook
        .with_untracked(|nb| nb.as_ref()?.cells.iter().position(|c| c.id == id))
}

/// A cell's text now: its editor's, else as loaded.
fn source_now(wb: &Workbench, id: &str) -> Option<String> {
    wb.source_text(id).or_else(|| {
        wb.notebook.with_untracked(|nb| {
            nb.as_ref()?
                .cells
                .iter()
                .find(|c| c.id == id)
                .map(|c| c.source.clone())
        })
    })
}

impl CellAi {
    /// Before the agent's `edit_cell`: the text it changes, kept once.
    pub(super) fn before_edit(&self, file: &str, id: &str, before: String, by: &str) {
        self.changes.update(|all| {
            all.entry((file.to_owned(), id.to_owned()))
                .or_insert(Change {
                    before,
                    by: by.to_owned(),
                });
        });
    }

    /// After the agent's `delete_cell` of cell `ix`: shown where it was.
    pub(super) fn deleted(
        &self,
        file: &str,
        ix: usize,
        cell: notebook::Cell,
        source: String,
        language: String,
        by: &str,
    ) {
        self.changes
            .update(|all| drop(all.remove(&(file.to_owned(), cell.id.clone()))));
        self.deleted.update(|all| {
            for other in all.iter_mut().filter(|d| d.file == file && d.ix > ix) {
                other.ix -= 1;
            }
            all.push(Deleted {
                file: file.to_owned(),
                ix,
                cell,
                source,
                language,
                by: by.to_owned(),
            });
        });
    }

    /// After a cell was added at `ix`: the deleted lines below move down.
    pub(super) fn added(&self, file: &str, ix: usize) {
        self.deleted.update(|all| {
            for other in all.iter_mut().filter(|d| d.file == file && d.ix >= ix) {
                other.ix += 1;
            }
        });
    }

    /// The agent ran cell `id`: no suggestion after it.
    pub(super) fn agent_runs(&self, id: &str) {
        self.agent_ran.update(|all| {
            all.insert(id.to_owned());
        });
    }
}

/// Puts back cell `id`'s text from before the agent's change, and saves.
fn undo_change(wb: &Workbench, file: &str, id: &str) {
    let Some(change) = wb
        .agents
        .cell_ai
        .changes
        .with_untracked(|all| all.get(&(file.to_owned(), id.to_owned())).cloned())
    else {
        return;
    };
    let Some(ix) = cell_index(wb, id) else { return };
    if let Some((api, _)) = wb.find.editor(ix) {
        api.set_value(change.before.clone());
    }
    wb.edited(id, &change.before);
    wb.agents
        .cell_ai
        .changes
        .update(|all| drop(all.remove(&(file.to_owned(), id.to_owned()))));
    wb.save();
}

/// Brings back the deleted cell, `n`th in the list, and saves.
fn undo_delete(wb: &Workbench, n: usize) {
    let ai = wb.agents.cell_ai;
    let Some(gone) = ai.deleted.with_untracked(|all| all.get(n).cloned()) else {
        return;
    };
    let Some(mut nb) = wb
        .notebook
        .get_untracked()
        .filter(|nb| nb.path == gone.file)
    else {
        return;
    };
    // Unsaved edits in the other cells stay.
    for cell in nb.cells.iter_mut() {
        if let Some(text) = wb.source_text(&cell.id) {
            cell.source = text;
        }
    }
    let at = gone.ix.min(nb.cells.len());
    if nb.format == notebook::Format::Quarto {
        let sources: Vec<String> = nb.cells.iter().map(|c| c.source.clone()).collect();
        let Ok((index, _)) =
            nb.insert_quarto_cell(at, CellKind::Code, Some(&gone.language), &sources)
        else {
            return;
        };
        nb.cells[index].source = gone.source.clone();
    } else {
        let mut cell = gone.cell.clone();
        cell.source = gone.source.clone();
        nb.cells.insert(at, cell);
    }
    ai.deleted.update(|all| {
        all.remove(n);
        for other in all.iter_mut().filter(|d| d.file == gone.file && d.ix >= at) {
            other.ix += 1;
        }
    });
    batch(|| {
        wb.find.clear();
        wb.notebook.set(Some(nb));
        wb.dirty.set(true);
    });
    wb.save();
}

/// The lines where the agent deleted cells, above the cell now at `at`
/// (or, at the end, after the last).
pub fn deleted_lines(wb: &Workbench, at: usize) -> AnyElement {
    let wb = wb.clone();
    dynamic(move || {
        let file = wb
            .notebook
            .with(|nb| nb.as_ref().map(|nb| (nb.path.clone(), nb.cells.len())));
        let (file, last) = file?;
        let rows: Vec<(usize, Deleted)> = wb.agents.cell_ai.deleted.with(|all| {
            all.iter()
                .enumerate()
                .filter(|(_, d)| d.file == file && d.ix.min(last) == at)
                .map(|(n, d)| (n, d.clone()))
                .collect()
        });
        if rows.is_empty() {
            return None;
        }
        let p = palette();
        let mut col = view().gap(px(2.0)).pl(px(18.0));
        for (n, d) in rows {
            let first = d
                .source
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or_default()
                .to_string();
            let (undo, ok) = (wb.clone(), wb.clone());
            col = col.child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .py(px(4.0))
                    .rounded(px(6.0))
                    .border_1()
                    .border_dashed()
                    .border_color(p.line)
                    .test_id("agent-deleted")
                    .child(icon("delete", look::icon_small, p.faint))
                    .child(widgets::small(format!("Deleted by {}", d.by), p.faint))
                    .child(
                        widgets::line(first)
                            .flex_1()
                            .font_family(look::mono_family)
                            .text_size(move || px(look::small()))
                            .text_color(p.faint),
                    )
                    .child(
                        widgets::button("Undo", Some("edit.undo"), Kind::Plain, Size::Row)
                            .test_id("agent-deleted-undo")
                            .on_press(move || undo_delete(&undo, n)),
                    )
                    .child(
                        widgets::button("OK", Some("check"), Kind::Plain, Size::Row)
                            .test_id("agent-deleted-ok")
                            .on_press(move || {
                                ok.agents.cell_ai.deleted.update(|all| {
                                    if n < all.len() {
                                        all.remove(n);
                                    }
                                })
                            }),
                    ),
            );
        }
        Some(col)
    })
    .into_element()
}

/// Under a code cell: Fix and Explain after an error, and what the agent
/// changed in it, with Keep and Undo.
pub fn under_cell(wb: &Workbench, cell: &notebook::Cell) -> AnyElement {
    let wb = wb.clone();
    let id = cell.id.clone();
    let saved_error = cell.outputs.iter().any(|o| o["output_type"] == "error");
    dynamic(move || {
        let p = palette();
        let run = wb.cell_runs.with(|r| r.get(&id).cloned());
        let failed = match &run {
            Some(run) => {
                run.finished && run.status.as_deref().is_some_and(|s| s != "ok")
                    || run.outputs.iter().any(|o| o["output_type"] == "error")
            }
            None => saved_error,
        };
        let file = wb
            .notebook
            .with(|nb| nb.as_ref().map(|nb| nb.path.clone()))
            .unwrap_or_default();
        let change = wb
            .agents
            .cell_ai
            .changes
            .with(|all| all.get(&(file.clone(), id.clone())).cloned());
        let _ = wb.agents.editor_changes.get();
        let now = change.as_ref().and_then(|_| source_now(&wb, &id));
        let mut col = view();
        let mut any = false;
        if failed && !crate::agents::turned_off(&wb.agents.provider()) {
            any = true;
            let (fix, explain) = (wb.clone(), wb.clone());
            let (fix_id, explain_id) = (id.clone(), id.clone());
            col = col.child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(look::GAP_6))
                    .px(px(12.0))
                    .pb(px(look::PANE_PAD_Y))
                    .child(
                        widgets::button("Fix", Some("sparkle.ai"), Kind::Plain, Size::Row)
                            .test_id("cell-fix")
                            .tooltip(look::tip("Ask the agent to fix this error"))
                            .on_press(move || ask_about_cell(&fix, &fix_id, true)),
                    )
                    .child(
                        widgets::button("Explain", Some("help"), Kind::Plain, Size::Row)
                            .test_id("cell-explain")
                            .tooltip(look::tip("Ask the agent what went wrong"))
                            .on_press(move || ask_about_cell(&explain, &explain_id, false)),
                    ),
            );
        }
        if let (Some(change), Some(now)) = (change, now)
            && now.trim_end() != change.before.trim_end()
        {
            any = true;
            let (keep, undo) = (wb.clone(), wb.clone());
            let (keep_key, undo_file, undo_id) =
                ((file.clone(), id.clone()), file.clone(), id.clone());
            col = col.child(
                view()
                    .mx(px(8.0))
                    .mb(px(6.0))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(p.line)
                    .overflow_hidden()
                    .test_id("agent-change")
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .px(px(8.0))
                            .py(px(3.0))
                            .bg(p.chunk)
                            .child(icon("sparkle.ai", look::icon_small, p.muted))
                            .child(
                                // Told as the agent's story tells an edit
                                // (idea A): who, what, and the lines.
                                widgets::small(
                                    story_line(&change.by, &change.before, &now),
                                    p.muted,
                                )
                                .flex_1(),
                            )
                            .child(
                                widgets::button("Keep", Some("check"), Kind::Plain, Size::Row)
                                    .test_id("agent-keep")
                                    .on_press(move || {
                                        keep.agents
                                            .cell_ai
                                            .changes
                                            .update(|all| drop(all.remove(&keep_key)))
                                    }),
                            )
                            .child(
                                widgets::button("Undo", Some("edit.undo"), Kind::Plain, Size::Row)
                                    .test_id("agent-undo")
                                    .on_press(move || undo_change(&undo, &undo_file, &undo_id)),
                            ),
                    )
                    .child(crate::editor::diff::rows(&crate::editor::diff::diff(
                        &change.before,
                        &now,
                    ))),
            );
        }
        any.then_some(col)
    })
    .into_element()
}

/// "Codex changed this cell · +3 −1", as the agent's story tells an edit.
fn story_line(by: &str, before: &str, now: &str) -> String {
    let (added, removed) = super::chat::story::line_changes(before, now);
    format!("{by} changed this cell · +{added} −{removed}")
}

/// Asks the agent in the AI pane to fix cell `id`'s error, or to explain
/// it, naming the cell with # (which brings its latest output).
fn ask_about_cell(wb: &Workbench, id: &str, fix: bool) {
    let Some(item) = super::edits::cell_mention(wb, id) else {
        return;
    };
    let name = item["name"].as_str().unwrap_or("the cell").to_owned();
    let (file, cell) = name.split_once(" › ").unwrap_or(("the notebook", &name));
    let text = if fix {
        format!(
            "Fix the error in {cell} of {file}. Change that cell (edit_cell) rather than adding a new one, and run it."
        )
    } else {
        format!("Explain the error in {cell} of {file}. Don't change any code yet.")
    };
    wb.layout.show_agents.set(true);
    wb.agents.say(wb, text, vec![item]);
}

/// What a cell showed, as text for the agent: plots and pages are named,
/// not sent.
fn outputs_text(outputs: &[Value]) -> String {
    let mut text = String::new();
    for output in outputs {
        let part = match notebook::show(output) {
            Shown::Text(t) | Shown::Warning(t) | Shown::Error(t) | Shown::Note(t) => t,
            Shown::Plot { .. } => "[a plot]".into(),
            Shown::Page(_) => "[a web page]".into(),
            Shown::Table(_) => output["data"]["text/plain"]
                .as_str()
                .map_or("[a table]".into(), str::to_string),
        };
        text.push_str(part.trim_end());
        text.push('\n');
        if text.len() > MAX_OUTPUT {
            let mut end = MAX_OUTPUT;
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            text.truncate(end);
            break;
        }
    }
    text
}

/// A run of cell `id` finished: when the user ran it, it went well and
/// nothing else waits to run, asks the agent for the cell to come next.
pub fn run_finished(wb: &Workbench, id: &str, run: &RunView, more: bool) {
    let ai = wb.agents.cell_ai;
    tracing::debug!(
        target: "sandhill::cell_ai",
        "run of {id} finished: {:?}, more {more}, on {}",
        run.status,
        crate::settings::general().ghost_cells
    );
    if ai.agent_ran.with_untracked(|all| all.contains(id)) {
        ai.agent_ran.update(|all| {
            all.remove(id);
        });
        return;
    }
    if !crate::settings::general().ghost_cells || more || run.status.as_deref() != Some("ok") {
        return;
    }
    let (Some(daemon), Some(nb)) = (wb.daemon(), wb.notebook.get_untracked()) else {
        return;
    };
    if nb.single_editor() || !nb.can_add_cells() {
        return;
    }
    let Some(ix) = nb.cells.iter().position(|c| c.id == id) else {
        return;
    };
    let cells: Vec<String> = nb.cells[..=ix]
        .iter()
        .filter(|c| c.kind == CellKind::Code)
        .map(|c| wb.source_text(&c.id).unwrap_or_else(|| c.source.clone()))
        .filter(|s| !s.trim().is_empty())
        .collect();
    let language = nb
        .cell_language(ix)
        .or(nb.language.as_deref())
        .unwrap_or("python")
        .to_owned();
    let cwd = wb.project_path().unwrap_or_else(|| nb.folder().to_string());
    let agent = Some(wb.agents.provider());
    let file = nb.path.clone();
    let after = id.to_owned();
    ai.ghost.set(Some(Ghost {
        file: file.clone(),
        after: after.clone(),
        state: GhostState::Thinking,
    }));
    let asked = daemon.call::<CellSuggestion>(Call::SuggestCell {
        agent,
        cwd,
        language,
        cells,
        output: outputs_text(&run.outputs),
    });
    wb.task(async move {
        let answer = asked.await;
        // Another run or a dismissal came first.
        if !ai.ghost.with_untracked(|g| {
            g.as_ref()
                .is_some_and(|g| g.after == after && g.state == GhostState::Thinking)
        }) {
            return;
        }
        ai.ghost.set(match answer {
            Ok(CellSuggestion {
                code: Some(code),
                agent,
            }) => Some(Ghost {
                file,
                after,
                state: GhostState::Ready { code, agent },
            }),
            Ok(_) => None,
            Err(err) => Some(Ghost {
                file,
                after,
                state: GhostState::Failed(
                    format!("{err:#}")
                        .trim_start_matches("daemon error: ")
                        .to_string(),
                ),
            }),
        });
    });
}

/// Takes the suggestion: a new cell with its code under the cell it
/// follows, run too when asked.
fn accept_ghost(wb: &Workbench, run: bool) {
    let ai = wb.agents.cell_ai;
    let Some(Ghost {
        file,
        after,
        state: GhostState::Ready { code, .. },
    }) = ai.ghost.get_untracked()
    else {
        return;
    };
    ai.ghost.set(None);
    let params = json!({"file": file, "after": after, "code": code});
    match super::edits::make_edit(wb, "add_cell", &params) {
        Ok((id, _)) => {
            if let Some(ix) = cell_index(wb, &id) {
                ai.added(&file, ix);
            }
            let wb = wb.clone();
            wb.clone().save_then(move |saved| {
                if saved && run {
                    wb.run_cell(id);
                }
            });
        }
        Err(err) => wb.notice.problem(format!("{err:#}")),
    }
}

/// The suggestion under cell `id`, if there is one there.
pub fn ghost_after(wb: &Workbench, id: &str) -> AnyElement {
    let wb = wb.clone();
    let id = id.to_owned();
    dynamic(move || {
        let ghost = wb.agents.cell_ai.ghost.get()?;
        if ghost.after != id || open_path(&wb).as_deref() != Some(ghost.file.as_str()) {
            return None;
        }
        let p = palette();
        let dismiss = wb.clone();
        let close = look::icon_button("close", false, || false)
            .test_id("ghost-dismiss")
            .tooltip(look::tip("Dismiss"))
            .on_press(move || dismiss.agents.cell_ai.ghost.set(None));
        let head = |words: String| {
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(icon("sparkle.ai", look::icon_small, p.faint))
                .child(widgets::small(words, p.faint).flex_1())
        };
        let body = match ghost.state {
            GhostState::Thinking => head("Thinking of a next cell…".into()).child(close),
            GhostState::Failed(err) => {
                head(format!("Couldn't suggest a next cell: {err}")).child(close)
            }
            GhostState::Ready { code, agent } => {
                let who = super::kind_of(&agent).map_or("The agent", |k| k.name);
                let (accept, run) = (wb.clone(), wb.clone());
                view()
                    .gap(px(6.0))
                    .child(
                        head(format!("{who} suggests a next cell"))
                            .child(
                                widgets::button("Accept", Some("add"), Kind::Plain, Size::Row)
                                    .test_id("ghost-accept")
                                    .on_press(move || accept_ghost(&accept, false)),
                            )
                            .child(
                                widgets::button(
                                    "Accept and Run",
                                    Some("run"),
                                    Kind::Plain,
                                    Size::Row,
                                )
                                .test_id("ghost-run")
                                .on_press(move || accept_ghost(&run, true)),
                            )
                            .child(close),
                    )
                    .child(
                        text(code)
                            .px(px(10.0))
                            .py(px(8.0))
                            .rounded(px(look::RADIUS))
                            .border_1()
                            .border_dashed()
                            .border_color(p.line)
                            .font_family(look::mono_family)
                            .text_size(move || px(look::code()))
                            .text_color(p.muted)
                            .opacity(0.75)
                            .select_text(),
                    )
            }
        };
        Some(
            view()
                .pl(px(26.0))
                .pr(px(6.0))
                .pt(px(4.0))
                .child(body)
                .test_id("ghost"),
        )
    })
    .into_element()
}

/// The notebook bar's Suggest switch: next-cell suggestions on or off (the
/// same choice as General's, kept beside what it changes).
pub fn suggest_button(wb: &Workbench) -> View {
    let ghost = wb.agents.cell_ai.ghost;
    // General's "Suggest the next cell after each run", live: a change
    // there (or in another project's switch) shows here at once, and
    // turning it off takes a shown suggestion away, as today's choices.rs.
    let on = move || {
        let _ = crate::settings::changed();
        crate::settings::general().ghost_cells
    };
    effect(move || {
        if !on() {
            ghost.set(None);
        }
    });
    let p = palette();
    view()
        .flex_row()
        .items_center()
        .h(move || px(look::control_row()))
        .px(px(look::TAB_PAD))
        .gap(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .bg(move || {
            if on() {
                p.ink(look::BUTTON_HOVER)
            } else {
                p.ink(0.0)
            }
        })
        .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
        .role(AccessibilityRole::Button)
        .label("Suggest the next cell after each run")
        .tooltip(look::tip("Suggest the next cell after each run"))
        .test_id("ghost-toggle")
        .child(icon("sparkle.ai", look::icon, p.muted))
        .child(
            text("Suggest")
                .text_size(move || px(look::label()))
                .text_color(move || if on() { p.text } else { p.muted }),
        )
        .on_press(move || {
            let now = !untracked(on);
            crate::settings::save_flag("ghostCells", now);
        })
}

/// The two ways to ask about the whole notebook, each a new conversation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotebookAction {
    Explain,
    Improve,
}

impl NotebookAction {
    pub fn prompt(self, path: &str) -> String {
        match self {
            Self::Explain => format!(
                "Explain this notebook: {path}. Describe its purpose, the analysis in cell order, inputs, outputs, assumptions, and any limitations. Use the attached file and its existing outputs. This is read-only: do not edit files or run code."
            ),
            Self::Improve => format!(
                "Improve this notebook: {path}. First inspect the attached notebook and explain the changes you propose. Make targeted, per-cell changes using edit_cell so Sandhill shows each diff with Keep/Undo for the user to review. Do not rewrite the whole notebook or replace the file with a new version. Preserve the analysis intent and existing results unless a change is explained. For single-cell analysis, consult Sandhill's built-in bioinformatics guides before proposing changes. Do not run the analysis unless the user asks."
            ),
        }
    }

    pub fn options(self, kind: &str, mut options: AgentOptions, path: &str) -> AgentOptions {
        options.documents = vec![path.to_string()];
        options.refs = vec![json!({"kind": "file", "name": path, "path": path})];
        options.pin = Some(path.to_string());
        options.code = None;
        // Explain only looks, in the agent's mode closest to read-only;
        // Improve must be able to make reviewable edit_cell changes, so it
        // starts in the agent's own default.
        options.permission = match self {
            Self::Explain => super::composer::read_only_mode(kind),
            Self::Improve => super::composer::mode(kind, None).map(|m| m.permission),
        }
        .map(str::to_string);
        options
    }
}

/// The notebook bar's "Ask AI about this notebook": Explain or Improve.
pub fn notebook_button(wb: &Workbench) -> View {
    let wb = wb.clone();
    look::icon_button("sparkle.ai", false, || false)
        .test_id("notebook-ai")
        .tooltip(look::tip("Ask AI about this notebook"))
        .on_press(move || {
            let (explain, improve) = (wb.clone(), wb.clone());
            drop(popup_menu(vec![
                MenuItem::new("Explain this notebook")
                    .on_select(move || ask_about_notebook(&explain, NotebookAction::Explain)),
                MenuItem::new("Improve this notebook")
                    .on_select(move || ask_about_notebook(&improve, NotebookAction::Improve)),
            ]));
        })
}

pub fn ask_about_notebook(wb: &Workbench, action: NotebookAction) {
    let Some(rel) = wb.open_file.get_untracked().filter(|r| !r.starts_with('/')) else {
        return;
    };
    if wb
        .notebook
        .with_untracked(|nb| nb.as_ref().is_none_or(|nb| nb.single_editor()))
    {
        return;
    }
    wb.layout.show_agents.set(true);
    wb.agents.start_about_notebook(wb, action, rel);
}

/// The check aid's `agent cells …` commands (`agents::checks`): `state`,
/// `keep ID`, `undo ID`, `undelete N` (from 1), `fix ID`, `explain ID`,
/// `accept`, `accept-run`, `dismiss`, `notebook explain|improve`.
pub(super) fn check(wb: &Workbench, arg: &str) -> Result<Option<String>, String> {
    let ai = wb.agents.cell_ai;
    let (cmd, value) = arg.split_once(' ').unwrap_or((arg, ""));
    let file = open_path(wb).unwrap_or_default();
    match cmd {
        "state" => {
            let changes: Vec<String> = ai.changes.with_untracked(|all| {
                let mut v: Vec<String> = all
                    .iter()
                    .filter(|((f, _), _)| *f == file)
                    .map(|((_, id), c)| {
                        let now = source_now(wb, id).unwrap_or_default();
                        format!("{id} by {} ({:?} → {:?})", c.by, c.before, now)
                    })
                    .collect();
                v.sort();
                v
            });
            let deleted: Vec<String> = ai.deleted.with_untracked(|all| {
                all.iter()
                    .filter(|d| d.file == file)
                    .map(|d| format!("{} at {} by {}", d.cell.id, d.ix, d.by))
                    .collect()
            });
            let ghost = ai
                .ghost
                .get_untracked()
                .map(|g| format!("{} {:?}", g.after, g.state));
            let cells: Vec<String> = wb.notebook.with_untracked(|nb| {
                nb.as_ref()
                    .map(|nb| nb.cells.iter().map(|c| c.id.clone()).collect())
                    .unwrap_or_default()
            });
            return Ok(Some(format!(
                " changes {changes:?} · deleted {deleted:?} · ghost {ghost:?} · lit {:?} · cells {cells:?}",
                wb.lit_cell.get_untracked()
            )));
        }
        "keep" => ai
            .changes
            .update(|all| drop(all.remove(&(file, value.to_owned())))),
        "undo" => undo_change(wb, &file, value),
        "undelete" => {
            let n: usize = value.parse().map_err(|_| "undelete N")?;
            let at = ai.deleted.with_untracked(|all| {
                all.iter()
                    .enumerate()
                    .filter(|(_, d)| d.file == file)
                    .nth(n.saturating_sub(1))
                    .map(|(i, _)| i)
            });
            undo_delete(wb, at.ok_or("no such deleted cell")?);
        }
        "fix" => ask_about_cell(wb, value, true),
        "explain" => ask_about_cell(wb, value, false),
        "accept" => accept_ghost(wb, false),
        "accept-run" => accept_ghost(wb, true),
        "dismiss" => ai.ghost.set(None),
        "notebook" => ask_about_notebook(
            wb,
            if value == "improve" {
                NotebookAction::Improve
            } else {
                NotebookAction::Explain
            },
        ),
        other => return Err(format!("no cells command {other:?}")),
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::{NotebookAction, outputs_text, story_line};

    #[test]
    fn a_cells_change_reads_as_the_agents_story() {
        assert_eq!(
            story_line("Codex", "x <- 1\ny <- 2", "x <- 1\ny <- 3\nz <- 4\n"),
            "Codex changed this cell · +2 −1"
        );
    }
    use sandhill_proto::AgentOptions;
    use serde_json::json;

    #[test]
    fn tells_the_agent_what_a_cell_showed() {
        let outputs = [
            json!({"output_type": "stream", "name": "stdout", "text": "2700 cells\n"}),
            json!({"output_type": "display_data", "data": {"image/png": "iVBOR"}}),
            json!({"output_type": "error", "ename": "KeyError", "evalue": "'x'", "traceback": []}),
        ];
        let text = outputs_text(&outputs);
        assert!(text.starts_with("2700 cells\n[a plot]\n"), "{text}");
        assert!(text.contains("KeyError"), "{text}");
        let long = [json!({"output_type": "stream", "name": "stdout", "text": "é".repeat(5000)})];
        assert!(outputs_text(&long).len() <= 4000);
    }

    #[test]
    fn explain_is_read_only_and_attaches_only_this_notebook() {
        let options = NotebookAction::Explain.options("codex", AgentOptions::default(), "a.ipynb");
        assert_eq!(options.documents, ["a.ipynb"]);
        assert_eq!(options.refs.len(), 1);
        assert_eq!(options.permission.as_deref(), Some("readonly"));
        let improve = NotebookAction::Improve.options("claude", AgentOptions::default(), "a.ipynb");
        assert_ne!(improve.permission.as_deref(), Some("plan"));
        assert!(
            NotebookAction::Improve
                .prompt("a.ipynb")
                .contains("edit_cell")
        );
    }
}
