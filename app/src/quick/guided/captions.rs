//! “Add to Report…” under a figure of a Guide's notebook, and the captions
//! being written in the boxes it opens (`docs/design/ai-guide-plan.md`).
//!
//! The box shows in the figure's row, but is kept with the window: the row
//! is made again when its chunk runs again, an agent changes a cell, it
//! scrolls out and back or its tab is left. A figure that goes takes its box
//! along; what was typed is said then, and is in the box again when the
//! figure is back (Juanjose, 2026-12-25).

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use nsh_core::prelude::*;
use sandhill_proto::{AWAY_CHUNK, Call, DELETED_CHUNK, GuidedStatus, GuidedStepId};
use serde_json::Value;

use super::ai_work::load_figures;
use crate::look;
use crate::notebook::Shown;
use crate::welcome::widgets::{self, Kind, Size};
use crate::workbench::Workbench;

/// A figure of a notebook: the file in the project, the cell or chunk, and
/// which of the pictures under it.
#[derive(Clone, Debug, PartialEq)]
struct Figure {
    file: String,
    cell: String,
    picture: usize,
}

/// An open box.
#[derive(Clone, Copy, PartialEq)]
struct Draft {
    caption: Signal<String>,
    /// It had the keyboard when it was last on screen.
    typing: Signal<bool>,
    /// When its field last went from the screen.
    left: Signal<Option<Instant>>,
    adding: Signal<bool>,
    /// Its figure went, which has been said.
    gone: Signal<bool>,
}

impl Draft {
    /// Its field is made again in the place of one that had the keyboard a
    /// moment ago: too soon for anything else to have it.
    fn goes_on(self) -> bool {
        let left = self.left.get_untracked();
        self.typing.get_untracked()
            && left.is_some_and(|at| at.elapsed() < Duration::from_millis(100))
    }
}

/// The open boxes.
#[derive(Clone, Copy)]
pub(crate) struct Captions(Signal<Vec<(Figure, Draft)>>);

impl Default for Captions {
    fn default() -> Self {
        Self(signal(Vec::new()))
    }
}

impl Captions {
    pub(crate) fn clear(self) {
        self.0.set(Vec::new());
    }

    /// Chunks of `file` have other ids now, old then new.
    pub(crate) fn rename(self, file: &str, renames: &HashMap<&str, &str>) {
        let new = |figure: &Figure| {
            let here = figure.file == file;
            renames.get(figure.cell.as_str()).filter(|_| here).copied()
        };
        let moves =
            |all: &Vec<(Figure, Draft)>| all.iter().any(|(figure, _)| new(figure).is_some());
        if self.0.with_untracked(moves) {
            self.0.update(|all| {
                for (figure, _) in all {
                    if let Some(new) = new(figure).map(str::to_owned) {
                        figure.cell = new;
                    }
                }
            });
        }
    }

    /// The cells of `file` with an open box. Follows the boxes.
    pub(crate) fn cells(self, file: &str) -> HashSet<String> {
        self.0.with(|all| {
            let here = all.iter().filter(|(figure, _)| figure.file == file);
            here.map(|(figure, _)| figure.cell.clone()).collect()
        })
    }

    fn of(self, figure: &Figure) -> Option<Draft> {
        self.0.with(|all| {
            let found = all.iter().find(|(known, _)| known == figure);
            found.map(|(_, draft)| *draft)
        })
    }

    fn close(self, draft: Draft) {
        self.0.update(|all| all.retain(|(_, open)| *open != draft));
    }
}

fn pictures(outputs: &[Value]) -> usize {
    let picture = |output: &&Value| output["data"].get("image/png").is_some();
    outputs.iter().filter(picture).count()
}

/// `with` on what the open document shows under `cell`, and whether its run
/// goes on; `None` when it has no such cell, or nothing under it.
fn outputs_of<T>(wb: &Workbench, cell: &str, with: impl Fn(&[Value], bool) -> T) -> Option<T> {
    if cell.starts_with(DELETED_CHUNK) || cell.starts_with(AWAY_CHUNK) {
        return None;
    }
    let ran = wb.cell_runs.with(|runs| {
        let run = runs.get(cell)?;
        Some(with(&run.outputs, !run.finished))
    });
    wb.notebook.with(|nb| {
        let nb = nb.as_ref()?;
        if nb.quarto_source() {
            return ran;
        }
        let saved = nb.cells.iter().find(|known| known.id == cell)?;
        ran.or_else(|| Some(with(&saved.outputs, false)))
    })
}

/// The code that made what is under `cell`.
fn code_of(wb: &Workbench, cell: &str) -> String {
    let ran = wb
        .cell_runs
        .with_untracked(|runs| runs.get(cell)?.cell_code().cloned());
    ran.or_else(|| {
        wb.page.chunks.with_untracked(|chunks| {
            let chunk = chunks.iter().find(|chunk| chunk.id == cell);
            chunk.map(|chunk| chunk.code.clone())
        })
    })
    .or_else(|| wb.cell_source(cell))
    .unwrap_or_default()
}

/// Says the captions whose figures went from the open document. Follows
/// what it shows while a box is open.
pub(crate) fn say_gone(wb: &Workbench) {
    let Some(file) = wb.open_file.get() else {
        return;
    };
    let open = wb.guide.captions.0.get();
    if wb.notebook.with(Option::is_none) {
        return;
    }
    for (figure, draft) in open.iter().filter(|(figure, _)| figure.file == file) {
        let there = outputs_of(wb, &figure.cell, |outputs, runs| {
            runs || pictures(outputs) > figure.picture
        });
        let gone = there != Some(true);
        let caption = draft.caption.get_untracked();
        let caption = caption.trim();
        if gone && !draft.gone.get_untracked() && !caption.is_empty() {
            wb.notice.problem(format!(
                "The figure is gone, so its caption was not added to the report. It comes back with the figure: “{caption}”"
            ));
        }
        draft.gone.set(gone);
    }
}

/// “Add to Report…” or the open box for the figure `shown`, output `n` of
/// `cell`; `None` when it is no figure of a Guide's notebook.
pub(crate) fn figure_action(
    wb: &Workbench,
    shown: &Shown,
    cell: impl Fn() -> Option<String> + 'static,
    n: usize,
) -> Option<View> {
    let Shown::Plot { mime, value, .. } = shown else {
        return None;
    };
    if mime != "image/png" {
        return None;
    }
    // Only whether it is a Guide's: the rest of the AI's work draws nothing
    // here again.
    let guides = wb.clone();
    let file = computed(move || {
        let file = guides.open_file.get()?;
        let work = guides.guide.ai_work;
        work.with(|work| work.has_notebook(&file)).then_some(file)
    });
    file.with(Option::is_some).then_some(())?;
    let figure_wb = wb.clone();
    let figure = computed(move || {
        let (file, cell) = (file.get()?, cell()?);
        let picture = untracked(|| {
            outputs_of(&figure_wb, &cell, |outputs, _| {
                pictures(&outputs[..n.min(outputs.len())])
            })
        });
        let picture = picture.unwrap_or(0);
        Some(Figure {
            file,
            cell,
            picture,
        })
    });
    let captions = wb.guide.captions;
    let draft = computed(move || captions.of(&figure.get()?));
    let (wb, value) = (wb.clone(), value.clone());
    Some(view().child(dynamic(move || {
        let Some(draft) = draft.get() else {
            let wb = wb.clone();
            return widgets::button("Add to Report…", None, Kind::Plain, Size::Row)
                .test_id("guide-report-add")
                .on_press(move || {
                    let Some(figure) = figure.get_untracked() else {
                        return;
                    };
                    let draft = wb.in_window(|| Draft {
                        caption: signal(String::new()),
                        typing: signal(false),
                        left: signal(None),
                        adding: signal(false),
                        gone: signal(false),
                    });
                    captions.0.update(|all| all.push((figure, draft)));
                });
        };
        let field = element_ref();
        // At once, or keys pressed meanwhile would be lost.
        let goes_on = draft.goes_on();
        if draft.typing.get_untracked() && !goes_on {
            wb.keyboard_back(move || field.focus());
        }
        cleanup(move || draft.left.set(Some(Instant::now())));
        let missing = move || draft.caption.with(|words| words.trim().is_empty());
        let waits = move || missing() || draft.adding.get();
        let (wb, value) = (wb.clone(), value.clone());
        // Keep the caption controls in the figure's row. Quarto draws this
        // result in a block whose measured height may already be in use.
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .child(
                view().flex_1().min_w(px(0.0)).child(
                    widgets::on_escape(
                        widgets::field(draft.caption, "Figure caption"),
                        move || captions.close(draft),
                    )
                    .element_ref(&field)
                    .auto_focus(goes_on)
                    .on_focus(move || draft.typing.set(true))
                    .on_blur(move || draft.typing.set(false))
                    .h(move || px(look::control_row()))
                    .test_id("guide-report-caption"),
                ),
            )
            .child(
                widgets::button("Cancel", None, Kind::Plain, Size::Row)
                    .on_press(move || captions.close(draft)),
            )
            .child(
                widgets::button("Add Figure", None, Kind::Primary, Size::Row)
                    .test_id("guide-report-add-confirm")
                    .disabled(waits)
                    .style_when(waits, |style| style.opacity(0.5))
                    .on_press(move || {
                        if let Some(figure) = figure.get_untracked() {
                            add(&wb, &figure, draft, value.clone());
                        }
                    }),
            )
    })))
}

/// Adds the picture `value` of `figure` to the report. Its box closes once it
/// is there.
fn add(wb: &Workbench, figure: &Figure, draft: Draft, value: Value) {
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let near = wb.join(&figure.file);
    let item = crate::plot_window::Item::picture(
        "",
        "Notebook figure",
        "image/png",
        value,
        near.as_deref(),
    );
    let (notebook, code) = (figure.file.clone(), code_of(wb, &figure.cell));
    let caption = draft.caption.get_untracked();
    draft.adding.set(true);
    let wb = wb.clone();
    wb.clone().task(async move {
        let result = async {
            let png = crate::plot_window::original(&daemon, &item).await?;
            daemon
                .call::<()>(Call::GuideReportAdd {
                    project,
                    notebook,
                    caption,
                    code,
                    png,
                })
                .await?;
            Ok::<_, anyhow::Error>(())
        }
        .await;
        match result {
            Ok(()) => {
                wb.guide.captions.close(draft);
                // The words where the figure is: the report already written
                // lacks it.
                let written = wb.guided_analysis().is_some_and(|analysis| {
                    super::step(&analysis, GuidedStepId::Report)
                        .is_some_and(|step| step.status != GuidedStatus::NotRun)
                });
                wb.notice.notice(if written {
                    "Figure added. Write the report again to include it."
                } else {
                    "Figure added to the report"
                });
                wb.guided_report_outdated();
                load_figures(&wb);
            }
            Err(err) => {
                draft.adding.set(false);
                wb.notice
                    .problem(format!("Could not add the figure: {err:#}"));
            }
        }
    });
}
