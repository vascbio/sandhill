//! Your reads and Count the reads, drawn from plain values (the drawings'
//! screens 3, 4 and 5 in `docs/design/ui/fastq-bulk/screens-page.html`),
//! with what each button does given by the caller, so every state is drawn
//! in the tests without a window.

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{
    GuidedOutcome, ReadsOrganism, ReadsSample, ReadsSampleProgress, ReadsSampleStage,
    ReadsSelection, ReadsSheet, ReadsStage, ReadsToolsState,
};

use super::words::{self, Device, Way};
use super::{Matching, ReadsGuide, cells, reference_send, references};
use crate::icons::{icon, picture};
use crate::look::{self, columns::cut_text};
use crate::quick::guided::copying::{copies, typed, yes_no};
use crate::quick::guided::view::{
    GUIDE_CARD_WIDTH, beside_notes, bold, check_line, column, prose, result_table, row, t,
    text_tile,
};
use crate::quick::single_cell::python::download::decimal_size;
use crate::quick::view::{
    GUIDE_NUMBER_FIELD, field, gp, line, pill, red_button, small_button, stop_button,
};
use crate::units::duration;
use crate::welcome::widgets::{self, Kind};

/// The width of reads notes, including when they sit below the results.
pub(crate) const READS_NOTE_WIDTH: f32 = 560.0;

/// A button's work, from the caller.
pub type Act = Rc<dyn Fn()>;

pub(crate) fn act(a: &Act) -> impl Fn() + 'static {
    let a = a.clone();
    move || a()
}

pub(crate) fn title(s: &str) -> Text {
    text(s.to_string())
        .text_size(move || px(look::title()))
        .line_height(look::title_line())
        .font_weight(FontWeight::SEMIBOLD)
}

pub(crate) fn muted(s: impl Into<String>) -> View {
    view().child(line(s.into(), gp().muted).max_w(|| px(look::reading_measure())))
}

/// A line with its mark: met, a warning (tinted) or failed (tinted).
pub(crate) fn mark_line(outcome: GuidedOutcome, text: impl Into<String>, tint: bool) -> View {
    let p = gp();
    let line = check_line(&sandhill_proto::GuidedCheck {
        outcome,
        text: text.into(),
    })
    .w_full()
    .max_w(|| px(look::reading_measure()));
    if tint && outcome != GuidedOutcome::Pass {
        let color = if outcome == GuidedOutcome::Fail {
            p.err
        } else {
            p.warn
        };
        line.rounded(px(look::CONTROL_RADIUS))
            .p(px(look::GAP_6))
            .bg(AdaptiveColor::new(
                color.light.alpha(look::ROW_HOVER / 100.0),
                color.dark.alpha(look::ROW_HOVER / 100.0),
            ))
    } else {
        line
    }
}

pub(crate) fn ok_line(text: impl Into<String>) -> View {
    mark_line(GuidedOutcome::Pass, text, false)
}

/// A card beside a table: a bold title over its lines.
pub(crate) fn card(heading: &str) -> View {
    let p = gp();
    view()
        .items_start()
        .w(px(look::row() * 9.0))
        .flex_none()
        .gap(px(look::GAP_4))
        .p(px(look::GAP_8))
        .rounded(px(look::RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .child(
            text(heading.to_string())
                .text_size(move || px(look::group_heading()))
                .font_weight(FontWeight::SEMIBOLD),
        )
}

/// A table's cell of `width` rows' height.
pub(crate) fn cell(width: f32) -> View {
    view()
        .w(px(width))
        .flex_none()
        .pr(px(look::GAP_6))
        .justify_center()
        .overflow_hidden()
}

/// A cell for what may be long without end (files, a reason): `least` wide,
/// more where the table has room, the whole under the pointer where it is cut.
pub(crate) fn long_cell(least: f32, text: View) -> View {
    cell(least).flex_grow(1.0).child(text)
}

pub(crate) fn cell_text(s: impl Into<String>) -> Text {
    widgets::line(s).text_size(move || px(look::small()))
}

/// A numeric column fits its heading and every formatted value, including
/// the tabular digits used in the rows.
pub(crate) fn numeric_column_width<'a>(
    heading: &str,
    values: impl IntoIterator<Item = &'a str>,
) -> f32 {
    look::columns::column(heading).digits(values).width()
}

pub(crate) fn numeric_cell(width: f32, label: Text) -> View {
    cell(width)
        .pr(px(look::GAP_4))
        .child(label.w_full().text_right())
}

pub(crate) fn table_row(header: bool, odd: bool) -> View {
    let p = gp();
    let r = view()
        .flex_row()
        .items_center()
        .h(move || px(look::row()))
        .flex_shrink_0()
        .px(px(look::GAP_8))
        .border_b(px(look::HAIRLINE))
        .border_b_color(p.line);
    if header {
        r.bg(p.ink(look::ROW_HOVER))
    } else if odd {
        r.bg(p.ink(look::ROW_HOVER / 2.0))
    } else {
        r
    }
}

/// A step's table: its text selects and copies (`guided::copying`).
pub(crate) fn table_box() -> View {
    copies(table_frame())
}

/// The frame round a table, and round the methods' words.
pub(crate) fn table_frame() -> View {
    let p = gp();
    view()
        .flex_none()
        .self_start()
        .max_w(relative(1.0))
        .rounded(px(look::CONTROL_RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .overflow_hidden()
}

pub(crate) use look::wide::sideways;

/// A step's table in the one scroller for wide tables.
pub(crate) fn scrolling_table(table: View, columns_width: f32) -> View {
    let width = look::columns::with_insets(columns_width);
    view()
        .w_full()
        .min_w(px(0.0))
        .child(sideways().w_full().child(table.min_w(px(width))))
}

/// The same for a table with a [`long_cell`]: as wide as the page has room
/// for, from `least` to `whole`, where the long column shows whole too.
pub(crate) fn growing_table(table: View, least: f32, whole: f32) -> View {
    let whole = look::columns::with_insets(whole);
    scrolling_table(table.w_full().max_w(px(whole)), least)
}

/// A tick with no words, named for the screen reader; a dash when some
/// are ticked.
pub(crate) fn tick(
    on: Option<bool>,
    usable: bool,
    label: &str,
    change: impl Fn(bool) + 'static,
) -> View {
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

// ---- Your reads -------------------------------------------------------------

/// What Your reads shows.
pub struct ReadsPage<'a> {
    pub device: Device<'a>,
    pub selection: &'a ReadsSelection,
    /// The reads folder: where the files were found.
    pub folder: String,
    /// The sample sheet's file name, if one was chosen.
    pub sheet_name: Option<String>,
    pub reads: &'a ReadsGuide,
    /// Counting has started: the samples are fixed.
    pub fixed: bool,
    /// The name being typed for the row being renamed.
    pub rename: Signal<String>,
    /// The name typed for your own reference.
    pub reference_name: Signal<String>,
    /// A plan's samples that didn't come: the plan's line says so, so the
    /// sheet doesn't warn about them too (question 902).
    pub planned_missing: Vec<String>,
    /// A Bulk RNA-seq analysis made from data: its reads may hold several
    /// experiments (`docs/design/experiment-groups-plan.md`).
    pub experiments: bool,
}

impl ReadsPage<'_> {
    /// The Experiment column shows: the samples are in two or more
    /// experiments, or Several Experiments… opened it.
    pub fn experiment_column(&self) -> bool {
        self.experiments
            && !self.reads.single_cell
            && (self.selection.has_experiments() || self.reads.experiments_open)
    }
}

/// What Your reads' buttons do.
#[derive(Clone)]
pub struct ReadsActions {
    pub organism: Rc<dyn Fn(ReadsOrganism)>,
    pub(crate) reference: Rc<dyn Fn(references::Pick)>,
    pub tick: Rc<dyn Fn(Option<usize>, bool)>,
    /// A row's ⋯: Change Files… and Rename….
    pub menu: Rc<dyn Fn(usize)>,
    pub rename_done: Act,
    pub rename_cancel: Act,
    pub sheet: Act,
    /// Confirm one guess (its sheet name) or all.
    pub confirm: Rc<dyn Fn(Option<String>)>,
    pub next: Act,
    /// The quick check's answers: Don't Count, Go On, Change Files….
    pub(crate) fix: Rc<dyn Fn(cells::Fix)>,
    /// Read the flagged `_1` and `_2` files as two samples each (Q1172).
    pub two_samples: Act,
    /// A row's Experiment menu.
    pub experiment: Rc<dyn Fn(usize)>,
    /// Several Experiments… (true) or One Experiment (false).
    pub experiments: Rc<dyn Fn(bool)>,
    /// New Experiment…'s name typed, or Escape.
    pub experiment_named: Act,
    pub experiment_cancel: Act,
}

/// Samples whose files named `_1` and `_2` may be two samples: each
/// sentence, and Read as Two Samples while the samples can change (Q1109,
/// Q1172).
pub(crate) fn ends_lines(
    ends: &[(String, String)],
    selection: &ReadsSelection,
    editable: bool,
    two_samples: &Act,
) -> Option<View> {
    let p = gp();
    let shown: Vec<&(String, String)> = ends
        .iter()
        .filter(|(name, _)| selection.samples.iter().any(|s| s.name == *name))
        .collect();
    if shown.is_empty() {
        return None;
    }
    let mut lines = view().gap(px(look::GAP_6));
    for (_, text) in &shown {
        lines = lines.child(mark_line(GuidedOutcome::Warning, text.clone(), true));
    }
    Some(
        lines.child(
            row()
                .child(
                    small_button(
                        if shown.len() == 1 {
                            "Read as Two Samples"
                        } else {
                            "Read Each as Two Samples"
                        },
                        Kind::Plain,
                        editable,
                        act(two_samples),
                    )
                    .test_id("reads-two-samples"),
                )
                .child(line(
                    "If they are the two ends of the same reads, leave them as they are.",
                    p.muted,
                )),
        ),
    )
}

/// The checks above the table.
fn reads_checks(page: &ReadsPage, matching: Option<&Matching>, a: &ReadsActions) -> View {
    let p = gp();
    let samples = &page.selection.samples;
    let mut list = view().gap(px(look::GAP_4));
    list = list.child(ok_line(if page.reads.single_cell {
        "Each library has paired reads."
    } else {
        words::pairs_check(samples)
    }));
    list = list.children(ends_lines(
        &page.reads.ends_differ,
        page.selection,
        !page.fixed && !page.reads.saving,
        &a.two_samples,
    ));
    match (&page.reads.sheet, matching) {
        (Some(Err(err)), _) => {
            list = list.child(mark_line(GuidedOutcome::Fail, err.clone(), true));
        }
        (Some(Ok(_)), Some(m)) => {
            let unmatched = super::unexplained(&m.unmatched, &page.planned_missing);
            let open = page.reads.open_guesses(samples);
            if open > 0 {
                list = list.child(mark_line(
                    GuidedOutcome::Warning,
                    words::sheet_guesses(page.sheet_name.as_deref().unwrap_or("The sheet"), open),
                    true,
                ));
            } else if unmatched.is_empty() {
                list = list.child(ok_line(words::sheet_names_all(
                    m.exact.len() + m.guesses.len(),
                )));
            }
            if !unmatched.is_empty() {
                list = list.child(mark_line(
                    GuidedOutcome::Warning,
                    format!(
                        "No sample matches {} in the sheet.",
                        crate::quick::guided::listed(&unmatched)
                    ),
                    true,
                ));
            }
        }
        _ => {}
    }
    let _ = p;
    list
}

/// The table of samples: tick, name, single or paired, files, size, ⋯.
fn reads_table(page: &ReadsPage, a: &ReadsActions) -> View {
    let p = gp();
    let samples = &page.selection.samples;
    let usable = !page.fixed && !page.reads.saving;
    let row_h = look::row();
    let single_cell = page.reads.single_cell;
    let experiments = page.experiment_column();
    let rows: Vec<ReadsRow> = (samples.iter())
        .map(|sample| reads_row(page, sample, single_cell))
        .collect();
    // Each as wide as what it holds, never narrower than drawn; the files
    // are cut where the page has no more room for them.
    use look::columns::column as fits;
    let tick_w = fits("Count")
        .beside_heading(look::icon() + look::GAP_4)
        .least(row_h * 3.0)
        .width();
    let name_w = fits(if single_cell { "Library" } else { "Sample" })
        .words(samples.iter().map(|s| &s.name))
        .least(row_h * 4.5)
        .width();
    let sample_w = fits("Sample")
        .words(samples.iter().map(|s| s.sample_name()))
        .least(row_h * 4.5)
        .width();
    let experiment_w = fits("Experiment")
        .holds(crate::quick::samples::view::caret_button_width(
            samples.iter().map(experiment_name),
        ))
        .least(row_h * 5.2)
        .width()
        + look::GAP_2;
    let reads_heading = if single_cell {
        "Runs and lanes"
    } else {
        "Reads"
    };
    let reads_w = fits(reads_heading)
        .words(rows.iter().map(|r| &r.layout))
        .least(row_h * if single_cell { 5.0 } else { 2.5 })
        .width();
    let files_w = row_h * 11.0;
    let files_whole = fits("Files")
        .words(rows.iter().map(|r| &r.files))
        .least(files_w)
        .width();
    let size_w = fits("Size")
        .digits(rows.iter().map(|r| &r.size))
        .least(row_h * 2.8)
        .width();
    let kit_w = fits("Kit")
        .words(rows.iter().map(|r| &r.kit))
        .least(row_h * 8.0)
        .width();
    let more_w = row_h * 1.2;
    let ticked = samples.iter().filter(|s| s.included).count();
    let all = if ticked == samples.len() && ticked > 0 {
        Some(true)
    } else if ticked == 0 {
        Some(false)
    } else {
        None
    };
    let bold_cell = |s: &str| cell_text(s.to_string()).font_weight(FontWeight::SEMIBOLD);
    let all_tick = {
        let a = a.tick.clone();
        tick(all, usable, "Count all samples", move |on| a(None, on)).test_id("reads-tick-all")
    };
    let header = table_row(true, false)
        .child(
            cell(tick_w).child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_4))
                    .child(all_tick)
                    .child(bold_cell("Count")),
            ),
        )
        .child(cell(name_w).child(bold_cell(if single_cell { "Library" } else { "Sample" })))
        .children(single_cell.then(|| cell(sample_w).child(bold_cell("Sample"))))
        .children(experiments.then(|| cell(experiment_w).child(bold_cell("Experiment"))))
        .child(cell(reads_w).child(bold_cell(reads_heading)))
        .child(long_cell(files_w, view().child(bold_cell("Files"))))
        .child(cell(size_w).items_end().child(bold_cell("Size")))
        .children(single_cell.then(|| cell(kit_w).child(bold_cell("Kit"))))
        .child(cell(more_w));
    let mut table = table_box().test_id("reads-table").child(header);
    // A sample left out once counting started (Don't Count, Leave Out) is
    // no longer counted: its row reads as unticked.
    let left_out = |name: &str| {
        page.reads
            .state
            .as_ref()
            .is_some_and(|state| state.left_out.iter().any(|l| l.sample == name))
    };
    for (ix, (sample, words)) in samples.iter().zip(rows).enumerate() {
        let counted = sample.included && !left_out(&sample.name);
        let colour = if counted { p.text } else { p.muted };
        let name_cell = |sample_name, label: &str| {
            let width = if sample_name { sample_w } else { name_w };
            let contents = if page.reads.renaming == Some((ix, sample_name)) {
                let (done, cancel) = (a.rename_done.clone(), a.rename_cancel.clone());
                view()
                    .child(widgets::on_escape(
                        field(page.rename, "")
                            .w(px(width - look::GAP_6))
                            .label(if sample_name {
                                format!("Sample name for {}", sample.name)
                            } else {
                                format!("New name for {}", sample.name)
                            })
                            .test_id("reads-rename-field")
                            .on_submit(move |_: &str| done()),
                        move || cancel(),
                    ))
                    .child(typed(page.rename))
            } else {
                view().child(cell_text(label.to_owned()).text_color(colour))
            };
            cell(width).child(contents)
        };
        let toggle = {
            let a = a.tick.clone();
            tick(
                Some(counted),
                usable,
                &format!("Count {}", sample.name),
                move |on| a(Some(ix), on),
            )
            .test_id(&format!("reads-tick-{ix}"))
        };
        let menu = {
            let a = a.menu.clone();
            let b = widgets::icon_button("more", false)
                .label(format!("{}’s files and name", sample.name))
                .test_id(&format!("reads-menu-{ix}"));
            if usable {
                b.on_press(move || a(ix))
            } else {
                widgets::enabled(b, false)
            }
        };
        let experiment_cell = || {
            let contents = if page.reads.naming_experiment == Some(ix) {
                let (done, cancel) = (a.experiment_named.clone(), a.experiment_cancel.clone());
                view()
                    .child(widgets::on_escape(
                        field(page.rename, "")
                            .w(px(experiment_w - look::GAP_6))
                            .label(format!("New experiment for {}", sample.name))
                            .test_id("reads-experiment-field")
                            .on_submit(move |_: &str| done()),
                        move || cancel(),
                    ))
                    .child(typed(page.rename))
            } else {
                let open = a.experiment.clone();
                crate::quick::samples::view::caret_button(
                    experiment_name(sample),
                    usable && sample.included,
                    experiment_w - look::GAP_8,
                    &format!("reads-experiment-{ix}"),
                    move || open(ix),
                )
            };
            cell(experiment_w).child(contents)
        };
        table = table.child(
            table_row(false, ix % 2 == 1)
                .test_id(&format!("reads-row-{ix}"))
                .child(cell(tick_w).child(toggle).child(yes_no(counted)))
                .child(name_cell(false, &sample.name))
                .children(single_cell.then(|| name_cell(true, sample.sample_name())))
                .children(experiments.then(experiment_cell))
                .child(cell(reads_w).child(cell_text(words.layout).text_color(colour)))
                .child(long_cell(
                    files_w,
                    cut_text(words.files, |t| {
                        t.text_overflow(nsh_core::EllipsizeMode::Middle)
                            .text_color(colour)
                    }),
                ))
                .child(
                    cell(size_w)
                        .items_end()
                        .child(cell_text(words.size).tabular_nums().text_color(colour)),
                )
                .children(
                    single_cell.then(|| cell(kit_w).child(cell_text(words.kit).text_color(colour))),
                )
                .child(cell(more_w).child(menu)),
        );
    }
    let mut columns = tick_w + name_w + reads_w + files_w + size_w + more_w;
    if single_cell {
        columns += sample_w + kit_w;
    }
    if experiments {
        columns += experiment_w;
    }
    growing_table(table, columns, columns + files_whole - files_w)
}

/// A row's words in the table of samples.
struct ReadsRow {
    layout: String,
    files: String,
    size: String,
    kit: String,
}

fn experiment_name(sample: &sandhill_proto::ReadsSample) -> &str {
    sample
        .experiment
        .as_deref()
        .unwrap_or("Not in an experiment")
}

fn reads_row(
    page: &ReadsPage,
    sample: &sandhill_proto::ReadsSample,
    single_cell: bool,
) -> ReadsRow {
    let paired = sample.lanes.first().is_some_and(|l| l.read2.is_some());
    let evidence = page.reads.state.as_ref().and_then(|state| {
        state
            .quick_check
            .samples
            .iter()
            .find(|row| row.sample == sample.name)?
            .kit
            .as_ref()
    });
    let found = evidence.and_then(|row| row.kit).or(sample.kit);
    let kit = found
        .map(|kit| {
            evidence.map_or_else(
                || kit.label().into(),
                |row| format!("{} · {:.0}% valid", kit.label(), row.percent_valid_barcodes),
            )
        })
        .unwrap_or_else(|| "Find from reads".into());
    let layout = if single_cell {
        let runs = sample
            .lanes
            .iter()
            .map(|lane| lane.run.as_deref())
            .collect::<std::collections::HashSet<_>>()
            .len();
        let lanes = sample.lanes.len();
        format!(
            "{runs} {} · {lanes} {}",
            if runs == 1 { "run" } else { "runs" },
            if lanes == 1 { "lane" } else { "lanes" }
        )
    } else if paired {
        "Paired".into()
    } else {
        "Single".into()
    };
    let files: Vec<&str> = sample
        .lanes
        .iter()
        .flat_map(|l| l.files())
        .map(|f| words::file_name(&f.path))
        .collect();
    ReadsRow {
        layout,
        files: files.join(", "),
        size: decimal_size(words::sample_bytes(sample)),
        kit,
    }
}

/// The quiet button under the table: Several Experiments… adds the
/// Experiment column; One Experiment takes it away, every sample back in
/// the one experiment (`docs/design/experiment-groups-plan.md`, section
/// 3.1). Neither once counting has started.
fn experiments_button(page: &ReadsPage, a: &ReadsActions) -> Option<View> {
    if !page.experiments || page.reads.single_cell || page.fixed {
        return None;
    }
    let shown = page.experiment_column();
    let flip = a.experiments.clone();
    Some(
        row().child(
            small_button(
                if shown {
                    "One Experiment"
                } else {
                    "Several Experiments…"
                },
                Kind::Plain,
                !page.reads.saving,
                move || flip(!shown),
            )
            .test_id("reads-experiments-button"),
        ),
    )
}

fn sheet_card(page: &ReadsPage, a: &ReadsActions, matching: Option<&Matching>) -> View {
    let p = gp();
    let usable = !page.fixed && !page.reads.saving;
    let samples = &page.selection.samples;
    let mut c = card("Sample sheet").test_id("reads-sheet-card");
    match (&page.sheet_name, &page.reads.sheet) {
        (Some(name), sheet) => {
            c = c.child(t(name.clone()));
            let detail = match (sheet, matching) {
                (Some(Ok(ReadsSheet::Conditions { columns, .. })), Some(m)) => {
                    let open = page.reads.open_guesses(samples);
                    let matched = m.exact.len() + m.guesses.len() - open;
                    Some(words::sheet_card(matched, open, samples.len(), columns))
                }
                (Some(Ok(ReadsSheet::NfCore { .. })), _) => {
                    Some("Used as written: its samples and their files.".to_string())
                }
                (None, _) => Some("Reading it…".to_string()),
                _ => None,
            };
            if let Some(detail) = detail {
                c = c.child(line(detail, p.muted));
            }
            c = c.child(
                small_button("Choose Another…", Kind::Plain, usable, act(&a.sheet))
                    .test_id("reads-choose-sheet"),
            );
        }
        (None, _) => {
            c = c.child(line(words::NO_SHEET, p.muted)).child(
                small_button("Choose a Sample Sheet…", Kind::Plain, usable, act(&a.sheet))
                    .test_id("reads-choose-sheet"),
            );
        }
    }
    c
}

/// The sheet's guesses, confirmed as in GEO's matching table.
fn matching_box(page: &ReadsPage, a: &ReadsActions, m: &Matching) -> Option<View> {
    let p = gp();
    let open: Vec<&(String, String)> = m
        .guesses
        .iter()
        .filter(|(name, _)| !page.reads.confirmed.contains(name))
        .collect();
    if open.is_empty() {
        return None;
    }
    let sheet = page
        .sheet_name
        .clone()
        .unwrap_or_else(|| "the sheet".into());
    let n = open.len();
    let head = view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_12))
        .px(px(look::GAP_12))
        .py(px(look::GAP_8))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(look::GAP_2))
                .child(
                    t(format!("Matching {sheet} to the samples found"))
                        .font_weight(FontWeight::MEDIUM),
                )
                .child(line(
                    format!(
                        "{} {} by name. {n} {}: the same name apart from case and “_”.",
                        m.exact.len(),
                        if m.exact.len() == 1 {
                            "row matches"
                        } else {
                            "rows match"
                        },
                        if n == 1 { "is a guess" } else { "are guesses" }
                    ),
                    p.muted,
                )),
        )
        .child({
            let confirm = a.confirm.clone();
            small_button(
                &format!("Confirm {n} {}", if n == 1 { "Guess" } else { "Guesses" }),
                Kind::Primary,
                !page.reads.saving,
                move || confirm(None),
            )
            .test_id("reads-confirm-all")
        });
    let mut b = view()
        .max_w(px(GUIDE_CARD_WIDTH))
        .rounded(px(look::RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .test_id("reads-matching")
        .child(head);
    for (ix, (name, sample)) in open.iter().take(3).enumerate() {
        let confirm = a.confirm.clone();
        let name = name.clone();
        b = b.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_12))
                .px(px(look::GAP_12))
                .py(px(look::GAP_8))
                .border_t(px(look::HAIRLINE))
                .border_t_color(p.line)
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(t(format!("{name} → {sample}")))
                        .child(line("Guess", p.muted)),
                )
                .child(
                    small_button("Confirm", Kind::Plain, !page.reads.saving, move || {
                        confirm(Some(name.clone()))
                    })
                    .test_id(&format!("reads-confirm-{ix}")),
                ),
        );
    }
    if n > 3 {
        let rest: Vec<String> = open.iter().skip(3).map(|(name, _)| name.clone()).collect();
        b = b.child(
            view()
                .px(px(look::GAP_12))
                .py(px(look::GAP_8))
                .border_t(px(look::HAIRLINE))
                .border_t_color(p.line)
                .child(line(
                    format!(
                        "{} {} guesses too.",
                        crate::quick::guided::listed(&rest),
                        if rest.len() == 1 {
                            "is one of the"
                        } else {
                            "are"
                        }
                    )
                    .replace("is one of the guesses too.", "is a guess too."),
                    p.muted,
                )),
        );
    }
    Some(b)
}

/// The files set aside, with their reasons.
fn set_aside(page: &ReadsPage) -> Option<View> {
    let p = gp();
    let excluded = page
        .reads
        .found
        .as_ref()
        .and_then(|found| found.as_ref().ok())
        .map_or(&[][..], |found| found.excluded.as_slice());
    // Libraries or samples left out once counting started (Don't Count
    // after the quick check, or Leave Out after a failure).
    let left = page
        .reads
        .state
        .as_ref()
        .map_or(&[][..], |state| state.left_out.as_slice());
    if excluded.is_empty() && left.is_empty() {
        return None;
    }
    let mut list = view()
        .gap(px(look::GAP_4))
        .max_w(|| px(look::reading_measure()))
        .test_id("reads-set-aside")
        .child(
            text("Set aside")
                .text_size(move || px(look::group_heading()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.muted)
                .pt(px(look::GAP_8)),
        );
    for excluded in excluded {
        let name = words::file_name(&excluded.file.path).to_string();
        list = list.child(
            view()
                .flex_row()
                .items_start()
                .gap(px(look::GAP_6))
                .child(view().mt(px(1.0)).child(picture(&name, look::icon_small)))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(t(name))
                        .child(line(words::aside_reason(excluded), p.muted)),
                ),
        );
    }
    for library in left {
        if page.reads.single_cell {
            list = list.child(
                row()
                    .child(icon("folder", look::icon_small, p.muted))
                    .child(t(library.sample.clone()))
                    .child(line(library.reason.clone(), p.muted)),
            );
            continue;
        }
        // One line that wraps: the sample, then why it isn't counted.
        list = list.child(
            view()
                .flex_row()
                .items_start()
                .gap(px(look::GAP_6))
                .child(
                    view()
                        .mt(px(1.0))
                        .child(icon("folder", look::icon_small, p.muted)),
                )
                .child(
                    line(
                        format!(
                            "{} · {}",
                            library.sample,
                            super::check::curly(&library.reason)
                        ),
                        p.muted,
                    )
                    .flex_1()
                    .min_w(px(0.0)),
                ),
        );
    }
    Some(list)
}

/// Your reads' page.
pub fn reads_body(page: &ReadsPage, a: &ReadsActions) -> View {
    let p = gp();
    let samples = &page.selection.samples;
    let matching = page.reads.matching(samples);
    let usable = !page.fixed && !page.reads.saving;
    let organism = {
        let pick = |o: ReadsOrganism, label: &str| {
            let choose = a.organism.clone();
            let picked = page.selection.organism == o;
            let pl = pill(label, picked, move || choose(o))
                .test_id(&format!("reads-organism-{}", o.name()));
            if usable || picked {
                pl
            } else {
                widgets::enabled(pl, false)
            }
        };
        // Other… opens the published species and your own files, for
        // single-cell and the quick count alike (`references`).
        let other = {
            let choose = a.reference.clone();
            let other = pill(
                "Other…",
                page.selection.organism == ReadsOrganism::Other,
                move || choose(references::Pick::Open),
            )
            .test_id("reads-organism-other");
            if usable {
                other
            } else {
                widgets::enabled(other, false)
            }
        };
        row()
            .child(t("Organism"))
            .child(
                view()
                    .flex_row()
                    .gap(px(look::GAP_2))
                    .child(pick(ReadsOrganism::Human, "Human"))
                    .child(pick(ReadsOrganism::Mouse, "Mouse"))
                    .child(other),
            )
            .child(line(words::ORGANISM_LINE, p.muted))
    };
    let state = page
        .reads
        .state
        .as_ref()
        .filter(|_| !page.reads.single_cell);
    let files = super::check::files(samples);
    let mut cards = view()
        .gap(px(look::GAP_8))
        .child(sheet_card(page, a, matching.as_ref()));
    if !page.reads.single_cell {
        let started = page.reads.started();
        if let Some(said) =
            state.and_then(|state| super::check::checksum_card(state, started, files))
        {
            cards = cards.child(
                card("Checksums")
                    .test_id("reads-checksums-card")
                    .child(line(said, p.muted)),
            );
        }
        cards = cards.child(
            card("Quick check")
                .test_id("reads-quick-card")
                .child(line(super::check::quick_card(state), p.muted)),
        );
    }
    let lay = view()
        .flex_row()
        .flex_wrap()
        .items_start()
        .gap(px(look::GAP_8))
        .child(reads_table(page, a))
        .child(cards);
    let mut body = column()
        .test_id("reads-page")
        .child(title("Your reads"))
        .child(prose(if page.reads.single_cell {
            cells::READS
        } else {
            words::READS_EXPLANATION
        }))
        .child(muted(words::LINKED));
    if page.fixed {
        body = body.child(muted("The samples are fixed after counting starts."));
    }
    body = body.child(reads_checks(page, matching.as_ref(), a));
    if let Some(state) = state {
        body = body.child(super::check::reads_lines(
            state,
            files,
            &a.fix,
            !page.reads.sending && !page.reads.saving,
        ));
    }
    body = body
        .child(
            bold(if page.reads.single_cell {
                words::cell_summary(samples, &page.folder)
            } else {
                words::summary(samples, &page.folder)
            })
            .test_id("reads-summary"),
        )
        .children(
            words::experiments_line(samples, page.reads.experiments_from)
                .filter(|_| page.experiments && !page.reads.single_cell)
                .map(|said| {
                    view()
                        .test_id("reads-experiments-line")
                        .child(line(said, p.muted).max_w(|| px(look::reading_measure())))
                }),
        )
        .child(organism)
        .children(
            page.selection
                .reference
                .as_ref()
                .map(|reference| muted(format!("Reference · {}", words::choice_name(reference)))),
        )
        .children(references::picker(page, a))
        .child(lay)
        .children(experiments_button(page, a))
        .children(matching.as_ref().and_then(|m| matching_box(page, a, m)))
        .children(set_aside(page));
    if let Some(Err(err)) = &page.reads.found {
        body = body.child(muted(err.clone()));
    }
    if let Some(err) = &page.reads.save_error {
        body = body
            .child(view().child(line(err.clone(), p.err).max_w(|| px(look::reading_measure()))));
    }
    body
}

/// The mark of a footer whose work runs: the running mark (Juanjose,
/// 2026-12-07, Q925, still since 2026-12-13, Q1292; it was the warning triangle, which stays for
/// problems).
pub(crate) const SPINNER: &str = "spinner";

/// The footer's mark and line, then buttons.
pub(crate) fn footer_bar(
    mark: Option<(&'static str, AdaptiveColor)>,
    message: String,
    buttons: Vec<View>,
) -> View {
    let p = gp();
    let mark: View = match mark {
        Some((SPINNER, _)) => look::motion::spinner(look::icon_small),
        Some((name, color)) => view().child(icon(name, look::icon_small, color)),
        None => view()
            .size(move || px(look::icon_small()))
            .rounded_full()
            .border_1()
            .border_color(p.faint),
    };
    let mut bar = view()
        .flex_row()
        .items_center()
        .flex_none()
        .min_h(move || px(look::row()))
        .gap(px(look::GAP_8))
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
        .bg(look::liquid::washed(p.chrome))
        .border_t(px(look::HAIRLINE))
        .border_t_color(p.line)
        .test_id("guided-footer")
        .child(mark)
        .child(
            t(message)
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .flex_1()
                .min_w(px(0.0))
                .test_id("guided-footer-message"),
        );
    for b in buttons {
        bar = bar.child(b);
    }
    bar
}

/// Your reads' footer: Continue, once a sheet's guesses are confirmed.
pub fn reads_footer(page: &ReadsPage, a: &ReadsActions) -> View {
    let p = gp();
    let open = page.reads.open_guesses(&page.selection.samples);
    let none = !page.selection.samples.iter().any(|s| s.included);
    let (mark, message) = if open > 0 {
        (
            Some(("warning", p.warn)),
            words::confirm_guesses_footer(open),
        )
    } else if none {
        (
            Some(("warning", p.warn)),
            words::pairs_check(&[]).to_string(),
        )
    } else {
        (Some(("step.done", p.ok)), "Ready to continue".to_string())
    };
    footer_bar(
        mark,
        message,
        vec![
            small_button(
                "Continue",
                Kind::Primary,
                open == 0 && !none && !page.reads.saving,
                act(&a.next),
            )
            .test_id("guided-continue"),
        ],
    )
}

// ---- Count the reads ------------------------------------------------------

/// What Count the reads shows.
pub struct CountPage<'a> {
    pub device: Device<'a>,
    pub organism: ReadsOrganism,
    /// The samples ticked in Your reads.
    pub samples: usize,
    /// The samples are all paired-end: "Read pairs", else "Reads".
    pub paired: bool,
    pub reads: &'a ReadsGuide,
    /// The step is done or done with a warning in the record.
    pub finished: bool,
    /// Today, as the background program writes dates ("2026-11-27").
    pub today: String,
    /// The reference folder is the device's default.
    pub default_folder: bool,
    /// Change…'s cores field.
    pub cores: Signal<String>,
    pub cells_loaded: Signal<String>,
    /// How many genes the count table has, once read.
    pub genes: Option<u64>,
    /// The ticked samples' reads, which keeping the trimmed reads takes
    /// about again.
    pub reads_bytes: u64,
    /// Results beside their notes.
    pub wide: bool,
    /// On a server, before counting starts: the line offering the full
    /// pipeline.
    pub way_line: bool,
    /// Both counts: the Counts pills, with the line beside them.
    pub pills: Option<Option<String>>,
    /// A second count beside the full pipeline's counts in use.
    pub second: bool,
    /// The reference the record says counting uses, for its line when the
    /// review hasn't been read (an analysis opened after a stop).
    pub reference: Option<&'a sandhill_proto::ReadsReferenceUsed>,
}

/// What Count the reads' buttons do.
#[derive(Clone)]
pub struct CountActions {
    /// Use the Full Pipeline…, and the pills.
    pub way: Rc<dyn Fn(super::pipeline::Way)>,
    /// The footer's Set Up and Count: opens the review.
    pub review: Act,
    pub cancel_review: Act,
    /// The review's verb.
    pub start: Act,
    pub script: Act,
    pub allow: Rc<dyn Fn(bool)>,
    /// Change… or Hide Choices.
    pub change: Act,
    pub keep: Rc<dyn Fn(bool)>,
    pub apply: Act,
    pub folder: Act,
    pub server: Act,
    pub space: Act,
    pub stop_ask: Act,
    pub stop_cancel: Act,
    pub stop: Act,
    pub resume: Act,
    pub log: Act,
    pub next: Act,
    pub table: Rc<dyn Fn(&'static str)>,
    pub(crate) fix: Rc<dyn Fn(cells::Fix)>,
    /// The small map's stations: their popups (Q1181). None where there is
    /// no workbench.
    pub(crate) map: Option<super::metro::MapActs>,
}

/// Where the count is, for the page and the footer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Not started: what will happen, Change…, the review.
    Before,
    Running,
    /// Stopped or failed before the counts were made.
    Stopped,
    /// The counts are there (some samples may have failed).
    Done,
}

pub fn phase(page: &CountPage) -> Phase {
    let Some(state) = &page.reads.state else {
        return if page.finished {
            Phase::Done
        } else {
            Phase::Before
        };
    };
    if words::running(state.stage) {
        Phase::Running
    } else if exclusions_pending(state) {
        Phase::Stopped
    } else if state.counts.is_some() || page.finished {
        Phase::Done
    } else if state.stage == ReadsStage::NotStarted && state.started_at.is_none() {
        Phase::Before
    } else {
        Phase::Stopped
    }
}

fn exclusions_pending(state: &sandhill_proto::ReadsRunState) -> bool {
    !state.single_cell
        && state.can_continue
        && state.counts.is_some()
        && state
            .left_out
            .iter()
            .any(|left| state.assignment_samples.contains(&left.sample))
}

fn explanation(page: &CountPage) -> String {
    match page.organism {
        ReadsOrganism::Human => words::COUNT_EXPLANATION_HUMAN.into(),
        ReadsOrganism::Mouse => words::COUNT_EXPLANATION_MOUSE.into(),
        ReadsOrganism::Other => words::count_explanation(
            page.reads
                .plan
                .as_ref()
                .map(|p| &p.reference.reference)
                .or(page.reference),
            page.organism,
        ),
    }
}

/// "What this step makes", as the other steps say it.
fn makes() -> View {
    let p = gp();
    let item = |name: &str, detail: &str| {
        view()
            .flex_row()
            .gap(px(look::GAP_6))
            .child(view().w(px(look::icon_small())).flex_none())
            .child(
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .max_w(|| px(look::reading_measure()))
                    .child(bold(name.to_string()))
                    .child(line(detail.to_string(), p.muted)),
            )
    };
    let group = |name: &str| bold(name.to_string());
    view()
        .gap(px(look::GAP_8))
        .mt(px(look::GAP_6))
        .test_id("reads-makes")
        .child(
            text("What this step makes")
                .text_size(move || px(look::label()))
                .font_weight(FontWeight::SEMIBOLD),
        )
        .child(group("Tables"))
        .child(item(
            "Gene counts",
            "One row per gene with its symbol, and a column of whole numbers per sample: the table Your samples opens.",
        ))
        .child(item(
            "Gene TPM",
            "Each gene’s share of a sample’s reads, scaled for gene length.",
        ))
        .child(group("Files"))
        .child(item(
            "MultiQC report",
            "Every measurement fastp and Salmon made, in one page.",
        ))
}

/// What will happen, in up to three lines with their icons.
fn will_happen(page: &CountPage) -> View {
    let p = gp();
    let mut list = view()
        .gap(px(look::GAP_4))
        .max_w(|| px(look::reading_measure()))
        .test_id("reads-will-happen");
    match (&page.reads.plan, &page.reads.plan_error) {
        (Some(plan), _) => {
            for (name, text) in words::will_happen(&page.device, plan, page.samples) {
                list = list.child(
                    view()
                        .flex_row()
                        .items_start()
                        .gap(px(look::GAP_6))
                        .child(
                            view()
                                .mt(px(1.0))
                                .child(icon(name, look::icon_small, p.muted)),
                        )
                        .child(t(text).flex_1().min_w(px(0.0))),
                );
            }
        }
        (None, Some(err)) => list = list.child(line(err.clone(), p.err)),
        (None, None) => {
            list = list.child(line("Reading what counting needs on this device…", p.muted));
        }
    }
    list
}

/// Change…'s form: cores to use, keeping the trimmed reads.
fn choices(page: &CountPage, a: &CountActions) -> Option<View> {
    let p = gp();
    let c = page.reads.choices.as_ref()?;
    let plan = page.reads.plan.as_ref();
    let of = plan.map_or_else(String::new, |plan| {
        if page.device.mac {
            format!("of {} on this Mac.", plan.device_cores)
        } else {
            format!(
                "of {} on {}; counting runs at low priority.",
                plan.device_cores, page.device.label
            )
        }
    });
    let (keep_label, keep_line) = if page.reads.single_cell {
        (
            "Keep the mapping files",
            format!(
                "Allow up to {} for mapping files from all libraries.",
                decimal_size(page.reads_bytes.saturating_mul(5).div_ceil(2))
            ),
        )
    } else {
        (
            "Keep the trimmed reads",
            format!(
                "About {} more on {}. Off: each sample’s are deleted once it is counted.",
                decimal_size(page.reads_bytes),
                page.device.inside()
            ),
        )
    };
    let keep = {
        let k = a.keep.clone();
        widgets::switch(c.keep_trimmed, true, keep_label, move |on| k(on))
            .test_id("reads-keep-trimmed")
    };
    Some(
        view()
            .gap(px(look::GAP_6))
            .test_id("reads-choices")
            .child(
                row()
                    .child(t("Cores to use"))
                    .child(
                        field(page.cores, "")
                            .w(px(GUIDE_NUMBER_FIELD))
                            .label("Cores to use".to_string())
                            .test_id("reads-cores"),
                    )
                    .child(line(of, p.muted)),
            )
            .children(page.reads.single_cell.then(|| {
                row()
                    .child(t("Cells loaded"))
                    .child(
                        field(page.cells_loaded, "3,000")
                            .w(px(GUIDE_NUMBER_FIELD))
                            .label("Cells loaded".to_owned())
                            .test_id("reads-cells-loaded"),
                    )
                    .child(line(
                        "Leave blank to start from 3,000 cells per library.",
                        p.muted,
                    ))
            }))
            .child(
                row()
                    .child(keep)
                    .child(t(keep_label))
                    .child(line(keep_line, p.muted)),
            )
            .child(
                row()
                    .child(
                        small_button("Cancel", Kind::Plain, true, act(&a.change))
                            .test_id("reads-choices-cancel"),
                    )
                    .child(
                        small_button("Apply", Kind::Primary, true, act(&a.apply))
                            .test_id("reads-choices-apply"),
                    ),
            ),
    )
}

/// The review, opened in place above the footer.
fn review(page: &CountPage, a: &CountActions) -> Option<View> {
    let p = gp();
    if !page.reads.reviewing {
        return None;
    }
    let plan = page.reads.plan.as_ref()?;
    let refusals = words::refusals(&page.device, plan, page.default_folder);
    let section = |s: &str| {
        text(s.to_string())
            .text_size(move || px(look::small()))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.muted)
            .pt(px(look::GAP_4))
    };
    let mut lines: Vec<View> = vec![
        view().child(
            t(words::review_head(&page.device, plan, page.samples))
                .font_weight(FontWeight::MEDIUM)
                .max_w(|| px(look::reading_measure())),
        ),
        view().child(section(page.device.label)),
    ];
    for c in words::device_checks(&page.device, plan) {
        lines.push(mark_line(
            if c.ok {
                GuidedOutcome::Pass
            } else {
                GuidedOutcome::Fail
            },
            c.text,
            false,
        ));
    }
    if plan.scheduler.is_some() {
        lines.push(mark_line(GuidedOutcome::Warning, words::LOGIN_NODE, true));
        let allow = a.allow.clone();
        lines.push(
            view().pl(px(18.0)).child(
                widgets::checkbox(page.reads.allow_login_node, words::LOGIN_TICK, move |on| {
                    allow(on)
                })
                .test_id("reads-login-node"),
            ),
        );
    }
    if !refusals.is_empty() {
        let mut ways = view().flex_row().justify_end().gap(px(look::GAP_8));
        let wanted = |w: Way| refusals.iter().any(|r| r.way == w);
        if wanted(Way::Space) {
            ways = ways.child(
                small_button("Free Up Space", Kind::Plain, true, act(&a.space))
                    .test_id("reads-free-space"),
            );
        }
        if wanted(Way::Folder) {
            ways = ways.child(
                small_button("Change…", Kind::Plain, true, act(&a.folder))
                    .test_id("reads-change-folder"),
            );
        }
        if wanted(Way::Server) || wanted(Way::Space) {
            ways = ways.child(
                small_button("Use a Server…", Kind::Plain, true, act(&a.server))
                    .test_id("reads-use-server"),
            );
        }
        ways = ways.child(
            small_button("Cancel", Kind::Plain, true, act(&a.cancel_review))
                .test_id("reads-review-cancel"),
        );
        let mut b = review_frame();
        for l in lines {
            b = b.child(l);
        }
        for r in &refusals {
            b = b.child(
                view().child(line(r.text.clone(), p.err).max_w(|| px(look::reading_measure()))),
            );
        }
        return Some(b.child(ways));
    }
    lines.push(view().child(section("Tools")));
    if plan.tools.state == ReadsToolsState::Ready {
        lines.push(ok_line(words::tools_line(plan)));
    } else {
        lines.push(view().child(t(words::tools_line(plan)).max_w(|| px(look::reading_measure()))));
        let mut packages = view().pl(px(look::GAP_12)).gap(px(look::GAP_2));
        for package in plan.tools.packages.iter() {
            packages = packages.child(
                view()
                    .child(t(format!(
                        "{} {}",
                        package.name,
                        package.version.as_deref().unwrap_or("")
                    )))
                    .child(line(package.source.clone(), p.muted)),
            );
        }
        lines.push(packages.child(line("and the rest of Sandhill’s tested list", p.muted)));
    }
    if let Some(tx) = words::tximport_line(plan) {
        if plan.tools.state == ReadsToolsState::Ready {
            lines.push(ok_line(tx));
        } else {
            lines.push(muted(tx));
        }
    }
    lines.push(view().child(section("Reference")));
    let reference = words::reference_lines(plan, page.reads.built_on.as_deref());
    if plan.reference.ready {
        for l in reference {
            lines.push(ok_line(l));
        }
    } else {
        let mut it = reference.into_iter();
        if let Some(first) = it.next() {
            lines.push(view().child(t(first).max_w(|| px(look::reading_measure()))));
        }
        for rest in it {
            lines.push(muted(rest));
        }
        if let Some(small) = words::small_index_line(&page.device, plan) {
            lines.push(view().child(t(small).max_w(|| px(look::reading_measure()))));
        }
    }
    if !plan.reference.ready || page.reads.single_cell {
        let folder = words::parent_folder(&plan.reference.reference.folder);
        let free = words::reference_disk(plan)
            .map(|d| format!("· {} free", decimal_size(d.free_bytes)))
            .unwrap_or_default();
        lines.push(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(look::GAP_4))
                        .child(line("Folder:", p.muted))
                        .child(t(folder))
                        .child(line(free, p.muted)),
                )
                .child(
                    small_button("Change…", Kind::Plain, true, act(&a.folder))
                        .test_id("reads-change-folder"),
                ),
        );
    }
    if !plan.barcode_lists.is_empty() {
        lines.push(view().child(section("10x barcode lists")));
        for list in &plan.barcode_lists {
            let state = if list.ready { "Ready" } else { "Download" };
            lines.push(muted(format!(
                "{} · {} · {state} · {}",
                list.kit.barcode_label(),
                list.name,
                decimal_size(list.bytes)
            )));
        }
    }
    lines.push(view().child(section("In all")));
    lines.push(muted(words::in_all(plan)));
    if page.device.mac
        && let Some(mac) = words::mac_line(plan)
    {
        lines.push(view().child(t(mac)));
    }
    lines.push(
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .child(view().flex_1().min_w(px(0.0)).child(line(
                format!(
                    "The script: {}, {}",
                    sandhill_proto::READS_SCRIPT,
                    words::SCRIPT_LINE
                ),
                p.muted,
            )))
            .child(
                small_button(
                    if page.reads.show_script {
                        "Hide the Script"
                    } else {
                        "Show the Script"
                    },
                    Kind::Plain,
                    true,
                    act(&a.script),
                )
                .test_id("reads-show-script"),
            ),
    );
    if page.reads.show_script {
        lines.push(
            view()
                .min_w(px(0.0))
                .p(px(look::GAP_8))
                .rounded(px(look::CONTROL_RADIUS))
                .bg(p.ink(look::ROW_HOVER))
                .test_id("reads-script")
                .child(
                    text(plan.script.clone())
                        .font_family(look::mono_family)
                        .text_size(move || px(look::small())),
                ),
        );
    }
    let verb = if words::all_ready(plan) {
        "Count"
    } else {
        "Set Up and Count"
    };
    let ready = plan.review.is_some()
        && (plan.scheduler.is_none() || page.reads.allow_login_node)
        && !page.reads.sending
        && !page.reads.planning;
    let mut b = review_frame();
    for l in lines {
        b = b.child(l);
    }
    if let Some(err) = &page.reads.action_error {
        b = b.child(view().child(line(err.clone(), p.err).max_w(|| px(look::reading_measure()))));
    }
    Some(
        b.child(
            view()
                .flex_row()
                .justify_end()
                .gap(px(look::GAP_8))
                .child(
                    small_button("Cancel", Kind::Plain, true, act(&a.cancel_review))
                        .test_id("reads-review-cancel"),
                )
                .child(
                    small_button(verb, Kind::Primary, ready, act(&a.start))
                        .test_id("reads-review-run"),
                ),
        ),
    )
}

fn review_frame() -> View {
    review_box("reads-review")
}

/// The review's box, opened in place above the footer.
pub(crate) fn review_box(id: &str) -> View {
    let p = gp();
    view()
        .min_w(px(0.0))
        .max_w(px(GUIDE_CARD_WIDTH))
        .gap(px(look::GAP_6))
        .px(px(look::GAP_12))
        .py(px(look::GAP_8))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .rounded(px(look::CONTROL_RADIUS))
        .bg(look::liquid::washed(p.chrome))
        .test_id(id)
}

/// The top line, and the quiet one under it.
pub(crate) fn top(text_: String, sub: Option<String>) -> View {
    let p = gp();
    view()
        .w_full()
        .gap(px(look::GAP_2))
        .max_w(|| px(look::reading_measure()))
        .test_id("reads-top")
        .child(t(text_).font_weight(FontWeight::SEMIBOLD))
        .children(sub.map(|s| line(s, p.muted)))
}

/// The thin bar of the samples done, under a counting page's top line
/// (Juanjose, 2026-12-07, Q927 C, replacing "no bar"): 4 of 12 while
/// sample 5 is counted. Counting the reads (the quick count and the full
/// pipeline), the single-cell count and Find the peaks.
pub(crate) fn samples_bar(done: usize, total: usize) -> View {
    view()
        .w_full()
        .max_w(|| px(look::reading_measure()))
        .pt(px(look::GAP_2))
        .test_id("reads-samples-bar")
        .child(look::progress_bar_at(
            "reads-samples",
            done as u64,
            total as u64,
        ))
}

/// A row per sample: its state, its reads and the share counted; while
/// the quick check reads (`check`), Checked and Checking.
fn sample_rows(
    samples: &[ReadsSampleProgress],
    paired: bool,
    single_cell: bool,
    check: Option<&sandhill_proto::ReadsRunState>,
) -> View {
    let p = gp();
    let row_h = look::row();
    let done = |s: &ReadsSampleProgress| s.stage == ReadsSampleStage::Done;
    // A sample's numbers: its reads, what was counted, its median genes.
    let numbers: Vec<[String; 3]> = (samples.iter())
        .map(|s| {
            let when_done = |value: Option<String>| value.filter(|_| done(s)).unwrap_or_default();
            [
                when_done(s.reads.map(words::reads_cell)),
                s.cells.as_ref().map_or_else(
                    || when_done(s.percent_counted.map(words::percent)),
                    |cells| words::reads_cell(cells.called as u64),
                ),
                (s.cells.as_ref())
                    .and_then(|c| c.median_genes)
                    .map_or_else(String::new, |n| words::reads_cell(n.round() as u64)),
            ]
        })
        .collect();
    let headings = [
        if paired { "Read pairs" } else { "Reads" },
        if single_cell { "Cells" } else { "Counted" },
        "Median genes per cell",
    ];
    let shown = if single_cell { 3 } else { 2 };
    let name_heading = if single_cell { "Library" } else { "Sample" };
    let name_w = look::columns::column(name_heading)
        .words(samples.iter().map(|s| &s.name))
        .least(row_h * 5.0)
        .width();
    let state = |s: &ReadsSampleProgress| match check
        .and_then(|state| super::check::row_check(state, &s.name))
    {
        Some(super::check::RowCheck::Checked) if s.stage == ReadsSampleStage::Waiting => {
            "Checked".to_string()
        }
        Some(super::check::RowCheck::Checking) if s.stage == ReadsSampleStage::Waiting => {
            "Checking".to_string()
        }
        _ => words::row_state(s.stage),
    };
    let state_w = look::columns::column("State")
        .holds(look::columns::words().widest(samples.iter().map(state)) + look::columns::mark())
        .least(row_h * 4.0)
        .width();
    let widths: Vec<f32> = [3.2, 2.6, 5.5][..shown]
        .iter()
        .enumerate()
        .map(|(ix, rows)| {
            look::columns::column(headings[ix])
                .digits(numbers.iter().map(|n| &n[ix]))
                .least(row_h * rows)
                .width()
        })
        .collect();
    let bold_cell = |s: &str| cell_text(s.to_string()).font_weight(FontWeight::SEMIBOLD);
    let mut table = table_box().test_id("reads-rows").child(
        table_row(true, false)
            .child(cell(name_w).child(bold_cell(name_heading)))
            .child(cell(state_w).child(bold_cell("State")))
            .children(
                (widths.iter().zip(headings))
                    .map(|(width, heading)| cell(*width).items_end().child(bold_cell(heading))),
            ),
    );
    for (ix, s) in samples.iter().enumerate() {
        let checked = check.and_then(|state| super::check::row_check(state, &s.name));
        let state: View = match s.stage {
            ReadsSampleStage::Waiting if checked == Some(super::check::RowCheck::Checked) => view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_4))
                .child(icon("step.done", look::icon_small, p.ok))
                .child(cell_text("Checked")),
            ReadsSampleStage::Waiting if checked == Some(super::check::RowCheck::Checking) => {
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_4))
                    .child(look::motion::spinner(look::icon_small))
                    .child(cell_text("Checking"))
            }
            ReadsSampleStage::Done => view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_4))
                .child(icon("step.done", look::icon_small, p.ok))
                .child(cell_text("Done")),
            ReadsSampleStage::Failed => view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_4))
                .child(icon("step.failed", look::icon_small, p.err))
                .child(cell_text("Failed")),
            ReadsSampleStage::Trimming
            | ReadsSampleStage::Counting
            | ReadsSampleStage::FindingCells => view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_4))
                .child(look::motion::spinner(look::icon_small))
                .child(cell_text(words::row_state(s.stage))),
            ReadsSampleStage::Waiting => view().child(cell_text("Waiting").text_color(p.muted)),
        };
        table = table.child(
            table_row(false, ix % 2 == 1)
                .test_id(&format!("reads-progress-{ix}"))
                .child(cell(name_w).child(cell_text(s.name.clone())))
                .child(cell(state_w).child(state))
                .children((widths.iter().zip(&numbers[ix])).map(|(width, number)| {
                    cell(*width)
                        .items_end()
                        .child(cell_text(number.clone()).tabular_nums())
                })),
        );
    }
    scrolling_table(table, name_w + state_w + widths.iter().sum::<f32>())
}

/// The reference's line once it is ready.
fn reference_line(page: &CountPage) -> Option<View> {
    let plan = page.reads.plan.as_ref();
    if page.reads.single_cell
        && !plan.is_some_and(|plan| plan.reference.ready)
        && page.reads.state.as_ref().is_some_and(|state| {
            state.failures.iter().any(|failure| {
                matches!(
                    failure.kind,
                    sandhill_proto::ReadsFailureKind::ReferenceFolder
                        | sandhill_proto::ReadsFailureKind::ReferenceInput
                        | sandhill_proto::ReadsFailureKind::Network
                        | sandhill_proto::ReadsFailureKind::Checksum
                )
            })
        })
    {
        return None;
    }
    let reference = plan
        .map(|plan| &plan.reference.reference)
        .or(page.reference)?;
    Some(ok_line(words::reference_ready(
        reference,
        page.reads.built_on.as_deref(),
        &page.today,
    )))
}

/// Count the reads' page.
pub fn count_body(page: &CountPage, a: &CountActions) -> View {
    let p = gp();
    let mut body = column()
        .test_id("reads-count-page")
        .child(title("Count the reads"));
    if let Some(note) = &page.pills {
        body = body.child(super::pipeline::view::pills(
            super::pipeline::Way::Quick,
            note.clone(),
            &a.way,
        ));
    }
    let phase = phase(page);
    let single_cell = page.reads.single_cell;
    if let Some(transfer) = &page.reads.reference_transfer {
        let fix = a.fix.clone();
        let act: Rc<dyn Fn(reference_send::TransferAction)> =
            Rc::new(move |action| fix(cells::Fix::Transfer(action)));
        let card = reference_send::Card {
            resume: reference_send::CONTINUE_COUNTING,
            server: page.device.label,
        };
        return body
            .child(reference_send::transfer_view(transfer, &card, &act))
            .children(
                page.reads
                    .action_error
                    .as_ref()
                    .map(|error| muted(error.clone())),
            );
    }
    if phase != Phase::Done {
        body = body.child(prose(if single_cell {
            cells::COUNT.to_string()
        } else {
            explanation(page)
        }));
    }
    if single_cell && let Some(check) = cells::check(page.reads, &a.fix) {
        return body.child(check).children(
            page.reads
                .action_error
                .as_ref()
                .map(|err| muted(err.clone())),
        );
    }
    if single_cell && phase == Phase::Stopped && page.reads.reviewing {
        return body
            .children(review(page, a))
            .children(page.reads.plan_error.as_ref().map(muted));
    }
    match phase {
        Phase::Before => {
            body = body.child(will_happen(page));
            if page.way_line {
                let way = a.way.clone();
                body = body.child(super::pipeline::view::line_button(
                    super::pipeline::words::WAY_QUICK.into(),
                    small_button(
                        super::pipeline::words::USE_PIPELINE,
                        Kind::Plain,
                        true,
                        move || way(super::pipeline::Way::Pipeline),
                    )
                    .test_id("reads-way"),
                ));
            }
            body = body
                .children(choices(page, a))
                .children(review(page, a))
                .child(if single_cell {
                    muted("Each library gives you its filtered cell counts and a raw matrix with all counted droplets.")
                } else { makes() });
        }
        Phase::Running if single_cell => {
            let state = page
                .reads
                .state
                .as_ref()
                .expect("a running count has state");
            body = body.child(top(
                words::top_line_cells(state, &page.device, page.organism),
                None,
            ));
            if state.stage == ReadsStage::CountingSamples {
                body = body.child(samples_bar(state.completed_samples, state.samples.len()));
            }
            body = body.child(sample_rows(&state.samples, true, true, None));
        }
        Phase::Running => body = running(page, a, body),
        Phase::Stopped if !single_cell => body = stopped(page, a, body),
        Phase::Stopped => {
            let state = page.reads.state.as_ref().expect("a state when stopped");
            body = body
                .child(top(
                    if single_cell {
                        cells::stopped(state)
                    } else {
                        words::stopped_line(state)
                    },
                    words::stopped_detail(
                        state,
                        page.reads.stopped_by_you,
                        page.reads.stopped_at.as_deref(),
                    ),
                ))
                .children(reference_line(page))
                .child(sample_rows(&state.samples, page.paired, single_cell, None));
        }
        Phase::Done if single_cell => {
            if let Some(state) = &page.reads.state {
                body = body
                    .child(top(cells::ready(state), None))
                    .child(sample_rows(&state.samples, true, true, None));
                if state.can_continue {
                    body = body.child(small_button(
                        "Continue Counting",
                        Kind::Plain,
                        !page.reads.sending,
                        act(&a.resume),
                    ));
                }
            }
        }
        Phase::Done => body = done(page, a, body),
    }
    if single_cell {
        body = body.children(cells::failures(page.reads, page.device.mac, &a.fix));
    }
    if (phase != Phase::Before || single_cell)
        && let Some(err) = &page.reads.action_error
    {
        body = body
            .child(view().child(line(err.clone(), p.err).max_w(|| px(look::reading_measure()))));
    }
    if let Some(err) = &page.reads.state_error {
        body = body
            .child(view().child(line(err.clone(), p.err).max_w(|| px(look::reading_measure()))));
    }
    body
}

fn running(page: &CountPage, a: &CountActions, mut body: View) -> View {
    let state = page.reads.state.as_ref().expect("a state while running");
    let plan = page.reads.plan.as_ref();
    let organism = page.organism.name();
    let reference_new = plan.is_some_and(|p| !p.reference.ready);
    let tools_new = plan.is_some_and(|p| p.tools.state != ReadsToolsState::Ready);
    let reference = plan.map(|p| &p.reference.reference).or(page.reference);
    let top_line = match reference {
        Some(r) if state.stage == ReadsStage::DownloadingReference => {
            words::downloading_line(state, r)
        }
        _ => words::top_line(state, &page.device, page.organism),
    };
    match state.stage {
        ReadsStage::InstallingTools | ReadsStage::WaitingForReference | ReadsStage::NotStarted => {
            body = body.child(top(
                top_line,
                (reference_new).then(|| match reference {
                    Some(r) => words::reference_next(r),
                    None => format!("Then the {organism} reference: the download, then its index."),
                }),
            ));
        }
        ReadsStage::DownloadingReference => {
            let folder = plan.map_or_else(String::new, |p| {
                words::parent_folder(&p.reference.reference.folder)
            });
            body = body.child(top(
                top_line,
                Some(match reference {
                    Some(r) => words::download_detail(r, &folder, &page.device),
                    None => format!(
                        "From GENCODE (ftp.ebi.ac.uk) into {folder} on {}, then checked against GENCODE’s checksums.",
                        page.device.inside()
                    ),
                }),
            ));
            if tools_new {
                body = body.child(ok_line("sandhill-rnaseq: made."));
            }
        }
        ReadsStage::BuildingIndex => {
            let sub = plan.map(|p| {
                format!(
                    "The {} takes {}. Then the {} samples.",
                    words::index_words(p.reference.reference.index),
                    words::about(p.reference.build_seconds),
                    page.samples
                )
            });
            body = body
                .child(top(top_line, sub))
                .child(ok_line(match reference {
                    Some(r) => words::reference_fetched(r),
                    None => format!(
                        "{} reference {}: downloaded and checked.",
                        capital(organism),
                        words::pinned_release(page.organism)
                    ),
                }));
        }
        // The quick check, the first part of counting.
        _ if super::check::checking(state) => {
            body = body
                .child(super::check::checking_top(state))
                .children(reference_line(page))
                .child(sample_rows(&state.samples, page.paired, false, Some(state)));
            body = sample_failures(page, a, body, state, Some(false));
        }
        _ => {
            let sub = page.reads.continued_from.and_then(words::continued_line);
            body = body
                .child(top(top_line, sub))
                .child(samples_bar(state.completed_samples, state.samples.len()))
                .children(reference_line(page));
            if let Some((clean, said)) = super::check::quick_line(state) {
                body = body.child(if clean { ok_line(said) } else { muted(said) });
            }
            // The quick count's small map, as the full pipeline's (Q1096).
            if !state.single_cell {
                body = body.child(super::metro::section(
                    super::metro::quick(state),
                    a.map.clone(),
                ));
            }
            body = body.child(sample_rows(&state.samples, page.paired, false, None));
            body = sample_failures(page, a, body, state, Some(false));
        }
    }
    body
}

/// The samples that failed while the others went on, each with what to do;
/// Then offer Leave Out a Sample… while there is work to count, or for a
/// failed sample after a partial count.
fn sample_failures(
    page: &CountPage,
    a: &CountActions,
    mut body: View,
    state: &sandhill_proto::ReadsRunState,
    ended: Option<bool>,
) -> View {
    let on = !page.reads.sending;
    let failed = super::failures::of_samples(state);
    let alone = failed.len() == 1;
    for f in &failed {
        body = body.child(super::failures::sample_block(
            f,
            state,
            ended == Some(true) && alone,
            alone,
        ));
    }
    // While the long count runs, a sample can fail before the background
    // program has said why: its row's own line, until counting ends.
    if ended == Some(false) {
        for row in super::failures::unexplained(state) {
            let why = row
                .message
                .clone()
                .unwrap_or_else(|| "Counting this sample failed. Show Log has the details.".into());
            body = body.child(mark_line(
                GuidedOutcome::Fail,
                format!("{}: {why}", row.name),
                true,
            ));
        }
    }
    let Some(ended) = ended else {
        return body;
    };
    let names = super::failures::leave_out_names(state);
    if !failed.is_empty() || !names.is_empty() {
        let mut buttons = row();
        if ended && state.can_continue {
            buttons = buttons.child(
                small_button("Continue Counting", Kind::Plain, on, act(&a.resume))
                    .test_id("reads-continue-failed"),
            );
        }
        if !names.is_empty() {
            let send = a.fix.clone();
            buttons = buttons.child(
                small_button(
                    super::failures::Remedy::LeaveOut.label(),
                    Kind::Plain,
                    on && page.reads.leave_out_asked.is_none(),
                    move || send(cells::Fix::PickLeaveOut),
                )
                .test_id("reads-leave-out"),
            );
        }
        body = body.child(buttons);
    }
    if let Some(sample) = &page.reads.leave_out_asked
        && names.contains(&sample.as_str())
    {
        let (q, mut detail) = super::failures::leave_out_question(sample, state.completed_samples);
        if state.can_leave_out {
            detail = format!(
                "Counting goes on for the other samples. {sample}’s files stay where they are."
            );
        }
        let (cancel, confirm) = (a.fix.clone(), a.fix.clone());
        let sample = sample.clone();
        let cancel: Act = Rc::new(move || cancel(cells::Fix::CancelAsk));
        let confirm: Act = Rc::new(move || confirm(cells::Fix::LeaveFailed(sample.clone())));
        body = body.child(super::failures::ask_inline(
            q,
            detail,
            "Leave Out",
            state.can_leave_out,
            &cancel,
            &confirm,
            "reads-leave-out-ask",
        ));
    }
    body
}

/// The quick count after a stop or a failure (bulk): the check's
/// question, or what stopped it in the drawn words with its way forward;
/// the review again when the way forward needs one (the smaller index, a
/// new reference folder); what was left behind, with Clean Up; a row per
/// sample.
fn stopped(page: &CountPage, a: &CountActions, mut body: View) -> View {
    let state = page.reads.state.as_ref().expect("a state when stopped");
    let on = !page.reads.sending;
    if super::check::paused(state) {
        let organism = organism_name(page);
        body = body.child(super::check::paused_body(
            state,
            page.organism,
            &organism,
            reference_line(page),
            &a.fix,
            on,
        ));
        return sample_failures(page, a, body, state, None);
    }
    let run = (!page.reads.stopped_by_you)
        .then(|| super::failures::of_run(state))
        .flatten()
        .map(|f| super::failures::run_failure(f, state, &page.device));
    match &run {
        Some(failed) => body = body.children(failed.top.clone().map(|t| top(t, None))),
        None => {
            body = body.child(top(
                words::stopped_line(state),
                words::stopped_detail(
                    state,
                    page.reads.stopped_by_you,
                    page.reads.stopped_at.as_deref(),
                ),
            ));
        }
    }
    if exclusions_pending(state) {
        body = body.child(muted(
            "Continue Counting to leave those samples out of the saved counts.",
        ));
    }
    // The reference's line once its index is there: a sample counted, or
    // the quick check (which needs the index) has read.
    if state.completed_samples > 0
        || state.quick_check.stage != sandhill_proto::ReadsCheckStage::Waiting
    {
        body = body.children(reference_line(page));
    }
    if let Some(failed) = &run {
        body = body.child(super::failures::run_block(failed, &a.fix, on));
    }
    body = body.children(review(page, a));
    body = sample_failures(page, a, body, state, None);
    if state.temporary_bytes > 0 {
        body = body.children(super::failures::leftovers(
            page.reads.cleanup.as_ref(),
            page.reads.cleanup_asked,
            &a.fix,
            on,
        ));
    }
    // Stopped or failed after counting began: the map stays.
    if !state.single_cell
        && state
            .samples
            .iter()
            .any(|s| s.stage != sandhill_proto::ReadsSampleStage::Waiting)
    {
        body = body.child(super::metro::section(
            super::metro::quick(state),
            a.map.clone(),
        ));
    }
    body.child(sample_rows(&state.samples, page.paired, false, None))
}

/// The organism as the reference names it: "human", "mouse", "zebrafish",
/// or a person's own reference's name.
fn organism_name(page: &CountPage) -> String {
    page.reads
        .plan
        .as_ref()
        .map(|p| &p.reference.reference)
        .or(page.reference)
        .map(words::organism_of)
        .unwrap_or_else(|| super::check::organism(page.organism, None))
}

fn capital(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

fn done(page: &CountPage, a: &CountActions, body: View) -> View {
    let p = gp();
    let Some(state) = page.reads.state.as_ref() else {
        return body.child(muted("Reading the count…"));
    };
    let failed: Vec<&ReadsSampleProgress> = state
        .samples
        .iter()
        .filter(|s| s.stage == ReadsSampleStage::Failed)
        .collect();
    let mut tiles = row().gap(px(look::GAP_6)).child(text_tile(
        "Samples",
        state.completed_samples.to_string(),
        p.text,
    ));
    if let Some(genes) = page.genes {
        tiles = tiles.child(text_tile(
            "Genes",
            crate::quick::guided::count(genes),
            p.text,
        ));
    }
    tiles = tiles.child(text_tile(
        "Time",
        duration(state.elapsed_seconds as i64 * 1000),
        p.text,
    ));
    let table = |label: &'static str, name: &'static str| {
        let open = a.table.clone();
        result_table(
            label,
            small_button("Open Table", Kind::Plain, true, move || open(name))
                .test_id(&format!("reads-open-{name}")),
        )
    };
    let mut results = column()
        .child(
            view()
                .child(t(words::done_sentence(state)).max_w(|| px(look::reading_measure())))
                .test_id("reads-done-sentence"),
        )
        .child(tiles)
        .child(table("Gene counts", "gene_counts"))
        .child(table("Gene TPM", "gene_tpm"));
    // A sample with the background program's reason (a file cut short)
    // says what to do in the drawn words; one without keeps the line.
    let known = super::failures::of_samples(state);
    let failed: Vec<&ReadsSampleProgress> = failed
        .into_iter()
        .filter(|s| !known.iter().any(|f| f.sample.as_deref() == Some(&s.name)))
        .collect();
    if !known.is_empty() {
        if known.len() > 1 {
            let names: Vec<String> = known.iter().filter_map(|f| f.sample.clone()).collect();
            results = results.child(muted(format!(
                "Continue Counting counts {} again; the other {} stay as they are.",
                crate::quick::guided::listed(&names),
                state.completed_samples
            )));
        }
        results = sample_failures(page, a, results, state, Some(true));
    }
    if let Some(f) = super::failures::of_run(state)
        && state.stage == ReadsStage::Failed
        && !state.partial
    {
        let failed = super::failures::run_failure(f, state, &page.device);
        results = results.child(super::failures::run_block(
            &failed,
            &a.fix,
            !page.reads.sending,
        ));
    }
    for s in &failed {
        let why = s
            .message
            .clone()
            .unwrap_or_else(|| "Counting this sample failed. Show Log has the details.".into());
        results = results.child(mark_line(
            GuidedOutcome::Fail,
            format!("{}: {why}", s.name),
            true,
        ));
    }
    if !failed.is_empty() && known.is_empty() {
        let names: Vec<String> = failed.iter().map(|s| s.name.clone()).collect();
        results = results.child(muted(format!(
            "Continue Counting counts {} again; the other {} stay as they are.",
            crate::quick::guided::listed(&names),
            state.completed_samples
        )));
        if state.can_continue {
            results = results.child(
                row().child(
                    small_button(
                        "Continue Counting",
                        Kind::Plain,
                        !page.reads.sending,
                        act(&a.resume),
                    )
                    .test_id("reads-continue-failed"),
                ),
            );
        }
    }
    let mut notes = column().gap(px(look::GAP_8)).max_w(px(READS_NOTE_WIDTH));
    if let Some((same, text_)) = words::library_line(&state.samples) {
        notes = notes.child(mark_line(
            if same {
                GuidedOutcome::Pass
            } else {
                GuidedOutcome::Warning
            },
            text_,
            false,
        ));
    }
    notes = notes.child(ok_line(words::COUNTS_ROUNDED));
    beside_notes(page.wide, body, results, notes)
}

/// Count the reads' footer: the line, then Change… and the verb, Show
/// Log and Stop, Continue Counting, or Continue; Stop asks in its row.
pub fn count_footer(page: &CountPage, a: &CountActions) -> View {
    if page.reads.reference_transfer.is_some()
        || (page.reads.single_cell && phase(page) == Phase::Stopped && page.reads.reviewing)
    {
        return view();
    }
    let p = gp();
    let phase = phase(page);
    let state = page.reads.state.as_ref();
    let log_on = state.is_some_and(|s| s.terminal.is_some());
    let log =
        || small_button("Show Log", Kind::Plain, log_on, act(&a.log)).test_id("reads-show-log");
    match phase {
        Phase::Before => {
            let plan = page.reads.plan.as_ref();
            let refused = plan
                .map(|plan| words::refusals(&page.device, plan, page.default_folder))
                .unwrap_or_default();
            let verb = if plan.is_some_and(words::all_ready) {
                "Count the Reads"
            } else {
                "Set Up and Count"
            };
            let change = small_button(
                if page.reads.choices.is_some() {
                    "Hide Choices"
                } else {
                    "Change…"
                },
                Kind::Plain,
                plan.is_some() && !page.reads.sending,
                act(&a.change),
            )
            .test_id("reads-change");
            let go = small_button(
                verb,
                Kind::Primary,
                plan.is_some() && refused.is_empty() && !page.reads.sending,
                act(&a.review),
            )
            .test_id("reads-set-up");
            match refused.first() {
                Some(r) => {
                    let mut buttons = vec![change, go];
                    if page.reads.single_cell {
                        let remedy = match r.way {
                            Way::Server => Some(("Use a Server…", &a.server)),
                            Way::Space => Some(("Free Up Space", &a.space)),
                            Way::Folder => Some(("Choose Another Folder…", &a.folder)),
                            Way::None => None,
                        };
                        if let Some((label, action)) = remedy {
                            buttons.push(small_button(label, Kind::Plain, true, act(action)));
                        }
                    }
                    footer_bar(Some(("warning", p.warn)), r.text.clone(), buttons)
                }
                None => footer_bar(
                    None,
                    if page.second {
                        "Count the same reads again, the quick way.".into()
                    } else {
                        "Run this step to continue.".into()
                    },
                    vec![change, go],
                ),
            }
        }
        Phase::Running if page.reads.stop_asked => {
            let state = state.expect("a state while running");
            let (q, detail) = if page.reads.single_cell {
                ("Stop counting?", "Finished libraries are kept.".into())
            } else {
                words::stop_question(state)
            };
            stop_row(q, detail, &a.stop_cancel, &a.stop, "reads")
        }
        Phase::Running => {
            let state = state.expect("a state while running");
            // Counting: the spinner; a sample that failed meanwhile is a
            // problem, with the triangle.
            let failed =
                !page.reads.single_cell && !super::failures::failed_names(state).is_empty();
            footer_bar(
                Some(if failed {
                    ("warning", p.warn)
                } else {
                    (SPINNER, p.running)
                }),
                if page.reads.single_cell {
                    words::top_line_cells(state, &page.device, page.organism)
                } else {
                    super::failures::running_footer(
                        state,
                        match page.reads.plan.as_ref().map(|p| &p.reference.reference) {
                            Some(r) if state.stage == ReadsStage::DownloadingReference => {
                                words::downloading_line(state, r)
                            }
                            _ => words::footer_running(state, page.organism),
                        },
                    )
                },
                vec![
                    log(),
                    stop_button("Stop", !page.reads.sending, act(&a.stop_ask))
                        .test_id("reads-stop"),
                ],
            )
        }
        Phase::Stopped if !page.reads.single_cell => {
            let state = state.expect("a state when stopped");
            let mut buttons = vec![log()];
            if super::check::paused(state) {
                return footer_bar(
                    Some(("warning", p.warn)),
                    super::check::paused_footer(state, &organism_name(page)),
                    buttons,
                );
            }
            let run = (!page.reads.stopped_by_you)
                .then(|| super::failures::of_run(state))
                .flatten()
                .map(|f| super::failures::run_failure(f, state, &page.device));
            let resume = run
                .as_ref()
                .map_or(super::failures::Resume::Continue, |f| f.resume);
            let label = match resume {
                super::failures::Resume::Run => Some("Count the Reads"),
                super::failures::Resume::Continue => Some("Continue Counting"),
                super::failures::Resume::None => None,
            };
            if let Some(label) = label.filter(|_| state.can_continue) {
                buttons.push(
                    small_button(label, Kind::Primary, !page.reads.sending, act(&a.resume))
                        .test_id("reads-continue"),
                );
            }
            footer_bar(
                Some(("warning", p.warn)),
                run.map_or_else(|| words::stopped_footer(state), |f| f.footer),
                buttons,
            )
        }
        Phase::Stopped => {
            let state = state.expect("a state when stopped");
            let mut buttons = vec![log()];
            if let Some(retry) = page
                .reads
                .single_cell
                .then(|| cells::retry(page.reads, &a.resume))
                .flatten()
            {
                buttons.push(retry);
            } else if state.can_continue {
                buttons.push(
                    small_button(
                        "Continue Counting",
                        Kind::Primary,
                        !page.reads.sending,
                        act(&a.resume),
                    )
                    .test_id("reads-continue"),
                );
            }
            footer_bar(
                Some(("warning", p.warn)),
                if page.reads.single_cell {
                    cells::stopped(state)
                } else {
                    words::stopped_footer(state)
                },
                buttons,
            )
        }
        Phase::Done => {
            let partial = state.is_some_and(|s| {
                s.samples
                    .iter()
                    .any(|x| x.stage == ReadsSampleStage::Failed)
            });
            let next = small_button("Continue", Kind::Primary, true, act(&a.next))
                .test_id("guided-continue");
            match state {
                Some(state) if partial => footer_bar(
                    Some(("warning", p.warn)),
                    if page.reads.single_cell {
                        cells::ready(state)
                    } else {
                        words::partial_footer(state)
                    },
                    vec![log(), next],
                ),
                _ => footer_bar(
                    Some(("step.done", p.ok)),
                    "Ready to continue".into(),
                    vec![log(), next],
                ),
            }
        }
    }
}

/// "Stop counting?" in the footer's row: Cancel before the red Stop, and
/// Escape is Cancel.
pub(crate) fn stop_row(question: &str, detail: String, cancel: &Act, stop: &Act, id: &str) -> View {
    let p = gp();
    let escape = cancel.clone();
    on_key("escape", move |_| escape());
    view()
        .flex_row()
        .items_center()
        .flex_none()
        .min_h(move || px(look::row()))
        .gap(px(look::GAP_8))
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
        .bg(p.ink(look::ROW_HOVER))
        .border_t(px(look::HAIRLINE))
        .border_t_color(p.line)
        .test_id("guided-footer")
        .child(
            view()
                .flex_row()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(look::GAP_4))
                .child(t(question.to_string()).font_weight(FontWeight::SEMIBOLD))
                .child(
                    t(detail)
                        .number_of_lines(1)
                        .text_overflow(nsh_core::EllipsizeMode::Tail)
                        .flex_1()
                        .min_w(px(0.0))
                        .test_id("guided-footer-message"),
                ),
        )
        .child(
            small_button("Cancel", Kind::Plain, true, act(cancel))
                .test_id(&format!("{id}-stop-cancel")),
        )
        .child(red_button("Stop", true, act(stop)).test_id(&format!("{id}-stop-confirm")))
}

/// The rail's line for the FASTQ steps: Your reads' summary, Count the
/// reads' place in the run.
pub fn rail_summary(
    selection: &ReadsSelection,
    folder: &str,
    state: Option<&sandhill_proto::ReadsRunState>,
    finished: bool,
) -> (String, String) {
    let reads = words::summary(&selection.samples, folder);
    let count = match state {
        // A sample that failed is the step's warning, as the rail says
        // every step's: "1 warning: KO_2_R2.fastq.gz ends …".
        Some(state) if finished || state.counts.is_some() => {
            super::failures::rail_warning(state).unwrap_or_else(|| words::done_sentence(state))
        }
        Some(state) => words::rail_line(state).unwrap_or_else(|| words::COUNT_PURPOSE.into()),
        None => words::COUNT_PURPOSE.into(),
    };
    (reads, count)
}

/// The samples ticked to count.
pub fn included(selection: &ReadsSelection) -> Vec<&ReadsSample> {
    selection.samples.iter().filter(|s| s.included).collect()
}
