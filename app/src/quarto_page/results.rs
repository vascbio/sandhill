//! What stands under each chunk of a Quarto page: its output box, as
//! today's cells draw it (inset 8 from each side, a 1-point border on its
//! sides and bottom, rounded at the bottom, no top border; the line colour,
//! the busy colour while it runs, red when it failed), made of nsh editor
//! blocks below the chunk's closing fence:
//!
//! - `<key>/change`: what the agent changed in the chunk, with Keep and
//!   Undo (`agent`), right under its lines.
//! - `<key>/run`: the run line, Run (Stop while it runs), then
//!   `#2  Output [5]  0.4s` in the code font, small and faint, and
//!   "edited since run"; at its right Ask AI and ⋯; a rerun hint beside Run if an older result has
//!   no clear owner; after ⌘↵, which of the page's lines ran. ⋯ at its
//!   right runs the chunks above or from here down, folds the results to
//!   this line, and clears them.
//! - `<key>/out/<n>`: each result, a block of its own (the plan's "one block
//!   per result"), so text streaming into one never draws a plot beside it
//!   again. Text and tables scroll in their own box past 480 points.
//! - `<key>/end`: Install under a missing package's error, Fix and Explain
//!   under any, and the box's bottom.
//! - `<key>/gone/<n>`: a chunk the agent deleted there, with Undo.
//!
//! nsh never measures a block: each is given a height, first worked out
//! from what it shows, then the height its content was drawn at, so a
//! block is corrected once (`Page::heights`).

use std::collections::HashMap;

use nsh_base::EditorBlock;
use nsh_core::element::desktop::{MenuItem, popup_menu};
use nsh_core::prelude::*;
use serde_json::Value;

use super::{Page, Span, agent, run_line_height, web};
use crate::agents::cell_ai;
use crate::look::{self, palette};
use crate::notebook::{self, Shown};
use crate::plot_image;
use crate::workbench::{RunView, Session, Workbench};

/// What a block of `key` holds.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Change,
    Run,
    Out(usize),
    End,
    /// The `n`th chunk the agent deleted, of all it did.
    Gone(usize),
}

fn block_id(key: u64, part: Part) -> SharedString {
    match part {
        Part::Change => format!("{key}/change"),
        Part::Run => format!("{key}/run"),
        Part::Out(n) => format!("{key}/out/{n}"),
        Part::End => format!("{key}/end"),
        Part::Gone(n) => format!("{key}/gone/{n}"),
    }
    .into()
}

fn parse_id(id: &str) -> Option<(u64, Part)> {
    let mut parts = id.split('/');
    let key = parts.next()?.parse().ok()?;
    let part = match (parts.next()?, parts.next()) {
        ("change", None) => Part::Change,
        ("run", None) => Part::Run,
        ("end", None) => Part::End,
        ("out", Some(n)) => Part::Out(n.parse().ok()?),
        ("gone", Some(n)) => Part::Gone(n.parse().ok()?),
        _ => return None,
    };
    Some((key, part))
}

/// The closing lines carried by the editor through the latest text edits.
pub(super) fn carried_closing_lines(wb: &Workbench) -> HashMap<u64, u32> {
    let Some((editor, _)) = wb.find.editor(0) else {
        return HashMap::new();
    };
    editor
        .block_lines()
        .into_iter()
        .filter_map(|(id, line)| match parse_id(&id) {
            Some((key, Part::Run)) => Some((key, line)),
            _ => None,
        })
        .collect()
}

/// The room under the box, before the next line of text.
const AFTER_BOX: f32 = 6.0;

/// The box's end with nothing in it: some room, then the bottom border.
const BOX_END: f32 = 5.0;

/// The blocks under every chunk, at the line its results stand under now.
/// Reads the chunks, their runs and the heights drawn.
pub(super) fn blocks(wb: &Workbench, page: &Page) -> Vec<EditorBlock> {
    let lines = page.closing_lines(wb);
    let heights = page.heights.get();
    let folded = page.folded.get();
    let live = page.live.blocks();
    // Figures whose caption is being written stay made out of view, as when
    // the page follows an agent: the keyboard and the caret stay there.
    let captioned = (wb.open_file.get()).map(|file| wb.guide.captions.cells(&file));
    let trusted = (wb.project).with(|p| p.as_ref().is_none_or(|p| p.trusted));
    let ids: HashMap<u64, String> = page
        .chunks
        .with(|c| c.iter().map(|c| (c.key, c.id.clone())).collect());
    let mut out = Vec::new();
    let drawn = |key: u64, part: Part, estimate: &dyn Fn() -> f32| {
        let id = block_id(key, part);
        let h = heights.get(&id).copied().unwrap_or_else(estimate);
        (id, px(h))
    };
    let gone = gone_places(wb, page);
    let line_height = look::control_row() + AFTER_BOX;
    // Above the first chunk, or in a page that has none left.
    for (n, _) in gone.iter().filter(|(_, at)| *at == 0) {
        let (id, height) = drawn(0, Part::Gone(*n), &|| line_height);
        let first = page.chunks.with(|chunks| chunks.first().cloned());
        // Its opening fence, where its closing one is now.
        let line = first.map_or(0, |chunk| {
            let close = lines.first().map_or(chunk.close, |(_, line)| *line);
            close.saturating_sub(chunk.close - chunk.open)
        });
        out.push(EditorBlock::above(id, line, height));
    }
    let cards = page.cards.get();
    wb.cell_runs.with(|runs| {
        for (at, (key, line)) in lines.into_iter().enumerate() {
            let run = ids.get(&key).and_then(|id| runs.get(id));
            let height = |part: Part, estimate: &dyn Fn() -> f32| {
                let (id, height) = drawn(key, part, estimate);
                EditorBlock::below(id, line, height)
            };
            if let Some(card) = cards.get(&key) {
                let rows = card.lines.len() as f32 * look::code_line();
                let change = look::control_row() + 6.0 + rows;
                out.push(height(Part::Change, &|| change));
            }
            out.push(height(Part::Run, &run_line_height));
            let captioned = (ids.get(&key).zip(captioned.as_ref()))
                .is_some_and(|(id, captioned)| captioned.contains(id));
            let outputs = run.map(|r| r.outputs.as_slice()).unwrap_or_default();
            for (n, output) in outputs.iter().enumerate() {
                let part = Part::Out(n);
                if !folded.contains(&key) {
                    let result = height(part, &|| estimate(output, trusted));
                    let figure = output["data"].get("image/png").is_some();
                    let keep = live.contains(&result.id) || captioned && figure;
                    out.push(result.keep(keep));
                } else if live.contains(&block_id(key, part)) {
                    // Folded away, but alive: without room.
                    let result = EditorBlock::below(block_id(key, part), line, px(0.0));
                    out.push(result.keep(true));
                }
            }
            out.push(height(Part::End, &|| BOX_END + AFTER_BOX));
            for (n, _) in gone.iter().filter(|(_, below)| *below == at + 1) {
                out.push(height(Part::Gone(*n), &|| line_height));
            }
        }
    });
    out.extend(page.pictures.blocks(wb, page));
    out
}

/// The chunks the agent deleted from this page, each with the place among
/// its chunks it goes back to, above that one.
fn gone_places(wb: &Workbench, page: &Page) -> Vec<(usize, usize)> {
    let file = wb.page_path();
    let gone = wb.agents.cell_ai.gone;
    gone.with(|all| {
        page.chunks.with(|chunks| {
            let here = all.iter().enumerate();
            here.filter(|(_, gone)| Some(&gone.file) == file.as_ref() && !gone.back)
                .map(|(n, gone)| (n, gone.place(chunks)))
                .collect()
        })
    })
}

/// A result's height before it is drawn: its rows for text (the code font
/// makes lines exact; wrapping is corrected once drawn), its size for a
/// plot (a narrow page is corrected once drawn), its rows for a table, one
/// line for the rest.
fn estimate(output: &Value, trusted: bool) -> f32 {
    let pad = 4.0;
    let line = look::code_line();
    let capped = |h: f32| h.min(look::OUTPUT_MAX_HEIGHT) + pad;
    match notebook::show(output) {
        Shown::Text(s) | Shown::Warning(s) | Shown::Error(s) => {
            capped(s.trim_end_matches('\n').split('\n').count().max(1) as f32 * line)
        }
        Shown::Plot {
            mime,
            value,
            display_size,
        } => plot_image::height(&mime, &value, display_size) + pad,
        Shown::Table(table) => {
            capped((table.rows.len() + 1) as f32 * look::dense_row() + line + look::control_row())
        }
        Shown::Page(_) => web::height(trusted) + pad,
        Shown::Note(_) => look::control_row() + pad,
    }
}

/// The content of `block`: what its id names, measured once drawn.
pub(super) fn block(wb: &Workbench, block: &EditorBlock) -> AnyElement {
    let Some((key, part)) = parse_id(&block.id) else {
        let picture = wb.page.pictures.block(wb, &block.id);
        return picture.unwrap_or_else(|| view().into_element());
    };
    let page = wb.page.clone();
    let content = match part {
        Part::Change => change(wb, &page, key),
        Part::Run => run_line(wb, &page, key).into_element(),
        Part::Out(n) => output(wb, &page, key, n),
        Part::End => end(wb, &page, key).into_element(),
        Part::Gone(n) => gone(wb, n),
    };
    measured(wb, block.id.clone(), content)
}

/// `content` at its own height in its block, which it reports once drawn
/// (nsh lays the block's content out at the block's height, so it is
/// measured inside, not as the block). Behind another tab or another
/// project the page is laid out with no size: that is no height of the
/// block's, and one kept at none would never be drawn again (Juanjose,
/// 2026-12-22).
fn measured(wb: &Workbench, id: SharedString, content: AnyElement) -> AnyElement {
    let (wb, heights) = (wb.clone(), wb.page.heights);
    view()
        .size_full()
        .relative()
        .child(
            view()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .right(px(0.0))
                .on_layout(move |b: &Bounds<Points>| {
                    if b.size.width.0 <= 0.0 {
                        return;
                    }
                    wb.page.pictures.wide(&wb, b.size.width.0);
                    let h = b.size.height.0;
                    let differs = heights
                        .with_untracked(|m| m.get(&id).is_none_or(|old| (old - h).abs() > 0.5));
                    if differs {
                        heights.update(|m| {
                            m.insert(id.clone(), h);
                        });
                    }
                })
                .child(content),
        )
        .into_element()
}

/// The id of the chunk with `key` now (it changes as unlabelled chunks
/// move), tracked.
fn chunk_id(page: &Page, key: u64) -> impl Fn() -> Option<String> + Clone + 'static {
    let chunks = page.chunks;
    move || chunks.with(|c| c.iter().find(|c| c.key == key).map(|c| c.id.clone()))
}

/// The chunk's id when its block is made, for test ids (`run-line-genes`).
fn named(page: &Page, key: u64) -> String {
    page.chunk(key).map_or_else(|| key.to_string(), |c| c.id)
}

/// The chunk's latest run, tracked.
fn run_of(wb: &Workbench, page: &Page, key: u64) -> impl Fn() -> Option<RunView> + Clone + 'static {
    let runs = wb.cell_runs;
    let id = chunk_id(page, key);
    move || {
        let id = id()?;
        runs.with(|r| r.get(&id).cloned())
    }
}

/// The box's sides, in the colour of how its chunk's run went.
fn sides(wb: &Workbench, page: &Page, key: u64) -> View {
    let p = palette();
    let run = run_of(wb, page, key);
    view()
        .mx(px(8.0))
        .border_l(px(1.0))
        .border_r(px(1.0))
        .border_color(move || match run() {
            Some(r) if !r.finished => p.running,
            Some(r) if matches!(r.status.as_deref(), Some(s) if s != "ok") => p.err,
            _ => p.line,
        })
}

/// What the agent changed in the chunk, with Keep and Undo.
fn change(wb: &Workbench, page: &Page, key: u64) -> AnyElement {
    let (cards, here) = (page.cards, wb.clone());
    let card = computed(move || cards.with(|all| all.get(&key).cloned()));
    let content = dynamic(move || {
        let (keep, undo) = (here.clone(), here.clone());
        card.get().map(|card| {
            cell_ai::change_card(
                card.words,
                &card.lines,
                move || agent::keep(&keep, key),
                move || agent::undo(&undo, key),
            )
        })
    });
    sides(wb, page, key).child(content).into_element()
}

/// The line where the agent deleted the `n`th of its deleted chunks.
fn gone(wb: &Workbench, n: usize) -> AnyElement {
    let (all, here) = (wb.agents.cell_ai.gone, wb.clone());
    let gone = computed(move || all.with(|all| all.get(n).cloned()));
    let content = dynamic(move || {
        let (undo, ok) = (here.clone(), here.clone());
        gone.get().map(|gone| {
            let (by, first) = (gone.by.clone(), gone.line().to_owned());
            let back = gone.clone();
            cell_ai::deleted_line(
                &by,
                &first,
                move || agent::put_back(&undo, &back),
                move || {
                    ok.agents.cell_ai.let_go(gone.uid);
                    ok.forget_change(&gone.file, gone.uid);
                },
            )
        })
    });
    view()
        .mx(px(8.0))
        .mb(px(AFTER_BOX))
        .child(content)
        .into_element()
}

/// The run line's button: Run, with a hint beside it when the chunk
/// `needs_rerun`, or Stop in its place while the chunk is `running`. A
/// double click on Run doesn't stop the run it began.
fn run_or_stop(
    running: Memo<bool>,
    needs_rerun: impl Fn() -> bool + 'static,
    run: impl Fn() + Clone + 'static,
    stop: impl Fn() + Clone + 'static,
) -> AnyElement {
    let p = palette();
    let button = move |icon: &str, label: &str| {
        let icon = crate::icons::icon(icon, look::icon_small, p.text);
        crate::window::button_with(Some(icon.into_element()), label, false)
    };
    dynamic(move || {
        let row = view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .min_w(px(0.0));
        if running.get() {
            return row.child(
                button("stop", "Stop")
                    .test_id("chunk-stop")
                    .on_press(crate::window::not_by_double_click(stop.clone())),
            );
        }
        row.child(
            button("run", "Run")
                .test_id("chunk-run")
                .on_press(run.clone()),
        )
        .child(needs_rerun().then(|| {
            text("Run this chunk again to get a result")
                .text_size(move || px(look::small()))
                .text_color(p.muted)
                .number_of_lines(1)
        }))
    })
    .into_element()
}

/// The run line: Run or Stop, the chunk's number, its run count, how its
/// run went, "edited since run", the rerun hint, and ⋯.
fn run_line(wb: &Workbench, page: &Page, key: u64) -> View {
    let p = palette();
    let run = run_of(wb, page, key);
    let chunks = page.chunks;
    let waiting = wb.waiting;
    let id = chunk_id(page, key);
    let running = {
        let (run, id) = (run.clone(), id.clone());
        computed(move || {
            run().is_some_and(|r| !r.finished)
                || id().is_some_and(|id| waiting.with(|w| w.iter().any(|q| q.cell == id)))
        })
    };
    let number = move || {
        chunks.with(|c| {
            c.iter()
                .position(|c| c.key == key)
                .map(|i| format!("#{}", i + 1))
                .unwrap_or_default()
        })
    };
    let caption = |words: Box<dyn Fn() -> String>| {
        text(words)
            .font_family(look::mono_family)
            .text_size(move || px(look::caption()))
            .text_color(p.faint)
            .number_of_lines(1)
    };
    let (run_wb, stop_wb) = (wb.clone(), wb.clone());
    let count = {
        let run = run.clone();
        move || {
            run()
                .map(|r| match r.execution_count {
                    Some(n) => format!("Output [{n}]"),
                    None => "Output".into(),
                })
                .unwrap_or_default()
        }
    };
    // The lines ⌘↵ ran, where they stand in the page now; none once they
    // were changed themselves.
    let lines = {
        let run = run.clone();
        move || {
            let Some(part) = run().and_then(|run| run.part) else {
                return String::new();
            };
            let here = chunks.with(|chunks| {
                let chunk = chunks.iter().find(|chunk| chunk.key == key)?;
                let (from, to) = super::code::lines_now(&part.code, &chunk.code, part.lines)?;
                Some((chunk.open + 2 + from, chunk.open + 2 + to))
            });
            match here {
                Some((from, to)) if from == to => format!("Line {from}"),
                Some((from, to)) => format!("Lines {from}–{to}"),
                None => String::new(),
            }
        }
    };
    // A running chunk counts its seconds on the one clock (Q1294); one
    // that doesn't run reads no clock.
    let status = {
        let run = run.clone();
        move || {
            let run = run();
            crate::cells::status_text(run.as_ref(), crate::cells::run_clock(run.as_ref()))
        }
    };
    let tone = {
        let run = run.clone();
        move || crate::cells::status_text(run().as_ref(), 0)
    };
    // The running mark before "running 12s" (Juanjose, 2026-12-07 and
    // 2026-12-13, `docs/design/static-running-mark-plan.md`); not while it
    // waits.
    let spinning = {
        let run = run.clone();
        computed(move || run().as_ref().is_some_and(crate::cells::spins))
    };
    // The chunk's code now, for "edited since run".
    let current = signal(String::new());
    effect(move || {
        let code = chunks.with(|c| c.iter().find(|c| c.key == key).map(|c| c.code.clone()));
        if let Some(code) = code {
            current.set(code);
        }
    });
    let (ran, busy) = (run.clone(), run.clone());
    let more = (wb.clone(), id.clone());
    let ask = wb.clone();
    let stored = wb.stored;
    let hidden = {
        let (run, folded) = (run.clone(), page.folded);
        computed(move || folded.with(|f| f.contains(&key)) && has_results(run().as_ref()))
    };
    let unfold = wb.clone();
    sides(wb, page, key).child(
        view()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .min_h(move || px(run_line_height()))
            .pl(px(8.0))
            .pr(px(6.0))
            .test_id(&format!("run-line-{}", named(page, key)))
            .child(run_or_stop(
                running,
                move || id().is_some_and(|id| stored.with(|s| s.rerun.contains(&id))),
                move || super::run_keys(&run_wb, &[key]),
                move || super::stop(&stop_wb),
            ))
            .child(caption(Box::new(number)))
            .child(caption(Box::new(count)))
            .child(caption(Box::new(lines)))
            .child(dynamic(move || {
                spinning
                    .get()
                    .then(|| look::motion::spinner(look::icon_small))
            }))
            .child(
                text(move || status().0)
                    .font_family(look::mono_family)
                    .text_size(move || px(look::caption()))
                    .number_of_lines(1)
                    .text_color(move || match tone().1 {
                        crate::cells::Tone::Busy => p.running,
                        crate::cells::Tone::Err => p.err,
                        crate::cells::Tone::Faint => p.faint,
                    }),
            )
            // "· edited since run", in the warning colour.
            .child(crate::editor::diff::edited_label(
                current,
                move || ran().and_then(|r| r.cell_code().cloned()),
                move || busy().is_some_and(|r| !r.finished),
            ))
            .child(dynamic(move || {
                let wb = unfold.clone();
                hidden.get().then(|| {
                    crate::viewers::bar_button(None, "Result folded")
                        .test_id("chunk-unfold")
                        .tooltip(look::tip("Show the result"))
                        .on_press(move || super::fold_result(&wb, key))
                })
            }))
            .child(view().flex_1())
            .child(
                look::icon_button("sparkle.ai", false, || false)
                    .test_id("chunk-ask")
                    .tooltip(look::tip("Ask AI"))
                    .on_press(move || {
                        ask.page.reread(&ask);
                        if let Some(chunk) = ask.page.chunk(key) {
                            crate::agents::ask_cell(&ask, &chunk.id);
                        }
                    }),
            )
            .child(
                look::icon_button("more", false, || false)
                    .test_id("chunk-more")
                    .tooltip(look::tip("More"))
                    .on_press(move || {
                        if let Some(id) = more.1() {
                            chunk_menu(&more.0, key, id);
                        }
                    }),
            ),
    )
}

/// Whether a run left anything to show under its line.
fn has_results(run: Option<&RunView>) -> bool {
    run.is_some_and(|run| !run.outputs.is_empty())
}

/// The chunk's ⋯.
fn chunk_menu(wb: &Workbench, key: u64, id: String) {
    let page = &wb.page;
    let first = page
        .chunks
        .with_untracked(|chunks| chunks.first().is_some_and(|chunk| chunk.key == key));
    let run = wb.cell_runs.with_untracked(|runs| runs.get(&id).cloned());
    let folded = page.folded.with_untracked(|folded| folded.contains(&key));
    let unowned = wb
        .stored
        .with_untracked(|stored| stored.rerun.contains(&id));
    let item = |label: &str, off: bool, chosen: Box<dyn Fn(&Workbench)>| {
        let wb = wb.clone();
        MenuItem::new(label)
            .disabled(off)
            .on_select(move || chosen(&wb))
    };
    drop(popup_menu(vec![
        item(
            "Run Chunks Above",
            first,
            Box::new(move |wb| super::run_span(wb, key, Span::Above)),
        ),
        item(
            "Run This Chunk and Below",
            false,
            Box::new(move |wb| super::run_span(wb, key, Span::Below)),
        ),
        MenuItem::separator(),
        item(
            if folded {
                "Unfold Result"
            } else {
                "Fold Result"
            },
            !folded && !has_results(run.as_ref()),
            Box::new(move |wb| super::fold_result(wb, key)),
        ),
        item(
            "Clear Result",
            run.is_none() && !unowned,
            Box::new(move |wb| super::clear(wb, vec![id.clone()])),
        ),
    ]));
}

/// Result `n` of the chunk with `key`, in its own box: past 480 points
/// text and tables scroll (the wheel moves on to the page at the box's
/// edge); plots are their own height.
fn output(wb: &Workbench, page: &Page, key: u64, n: usize) -> AnyElement {
    let run = run_of(wb, page, key);
    let ran = run.clone();
    // A web page is made anew only for another run, whatever else changes.
    let web = {
        let run = run.clone();
        computed(move || run().and_then(|r| web::Found::new(&r.run, r.outputs.get(n)?)))
    };
    let live = page.live.clone();
    let item = computed(move || run().and_then(|r| r.outputs.get(n).cloned()));
    let (pictures, pages) = (wb.pictures, wb.pages);
    let workbench = wb.clone();
    let chunks = page.chunks;
    let id = chunk_id(page, key);
    let body = dynamic(move || {
        let wb = workbench.clone();
        if let Some(found) = web.get() {
            return web::result(&wb, &live, block_id(key, Part::Out(n)), key, &found);
        }
        let Some(output) = item.get() else {
            return view().into_element();
        };
        match notebook::show(&output) {
            Shown::Table(table) => {
                let code = chunks
                    .with_untracked(|c| c.iter().find(|c| c.key == key).map(|c| c.code.clone()));
                let name = code.as_deref().and_then(notebook::html_table::shown_name);
                let open = match (wb.session.get(), name) {
                    (Session::Ready(session), Some(name)) => {
                        let label = format!("Open {name} in the Data Explorer");
                        Some(
                            crate::viewers::bar_button(Some("table"), &label)
                                .test_id("cell-open-data")
                                .on_press(move || {
                                    wb.side.data.open(&wb, session.clone(), vec![name.clone()]);
                                }),
                        )
                    }
                    _ => None,
                };
                view()
                    .gap(px(4.0))
                    .child(capped(crate::cells::output_table(table)))
                    .child(open)
                    .into_element()
            }
            plot @ Shown::Plot { .. } => {
                let run = ran.clone();
                let file = wb
                    .notebook
                    .with_untracked(|n| n.as_ref().map(|n| n.path.clone()));
                let add = crate::quick::guided::captions::figure_action(&wb, &plot, id.clone(), n);
                let drawn = crate::cells::plot_with_tools(
                    &wb,
                    plot,
                    move || run().map(|r| r.session).unwrap_or_default(),
                    file,
                );
                view()
                    .gap(px(look::GAP_4))
                    .child(drawn)
                    .children(add)
                    .into_element()
            }
            other => capped(crate::cells::render_output(other, pictures, pages)),
        }
    });
    sides(wb, page, key)
        .child(
            view()
                .px(px(12.0))
                .py(px(2.0))
                .test_id(&format!("result-{}-{n}", named(page, key)))
                .child(body),
        )
        .into_element()
}

/// At most 480 points of `content`, scrolling past that.
fn capped(content: AnyElement) -> AnyElement {
    scroll()
        .bounces(false)
        .max_h(px(look::OUTPUT_MAX_HEIGHT))
        .child(content)
        .into_element()
}

/// The box's end: Install under an error naming a missing package, Fix and
/// Explain under any error, then its bottom border with its rounded corners.
fn end(wb: &Workbench, page: &Page, key: u64) -> View {
    let p = palette();
    let run = run_of(wb, page, key);
    let id = chunk_id(page, key);
    let folded = page.folded;
    let install = wb.clone();
    let failed = {
        let run = run.clone();
        computed(move || {
            !folded.with(|folded| folded.contains(&key))
                && run().as_ref().is_some_and(cell_ai::failed)
        })
    };
    let ask = wb.clone();
    view().mb(px(AFTER_BOX)).child(
        view()
            .mx(px(8.0))
            .min_h(px(1.0))
            .border_l(px(1.0))
            .border_r(px(1.0))
            .border_b(px(1.0))
            .rounded_bl(px(look::RADIUS))
            .rounded_br(px(look::RADIUS))
            .border_color(move || match run() {
                Some(r) if !r.finished => p.running,
                Some(r) if matches!(r.status.as_deref(), Some(s) if s != "ok") => p.err,
                _ => p.line,
            })
            .pb(px(BOX_END - 1.0))
            .child(dynamic(move || {
                let id = id().filter(|_| !folded.with(|folded| folded.contains(&key)));
                id.map(|id| crate::missing_packages::cell_error(&install, &id))
            }))
            .child(dynamic(move || {
                let off = crate::agents::turned_off(&ask.agents.provider());
                (failed.get() && !off).then(|| {
                    let wb = ask.clone();
                    // As the chunk is now: what was typed is read first.
                    cell_ai::error_actions(&ask, move || {
                        wb.page.reread(&wb);
                        wb.page.chunk(key).map(|chunk| chunk.id)
                    })
                })
            })),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_ids_name_their_chunk_and_part() {
        for part in [
            Part::Change,
            Part::Run,
            Part::Out(0),
            Part::Out(12),
            Part::End,
            Part::Gone(2),
        ] {
            assert_eq!(parse_id(&block_id(7, part)), Some((7, part)));
        }
        assert_eq!(parse_id("7/out"), None);
        assert_eq!(parse_id("x/run"), None);
    }

    #[component]
    fn ChunkButton() -> impl IntoElement {
        let (running, started, stopped) = (signal(false), signal(0), signal(0));
        view()
            .child(run_or_stop(
                computed(move || running.get()),
                || false,
                move || {
                    started.update(|n| *n += 1);
                    running.set(true);
                },
                move || {
                    stopped.update(|n| *n += 1);
                    running.set(false);
                },
            ))
            .child(text(move || {
                format!("started {}, stopped {}", started.get(), stopped.get())
            }))
    }

    /// Stop ends a chunk at once, with no question.
    #[test]
    fn a_double_click_on_run_runs_the_chunk() {
        crate::window::double_click_tests::stops_only_when_meant::<ChunkButton>(
            "id:chunk-run",
            "id:chunk-stop",
        );
    }

    #[test]
    fn heights_before_drawing_follow_what_shows() {
        let line = look::code_line();
        let text =
            serde_json::json!({"output_type": "stream", "name": "stdout", "text": "a\nb\nc\n"});
        assert_eq!(estimate(&text, true), 3.0 * line + 4.0);
        // Long text stops at 480, and scrolls.
        let long = serde_json::json!({"output_type": "stream", "name": "stdout", "text": "x\n".repeat(400)});
        assert_eq!(estimate(&long, true), look::OUTPUT_MAX_HEIGHT + 4.0);

        // A picture's own size, at most as wide as plots are drawn, whether
        // the daemon keeps it or it is in the output.
        let plot = |value: Value, shown: Value| {
            let output = serde_json::json!({"output_type": "display_data",
                "data": {"image/png": value}, "metadata": {"image/png": shown}});
            estimate(&output, true) - 4.0
        };
        let none = || serde_json::json!({});
        let kept = |pixels: Value| serde_json::json!({"sandhill_blob": "ab", "pixels": pixels});
        let widest = look::PLOT_MAX_WIDTH;
        assert_eq!(plot(kept([500, 350].into()), none()), 350.0);
        assert_eq!(plot(kept([1400, 700].into()), none()), widest / 2.0);
        // One dimension given: the picture's own ratio says the other.
        let half = serde_json::json!({"width": 700});
        assert_eq!(plot(kept([1400, 700].into()), half), 350.0);
        // Kept by an older daemon, or not a size: a common plot's.
        assert_eq!(plot(kept(Value::Null), none()), 400.0);
        assert_eq!(plot(kept([0, 0].into()), none()), 400.0);
        let small = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
        assert_eq!(plot(small.into(), none()), 1.0);
    }
}
