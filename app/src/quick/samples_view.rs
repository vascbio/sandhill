//! Your samples as today's Guide draws it (`app/src/view/quick/differential.rs`,
//! `render_guided_samples` and the sample table; `docs/decisions/window.md`,
//! Your samples): a summary line, the table with a Keep tick per sample
//! and a column per factor (its menu renames it, opens Levels… and removes
//! it; each cell picks the sample's level), + Factor (the sheet's columns,
//! Combine Factors…, New Factor…), the panel below the table, and the
//! cards for the sample sheet, gene symbols and Open as Table.

use std::rc::Rc;

use nsh_core::element::desktop::{MenuItem, popup_menu, popup_menu_at};
use nsh_core::keymap::{OverFocused, When};
use nsh_core::prelude::*;
use nsh_core::{TouchEvent, TouchPhase};
use sandhill_proto::{QuickCardTable, QuickFactor, QuickFrom};

use super::{
    FactorChoice, FillNames, LevelName, SampleEdit, SampleSelection, assignments, combined_factor,
    factor_choices, left_out, level_counts, level_name, sheet_factor_columns, summary_text,
};
use crate::icons::icon;
use crate::look;
use crate::quick::guided::{count, reads::view::sideways};
use crate::quick::view::{GUIDE_FORM_FIELD, gp, line, small_button};
use crate::quick::{Edit, Quick, factors, sheet_columns};
use crate::welcome::widgets::{self, Kind, Tip as _};
use crate::workbench::Workbench;

/// An explored table's sample list scrolls after this many (Your samples'
/// rows grow with the Guide's page: Juanjose, 2026-12-14).
const VISIBLE_EXPLORED_SAMPLE_ROWS: usize = 12;

/// A sample, and for single-cell its cells and genes.
pub type SampleRow = (String, Option<(u64, u64)>);

/// Your samples as a copy gives it (Juanjose, 2026-12-16): the column
/// names, then each sample with its row. Its rows are picked by a click
/// and its columns moved by a drag (Q1360, Q1362), so it copies whole rows
/// where the steps' other tables select their text (`guided::copying`).
pub(super) struct CopiedSamples {
    names: Vec<String>,
    rows: Vec<(String, Vec<String>)>,
}

impl CopiedSamples {
    /// The columns shown: Keep when the table has it (`keep` says whether
    /// a sample is kept), the sample, each factor's level (empty while
    /// unassigned, as a missing value), and single-cell's counts.
    pub(super) fn new(
        rows: &[SampleRow],
        factors: &[QuickFactor],
        keep: Option<&dyn Fn(&str) -> bool>,
        single_cell: bool,
    ) -> Self {
        let mut names: Vec<String> = Vec::new();
        names.extend(keep.map(|_| "Keep".to_string()));
        names.push("Sample".into());
        names.extend(factors.iter().map(|f| f.name.clone()));
        if single_cell {
            names.extend(["Cells".to_string(), "Genes".to_string()]);
        }
        let levels: Vec<_> = factors.iter().map(assignments).collect();
        let rows = rows
            .iter()
            .map(|(sample, metrics)| {
                let mut row: Vec<String> = Vec::with_capacity(names.len());
                row.extend(keep.map(|kept| if kept(sample) { "Yes" } else { "No" }.to_string()));
                row.push(sample.clone());
                row.extend(levels.iter().map(|of| {
                    of.get(sample.as_str())
                        .map(|level| level.to_string())
                        .unwrap_or_default()
                }));
                if single_cell {
                    let (cells, genes) = metrics.unzip();
                    row.extend([cells, genes].map(|n| n.map(count).unwrap_or_default()));
                }
                (sample.clone(), row)
            })
            .collect();
        Self { names, rows }
    }

    /// The rows of `samples`, without the column names.
    pub(super) fn picked(&self, samples: &[String]) -> Option<String> {
        let rows: Vec<Vec<String>> = self
            .rows
            .iter()
            .filter(|(sample, _)| samples.contains(sample))
            .map(|(_, row)| row.clone())
            .collect();
        (!rows.is_empty()).then(|| sandhill_daemon::tables::copy_text(&rows).ok())?
    }

    /// Every row under the column names.
    pub(super) fn whole(&self) -> Option<String> {
        let rows: Vec<Vec<String>> = std::iter::once(self.names.clone())
            .chain(self.rows.iter().map(|(_, row)| row.clone()))
            .collect();
        sandhill_daemon::tables::copy_text(&rows).ok()
    }
}

/// A press anywhere in the project's window gives ⌘C back; on a row of the
/// table, the press that ends there takes it again (`shell.rs`).
pub fn pressed(wb: &Workbench, touch: &TouchEvent) {
    if touch.phase == TouchPhase::Start && wb.guide.samples_keys.get_untracked() {
        wb.guide.samples_keys.set(false);
    }
}

fn to_clipboard(text: Option<String>) {
    if let Some(text) = text {
        drop(set_clipboard_text(text));
    }
}

/// The table's right-click menu: the rows picked, or all of it.
fn copy_menu(copied: &Rc<CopiedSamples>, samples: Vec<String>, at: Point<Points>) {
    let (some, all) = (copied.clone(), copied.clone());
    drop(popup_menu_at(
        vec![
            MenuItem::new("Copy")
                .shortcut("mod+c")
                .disabled(samples.is_empty())
                .on_select(move || to_clipboard(some.picked(&samples))),
            MenuItem::new("Copy Whole Table").on_select(move || to_clipboard(all.whole())),
        ],
        at,
    ));
}

fn sample_count(count: usize) -> String {
    if count == 1 {
        "1 sample".into()
    } else {
        format!("{count} samples")
    }
}

fn note(s: impl Into<String>) -> Text {
    line(s, gp().muted)
}

/// A panel's card: its bold title with Done beside it.
fn panel_card(title: &str, done: View) -> View {
    let p = gp();
    view()
        .items_start()
        .gap(px(look::GAP_4))
        .p(px(look::GAP_8))
        .rounded(px(look::RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .child(
            row_of()
                .child(
                    text(title.to_string())
                        .text_size(move || px(look::group_heading()))
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(done),
        )
}

/// A row of the group beside the table ([`card_group`]): its name in the
/// muted colour over its contents (Juanjose, 2026-12-14, Q1339; a card of
/// its own with a bold title until then).
fn sample_card(title: &str) -> View {
    let p = gp();
    view()
        .w_full()
        .items_start()
        .gap(px(look::GAP_4))
        .p(px(look::GAP_8))
        .child(
            text(title.to_string())
                .text_size(move || px(look::small()))
                .text_color(p.muted),
        )
}

/// The rows beside the table as one group (`look::group()`): the sample
/// sheet, gene symbols or regions, and Open as Table (Q1339).
fn card_group(width: f32, rows: Vec<View>) -> View {
    let p = gp();
    let mut group = look::group()
        .w(px(width))
        .max_w(relative(1.0))
        .flex_none()
        .self_start()
        .test_id("your-samples-group");
    for (at, row) in rows.into_iter().enumerate() {
        if at > 0 {
            group = group.child(view().w_full().h(px(look::HAIRLINE)).bg(p.line));
        }
        group = group.child(row);
    }
    group
}

fn cell(width: f32) -> View {
    view()
        .w(px(width))
        .flex_none()
        .pr(px(look::GAP_6))
        .justify_center()
        .overflow_hidden()
}

/// A factor's cell: `width` at least, and in the Guide an equal share of
/// the room the table has past its columns, so the table fills its
/// column and long levels show whole (Juanjose, 2026-12-14).
fn factor_cell(width: f32, grows: bool) -> View {
    if grows {
        cell(width).flex_grow(1.0).flex_shrink(0.0)
    } else {
        cell(width)
    }
}

fn cell_text(s: impl Into<String>) -> Text {
    widgets::line(s).text_size(move || px(look::small()))
}

/// A value, a factor's name or + Factor with a small arrow that opens its
/// menu: plain text, a wash under the pointer (Juanjose, 2026-12-14, Q1339;
/// a button's capsule round each until then).
pub(crate) fn caret_button(
    label: &str,
    on: bool,
    max_w: f32,
    id: &str,
    open: impl Fn() + 'static,
) -> View {
    let p = gp();
    let b = view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_2))
        .h(move || px(look::control_row()))
        .px(px(look::GAP_4))
        .max_w(px(max_w))
        .min_w(px(0.0))
        .rounded(px(look::CONTROL_RADIUS))
        .hover(move |st| st.bg(p.ink(look::ROW_HOVER)))
        .role(AccessibilityRole::Button)
        .label(label.to_string())
        .child(
            text(label.to_string())
                .text_size(move || px(look::small()))
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .min_w(px(0.0)),
        )
        .child(icon("chevron.down", look::icon_small, p.faint))
        .test_id(id);
    if on {
        b.on_press(open)
    } else {
        widgets::enabled(b, false)
    }
}

/// How wide a [`caret_button`] is with the widest of `labels` whole.
pub(crate) fn caret_button_width<T: AsRef<str>>(labels: impl IntoIterator<Item = T>) -> f32 {
    look::columns::words().widest(labels).ceil()
        + 2.0 * look::GAP_4
        + look::GAP_2
        + look::icon_small()
}

/// A tick box with no words beside it, named for the screen reader; a
/// dash when only some are ticked.
fn tick(on: Option<bool>, usable: bool, label: &str, change: impl Fn(bool) + 'static) -> View {
    // The one checkbox (Juanjose, 2026-12-18, Q1494 A).
    let bx = look::controls::check_box(on)
        .role(AccessibilityRole::Checkbox)
        .label(label.to_string());
    if usable {
        let next = on != Some(true);
        // The focus ring when Tab brings the keyboard (Q1001).
        bx.focus_visible(look::focus_ring)
            .on_press(move || change(next))
    } else {
        bx.opacity(0.5)
    }
}

/// A round choice: the reference among a factor's levels.
fn radio(on: bool, usable: bool, label: &str, pick: impl Fn() + 'static) -> View {
    // The one radio (Juanjose, 2026-12-18, Q1494 A).
    let r = look::controls::radio(on, look::icon)
        .role(AccessibilityRole::Radio)
        .label(label.to_string());
    if usable {
        r.on_press(pick)
    } else {
        r.opacity(0.5)
    }
}

/// The table's text measured in the small size, bold or not.
fn measure(text: &str, bold: bool, size: f32) -> f32 {
    let face = look::columns::Face::sized(size);
    let face = if bold { face.weight(600) } else { face };
    face.width(text).ceil()
}

/// Ends a Reason panel, saving its reason for the samples left out.
fn finish_reason(wb: &Workbench) {
    let save = wb.clone();
    wb.quick_finish_sample_reason(move |samples, reason| save.guided_set_reason(&samples, &reason));
}

/// Opens a panel below the table. Its changes notify once (`batch`): the
/// Guide drawn twice in a turn was drawn anew, at the page's top.
pub fn show_edit(wb: &Workbench, edit: SampleEdit) {
    let save = wb.clone();
    batch(|| {
        wb.show_sample_edit(edit, move |samples, reason| {
            save.guided_set_reason(&samples, &reason)
        })
    });
}

/// Keep's ticks: unticked samples leave every step from the Quality check
/// on; the panel then asks why, which can be left empty. One change to
/// the Guide (`batch`), as [`show_edit`].
fn keep_samples(wb: &Workbench, samples: Vec<String>, keep: bool) {
    batch(|| {
        finish_reason(wb);
        let excluded = wb.guided_set_samples_kept(samples, keep);
        if !excluded.is_empty() {
            show_edit(wb, SampleEdit::Reason(excluded));
        }
    });
}

// ---- Your samples ----------------------------------------------------------

/// A guided analysis's Your samples: its summary, the table, and the cards
/// (`render_guided_samples`). `head` is what the step says above the
/// table (its title and lines); `counts` is a bulk analysis's count table
/// (Keep shows for bulk only); `step_width` is the width the step has.
#[allow(clippy::too_many_arguments)]
pub fn your_samples(
    wb: &Workbench,
    q: &Quick,
    head: View,
    rows: &[SampleRow],
    counts: Option<&QuickCardTable>,
    single_cell: bool,
    busy: bool,
    step_width: f32,
) -> View {
    your_samples_with(
        wb,
        q,
        head,
        rows,
        counts,
        None,
        single_cell,
        busy,
        step_width,
    )
}

/// [`your_samples`], with the Gene symbols card's line before there is a
/// count table: a FASTQ analysis's symbols come with its counts.
///
/// The table fills the step's middle column and grows with its samples,
/// the page scrolling past it (Juanjose, 2026-12-14: "页面没有充分利用，
/// 当样品很多时还要滚动"; its rows scrolled in a box of about 8 before).
/// The cards are side material: the right column of 30% from the title
/// down, under the table in a step narrower than 760 points (Q919).
#[allow(clippy::too_many_arguments)]
pub fn your_samples_with(
    wb: &Workbench,
    q: &Quick,
    head: View,
    rows: &[SampleRow],
    counts: Option<&QuickCardTable>,
    symbols: Option<String>,
    single_cell: bool,
    busy: bool,
    step_width: f32,
) -> View {
    let p = gp();
    let row_count = rows.len();
    let left = left_out(q);
    let summary = if counts.is_some() && !left.is_empty() {
        let kept = rows
            .iter()
            .filter(|(sample, _)| !left.iter().any(|l| l.sample == *sample))
            .count();
        format!("{kept} of {row_count} samples kept")
    } else {
        let condition = condition(q);
        summary_text(rows.iter().map(|(s, _)| s.as_str()), condition)
    };
    let open = wb.clone();
    let assignments = small_button(
        "Open as Table",
        Kind::Plain,
        !busy && row_count > 0 && q.loaded_in.is_some(),
        move || open.guided_sync_samples(true),
    )
    .test_id("guided-open-samples-table");
    let beside = crate::quick::guided::view::notes_beside(step_width);
    let middle = regions_card(q).or_else(|| {
        counts
            .map(|table| {
                sample_card("Gene symbols")
                    .child(crate::quick::view::symbols_line(wb, q, table, false))
            })
            .or_else(|| symbols.map(|s| sample_card("Gene symbols").child(note(s))))
    });
    let mut cards = card_group(
        look::row() * 7.0,
        std::iter::once(sample_sheet_card(wb, q, busy))
            .chain(middle)
            .chain(std::iter::once(
                sample_card("View assignments")
                    .child(note("Open the sample data frame in the Data Explorer."))
                    .child(assignments),
            ))
            .collect(),
    );
    if beside {
        cards = cards.w_full();
    }
    // A bulk analysis's groups are said once, by the line above the
    // table (Juanjose, 2026-12-14, Q1335); the summary stays when
    // samples are left out, which nothing else says, and when a
    // warning takes that line's place.
    let head = head.children(
        (single_cell || q.analysis.is_none() || !left.is_empty() || !groups_said(q)).then(|| {
            text(summary)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text)
                .test_id("your-samples-summary")
        }),
    );
    // Which factor groups the samples, said plainly once there are two
    // (Juanjose, 2026-12-14, Q1362).
    let all = factors(&q.card);
    let head = head.children((all.len() > 1).then(|| condition(q)).flatten().map(|by| {
        let first = all.first().is_some_and(|f| f.name == by.name);
        note(if first {
            format!(
                "Grouped by {}, the first column: move another factor first to group by it.",
                by.name
            )
        } else {
            format!("Grouped by {}.", by.name)
        })
        .test_id("your-samples-grouping")
    }));
    let table = view()
        .w_full()
        .min_w(px(0.0))
        .test_id("your-samples")
        .child(sample_table(wb, q, rows, single_cell, busy, true));
    // The cards read sheets and make the table in R: a Python analysis
    // has the table alone (as drawn).
    let python = q
        .analysis
        .as_ref()
        .is_some_and(crate::quick::single_cell::python::is_python);
    if python {
        return head.child(table);
    }
    crate::quick::guided::view::beside_notes(beside, head, table, cards)
}

/// An explored table's sample factors: the table without Keep, beside the
/// sample sheet's card (`render_sample_factors`).
pub fn sample_factors(wb: &Workbench, q: &Quick, table: &QuickCardTable) -> View {
    let rows: Vec<SampleRow> = table
        .samples
        .as_ref()
        .and_then(sandhill_proto::Known::usable)
        .map(|names| names.iter().map(|n| (n.clone(), None)).collect())
        .unwrap_or_default();
    let busy = q.busy.is_some() || q.loaded_in.is_none();
    view()
        .flex_row()
        .flex_wrap()
        .items_start()
        .gap(px(look::GAP_8))
        .child(sample_table(wb, q, &rows, false, busy, false))
        .child(card_group(
            look::row() * 7.0,
            vec![sample_sheet_card(wb, q, busy)],
        ))
}

/// Whether the line above the table says the groups: the samples' checks
/// all pass, the last of them being the groups' line (`sample_checks`).
fn groups_said(q: &Quick) -> bool {
    let checks = crate::quick::guided::quick_sample_checks(q);
    !checks.is_empty()
        && checks
            .iter()
            .all(|c| c.outcome == sandhill_proto::GuidedOutcome::Pass)
}

/// The factor compared: single-cell's condition, else the first.
fn condition(q: &Quick) -> Option<&QuickFactor> {
    let factors = factors(&q.card);
    if q.analysis
        .as_ref()
        .is_some_and(|a| a.kind == sandhill_proto::GuidedKind::SingleCell)
    {
        crate::quick::single_cell::sample_condition_factor(factors)
    } else {
        factors.first()
    }
}

/// The samples and their factors. `guided` shows Keep (bulk), fills the
/// step's middle column and grows with its rows, the page scrolling past
/// it; an explored table's list scrolls after twelve rows.
/// ATAC-seq's groups were set in Your reads, where nf-core used them for
/// one track per group: Your samples keeps them, and only Levels… is left
/// (Juanjose, 2026-12-06, question 792).
fn fixed_factor(q: &Quick, factor: &QuickFactor) -> bool {
    q.analysis
        .as_ref()
        .is_some_and(crate::quick::guided::atac_steps::is_atac)
        && factor.name == crate::quick::guided::reads::atac::ATAC_GROUP
}

fn sample_table(
    wb: &Workbench,
    q: &Quick,
    rows: &[SampleRow],
    single_cell: bool,
    busy: bool,
    guided: bool,
) -> View {
    let p = gp();
    let factor_list = factors(&q.card).to_vec();
    let row_count = rows.len();
    let show_keep = guided && !single_cell;
    let left = left_out(q);
    let kept = |sample: &str| !show_keep || !left.iter().any(|l| l.sample == sample);
    let keep_count = rows.iter().filter(|(s, _)| kept(s)).count();
    let small = look::small();
    let chrome = look::body();
    // Room for the button's padding and caret, and the cell's gap.
    let chooser_chrome = look::row() + look::icon_large() + look::GAP_6;
    let sample_w = rows
        .iter()
        .map(|(name, _)| measure(name, false, small))
        .fold(measure("Sample", true, small), f32::max)
        .max(look::row() * 3.0 - look::GAP_6)
        + look::GAP_6;
    let factor_min = (look::row() * 3.5).max(measure("Unassigned", false, chrome) + chooser_chrome);
    let columns: Vec<f32> = factor_list
        .iter()
        .map(|factor| {
            let widest = factor
                .levels
                .iter()
                .map(|level| measure(level, false, chrome))
                .fold(measure(&factor.name, true, chrome), f32::max);
            factor_min.max(widest + chooser_chrome)
        })
        .collect();
    let keep_w = look::columns::column("Keep")
        .beside_heading(look::icon() + look::GAP_4)
        .least(look::row() * 2.5)
        .width();
    let metric_w = |heading: &str, of: fn(&(u64, u64)) -> u64| {
        look::columns::column(heading)
            .words((rows.iter()).filter_map(|(_, metrics)| Some(count(of(metrics.as_ref()?)))))
            .least(look::row() * 2.0)
            .width()
    };
    let metrics_w = [metric_w("Cells", |m| m.0), metric_w("Genes", |m| m.1)];
    let add_w = look::row() * 3.5;
    let inset = look::GAP_8;
    let width = sample_w
        + if show_keep { keep_w } else { 0.0 }
        + columns.iter().sum::<f32>()
        + add_w
        + inset * 2.0
        + if single_cell {
            metrics_w.iter().sum()
        } else {
            0.0
        };
    let line_row = || {
        view()
            .flex_row()
            .items_center()
            .h(move || px(look::row()))
            .flex_shrink_0()
            .px(px(inset))
            .border_b(px(look::HAIRLINE))
            .border_b_color(p.line)
    };
    // The rows picked (Q1360 A): a click picks a row, Shift the rows
    // from the last one clicked, ⌘ adds or takes out one; Escape and
    // Clear Selection let them go.
    let picking = guided.then_some(wb.guide.sample_selection);
    let picked = picking.map(|p| p.get()).unwrap_or_default();
    let order: std::rc::Rc<Vec<String>> =
        std::rc::Rc::new(rows.iter().map(|(s, _)| s.clone()).collect());
    // A level chosen for the picked rows sets the samples a row's own
    // menu could: kept ones.
    let editable: std::rc::Rc<Vec<String>> = std::rc::Rc::new(
        rows.iter()
            .map(|(s, _)| s.clone())
            .filter(|s| kept(s))
            .collect(),
    );
    if let Some(selection) = picking.filter(|_| !picked.samples.is_empty()) {
        on_key("escape", move |_| selection.set(SampleSelection::default()));
    }
    let copied = Rc::new(CopiedSamples::new(
        rows,
        &factor_list,
        show_keep.then_some(&kept as &dyn Fn(&str) -> bool),
        single_cell,
    ));
    // ⌘C copies the picked rows while the table was pressed last. In an
    // effect of its own: the page isn't drawn again as a press elsewhere
    // gives ⌘C back, which would lose that press.
    let keys = wb.guide.samples_keys;
    if !picked.samples.is_empty() {
        let (copied, samples) = (copied.clone(), picked.samples.clone());
        effect(move || {
            if !keys.get() {
                return;
            }
            let once = KeyOptions {
                when: When::NotEditing,
                repeat: false,
                over_focused: OverFocused::Always,
                ..Default::default()
            };
            let (copied, samples) = (copied.clone(), samples.clone());
            on_key_with("mod+c", once, move |_| {
                to_clipboard(copied.picked(&samples))
            });
        });
    }
    let picked_tint = || {
        let a = look::accent();
        AdaptiveColor::new(
            a.light.alpha(look::data::ROW_SELECTED.0),
            a.dark.alpha(look::data::ROW_SELECTED.1),
        )
    };
    let bold = |s: &str| cell_text(s.to_string()).font_weight(FontWeight::SEMIBOLD);
    let mut header = line_row().bg(p.ink(look::ROW_HOVER));
    if show_keep {
        let all: Vec<String> = rows.iter().map(|(s, _)| s.clone()).collect();
        let state = if keep_count == row_count && row_count > 0 {
            Some(true)
        } else if keep_count == 0 {
            Some(false)
        } else {
            None
        };
        let wb2 = wb.clone();
        header = header.child(
            cell(keep_w).child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_4))
                    .child(
                        tick(
                            state,
                            !busy && row_count > 0,
                            "Keep all samples",
                            move |keep| keep_samples(&wb2, all.clone(), keep),
                        )
                        .test_id("quick-keep-all-samples"),
                    )
                    .child(bold("Keep")),
            ),
        );
    }
    header = header.child(cell(sample_w).child(bold("Sample")));
    // The factors' order (Q1362): the first is the grouping; a column
    // dragged by its name, or Move Left and Move Right, moves it. None
    // moves past a first factor that can't move (ATAC-seq's groups).
    let factor_count = factor_list.len();
    let first = usize::from(factor_list.first().is_some_and(|f| fixed_factor(q, f)));
    let drag = wb.guide.factor_drag;
    for (index, (factor, &w)) in factor_list.iter().zip(&columns).enumerate() {
        let fixed = fixed_factor(q, factor);
        let movable = guided && !busy && index >= first && !fixed && factor_count > 1;
        let mut cell = factor_cell(w, guided)
            .children(
                guided
                    .then(|| landing_bars(drag, index, true))
                    .into_iter()
                    .flatten(),
            )
            .child(factor_menu(
                wb,
                factor,
                w,
                busy,
                fixed,
                (guided, editable.clone()),
                (index, factor_count, first),
            ));
        if guided {
            let cells = wb.guide.factor_cells;
            cell = cell
                .test_id(&format!("quick-factor-column-{index}"))
                .on_layout(move |b: &Bounds<Points>| {
                    cells.update(|all| {
                        if all.len() != factor_count {
                            all.resize(factor_count, (0.0, 0.0));
                        }
                        all[index] = (b.origin.x.0, b.size.width.0);
                    })
                })
                .style_when(
                    move || {
                        drag.get()
                            .is_some_and(|d| d.from == index && d.to != d.from)
                    },
                    move |st| st.bg(p.ink(look::ROW_HOVER)),
                );
        }
        if movable {
            let (wb, cells) = (wb.clone(), wb.guide.factor_cells);
            cell = cell.on_touch(move |e: &TouchEvent| {
                let Some(point) = e.points.iter().find(|p| p.changed).or(e.points.first()) else {
                    return;
                };
                match e.phase {
                    TouchPhase::Start => drag.set(Some(super::ColumnDrag {
                        from: index,
                        to: index,
                        start: point.page.x.0,
                    })),
                    TouchPhase::Move => {
                        if let Some(d) = drag.get_untracked() {
                            let to = cells.with_untracked(|c| {
                                super::landing(c, d.from, point.page.x.0 - d.start, first)
                            });
                            if to != d.to {
                                drag.set(Some(super::ColumnDrag { to, ..d }));
                            }
                        }
                    }
                    TouchPhase::End => {
                        if let Some(d) = drag.get_untracked() {
                            drag.set(None);
                            if d.to != d.from {
                                move_factor(&wb, d.from, d.to);
                            }
                        }
                    }
                    _ => drag.set(None),
                }
            });
        }
        header = header.child(cell);
    }
    if single_cell {
        header = header
            .child(cell(metrics_w[0]).child(bold("Cells")))
            .child(cell(metrics_w[1]).child(bold("Genes")));
    }
    header = header.child(cell(add_w).child(add_factor_menu(wb, q, busy || q.inputs.is_none())));
    let mut list = view();
    for (ix, (sample, metrics)) in rows.iter().enumerate() {
        let is_kept = kept(sample);
        let mut r = line_row();
        if picked.has(sample) {
            // The table's selection, as the Data Explorer's rows.
            r = r.bg(picked_tint).accessibility_state(AccessibilityState {
                selected: true,
                ..Default::default()
            });
        } else if ix % 2 == 1 {
            r = r.bg(p.ink(look::ROW_HOVER / 2.0));
        }
        if let Some(selection) = picking {
            let (order, key) = (order.clone(), sample.clone());
            let (menu, under) = (copied.clone(), sample.clone());
            r = r
                .test_id(&format!("quick-sample-row-{sample}"))
                .on_press(move |e: &PressEvent| {
                    keys.set(true);
                    selection
                        .update(|s| *s = s.click(&order, &key, e.modifiers.shift, e.modifiers.cmd))
                })
                // Copy takes the picked rows from one of them, else the row
                // under the pointer, the picks left as they are (as Finder):
                // a pick draws the table again, which closes the menu.
                .on_context_menu(move |e: &ContextMenuEvent| {
                    let samples = selection.with_untracked(|s| {
                        if s.has(&under) {
                            s.samples.clone()
                        } else {
                            vec![under.clone()]
                        }
                    });
                    copy_menu(&menu, samples, e.page_position);
                });
        }
        let colour = if is_kept { p.text } else { p.muted };
        if show_keep {
            let wb2 = wb.clone();
            let key = sample.clone();
            r = r.child(
                cell(keep_w).child(
                    tick(
                        Some(is_kept),
                        !busy,
                        &format!("Keep {sample}"),
                        move |keep| keep_samples(&wb2, vec![key.clone()], keep),
                    )
                    .test_id(&format!("quick-keep-{sample}")),
                ),
            );
        }
        r = r.child(cell(sample_w).child(cell_text(sample.clone()).text_color(colour)));
        for (column, (factor, &w)) in factor_list.iter().zip(&columns).enumerate() {
            let current = assignments(factor)
                .get(sample.as_str())
                .map(|s| s.to_string());
            let (wb2, name, key, levels, editable) = (
                wb.clone(),
                factor.name.clone(),
                sample.clone(),
                factor.levels.clone(),
                editable.clone(),
            );
            r = r.child(
                factor_cell(w, guided)
                    .children(
                        guided
                            .then(|| landing_bars(drag, column, false))
                            .into_iter()
                            .flatten(),
                    )
                    .child(caret_button(
                        current.as_deref().unwrap_or("Unassigned"),
                        !busy && is_kept && !fixed_factor(q, factor),
                        w - look::GAP_6,
                        &format!("quick-factor-{column}-{sample}"),
                        move || {
                            // This row, or every picked row when it is one of them.
                            let targets: Vec<String> = picking
                                .map(|p| p.with_untracked(|s| s.targets(&key)))
                                .unwrap_or_else(|| vec![key.clone()])
                                .into_iter()
                                .filter(|s| *s == key || editable.contains(s))
                                .collect();
                            let choices = levels
                                .iter()
                                .map(|level| (level.clone(), Some(level.clone())))
                                .chain(std::iter::once(("Unassigned".to_string(), None)));
                            let items: Vec<MenuItem> = choices
                                .map(|(label, level)| {
                                    let (wb, name, targets) =
                                        (wb2.clone(), name.clone(), targets.clone());
                                    MenuItem::new(label).on_select(move || {
                                        set_level(&wb, &name, &targets, level.clone())
                                    })
                                })
                                .collect();
                            drop(popup_menu(items));
                        },
                    )),
            );
        }
        if let Some((cells, genes)) = metrics {
            for (n, width) in [cells, genes].into_iter().zip(metrics_w) {
                r = r.child(cell(width).child(cell_text(count(*n)).text_color(colour)));
            }
        }
        // + Factor's place, so each row shares out the same room as the
        // header and the levels stay under their factor.
        list = list.child(r.child(cell(add_w)));
    }
    let body = if guided {
        // The rows grow with the page (Juanjose, 2026-12-14), as the
        // Guide's other tables do; they scrolled in a box of about 8 rows
        // (window.md, 2026-11-23) while the page under it stayed empty.
        list.into_element()
    } else {
        scroll()
            .max_h(px(look::row() * VISIBLE_EXPLORED_SAMPLE_ROWS as f32))
            .child(list)
            .into_element()
    };
    let viewport = view()
        .w_full()
        .min_w(px(0.0))
        .rounded(px(look::CONTROL_RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .overflow_hidden()
        .test_id("guide-samples-table")
        .on_context_menu(move |e: &ContextMenuEvent| {
            let samples = picking
                .map(|p| p.with_untracked(|s| s.samples.clone()))
                .unwrap_or_default();
            copy_menu(&copied, samples, e.page_position);
        })
        .child(table_scroller(wb, guided).child(if guided {
            // As wide as the column, or its columns' width and scrolling
            // sideways in a narrower one.
            view().w_full().min_w(px(width)).child(header).child(body)
        } else {
            view().w(px(width)).child(header).child(body)
        }));
    let kept_names: Vec<&str> = rows
        .iter()
        .filter(|(s, _)| kept(s))
        .map(|(s, _)| s.as_str())
        .collect();
    let several = (picked.samples.len() > 1).then(|| {
        let n = picked.samples.len();
        note(format!(
            "{n} samples selected: a level chosen on one of them sets all {n}. Escape clears the selection."
        ))
        .test_id("quick-samples-selected")
    });
    let table = view()
        .gap(px(look::GAP_6))
        .child(viewport)
        .children(several)
        .child(edit_panel(wb, q, &kept_names, busy));
    if guided {
        table.w_full().min_w(px(0.0))
    } else {
        table
            .max_w(px(width + 2.0))
            .flex_1()
            .min_w(px(width.min(look::row() * 11.0)))
    }
}

/// The factor that groups the samples: single-cell's condition, else the
/// first (Q1362).
fn grouping(wb: &Workbench) -> Option<String> {
    wb.with_quick_untracked(|q| condition(q).map(|f| f.name.clone()))
        .flatten()
}

/// Factor column `from` moved to `to` (Q1362). Another factor in first
/// place groups the samples by it: the steps that ran with the old
/// grouping are marked to run again. Moving the others marks nothing.
fn move_factor(wb: &Workbench, from: usize, to: usize) {
    let before = grouping(wb);
    batch(|| {
        wb.quick_edit(Edit::MoveFactor(from, to));
        if grouping(wb) != before {
            wb.update_quick(|q| q.de.regrouped());
            wb.guided_grouping_changed();
        }
    });
}

/// Where a dragged factor column lands: a line in the accent at the
/// column's left edge (moving left) or right edge (moving right), drawn by
/// bindings so a drag doesn't draw the page again.
fn landing_bars(drag: Signal<Option<super::ColumnDrag>>, index: usize, header: bool) -> [View; 2] {
    let bar = |left: bool| {
        let edge = view()
            .absolute()
            .top(px(0.0))
            .bottom(px(0.0))
            .w(px(2.0))
            .style_when(
                move || {
                    drag.get().is_some_and(|d| {
                        d.to == index && if left { d.to < d.from } else { d.to > d.from }
                    })
                },
                move |st| st.bg(look::accent_mark),
            );
        let edge = if header {
            edge.test_id(&format!(
                "quick-factor-landing-{index}-{}",
                if left { "left" } else { "right" }
            ))
        } else {
            edge
        };
        if left {
            edge.left(px(0.0))
        } else {
            edge.right(px(0.0))
        }
    };
    [bar(true), bar(false)]
}

/// `level` for `targets`: one sample as its own menu sets it, several at
/// once (Q1360 A).
fn set_level(wb: &Workbench, factor: &str, targets: &[String], level: Option<String>) {
    match targets {
        [one] => wb.quick_edit(Edit::Group(factor.to_string(), one.clone(), level)),
        many => wb.quick_edit(Edit::SetLevels(
            factor.to_string(),
            many.iter().map(|s| (s.clone(), level.clone())).collect(),
        )),
    }
}

/// The table's sideways scroll view. In the Guide it is the Guide's own, and
/// starts where it was scrolled: the page's content drawn anew made it start
/// at its left.
fn table_scroller(wb: &Workbench, guided: bool) -> Scroll {
    if !guided {
        return sideways().w_full();
    }
    let at = wb.guide.samples_x;
    sideways()
        .w_full()
        .content_offset(point(px(at.get_untracked()), px(0.0)))
        .on_scroll(move |e: &ScrollEvent| at.set(e.offset.x.0))
}

/// + Factor: the sample sheet's columns, Combine Factors…, New Factor….
fn add_factor_menu(wb: &Workbench, q: &Quick, disabled: bool) -> View {
    let columns: Vec<(String, String, String)> = sheet_columns(q)
        .into_iter()
        .flat_map(|(sheet, key)| {
            sheet_factor_columns(&sheet.columns, &key, &q.card)
                .map(|name| (sheet.name.clone(), key.clone(), name.to_owned()))
                .collect::<Vec<_>>()
        })
        .collect();
    let choices = factor_choices(q);
    let wb = wb.clone();
    caret_button(
        "+ Factor",
        !disabled,
        look::row() * 3.5,
        "quick-add-factor",
        move || {
            let mut items: Vec<MenuItem> = columns
                .iter()
                .map(|(table, key, column)| {
                    let (wb, table, key, column) =
                        (wb.clone(), table.clone(), key.clone(), column.clone());
                    MenuItem::new(column.clone()).on_select(move || {
                        wb.quick_add_sheet_factor(table.clone(), key.clone(), column.clone())
                    })
                })
                .collect();
            if !items.is_empty() {
                items.push(MenuItem::separator());
            }
            let (combine, new) = (wb.clone(), wb.clone());
            let choices = choices.clone();
            items.push(
                MenuItem::new("Combine Factors…")
                    .on_select(move || show_edit(&combine, SampleEdit::Combine(choices.clone()))),
            );
            items.push(
                MenuItem::new("New Factor…")
                    .on_select(move || show_edit(&new, SampleEdit::AddFactor)),
            );
            drop(popup_menu(items));
        },
    )
}

/// A factor's column header: Rename…, Levels…, Fill from Names…, Clear
/// Selection, Remove Factor. `(guided, names)`: in the Guide, the samples
/// Fill from Names… may fill (the kept ones).
fn factor_menu(
    wb: &Workbench,
    factor: &QuickFactor,
    width: f32,
    busy: bool,
    fixed: bool,
    (guided, names): (bool, std::rc::Rc<Vec<String>>),
    (index, count, first): (usize, usize, usize),
) -> View {
    let name = factor.name.clone();
    let wb = wb.clone();
    let left = guided && !fixed && index > first;
    let right = guided && !fixed && index >= first && index + 1 < count;
    caret_button(
        &factor.name,
        !busy,
        width - look::GAP_6,
        &format!("quick-factor-menu-{}", factor.name),
        move || {
            let (rename, levels, remove) = (wb.clone(), wb.clone(), wb.clone());
            let (n1, n2, n3) = (name.clone(), name.clone(), name.clone());
            let mut items = vec![
                MenuItem::new("Rename…")
                    .disabled(fixed)
                    .on_select(move || show_edit(&rename, SampleEdit::RenameFactor(n1.clone()))),
                MenuItem::new("Levels…")
                    .on_select(move || show_edit(&levels, SampleEdit::Levels(n2.clone()))),
            ];
            if guided {
                let (fill, clear) = (wb.clone(), wb.guide.sample_selection);
                let (n4, names) = (name.clone(), names.clone());
                let none = clear.with_untracked(|s| s.samples.is_empty());
                items.push(
                    MenuItem::new("Fill from Names…")
                        .disabled(fixed)
                        .on_select(move || open_fill(&fill, &n4, &names)),
                );
                items.push(
                    MenuItem::new("Clear Selection")
                        .disabled(none)
                        .on_select(move || clear.set(SampleSelection::default())),
                );
            }
            if guided {
                let (l, r) = (wb.clone(), wb.clone());
                items.push(MenuItem::separator());
                items.push(
                    MenuItem::new("Move Left")
                        .disabled(!left)
                        .on_select(move || move_factor(&l, index, index - 1)),
                );
                items.push(
                    MenuItem::new("Move Right")
                        .disabled(!right)
                        .on_select(move || move_factor(&r, index, index + 1)),
                );
            }
            items.push(MenuItem::separator());
            items.push(
                MenuItem::new("Remove Factor")
                    .disabled(fixed)
                    .on_select(move || remove.quick_edit(Edit::RemoveFactor(n3.clone()))),
            );
            drop(popup_menu(items));
        },
    )
    .font_weight(FontWeight::SEMIBOLD)
}

/// Fill from Names… for `factor` over `names`: its panel below the table,
/// proposing from the names (Q1360 B).
fn open_fill(wb: &Workbench, factor: &str, names: &[String]) {
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let fill =
        wb.in_window(|| FillNames::new(factor.to_string(), &refs, |t| signal(t.to_string())));
    batch(|| {
        wb.guide.fill.set(Some(fill));
        show_edit(wb, SampleEdit::FillNames(factor.to_string()));
    });
}

/// Closes Fill from Names…' panel.
fn close_fill(wb: &Workbench) {
    batch(|| {
        wb.update_quick(|q| q.sample_edit = None);
        wb.guide.fill.set(None);
    });
}

/// Fill from Names…: the part of the names that differs, as rows of
/// "names containing TEXT → level LEVEL" with their counts, each row's
/// text and level editable and the row droppable; Apply fills the factor,
/// and nothing changes before it. Samples no row matches, or two rows
/// match, stay as they were and are counted (Juanjose, 2026-12-14, Q1360).
fn fill_panel(wb: &Workbench, factor: &str, kept: &[&str], busy: bool) -> Option<View> {
    let fill = wb.guide.fill.get().filter(|f| f.factor == factor)?;
    let names: std::rc::Rc<Vec<String>> =
        std::rc::Rc::new(kept.iter().map(|s| s.to_string()).collect());
    let cancel = {
        let wb = wb.clone();
        small_button("Cancel", Kind::Plain, true, move || close_fill(&wb))
            .test_id("quick-fill-cancel")
    };
    let panel = panel_card(&format!("Fill {factor} from names"), view())
        .w_full()
        .test_id("quick-fill");
    if fill.parts.is_empty() {
        return Some(
            panel
                .child(
                    note("No part of the sample names splits them into groups, so there is nothing to fill from.")
                        .test_id("quick-fill-nothing"),
                )
                .child(cancel),
        );
    }
    let mut panel = panel.child(note(
        "Names containing a row's text get its level. Rename a level, change the text matched or drop a row; nothing changes before Apply.",
    ));
    if fill.parts.len() > 1 {
        let mut parts = row_of().child(note("From the part of the names:"));
        for (at, part) in fill.parts.iter().enumerate() {
            let wb = wb.clone();
            parts = parts.child(
                crate::quick::view::pill(&part.label(), at == fill.part, move || {
                    let shown = wb.guide.fill.get_untracked().map(|mut f| {
                        wb.in_window(|| f.show(at, |t| signal(t.to_string())));
                        f
                    });
                    wb.guide.fill.set(shown);
                })
                .test_id(&format!("quick-fill-part-{at}")),
            );
        }
        panel = panel.child(parts);
    }
    let all = {
        let fill = fill.clone();
        move || fill.rows_all()
    };
    for (at, row) in fill.rows.iter().copied().enumerate() {
        let (names, all) = (names.clone(), all.clone());
        let count = dynamic(move || {
            let out = crate::quick::name_fill::outcome(
                &names.iter().map(String::as_str).collect::<Vec<_>>(),
                &all(),
            );
            note(sample_count(out.counts[at])).test_id(&format!("quick-fill-count-{at}"))
        });
        let dropped = row.dropped;
        let toggle = dynamic(move || {
            let gone = dropped.get();
            small_button(
                if gone { "Put Back" } else { "Drop" },
                Kind::Plain,
                !busy,
                move || dropped.set(!gone),
            )
            .test_id(&format!("quick-fill-drop-{at}"))
        });
        panel = panel.child(
            row_of()
                .child(note("Names containing"))
                .child(
                    crate::quick::view::field(row.text, "")
                        .w(px(look::row() * 4.0))
                        .readonly(busy)
                        .test_id(&format!("quick-fill-text-{at}")),
                )
                .child(note("→ level"))
                .child(
                    crate::quick::view::field(row.level, "")
                        .w(px(look::row() * 4.0))
                        .readonly(busy)
                        .test_id(&format!("quick-fill-level-{at}")),
                )
                .child(count)
                .child(toggle),
        );
    }
    let left_out = kept.len()
        < wb.with_quick_untracked(|q| {
            crate::quick::guided::counts_table(q)
                .and_then(|t| t.samples.as_ref())
                .and_then(sandhill_proto::Known::usable)
                .map_or(0, Vec::len)
        })
        .unwrap_or(0);
    let outcome = move || {
        crate::quick::name_fill::outcome(
            &names.iter().map(String::as_str).collect::<Vec<_>>(),
            &all(),
        )
    };
    let counted = outcome.clone();
    let summary = dynamic(move || {
        let out = counted();
        let stays = |n: usize, what: &str| {
            (n > 0).then(|| {
                if n == 1 {
                    note(format!("1 sample {what} and stays as it is."))
                } else {
                    note(format!("{n} samples {what} and stay as they are."))
                }
            })
        };
        view()
            .items_start()
            .gap(px(look::GAP_4))
            .children(
                stays(out.unmatched.len(), "matched nothing")
                    .map(|v| v.test_id("quick-fill-unmatched")),
            )
            .children(stays(out.ambiguous.len(), "matched more than one row"))
            .children(left_out.then(|| note("Samples left out aren't changed.")))
    });
    let (wb, factor) = (wb.clone(), factor.to_string());
    let apply = dynamic(move || {
        let levels: Vec<(String, Option<String>)> = outcome()
            .levels
            .into_iter()
            .map(|(s, l)| (s, Some(l)))
            .collect();
        let (wb, factor) = (wb.clone(), factor.clone());
        small_button(
            "Apply",
            Kind::Primary,
            !busy && !levels.is_empty(),
            move || {
                batch(|| {
                    wb.quick_edit(Edit::SetLevels(factor.clone(), levels.clone()));
                    close_fill(&wb);
                })
            },
        )
        .test_id("quick-fill-apply")
    });
    Some(
        panel
            .child(summary)
            .child(row_of().child(apply).child(cancel)),
    )
}

// ---- The panel below the table ----------------------------------------------

fn done_button(wb: &Workbench, busy: bool) -> View {
    let wb = wb.clone();
    small_button("Done", Kind::Plain, !busy, move || {
        finish_reason(&wb);
        wb.update_quick(|q| q.sample_edit = None);
    })
    .test_id("quick-sample-panel-done")
}

/// Levels…, Combine Factors…, the reason a sample was left out, or a name
/// to type (New Factor…, Rename…, Add Level…).
fn edit_panel(wb: &Workbench, q: &Quick, kept: &[&str], busy: bool) -> Option<View> {
    let edit = q.sample_edit.as_ref()?;
    let p = gp();
    Some(match edit {
        SampleEdit::Levels(name)
        | SampleEdit::AddLevel(name)
        | SampleEdit::RenameLevel(name, _, _) => {
            let factor = factors(&q.card).iter().find(|f| f.name == *name)?;
            let renaming = match edit {
                SampleEdit::RenameLevel(_, at, _) => Some(*at),
                _ => None,
            };
            let counts = level_counts(factor, kept.iter().copied());
            let len = factor.levels.len();
            let mut panel = panel_card(&format!("Levels of {name}"), done_button(wb, busy))
                .w_full()
                .test_id("quick-levels");
            for (index, level) in factor.levels.iter().enumerate() {
                let count = counts.get(level.as_str()).copied().unwrap_or(0);
                let unused =
                    count == 0 && !factor.assignments.iter().any(|(_, value)| value == level);
                let arrow = |glyph: &str, label: &str, to: usize, at_end: bool| {
                    let (wb, name) = (wb.clone(), name.clone());
                    small_button(glyph, Kind::Plain, !busy && !at_end, move || {
                        wb.quick_edit(Edit::MoveLevel(name.clone(), index, to))
                    })
                    .label(label.to_string())
                    .tip(label)
                    .test_id(&format!("quick-level-{glyph}-{index}"))
                };
                let reference = {
                    let (wb, name) = (wb.clone(), name.clone());
                    radio(
                        index == 0,
                        !busy,
                        &format!("Use {level} as the reference"),
                        move || {
                            if index != 0 {
                                wb.quick_edit(Edit::ReferenceLevel(name.clone(), index))
                            }
                        },
                    )
                    .test_id(&format!("quick-level-reference-{index}"))
                };
                let remove = unused.then(|| {
                    let (wb, name) = (wb.clone(), name.clone());
                    small_button("Remove", Kind::Plain, !busy, move || {
                        wb.quick_edit(Edit::RemoveLevel(name.clone(), index))
                    })
                    .test_id(&format!("quick-remove-level-{index}"))
                });
                if renaming == Some(index) {
                    panel = panel.child(rename_level_row(wb, q, factor, index, reference, busy)?);
                    continue;
                }
                // ATAC-seq's and ChIP-seq's groups were named in Your reads,
                // where nf-core used them: their levels keep those names.
                let rename = {
                    let (wb, name, level) = (wb.clone(), name.clone(), level.clone());
                    let fixed = fixed_factor(q, factor);
                    small_button("Rename…", Kind::Plain, !busy && !fixed, move || {
                        show_edit(
                            &wb,
                            SampleEdit::RenameLevel(name.clone(), index, level.clone()),
                        )
                    })
                    .test_id(&format!("quick-rename-level-{index}"))
                };
                panel = panel.child(
                    view()
                        .flex_row()
                        .items_center()
                        .w_full()
                        .gap(px(look::GAP_6))
                        .child(reference)
                        .child(
                            widgets::line(level.clone())
                                .text_size(move || px(look::small()))
                                .flex_1(),
                        )
                        .child((index == 0).then(|| {
                            view()
                                .rounded_full()
                                .bg(p.ink(look::ROW_HOVER))
                                .px(px(look::GAP_6))
                                .child(
                                    line("Reference", p.muted)
                                        .text_size(move || px(look::caption())),
                                )
                        }))
                        .child(note(sample_count(count)))
                        .child(arrow("↑", "Move up", index.saturating_sub(1), index == 0))
                        .child(arrow("↓", "Move down", index + 1, index + 1 == len))
                        .child(rename)
                        .child(remove),
                );
            }
            panel = panel.child(note(
                "The reference is the group the others are compared with: a positive fold change means higher than in the reference. The order is the order in plots.",
            ));
            if let SampleEdit::AddLevel(_) = edit {
                panel.child(name_field(wb, q, edit, busy)?)
            } else {
                let (wb, name) = (wb.clone(), name.clone());
                panel.child(
                    small_button("Add Level…", Kind::Plain, !busy, move || {
                        show_edit(&wb, SampleEdit::AddLevel(name.clone()))
                    })
                    .test_id("quick-add-level"),
                )
            }
        }
        SampleEdit::Combine(choices) => combine_panel(wb, q, choices, kept, busy),
        SampleEdit::FillNames(factor) => fill_panel(wb, factor, kept, busy)?,
        SampleEdit::Reason(samples) => {
            let input = q.inputs.as_ref()?.reason;
            let title = if let [sample] = samples.as_slice() {
                format!("Leave out {sample}")
            } else {
                format!("Leave out {} samples", samples.len())
            };
            let save = wb.clone();
            sample_card(&title)
                .w_full()
                .test_id("quick-reason")
                .child(note("Why leave it out? The report gives the reason."))
                .child(
                    row_of()
                        .child(
                            crate::quick::view::field(input, "")
                                .w(px(GUIDE_FORM_FIELD))
                                .max_w(relative(1.0))
                                .readonly(busy)
                                .test_id("quick-reason-field")
                                .on_submit(move |_: &str| {
                                    finish_reason(&save);
                                }),
                        )
                        .child(done_button(wb, busy)),
                )
        }
        _ => name_field(wb, q, edit, busy)?,
    })
}

/// Level `index` of `factor` renamed in its row (Juanjose, 2026-12-14,
/// Q1361), as Rename… renames a factor: its name in a field, Rename and
/// Cancel, and the row's one line saying why a name can't be used (empty,
/// or another level's). Escape is Cancel. Its samples follow; the
/// reference and the order stay, and the steps that ran with the old name
/// are marked to run again.
fn rename_level_row(
    wb: &Workbench,
    q: &Quick,
    factor: &QuickFactor,
    index: usize,
    reference: View,
    busy: bool,
) -> Option<View> {
    let p = gp();
    let input = q.inputs.as_ref()?.factor;
    let name = factor.name.clone();
    let back = {
        let (wb, name) = (wb.clone(), name.clone());
        move || {
            let name = name.clone();
            wb.update_quick(|q| q.sample_edit = Some(SampleEdit::Levels(name)))
        }
    };
    let save = {
        let (wb, factor, back) = (wb.clone(), factor.clone(), back.clone());
        move || {
            if let LevelName::New(new) = level_name(&factor, index, &input.get_untracked())
                && let Some(old) = factor.levels.get(index).cloned()
            {
                let grouping = grouping(&wb).as_deref() == Some(factor.name.as_str());
                batch(|| {
                    wb.quick_edit(Edit::RenameLevel(factor.name.clone(), index, new.clone()));
                    wb.update_quick(|q| q.de.rename_level(&factor.name, &old, &new));
                    wb.guided_level_renamed(grouping, &old, &new);
                    back();
                });
            }
        }
    };
    let escape = back.clone();
    on_key("escape", move |_| escape());
    let checked = factor.clone();
    let check = move || level_name(&checked, index, &input.get());
    let button = {
        let (check, save) = (check.clone(), save.clone());
        dynamic(move || {
            let save = save.clone();
            small_button(
                "Rename",
                Kind::Plain,
                !busy && matches!(check(), LevelName::New(_)),
                save,
            )
            .test_id("quick-save-level-name")
        })
    };
    let why = dynamic(move || match check() {
        LevelName::Refused(reason) => {
            Some(line(reason, p.warn).test_id("quick-level-name-problem"))
        }
        _ => None,
    });
    let submit = save.clone();
    Some(
        view()
            .flex_row()
            .items_center()
            .w_full()
            .gap(px(look::GAP_6))
            .test_id("quick-level-renaming")
            .child(reference)
            .child(
                crate::quick::view::field(input, "")
                    .w(px(look::row() * 5.0))
                    .readonly(busy)
                    .test_id("quick-level-name-field")
                    .on_submit(move |_: &str| submit()),
            )
            .child(button)
            .child(
                small_button("Cancel", Kind::Plain, true, back).test_id("quick-cancel-level-name"),
            )
            .child(why),
    )
}

fn row_of() -> View {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(look::GAP_6))
}

/// Combine Factors…: a tick per factor and sheet column; two or more show
/// the groups they make and their sizes, then Add Factor.
fn combine_panel(
    wb: &Workbench,
    q: &Quick,
    choices: &[FactorChoice],
    kept: &[&str],
    busy: bool,
) -> View {
    let p = gp();
    let combined = combined_factor(&q.card, choices);
    let available = combined.as_ref().is_some_and(|factor| {
        factors(&q.card)
            .iter()
            .all(|other| other.name != factor.name)
    });
    let mut ticks = row_of().gap(px(look::GAP_8));
    for (index, choice) in choices.iter().enumerate() {
        let wb = wb.clone();
        let selected = choice.selected;
        ticks = ticks.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(
                    tick(Some(selected), !busy, choice.name(), move |on| {
                        wb.quick_toggle_combine_factor(index, on)
                    })
                    .test_id(&format!("quick-combine-factor-{}", choice.name())),
                )
                .child(cell_text(choice.name().to_owned())),
        );
    }
    let groups = combined.map(|factor| {
        let counts = level_counts(&factor, kept.iter().copied());
        let mut list = view().gap(px(look::GAP_4)).child(
            text(format!("Makes {} groups:", factor.levels.len()))
                .text_size(move || px(look::small())),
        );
        for level in &factor.levels {
            let count = counts.get(level.as_str()).copied().unwrap_or(0);
            list = list.child(
                row_of()
                    .gap(px(look::GAP_4))
                    .child(cell_text(level.clone()))
                    .child(line(
                        format!("({})", sample_count(count)),
                        if count == 1 { p.muted } else { p.text },
                    )),
            );
        }
        list
    });
    let add = {
        let wb = wb.clone();
        small_button("Add Factor", Kind::Primary, !busy && available, move || {
            wb.quick_add_combined_factor()
        })
        .test_id("quick-add-combined-factor")
    };
    panel_card("Combine factors", done_button(wb, busy))
        .w_full()
        .test_id("quick-combine")
        .child(ticks)
        .child(groups)
        .child(add)
}

/// A name to type, with its button and Cancel.
fn name_field(wb: &Workbench, q: &Quick, edit: &SampleEdit, busy: bool) -> Option<View> {
    let input = q.inputs.as_ref()?.factor;
    let label = edit.label()?;
    let rename = match edit {
        SampleEdit::RenameFactor(name) => Some(note(format!("{label}: {name}"))),
        _ => None,
    };
    let save = {
        let wb = wb.clone();
        move || {
            let name = input.get_untracked().trim().to_owned();
            let mut made = None;
            wb.update_quick(|q| {
                if q.sample_edit
                    .as_ref()
                    .is_some_and(|edit| edit.valid(&q.card, &name))
                    && let Some(edit) = q.sample_edit.take()
                {
                    if let SampleEdit::AddLevel(factor) = &edit {
                        q.sample_edit = Some(SampleEdit::Levels(factor.clone()));
                    }
                    made = edit.into_edit(name.clone());
                }
            });
            if let Some(edit) = made {
                wb.quick_edit(edit);
            }
        }
    };
    let submit = save.clone();
    let card = q.card.clone();
    let checked = edit.clone();
    let button = dynamic(move || {
        let valid = checked.valid(&card, input.with(|v| v.trim().to_owned()).as_str());
        let save = save.clone();
        small_button(label, Kind::Plain, !busy && valid, save).test_id("quick-save-factor-edit")
    });
    let cancel = {
        let wb = wb.clone();
        small_button("Cancel", Kind::Plain, true, move || {
            wb.update_quick(|q| {
                q.sample_edit = match q.sample_edit.take() {
                    Some(SampleEdit::AddLevel(factor)) => Some(SampleEdit::Levels(factor)),
                    _ => None,
                }
            })
        })
        .test_id("quick-cancel-factor-edit")
    };
    Some(
        view()
            .items_start()
            .gap(px(look::GAP_4))
            .child(rename)
            .child(
                row_of()
                    .gap(px(look::GAP_4))
                    .child(
                        crate::quick::view::field(input, "")
                            .w(px(look::row() * 5.0))
                            .readonly(busy)
                            .test_id("quick-factor-field")
                            .on_submit(move |_: &str| submit()),
                    )
                    .child(button)
                    .child(cancel),
            ),
    )
}

// ---- The sample sheet ---------------------------------------------------------

/// The sample sheet's card: each sheet by its file name with Take Factors
/// From It, and Import a Sample Sheet….
/// ATAC-seq's regions, in place of gene symbols: they are named by place,
/// and Nearby genes gives each its nearest gene.
fn regions_card(q: &Quick) -> Option<View> {
    let analysis = q
        .analysis
        .as_ref()
        .filter(|a| crate::quick::guided::atac_steps::is_atac(a))?;
    let regions = analysis
        .reads
        .as_ref()
        .and_then(|reads| reads.pipeline.as_deref())
        .and_then(|pipeline| pipeline.atac.as_ref())
        .map_or(0, |atac| atac.outputs.region_count);
    let chip = analysis.kind == sandhill_proto::GuidedKind::ChipCut;
    Some(
        sample_card(if chip { "Peaks" } else { "Regions" })
            .test_id("quick-regions-card")
            .child(note(if chip {
                format!(
                    "{} merged peaks of the antibody, named by place. Nearby genes gives each its nearest gene.",
                    crate::quick::guided::count(regions as u64)
                )
            } else {
                format!(
                    "{} consensus regions, named by place. Nearby genes gives each its nearest gene.",
                    crate::quick::guided::count(regions as u64)
                )
            })),
    )
}

fn sample_sheet_card(wb: &Workbench, q: &Quick, busy: bool) -> View {
    let p = gp();
    let sheets = sheet_columns(q);
    let mut card = sample_card("Sample sheet").test_id("quick-sample-sheet");
    let atac = q
        .analysis
        .as_ref()
        .is_some_and(crate::quick::guided::atac_steps::is_atac);
    if sheets.is_empty() && atac {
        card = card.child(note(
            "Groups came from Your reads. Import a sheet to add a batch or a donor.",
        ));
    } else if sheets.is_empty() {
        card = card.child(note(
            "No sample sheet loaded. Import one to say which condition each sample is in.",
        ));
    }
    for (ix, (sheet, key)) in sheets.into_iter().enumerate() {
        let file = crate::welcome::base_name(&sheet.file).to_owned();
        let (wb, name) = (wb.clone(), sheet.name.clone());
        card = card.child(
            view()
                .min_w(px(0.0))
                .max_w(relative(1.0))
                .items_start()
                .gap(px(look::GAP_4))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .min_w(px(0.0))
                        .max_w(relative(1.0))
                        .gap(px(look::GAP_4))
                        .child(icon("table", look::icon_small, p.muted))
                        .child(cell_text(file)),
                )
                .child(
                    small_button("Take Factors From It", Kind::Plain, !busy, move || {
                        wb.quick_factors_from(name.clone(), key.clone(), QuickFrom::Told)
                    })
                    .test_id(&format!("quick-factor-sheet-{ix}")),
                ),
        );
    }
    let import = wb.clone();
    card.child(
        small_button("Import a Sample Sheet...", Kind::Plain, !busy, move || {
            import.quick_import_sheet()
        })
        .test_id("quick-import-sheet"),
    )
}

/// The check aid's hands on Your samples (`samples …`): what its menus
/// and ticks do. Returns the text logged after `did: …`.
pub fn check(wb: &Workbench, arg: &str) -> Result<String, String> {
    let (cmd, rest) = arg.split_once(' ').unwrap_or((arg, ""));
    match cmd {
        "levels" => show_edit(wb, SampleEdit::Levels(rest.to_string())),
        "rename" => show_edit(wb, SampleEdit::RenameFactor(rest.to_string())),
        "new" => show_edit(wb, SampleEdit::AddFactor),
        // A factor with each sample's level, as Add Factor and the samples'
        // menus make it: `factor condition ctrl1=control,stim1=stimulated`.
        "factor" => {
            let (name, pairs) = rest.split_once(' ').ok_or("expected NAME SAMPLE=LEVEL,…")?;
            let pairs = pairs
                .split(',')
                .map(|pair| {
                    pair.split_once('=')
                        .map(|(s, l)| (s.trim().to_string(), l.trim().to_string()))
                        .ok_or(format!("expected SAMPLE=LEVEL, not {pair:?}"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            wb.quick_edit(crate::quick::Edit::AddFactor(
                sandhill_proto::QuickFactor::from_pairs(name.trim().to_string(), pairs),
            ));
        }
        "combine" => {
            let choices = wb.with_quick_untracked(factor_choices).ok_or("no Guide")?;
            show_edit(wb, SampleEdit::Combine(choices));
        }
        "keep" => {
            let (sample, on) = rest.rsplit_once(' ').ok_or("expected SAMPLE on|off")?;
            keep_samples(wb, vec![sample.to_string()], on == "on");
        }
        // Rename… on level N of FACTOR in Levels…, TEXT typed in its field.
        "rename-level" => {
            let parts: Vec<&str> = rest.splitn(3, ' ').collect();
            let (factor, at) = match parts[..] {
                [factor, at, ..] => (factor, at),
                _ => return Err("expected FACTOR N [TEXT]".into()),
            };
            let at: usize = at.parse().map_err(|e| format!("{at:?}: {e}"))?;
            let level = wb
                .with_quick_untracked(|q| {
                    factors(&q.card)
                        .iter()
                        .find(|f| f.name == factor)
                        .and_then(|f| f.levels.get(at).cloned())
                })
                .flatten()
                .ok_or("no such level")?;
            show_edit(wb, SampleEdit::RenameLevel(factor.to_string(), at, level));
            if let Some(text) = parts.get(2) {
                wb.with_quick_untracked(|q| q.inputs.map(|i| i.factor.set(text.to_string())));
            }
        }
        // A factor's column held mid-drag from FROM over TO (the landing
        // line shows), as a pointer holding it; `drop` lets go there.
        "drag" => {
            let (from, to) = rest.split_once(' ').ok_or("expected FROM TO")?;
            let parse = |n: &str| n.parse::<usize>().map_err(|e| format!("{n:?}: {e}"));
            wb.guide.factor_drag.set(Some(super::ColumnDrag {
                from: parse(from)?,
                to: parse(to)?,
                start: 0.0,
            }));
        }
        "drop" => {
            let drag = wb
                .guide
                .factor_drag
                .get_untracked()
                .ok_or("no column held")?;
            wb.guide.factor_drag.set(None);
            if drag.to != drag.from {
                move_factor(wb, drag.from, drag.to);
            }
        }
        // A click on a row, as the row's press.
        "select" => {
            let (sample, keys) = rest.split_once(' ').unwrap_or((rest, ""));
            let order: Vec<String> = wb
                .with_quick_untracked(|q| {
                    crate::quick::guided::counts_table(q)
                        .and_then(|t| t.samples.as_ref())
                        .and_then(sandhill_proto::Known::usable)
                        .cloned()
                })
                .flatten()
                .ok_or("no count table")?;
            let (shift, cmd) = (keys.contains("shift"), keys.contains("cmd"));
            wb.guide
                .sample_selection
                .update(|s| *s = s.click(&order, sample, shift, cmd));
        }
        // A level from a row's arrow, as its menu item.
        "level" => {
            let parts: Vec<&str> = rest.split_whitespace().collect();
            let [factor, sample, level] = parts[..] else {
                return Err("expected FACTOR SAMPLE LEVEL|-".into());
            };
            let targets = wb
                .guide
                .sample_selection
                .with_untracked(|s| s.targets(sample));
            set_level(
                wb,
                factor,
                &targets,
                (level != "-").then(|| level.to_string()),
            );
        }
        "fill" => {
            let names: Vec<String> = wb
                .with_quick_untracked(|q| {
                    let left = left_out(q);
                    crate::quick::guided::counts_table(q)
                        .and_then(|t| t.samples.as_ref())
                        .and_then(sandhill_proto::Known::usable)
                        .map(|all| {
                            all.iter()
                                .filter(|s| !left.iter().any(|l| l.sample == **s))
                                .cloned()
                                .collect()
                        })
                })
                .flatten()
                .ok_or("no count table")?;
            open_fill(wb, rest, &names);
        }
        "fill-part" => {
            let at: usize = rest.parse().map_err(|e| format!("{rest:?}: {e}"))?;
            let shown = wb.guide.fill.get_untracked().map(|mut f| {
                wb.in_window(|| f.show(at, |t| signal(t.to_string())));
                f
            });
            wb.guide.fill.set(shown);
        }
        "fill-text" | "fill-level" | "fill-drop" => {
            let (at, text) = rest.split_once(' ').unwrap_or((rest, ""));
            let at: usize = at.parse().map_err(|e| format!("{at:?}: {e}"))?;
            let row = wb
                .guide
                .fill
                .with_untracked(|f| f.as_ref().and_then(|f| f.rows.get(at).copied()))
                .ok_or("no such row")?;
            match cmd {
                "fill-text" => row.text.set(text.to_string()),
                "fill-level" => row.level.set(text.to_string()),
                _ => row.dropped.update(|d| *d = !*d),
            }
        }
        "fill-apply" => {
            let fill = wb.guide.fill.get_untracked().ok_or("no Fill from Names…")?;
            let names: Vec<String> = wb
                .with_quick_untracked(|q| {
                    let left = left_out(q);
                    crate::quick::guided::counts_table(q)
                        .and_then(|t| t.samples.as_ref())
                        .and_then(sandhill_proto::Known::usable)
                        .map(|all| {
                            all.iter()
                                .filter(|s| !left.iter().any(|l| l.sample == **s))
                                .cloned()
                                .collect::<Vec<_>>()
                        })
                })
                .flatten()
                .unwrap_or_default();
            let refs: Vec<&str> = names.iter().map(String::as_str).collect();
            let out = crate::quick::name_fill::outcome(&refs, &fill.rows_all());
            let levels = out.levels.into_iter().map(|(s, l)| (s, Some(l))).collect();
            batch(|| {
                wb.quick_edit(Edit::SetLevels(fill.factor.clone(), levels));
                close_fill(wb);
            });
        }
        "done" => {
            finish_reason(wb);
            wb.update_quick(|q| q.sample_edit = None);
        }
        "state" => {
            return Ok(wb
                .with_quick_untracked(|q| {
                    format!(
                        ": factors {:?}, left out {:?}, panel {:?}",
                        factors(&q.card)
                            .iter()
                            .map(|f| (f.name.clone(), f.levels.clone()))
                            .collect::<Vec<_>>(),
                        left_out(q)
                            .iter()
                            .map(|l| (l.sample.clone(), l.reason.clone()))
                            .collect::<Vec<_>>(),
                        q.sample_edit
                    )
                })
                .unwrap_or_default());
        }
        other => return Err(format!("no samples command {other:?}")),
    }
    Ok(String::new())
}
