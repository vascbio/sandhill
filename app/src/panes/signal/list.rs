//! The Signal tab's changed regions on screen (phase 2 of
//! `docs/design/done/genome-browser-plan.md`, section 5; drawing `step` in
//! `docs/design/ui/genome-browser/`): the Changed regions row under Open
//! regions, opened in the project's red with a small arrow up and closed
//! in its blue with one down; the band down every track on the region
//! chosen; and the list in the rest of the tab's height, its top edge
//! dragged as a pane's is, with All | Opened | Closed, the order, "3 of
//! 24,316" and ↑ ↓, on the data explorer's table, which draws only the
//! rows in sight.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};

use nsh_base::{
    DataTableAlign, DataTableCell, DataTableClasses, DataTableColumn, DataTableRange,
    DataTableRows, DataTableSelection, data_table,
};
use nsh_core::geometry::{Axis, Points};
use nsh_core::prelude::*;
use sandhill_proto::{SignalChange, SignalChangeFilter, SignalChangeOrder};

use super::SignalTab;
use super::changed::{LIST_LEAST, Listed};
use super::place;
use super::ui::{LABEL_W, colour_now, label_cell, row_frame};
use crate::look::columns::{Face, Sample};
use crate::look::{self, data, palette};
use crate::workbench::Workbench;

/// The project's opened and closed colours, as the Guide's tiles take
/// them: each colour in Light, its light shade in Dark (tracked).
pub fn change_colours(wb: &Workbench) -> (AdaptiveColor, AdaptiveColor) {
    let colours = wb
        .with_quick(|q| {
            q.analysis
                .as_ref()
                .map(crate::quick::guided::figure_options::project_colours)
        })
        .flatten()
        .unwrap_or_default();
    let hex = |code: &str, fallback: u32| {
        rgb(sandhill_proto::parse_colour(code).map_or(fallback, |c| c.as_u32())).to_hsla()
    };
    (
        AdaptiveColor::new(
            hex(&colours.higher, 0xe41a1c),
            hex(&colours.higher_light, 0xfb9a99),
        ),
        AdaptiveColor::new(
            hex(&colours.lower, 0x1f78b4),
            hex(&colours.lower_light, 0xa6cee3),
        ),
    )
}

/// The Changed regions row's height.
pub(super) fn changed_row_height() -> f64 {
    f64::from(look::row()) * 1.2
}

/// Changed regions: opened in the project's red with a small arrow up,
/// closed in its blue with one down; the arrows keep them apart from the
/// first group's blue and for colour-blind readers too (section 5).
pub(super) fn changed_row(wb: &Workbench, tab: &SignalTab, h: f64) -> View {
    let s = tab.inner();
    let (window, area) = (s.window, s.area);
    let (draw_wb, draw_tab) = (wb.clone(), tab.clone());
    let bars = canvas(move || {
        let Some(w) = window.get() else {
            return Painter::new();
        };
        let width = area.get().0;
        let (opened, closed) = change_colours(&draw_wb);
        let (opened, closed) = (colour_now(opened), colour_now(closed));
        let list = draw_tab.bars_in_view(&w);
        // Arrows while they stand apart; far out, the bars alone.
        let arrows = list.len() <= 400;
        let mut paint = Painter::new();
        let bar_y = (h * 0.62) as f32;
        for bar in list {
            let x0 = ((f64::from(bar.start) - w.start) / w.width * width).max(-2.0) as f32;
            let x1 = ((f64::from(bar.end) - w.start) / w.width * width).min(width + 2.0) as f32;
            let fill = if bar.opened { opened } else { closed };
            paint = paint
                .fill_color(fill)
                .fill_rect(x0, bar_y - 3.0, (x1 - x0).max(1.5), 6.0);
            if arrows {
                let mid = (x0 + x1) / 2.0;
                let (tip, base) = if bar.opened {
                    (bar_y - 11.0, bar_y - 5.0)
                } else {
                    (bar_y - 5.0, bar_y - 11.0)
                };
                paint = paint
                    .begin_path()
                    .move_to(mid - 4.0, base)
                    .line_to(mid + 4.0, base)
                    .line_to(mid, tip)
                    .close_path()
                    .fill();
            }
        }
        paint
    })
    .absolute()
    .top(px(0.0))
    .left(px(0.0))
    .size_full()
    .pointer_events(PointerEvents::None)
    .accessible(true)
    .label("Changed regions".to_string());
    row_frame(h, "signal-changed-regions")
        .child(
            label_cell(h).justify_center().child(
                text("Changed regions")
                    .text_size(move || px(look::label()))
                    .number_of_lines(1),
            ),
        )
        .child(view().flex_1().relative().overflow_hidden().child(bars))
}

/// The band on the region chosen, down every row, in the accent (the
/// accent marks only what is picked: the row and the band).
pub(super) fn band(tab: &SignalTab) -> impl IntoElement + use<> {
    let s = tab.inner();
    let (window, area, band) = (s.window, s.area, s.changes.band);
    dynamic(move || {
        let b = band.get()?;
        let w = window.get()?;
        if b.chromosome != w.chromosome {
            return None;
        }
        let width = area.get().0;
        let x0 = (f64::from(b.start) - w.start) / w.width * width;
        let x1 = (f64::from(b.end) - w.start) / w.width * width;
        if x1 < 0.0 || x0 > width {
            return None;
        }
        let (x0, x1) = (x0.max(0.0), x1.min(width));
        let tint = |a: f32| move || look::accent_a(a);
        Some(
            view()
                .absolute()
                .top(px(0.0))
                .bottom(px(0.0))
                .left(px(LABEL_W + x0 as f32 - 1.0))
                .w(px(((x1 - x0) as f32).max(2.0) + 2.0))
                .bg(tint(0.10))
                .border_l(px(1.0))
                .border_r(px(1.0))
                .border_color(tint(0.55))
                .pointer_events(PointerEvents::None)
                .test_id("signal-band"),
        )
    })
}

/// The list in the rest of the tab's height, with its edge; before Find
/// changed regions has run, the line saying so in its place.
pub(super) fn list_area(wb: &Workbench, tab: &SignalTab) -> View {
    let p = palette();
    let listed = tab.inner().changes.listed;
    let chip = words(wb).chip;
    let cut = cut_note(wb);
    let (wb, tab) = (wb.clone(), tab.clone());
    view()
        .flex_none()
        .test_id("signal-list-area")
        // CUT&RUN and CUT&Tag (drawn as `signal-own`, Q1188): the IgG's size
        // said, whether Find changed regions has run or not (phase 4).
        .children(cut.flatten().map(|line| note(line, p.muted)))
        .child(dynamic(move || match listed.get() {
            Listed::Ready(_) => Some(list(&wb, &tab)),
            Listed::NotRun if chip || cut.is_some() => Some(note(
                "Find changed regions hasn’t run yet. When it has, the peaks it finds gained and lost are listed here.",
                p.muted,
            )),
            Listed::NotRun => Some(note(
                "Find changed regions hasn’t run yet. When it has, its regions are listed here.",
                p.muted,
            )),
            Listed::Failed(error) => Some(note(&error, p.err)),
            Listed::Reading => Some(note("Reading the changed regions…", p.muted)),
            Listed::Idle => None,
        }))
}

/// A CUT&RUN or CUT&Tag analysis's line on its IgG: under each sample's
/// own size nf-core halves the IgG SEACR compares with, and the Signal
/// draws it at its own size (Q1188). Empty for a spike-in run or no IgG.
fn cut_note(wb: &Workbench) -> Option<Option<&'static str>> {
    wb.with_quick_untracked(|q| {
        let analysis = q.analysis.as_ref()?;
        let chip = analysis.chip().filter(|chip| chip.method.is_cut())?;
        let assignments = analysis
            .reads
            .as_ref()
            .and_then(|reads| reads.atac.as_ref())
            .map(|atac| atac.assignments.as_slice())
            .unwrap_or_default();
        let igg = assignments.iter().any(|row| row.is_control());
        // Input DNA: MACS2 found the peaks (Q1229); nf-core still halves
        // the control's track, which is drawn back at its own size.
        let input = sandhill_proto::CutCaller::of(assignments)
            == Some(sandhill_proto::CutCaller::Macs2);
        Some((chip.spike_in == sandhill_proto::ChipSpikeIn::None && igg).then_some(if input {
            "MACS2 compared each sample with its Input DNA. The Input DNA is drawn here at its own size, on the samples’ scale."
        } else {
            "SEACR compared each sample with half its IgG’s signal, nf-core’s default when samples are scaled by their own size. The IgG is drawn here at its own size, on the samples’ scale."
        }))
    })
    .flatten()
}

/// Opened and closed, or ChIP-seq's gained and lost, for the analysis in
/// front.
fn words(wb: &Workbench) -> sandhill_proto::RegionWords {
    wb.with_quick_untracked(|q| q.analysis.as_ref().map(|a| a.kind.region_words()))
        .flatten()
        .unwrap_or_default()
}

fn note(said: &str, colour: AdaptiveColor) -> View {
    view()
        .px(px(look::PANE_PAD_X))
        .py(px(look::GAP_8))
        .border_t(px(look::HAIRLINE))
        .border_t_color(palette().line)
        .test_id("signal-list-note")
        .child(
            text(said.to_string())
                .text_size(move || px(look::small()))
                .text_color(colour)
                .select_text(),
        )
}

/// The list's top edge: dragged up and down, as a pane's edge is.
fn edge(tab: &SignalTab) -> View {
    let changes = &tab.inner().changes;
    let (height, area) = (changes.height, tab.inner().area);
    let from = std::rc::Rc::new(std::cell::Cell::new(0.0f64));
    let (start, moving) = (from.clone(), from);
    let line = view()
        .rounded(px(1.0))
        .bg(look::accent_mark)
        .opacity(0.0)
        .group_hover(|s| s.opacity(0.8))
        .group_active(|s| s.opacity(0.8))
        .h(px(2.0))
        .w(relative(0.4));
    let handle = nsh_base::resize_handle()
        .axis(Axis::Vertical)
        .accessibility_label("Changed regions list's height")
        .on_drag_start(move || start.set(height.get_untracked()))
        .on_drag_move(move |by: &Points| {
            // The tracks keep room for a few rows.
            let most = (moving.get() + area.get_untracked().1 - 160.0).max(LIST_LEAST);
            height.set((moving.get() - f64::from(by.0)).clamp(LIST_LEAST, most));
        })
        .on_drag_end(move |_: &Points| {})
        .child(line);
    view()
        .relative()
        .flex_none()
        .h(px(0.0))
        .w_full()
        .z_index(2)
        .test_id("signal-list-edge")
        .child(
            view()
                .absolute()
                .left(px(0.0))
                .right(px(0.0))
                .top(px(0.0))
                .h(px(0.0))
                .child(handle),
        )
}

/// The list: its header and the table.
fn list(wb: &Workbench, tab: &SignalTab) -> View {
    let changes = &tab.inner().changes;
    let height = changes.height;
    view()
        .flex_none()
        .h(move || px(height.get() as f32))
        .border_t(px(look::HAIRLINE))
        .border_t_color(palette().line)
        .child(edge(tab))
        .child(header(wb, tab))
        .child(table(wb, tab))
}

/// "Changed regions", All | Opened | Closed (Gained | Lost for ChIP-seq),
/// the order, "3 of 24,316"
/// and ↑ ↓.
fn header(wb: &Workbench, tab: &SignalTab) -> View {
    let p = palette();
    let changes = &tab.inner().changes;
    let (filter, order, picked, listed) = (
        changes.filter,
        changes.order,
        changes.picked,
        changes.listed,
    );
    let w = words(wb);
    let shown = |label: &'static str, which: SignalChangeFilter, id: &'static str| {
        let (wb, tab) = (wb.clone(), tab.clone());
        view()
            .test_id(id)
            .on_press(move || tab.set_filter(&wb, which))
            .child(dynamic(move || look::tab(label, filter.get() == which)))
    };
    let (order_wb, order_tab) = (wb.clone(), tab.clone());
    let (up_wb, up_tab, down_wb, down_tab) = (wb.clone(), tab.clone(), wb.clone(), tab.clone());
    view()
        .flex_row()
        .items_center()
        .flex_none()
        .h(move || px(look::row()))
        .px(px(look::PANE_PAD_X))
        .gap(px(look::GAP_8))
        .test_id("signal-list-header")
        .child(
            text("Changed regions")
                .text_size(move || px(look::label()))
                .font_weight(FontWeight::SEMIBOLD)
                .number_of_lines(1),
        )
        .child(
            look::capsule(look::tab_track())
                .flex_none()
                .child(shown("All", SignalChangeFilter::All, "signal-list-all"))
                .child(shown(
                    w.up_title(),
                    SignalChangeFilter::Opened,
                    "signal-list-opened",
                ))
                .child(shown(
                    w.down_title(),
                    SignalChangeFilter::Closed,
                    "signal-list-closed",
                )),
        )
        // The order, one click from the other (question GB4).
        .child(dynamic(move || {
            let now = order.get();
            let (said, other, tip) = match now {
                SignalChangeOrder::Biggest => (
                    "Biggest change first",
                    SignalChangeOrder::Certain,
                    "Show the most certain first",
                ),
                SignalChangeOrder::Certain => (
                    "Most certain first",
                    SignalChangeOrder::Biggest,
                    "Show the biggest change first",
                ),
            };
            let (wb, tab) = (order_wb.clone(), order_tab.clone());
            Some(
                crate::viewers::bar_button(None, said)
                    .tooltip(look::tip(tip))
                    .test_id("signal-list-order")
                    .on_press(move || tab.set_order(&wb, other)),
            )
        }))
        .child(view().flex_1())
        .child(dynamic(move || {
            let Listed::Ready(head) = listed.get() else {
                return None;
            };
            let said = match picked.get() {
                Some(at) => format!(
                    "{} of {}",
                    place::grouped(u64::from(at) + 1),
                    place::grouped(u64::from(head.total))
                ),
                None => format!(
                    "{} {}",
                    place::grouped(u64::from(head.total)),
                    match (head.total == 1, head.words.chip) {
                        (true, false) => "region",
                        (false, false) => "regions",
                        (true, true) => "peak",
                        (false, true) => "peaks",
                    }
                ),
            };
            Some(
                text(said)
                    .text_size(move || px(look::small()))
                    .text_color(p.muted)
                    .tabular_nums()
                    .number_of_lines(1)
                    .test_id("signal-list-count"),
            )
        }))
        .child(
            look::icon_button("arrow.up", false, || false)
                .label("Previous region".to_string())
                .tooltip(look::tip("Previous region (↑)"))
                .test_id("signal-list-up")
                .on_press(move || up_tab.step(&up_wb, -1)),
        )
        .child(
            look::icon_button("arrow.down", false, || false)
                .label("Next region".to_string())
                .tooltip(look::tip("Next region (↓)"))
                .test_id("signal-list-down")
                .on_press(move || down_tab.step(&down_wb, 1)),
        )
}

/// A column's key, its title, the least it is wide, and how its text is
/// drawn.
type Drawn = (&'static str, &'static str, f32, fn(Face) -> Face);

const COLUMNS: [Drawn; 7] = [
    ("change", "Change", 104.0, |face| face),
    ("fold", "Fold change", 104.0, |face| face),
    ("padj", "Adjusted p", 118.0, |face| face),
    ("region", "Region", 250.0, |face| face),
    ("width", "Width (bases)", 104.0, |face| face),
    ("gene", "Nearest gene", 168.0, Face::italic),
    ("where", "Where", 160.0, |face| face),
];

/// The cells' text (`table`).
fn face() -> Face {
    Face::sized(look::label()).digits()
}

/// As wide as the titles and the rows first read need (Juanjose,
/// 2026-12-26); the rows scrolled to later move nothing.
fn columns(sample: &Sample<&'static str>) -> Vec<DataTableColumn> {
    COLUMNS
        .map(|(key, title, least, drawn)| {
            let mut widest = sample.widest(drawn(face()), &key).unwrap_or_default();
            if key == "change" {
                let arrow = look::columns::words();
                widest += arrow.width("▲").max(arrow.width("▼")) + look::GAP_4;
            }
            let title_w = Face::sized(look::label()).width(title);
            let mut c = DataTableColumn::default();
            c.key = key.into();
            c.title = Some(title.into());
            c.width = Some(px((widest.max(title_w) + 2.0 * look::GAP_6)
                .ceil()
                .max(least)));
            c.align = match key {
                "fold" | "padj" | "width" => DataTableAlign::End,
                _ => DataTableAlign::Start,
            };
            c.grow = (key == "where").then_some(1.0);
            c
        })
        .to_vec()
}

/// What the cells of `key`'s column say.
fn said<'r>(
    key: &str,
    rows: &'r [SignalChange],
    w: sandhill_proto::RegionWords,
) -> Vec<Cow<'r, str>> {
    let say = |of: &dyn Fn(&'r SignalChange) -> Cow<'r, str>| rows.iter().map(of).collect();
    match key {
        "change" => say(&|r| {
            Cow::Borrowed(if r.fold > 0.0 {
                w.up_title()
            } else {
                w.down_title()
            })
        }),
        "fold" => say(&|r| place::fold_said(r.fold).into()),
        "padj" => say(&|r| place::padj_said(r.padj).into()),
        "region" => say(&|r| place::place_said(&r.chromosome, r.start, r.end).into()),
        "width" => say(&|r| place::grouped(u64::from(r.end.saturating_sub(r.start))).into()),
        "gene" => say(&|r| Cow::Borrowed(&r.gene)),
        _ => say(&|r| Cow::Borrowed(&r.place)),
    }
}

/// The rows kept, as the table's cells.
fn cells(rows: &[SignalChange], w: sandhill_proto::RegionWords) -> DataTableRows {
    (COLUMNS.iter()).fold(DataTableRows::new(rows.len()), |cells, (key, ..)| {
        cells.texts(key, said(key, rows, w))
    })
}

fn classes() -> DataTableClasses {
    let mut style = DataTableClasses::default();
    style.header_cell = Some(format!("px-[{}px]", look::GAP_6).into());
    style.cell = Some(format!("px-[{}px] tabular-nums", look::GAP_6).into());
    style.row_selected = Some(data::accent_fill(data::SELECTED).into());
    style.cell_selected = Some(data::accent_fill(data::SELECTED).into());
    style
}

/// The rows, on the data explorer's table: a press chooses a row, and the
/// view goes to it; ↑ and ↓ are the tab's (`ui::bind_keys`).
fn table(wb: &Workbench, tab: &SignalTab) -> View {
    let p = palette();
    let changes = &tab.inner().changes;
    let (listed, block, picked, grid, keys, inside) = (
        changes.listed,
        changes.block,
        changes.picked,
        changes.grid,
        changes.table_keys,
        changes.in_table,
    );
    let grid_box = element_ref();
    grid_box.on_focus_in(move || inside.set(true));
    grid_box.on_focus_out(move || inside.set(false));
    let (rows_wb, rows_tab) = (wb.clone(), tab.clone());
    let (pick_wb, pick_tab) = (wb.clone(), tab.clone());
    let colours_wb = wb.clone();
    let w = words(wb);
    let sample = RefCell::new(Sample::default());
    let generation = Cell::new(0);
    let grid_view = data_table()
        .component_ref(&grid)
        .test_id("signal-list")
        .size_full()
        .columns(move || {
            let mut sample = sample.borrow_mut();
            block.with(|b| {
                let Some(b) = b else { return };
                // Another filter or order, or the step ran again.
                if generation.replace(b.generation) != b.generation {
                    sample.other_rows();
                }
                for (key, _, _, drawn) in COLUMNS {
                    sample.read(drawn(face()), key, said(key, &b.rows, w));
                }
                sample.read_all();
            });
            columns(&sample)
        })
        .row_count(move || match listed.get() {
            Listed::Ready(head) => Some(head.total),
            _ => Some(0),
        })
        .data(move || block.with(|b| b.as_ref().map(|b| cells(&b.rows, w)).unwrap_or_default()))
        .data_start(move || block.with(|b| b.as_ref().map_or(0, |b| b.offset)))
        .row_height(move || px(look::dense_row()))
        .font_family(|| Some(SharedString::from(look::UI_FONT)))
        .font_size(move || px(look::label()))
        .row_selectable(true)
        .column_selectable(false)
        .cell_selectable(false)
        .loop_selection(false)
        .row_header(Some(false))
        .movable_columns(false)
        .stripe(true)
        .classes(classes)
        .selection(move || {
            picked.get().map(|row| {
                let mut s = DataTableSelection::default();
                s.row = Some(row);
                s
            })
        })
        .on_selection_change(move |now: &Option<DataTableSelection>| {
            if let Some(row) = now.and_then(|s| s.row)
                && pick_tab.inner().changes.picked.get_untracked() != Some(row)
            {
                pick_tab.pick(&pick_wb, row);
            }
        })
        .on_focus_change(move |focused: &bool| keys.set(*focused))
        .on_visible_rows_change(move |range: &DataTableRange| {
            rows_tab.want_rows(&rows_wb, range.start, range.end)
        })
        // Every cell drawn here: the change with its arrow in the
        // project's colours, numbers at the end, the gene in italics.
        .render_cell(move |cell: &DataTableCell| {
            let said = text(cell.text.to_string())
                .text_size(move || px(look::label()))
                .text_color(p.text)
                .tabular_nums()
                .number_of_lines(1);
            let line = view()
                .flex_row()
                .items_center()
                .size_full()
                .min_w(px(0.0))
                .gap(px(look::GAP_4));
            match cell.key.as_ref() {
                "change" => {
                    let opened = cell.text.as_ref() == w.up_title();
                    let (up, down) = change_colours(&colours_wb);
                    line.child(
                        text(if opened { "▲" } else { "▼" })
                            .text_size(move || px(look::small()))
                            .text_color(if opened { up } else { down }),
                    )
                    .child(said)
                }
                "fold" | "padj" | "width" => line.justify_end().child(said),
                "gene" => line.child(said.italic()),
                _ => line.child(said),
            }
        })
        .accessibility_label(Some(SharedString::from("Changed regions")));
    view()
        .element_ref(&grid_box)
        .flex_1()
        .min_h(px(0.0))
        .w_full()
        .relative()
        .child(grid_view)
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;
    use std::sync::Mutex;

    use nsh_testing::Headless;
    use sandhill_proto::SignalChange;

    use super::super::changed::{Block, Head};
    use super::*;

    static PICKED: Mutex<Option<u32>> = Mutex::new(None);

    /// 200 made-up regions of the human chr19, REGION000 on, in a list of
    /// 300 points, with buttons for the ↑ and ↓ of the tab.
    #[component]
    fn Regions() -> impl IntoElement {
        let (wb, tab) = (Workbench::new("local".into()), SignalTab::new());
        let rows: Vec<SignalChange> = (0..200)
            .map(|n| SignalChange {
                id: format!("chr19:{n}000-{n}500"),
                chromosome: "chr19".into(),
                start: n * 1000,
                end: n * 1000 + 500,
                fold: 2.0,
                padj: 0.01,
                gene: format!("REGION{n:03}"),
                place: "Promoter".into(),
                distance: None,
            })
            .collect();
        let changes = &tab.inner().changes;
        changes.listed.set(Listed::Ready(Rc::new(Head {
            total: 200,
            ..Head::default()
        })));
        changes.block.set(Some(Block {
            generation: 0,
            offset: 0,
            rows: Rc::new(rows),
        }));
        let picked = changes.picked;
        effect(move || *PICKED.lock().unwrap() = picked.get());
        let key = |id: &str, by: i64| {
            let (wb, tab) = (wb.clone(), tab.clone());
            let button = view().w(px(20.0)).h(px(20.0)).test_id(id);
            button.on_press(move || tab.step(&wb, by))
        };
        let list = view().w(px(900.0)).h(px(300.0)).child(table(&wb, &tab));
        view()
            .child(key("up", -1))
            .child(key("down", 1))
            .child(list)
    }

    fn top(app: &Headless, row: u32) -> f32 {
        let gene = format!("text:REGION{row:03}");
        app.screen()
            .layout(&gene)
            .unwrap()
            .unwrap()
            .bounds
            .origin
            .y
            .0
    }

    /// Pressing a region that shows leaves the list where it is, and ↑ and ↓
    /// past an end move it by one row (Juanjose, 2026-12-23): each brought
    /// the row chosen to the top.
    #[test]
    fn a_press_on_a_region_that_shows_leaves_the_list_where_it_is() {
        let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Regions>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(1000.0), px(400.0));
        let mut app = Headless::start(config).unwrap();
        app.wait_for("text:REGION003").unwrap();
        let row = look::dense_row();
        assert_eq!(top(&app, 3) - top(&app, 2), row);
        // Ten rows and a part of one down.
        let first = top(&app, 0);
        let start = row * 10.0 + 9.0;
        app.wheel("text:REGION003", point(px(0.0), px(start)))
            .unwrap();
        let at = top(&app, 14);
        assert_eq!(at, first + row * 14.0 - start);
        let rows = (300.0 - (first - top_of_list(&app))) / row;
        let last = (start / row + rows).floor() as u32 - 1;
        for region in [14, 11, last, 16] {
            app.press(&format!("text:REGION{region:03}")).unwrap();
            assert_eq!(*PICKED.lock().unwrap(), Some(region));
            assert_eq!(top(&app, 14), at, "after {region}");
        }
        app.press(&format!("text:REGION{last:03}")).unwrap();
        let mut before = top(&app, last);
        for step in 1..=4 {
            app.press("id:down").unwrap();
            assert_eq!(*PICKED.lock().unwrap(), Some(last + step));
            let moved = before - top(&app, last);
            assert!((0.0..=row + 0.5).contains(&moved), "{step}: {moved}");
            before = top(&app, last);
        }
        assert!(first + last as f32 * row - before - start > row * 2.0);
        for _ in 0..3 {
            app.press("id:up").unwrap();
            assert_eq!(top(&app, last), before);
        }
    }

    /// Where the list's first row would be at its start: under its names.
    fn top_of_list(app: &Headless) -> f32 {
        let list = app.screen().layout("id:signal-list").unwrap().unwrap();
        list.bounds.origin.y.0
    }

    /// The widest there are of each: an unplaced piece of the human genome,
    /// the smallest p-value kept, a gene named after its place.
    #[component]
    fn Widest() -> impl IntoElement {
        let (wb, tab) = (Workbench::new("local".into()), SignalTab::new());
        let region = |fold: f64, padj: f64, chromosome: &str| SignalChange {
            chromosome: chromosome.into(),
            start: 111_894_402,
            end: 111_997_777,
            fold,
            padj,
            gene: "ENSG00000289901.2-AS1-DT".into(),
            place: "Distal intergenic, 100 kb or more".into(),
            ..SignalChange::default()
        };
        let changes = &tab.inner().changes;
        changes.listed.set(Listed::Ready(Rc::new(Head {
            total: 2,
            ..Head::default()
        })));
        changes.block.set(Some(Block {
            generation: 1,
            offset: 0,
            rows: Rc::new(vec![
                region(20.0, 0.0, "chr14_GL000009v2_random"),
                region(-1.0, 3e-212, "chr1"),
            ]),
        }));
        view().w(px(2000.0)).h(px(300.0)).child(table(&wb, &tab))
    }

    #[test]
    fn the_list_cuts_nothing_at_any_size() {
        crate::quick::guided::whole_tables::nothing_cut(&["id:signal-list"], || {
            let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Widest>());
            config.environment.os = nsh_core::platform::Os::MacOs;
            config.viewport = nsh_core::geometry::size(px(2000.0), px(400.0));
            config
        });
    }
}
