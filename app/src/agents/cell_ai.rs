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

use nsh_core::prelude::*;
use sandhill_proto::{AgentOptions, Call, CellSuggestion};
use serde_json::{Value, json};

use super::changes::Change;
use crate::quarto_page::agent::Gone;
use crate::{
    icons::icon,
    look::{self, palette},
    notebook::{self, CellKind, Shown},
    welcome::widgets::{self, Kind, Size},
    workbench::{RunView, Workbench},
};

/// How much of a cell's output goes with a next-cell question.
const MAX_OUTPUT: usize = 4000;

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
    /// What it changed, by (file, cell id), until kept or undone.
    changes: Signal<HashMap<(String, String), Change>>,
    deleted: Signal<Vec<Deleted>>,
    /// The chunks it deleted from Quarto pages.
    pub(crate) gone: Signal<Vec<Gone>>,
    ghost: Signal<Option<Ghost>>,
    /// Cells the agent ran, whose runs ask for no suggestion.
    agent_ran: Signal<HashSet<String>>,
}

impl Default for CellAi {
    fn default() -> Self {
        Self {
            changes: signal(HashMap::new()),
            deleted: signal(Vec::new()),
            gone: signal(Vec::new()),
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
    /// The agent's `edit_cell` makes `before` into `after`.
    pub(crate) fn edited(&self, file: &str, id: &str, by: &str, before: String, after: String) {
        let place = (file.to_owned(), id.to_owned());
        self.changes.update(|all| match all.get_mut(&place) {
            Some(change) => change.again(by, before, after),
            None => drop(all.insert(place, Change::new(by, before, after))),
        });
    }

    pub(crate) fn changes(&self) -> Signal<HashMap<(String, String), Change>> {
        self.changes
    }

    pub(crate) fn set_change(&self, file: &str, id: &str, change: Change) {
        let place = (file.to_owned(), id.to_owned());
        self.changes.update(|all| drop(all.insert(place, change)));
    }

    pub(crate) fn change(&self, file: &str, id: &str) -> Option<Change> {
        let place = (file.to_owned(), id.to_owned());
        (self.changes).with_untracked(|all| all.get(&place).cloned())
    }

    /// Whether the agent changed anything in `file`.
    pub(crate) fn changed_in(&self, file: &str) -> bool {
        (self.changes).with_untracked(|all| all.keys().any(|(of, _)| of == file))
    }

    fn take(&self, file: &str, id: &str) -> Option<Change> {
        let change = self.change(file, id)?;
        let place = (file.to_owned(), id.to_owned());
        self.changes.update(|all| drop(all.remove(&place)));
        Some(change)
    }

    /// The document `file` was opened: the agent's changes in it are those
    /// of its last save, whatever became of others.
    pub(crate) fn opened(&self, file: &str, changes: HashMap<String, Change>, gone: Vec<Gone>) {
        if self.changed_in(file) || !changes.is_empty() {
            self.changes.update(|all| {
                all.retain(|(of, _), _| of != file);
                let here = changes.into_iter();
                all.extend(here.map(|(id, change)| ((file.to_owned(), id), change)));
            });
        }
        let here = |gone: &Gone| gone.file == file;
        if !gone.is_empty() || self.gone.with_untracked(|all| all.iter().any(here)) {
            self.gone.update(|all| {
                all.retain(|gone| gone.file != file);
                all.extend(gone);
            });
        }
    }

    /// Documents were renamed: `now` says where the one at a path is, `None`
    /// for an earlier file whose name another has.
    pub(crate) fn files_moved(&self, now: &dyn Fn(&str) -> Option<String>) {
        let moved = |file: &String| now(file).as_ref() != Some(file);
        if (self.changes).with_untracked(|all| all.keys().any(|(file, _)| moved(file))) {
            self.changes.update(|all| {
                let changes = std::mem::take(all).into_iter();
                all.extend(
                    changes.filter_map(|((file, id), change)| Some(((now(&file)?, id), change))),
                );
            });
        }
        if (self.gone).with_untracked(|all| all.iter().any(|gone| moved(&gone.file))) {
            self.gone.update(|all| {
                all.retain_mut(|gone| {
                    let file = now(&gone.file);
                    let here = file.is_some();
                    gone.file = file.unwrap_or_default();
                    here
                });
            });
        }
    }

    /// Cell `id` holds `now`, which says how much of the change stands.
    pub(crate) fn follow<'a>(&self, file: &str, id: &str, now: impl FnOnce() -> &'a str) {
        let Some(mut change) = self.change(file, id) else {
            return;
        };
        if change.follow(now()) {
            self.set_change(file, id, change);
        }
    }

    /// Undo takes the change back from `now`.
    pub(crate) fn undone(&self, file: &str, id: &str, now: &str) {
        if let Some(mut change) = self.change(file, id) {
            change.undo(now);
            self.set_change(file, id, change);
        }
    }

    /// The deleted chunk `uid` is not offered back any more.
    pub(crate) fn let_go(&self, uid: u64) {
        self.gone.update(|all| all.retain(|gone| gone.uid != uid));
    }

    /// Chunks of the page `file` have other ids: what the agent did goes
    /// with them, together, so that two can swap.
    pub(crate) fn rename(&self, file: &str, renames: &HashMap<&str, &str>) {
        if self.changed_in(file) {
            self.changes.update(|all| {
                let moved: Vec<_> = (renames.iter())
                    .filter_map(|(old, new)| {
                        let change = all.remove(&(file.to_owned(), (*old).to_owned()))?;
                        Some(((file.to_owned(), (*new).to_owned()), change))
                    })
                    .collect();
                all.extend(moved);
            });
        }
        let here = |gone: &Gone| gone.file == file;
        if self.gone.with_untracked(|all| all.iter().any(here)) {
            self.gone.update(|all| {
                let here = all.iter_mut().filter(|gone| gone.file == file);
                here.for_each(|gone| gone.rename(renames));
            });
        }
        let ran = |all: &HashSet<String>| renames.keys().any(|id| all.contains(*id));
        if self.agent_ran.with_untracked(ran) {
            self.agent_ran.update(|all| {
                let now = all.iter().map(|id| match renames.get(id.as_str()) {
                    Some(new) => (*new).to_owned(),
                    None => id.clone(),
                });
                *all = now.collect();
            });
        }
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

/// Keep: the agent's change of cell `id` is the user's now.
pub(crate) fn keep(wb: &Workbench, file: &str, id: &str) {
    if let Some(change) = wb.agents.cell_ai.take(file, id) {
        wb.forget_change(file, change.uid);
    }
}

fn file_is_quarto(wb: &Workbench) -> bool {
    let quarto = |nb: &notebook::Notebook| nb.format == notebook::Format::Quarto;
    wb.notebook
        .with_untracked(|nb| nb.as_ref().is_some_and(quarto))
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
    let mut before = change.before();
    // A chunk's code on its page has its last line break.
    if file_is_quarto(wb) {
        before = before.trim_end_matches('\n');
    }
    if let Some((api, _)) = wb.find.editor(ix) {
        api.set_value(before.to_owned());
    }
    wb.edited(id, before);
    keep(wb, file, id);
    wb.autosave();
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
    wb.cells_changed(nb);
    wb.autosave();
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
        let mut col = view().gap(px(2.0)).pl(px(18.0));
        for (n, d) in rows {
            let mut lines = d.source.lines().map(str::trim);
            let first = lines.find(|l| !l.is_empty()).unwrap_or_default();
            let (undo, ok) = (wb.clone(), wb.clone());
            col = col.child(deleted_line(
                &d.by,
                first,
                move || undo_delete(&undo, n),
                move || {
                    ok.agents.cell_ai.deleted.update(|all| {
                        if n < all.len() {
                            all.remove(n);
                        }
                    });
                },
            ));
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
            Some(run) => failed(run),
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
            let id = id.clone();
            col = col.child(error_actions(&wb, move || Some(id.clone())));
        }
        if let (Some(change), Some(now)) = (change.filter(|change| change.added.is_none()), now)
            && now.trim_end() != change.before().trim_end()
        {
            any = true;
            let (keep, undo) = (wb.clone(), wb.clone());
            let (kept, undone) = ((file.clone(), id.clone()), (file.clone(), id.clone()));
            // Told as the agent's story tells an edit (idea A): who, what,
            // and the lines.
            let words = story_line(&change.by, change.before(), &now);
            let lines = crate::editor::diff::diff(change.before(), &now);
            col = col.child(
                change_card(
                    words,
                    &lines,
                    move || self::keep(&keep, &kept.0, &kept.1),
                    move || undo_change(&undo, &undone.0, &undone.1),
                )
                .mx(px(8.0))
                .mb(px(6.0))
                .rounded(px(6.0))
                .border(px(look::HAIRLINE))
                .border_color(p.line)
                .overflow_hidden(),
            );
        }
        any.then_some(col)
    })
    .into_element()
}

/// "Codex changed this cell · +3 −1", as the agent's story tells an edit.
pub(crate) fn story_line(by: &str, before: &str, now: &str) -> String {
    let (added, removed) = super::chat::story::line_changes(before, now);
    format!("{} · +{added} −{removed}", told(by, "changed"))
}

/// "Codex deleted this cell", as the agent's story tells it.
pub(crate) fn told(by: &str, did: &str) -> String {
    format!("{} {did} this cell", agent_name(by))
}

/// The agent's full name, as the rest of the pane says it: the daemon
/// names Claude Code "Claude" (Juanjose, 2026-12-13, Q1298).
pub(crate) fn agent_name(by: &str) -> &str {
    super::kind_of(&by.to_lowercase()).map_or(by, |kind| kind.name)
}

/// The line where `by` deleted a cell whose first line was `first`, told as
/// its story tells an edit (it read "Deleted by …" until 2026-12-13).
pub(crate) fn deleted_line(
    by: &str,
    first: &str,
    undo: impl Fn() + 'static,
    ok: impl Fn() + 'static,
) -> View {
    let p = palette();
    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .px(px(10.0))
        .py(px(4.0))
        .rounded(px(6.0))
        .border(px(look::HAIRLINE))
        .border_dashed()
        .border_color(p.line)
        .test_id("agent-deleted")
        .child(icon("delete", look::icon_small, p.faint))
        .child(widgets::small(told(by, "deleted"), p.faint))
        .child(
            widgets::line(first.to_owned())
                .flex_1()
                .font_family(look::mono_family)
                .text_size(move || px(look::small()))
                .text_color(p.faint),
        )
        .child(
            widgets::button("Undo", Some("edit.undo"), Kind::Plain, Size::Row)
                .test_id("agent-deleted-undo")
                .on_press(undo),
        )
        .child(
            widgets::button("OK", Some("check"), Kind::Plain, Size::Row)
                .test_id("agent-deleted-ok")
                .on_press(ok),
        )
}

/// Fix and Explain, under the error of the cell `id` names.
pub(crate) fn error_actions(wb: &Workbench, id: impl Fn() -> Option<String> + 'static) -> View {
    let id = std::rc::Rc::new(id);
    let ask = |fix: bool| {
        let (wb, id) = (wb.clone(), id.clone());
        move || {
            if let Some(id) = id() {
                ask_about_cell(&wb, &id, fix);
            }
        }
    };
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
                .on_press(ask(true)),
        )
        .child(
            widgets::button("Explain", Some("help"), Kind::Plain, Size::Row)
                .test_id("cell-explain")
                .tooltip(look::tip("Ask the agent what went wrong"))
                .on_press(ask(false)),
        )
}

/// Whether a run ended in an error, which Fix and Explain are about.
pub(crate) fn failed(run: &RunView) -> bool {
    run.finished && run.status.as_deref().is_some_and(|s| s != "ok")
        || run.outputs.iter().any(|o| o["output_type"] == "error")
}

/// What the agent did to a cell, `words`, and its lines, with Keep and Undo.
pub(crate) fn change_card(
    words: String,
    lines: &[crate::editor::diff::DiffLine],
    keep: impl Fn() + 'static,
    undo: impl Fn() + 'static,
) -> View {
    let p = palette();
    view()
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
                .child(widgets::small(words, p.muted).flex_1())
                .child(
                    widgets::button("Keep", Some("check"), Kind::Plain, Size::Row)
                        .test_id("agent-keep")
                        .on_press(keep),
                )
                .child(
                    widgets::button("Undo", Some("edit.undo"), Kind::Plain, Size::Row)
                        .test_id("agent-undo")
                        .on_press(undo),
                ),
        )
        .child(crate::editor::diff::rows(lines))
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
    wb.layout.open(crate::layout::RightTab::Ai);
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
            wb.clone().autosave_then(move |saved| {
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
        let close = look::close_button()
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
                            .border(px(look::HAIRLINE))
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

/// The two ways to ask about the whole notebook, each a new conversation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotebookAction {
    Explain,
    Improve,
}

impl NotebookAction {
    /// `page`: a Quarto page, whose changes wait in it unsaved.
    pub fn prompt(self, path: &str, page: bool) -> String {
        match self {
            Self::Explain if page => format!(
                "Explain this document: {path}. Describe its purpose, the analysis in chunk order, inputs, outputs, assumptions, and any limitations. Read its chunks with read_cells and what they last showed with get_outputs. This is read-only: do not edit files or run code."
            ),
            Self::Improve if page => format!(
                "Improve this document: {path}. First read its chunks with read_cells and explain the changes you propose. Make targeted, per-chunk changes using edit_cell so Sandhill shows each diff with Keep/Undo for the user to review; the document stays unsaved for them. Do not rewrite the whole document or change the file any other way. Preserve the analysis intent and existing results unless a change is explained. Do not run the analysis unless the user asks."
            ),
            Self::Explain => format!(
                "Explain this notebook: {path}. Describe its purpose, the analysis in cell order, inputs, outputs, assumptions, and any limitations. Use the attached file and its existing outputs. This is read-only: do not edit files or run code."
            ),
            Self::Improve => format!(
                "Improve this notebook: {path}. First inspect the attached notebook and explain the changes you propose. Make targeted, per-cell changes using edit_cell so Sandhill shows each diff with Keep/Undo for the user to review. Do not rewrite the whole notebook or replace the file with a new version. Preserve the analysis intent and existing results unless a change is explained. Do not run the analysis unless the user asks."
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

pub fn ask_about_notebook(wb: &Workbench, action: NotebookAction) {
    let Some(rel) = wb.open_file.get_untracked().filter(|r| !r.starts_with('/')) else {
        return;
    };
    if wb.notebook.with_untracked(|nb| {
        nb.as_ref()
            .is_none_or(|nb| nb.single_editor() && !nb.quarto_source())
    }) {
        return;
    }
    wb.layout.open(crate::layout::RightTab::Ai);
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
                        format!("{id} by {} ({:?} → {:?})", c.by, c.before(), now)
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
    use super::{NotebookAction, outputs_text, story_line, told};

    #[test]
    fn a_cells_change_reads_as_the_agents_story() {
        assert_eq!(
            story_line("Codex", "x <- 1\ny <- 2", "x <- 1\ny <- 3\nz <- 4\n"),
            "Codex changed this cell · +2 −1"
        );
        // The daemon's "Claude" is Claude Code, as everywhere else in the
        // pane (Juanjose, 2026-12-13, Q1298).
        assert_eq!(
            story_line("Claude", "a", "b"),
            "Claude Code changed this cell · +1 −1"
        );
        assert_eq!(told("Claude", "deleted"), "Claude Code deleted this cell");
        assert_eq!(told("Codex", "added"), "Codex added this cell");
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
        for page in [false, true] {
            let asked = NotebookAction::Improve.prompt("a.ipynb", page);
            assert!(asked.contains("edit_cell"));
        }
    }
}
