//! The Guide of a guided analysis (`crate::quick::guided`): the steps, one
//! line each when done, and the open one with what it is for, its choices,
//! Run, what it found, its checks and what to look at. Ported from
//! `app/src/view/quick/guided.rs` and `guided/results.rs`; the single-cell
//! steps' bodies are `single_cell::view`.

use nsh_core::element::desktop::{MenuItem, popup_menu};
use nsh_core::prelude::*;
use sandhill_proto::{
    GuidedAnalysis, GuidedCheck, GuidedFigure, GuidedKind, GuidedOutcome, GuidedStatus, GuidedStep,
    GuidedStepId, Known, QuickPlot, QuickRequest,
};

pub(crate) mod sample_size;
use super::bench_runs;
use super::images;
use super::links::Links;
use super::reads::{self, atac};
use super::run::results_of;
use super::{
    DirectionalCounts, bulk_counts, comparison_label, count, counts_table, finished, listed,
    open_step, pathways_comparisons, samples_left_out, step, step_summary,
};
use crate::guide::figures;
use crate::icons::icon;
use crate::layout::RightTab;
use crate::look::{self, Palette};
use crate::quick::pathways::enrich_runs;
use crate::quick::single_cell::{self as sc, ScGuide};
use crate::quick::view::{
    GUIDE_FOLD, GUIDE_FORM_FIELD, field, gp, line, red_button, small_button, stop_button,
};
use crate::quick::{Item, Quick, SHEET_READING, groups_problem};
use crate::welcome::widgets::{self, Kind, Size};
use crate::workbench::Workbench;

/// The rail of steps beside the open one (`look::GUIDE_RAIL`).
pub const GUIDE_RAIL: f32 = 232.0;
/// Finished steps put their notes beside the results from this step width
/// (`look::GUIDE_RESULT_SPLIT`); a narrower step puts them under the
/// results ([`notes_beside`]).
pub const GUIDE_RESULT_SPLIT: f32 = 760.0;
/// The notes column's share of the step's width beside the results
/// (Juanjose, 2026-12-07, Q919, `docs/design/done/guide-side-columns-plan.md`;
/// 40% before).
pub const GUIDE_NOTES_SHARE: f32 = 0.3;
/// The compact cards and action rows on a Guide page.
pub(crate) const GUIDE_CARD_WIDTH: f32 = 560.0;

/// What one drawing of the Guide reads: the session, the record, where its
/// files are and the single-cell forms.
#[derive(Clone)]
pub struct Shown {
    pub wb: Workbench,
    pub q: Quick,
    pub analysis: GuidedAnalysis,
    pub links: Links,
    pub sc: ScGuide,
    /// The editor's width.
    pub editor: f32,
}

impl Shown {
    pub fn single_cell(&self) -> bool {
        self.analysis.kind == GuidedKind::SingleCell
    }

    /// Running, starting, or locating an input. A kernel that stopped
    /// isn't busy: Run starts it again (`guided::stopped`).
    pub fn busy(&self) -> bool {
        self.q.busy.is_some()
            || self.q.sheet.reading()
            || self.q.guide_draft.is_some()
            || self.q.loaded_in.is_none() && self.q.stopped.is_none()
            || self.links.locating.is_some()
    }

    fn narrow(&self) -> bool {
        self.editor < GUIDE_FOLD
    }

    /// The open step's width ([`step_width`]).
    pub fn step_width(&self) -> f32 {
        step_width(self.editor)
    }

    /// A finished step's notes sit beside its results ([`notes_beside`]).
    pub fn notes_beside(&self) -> bool {
        notes_beside(self.step_width())
    }
}

/// The open step's width in an editor `editor` wide: the room right of
/// the step list, which folds into a row of chips below [`GUIDE_FOLD`],
/// inside the step's padding.
pub fn step_width(editor: f32) -> f32 {
    let rail = if editor < GUIDE_FOLD { 0.0 } else { GUIDE_RAIL };
    editor - rail - 2.0 * look::PANE_PAD_X
}

/// The open step's width in a window `window` wide with the AI beside it,
/// as the guided layout opens (the left column hidden).
#[cfg(test)]
pub fn step_beside_ai(window: f32) -> f32 {
    use crate::layout::{LEFT_WIDTH, RIGHT_PART, column_widths};
    step_width(column_widths(window, false, true, true, LEFT_WIDTH, RIGHT_PART).1)
}

/// A window where the notes only just stand beside a step's results with
/// the AI open: its results have the least room there.
#[cfg(test)]
pub const NOTES_BESIDE_AI: f32 = 1530.0;

/// A finished step's notes sit beside its results in a step `step` wide,
/// and go under them in a narrower one (Juanjose, 2026-12-07, Q919).
pub fn notes_beside(step: f32) -> bool {
    step >= GUIDE_RESULT_SPLIT
}

/// A finished step beside its notes (Juanjose, 2026-12-07, Q919, and for
/// the immunofluorescence Guide the same day). `head` (the step's title
/// and its opening lines) and `results` share the middle column, which
/// wraps them at its width and clips anything wider, so nothing is drawn
/// over the notes. The notes (the checks, warnings first, and What to
/// look at) take a right column of [`GUIDE_NOTES_SHARE`] of the step,
/// from the title down. When `beside` is false (a step narrower than
/// [`GUIDE_RESULT_SPLIT`]) the notes go under the results. What a caller
/// adds after it goes under both columns.
pub fn beside_notes(beside: bool, head: View, results: View, notes: View) -> View {
    if !beside {
        return head.child(results).child(notes);
    }
    column().w_full().child(
        view()
            .flex_row()
            .w_full()
            .items_start()
            .gap(px(look::GAP_12))
            .child(
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .test_id("guide-step-middle")
                    .child(head.child(results)),
            )
            .child(
                view()
                    .flex_shrink_0()
                    .w(percentage(GUIDE_NOTES_SHARE))
                    .min_w(px(0.0))
                    .test_id("guide-step-notes")
                    .child(notes),
            ),
    )
}

/// The open step's title, with Ask AI at the end of its line while an agent
/// is signed in and the right column shows (`ai`, Q1320, Q1321).
pub fn step_title(s: &Shown, id: GuidedStepId) -> View {
    let title = text(id.label_in(s.analysis.kind))
        .text_size(move || px(look::title()))
        .line_height(look::title_line())
        .font_weight(FontWeight::SEMIBOLD);
    if !s.wb.guide_ai_shown() {
        return view().child(title);
    }
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_8))
        .child(title.flex_1().min_w(px(0.0)))
        .child(super::ai::ask_button(&s.wb, id))
}

/// What a step is for, on its line before it runs.
fn purpose(id: GuidedStepId, single_cell: bool) -> &'static str {
    match id {
        GuidedStepId::Design => super::design::PURPOSE,
        GuidedStepId::Reads
        | GuidedStepId::CountReads
        | GuidedStepId::FindPeaks
        | GuidedStepId::Images
        | GuidedStepId::Channels
        | GuidedStepId::ImageQuality
        | GuidedStepId::FindCells
        | GuidedStepId::CheckCells
        | GuidedStepId::PositiveCells
        | GuidedStepId::PositiveAreas
        | GuidedStepId::CompareGroups
        | GuidedStepId::Plates
        | GuidedStepId::Targets
        | GuidedStepId::WellChecks
        | GuidedStepId::ReferenceGenes
        | GuidedStepId::Blots
        | GuidedStepId::Lanes
        | GuidedStepId::Bands => "",
        GuidedStepId::NearbyGenes => "the gene nearest each region",
        GuidedStepId::Motifs => "the DNA words in the changed regions",
        GuidedStepId::Experiments => "one analysis for each experiment",
        GuidedStepId::ReadQuality if single_cell => "how the cells were found",
        GuidedStepId::ReadQuality => reads::quality::PURPOSE,
        GuidedStepId::Samples if single_cell => "cells, genes and conditions",
        GuidedStepId::Quality if single_cell => "which cells to keep",
        GuidedStepId::Normalise => "which genes vary, and the main differences between cells",
        GuidedStepId::Clusters => "which cells are alike",
        GuidedStepId::Markers => "the genes that stand out in each cluster",
        GuidedStepId::Names => "what each cluster may be",
        GuidedStepId::Compare => "what changed in each cell type between conditions",
        GuidedStepId::Samples => "which group each sample is in",
        GuidedStepId::Quality => "how alike the samples are",
        GuidedStepId::Changed => "the genes that differ between groups",
        GuidedStepId::Pathways => "what the changed genes do together",
        GuidedStepId::Report => "figures, tables and methods in one document",
    }
}

/// What the open step explains first.
pub(crate) fn explanation(id: GuidedStepId, single_cell: bool) -> &'static str {
    match id {
        GuidedStepId::Design => super::design::EXPLANATION,
        GuidedStepId::Normalise
        | GuidedStepId::Reads
        | GuidedStepId::CountReads
        | GuidedStepId::FindPeaks
        | GuidedStepId::ReadQuality
        | GuidedStepId::Images
        | GuidedStepId::Channels
        | GuidedStepId::ImageQuality
        | GuidedStepId::FindCells
        | GuidedStepId::CheckCells
        | GuidedStepId::PositiveCells
        | GuidedStepId::PositiveAreas
        | GuidedStepId::CompareGroups
        | GuidedStepId::NearbyGenes
        | GuidedStepId::Motifs
        | GuidedStepId::Plates
        | GuidedStepId::Targets
        | GuidedStepId::WellChecks
        | GuidedStepId::ReferenceGenes
        | GuidedStepId::Blots
        | GuidedStepId::Lanes
        | GuidedStepId::Bands
        | GuidedStepId::Experiments => "",
        GuidedStepId::Samples if single_cell => {
            "Check the cells and genes in each Cell Ranger sample. A sample sheet can fill in the conditions."
        }
        GuidedStepId::Quality if single_cell => {
            "scop finds cells far from each sample's usual counts and genes, cells with a high share of mitochondrial reads, and doublets: two cells caught in one droplet."
        }
        GuidedStepId::Clusters => {
            "scop groups cells with similar gene expression and draws a map of the groups."
        }
        GuidedStepId::Markers => {
            "Look for genes expressed more in each cluster than in the other cells."
        }
        GuidedStepId::Names => {
            "Use marker genes to name each cluster, or leave its name as Unknown."
        }
        GuidedStepId::Compare => {
            "Each sample's cells of a cell type are added up, so each sample counts once. The test compares samples, not cells, because cells from one person are not independent."
        }
        GuidedStepId::Samples => {
            "Check which condition each sample belongs to. If samples were prepared on different days, record that as a batch."
        }
        GuidedStepId::Quality => {
            "Before comparing groups, check the samples look as expected: libraries of similar size, and replicates of a group more like each other than like the other groups."
        }
        GuidedStepId::Changed => {
            "Compare the groups and get a fold change and an adjusted p-value for each gene."
        }
        GuidedStepId::Pathways if single_cell => {
            "Find the pathways that stand out among changed genes, separately for each cell type and condition comparison."
        }
        GuidedStepId::Pathways => {
            "Pathways and other gene sets that stand out among the changed genes. The usual choices are picked; change them if you like."
        }
        GuidedStepId::Report => {
            "One document with every step's figures, explanations and methods, to share or keep with the results. Its code is folded away: a click shows it."
        }
    }
}

/// The Bulk Guides' Report: three files from what the steps saved
/// (question 807).
fn slides_report_sentence(analysis: &GuidedAnalysis, id: GuidedStepId) -> Option<&'static str> {
    (id == GuidedStepId::Report && super::slides_report(analysis)).then_some(
        "Every step's figures, explanations and methods, as the steps saved them: a document to edit, its page to share, and slides with the script behind each figure. Nothing is run again.",
    )
}

/// What to look at in the step's figures, once it has run.
fn look_at(step: &GuidedStep, single_cell: bool) -> Option<&'static str> {
    match step.id {
        GuidedStepId::Quality if single_cell => Some(
            "where the cutoff lines fall on each violin plot, and whether one sample loses many more cells than the others.",
        ),
        GuidedStepId::Clusters => Some(
            "where the PCA line flattens, and whether the same clusters mix samples on the UMAP map.",
        ),
        GuidedStepId::Markers => Some(
            "larger dots mean more cells express the gene; darker dots show higher average expression.",
        ),
        GuidedStepId::Names => Some(
            "whether nearby groups on the UMAP map have the same name, and which groups are still Unknown.",
        ),
        GuidedStepId::Compare
            if step.facts["shares"]
                .as_array()
                .is_some_and(|rows| !rows.is_empty()) =>
        {
            Some(
                "compare genes higher and lower in each cell type. For cell shares, a positive log2 ratio means a larger share in the first condition. Check the adjusted p-value too.",
            )
        }
        GuidedStepId::Compare => Some(
            "the shares figure shows how much of each sample belongs to each cell type, without a test.",
        ),
        GuidedStepId::Quality => Some(
            "in the PCA, samples of one group should sit near each other and apart from the other groups; in the correlation heatmap, replicates should be the most alike.",
        ),
        GuidedStepId::Changed => Some(
            "The farther a dot is from zero, the more that gene changed. High dots on the volcano plot have smaller adjusted p-values. The MA plot shows which changes occur at low or high expression.",
        ),
        GuidedStepId::Pathways if single_cell => Some(
            "which gene sets stand out in each cell type, and whether they are associated with the first condition or the reference.",
        ),
        GuidedStepId::Pathways
            if enrich_runs(&step.requests).any(|(_, s)| s.choices.method.is_gsea()) =>
        {
            Some(
                "in the GSEA volcano plot, each point is a gene set: to the right its genes sit mostly among those higher, to the left among those lower; the higher up, the surer.",
            )
        }
        GuidedStepId::Pathways => Some(
            "in the dot plots, each dot is a term: further right, a larger share of the changed genes are in it; bigger dots hold more genes, and the colour shows how sure.",
        ),
        _ => None,
    }
}

// ---- Small pieces ----------------------------------------------------------

/// Text at the Guide's size.
pub fn t(s: impl Into<String>) -> Text {
    text(s.into()).text_size(move || px(look::small()))
}

/// A muted explanation, left-aligned with the results up to the editor's
/// reading width.
pub fn prose(s: impl Into<String>) -> Text {
    line(s, gp().muted)
        .w_full()
        .max_w(|| px(look::reading_measure()))
}

pub fn bold(s: impl Into<String>) -> Text {
    t(s).font_weight(FontWeight::SEMIBOLD)
}

pub fn column() -> View {
    view().gap(px(look::GAP_6)).min_w(px(0.0))
}

pub fn row() -> View {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(look::GAP_8))
}

fn check_mark(outcome: GuidedOutcome, p: &Palette) -> (&'static str, AdaptiveColor) {
    match outcome {
        GuidedOutcome::Pass => ("step.done", p.ok),
        GuidedOutcome::Warning => ("warning", p.warn),
        GuidedOutcome::Fail => ("step.failed", p.err),
    }
}

pub fn check_line(check: &GuidedCheck) -> View {
    let p = gp();
    let (name, colour) = check_mark(check.outcome, &p);
    view()
        .flex_row()
        .items_start()
        .gap(px(look::GAP_4))
        .child(
            view()
                .mt(px(look::GAP_2))
                .child(icon(name, look::icon_small, colour)),
        )
        .child(t(check.text.clone()).select_text().flex_1().min_w(px(0.0)))
}

/// `v` with R's own words under the pointer, when there are any: beside the
/// plain words for what R could not work out (Juanjose, 2026-12-27).
pub(crate) fn with_r_words(v: View, r_words: &str) -> View {
    if r_words.is_empty() {
        return v;
    }
    let said = format!("R says: {r_words}");
    v.tooltip(crate::panes::git::tip_lines(said.clone()))
        .label(said)
}

/// R's own words for a Compare step's check, from the step's facts.
pub(crate) fn r_words_of<'a>(facts: &'a serde_json::Value, check: &GuidedCheck) -> &'a str {
    facts["r_words"][&check.text].as_str().unwrap_or_default()
}

/// The first step's checks, problems first, each tinted
/// (`view/quick/differential.rs` `sample_checks`).
pub fn sample_checks(checks: &[GuidedCheck]) -> View {
    let p = gp();
    let mut list = view().gap(px(look::GAP_4)).flex_shrink_0();
    let ordered = checks
        .iter()
        .filter(|c| c.outcome != GuidedOutcome::Pass)
        .chain(checks.iter().filter(|c| c.outcome == GuidedOutcome::Pass));
    for check in ordered {
        let mut line = check_line(check);
        if check.outcome != GuidedOutcome::Pass {
            let color = if check.outcome == GuidedOutcome::Fail {
                p.err
            } else {
                p.warn
            };
            line = line
                .rounded(px(look::CONTROL_RADIUS))
                .p(px(look::GAP_6))
                .bg(AdaptiveColor::new(
                    color.light.alpha(look::ROW_HOVER / 100.0),
                    color.dark.alpha(look::ROW_HOVER / 100.0),
                ));
        }
        list = list.child(line);
    }
    list
}

fn guide_checks(
    wb: &Workbench,
    step: &GuidedStep,
    show_passes: bool,
    ask: bool,
    repeated: &[String],
) -> Option<View> {
    let p = gp();
    let warnings: Vec<&GuidedCheck> = step
        .checks
        .iter()
        .filter(|c| c.outcome != GuidedOutcome::Pass)
        .collect();
    // Passed checks another step already shows (Find changed genes keeps
    // Your samples' checks in its record: their warnings stay, the groups'
    // line isn't said twice; Q1335).
    let passes: Vec<&GuidedCheck> = step
        .checks
        .iter()
        .filter(|c| show_passes && c.outcome == GuidedOutcome::Pass && !repeated.contains(&c.text))
        .collect();
    if warnings.is_empty() && passes.is_empty() {
        return None;
    }
    let mut list = view()
        .gap(px(look::GAP_6))
        .min_w(px(0.0))
        .test_id("guide-checks");
    // Warnings first, each written whole in a tinted row, its Ask AI at
    // the end (Juanjose, 2026-12-14, Q1337; one line ended with "…" and a
    // "1 warning" heading over them until then).
    for (at, check) in warnings.into_iter().enumerate() {
        let (mark, color) = check_mark(check.outcome, &p);
        let tint = AdaptiveColor::new(
            color.light.alpha(look::ROW_HOVER / 100.0),
            color.dark.alpha(look::ROW_HOVER / 100.0),
        );
        list = list.child(
            view()
                .flex_row()
                .items_start()
                .min_w(px(0.0))
                .gap(px(look::GAP_4))
                .p(px(look::GAP_6))
                .rounded(px(look::CONTROL_RADIUS))
                .bg(tint)
                .test_id(&format!("guide-warning-{at}"))
                .child(
                    view()
                        .mt(px(look::GAP_2))
                        .child(icon(mark, look::icon_small, color)),
                )
                .child(t(check.text.clone()).select_text().flex_1().min_w(px(0.0)))
                // Ask AI about this warning, at the end of its row.
                .children(ask.then(|| {
                    super::ai::ask_icon(
                        wb,
                        step.id,
                        super::ai::About::Check {
                            text: check.text.clone(),
                            outcome: check.outcome,
                        },
                        &format!("guide-ask-check-{at}"),
                    )
                })),
        );
    }
    // The passed checks as one line that opens them (Q1337).
    if !passes.is_empty() {
        let key = format!("passes:{:?}", step.id);
        let open = wb.guide.opened.with(|o| o.contains(&key));
        let n = passes.len();
        let words = format!("{n} {} passed", if n == 1 { "check" } else { "checks" });
        list = list.child(
            fold_line(
                wb,
                key,
                open,
                words.clone(),
                Some(view().child(icon("step.done", look::icon_small, p.ok))),
            )
            .test_id("guide-passed-checks"),
        );
        if open {
            for check in passes {
                list = list.child(check_line(check));
            }
        }
    }
    Some(list)
}

/// The passed checks a step's notes leave out because Your samples says
/// them: Find changed genes keeps Your samples' checks in its record (their
/// warnings matter there), but not the groups' line again (Q1335).
fn repeated_checks(s: &Shown, id: GuidedStepId) -> Vec<String> {
    if id != GuidedStepId::Changed {
        return Vec::new();
    }
    let mut said: Vec<String> = super::step(&s.analysis, GuidedStepId::Samples)
        .map(|samples| {
            samples
                .checks
                .iter()
                .map(|c| c.text.clone())
                .chain(samples.sentence.clone())
                .collect()
        })
        .unwrap_or_default();
    said.extend(
        s.wb.with_quick_untracked(super::quick_sample_checks)
            .unwrap_or_default()
            .into_iter()
            .map(|c| c.text),
    );
    // Records written before this rule: the groups' line in its old words.
    if let Some(changed) = super::step(&s.analysis, id) {
        said.extend(
            changed
                .checks
                .iter()
                .filter(|c| {
                    c.outcome == GuidedOutcome::Pass && c.text.contains(" is the reference")
                })
                .map(|c| c.text.clone()),
        );
    }
    said
}

/// A line that opens and closes what it names, kept in
/// `Guide::opened` under `key` while the window is open: the passed
/// checks, About this step (Juanjose, 2026-12-14, Q1336, Q1337).
fn fold_line(wb: &Workbench, key: String, open: bool, words: String, lead: Option<View>) -> View {
    let p = gp();
    let toggle = wb.clone();
    let chevron = look::turned_at(
        &format!("fold:{key}"),
        open,
        1.0,
        icon("chevron.right", look::icon_small, p.muted),
    );
    view()
        .flex_row()
        .items_center()
        .self_start()
        .gap(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .hover(move |st| st.bg(p.ink(look::ROW_HOVER)))
        .role(AccessibilityRole::Button)
        .label(words.clone())
        .accessibility_state(AccessibilityState {
            expanded: Some(open),
            ..Default::default()
        })
        .on_press(move || {
            toggle.guide.opened.update(|o| {
                if !o.remove(&key) {
                    o.insert(key.clone());
                }
            })
        })
        .children(lead)
        .child(t(words).text_color(p.muted))
        .child(chevron)
}

/// The numbers higher, lower and in all, in PubOmixR's volcano colours.
pub fn result_tiles(counts: DirectionalCounts, total: &'static str) -> View {
    result_tiles_in(counts, total, &sandhill_proto::QuickColours::sandhill())
}

/// The numbers higher, lower and in all, in the project's colours
/// (`docs/design/figure-options-plan.md`): each colour on light, its light
/// shade on dark.
pub fn result_tiles_in(
    counts: DirectionalCounts,
    total: &'static str,
    colours: &sandhill_proto::QuickColours,
) -> View {
    let p = gp();
    let (higher, lower) = change_colours(colours);
    row()
        .gap(px(look::GAP_6))
        .child(number_tile("Higher", counts.up, higher))
        .child(number_tile("Lower", counts.down, lower))
        .child(number_tile(total, counts.total, p.text))
}

/// The project's higher and lower colours: each colour on light, its light
/// shade on dark.
fn change_colours(colours: &sandhill_proto::QuickColours) -> (AdaptiveColor, AdaptiveColor) {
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

/// What opens or folds a step's comparison in [`Workbench::guide`]'s
/// `opened` (pathways-plan P2): the first is open unless its key is there,
/// the others folded unless theirs is.
pub(crate) fn comparison_key(id: GuidedStepId, name: &str) -> String {
    format!("comparison:{id:?}:{name}")
}

/// A comparison's row when a step has several (Juanjose, 2026-12-16,
/// pathways-plan P2, on Pathways and Find changed genes alike): its name
/// and its numbers, a click opening or folding what it found. Returns the
/// row and whether it is open.
#[allow(clippy::too_many_arguments)]
fn comparison_row(
    s: &Shown,
    id: GuidedStepId,
    name: &str,
    first: bool,
    label: String,
    counts: Option<DirectionalCounts>,
    words: (&'static str, &'static str),
    index: usize,
) -> (View, bool) {
    let p = gp();
    let key = comparison_key(id, name);
    let open = first != s.wb.guide.opened.with(|o| o.contains(&key));
    let chevron = look::turned_at(
        &format!("fold:{key}"),
        open,
        1.0,
        icon("chevron.right", look::icon_small, p.muted),
    );
    let (higher, lower) = change_colours(&super::figure_options::project_colours(&s.analysis));
    let toggle = s.wb.clone();
    let number = |value: u64, word: &'static str, colour: AdaptiveColor| {
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_4))
            .child(
                t(count(value))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colour),
            )
            .child(t(word).text_color(p.muted))
    };
    let mut row = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .self_start()
        .gap(px(look::GAP_8))
        .py(px(look::GAP_2))
        .pr(px(look::GAP_6))
        .rounded(px(look::CONTROL_RADIUS))
        .hover(move |st| st.bg(p.ink(look::ROW_HOVER)))
        .role(AccessibilityRole::Button)
        .label(label.clone())
        .accessibility_state(AccessibilityState {
            expanded: Some(open),
            ..Default::default()
        })
        .on_press(move || {
            toggle.guide.opened.update(|o| {
                if !o.remove(&key) {
                    o.insert(key.clone());
                }
            })
        })
        .child(chevron)
        .child(bold(label));
    if let Some(counts) = counts {
        row = row
            .child(number(counts.up, words.0, higher))
            .child(number(counts.down, words.1, lower))
            .child(number(counts.total, "in all", p.text));
    }
    let tag = match id {
        GuidedStepId::Pathways => "pathways",
        _ => "changed",
    };
    (row.test_id(&format!("{tag}-comparison-{index}")), open)
}

pub fn number_tile(label: &'static str, value: u64, color: AdaptiveColor) -> View {
    text_tile(label, count(value), color)
}

/// A result's number whose value isn't a count ("0.6", Resolution,
/// chosen): the number in its colour over its label, without a box
/// (Juanjose, 2026-12-14, Q1338; a tile with an edge and a fill until
/// then), room after it to the next.
pub fn text_tile(label: &'static str, value: String, color: AdaptiveColor) -> View {
    let p = gp();
    view()
        .flex_none()
        .mr(px(look::GAP_12))
        .child(
            text(value)
                .text_size(move || px(look::title()))
                .line_height(look::title_line())
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color),
        )
        .child(t(label).text_color(p.muted))
}

/// A figure's cell in [`plot_grid`]: its thumbnail and its name under it.
pub(crate) fn figure_cell() -> View {
    view()
        .w_full()
        .min_w(px(0.0))
        .gap(px(look::GAP_4))
        .p(px(look::GAP_4))
}

/// Two figures to a row, no wider than two thumbnails (each at most
/// `FIGURE_MAX_WIDTH`, Juanjose, 2026-12-07, Q920).
pub fn plot_grid(cells: Vec<View>) -> View {
    let mut grid = view()
        .flex_row()
        .flex_wrap()
        .items_start()
        .w_full()
        .max_w(px(2.0 * figures::FIGURE_MAX_WIDTH + look::GAP_6))
        .gap(px(look::GAP_6));
    for cell in cells {
        grid = grid.child(
            view()
                .w(percentage(0.49))
                .min_w(px(0.0))
                .flex_row()
                .child(cell),
        );
    }
    grid
}

pub fn result_table(label: impl Into<String>, button: View) -> View {
    let p = gp();
    row()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_4))
                .child(icon("table", look::icon_small, p.muted))
                .child(t(label)),
        )
        .child(button)
}

/// A finished step's tables on one line: "Tables", then a button named
/// for each (Juanjose, 2026-12-14, Q1335; a row with its own "Open Table"
/// for each until then).
pub fn tables_line(buttons: Vec<View>) -> View {
    row()
        .gap(px(look::GAP_6))
        .test_id("guide-tables")
        .child(t("Tables").text_color(gp().muted))
        .children(buttons)
}

/// A table's button on [`tables_line`]: its name with the table icon,
/// faded and inert when not `on`.
pub fn table_button(label: &str, on: bool, open: impl Fn() + 'static) -> View {
    let b = widgets::button(label, Some("table"), Kind::Plain, Size::Row);
    if on {
        b.on_press(open)
    } else {
        widgets::enabled(b, false)
    }
}

pub(crate) fn look_at_note(text: impl Into<String>) -> View {
    // A sentence, with its capital (Juanjose, 2026-12-14, Q1335: the
    // steps' words began "in the PCA, …").
    let text: String = text.into();
    let mut chars = text.chars();
    let text = match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => text,
    };
    // Keep the notes' wrap when they stack below the results.
    view()
        .gap(px(look::GAP_2))
        .max_w(px(480.0))
        .child(bold("What to look at"))
        .child(line(text, gp().muted))
}

/// A saved figure's thumbnail with its label under it; a figure with
/// options has Options… beside its name, and "Your options" under it when
/// they are the user's own (`docs/design/figure-options-plan.md`).
pub fn thumbnail(wb: &Workbench, step: GuidedStepId, figure: &GuidedFigure) -> View {
    let (options, calm) = wb
        .with_quick_untracked(|q| {
            let analysis = q.analysis.as_ref();
            (
                analysis
                    .and_then(|a| super::figure_options::figure_has_options(a, step, &figure.file)),
                // Figures R saved, on white: the Guides of the shared step
                // page (Q1340). Western blot's and immunofluorescence's
                // pictures keep their own look.
                !analysis.is_some_and(|a| images::is_images(a) || super::blots::is_blots(a)),
            )
        })
        .unwrap_or((None, true));
    let name = t(figure.label.clone())
        .number_of_lines(1)
        .text_overflow(nsh_core::EllipsizeMode::Tail);
    let mut cell = figure_cell().child(figures::thumbnail(
        wb,
        step,
        &figure.file,
        &figure.label,
        calm,
    ));
    // Ask AI about this figure, beside its name (`ai`).
    let ask = wb.guide_ai_shown().then(|| {
        super::ai::ask_icon(
            wb,
            step,
            super::ai::About::Figure {
                file: figure.file.clone(),
                label: figure.label.clone(),
            },
            &format!("guide-ask-figure-{}", figure.file),
        )
    });
    // The name at the figure's left edge, its buttons at its right
    // (Juanjose, 2026-12-14, Q1335); centred under it before.
    let caption = |name: Text| {
        let row = view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_6))
            .min_w(px(0.0));
        if calm {
            row.child(name.flex_1().min_w(px(0.0)))
        } else {
            row.justify_center()
                .child(name.flex_shrink(1.0).min_w(px(0.0)))
        }
    };
    match options {
        Some(own) => {
            let open = wb.clone();
            let file = figure.file.clone();
            cell = cell.child(
                caption(name)
                    .child(
                        // Always pressable: an open dialog's scrim covers the page.
                        small_button("Options…", Kind::Plain, true, move || {
                            open.figure_options_open(step, &file)
                        })
                        .test_id(&format!("figure-options-open-{}", figure.file)),
                    )
                    .children(ask),
            );
            if own {
                let mine = line("Your options", gp().muted)
                    .test_id(&format!("figure-own-options-{}", figure.file));
                cell = cell.child(if calm { mine } else { mine.text_center() });
            }
        }
        None => {
            cell = cell.child(match ask {
                Some(ask) => caption(name).child(ask),
                None if calm => view().child(name),
                None => view().child(name.text_center()),
            })
        }
    }
    cell
}

/// A picture fitted in a 4:3 box, or a word while there is none.
pub fn thumbnail_box(url: Option<String>, waiting: &str) -> View {
    let p = gp();
    let frame = view()
        .w_full()
        .aspect_ratio(figures::FIGURE_RATIO)
        .rounded(px(look::CONTROL_RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .bg(look::liquid::washed(p.panel))
        .overflow_hidden()
        .items_center()
        .justify_center();
    match url {
        Some(url) => frame.child(image(url).w_full().h_full().object_fit(ResizeMode::Contain)),
        None => frame.child(line(waiting.to_string(), p.muted)),
    }
}

/// A step's saved figures, or Show in Console when they can't be shown:
/// the step's runs show their plots there (Juanjose, 2026-12-07,
/// question 847).
pub fn step_figures(s: &Shown, step: &GuidedStep, had_plots: bool) -> Option<View> {
    if step.figures.is_empty() && !had_plots {
        return None;
    }
    let mut body = column();
    if !step.figures.is_empty() {
        body = body.child(plot_grid(
            step.figures
                .iter()
                .map(|f| thumbnail(&s.wb, step.id, f))
                .collect(),
        ));
    } else {
        let wb = s.wb.clone();
        body = body.child(row().child(small_button(
            "Show in Console",
            Kind::Plain,
            true,
            move || wb.guide_show_console(),
        )));
    }
    Some(body)
}

impl Workbench {
    /// Shows an HTML file of the project in the Viewer, its column opened
    /// in the guided layout too (Read quality's Open the Full Report).
    pub fn guide_show_html(&self, rel: &str) {
        self.guide_show_html_named(rel, rel.rsplit('/').next().unwrap_or(rel));
    }

    pub fn guide_show_html_named(&self, rel: &str, name: &str) {
        let Some(project) = self.project_path() else {
            return;
        };
        crate::panes::viewer::open_html(
            self,
            format!("{}/{rel}", project.trim_end_matches('/')),
            name.to_string(),
        );
        self.layout.open(RightTab::Viewer);
    }

    /// Shows the Console, unfolded, on its Console tab: Show in Console.
    pub fn guide_show_console(&self) {
        // On the Guide's own session, whose runs drew what is to be seen:
        // the Console may show a notebook's (`Console::guide_kernel`).
        if let Some(Some(session)) = self.with_quick_untracked(|q| q.loaded_in.clone()) {
            self.bottom.console.follow_document(self, session);
        }
        let l = self.layout;
        batch(|| {
            l.unfill();
            l.show_middle.set(true);
            l.show_console.set(true);
            l.reveal(crate::layout::Panel::Console);
        });
        self.bottom.choose(self, crate::layout::ConsoleTab::Console);
    }

    /// A table a step made, shown in the data explorer.
    pub fn guided_view_table(&self, name: String) {
        self.quick_view_output(name);
    }
}

// ---- The Guide ---------------------------------------------------------------

/// The header's facts: the kind, the organism, how many samples.
pub fn header_facts(q: &Quick, analysis: &GuidedAnalysis) -> String {
    // A bench plan waiting for its data (phase 5): "RT-qPCR · human · 9
    // samples, 6 genes planned · on This Mac".
    if analysis.waits_for_bench_data()
        && let Some(answers) = super::design::design(analysis).and_then(|d| d.answers.as_ref())
    {
        let mut facts = analysis.kind.label().to_string();
        if let Some(organism) = answers.organism {
            facts.push_str(&format!(" · {}", organism.label().to_lowercase()));
        }
        let n = answers.total_samples();
        let samples = format!("{n} {}", if n == 1 { "sample" } else { "samples" });
        let planned = match answers.qpcr.as_ref().map(|q| q.targets().len()) {
            Some(genes) if genes > 0 => format!(
                "{samples}, {genes} {} planned",
                if genes == 1 { "gene" } else { "genes" }
            ),
            _ => format!("{samples} planned"),
        };
        facts.push_str(&format!(" · {planned} · on This Mac"));
        return facts;
    }
    // "Western blot · 1 membrane, 4 pictures".
    if let Some(blots) = analysis.blots.as_deref() {
        return format!(
            "{} · {}",
            analysis.kind.label(),
            super::blots::pages::summary_rail(blots)
        );
    }
    // "RT-qPCR · 6 plates, 183 wells, from a Bio-Rad CFX".
    if let Some(qpcr) = analysis.qpcr.as_deref() {
        return format!(
            "{} · {}",
            analysis.kind.label(),
            super::qpcr::pages::summary_rail(qpcr)
        );
    }
    // "Immunofluorescence images · 12 samples · 76 fields · DAPI, CD31, αSMA".
    if let Some(imaging) = analysis.imaging.as_deref() {
        return format!(
            "{} · {}",
            analysis.kind.label(),
            images::words::header(imaging)
        );
    }
    // A plan: "Bulk RNA-seq · human · 12 samples planned"; ChIP-seq's
    // says its method once picked and its controls apart: "CUT&RUN · human
    // · 6 samples and 2 controls planned" (phase 5's drawings).
    if analysis.waits_for_reads()
        && let Some(answers) = super::design::design(analysis).and_then(|d| d.answers.as_ref())
    {
        let chip = answers.chip.as_ref().filter(|_| answers.chip_cut());
        let mut facts = chip
            .and_then(sandhill_proto::ChipPlan::decided)
            .map_or(analysis.kind.label(), |method| method.label())
            .to_string();
        if let Some(organism) = answers.organism {
            facts.push_str(&format!(" · {}", organism.label().to_lowercase()));
        }
        let n = answers.total_samples();
        facts.push_str(&format!(
            " · {n} {}",
            if n == 1 { "sample" } else { "samples" }
        ));
        let controls = sandhill_proto::design_chip_libraries(answers)
            .iter()
            .filter(|l| l.is_control())
            .count();
        if chip.is_some() && controls > 0 {
            facts.push_str(&format!(
                " and {controls} {}",
                if controls == 1 { "control" } else { "controls" }
            ));
        }
        facts.push_str(" planned");
        return facts;
    }
    // "Bulk RNA-seq · human, GENCODE 50 · 12 samples".
    if let Some(reads) = reads::header_facts(analysis) {
        let way = reads::pipeline::header_way(analysis)
            .map(|way| format!(" · {way}"))
            .unwrap_or_default();
        // ChIP-seq says its method, not the Guide's three.
        let kind = analysis
            .chip()
            .map_or(analysis.kind.label(), |chip| chip.method.label());
        return format!("{kind} · {reads}{way}");
    }
    let single_cell = analysis.kind == GuidedKind::SingleCell;
    let organism = if single_cell {
        step(analysis, GuidedStepId::Samples)
            .and_then(|step| step.facts["organism"].as_str())
            .filter(|&name| matches!(name, "human" | "mouse"))
    } else {
        q.card
            .organism
            .as_ref()
            .and_then(Known::usable)
            .map(String::as_str)
    };
    let samples = if single_cell {
        Some(sc::input_names(q).count())
    } else {
        sample_names(q).map(|s| s.len())
    };
    let mut facts = analysis.kind.label().to_string();
    // "Single-cell RNA-seq · Python, OmicVerse 2.4.3 · human · 4 samples".
    if sc::python::is_python(analysis) {
        facts.push_str(" · ");
        facts.push_str(&sc::python::header_language(&q.python, analysis));
    }
    if let Some(organism) = organism {
        facts.push_str(&format!(" · {organism}"));
    }
    if let Some(n) = samples {
        facts.push_str(&format!(
            " · {n} {}",
            if n == 1 { "sample" } else { "samples" }
        ));
    }
    facts
}

fn sample_names(q: &Quick) -> Option<Vec<String>> {
    counts_table(q)?
        .samples
        .as_ref()
        .and_then(Known::usable)
        .cloned()
}

/// How the first step's samples read on its line: "6 samples · 2
/// conditions (control 3, treated 3)" (`quick/samples.rs` `summary`); the
/// rail keeps what comes before " (".
fn samples_summary(q: &Quick, names: &[String]) -> String {
    let factors = crate::quick::factors(&q.card);
    let condition = if sc::analysis(q).is_some() {
        sc::sample_condition_factor(factors)
    } else {
        factors.first()
    };
    let n = names.len();
    let mut summary = format!("{n} {}", if n == 1 { "sample" } else { "samples" });
    if let Some(condition) = condition {
        let level_of = |sample: &str| {
            condition
                .assignments
                .iter()
                .find(|(s, l)| s == sample && !l.trim().is_empty())
                .map(|(_, l)| l.as_str())
        };
        let sizes: Vec<(String, usize)> = condition
            .levels
            .iter()
            .filter_map(|level| {
                let k = names
                    .iter()
                    .filter(|s| level_of(s) == Some(level.as_str()))
                    .count();
                (k > 0).then(|| (level.clone(), k))
            })
            .collect();
        if !sizes.is_empty() {
            let noun = if sizes.len() == 1 {
                "condition"
            } else {
                "conditions"
            };
            let listed: Vec<String> = sizes.iter().map(|(l, k)| format!("{l} {k}")).collect();
            summary.push_str(&format!(
                " · {} {noun} ({})",
                sizes.len(),
                listed.join(", ")
            ));
        }
    }
    summary
}

/// What one drawing of the Guide reads (tracked), when the project has a
/// guided analysis.
pub(crate) fn shown(wb: &Workbench) -> Option<Shown> {
    let width = wb.layout.window.get().0;
    let editor = wb.layout.widths(width).1;
    let q = wb.with_quick(Quick::clone)?;
    let analysis = q.analysis.clone()?;
    Some(Shown {
        wb: wb.clone(),
        q,
        analysis,
        links: wb.guide.links.get(),
        sc: wb.guide.sc.get(),
        editor,
    })
}

/// The guided analysis's Guide: the steps' rail (chips when the editor is
/// narrow), and the open step with its footer.
///
/// The open step's scroll view is made once, here, and only what is in
/// it is drawn again: a drawing made again in full brought the page back
/// to its top, as when a level was picked on a lower row of Your samples
/// (Juanjose, 2026-12-14). nsh applies a drawing that a second one
/// replaced in the same turn as an empty one, so everything in it was
/// made new, its scroll views at their start.
pub fn guided(wb: &Workbench) -> AnyElement {
    let wb = wb.clone();
    let chooser = wb.guide.chooser;
    let narrow = {
        let wb = wb.clone();
        move || wb.layout.widths(wb.layout.window.get().0).1 < GUIDE_FOLD
    };
    let (rail, page_of, footer_of) = (wb.clone(), wb.clone(), wb.clone());
    // Another step opened starts at its top: the page's scroll view stays
    // from one drawing to the next.
    {
        let (wb, page) = (wb.clone(), wb.guide.page);
        let shown_step = std::cell::Cell::new(None);
        effect(move || {
            let open = wb
                .with_quick(|q| q.analysis.as_ref().and_then(|a| open_step(a, q.step_open)))
                .flatten();
            if shown_step.replace(open) != open {
                page.scroll_to(point(px(0.0), px(0.0)), false);
            }
        });
    }
    view()
        .flex_1()
        .min_h(px(0.0))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .text_size(move || px(look::small()))
                .style_when(move || !narrow(), |s| s.flex_row().items_stretch())
                .child(dynamic(move || shown(&rail).map(|s| frame(&s))))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        .child(
                            scroll()
                                .flex_1()
                                .min_h(px(0.0))
                                .element_ref(&wb.guide.page)
                                .test_id("guide-page")
                                .child(dynamic(move || shown(&page_of).map(|s| page(&s)))),
                        )
                        .child(dynamic(move || {
                            shown(&footer_of).and_then(|s| page_footer(&s))
                        })),
                ),
        )
        .child(dynamic(move || {
            chooser
                .get()
                .map(|d| crate::welcome::folder_dialog::card(&d))
        }))
        .into_element()
}

/// The step open, if any.
fn open_of(s: &Shown) -> Option<GuidedStep> {
    open_step(&s.analysis, s.q.step_open)
        .and_then(|id| step(&s.analysis, id))
        .cloned()
}

/// What the page's scroll view holds: the open step, or what keeps the
/// analysis from starting.
fn page(s: &Shown) -> View {
    match open_of(s) {
        // Python's steps have pages of their own; those before the count's
        // result are one page in both languages.
        Some(step) => if sc::python::is_python(&s.analysis)
            && !matches!(
                step.id,
                GuidedStepId::Reads | GuidedStepId::CountReads | GuidedStepId::ReadQuality
            ) {
            sc::python::view::step_body(s, &step)
        } else {
            let body = step_body(s, &step);
            if let Some(q) = s.analysis.qpcr.as_deref()
                && let Some(reason) = q.efficiency_review.clone().or_else(|| q.efficiency_block())
            {
                column()
                    .gap(px(look::GAP_6))
                    .child(images::view::mark_line(
                        images::view::Mark::Again,
                        reason,
                        false,
                    ))
                    .child(body)
            } else {
                body
            }
        }
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y)),
        None => input_problems(s)
            .map(|v| v.px(px(look::PANE_PAD_X)).py(px(look::PANE_PAD_Y)))
            .unwrap_or_else(view),
    }
}

/// The open step's footer.
fn page_footer(s: &Shown) -> Option<View> {
    open_of(s).map(|step| footer(s, &step))
}

/// The steps' rail, or a row of chips in a narrow editor.
fn frame(s: &Shown) -> AnyElement {
    let p = gp();
    let narrow = s.narrow();
    let open = open_step(&s.analysis, s.q.step_open);
    let single_cell = s.single_cell();
    let python = sc::python::is_python(&s.analysis);
    let mut rows = Vec::new();
    let is_atac = s.analysis.kind.peaks();
    let atac_reads = is_atac.then(|| s.wb.guide.reads.get());
    let reads_lines = (!is_atac).then(|| reads_rail(s)).flatten();
    // The quick check asks about a sample: Your reads carries the warning
    // (the drawings' `r-checked`), though the record's step has none.
    let reads_warning = (!single_cell && reads::is_reads(&s.analysis))
        .then(|| {
            s.wb.guide
                .reads
                .with(|r| r.state.as_ref().and_then(reads::check::rail_warning))
        })
        .flatten();
    let imaging = images::is_images(&s.analysis);
    // ATAC-seq with peaks in one sample only: the steps after Read quality
    // stay faint names, as in phase 1.
    let atac_one = atac_reads.as_ref().is_some_and(|guide| {
        guide
            .pipeline
            .state
            .as_ref()
            .is_some_and(atac::quality::later_needs_samples)
    });
    let waits = s.analysis.waits_for_reads();
    let small_rna = super::design::small_rna_plan(&s.analysis);
    for (ix, step) in s.analysis.steps.iter().enumerate() {
        if s.analysis.kind == sandhill_proto::GuidedKind::Brightfield
            && step.id == GuidedStepId::PositiveAreas
        {
            continue;
        }
        // Pathways with fewer than 10 changed (Q1232): skipped, and a
        // press opens it, as Experiment design.
        if step.id == GuidedStepId::Pathways
            && let Some(summary) = s.analysis.pathways_skipped()
        {
            rows.push(super::design::view::skipped_row(
                &s.wb,
                ix,
                step.id,
                step.id.label(),
                summary,
                open == Some(step.id),
            ));
            continue;
        }
        // Experiment design: skipped (and pressable) in an analysis made
        // from data; its short suggestion once the sheet is made.
        if step.id == GuidedStepId::Design {
            if super::design::skipped(&s.analysis, step.id).is_some() {
                // "Skipped": its page says why (Q1335).
                rows.push(super::design::view::skipped_row(
                    &s.wb,
                    ix,
                    step.id,
                    step.id.label(),
                    "Skipped",
                    open == Some(step.id),
                ));
            } else if s.analysis.kind == GuidedKind::ChipCut {
                // ChIP-seq's plan says its line as it is answered, as
                // drawn: "CUT&RUN · IgG · E. coli · 3 per group", then
                // "; sheet written"; not decided yet, the method suggested.
                let live = s.wb.guide.design.with(|d| {
                    d.advice
                        .as_ref()
                        .filter(|a| a.complete && !a.rail.is_empty())
                        .map(|a| a.rail.clone())
                });
                let summary = match (super::design::view::rail(step), live) {
                    (Some(done), _) => format!("{done}; sheet written"),
                    (None, Some(live)) => live,
                    (None, None) => super::design::purpose(&s.analysis).into(),
                };
                rows.push(step_row(
                    s,
                    ix,
                    step,
                    open == Some(step.id),
                    narrow,
                    summary,
                ));
            } else {
                let summary = super::design::view::rail(step)
                    .unwrap_or_else(|| super::design::purpose(&s.analysis).into());
                rows.push(step_row(
                    s,
                    ix,
                    step,
                    open == Some(step.id),
                    narrow,
                    summary,
                ));
            }
            continue;
        }
        // A plan before its reads: Your reads waits for them; a small RNA
        // plan's later steps stay faint (section 7).
        if waits && step.id == GuidedStepId::Reads {
            // Continued where the reads are: this plan says where.
            let summary = super::design::design(&s.analysis)
                .and_then(|d| d.continued.as_ref())
                .map_or_else(
                    || super::design::WAITING.into(),
                    |c| format!("continued on {}", crate::welcome::host_label(&c.host)),
                );
            rows.push(step_row(
                s,
                ix,
                step,
                open == Some(step.id),
                narrow,
                summary,
            ));
            continue;
        }
        if small_rna && !narrow {
            rows.push(super::design::view::faint_row(
                ix,
                step.id.label_in(s.analysis.kind),
            ));
            continue;
        }
        // A Western blot: each step with its own line.
        if super::blots::is_blots(&s.analysis)
            && let Some((status, summary)) = super::blots::guide::rail_line(s, step)
        {
            let mut drawn = step.clone();
            drawn.status = status;
            rows.push(step_row(
                s,
                ix,
                &drawn,
                open == Some(step.id),
                narrow,
                summary,
            ));
            continue;
        }
        // RT-qPCR: each step with its own line.
        if super::qpcr::is_qpcr(&s.analysis)
            && let Some((status, summary)) = super::qpcr::guide::rail_line(s, step)
        {
            let mut drawn = step.clone();
            drawn.status = status;
            rows.push(step_row(
                s,
                ix,
                &drawn,
                open == Some(step.id),
                narrow,
                summary,
            ));
            continue;
        }
        if imaging {
            let ix = if s.analysis.kind == sandhill_proto::GuidedKind::Brightfield {
                rows.len()
            } else {
                ix
            };
            if let Some(summary) = images::skipped(&s.analysis, step.id) {
                rows.push(images::guide::skipped_row(
                    ix,
                    step.id,
                    summary,
                    images::words::skipped_tip(images::area_facts::measured(&s.analysis)),
                    open == Some(step.id),
                ));
                continue;
            }
            if let Some((status, summary)) = images::guide::rail_line(s, step) {
                let mut drawn = step.clone();
                drawn.status = status;
                rows.push(step_row(
                    s,
                    ix,
                    &drawn,
                    open == Some(step.id),
                    narrow,
                    summary,
                ));
                continue;
            }
        }
        if atac_one
            && !matches!(
                step.id,
                GuidedStepId::Reads | GuidedStepId::FindPeaks | GuidedStepId::ReadQuality
            )
        {
            continue;
        }
        if let Some(guide) = &atac_reads
            && matches!(
                step.id,
                GuidedStepId::Reads | GuidedStepId::FindPeaks | GuidedStepId::ReadQuality
            )
        {
            let mut drawn = step.clone();
            let summary = match step.id {
                GuidedStepId::Reads => {
                    if guide.atac.draft.as_ref().is_some_and(|draft| draft.pending) {
                        drawn.status = GuidedStatus::NotRun;
                    }
                    guide
                        .atac
                        .draft
                        .as_ref()
                        .and_then(|draft| {
                            if draft.chip.is_some() {
                                atac::chip_inputs::rail(draft)
                            } else {
                                atac::inputs::rail(draft)
                            }
                        })
                        .unwrap_or_else(|| atac::READS_PURPOSE.into())
                }
                GuidedStepId::FindPeaks => guide
                    .pipeline
                    .state
                    .as_ref()
                    .and_then(|state| {
                        if state.stage == sandhill_proto::PipelineStage::Done
                            && state.counts.is_none()
                        {
                            drawn.status = GuidedStatus::Done;
                        }
                        reads::pipeline::atac::rail_line(state)
                    })
                    .unwrap_or_else(|| {
                        if s.analysis.kind == GuidedKind::ChipCut {
                            atac::CHIP_PEAKS_PURPOSE.into()
                        } else {
                            atac::PEAKS_PURPOSE.into()
                        }
                    }),
                GuidedStepId::ReadQuality => {
                    if let Some(report) = &guide.atac.quality {
                        if let Some(summary) = atac::quality::rail(report) {
                            drawn.status = GuidedStatus::Warning;
                            summary
                        } else {
                            if drawn.status == GuidedStatus::Warning {
                                drawn.status = GuidedStatus::Done;
                            }
                            report.sentence.clone()
                        }
                    } else {
                        atac::QUALITY_PURPOSE.into()
                    }
                }
                _ => String::new(),
            };
            rows.push(step_row(
                s,
                ix,
                &drawn,
                open == Some(step.id),
                narrow,
                summary,
            ));
            continue;
        }
        if let Some((reads, count)) = &reads_lines
            && matches!(step.id, GuidedStepId::Reads | GuidedStepId::CountReads)
        {
            let summary = if step.id == GuidedStepId::Reads {
                reads_warning.clone().unwrap_or_else(|| reads.clone())
            } else {
                count.clone()
            };
            let mut shown = step.clone();
            if step.id == GuidedStepId::Reads && reads_warning.is_some() {
                shown.status = GuidedStatus::Warning;
            }
            rows.push(step_row(
                s,
                ix,
                &shown,
                open == Some(step.id),
                narrow,
                summary,
            ));
            continue;
        }
        let samples = (step.id == GuidedStepId::Samples).then(|| {
            if single_cell {
                let names: Vec<String> = sc::input_names(&s.q).cloned().collect();
                samples_summary(&s.q, &names)
            } else if let Some(names) = sample_names(&s.q) {
                samples_summary(&s.q, &names)
            } else if let Some(names) = reads_waiting_names(s) {
                samples_summary(&s.q, &names)
            } else {
                purpose(step.id, single_cell).into()
            }
        });
        let atac_words = atac_reads.is_some();
        let purpose_text = atac_words
            .then(|| super::atac_steps::purpose(s.analysis.kind, step.id))
            .flatten()
            .unwrap_or_else(|| purpose(step.id, single_cell));
        let summary = if s.analysis.kind == GuidedKind::SampleSize {
            if step.status == GuidedStatus::OutOfDate {
                "Inputs changed".into()
            } else {
                step.sentence
                    .clone()
                    .unwrap_or_else(|| "Plan a new study".into())
            }
        } else if python {
            sc::python::step_summary(step, samples, purpose_text)
        } else {
            step_summary(step, samples, purpose_text)
        };
        let summary = if atac_words {
            super::atac_steps::summary(step, summary)
        } else {
            summary
        };
        rows.push(step_row(
            s,
            ix,
            step,
            open == Some(step.id),
            narrow,
            summary,
        ));
    }
    if atac_one {
        // Numbered on from Read quality: 5 once Experiment design is first.
        let first = s
            .analysis
            .steps
            .iter()
            .position(|step| step.id == GuidedStepId::ReadQuality)
            .map_or(4, |ix| ix + 2);
        rows.extend(atac_later_rows(&p, true, first));
    }
    let nav = if narrow {
        let mut chips = view().flex_row().gap(px(look::GAP_4)).p(px(look::GAP_6));
        for r in rows {
            chips = chips.child(r);
        }
        scroll()
            .horizontal()
            .flex_none()
            .min_w(px(0.0))
            .border_b(px(look::HAIRLINE))
            .border_b_color(p.line)
            .bg(look::liquid::washed(p.chrome))
            .test_id("guide-step-chips")
            .child(chips)
    } else {
        let mut list = view().p(px(look::GAP_8)).gap(px(look::GAP_4));
        for r in rows {
            list = list.child(r);
        }
        scroll()
            .flex_none()
            .w(px(GUIDE_RAIL))
            .h_full()
            .border_r(px(look::HAIRLINE))
            .border_r_color(p.line)
            .bg(look::liquid::washed(p.chrome))
            .test_id("guide-step-rail")
            .child(list)
    };
    nav.into_element()
}

/// ATAC-seq's later steps as faint names, numbered from `first`.
/// A ChIP-seq step after Read quality, before it is built: its faint name
/// and what it is for, not pressable.
pub(super) fn atac_later_rows(p: &Palette, one: bool, first: usize) -> impl Iterator<Item = View> {
    let faint = p.faint;
    let muted = p.muted;
    atac::LATER_STEPS
        .into_iter()
        .enumerate()
        .map(move |(ix, name)| {
            let n = ix + first;
            let r = view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .p(px(look::GAP_6))
                .min_h(move || px(look::row()))
                .test_id(&format!("guided-step-{n}"))
                .child(
                    view().w(move || px(look::icon())).items_center().child(
                        view()
                            .size(move || px(look::icon_small()))
                            .rounded_full()
                            .border_1()
                            .border_color(faint),
                    ),
                )
                .child(line(format!("{n} {name}"), muted).number_of_lines(1));
            if one {
                r.tooltip(look::tip("Needs two or more samples with peaks."))
            } else {
                r
            }
        })
}

/// How a step runs, for its line in the step list (Juanjose, 2026-12-07,
/// Q925 A).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RailRun {
    No,
    /// The Guide's own run of the step, since then: "Running · 1m 12s".
    Since(i64),
    /// A step with its own running state (counting the reads, the full
    /// pipeline, finding the peaks, the images' jobs), which keeps its own
    /// line ("Sample 5 of 12 · counting").
    Own,
}

/// Whether step `id` runs: the Guide's run of it (not work that belongs
/// to no step, such as a plot drawn again), else its own running state.
pub(crate) fn rail_run(s: &Shown, id: GuidedStepId) -> RailRun {
    let q = &s.q;
    let working = super::running::working(q) || q.stop == super::running::Stop::Stopping;
    if working
        && let Some((step, since)) = super::running::running_step(q)
        && step == id
    {
        return RailRun::Since(since);
    }
    if own_running(s) == Some(id) {
        return RailRun::Own;
    }
    RailRun::No
}

/// The step whose own job runs: counting the reads (Count the reads, or
/// Find the peaks for ATAC-seq's pipeline), or an images page's job.
fn own_running(s: &Shown) -> Option<GuidedStepId> {
    if images::is_images(&s.analysis) {
        return s
            .wb
            .guide
            .images
            .with(|g| g.running.as_ref().and_then(|r| r.work.step()));
    }
    if !reads::is_reads(&s.analysis) && !s.analysis.kind.peaks() {
        return None;
    }
    s.wb.guide.reads.with(|r| {
        if r.pipeline.running() {
            Some(if s.analysis.kind.peaks() {
                GuidedStepId::FindPeaks
            } else {
                GuidedStepId::CountReads
            })
        } else {
            r.running().then_some(GuidedStepId::CountReads)
        }
    })
}

/// A step's line: its mark, number and name, then what it found or is for.
/// While it runs, the running mark is its mark, and the Guide's own run
/// says "Running · 1m 12s" (Juanjose, 2026-12-07, Q925 A).
fn step_row(
    s: &Shown,
    ix: usize,
    step: &GuidedStep,
    shown: bool,
    narrow: bool,
    summary: String,
) -> View {
    let p = gp();
    let run = rail_run(s, step.id);
    let mark: View = match step.status {
        _ if run != RailRun::No => view()
            .size(move || px(look::icon()))
            .items_center()
            .justify_center()
            .test_id("guided-step-running")
            // The done mark's size (Juanjose, 2026-12-18).
            .child(look::motion::spinner(look::icon)),
        GuidedStatus::Done => view().child(icon("step.done", look::icon, p.ok)),
        GuidedStatus::Warning => view().child(icon("warning", look::icon, p.warn)),
        GuidedStatus::OutOfDate => view().child(icon("refresh", look::icon, p.muted)),
        GuidedStatus::NotRun => {
            let mut ring = view()
                .size(move || px(look::icon_small()))
                .m(px(look::GAP_2 / 2.0))
                .rounded_full()
                .border_1()
                .border_color(move || if shown { look::accent_mark() } else { p.faint })
                .items_center()
                .justify_center();
            if shown {
                ring = ring.child(
                    view()
                        .size(px(look::GAP_6))
                        .rounded_full()
                        .bg(look::accent_mark),
                );
            }
            ring
        }
    };
    let id = step.id;
    let wb = s.wb.clone();
    let name = id.label_in(s.analysis.kind);
    let mut text_col = view()
        .min_w(px(0.0))
        .child(bold(format!("{} {}", ix + 1, name)).number_of_lines(1));
    if !narrow {
        text_col = text_col.flex_1().child(match run {
            RailRun::Since(since) => view()
                .flex_row()
                .test_id("guided-step-running-line")
                .child(line(super::running::RUNNING.to_string(), p.muted).number_of_lines(1))
                .child(
                    look::motion::time_since(move || Some(since), |t| format!(" · {t}"))
                        .text_color(p.muted),
                ),
            _ => view().child(
                line(summary, p.muted)
                    .number_of_lines(2)
                    .text_overflow(nsh_core::EllipsizeMode::Tail),
            ),
        });
        // A change an agent suggested waits on this step.
        let waiting =
            s.wb.guide
                .suggestions
                .with(|list| super::ai::waiting(list, id).len());
        text_col = text_col.children(super::ai::rail_line(waiting));
    }
    let mut r = view()
        .flex_row()
        .items_start()
        .gap(px(look::GAP_8))
        .p(px(look::GAP_6))
        .min_h(move || px(look::row()))
        .rounded(px(look::CONTROL_RADIUS))
        .hover(move |st| st.bg(p.ink(look::ROW_HOVER)))
        .test_id(&format!("guided-step-{}", ix + 1))
        .role(AccessibilityRole::Button)
        .label(name.to_string())
        .on_press(move || wb.guided_open(id))
        .child(view().flex_none().w(move || px(look::icon())).child(mark))
        .child(text_col);
    if narrow {
        r = r
            .flex_none()
            .items_center()
            .border(px(look::HAIRLINE))
            .border_color(p.line);
    }
    // The step shown is raised and neutral, like the picked tab (Juanjose,
    // 2026-11-26, question 7; it was the accent's soft fill).
    if shown {
        r = look::selected(r);
    }
    r
}

/// Where linked inputs are missing, with Locate… for each.
pub(crate) fn input_problems(s: &Shown) -> Option<View> {
    let p = gp();
    if s.links.status_error.is_none() && !s.links.has_missing() {
        return None;
    }
    let busy = s.q.busy.is_some() || s.q.sheet.reading() || s.links.locating.is_some();
    let mut body = view().gap(px(look::GAP_4));
    if let Some(error) = &s.links.status_error {
        body = body.child(line(error.clone(), p.err).max_w(|| px(look::reading_measure())));
    }
    for (ix, input) in s.links.status.missing.iter().enumerate() {
        let file = input.file.clone();
        let wb = s.wb.clone();
        let mut item = view().gap(px(look::GAP_4)).child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .max_w(|| px(look::reading_measure()))
                .child(
                    line(input.message(), p.warn)
                        .min_w(px(0.0))
                        .flex_shrink(1.0),
                )
                .child(
                    small_button("Locate…", Kind::Plain, !busy, move || {
                        wb.guided_locate(file.clone())
                    })
                    .flex_shrink_0()
                    .test_id(&format!("guided-locate-input-{ix}")),
                ),
        );
        if let Some((_, error)) = s
            .links
            .locate_error
            .as_ref()
            .filter(|(f, _)| *f == input.file)
        {
            item = item.child(line(error.clone(), p.err).max_w(|| px(look::reading_measure())));
        }
        body = body.child(item);
    }
    Some(body)
}

/// A stop's red line with Install beside it, when the stop named R
/// packages that are missing (`missing_packages::guide_button`).
fn missing_beside(s: &Shown, id: GuidedStepId, shown: Text) -> AnyElement {
    if s.q.missing_packages.is_empty() {
        return shown.into_element();
    }
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(look::GAP_8))
        .child(shown.min_w(px(0.0)))
        .child(crate::missing_packages::guide_button(
            &s.wb,
            id,
            id.label_in(s.analysis.kind),
            s.q.loaded_in.clone(),
            s.q.missing_packages.clone(),
        ))
        .into_element()
}

/// RT-qPCR's and Western blot's pages, which don't show the Guide's own
/// stop: a run that stopped for missing R packages says so under the
/// page, with Install beside it.
fn with_missing_r(s: &Shown, id: GuidedStepId, page: View) -> View {
    let progress = crate::missing_packages::guide_progress(&s.wb, id);
    if s.q.error.is_none() || s.q.missing_packages.is_empty() {
        return page.child(progress);
    }
    let shown = line(
        format!("Missing R packages: {}.", s.q.missing_packages.join(", ")),
        gp().err,
    )
    .max_w(|| px(look::reading_measure()))
    .test_id("guide-error");
    page.child(
        column()
            .gap(px(look::GAP_8))
            .child(missing_beside(s, id, shown))
            .child(progress),
    )
}

/// A step's page with what an agent's request says of it above, and why it
/// is out of date when that is known, in the Guides whose pages are their
/// own.
fn with_run_card(s: &Shown, step: &GuidedStep, page: View) -> View {
    let above = super::ai_work::above(&s.wb, step);
    let why = out_of_date_why(step);
    if above.is_none() && why.is_none() {
        return page;
    }
    let page = column().children(why).gap(px(look::GAP_12)).child(page);
    column().children(above).child(page)
}

/// Why a step is out of date, above its page: what it was worked out from
/// was read again and is another now (Juanjose, 2026-12-26).
fn out_of_date_why(step: &GuidedStep) -> Option<View> {
    use super::images::view::{Mark, mark_line};
    let why = step.why.as_ref();
    let why = why.filter(|_| step.status == GuidedStatus::OutOfDate)?;
    Some(mark_line(Mark::Again, why.clone(), false).test_id("out-of-date-why"))
}

/// The open step: what it is for, its choices, Run, and what it found.
fn step_body(s: &Shown, step: &GuidedStep) -> View {
    if s.analysis.kind == GuidedKind::SampleSize {
        return with_missing_r(s, step.id, sample_size::body(s, step));
    }
    if images::is_images(&s.analysis)
        && let Some(page) = images::guide::body(s, step)
    {
        return with_run_card(s, step, page);
    }
    if super::qpcr::is_qpcr(&s.analysis)
        && let Some(page) = super::qpcr::guide::body(s, step)
    {
        return with_run_card(s, step, with_missing_r(s, step.id, page));
    }
    if super::blots::is_blots(&s.analysis)
        && let Some(page) = super::blots::guide::body(s, step)
    {
        return with_run_card(s, step, with_missing_r(s, step.id, page));
    }
    if step.id == GuidedStepId::Design {
        return super::design::view::body(s, step);
    }
    if s.analysis.waits_for_reads() {
        if step.id == GuidedStepId::Reads {
            return super::design::view::reads_body(s);
        }
        return planned_waiting(s, step.id);
    }
    let p = gp();
    let q = &s.q;
    let single_cell = s.single_cell();
    let busy = s.busy();
    match step.id {
        GuidedStepId::Reads if s.analysis.kind.peaks() => {
            return atac_inputs(s, false);
        }
        GuidedStepId::FindPeaks => {
            // An agent's suggested cores, above the page as in Count the
            // reads.
            let page = atac_peaks(s, false);
            return match super::ai::cards(s, step) {
                Some(cards) => column().child(cards).child(page),
                None => page,
            };
        }
        GuidedStepId::ReadQuality if s.analysis.kind.peaks() => {
            return atac_quality(s, false);
        }
        GuidedStepId::Reads => return reads_page_body(s),
        GuidedStepId::CountReads if reads::made_from(&s.analysis).is_some() => {
            return made_count_body(s, step);
        }
        GuidedStepId::CountReads => {
            return column()
                .children(super::ai::cards(s, step))
                .child(count_page_body(s, step));
        }
        GuidedStepId::Experiments => return experiments_body(s),
        GuidedStepId::ReadQuality if reads::is_reads(&s.analysis) => {
            return quality_page_body(s, step);
        }
        GuidedStepId::Samples
            if reads::is_cell_reads(&s.analysis) && !reads::counted(&s.analysis) =>
        {
            let guide = s.wb.guide.reads.get();
            let selection = &s
                .analysis
                .reads
                .as_ref()
                .expect("FASTQ selection")
                .selection;
            let names = guide
                .state
                .as_ref()
                .filter(|state| !state.assignment_samples.is_empty())
                .map(|state| state.assignment_samples.clone())
                .unwrap_or_else(|| {
                    let mut seen = std::collections::HashSet::new();
                    selection
                        .samples
                        .iter()
                        .filter(|row| row.included)
                        .filter_map(|row| {
                            let name = row.sample_name();
                            seen.insert(name).then(|| name.to_owned())
                        })
                        .collect()
                });
            let rows: Vec<_> = names.into_iter().map(|name| (name, None)).collect();
            return crate::quick::samples::view::your_samples(
                &s.wb,
                &s.q,
                column()
                    .child(reads::view::title("Your samples"))
                    .child(prose(reads::cells::SAMPLE_WAIT)),
                &rows,
                None,
                true,
                q.busy.is_some() || s.q.sheet.reading() || s.links.locating.is_some(),
                s.step_width(),
            );
        }
        GuidedStepId::Samples if reads::is_reads(&s.analysis) && !reads::counted(&s.analysis) => {
            return bulk_samples_while_counting(s);
        }
        id if reads::waits_for_counts(&s.analysis, id) => {
            let atac = super::atac_steps::is_atac(&s.analysis);
            let name = id.label_in(s.analysis.kind);
            let explained = atac
                .then(|| super::atac_steps::explanation(s.analysis.kind, id))
                .flatten()
                .unwrap_or_else(|| {
                    slides_report_sentence(&s.analysis, id)
                        .unwrap_or_else(|| explanation(id, single_cell))
                });
            return column()
                .child(
                    text(name)
                        .text_size(move || px(look::title()))
                        .line_height(look::title_line())
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(prose(explained))
                .child(prose(if atac {
                    format!("{name} opens once the peaks are found.")
                } else {
                    format!("{name} opens once the reads are counted.")
                }));
        }
        _ => {}
    }
    let ran = finished(step.status);
    if ran {
        s.wb.sync_guide_figures(step);
    }
    let id = step.id;
    let atac = super::atac_steps::is_atac(&s.analysis);
    let mut body = column().child(step_title(s, id));
    // A change an agent suggested to this step, as a card at its top.
    body = body.children(super::ai::cards(s, step));
    body = body.children(super::ai_work::above(&s.wb, step));
    let explained = atac
        .then(|| super::atac_steps::explanation(s.analysis.kind, id))
        .flatten()
        .unwrap_or_else(|| {
            slides_report_sentence(&s.analysis, id).unwrap_or_else(|| explanation(id, single_cell))
        });
    if explained.is_empty() {
        // Nothing to say, nothing to fold.
    } else if !ran || id == GuidedStepId::Samples {
        body = body.child(prose(explained));
        if id != GuidedStepId::Samples {
            // What it makes, as a sentence after what it is for (Q1340).
            body = body.children(preview(s, id));
        }
    } else {
        // Once the step has run, what it is for folds under About this
        // step (Juanjose, 2026-12-14, Q1336).
        let key = format!("about:{id:?}");
        let open = s.wb.guide.opened.with(|o| o.contains(&key));
        body = body.child(
            fold_line(&s.wb, key, open, "About this step".into(), None).test_id("guide-about"),
        );
        if open {
            body = body.child(prose(explained));
        }
    }
    if id == GuidedStepId::Samples && s.links.status.linked {
        body = body.child(prose(
            "Your files stay where they are: data/ links to them. Moving or deleting them stops this analysis.",
        ));
    }
    if id == GuidedStepId::Samples && atac {
        body = body.child(
            line(
                if s.analysis.kind == GuidedKind::ChipCut {
                    "The groups were set in Your reads. The controls aren’t listed: they have no counts of their own, each sample’s peaks having been found against its control. Levels… still sets the groups’ order."
                } else {
                    "The groups were set in Your reads, where nf-core used them for one track per group. Levels… still sets their order."
                },
                p.muted,
            )
            .max_w(|| px(look::reading_measure())),
        );
    }
    if id == GuidedStepId::Quality && reads::is_cell_reads(&s.analysis) {
        body = body.child(prose("This step checks each cell. Read quality checks how the reads were counted and the cells found."));
    }
    body = body.children(input_problems(s));
    if let Some(stopped) = q.stopped.filter(|stopped| stopped.shows_on(id)) {
        body = body.child(line(stopped.page(), p.err).max_w(|| px(look::reading_measure())));
    } else if let Some(error) = &q.error {
        if id == GuidedStepId::Changed && !single_cell && from_r(error) {
            // Said once, in plain words, R's own message under a fold
            // (Juanjose, 2026-12-15, part 3).
            body = body.child(missing_beside(
                s,
                id,
                line(changed_stopped(error), p.err)
                    .max_w(|| px(look::reading_measure()))
                    .test_id("de-error"),
            ));
            let key = "r-message:Changed".to_string();
            let shown = s.wb.guide.opened.with(|o| o.contains(&key));
            body = body.child(
                fold_line(&s.wb, key, shown, "R’s message".into(), None)
                    .test_id("de-error-message"),
            );
            if shown {
                body = body.child(
                    line(error.clone(), p.muted)
                        .max_w(|| px(look::reading_measure()))
                        .selectable(true)
                        .selection_color(look::text_highlight),
                );
            }
        } else {
            body = body.child(missing_beside(
                s,
                id,
                line(error.clone(), p.err)
                    .max_w(|| px(look::reading_measure()))
                    .test_id("guide-error"),
            ));
        }
    }
    // Not while a run is at them.
    if q.work.as_ref().is_none_or(|work| !work.stoppable()) {
        body = body.children(out_of_date_why(step));
        body = body.children(after_stop(s, step));
        body = body.children(super::undrawn::on_page(s, step));
    }
    // The Install asked for beside it, as it goes and how it ended; it
    // stays once the line has gone ("Installed. Run the step again.").
    body = body.child(crate::missing_packages::guide_progress(&s.wb, id));
    let header = (ran && id != GuidedStepId::Samples)
        .then(|| std::mem::replace(&mut body, view().gap(px(look::GAP_12)).min_w(px(0.0))));
    if !ran && id != GuidedStepId::Samples {
        body = body.children(super::ai_work::history(step, &s.wb));
        if step.status != GuidedStatus::OutOfDate {
            body = body.children(guide_checks(&s.wb, step, false, false, &[]));
        }
        if explained.is_empty() {
            body = body.children(preview(s, id));
        }
    }
    // Find changed genes' and Pathways' help on their choices, for the
    // right column (F1; pathways-plan P1).
    let mut choices_help: Option<View> = None;
    body = match id {
        GuidedStepId::Samples if single_cell => sc::view::samples(s, step, busy, body),
        id if single_cell && id != GuidedStepId::Report => {
            body.child(sc::view::step(s, step, busy))
        }
        GuidedStepId::Samples => bulk_samples(s, body),
        GuidedStepId::Quality => quality_body(s, step, body, busy),
        GuidedStepId::Changed => {
            let (shown, help) = changed_body(s, step, body, busy);
            choices_help = help;
            shown
        }
        GuidedStepId::NearbyGenes | GuidedStepId::Motifs if atac => {
            if ran {
                body.child(if id == GuidedStepId::NearbyGenes {
                    super::atac_steps::nearby_results(s, step)
                } else {
                    super::atac_steps::motifs_results(s, step)
                })
            } else {
                body.children(super::atac_steps::lines(s, id))
            }
        }
        GuidedStepId::Pathways => {
            // Passed over with fewer than 10 changed (Q1232): why, first.
            if s.analysis.pathways_skipped().is_some() {
                body = body.child(
                    line(super::pathways_skipped_page(&s.analysis), p.muted)
                        .test_id("pathways-skipped"),
                );
            }
            let running = super::running::running_step(q)
                .is_some_and(|(running, _)| running == GuidedStepId::Pathways);
            if let Some(drawing) = super::undrawn::drawing(q, id) {
                body.child(drawing)
            } else if running {
                // Run closes the choices: one line says what runs
                // (pathways-plan, as Find changed genes' F2).
                let said =
                    crate::quick::pathways::running_words(&q.card.enrichment, results_of(q).len());
                body.child(t(said).test_id("pathways-running"))
            } else {
                // Before a run the choices show, as on Find changed genes
                // (P1, option C); after it Change… shows them above the
                // results. Their help goes to the right column.
                if !ran {
                    if let Some((said, all)) = pathways_comparisons(&results_of(q)) {
                        body = body.child(t(said).test_id("pathways-comparisons"));
                        if let Some(all) = all {
                            let key = "pathways-all".to_string();
                            let shown = s.wb.guide.opened.with(|o| o.contains(&key));
                            body =
                                body.child(fold_line(&s.wb, key, shown, "Show all".into(), None));
                            if shown {
                                body = body.child(prose(all));
                            }
                        }
                    }
                    if atac {
                        body = body.children(super::atac_steps::lines(s, id));
                    }
                }
                if (!ran || q.guide_choices == Some(id)) && !results_of(q).is_empty() {
                    let form = crate::quick::view::pathways::pathway_form(&s.wb, q);
                    body = body.child(form.choices);
                    choices_help = Some(form.help);
                }
                if ran {
                    body = body.child(pathway_results(s, step, busy));
                }
                body
            }
        }
        GuidedStepId::Report => body
            .children(report_files(s, step))
            .children(super::ai_work::figures(&s.wb))
            // RT-qPCR's raw curves as RDES tables (phase 5, Q1163).
            .children(super::qpcr::guide::raw_curves(s))
            .children(ran.then(|| reads_methods(&s.analysis, step)).flatten()),
        _ => body,
    };
    // A figure's Options… is a dialog over the window (Juanjose,
    // 2026-12-15): the step stays as it is under it, where it was scrolled.
    if let Some(header) = header {
        let notes = atac
            .then(|| {
                // Motifs against the genome only (Q1232): no heat map.
                if id == GuidedStepId::Motifs && super::atac_steps::genome_only(step) {
                    Some(super::atac_steps::genome_only_look_at(s.analysis.kind))
                } else {
                    super::atac_steps::look_at(s.analysis.kind, id)
                }
            })
            .flatten()
            .or_else(|| look_at(step, single_cell));
        body = if notes.is_some()
            || !step.checks.is_empty()
            || choices_help.is_some()
            || !step.history.is_empty()
        {
            let notes_col = view()
                .min_w(px(0.0))
                .gap(px(look::GAP_8))
                // A step's help on its choices, while Change… shows them,
                // above the checks (F1; pathways-plan P1).
                .children(choices_help.take().map(|help| help.pb(px(look::GAP_8))))
                .children(guide_checks(
                    &s.wb,
                    step,
                    true,
                    s.wb.guide_ai_shown(),
                    &repeated_checks(s, id),
                ))
                .children(notes.map(look_at_note))
                .children(super::ai_work::history(step, &s.wb));
            beside_notes(s.notes_beside(), header, body, notes_col)
        } else {
            header.child(body)
        };
    } else if let Some(help) = choices_help.take() {
        // Before a run Find changed genes' and Pathways' choices have their
        // help in the right column too (Juanjose, 2026-12-15, F1;
        // 2026-12-16, pathways-plan P1).
        body = beside_notes(s.notes_beside(), body, view(), help);
    }
    if (q.not_ready && single_cell) || (q.error.is_some() && !q.missing_packages.is_empty()) {
        // The project's device's R and Python.
        let host = s.wb.host.clone();
        body = body.child(row().child(small_button(
            "Open R and Python",
            Kind::Plain,
            true,
            move || crate::welcome::show_page_on(crate::welcome::Page::Ready, &host),
        )));
    }
    body
}

/// Your samples of a bulk analysis: the checks, then the table of samples
/// and their groups (Your samples' port draws the table).
/// The samples of a bulk analysis from FASTQ files before its counts:
/// the background program's names once counting starts, else Your reads'.
fn reads_waiting_names(s: &Shown) -> Option<Vec<String>> {
    if reads::is_cell_reads(&s.analysis) || reads::counted(&s.analysis) {
        return None;
    }
    let selection = &s.analysis.reads.as_ref()?.selection;
    let names = s.wb.guide.reads.with(|r| {
        r.state
            .as_ref()
            .filter(|state| !state.assignment_samples.is_empty())
            .map(|state| state.assignment_samples.clone())
    });
    Some(without_controls(
        &s.analysis,
        names.unwrap_or_else(|| {
            selection
                .samples
                .iter()
                .filter(|row| row.included)
                .map(|row| row.name.clone())
                .collect()
        }),
    ))
}

/// ChIP-seq's, CUT&RUN's and CUT&Tag's samples alone: their controls
/// have no peaks of their own to compare (as Recent counts them, Q1251).
pub(crate) fn without_controls(analysis: &GuidedAnalysis, names: Vec<String>) -> Vec<String> {
    let Some(groups) = analysis.reads.as_ref().and_then(|r| r.atac.as_ref()) else {
        return names;
    };
    names
        .into_iter()
        .filter(|name| {
            !groups
                .assignments
                .iter()
                .any(|row| row.is_control() && row.sample == *name)
        })
        .collect()
}

/// Your samples while a bulk analysis's reads are counted (the drawings'
/// screen 11): open for naming the groups; its checks wait for the counts,
/// and the gene symbols come with them.
/// Open the Run, while the run an experiment's analysis was made from is
/// where it was.
fn open_the_run(s: &Shown) -> Option<reads::view::Act> {
    let folder =
        s.wb.guide
            .reads
            .with(|r| r.state.as_ref().and_then(|state| state.run_folder.clone()))?;
    let wb = s.wb.clone();
    Some(std::rc::Rc::new(move || {
        wb.experiments_open(folder.clone())
    }))
}

/// Count the reads in an experiment's analysis: done in the run.
fn made_count_body(s: &Shown, step: &GuidedStep) -> View {
    let Some(counted_in) = reads::made_from(&s.analysis) else {
        return view();
    };
    let state = s.wb.guide.reads.with(|r| r.state.clone());
    column()
        .child(reads::experiments::counted_body(
            counted_in,
            state.as_ref(),
            open_the_run(s),
        ))
        .children(super::ai_work::history(step, &s.wb))
}

fn made_count_footer(s: &Shown) -> View {
    let Some(counted_in) = reads::made_from(&s.analysis) else {
        return view();
    };
    let wb = s.wb.clone();
    reads::experiments::counted_footer(
        counted_in,
        std::rc::Rc::new(move || wb.guided_open_next(GuidedStepId::CountReads)),
    )
}

/// The run's Experiments step (`docs/design/experiment-groups-plan.md`,
/// section 3.4).
fn experiments_parts(s: &Shown) -> (reads::ReadsGuide, bool) {
    (s.wb.guide.reads.get(), reads::counted(&s.analysis))
}

fn experiments_page<'a>(
    s: &Shown,
    guide: &'a reads::ReadsGuide,
    counted: bool,
) -> reads::experiments::ExperimentsPage<'a> {
    reads::experiments::ExperimentsPage {
        state: guide.experiments.as_ref(),
        counted,
        sending: guide.experiments_sending,
        error: guide.experiments_error.as_deref(),
        renaming: guide.renaming_experiment.as_deref(),
        naming_for: guide.experiment_for.as_deref(),
        text: s.wb.guide.reads_text,
        plan: guide.experiment_plan.as_ref(),
        similarity: Some(&guide.similarity),
    }
}

fn experiments_actions(wb: &Workbench) -> reads::experiments::ExperimentsActions {
    let (make, open, menu, named, cancel) =
        (wb.clone(), wb.clone(), wb.clone(), wb.clone(), wb.clone());
    reads::experiments::ExperimentsActions {
        make: std::rc::Rc::new(move |names| make.experiments_make(names)),
        open: std::rc::Rc::new(move |folder| open.experiments_open(folder)),
        menu: std::rc::Rc::new(move |experiment| menu.experiments_menu(experiment)),
        named: std::rc::Rc::new(move || named.experiments_named()),
        cancel: std::rc::Rc::new(move || cancel.experiments_cancel()),
        into_plan: {
            let wb = wb.clone();
            std::rc::Rc::new(move |name| wb.experiment_plan_open(name))
        },
        choose_plan: {
            let wb = wb.clone();
            std::rc::Rc::new(move |index| wb.experiment_plan_choose(index))
        },
        confirm_plan: {
            let wb = wb.clone();
            std::rc::Rc::new(move || wb.experiment_plan_confirm())
        },
        close_plan: {
            let wb = wb.clone();
            std::rc::Rc::new(move || wb.experiment_plan_close())
        },
        toggle_similarity: {
            let wb = wb.clone();
            std::rc::Rc::new(move || wb.experiment_similarity_toggle())
        },
        similarity_page: {
            let wb = wb.clone();
            std::rc::Rc::new(move |row, col| wb.experiment_similarity_page(row, col))
        },
    }
}

fn experiments_body(s: &Shown) -> View {
    let (guide, counted) = experiments_parts(s);
    reads::experiments::body(
        &experiments_page(s, &guide, counted),
        &experiments_actions(&s.wb),
    )
}

fn experiments_footer(s: &Shown) -> View {
    let (guide, counted) = experiments_parts(s);
    reads::experiments::footer(
        &experiments_page(s, &guide, counted),
        &experiments_actions(&s.wb),
    )
}

fn bulk_samples_while_counting(s: &Shown) -> View {
    let p = gp();
    let state = s.wb.guide.reads.with(|r| r.state.clone());
    let Some(selection) = s.analysis.reads.as_ref().map(|r| &r.selection) else {
        return view();
    };
    let rows: Vec<_> = reads_waiting_names(s)
        .unwrap_or_default()
        .into_iter()
        .map(|name| (name, None))
        .collect();
    let busy = s.q.busy.is_some() || s.q.sheet.reading() || s.links.locating.is_some();
    crate::quick::samples::view::your_samples_with(
        &s.wb,
        &s.q,
        column()
            .child(reads::view::title("Your samples"))
            .child(prose(explanation(GuidedStepId::Samples, false)))
            .child(
                line(reads::words::samples_wait(state.as_ref()), p.muted)
                    .max_w(|| px(look::reading_measure()))
                    .test_id("samples-wait-for-counts"),
            ),
        &rows,
        None,
        Some(reads::words::symbols_wait(selection)),
        false,
        busy,
        s.step_width(),
    )
}

/// Bulk Your samples under `body`, the step's title and lines.
fn bulk_samples(s: &Shown, mut body: View) -> View {
    // An experiment's analysis says where it was counted (drawn in
    // `docs/design/ui/experiment-groups/a-made-*.jpg`).
    if let Some(line) = made_line(s) {
        body = body.child(line);
    }
    let checks =
        s.wb.with_quick_untracked(super::quick_sample_checks)
            .unwrap_or_default();
    if !checks.is_empty() {
        body = body.child(sample_checks(&checks));
    }
    // How to change the reference, once the groups pass (Q1335).
    let all_pass = !checks.is_empty() && checks.iter().all(|c| c.outcome == GuidedOutcome::Pass);
    if all_pass && let Some(factor) = crate::quick::factors(&s.q.card).first() {
        body = body.child(
            line(super::reference_hint(&factor.name), gp().muted)
                .max_w(|| px(look::reading_measure()))
                .test_id("samples-reference-hint"),
        );
    }
    samples_table(s, body)
}

fn quality_body(s: &Shown, step: &GuidedStep, mut body: View, busy: bool) -> View {
    let p = gp();
    let id = step.id;
    if finished(step.status) {
        // One line where its two tiles were (Juanjose, 2026-12-14, Q1338):
        // the step list, the notes and the footer say the warnings too.
        let warnings = step
            .checks
            .iter()
            .filter(|c| c.outcome != GuidedOutcome::Pass)
            .count();
        let mut said = match warnings {
            0 => "No warnings".to_owned(),
            1 => "1 warning".to_owned(),
            n => format!("{n} warnings"),
        };
        if let Some(rows) = step.facts["libraries"].as_array() {
            said.push_str(&format!(" · {} libraries", rows.len()));
        }
        body = body
            .child(line(said, p.muted).test_id("quality-line"))
            .child(quality_plots(s, step, busy));
    }
    if s.q.guide_choices == Some(id) || !step.left_out.is_empty() {
        body = body.child(leave_out_row(s, step, busy));
    }
    body
}

/// A figure saved for `plot` of `table`, else the button that draws it.
fn plot_cell(s: &Shown, step: &GuidedStep, plot: QuickPlot, table: &str, draw: View) -> View {
    match step
        .figures
        .iter()
        .find(|f| f.plot == Some(plot) && f.table.as_deref() == Some(table))
    {
        Some(figure) => thumbnail(&s.wb, step.id, figure),
        None => draw,
    }
}

fn quality_plots(s: &Shown, step: &GuidedStep, busy: bool) -> View {
    let cells = step
        .requests
        .iter()
        .filter_map(|request| {
            let QuickRequest::Plot { plot, table, .. } = request else {
                return None;
            };
            let plot = *plot;
            let wb = s.wb.clone();
            let draw = small_button(
                crate::quick::plot_label(plot),
                Kind::Plain,
                !busy,
                move || {
                    wb.plot_window
                        .after_press(&wb, || wb.guided_draw_quality_plot(plot));
                },
            );
            Some(plot_cell(s, step, plot, table, draw))
        })
        .collect();
    plot_grid(cells)
}

/// Leave Out a Sample…, its reason, and the samples left out.
fn leave_out_row(s: &Shown, step: &GuidedStep, busy: bool) -> View {
    let q = &s.q;
    let mut list = view().gap(px(look::GAP_4));
    for (ix, left) in step.left_out.iter().enumerate() {
        let sample = left.sample.clone();
        let wb = s.wb.clone();
        list = list.child(
            row()
                .child(t(format!("Left out {}: {}", left.sample, left.reason)).max_w(px(480.0)))
                .child(
                    small_button("Put Back", Kind::Plain, !busy, move || {
                        wb.guided_put_back(sample.clone())
                    })
                    .test_id(&format!("guided-put-back-{ix}")),
                ),
        );
    }
    if let Some(sample) = &q.leaving_out {
        let chosen = sample.clone();
        let (cancel, leave) = (s.wb.clone(), s.wb.clone());
        list = list
            .child(t(format!(
                "Leave out {sample}? Say why: the report gives the reason."
            )))
            .children(q.inputs.map(|inputs| {
                field(inputs.reason, crate::quick::placeholder::REASON)
                    .w(px(GUIDE_FORM_FIELD))
                    .test_id("guided-leave-reason")
            }))
            .child(
                row()
                    .child(small_button("Cancel", Kind::Plain, true, move || {
                        cancel.update_quick(|q| q.leaving_out = None)
                    }))
                    .child(
                        small_button("Leave Out", Kind::Primary, !busy, move || {
                            let reason = leave.quick_input(|i| i.reason);
                            leave.guided_leave_out(chosen.clone(), reason);
                            if let Some(Some(inputs)) = leave.with_quick_untracked(|q| q.inputs) {
                                inputs.reason.set(String::new());
                            }
                        })
                        .test_id("guided-leave-out"),
                    ),
            );
    } else if q.guide_choices == Some(step.id) {
        let samples: Vec<String> = counts_table(q)
            .and_then(|t| t.samples.as_ref())
            .and_then(Known::usable)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|s| !step.left_out.iter().any(|l| &l.sample == s))
            .filter(|s| !samples_left_out(q).iter().any(|l| &l.sample == s))
            .collect();
        if !samples.is_empty() {
            let wb = s.wb.clone();
            list = list.child(
                row().child(
                    small_button("Leave Out a Sample…", Kind::Plain, !busy, move || {
                        let items = samples
                            .iter()
                            .map(|sample| {
                                let (wb, sample) = (wb.clone(), sample.clone());
                                MenuItem::new(sample.clone()).on_select(move || {
                                    let sample = sample.clone();
                                    wb.update_quick(|q| q.leaving_out = Some(sample))
                                })
                            })
                            .collect();
                        drop(popup_menu(items));
                    })
                    .test_id("guided-leave-pick"),
                ),
            );
        }
    }
    list
}

/// Find changed genes (Juanjose, 2026-12-15, part 3 of
/// `docs/design/find-changed-genes-plan.md`, option C): before a run its
/// choices show, their help in the right column (the second value); while
/// it runs, one line of what runs (F2); after a run, Change… shows the
/// choices above the results. A failed run shows them again.
fn changed_body(s: &Shown, step: &GuidedStep, mut body: View, busy: bool) -> (View, Option<View>) {
    let q = &s.q;
    let ran = finished(step.status);
    let counts = counts_table(q).cloned();
    let request = counts
        .as_ref()
        .and_then(|table| s.wb.guided_changed_request(table, &mut Vec::new()));
    let design = counts
        .as_ref()
        .and_then(|table| crate::quick::differential::summary_title(&q.de, &q.card, table));
    if let Some(drawing) = super::undrawn::drawing(q, GuidedStepId::Changed) {
        return (body.child(drawing), None);
    }
    if super::running::running_step(q).is_some_and(|(id, _)| id == GuidedStepId::Changed) {
        let said = request
            .as_ref()
            .and_then(|request| running_line(request, design.as_deref()));
        return (
            body.children(said.map(|said| t(said).test_id("de-running"))),
            None,
        );
    }
    // The cutoffs of the run recorded, else of the next one.
    let differential = if ran {
        step.requests
            .iter()
            .find(|r| matches!(r, QuickRequest::Differential { .. }))
    } else {
        request.as_ref()
    };
    let omnibus = matches!(
        differential,
        Some(QuickRequest::Differential { settings, .. }) if settings.reduced.is_some()
    );
    let editing = q.open == Some(Item::Cutoffs);
    let open = !ran || q.show_differential || q.error.is_some();
    if open || editing {
        // The comparisons once: after a run the result's line says them.
        if !ran
            && let Some((said, all)) = request
                .as_ref()
                .and_then(|request| super::comparisons_line(request, design.as_deref()))
        {
            body = body.child(t(said).test_id("de-comparisons"));
            if let Some(all) = all {
                let key = "compare-all".to_string();
                let shown = s.wb.guide.opened.with(|o| o.contains(&key));
                body = body.child(
                    fold_line(&s.wb, key, shown, "Show all".into(), None)
                        .test_id("de-comparisons-all"),
                );
                if shown {
                    body = body.child(prose(all));
                }
            }
        }
        // The cutoffs, and the only way to them before a run.
        let toggle = s.wb.clone();
        body = body.child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(look::GAP_8))
                .child(t(super::cutoffs_line(q.card.cutoffs, omnibus)).test_id("de-cutoffs"))
                .child(
                    small_button(
                        if editing { "Hide Cutoffs" } else { "Change…" },
                        Kind::Plain,
                        true,
                        move || toggle.quick_toggle(Item::Cutoffs),
                    )
                    .test_id("de-cutoffs-change"),
                ),
        );
        if super::atac_steps::is_atac(&s.analysis) {
            body = body.children(super::atac_steps::lines(s, GuidedStepId::Changed));
        }
    }
    if editing {
        let wb = s.wb.clone();
        body = body.child(crate::quick::view::cutoffs_editor(
            &s.wb,
            q,
            omnibus,
            busy,
            move |cutoffs| wb.guided_change_cutoffs(cutoffs),
        ));
    }
    let mut help = None;
    if let Some(table) = counts.filter(|_| open) {
        let form = crate::quick::view::differential::find_changed_genes(&s.wb, q, &table);
        body = body.child(form.choices);
        help = form.help;
    }
    if ran {
        body = body.child(changed_results(s, step, busy));
        if s.analysis.kind == sandhill_proto::GuidedKind::BulkRnaseq
            && let Some(summary) = expression_filter_summary(&step.facts["expression_filter"])
        {
            let last_filter = super::ai::ran_with(&s.analysis).and_then(|ran| ran.low_expression);
            let changed = open
                && matches!(&request,
                    Some(QuickRequest::Differential { settings, .. }) if settings.low_expression != last_filter
                );
            help = Some(
                view()
                    .gap(px(look::GAP_8))
                    .children(help)
                    .child(prose(summary).test_id("de-filter-summary"))
                    .children(changed.then(|| prose("Run again to apply the new filter. The results shown are from the last run."))),
            );
        }
    }
    (body, help)
}

fn expression_filter_summary(facts: &serde_json::Value) -> Option<String> {
    let kept = facts["kept"].as_u64()?;
    let removed = facts["removed"].as_u64()?;
    let mut tested = facts["tested"]
        .as_array()?
        .iter()
        .filter_map(|n| n.as_u64());
    let first = tested.next()?;
    let (fewest, most) = tested.fold((first, first), |(lo, hi), n| (lo.min(n), hi.max(n)));
    let tested = if fewest == most {
        fewest.to_string()
    } else {
        format!("{fewest} to {most}")
    };
    Some(format!(
        "Last run: {kept} genes went into the fit and {removed} were removed before fitting. {tested} genes had a p-value per comparison."
    ))
}

/// Whether a step's error came from R (the daemon passes R's errors on,
/// "Error in …"), not from the Guide's or the daemon's own words ("the
/// session is busy running code…"); the client's "daemon error: " is
/// dropped before either is kept (`quick::plain_error`).
fn from_r(error: &str) -> bool {
    error.contains("Error in ") || error.contains("Error:") || error.starts_with("Error")
}

/// Find changed genes' error from R in plain words (part 3, said once):
/// R's own message is under a fold, and the footer says only that it
/// stopped.
fn changed_stopped(error: &str) -> String {
    if error.contains("No genes pass the low-expression filter") {
        "No genes pass the low-expression filter. Lower the minimum count or number of samples."
            .into()
    } else if error.contains("The low-expression filter leaves a sample with zero counts") {
        "One or more samples have no reads left after filtering. Lower the minimum count or number of samples.".into()
    } else if error.contains("dispersion estimates are within 2 orders of magnitude") {
        "Find changed genes stopped: DESeq2 could not fit the counts. The samples in each group may be too alike, such as the same counts twice.".into()
    } else {
        "Find changed genes stopped: R reported an error.".into()
    }
}

/// What runs, in one line, while Find changed genes runs (F2): "DESeq2 ·
/// dexamethasone vs untreated within each cell_line · 4 results tables ·
/// no batch correction · changed: adjusted p below 0.05 and more than
/// 2-fold".
fn running_line(request: &QuickRequest, design: Option<&str>) -> Option<String> {
    let QuickRequest::Differential { settings, .. } = request else {
        return None;
    };
    let n = settings.outputs.len();
    let what = match design {
        Some(design) if n > 2 => design.to_string(),
        _ => super::comparisons_text(request)?
            .trim_start_matches("Compares ")
            .trim_end_matches('.')
            .to_string(),
    };
    let tables = format!("{n} results {}", if n == 1 { "table" } else { "tables" });
    let batch = match &settings.batch {
        sandhill_proto::QuickDeBatch::None => "no batch correction".to_string(),
        batch => batch.label().to_string(),
    };
    let changed = super::cutoffs_line(settings.cutoffs, settings.reduced.is_some());
    let changed = changed.trim_end_matches('.');
    let changed = changed.replacen("Changed", "changed", 1);
    Some(format!(
        "{} · {what} · {tables} · {batch} · {changed}",
        settings.method.label()
    ))
}

fn changed_results(s: &Shown, step: &GuidedStep, busy: bool) -> View {
    let p = gp();
    let method = step.requests.iter().find_map(|request| match request {
        QuickRequest::Differential { settings, .. } => Some(settings.method.label()),
        _ => None,
    });
    let results = results_of(&s.q);
    // The cutoffs the run used, for the line when nothing passed them.
    let (cutoffs, omnibus) = step
        .requests
        .iter()
        .find_map(|request| match request {
            QuickRequest::Differential { settings, .. } => {
                Some((settings.cutoffs, settings.reduced.is_some()))
            }
            _ => None,
        })
        .unwrap_or((s.q.card.cutoffs, false));
    let mut body = view().gap(px(look::GAP_8));
    if !results
        .iter()
        .any(|(table, _)| bulk_counts(step, &table.name).is_some())
        && let Some(text) = &step.sentence
    {
        body = body.child(prose(text.clone()));
    } else if let Some(note) = step.facts["shrink_note"].as_str() {
        body = body.child(prose(note.to_owned()));
    }
    // Several comparisons: the method once, then each comparison a row with
    // its numbers, the first open (Juanjose, 2026-12-16, pathways-plan P2).
    let several = results.len() > 1;
    if several && let Some(method) = method {
        body = body.child(line(
            format!("{method} · {} comparisons", results.len()),
            p.muted,
        ));
    }
    let atac_words =
        super::atac_steps::is_atac(&s.analysis).then(|| s.analysis.kind.region_words());
    for (index, (table, comparison)) in results.into_iter().enumerate() {
        let table_name = table.name.clone();
        let counts = bulk_counts(step, &table_name);
        if several {
            let (row, open) = comparison_row(
                s,
                GuidedStepId::Changed,
                &table_name,
                index == 0,
                comparison_label(&comparison),
                counts,
                atac_words.map_or(("higher", "lower"), |w| (w.up_title(), w.down_title())),
                index,
            );
            body = body.child(row);
            if !open {
                continue;
            }
        }
        // Nothing passed the cutoffs (Q1231): no heat map and no changed
        // regions' signal, the line saying why in their place.
        let none = counts.is_some_and(|c| c.total == 0);
        let comparison = format!("{} compared with {}", comparison.higher, comparison.lower);
        let subtitle = method.map_or_else(
            || comparison.clone(),
            |method| format!("{method} · {comparison}"),
        );
        let button = |plot: QuickPlot, label: &str, on: bool| {
            let (wb, name) = (s.wb.clone(), table_name.clone());
            small_button(label, Kind::Plain, on, move || {
                wb.guided_draw_result(plot, &name)
            })
        };
        let mut cells = vec![plot_cell(
            s,
            step,
            QuickPlot::Volcano,
            &table_name,
            button(QuickPlot::Volcano, "Volcano", !busy),
        )];
        let has_ma = table.mean.as_ref().and_then(Known::usable).is_some();
        if has_ma {
            cells.push(plot_cell(
                s,
                step,
                QuickPlot::Ma,
                &table_name,
                button(QuickPlot::Ma, "MA plot", !busy),
            ));
        }
        if !none {
            cells.push(plot_cell(
                s,
                step,
                QuickPlot::ResultsHeatmap,
                &table_name,
                button(QuickPlot::ResultsHeatmap, "Heatmap", !busy),
            ));
        }
        let atac = super::atac_steps::is_atac(&s.analysis);
        if atac && has_ma {
            // Regions: the MA plot first, to see whether most sit on zero.
            cells.swap(0, 1);
        }
        if atac && !none {
            // The signal at the most changed regions (genome-browser-plan,
            // section 6), or, for a step run before it, the way to draw it.
            let (wb, name) = (s.wb.clone(), table_name.clone());
            cells.push(plot_cell(
                s,
                step,
                QuickPlot::SignalTop,
                &table_name,
                small_button(
                    "Signal at the Most Changed Regions",
                    Kind::Plain,
                    !busy,
                    move || wb.guided_draw_signal_top(&name),
                )
                .test_id("atac-draw-signal-top"),
            ));
        }
        let open = {
            let (wb, name) = (s.wb.clone(), table_name.clone());
            table_button("All results", !busy, move || {
                wb.guided_view_table(name.clone())
            })
        };
        // The numbers, the figures and the tables, 16 points apart (Q1335).
        let mut visuals = view().gap(px(look::GAP_16)).min_w(px(0.0));
        // With several comparisons the numbers are on the row (P2).
        if let Some(mut counts) = counts.filter(|_| !several) {
            // Nothing changed (Q1231, as drawn): the third card is how many
            // were tested.
            let tested = super::bulk_tested(step, &table_name).filter(|_| none);
            let total = if let Some(tested) = tested {
                counts.total = tested;
                "Tested"
            } else {
                "In all"
            };
            visuals = visuals.child(if atac {
                super::atac_steps::region_tiles(
                    counts,
                    total,
                    &super::figure_options::project_colours(&s.analysis),
                    s.analysis.kind.region_words(),
                )
            } else {
                result_tiles_in(
                    counts,
                    total,
                    &super::figure_options::project_colours(&s.analysis),
                )
            });
        }
        visuals = visuals.child(plot_grid(cells));
        if none {
            visuals = visuals.child(
                line(super::nothing_changed_line(cutoffs, omnibus, atac), p.muted)
                    .test_id("changed-nothing-line"),
            );
        }
        let changed = {
            let (wb, name) = (s.wb.clone(), table_name.clone());
            table_button(
                if atac {
                    "Changed regions"
                } else {
                    "Changed genes"
                },
                !busy && !counts.is_some_and(|c| c.total == 0),
                move || wb.guided_draw_result(QuickPlot::TopGenes, &name),
            )
        };
        visuals = visuals.child(tables_line(vec![open, changed]));
        // The comparison's row says it when there are several.
        if !several {
            body = body.child(line(subtitle, p.muted));
        }
        body = body.child(visuals.pb(px(if several { look::GAP_8 } else { 0.0 })));
    }
    // The way into the Signal, for its first comparison (phase 2 of
    // `docs/design/done/genome-browser-plan.md`).
    if super::atac_steps::is_atac(&s.analysis) {
        // Nothing changed (Q1231): no list of the most changed.
        if s.analysis.changed_count() != Some(0) {
            body = body.child(super::atac_steps::most_changed(s));
        }
        body = body.child(saved_signal_figures(s, step));
    }
    body
}

/// The figures saved from the Signal with Save as Figure, kept with the
/// step (genome-browser-plan, section 6, Q944): each with Options… and
/// Remove, which is asked in its row and takes it out of the step and the
/// next report, its picture staying in `results/figures/`.
fn saved_signal_figures(s: &Shown, step: &GuidedStep) -> Option<View> {
    let views = super::signal_figures::saved_views(&s.analysis);
    if views.is_empty() {
        return None;
    }
    let removing = s.q.removing_figure.clone();
    let mut cells = Vec::new();
    for figure in views {
        let file = figure.file.clone();
        let mut cell = view()
            .gap(px(look::GAP_4))
            .child(thumbnail(&s.wb, step.id, &figure));
        if removing.as_deref() == Some(file.as_str()) {
            let (cancel, remove, escape) = (s.wb.clone(), s.wb.clone(), s.wb.clone());
            look::on_escape(move || escape.guided_ask_remove_view(None));
            let gone = file.clone();
            cell = cell.child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .gap(px(look::GAP_6))
                    .min_h(move || px(look::row()))
                    .child(
                        t("Remove it from the step and the report?".to_string())
                            .number_of_lines(1)
                            .text_overflow(nsh_core::EllipsizeMode::Tail)
                            .min_w(px(0.0)),
                    )
                    .child(
                        small_button("Cancel", Kind::Plain, true, move || {
                            cancel.guided_ask_remove_view(None)
                        })
                        .test_id(&format!("signal-figure-remove-cancel-{file}")),
                    )
                    .child(
                        red_button("Remove", true, move || remove.guided_remove_view(&gone))
                            .test_id(&format!("signal-figure-remove-{file}")),
                    ),
            );
        } else {
            let ask = s.wb.clone();
            let asked = file.clone();
            cell = cell.child(
                view()
                    .flex_row()
                    .justify_center()
                    .min_h(move || px(look::row()))
                    .child(
                        small_button("Remove", Kind::Plain, true, move || {
                            ask.guided_ask_remove_view(Some(asked.clone()))
                        })
                        .test_id(&format!("signal-figure-ask-remove-{file}")),
                    ),
            );
        }
        cells.push(cell);
    }
    Some(
        view()
            .gap(px(look::GAP_6))
            .test_id("atac-saved-signal-figures")
            .child(bold("Saved from the Signal"))
            .child(line(
                "Each goes into the report, the slides and the scripts with the step's other figures."
                    .to_string(),
                gp().muted,
            ))
            .child(plot_grid(cells)),
    )
}

impl Workbench {
    /// A result's button: its plot opens in the plot window once drawn
    /// (Juanjose, 2026-12-07, question 825); the top genes table opens in
    /// the data explorer.
    fn guided_draw_result(&self, plot: QuickPlot, table: &str) {
        let draw = || {
            if let Err(error) = self.quick_run_plot(plot, Some(table), "", None) {
                self.quick_fail(&error.to_string());
            }
        };
        if plot == QuickPlot::TopGenes {
            draw();
        } else {
            self.plot_window.after_press(self, draw);
        }
    }
}

fn pathway_results(s: &Shown, step: &GuidedStep, busy: bool) -> View {
    let q = &s.q;
    let mut body = view().gap(px(look::GAP_8));
    if !step.facts["comparisons"].is_array()
        && let Some(text) = &step.sentence
    {
        body = body.child(t(text.clone()).max_w(|| px(look::reading_measure())));
    }
    let runs: Vec<_> = enrich_runs(&step.requests).collect();
    // What the results were found with, once over them (pathways-plan,
    // fault 1: the choices shown could differ from the run's, unsaid).
    if let Some((_, settings)) = runs.first() {
        body = body.child(
            prose(crate::quick::pathways::found_with(settings)).test_id("pathways-found-with"),
        );
    }
    let several = runs.len() > 1;
    for (index, (from, settings)) in runs.into_iter().enumerate() {
        let label = settings
            .comparison
            .as_ref()
            .map_or_else(|| from.clone(), comparison_label);
        let counts = bulk_counts(step, &settings.object);
        let atac = settings.regions.is_some();
        let words = s.analysis.kind.region_words();
        let mut group = view().gap(px(look::GAP_12)).min_w(px(0.0)).items_start();
        if several {
            let (row, open) = comparison_row(
                s,
                GuidedStepId::Pathways,
                &settings.object,
                index == 0,
                label,
                counts,
                if atac {
                    (words.up_title(), words.down_title())
                } else {
                    ("higher", "lower")
                },
                index,
            );
            body = body.child(row);
            if !open {
                continue;
            }
        } else {
            group = group.child(bold(label));
            if let Some(counts) = counts {
                // "In all", as Find changed genes says it (it was "Term hits").
                group = group.child(if atac {
                    super::atac_steps::region_tiles(
                        counts,
                        "In all",
                        &super::figure_options::project_colours(&s.analysis),
                        words,
                    )
                } else {
                    result_tiles_in(
                        counts,
                        "In all",
                        &super::figure_options::project_colours(&s.analysis),
                    )
                });
            }
        }
        let mut tables = Vec::new();
        if counts.is_none_or(|n| n.total > 0) {
            let cells = crate::quick::pathways::result_plots(settings.choices.method)
                .iter()
                .map(|&plot| {
                    let (wb, run) = (s.wb.clone(), settings.clone());
                    let draw = small_button(
                        crate::quick::pathways::plot_button(plot),
                        Kind::Plain,
                        !busy,
                        move || {
                            wb.plot_window
                                .after_press(&wb, || wb.quick_draw_enrichment(plot, &run));
                        },
                    );
                    plot_cell(s, step, plot, &settings.object, draw)
                })
                .collect();
            group = group.child(plot_grid(cells));
        }
        for (side, name) in settings.tables.iter().enumerate() {
            let Some(table) = q
                .card
                .tables
                .iter()
                .find(|table| &table.name == name && step.outputs.contains(&table.file))
            else {
                continue;
            };
            let label = if settings.choices.method.is_gsea() {
                "Gene sets".to_owned()
            } else if side == 0 {
                if atac {
                    format!("{} terms", words.up_title())
                } else {
                    "Higher terms".to_owned()
                }
            } else if atac {
                format!("{} terms", words.down_title())
            } else {
                "Lower terms".to_owned()
            };
            let (wb, name, file) = (s.wb.clone(), table.name.clone(), table.file.clone());
            tables.push(table_button(&label, !busy, move || {
                wb.sc_open_result_table(name.clone(), file.clone())
            }));
        }
        if !tables.is_empty() {
            group = group.child(tables_line(tables));
        }
        body = body.child(group.pb(px(if several { look::GAP_8 } else { 0.0 })));
    }
    body
}

/// The report's files once written: Open it, and Show the HTML in Finder.
pub(crate) fn report_files(s: &Shown, step: &GuidedStep) -> Option<View> {
    if super::slides_report(&s.analysis) {
        return slides_report_files(s, step);
    }
    let recorded = |suffix: &str| {
        step.outputs
            .iter()
            .find(|file| file.ends_with(suffix))
            .cloned()
    };
    let file =
        s.q.report
            .as_ref()
            .map(|report| report.file.clone())
            .or_else(|| recorded(".qmd"))?;
    let open_wb = s.wb.clone();
    let open_file = file.clone();
    let mut r = row().child(t(format!("Wrote {file}."))).child(small_button(
        &format!("Open {file}"),
        Kind::Plain,
        true,
        move || open_wb.open_file(open_file.clone()),
    ));
    let html =
        s.q.report
            .as_ref()
            .and_then(|report| report.rendered.clone())
            .or_else(|| recorded(".html"));
    if let (Some(html), Some(project)) = (html, s.wb.project_path()) {
        let wb = s.wb.clone();
        let path = format!("{project}/{html}");
        r = r.child(small_button(
            "Show the HTML in Finder",
            Kind::Plain,
            true,
            move || crate::panes::files::reveal(&wb, path.clone()),
        ));
    }
    Some(r)
}

/// The Bulk Guides' report once written: the three files, each with its
/// button, and what wasn't made and why.
fn slides_report_files(s: &Shown, step: &GuidedStep) -> Option<View> {
    let p = gp();
    let recorded = |suffix: &str| {
        step.outputs
            .iter()
            .find(|file| file.ends_with(suffix))
            .cloned()
    };
    let report = s.q.report.as_ref();
    let file = report
        .map(|report| report.file.clone())
        .or_else(|| recorded(".qmd"))?;
    let html = report
        .and_then(|report| report.rendered.clone())
        .or_else(|| recorded(".html"));
    let slides = report
        .and_then(|report| report.slides.clone())
        .or_else(|| recorded(".pptx"));
    let scripts = step.outputs.iter().any(|file| file.starts_with("scripts/"));
    let project = s.wb.project_path()?;
    let mut made = vec![file.clone()];
    made.extend(html.clone());
    made.extend(slides.clone());
    let mut buttons = row();
    let open_wb = s.wb.clone();
    let open_file = file.clone();
    buttons = buttons.child(small_button(
        &format!("Open {file}"),
        Kind::Plain,
        true,
        move || open_wb.open_file(open_file.clone()),
    ));
    for (label, made) in [("Open the HTML", html), ("Open the Slides", slides)] {
        if let Some(made) = made {
            let wb = s.wb.clone();
            let path = format!("{project}/{made}");
            buttons = buttons.child(small_button(label, Kind::Plain, true, move || {
                crate::panes::files::open_external(&wb, path.clone())
            }));
        }
    }
    if scripts {
        let wb = s.wb.clone();
        let path = format!("{project}/scripts");
        buttons = buttons.child(small_button(
            "Show the Scripts in Finder",
            Kind::Plain,
            true,
            move || crate::panes::files::reveal(&wb, path.clone()),
        ));
    }
    let mut v = view()
        .gap(px(look::GAP_6))
        .child(t(format!("Wrote {}.", and_list(&made))))
        .child(buttons);
    if let Some(note) = report.and_then(|report| report.note.clone()) {
        v = v.child(prose(&note).text_color(p.muted));
    }
    Some(v)
}

/// "a, b and c".
fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The tools whose citations the peaks' methods card names: ATAC-seq's,
/// ChIP-seq's, or CUT&RUN's and CUT&Tag's.
pub(crate) fn peak_tools(analysis: &GuidedAnalysis) -> &'static [&'static str] {
    // CUT&RUN and CUT&Tag: nf-core/cutandrun's, Bowtie2 and SEACR.
    let cut = analysis.chip().is_some_and(|chip| chip.method.is_cut());
    // Input DNA: MACS2 found the peaks (Q1229).
    let macs2 = analysis
        .reads
        .as_ref()
        .and_then(|reads| reads.atac.as_ref())
        .and_then(|atac| sandhill_proto::CutCaller::of(&atac.assignments))
        == Some(sandhill_proto::CutCaller::Macs2);
    if cut && macs2 {
        &[
            "nf-core/cutandrun",
            "Nextflow",
            "Bowtie2",
            "MACS2",
            "the CUT&RUN suspect list",
            "featureCounts",
            "GENCODE",
            "ChIPseeker",
            "DESeq2",
            "monaLisa",
            "JASPAR",
            "clusterProfiler",
        ]
    } else if cut {
        &[
            "nf-core/cutandrun",
            "Nextflow",
            "Bowtie2",
            "SEACR",
            "the CUT&RUN suspect list",
            "featureCounts",
            "GENCODE",
            "ChIPseeker",
            "DESeq2",
            "monaLisa",
            "JASPAR",
            "clusterProfiler",
        ]
    } else if analysis.kind == GuidedKind::ChipCut {
        &[
            "nf-core/chipseq",
            "Nextflow",
            "BWA",
            "MACS3",
            "featureCounts",
            "phantompeakqualtools",
            "deepTools",
            "ENCODE",
            "GENCODE",
            "ChIPseeker",
            "DESeq2",
            "monaLisa",
            "JASPAR",
            "clusterProfiler",
        ]
    } else {
        &[
            "nf-core/atacseq",
            "Nextflow",
            "BWA",
            "MACS3",
            "featureCounts",
            "ENCODE",
            "GENCODE",
            "ChIPseeker",
            "DESeq2",
            "monaLisa",
            "JASPAR",
            "clusterProfiler",
        ]
    }
}

/// The report's Methods in Bulk RNA-seq, from a count table, the quick count
/// or the full pipeline, and in the peaks' Guides.
fn reads_methods(analysis: &GuidedAnalysis, step: &GuidedStep) -> Option<View> {
    let atac = analysis.kind.peaks();
    if !atac && analysis.kind != GuidedKind::BulkRnaseq {
        return None;
    }
    let methods = step.methods.as_ref()?;
    // ATAC-seq: the methods as the report writes them, the peaks first
    // and then each Guide step's packages (the drawings' Report card).
    // ChIP-seq: nf-core/chipseq's own tools, with phantompeakqualtools and
    // deepTools for Read quality's NSC, RSC and fingerprint.
    if atac {
        let citations: Vec<String> = peak_tools(analysis)
            .iter()
            .filter(|name| {
                !matches!(
                    **name,
                    "ChIPseeker" | "monaLisa" | "JASPAR" | "clusterProfiler" | "DESeq2"
                ) || methods.contains(**name)
            })
            .map(|name| (*name).to_owned())
            .collect();
        return Some(methods_card(methods, &citations));
    }
    // Bulk RNA-seq: what its References list for these Methods, the genes'
    // source too after the quick count, whose paragraph names it.
    let named = sandhill_daemon::quick::guided::cited(methods);
    let mut citations: Vec<String> = named.into_iter().map(Into::into).collect();
    let quick = methods
        .split("\n\n")
        .any(|paragraph| paragraph.starts_with("Counting the reads."));
    if quick
        && let Some(reference) = analysis
            .reads
            .as_ref()
            .and_then(|reads| reads.reference.as_ref())
    {
        use sandhill_proto::ReadsReferenceOrigin::*;
        citations.extend(match reference.origin {
            Gencode => Some("GENCODE".into()),
            Ensembl { .. } => Some("Ensembl".into()),
            Files { .. } => None,
        });
    }
    Some(methods_card(methods, &citations))
}

/// The report's methods in a card, with the citations they ask for.
fn methods_card(methods: &str, citations: &[String]) -> View {
    let p = gp();
    view()
        .max_w(|| px(look::reading_measure()))
        .gap(px(look::GAP_4))
        .px(px(look::GAP_12))
        .py(px(look::GAP_8))
        .rounded(px(look::RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .test_id("reads-report-methods")
        .child(bold("Methods, as the report writes them"))
        .child(line(methods.to_owned(), p.muted))
        .children((!citations.is_empty()).then(|| {
            line(
                format!("With the citations {} ask for.", listed(citations)),
                p.muted,
            )
        }))
}

// ---- What a step makes -----------------------------------------------------------

const TERM_TABLES: &[(&str, &str)] = &[
    (
        "Higher terms",
        "Read the terms found among genes with higher expression.",
    ),
    (
        "Lower terms",
        "Read the terms found among genes with lower expression.",
    ),
];

type Outputs = &'static [(&'static str, &'static str)];

/// What a step makes, listed before it runs (`guided/results.rs`
/// `preview`).
fn outputs(s: &Shown, id: GuidedStepId) -> (Outputs, Outputs) {
    use GuidedStepId as Step;
    let single_cell = s.single_cell();
    if sc::python::is_python(&s.analysis) {
        let makes = sc::python::Makes {
            automatic: s.sc.py.as_ref().is_none_or(|f| f.automatic),
            shares_only: sc::compare::design(&s.q).is_some_and(|d| d.shares_only().is_some()),
            gsea: s
                .sc
                .py_pathways
                .as_ref()
                .is_some_and(|f| f.method == sandhill_proto::ScEnrichMethod::Gsea),
        };
        return sc::python::outputs(id, makes);
    }
    match id {
        Step::Quality if single_cell => (
            &[
                (
                    "Cell quality metrics",
                    "See where the cutoffs fall for each sample.",
                ),
                (
                    "Quality check outcomes",
                    "See how many cells are kept or removed.",
                ),
            ],
            &[],
        ),
        Step::Quality => (
            &[
                (
                    "Library sizes",
                    "Compare the number of reads in each sample.",
                ),
                (
                    "Count distribution",
                    "Compare how counts are spread in each sample.",
                ),
                ("PCA", "See which samples look alike overall."),
                (
                    "Sample correlation",
                    "Check how closely each pair of samples agrees.",
                ),
            ],
            &[],
        ),
        Step::Changed => (
            &[
                (
                    "Volcano",
                    "See the size of each change and the evidence for it.",
                ),
                (
                    "MA plot",
                    "See how fold change varies with average expression.",
                ),
                (
                    "Heatmap",
                    "The 50 most changed genes each way across the samples.",
                ),
            ],
            &[
                (
                    "All results",
                    "Read the fold changes and adjusted p-values for every gene.",
                ),
                ("Changed genes", "See only the genes that pass the cutoffs."),
            ],
        ),
        Step::Clusters => (
            &[
                (
                    "PCA elbow plot",
                    "See how much variation each component explains.",
                ),
                ("UMAP by cluster", "See how the cells group by expression."),
            ],
            &[],
        ),
        Step::Markers => (
            &[(
                "Top cluster marker genes",
                "Compare the genes that stand out in each cluster.",
            )],
            &[("Marker genes", "Read the marker statistics by cluster.")],
        ),
        Step::Names => (
            &[(
                "UMAP by named cluster",
                "See the assigned cell types on the map.",
            )],
            &[(
                "Cluster names",
                "Read the names and cell counts for each cluster.",
            )],
        ),
        Step::Compare if sc::compare::design(&s.q).is_some_and(|d| d.shares_only().is_some()) => (
            &[(
                "Each sample's share of each cell type",
                "Compare cell type proportions by sample.",
            )],
            &[(
                "Comparison summary",
                "See which cell types can be compared.",
            )],
        ),
        Step::Compare => (
            &[
                (
                    "Genes higher and lower by cell type",
                    "See where each condition changes more genes.",
                ),
                (
                    "Sample PCA by cell type",
                    "Check how closely the samples group within each cell type.",
                ),
                (
                    "Each sample's share of each cell type",
                    "Compare cell type proportions by sample.",
                ),
                (
                    "Cell type share changes",
                    "See the estimated change in proportion where it can be tested.",
                ),
                (
                    "Volcano",
                    "Read the size and evidence of changes within each cell type.",
                ),
            ],
            &[
                ("Comparison summary", "See which cell types were compared."),
                (
                    "Changed genes",
                    "Read the genes passing the cutoffs for each comparison.",
                ),
                (
                    "Changes in cell type shares",
                    "Read estimated changes and adjusted p-values where available.",
                ),
            ],
        ),
        Step::Pathways if single_cell => {
            if s.sc
                .pathways
                .as_ref()
                .is_some_and(|f| f.method == sandhill_proto::ScEnrichMethod::Gsea)
            {
                (
                    &[(
                        "Gene set enrichment",
                        "See which gene sets lie toward either end of the ranking.",
                    )],
                    &[(
                        "Gene sets",
                        "Read enrichment scores and adjusted p-values by cell type.",
                    )],
                )
            } else {
                (
                    &[(
                        "Pathway enrichment",
                        "See which terms stand out in each comparison.",
                    )],
                    TERM_TABLES,
                )
            }
        }
        Step::Pathways if s.q.card.enrichment.method.is_gsea() => (
            &[
                (
                    "Volcano plot",
                    "See which gene sets are enriched and how strongly.",
                ),
                (
                    "Ridge plot",
                    "See the fold changes of the genes driving enrichment.",
                ),
                ("Bar plot", "Compare normalized enrichment scores."),
            ],
            &[(
                "Gene sets",
                "Read the enrichment scores and adjusted p-values.",
            )],
        ),
        Step::Pathways => (
            &[
                (
                    "Dot plot",
                    "Compare the share of changed genes in each term.",
                ),
                (
                    "Bar plot",
                    "See terms associated with genes higher and lower.",
                ),
            ],
            TERM_TABLES,
        ),
        Step::Report if super::slides_report(&s.analysis) => (
            &[],
            &[
                (
                    "Quarto report",
                    "Keep the analysis, figures and methods in one editable document.",
                ),
                (
                    "HTML report",
                    "Render a version you can open in a browser or share.",
                ),
                (
                    "Slides and scripts",
                    "PowerPoint slides of the figures with their methods, and the R script that draws each figure, for papers and grants.",
                ),
            ],
        ),
        Step::Report => (
            &[],
            &[
                (
                    "Quarto report",
                    "Keep the analysis, figures and methods in one editable document.",
                ),
                (
                    "HTML report",
                    "Render a version you can open in a browser or share.",
                ),
            ],
        ),
        Step::Samples
        | Step::Normalise
        | Step::Reads
        | Step::CountReads
        | Step::FindPeaks
        | Step::ReadQuality
        | Step::Images
        | Step::Channels
        | Step::ImageQuality
        | Step::FindCells
        | Step::CheckCells
        | Step::PositiveCells
        | Step::PositiveAreas
        | Step::CompareGroups
        | Step::NearbyGenes
        | Step::Motifs
        | Step::Design
        | Step::Plates
        | Step::Targets
        | Step::WellChecks
        | Step::ReferenceGenes
        | Step::Blots
        | Step::Lanes
        | Step::Bands
        | Step::Experiments => (&[], &[]),
    }
}

/// A plan's steps after Experiment design, before the reads come: Your
/// reads waits for them, and the others open once they are counted.
fn planned_waiting(s: &Shown, id: GuidedStepId) -> View {
    let p = gp();
    let single_cell = s.single_cell();
    let name = id.label_in(s.analysis.kind);
    let explained = match id {
        GuidedStepId::Reads => reads::words::READS_EXPLANATION,
        GuidedStepId::CountReads => {
            "Sandhill counts how many reads fall on each gene, on the device that holds the reads."
        }
        GuidedStepId::ReadQuality => reads::quality::PURPOSE,
        id => {
            slides_report_sentence(&s.analysis, id).unwrap_or_else(|| explanation(id, single_cell))
        }
    };
    let mut page = column()
        .child(
            text(name)
                .text_size(move || px(look::title()))
                .line_height(look::title_line())
                .font_weight(FontWeight::SEMIBOLD),
        )
        .child(prose(explained))
        .child(line(planned_footer(id), p.muted).max_w(|| px(look::reading_measure())));
    if id == GuidedStepId::Reads {
        page = page.child(
            line(
                "Your plan’s samples, groups and organism are ready for them in design/samples.csv. The reads can come to this device or another: Your reads asks where they are.",
                p.muted,
            )
            .max_w(|| px(look::reading_measure())),
        );
    }
    page
}

fn planned_footer(id: GuidedStepId) -> &'static str {
    match id {
        GuidedStepId::Reads => "Waiting for the reads from the sequencing facility.",
        GuidedStepId::CountReads => "Count the reads opens once the reads come.",
        _ => "This step opens once the reads are counted.",
    }
}

/// What a step makes, as one sentence after what it is for (Juanjose,
/// 2026-12-15, part 3 of `docs/design/find-changed-genes-plan.md`, in
/// every Guide that uses the step page, Q1340): "It makes three figures
/// (Volcano, MA plot and Heatmap) and two tables (All results and Changed
/// genes)." It was a list of every output with a line each.
pub(crate) fn preview(s: &Shown, id: GuidedStepId) -> Option<Text> {
    let (plots, tables) = if super::atac_steps::is_atac(&s.analysis) {
        super::atac_steps::outputs(s.analysis.kind, id).unwrap_or_else(|| outputs(s, id))
    } else {
        outputs(s, id)
    };
    makes_sentence(plots, tables, id == GuidedStepId::Report)
        .map(|said| prose(said).test_id("guide-makes"))
}

/// [`preview`]'s sentence from the outputs' names.
pub(crate) fn makes_sentence(plots: Outputs, tables: Outputs, files: bool) -> Option<String> {
    fn count(n: usize, one: &str, many: &str) -> String {
        let number = match n {
            1 => "one",
            2 => "two",
            3 => "three",
            4 => "four",
            5 => "five",
            6 => "six",
            _ => "",
        };
        let word = if n == 1 { one } else { many };
        if number.is_empty() {
            format!("{n} {word}")
        } else {
            format!("{number} {word}")
        }
    }
    let part = |rows: Outputs, one: &str, many: &str| {
        (!rows.is_empty()).then(|| {
            let names: Vec<String> = rows.iter().map(|(name, _)| (*name).to_string()).collect();
            format!("{} ({})", count(rows.len(), one, many), listed(&names))
        })
    };
    let parts: Vec<String> = [
        part(plots, "figure", "figures"),
        if files {
            part(tables, "file", "files")
        } else {
            part(tables, "table", "tables")
        },
    ]
    .into_iter()
    .flatten()
    .collect();
    (!parts.is_empty()).then(|| format!("It makes {}.", parts.join(" and ")))
}

// ---- The footer --------------------------------------------------------------

/// What a running footer shows beside the running mark (Juanjose,
/// 2026-12-07, Q925 C; still since 2026-12-13, Q1292–Q1294): its line,
/// the time so far from `since` (from 1 second), the step's "last time", Stop, and a counted phase's bar.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FooterRunning {
    pub since: Option<i64>,
    pub last_ms: Option<u64>,
    pub stop: bool,
    pub phase: Option<super::running::Phase>,
}

/// What the footer works out from the step: its line and what its buttons
/// may do.
struct FooterState {
    message: String,
    mark: &'static str,
    color: AdaptiveColor,
    /// Running, not a problem: the spinner, never the warning triangle,
    /// which stays for problems.
    running: Option<FooterRunning>,
    /// Stop asked in the row: its question.
    asking: Option<String>,
    ready_before: bool,
    ready: bool,
    skip: bool,
    ran: bool,
    run_blocked: bool,
    /// A Python step that can't run in the chosen Python, or whose run
    /// stopped for a package or OmicVerse's version.
    open_ready: bool,
}

/// The footer's line for the open step, as drawn (the check aid's `guide
/// state`).
pub fn footer_text(s: &Shown, step: &GuidedStep) -> String {
    footer_state(s, step).message
}

fn footer_state(s: &Shown, step: &GuidedStep) -> FooterState {
    let p = gp();
    let q = &s.q;
    let id = step.id;
    let single_cell = s.single_cell();
    let busy = s.busy();
    let analysis = &s.analysis;
    let python = sc::python::is_python(analysis);
    let ready_before =
        (!single_cell || id == GuidedStepId::Report || sc::ready_before(analysis, id))
            && !reads::waits_for_counts(analysis, id);
    let compare_problem = (single_cell && id == GuidedStepId::Compare && ready_before)
        .then(|| sc::compare::design(q).and_then(|d| d.description().err()))
        .flatten();
    let pathways_problem = if single_cell && id == GuidedStepId::Pathways && ready_before {
        if python {
            sc::python::pathways::problem(s)
        } else {
            sc::view::pathways_problem(s)
        }
    } else {
        None
    };
    let sample_problem = (id == GuidedStepId::Samples)
        .then(|| samples_problem(s))
        .flatten();
    let ran = finished(step.status) || bench_runs::numbers_ready(analysis, id);
    // Pathways passed over with fewer than 10 changed (Q1232).
    let passed_over = (id == GuidedStepId::Pathways && !ran)
        .then(|| analysis.pathways_skipped())
        .flatten();
    let skip =
        !ran && (compare_problem.is_some() || pathways_problem.is_some() || passed_over.is_some());
    let ready = ready_before
        && (skip
            || if id == GuidedStepId::Samples {
                sample_problem.is_none()
            } else {
                ran
            });
    let design_problem = (!single_cell && id == GuidedStepId::Changed)
        .then(|| counts_table(q).and_then(|table| s.wb.guided_design_problem(table)))
        .flatten();
    let filter_problem = (!single_cell && id == GuidedStepId::Changed)
        .then(|| counts_table(q).and_then(|table| s.wb.guided_filter_problem(table)))
        .flatten();
    let bulk_problem = if single_cell || analysis.kind == GuidedKind::SampleSize {
        None
    } else {
        match id {
            GuidedStepId::Changed | GuidedStepId::Quality if counts_table(q).is_none() => {
                Some("Reading the count table.")
            }
            GuidedStepId::Changed | GuidedStepId::Quality if groups_problem(q).is_some() => {
                groups_problem(q)
            }
            // The reason is on the page, above the designs (F6): once.
            GuidedStepId::Changed if design_problem.is_some() => Some(if q.de.own {
                "Your formula can’t run with these samples: see why above."
            } else {
                "The chosen design can’t run with these samples: choose one that can."
            }),
            GuidedStepId::Changed if filter_problem.is_some() => filter_problem,
            GuidedStepId::Changed
                if counts_table(q).is_some_and(|table| {
                    s.wb.guided_changed_request(table, &mut Vec::new())
                        .is_none()
                }) =>
            {
                Some(if q.de.own {
                    "Write a formula and choose what to compare."
                } else {
                    "Choose at least one comparison."
                })
            }
            id if super::atac_steps::is_atac(analysis)
                && super::atac_steps::problem(analysis, id).is_some() =>
            {
                super::atac_steps::problem(analysis, id)
            }
            GuidedStepId::Pathways => bulk_pathways_problem(s),
            _ => None,
        }
    };
    // Python: why the chosen Python can't run the step; a stopped run's
    // reason (the doublet fallback's first clause); the line the step
    // printed last.
    let doublets = s.sc.py.as_ref().is_none_or(|f| f.cutoffs.doublets);
    let blocked = python
        .then(|| sc::python::block(&q.python, id, doublets).map(|b| b.text()))
        .flatten();
    let stopped_for_python = python
        && q.error.is_some()
        && q.problem.as_ref().is_some_and(|problem| {
            !problem.missing_packages.is_empty() || problem.python_compatibility.is_some()
        });
    let error = q.error.clone().map(|error| {
        // Find changed genes says why on the page, once (part 3).
        if id == GuidedStepId::Changed && !single_cell && from_r(&error) {
            return "Find changed genes stopped.".to_string();
        }
        let fallback = python
            && q.problem
                .as_ref()
                .is_some_and(|problem| problem.doublet_fallback.is_some());
        sc::python::footer_reason(&error, fallback)
    });
    let busy_line = if python {
        q.progress.clone().or_else(|| q.busy.clone())
    } else {
        q.busy.clone()
    };
    let busy_line = busy_line.or_else(|| q.sheet.reading().then(|| SHEET_READING.into()));
    let stopped = q
        .stopped
        .filter(|stopped| stopped.shows_on(id))
        .map(|stopped| stopped.footer());
    // What is wrong first; then what runs, which is no problem (the
    // spinner, not the triangle); then why the step can't run yet; last,
    // waiting for R or Python, also running.
    let early = stopped
        .or(error)
        .or_else(|| s.links.status_error.clone())
        .or_else(|| s.links.status.missing.first().map(|input| input.message()));
    let late = blocked
        .clone()
        .or_else(|| {
            (id == GuidedStepId::Samples && !single_cell && reads::waits_for_counts(analysis, id))
                .then(|| reads::words::SAMPLES_WAITING.into())
        })
        .or_else(|| (!ready_before).then(|| "Finish the earlier steps first.".into()))
        .or(sample_problem)
        .or_else(|| compare_problem.map(str::to_string))
        .or_else(|| pathways_problem.or(bulk_problem).map(str::to_string))
        .or_else(|| {
            if !ready && step.status != GuidedStatus::OutOfDate {
                step.checks
                    .iter()
                    .find(|check| check.outcome == GuidedOutcome::Fail)
                    .map(|check| check.text.clone())
            } else {
                None
            }
        });
    let waiting = (busy && q.loaded_in.is_none()).then(|| {
        if python {
            sc::python::WAITING.into()
        } else {
            "Waiting for R.".into()
        }
    });
    let stopping = q.stop == super::running::Stop::Stopping;
    let busy_line = if stopping {
        Some("Stopping…".to_string())
    } else {
        busy_line
    };
    // A step stopped with Stop says so before why it can't run yet; one
    // that was done before stays so, and its page says it (Q1807).
    let stays = ready && !bench_runs::is_bench(analysis);
    let halted = q.halted.filter(|halted| halted.shows_on(id) && !stays);
    let (problem, running_line) = match (early, busy_line) {
        (Some(problem), _) => (Some(problem), None),
        (None, Some(line)) => (None, Some(line)),
        (None, None) if halted.is_some() => (None, None),
        (None, None) => match late {
            Some(problem) => (Some(problem), None),
            // R or Python isn't set up: nothing is starting, so waiting
            // is a problem, with the triangle, not a spinner.
            None if q.not_ready => (waiting, None),
            None => (None, waiting),
        },
    };
    let work = q.work.as_ref();
    let running = running_line.as_ref().map(|_| FooterRunning {
        since: (!stopping).then(|| work.map(|w| w.started_ms)).flatten(),
        last_ms: work
            .filter(|w| w.kind.is_step())
            .and_then(|w| w.step)
            .and_then(|step_id| super::step(analysis, step_id))
            .and_then(|s| s.last_run_ms)
            .filter(|_| !stopping),
        stop: !stopping && work.is_some_and(super::running::Work::stoppable),
        phase: q.phase.clone().filter(|_| !stopping),
    });
    let asking = (q.stop == super::running::Stop::Asked)
        .then(|| work.filter(|w| w.stoppable()))
        .flatten()
        .map(super::running::Work::stop_question);
    let halted = halted.filter(|_| running.is_none());
    let (message, mark, color) = if let Some(problem) = &problem {
        (problem.clone(), "warning", p.warn)
    } else if let Some(line) = running_line {
        (line, "spinner", p.running)
    } else if let Some(halted) = halted {
        (halted.footer(), "refresh", p.muted)
    } else if id == GuidedStepId::Report {
        if ready {
            ("Report written".into(), "step.done", p.ok)
        } else if step.status == GuidedStatus::OutOfDate {
            (super::REPORT_AGAIN.into(), "refresh", p.muted)
        } else {
            ("Write the report to finish.".into(), "circle", p.muted)
        }
    } else if let Some(skipped) = passed_over.filter(|_| ready) {
        (format!("{skipped}."), "circle", p.muted)
    } else if ready
        && id == GuidedStepId::Changed
        && let Some(line) = super::nothing_changed_footer(analysis)
    {
        (line.into(), "step.done", p.ok)
    } else if ready && !unused_choices(s, step).is_empty() {
        // Choices changed after the run: the results shown are the last
        // run's (pathways-plan, fault 1; the same on Find changed genes).
        (
            "Your changes apply when it runs again.".into(),
            "step.done",
            p.ok,
        )
    } else if ready && let Some(back) = q.back.as_ref().filter(|back| back.step == id) {
        let line = back.finished();
        // Under the step's warnings no green mark, here either (Q1335).
        match warnings_footer(step) {
            Some(_) => (line, "warning", p.warn),
            None => (line, "step.done", p.ok),
        }
    } else if ready && let Some(line) = warnings_footer(step) {
        // The step's warnings, not a green "Ready to continue" under them
        // (Juanjose, 2026-12-14, Q1335).
        (line, "warning", p.warn)
    } else if ready {
        ("Ready to continue".into(), "step.done", p.ok)
    } else if step.status == GuidedStatus::OutOfDate {
        (
            "Run this step again to continue.".into(),
            "refresh",
            p.muted,
        )
    } else {
        ("Run this step to continue.".into(), "circle", p.muted)
    };
    FooterState {
        message,
        mark,
        color,
        running,
        asking,
        ready_before,
        ready,
        skip,
        ran,
        run_blocked: busy
            || !ready_before
            || compare_problem.is_some()
            || pathways_problem.is_some()
            || bulk_problem.is_some()
            || blocked.is_some()
            || stopped_for_python,
        open_ready: blocked.is_some()
            || stopped_for_python
            || bench_runs::is_bench(analysis) && q.not_ready,
    }
}

/// What the page says of a step that was stopped with Stop, which is no
/// error: on a finished one, that its results are from before that (Q1807).
pub(crate) fn after_stop(s: &Shown, step: &GuidedStep) -> Option<View> {
    let halted = s.q.halted.filter(|halted| halted.shows_on(step.id));
    if s.q.stopped.is_some_and(|stopped| stopped.shows_on(step.id)) {
        return None;
    }
    let said = if finished(step.status) {
        super::stopped::results_before(step, &unused_choices(s, step))?
    } else {
        halted?.page(step.status == GuidedStatus::OutOfDate)
    };
    let said = line(said, gp().muted).max_w(|| px(look::reading_measure()));
    Some(view().child(said).test_id("after-stop"))
}

/// The choices of a finished step that differ from those its results were
/// made with (Juanjose, 2026-12-16, pathways-plan), as its page names them:
/// Pathways' method, gene sets and the cutoffs the method takes; Find
/// changed genes' method, design, batch handling and comparisons. Its
/// cutoffs apply at once (Q1368), so they never wait for a run. Another
/// choice in a single-cell step puts it out of date at once: only Stop makes
/// one done again that has unused choices (Q1812).
pub(crate) fn unused_choices(s: &Shown, step: &GuidedStep) -> Vec<&'static str> {
    use crate::quick::pathways::{simplify_applies, sizes_apply};
    use sandhill_proto::QuickEnrichMethod;
    let named = |choices: &[(bool, &'static str)]| {
        let differs = choices.iter().filter(|(differs, _)| *differs);
        differs.map(|(_, name)| *name).collect()
    };
    if s.analysis.kind == GuidedKind::SingleCell {
        let stopped = sandhill_daemon::quick::step_result::stopped_since(step);
        return stopped.map_or_else(Vec::new, |_| sc::unused_choices(&s.sc, &s.analysis, step));
    }
    match step.id {
        GuidedStepId::Pathways if sandhill_daemon::quick::step_kept::bulk(s.analysis.kind) => {
            let Some((_, ran)) = enrich_runs(&step.requests).next() else {
                return Vec::new();
            };
            let (now, was) = (&s.q.card.enrichment, &ran.choices);
            let regions = ran.regions.is_some();
            // ATAC-seq runs clusterProfiler when GSEA is chosen.
            let method = |c: &sandhill_proto::QuickEnrichChoices| {
                if regions && c.method.is_gsea() {
                    QuickEnrichMethod::ClusterProfiler
                } else {
                    c.method
                }
            };
            // A GMT file outside the project is recorded by its copy in data/.
            let file = |c: &sandhill_proto::QuickEnrichChoices| {
                c.gmt
                    .as_deref()
                    .map(crate::panes::files::names::base_name)
                    .map(str::to_string)
            };
            named(&[
                (method(now) != method(was), "Method"),
                (now.sets != was.sets || file(now) != file(was), "Gene sets"),
                (
                    now.term_padj != was.term_padj
                        || (sizes_apply(now)
                            && (now.min_size, now.max_size) != (was.min_size, was.max_size)),
                    "Cutoffs",
                ),
                (
                    simplify_applies(now) && now.simplify != was.simplify,
                    "Merge similar GO terms",
                ),
                (
                    regions && now.promoters_only != was.promoters_only,
                    if s.analysis.kind == GuidedKind::ChipCut {
                        "Peaks"
                    } else {
                        "Regions"
                    },
                ),
            ])
        }
        GuidedStepId::Changed => {
            let ran = step.requests.iter().find_map(|r| match r {
                QuickRequest::Differential { settings, .. } => Some(settings),
                _ => None,
            });
            let next = counts_table(&s.q)
                .and_then(|table| s.wb.guided_changed_request(table, &mut Vec::new()));
            let (Some(ran), Some(QuickRequest::Differential { settings: next, .. })) =
                (ran, next.as_ref())
            else {
                return Vec::new();
            };
            let pairs = |d: &sandhill_proto::QuickDeSettings| {
                d.outputs
                    .iter()
                    .map(|o| o.comparison.clone())
                    .collect::<Vec<_>>()
            };
            named(&[
                (ran.method != next.method, "Method"),
                (
                    ran.design != next.design || ran.reduced != next.reduced,
                    "Design",
                ),
                (ran.batch != next.batch, "Batch handling"),
                (pairs(ran) != pairs(next), "Comparisons to test"),
                (ran.shrink != next.shrink, "Shrink fold changes"),
                (
                    ran.low_expression != next.low_expression,
                    "Low-expression filter",
                ),
                (
                    ran.normalise.is_some() && ran.normalise != next.normalise,
                    super::atac_steps::NORMALISE_BY,
                ),
                (
                    ran.quality_weights != next.quality_weights,
                    "Sample quality weights",
                ),
            ])
        }
        _ => Vec::new(),
    }
}

/// A finished step's footer line when it has warnings: "1 warning · you
/// can still continue" (Q1335). A failed check keeps its own way.
pub(crate) fn warnings_footer(step: &GuidedStep) -> Option<String> {
    let n = step
        .checks
        .iter()
        .filter(|c| c.outcome == GuidedOutcome::Warning)
        .count();
    (n > 0 && finished(step.status)).then(|| {
        format!(
            "{n} {} · you can still continue",
            if n == 1 { "warning" } else { "warnings" }
        )
    })
}

/// The footer's bar, under the open step.
fn footer_frame() -> View {
    let p = gp();
    view()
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
}

/// A counted phase's bar in the running footer: as wide as the drawings'
/// (`docs/design/ui/running-indicator/bars-c`).
pub const GUIDE_PHASE_BAR: f32 = 160.0;

/// The footer while the Guide works (Juanjose, 2026-12-07, Q925 C and
/// Q927; still since 2026-12-13, Q1292–Q1294): the running mark, its line
/// ("Finding changed genes…", or a counted phase's name, its bar and "9 of
/// 14"), " · 1m 12s so far" from 1 second, " · last time 1m 52s" in grey for a step that ran before, and
/// Stop for a step's run. Nothing else is offered meanwhile.
fn running_footer(wb: &Workbench, line: String, running: FooterRunning) -> View {
    let p = gp();
    let since = running.since;
    let time = look::motion::time_since(move || since, |t| format!(" · {t} so far"))
        .test_id("guided-footer-time");
    let last = running.last_ms.map(|ms| {
        line_text(format!(
            " · last time {}",
            crate::units::duration(ms as i64)
        ))
        .text_color(p.muted)
        .tabular_nums()
        .flex_shrink_0()
        .test_id("guided-footer-last")
    });
    let words = match &running.phase {
        Some(phase) => view()
            .flex_row()
            .items_center()
            .min_w(px(0.0))
            .gap(px(look::GAP_8))
            .child(
                t(phase.name.clone())
                    .number_of_lines(1)
                    .text_overflow(nsh_core::EllipsizeMode::Tail)
                    .min_w(px(0.0))
                    .test_id("guided-footer-message"),
            )
            .child(
                view()
                    .w(px(GUIDE_PHASE_BAR))
                    .flex_shrink_0()
                    .child(look::progress_bar_at(
                        &format!("guide-phase:{}", phase.name),
                        phase.done,
                        phase.total,
                    )),
            )
            .child(
                view()
                    .flex_row()
                    .flex_shrink_0()
                    .child(
                        line_text(phase.count())
                            .tabular_nums()
                            .test_id("guided-footer-count"),
                    )
                    .child(time),
            ),
        None => view()
            .flex_row()
            .items_center()
            .min_w(px(0.0))
            .child(
                t(line)
                    .number_of_lines(1)
                    .text_overflow(nsh_core::EllipsizeMode::Tail)
                    .flex_shrink(1.0)
                    .min_w(px(0.0))
                    .test_id("guided-footer-message"),
            )
            .child(time)
            .children(last),
    };
    let mut bar = footer_frame()
        .child(look::motion::spinner(look::icon_small))
        .child(view().flex_1().min_w(px(0.0)).child(words));
    if running.stop {
        let wb = wb.clone();
        bar = bar.child(
            stop_button("Stop", true, move || wb.guided_stop_ask(true)).test_id("guided-stop"),
        );
    }
    bar
}

/// Stop asked in the footer's row: "Stop finding changed genes? It will
/// need to run again.", Cancel, then the red Stop (Escape is Cancel).
fn stop_row(wb: &Workbench, question: String) -> View {
    let p = gp();
    let cancel = wb.clone();
    look::on_escape(move || cancel.guided_stop_ask(false));
    let (cancel, stop) = (wb.clone(), wb.clone());
    footer_frame()
        .child(view().child(icon("warning", look::icon_small, p.warn)))
        .child(
            t(question)
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .flex_1()
                .min_w(px(0.0))
                .test_id("guided-footer-message"),
        )
        .child(
            small_button("Cancel", Kind::Plain, true, move || {
                cancel.guided_stop_ask(false)
            })
            .test_id("guided-stop-cancel"),
        )
        .child(red_button("Stop", true, move || stop.guided_stop()).test_id("guided-stop-confirm"))
}

/// One line of the footer's words, in its text.
fn line_text(s: String) -> Text {
    t(s).number_of_lines(1)
}

/// The open step's footer, as drawn (the running tests draw it alone).
#[cfg(test)]
pub(crate) fn footer_view(s: &Shown, step: &GuidedStep) -> View {
    footer(s, step)
}

fn footer(s: &Shown, step: &GuidedStep) -> View {
    if images::is_images(&s.analysis)
        && let Some(footer) = images::guide::footer(s, step)
    {
        return footer;
    }
    if super::qpcr::is_qpcr(&s.analysis)
        && let Some(footer) = super::qpcr::guide::footer(s, step)
    {
        return footer;
    }
    if super::blots::is_blots(&s.analysis)
        && let Some(footer) = super::blots::guide::footer(s, step)
    {
        return footer;
    }
    if step.id == GuidedStepId::Design {
        return super::design::view::footer(s, step);
    }
    if s.analysis.waits_for_reads() {
        if step.id == GuidedStepId::Reads {
            return super::design::view::reads_footer(s);
        }
        return reads::view::footer_bar(None, planned_footer(step.id).into(), Vec::new());
    }
    match step.id {
        GuidedStepId::Reads if s.analysis.kind.peaks() => {
            return atac_inputs(s, true);
        }
        GuidedStepId::FindPeaks => return atac_peaks(s, true),
        GuidedStepId::ReadQuality if s.analysis.kind.peaks() => {
            return atac_quality(s, true);
        }
        GuidedStepId::Reads => return reads_page_footer(s),
        GuidedStepId::CountReads if reads::made_from(&s.analysis).is_some() => {
            return made_count_footer(s);
        }
        GuidedStepId::CountReads => return count_page_footer(s, step),
        GuidedStepId::Experiments => return experiments_footer(s),
        GuidedStepId::ReadQuality if reads::is_reads(&s.analysis) => {
            return quality_page_footer(s);
        }
        _ => {}
    }
    let p = gp();
    let id = step.id;
    let single_cell = s.single_cell();
    let blots = super::blots::is_blots(&s.analysis);
    let busy = s.busy();
    let FooterState {
        message,
        mark,
        color,
        running,
        asking,
        ready_before,
        ready,
        skip,
        ran,
        run_blocked,
        open_ready,
    } = footer_state(s, step);
    // Stop asked in the row, as on the reads and images pages: Cancel,
    // then the red Stop; Escape is Cancel.
    if let Some(question) = asking {
        return stop_row(&s.wb, question);
    }
    if let Some(running) = running {
        return running_footer(&s.wb, message, running);
    }
    let mark: View = if mark == "circle" {
        view()
            .size(move || px(look::icon_small()))
            .rounded_full()
            .border_1()
            .border_color(p.faint)
    } else {
        view().child(icon(mark, look::icon_small, color))
    };
    // RT-qPCR's and Western blot's pages show R's message only here: a long
    // one is whole under the pointer.
    let whole = (s.q.error.is_some()
        && matches!(
            s.analysis.kind,
            GuidedKind::Rtqpcr | GuidedKind::WesternBlot
        ))
    .then(|| message.clone());
    let said = t(message)
        .number_of_lines(1)
        .text_overflow(nsh_core::EllipsizeMode::Tail)
        .flex_1()
        .min_w(px(0.0))
        .test_id("guided-footer-message");
    let mut bar = footer_frame().child(mark);
    bar = match whole {
        Some(whole) => bar.child(
            row()
                .flex_1()
                .min_w(px(0.0))
                .tooltip(crate::panes::git::tip_lines(whole))
                .child(said),
        ),
        None => bar.child(said),
    };
    if s.analysis.kind == GuidedKind::SampleSize {
        if open_ready || s.q.not_ready {
            let host = sandhill_link::LOCAL.to_string();
            return bar.child(small_button(
                "Open R and Python",
                Kind::Plain,
                true,
                move || crate::welcome::show_page_on(crate::welcome::Page::Ready, &host),
            ));
        }
        return bar.child(sample_size::run(s, step, run_blocked));
    }
    if ready_before && let Some(change) = change_button(s, step, busy) {
        bar = bar.child(change);
    }
    // The Bulk Guides' one button makes all three (question 807).
    if id == GuidedStepId::Report && !super::slides_report(&s.analysis) {
        let wb = s.wb.clone();
        bar = bar.child(
            small_button("Make the HTML", Kind::Plain, !busy, move || {
                wb.guided_report(true)
            })
            .test_id("guided-report-render"),
        );
    }
    // The way to R and Python, before Run, as drawn.
    if open_ready {
        // The project's device's R and Python.
        let host = s.wb.host.clone();
        bar = bar.child(
            small_button("Open R and Python", Kind::Plain, true, move || {
                crate::welcome::show_page_on(crate::welcome::Page::Ready, &host)
            })
            .test_id("guided-open-ready"),
        );
    }
    if let Some(run) = run_button(s, step, run_blocked) {
        bar = bar.child(run);
    }
    if id != GuidedStepId::Report && (id == GuidedStepId::Samples || ran || skip) {
        let wb = s.wb.clone();
        // Going on with numbers that are there needs no R.
        let busy = if bench_runs::numbers_ready(&s.analysis, id) {
            s.q.busy.is_some()
        } else {
            busy
        };
        let on =
            !(busy || !ready || (id == GuidedStepId::Samples && s.links.status_error.is_some()));
        bar = bar.child(
            small_button(
                if skip { "Skip to Report" } else { "Continue" },
                Kind::Primary,
                on,
                move || match id {
                    GuidedStepId::Samples if single_cell => wb.sc_continue_samples(),
                    GuidedStepId::Samples => wb.guided_continue_samples(),
                    GuidedStepId::Compare if skip => wb.guided_open(GuidedStepId::Report),
                    // RT-qPCR's and a Western blot's go on to run Compare
                    // groups.
                    GuidedStepId::ReferenceGenes => wb.qpcr_continue_references(),
                    GuidedStepId::Normalise if blots => wb.blots_normalise(None, None, None, true),
                    _ => wb.guided_open_next(id),
                },
            )
            .test_id("guided-continue"),
        );
    }
    bar
}

/// The samples and their groups under `head`: Your samples' table, with
/// its menus, Levels…, Keep and the cards beside it
/// (`quick::samples::view`).
pub fn samples_table(s: &Shown, head: View) -> View {
    let rows: Vec<_> = sample_names(&s.q)
        .unwrap_or_default()
        .into_iter()
        .map(|name| (name, None))
        .collect();
    // The count table is read first ("Reading the count table.").
    let Some(counts) = super::counts_table(&s.q) else {
        return head;
    };
    crate::quick::samples::view::your_samples(
        &s.wb,
        &s.q,
        head,
        &rows,
        Some(counts),
        false,
        s.busy(),
        s.step_width(),
    )
}

/// What stops the first step (`guided_samples_problem`): files being
/// looked for or missing, R, a sheet still reading, or a failed check.
fn samples_problem(s: &Shown) -> Option<String> {
    let q = &s.q;
    let python = sc::python::is_python(&s.analysis);
    if s.links.locating.is_some() {
        return Some("Looking for the input files...".into());
    }
    if s.links.has_missing() {
        return Some("Find the missing input files first.".into());
    }
    if q.not_ready {
        return Some(if python {
            q.python
                .unusable
                .as_ref()
                .map_or_else(|| sc::python::NO_PYTHON.into(), sc::python::Block::text)
        } else {
            "Set up R first.".into()
        });
    }
    if let Some(busy) = &q.busy {
        return Some(if python {
            q.progress.clone().unwrap_or_else(|| busy.clone())
        } else {
            busy.clone()
        });
    }
    if python && let Some(blocked) = sc::python::block(&q.python, GuidedStepId::Samples, true) {
        return Some(blocked.text());
    }
    if q.sheet.reading() {
        return Some(SHEET_READING.into());
    }
    if q.loaded_in.is_none() {
        return Some(if python {
            sc::python::WAITING.into()
        } else {
            "Waiting for R...".into()
        });
    }
    let checks = if s.single_cell() {
        s.wb.sc_sample_checks()
    } else {
        s.wb.guided_sample_checks()
    };
    if checks.is_empty() {
        return Some(if s.single_cell() {
            "Read the Cell Ranger samples first.".into()
        } else {
            "Waiting for the count table...".into()
        });
    }
    checks
        .into_iter()
        .find(|check| check.outcome == GuidedOutcome::Fail)
        .map(|check| check.text)
}

fn bulk_pathways_problem(s: &Shown) -> Option<&'static str> {
    let results = results_of(&s.q);
    if results.is_empty() {
        Some("Find changed genes first.")
    } else {
        results
            .iter()
            .find_map(|(table, _)| s.wb.guided_enrich_request(table, &[]).err())
    }
}

fn run_button(s: &Shown, step: &GuidedStep, blocked: bool) -> Option<View> {
    use GuidedStepId as Step;
    let q = &s.q;
    let single_cell = s.single_cell();
    let form = s.sc.form.as_ref();
    let py = s.sc.py.as_ref();
    let python = sc::python::is_python(&s.analysis);
    // Your samples has no Run: when the Guide's kernel stopped while it
    // read them, Read Again starts it and reads them (`stopped`).
    if step.id == Step::Samples
        && q.stopped
            .is_some_and(|stopped| stopped.shows_on(Step::Samples))
    {
        let wb = s.wb.clone();
        return Some(
            small_button("Read Again", Kind::Primary, !blocked, move || wb.sc_read())
                .test_id("guided-run"),
        );
    }
    if bench_runs::draws(&s.analysis, step.id) {
        return bench_runs::run_again(s, step);
    }
    type Run = fn(&Workbench);
    let (label, run, invalid): (&str, Run, bool) = match step.id {
        Step::Design
        | Step::Reads
        | Step::CountReads
        | Step::FindPeaks
        | Step::ReadQuality
        | Step::Images
        | Step::Channels
        | Step::ImageQuality
        | Step::FindCells
        | Step::CheckCells
        | Step::PositiveCells
        | Step::PositiveAreas
        | Step::CompareGroups
        | Step::Plates
        | Step::Targets
        | Step::WellChecks
        | Step::ReferenceGenes
        | Step::Blots
        | Step::Lanes
        | Step::Bands
        | Step::Experiments => return None,
        Step::NearbyGenes => ("Find Nearby Genes", Workbench::guided_run_nearby, false),
        Step::Motifs => ("Find Motifs", Workbench::guided_run_motifs, false),
        // Python's runs: Run is off while Change… is open or a choice
        // doesn't read.
        Step::Quality if python => (
            "Run the Quality Check",
            Workbench::py_run_quality,
            py.is_none_or(|f| f.cutoff_fields.is_some()),
        ),
        Step::Normalise if python => (
            "Normalise Cells",
            Workbench::py_run_normalise,
            py.is_none_or(|f| f.normalisation().is_none()),
        ),
        Step::Clusters if python => (
            "Find Clusters",
            Workbench::py_run_clusters,
            py.is_none_or(|f| f.clustering().is_none()),
        ),
        Step::Markers if python => ("Find Marker Genes", Workbench::py_run_markers, py.is_none()),
        Step::Names if python => ("Save Names", Workbench::py_run_names, s.sc.names.is_empty()),
        Step::Compare if python => (
            if sc::compare::design(q).is_some_and(|d| d.shares_only().is_some()) {
                "Show Cell Shares"
            } else {
                "Compare Conditions"
            },
            Workbench::py_run_compare,
            s.sc.compare.as_ref().is_none_or(|f| f.editor.is_some()),
        ),
        Step::Pathways if python => (
            "Find Pathways",
            Workbench::py_pathways_go,
            s.sc.py_pathways.is_none(),
        ),
        Step::Report if python => ("Write the Report", |wb| wb.guided_report(false), false),
        _ if python => return None,
        Step::Samples | Step::Normalise => return None,
        Step::Quality if single_cell => (
            "Run the Quality Check",
            Workbench::sc_run_quality,
            form.is_none_or(|f| f.cutoff_fields.is_some()),
        ),
        Step::Quality => (
            "Run the Quality Check",
            Workbench::guided_run_quality,
            false,
        ),
        Step::Changed => (
            "Find Changed Genes",
            Workbench::guided_run_changed,
            q.open == Some(Item::Cutoffs),
        ),
        Step::Pathways if single_cell => (
            "Find Enriched Pathways",
            Workbench::sc_run_pathways,
            s.sc.pathways.is_none(),
        ),
        Step::Pathways => (
            "Find Enriched Pathways",
            Workbench::guided_run_pathways,
            false,
        ),
        Step::Clusters => (
            "Find Clusters",
            Workbench::sc_run_clusters,
            form.is_none_or(|f| f.cluster_settings().is_none()),
        ),
        Step::Markers => (
            "Find Marker Genes",
            Workbench::sc_run_markers,
            form.is_none(),
        ),
        Step::Names => ("Save Names", Workbench::sc_run_names, s.sc.names.is_empty()),
        Step::Compare => (
            if sc::compare::design(q).is_some_and(|d| d.shares_only().is_some()) {
                "Show Cell Shares"
            } else {
                "Compare Conditions"
            },
            Workbench::sc_run_compare,
            s.sc.compare.as_ref().is_none_or(|f| f.editor.is_some()),
        ),
        Step::Report => ("Write the Report", |wb| wb.guided_report(false), false),
    };
    let ran = finished(step.status);
    // Python's Pathways downloads the chosen library first, said on Run.
    let download =
        python && step.id == Step::Pathways && sc::python::pathways::needs_download(&s.sc);
    let ever_ran = ran || step.status == GuidedStatus::OutOfDate;
    let label = super::atac_steps::is_atac(&s.analysis)
        .then(|| super::atac_steps::run_label(step.id, ever_ran))
        .flatten()
        .filter(|_| !ever_ran || step.id == Step::Motifs && !ran)
        .unwrap_or(label);
    let label = if download {
        "Download and Find Pathways"
    } else if ran || step.status == GuidedStatus::OutOfDate {
        if step.id == Step::Report {
            "Write Again"
        } else {
            "Run Again"
        }
    } else {
        label
    };
    let ran = ran && !download;
    let wb = s.wb.clone();
    Some(
        small_button(
            label,
            if ran { Kind::Plain } else { Kind::Primary },
            !(blocked || invalid),
            move || run(&wb),
        )
        .test_id("guided-run"),
    )
}

fn change_button(s: &Shown, step: &GuidedStep, busy: bool) -> Option<View> {
    let q = &s.q;
    let id = step.id;
    let single_cell = s.single_cell();
    let python = sc::python::is_python(&s.analysis);
    if matches!(id, GuidedStepId::Clusters | GuidedStepId::Names) && !finished(step.status)
        // Pathways' choices show before a run (pathways-plan P1, option C).
        || id == GuidedStepId::Pathways && !single_cell && !finished(step.status)
        || id == GuidedStepId::Pathways
            && single_cell
            && if python {
                sc::python::pathways::source(&s.analysis, &q.card).is_err()
            } else {
                sc::pathways::source(&s.analysis, &q.card).is_err()
            }
    {
        return None;
    }
    if bench_runs::draws(&s.analysis, id) {
        return bench_runs::change(s, id);
    }
    let toggled = q.guide_choices == Some(id);
    let wb = s.wb.clone();
    let b = |label: &str, act: Box<dyn Fn()>| {
        small_button(label, Kind::Plain, !busy, act).test_id("guided-change")
    };
    if python && id != GuidedStepId::Samples {
        return Some(match id {
            GuidedStepId::Quality => {
                let opened = s.sc.py.as_ref()?.cutoff_fields.is_some();
                b(
                    if opened { "Hide Choices" } else { "Change..." },
                    Box::new(move || {
                        if opened {
                            wb.py_close_cutoffs(false);
                        } else {
                            wb.py_open_cutoffs();
                        }
                    }),
                )
            }
            // Before a run their choices show; after it, Change… shows them.
            // Change… opens the three numbers; Hide Choices closes them.
            GuidedStepId::Compare
                if sc::compare::design(q)
                    .is_some_and(|d| d.description().is_ok() && d.shares_only().is_none()) =>
            {
                let opened = s.sc.compare.as_ref()?.editor.is_some();
                b(
                    if opened { "Hide Choices" } else { "Change..." },
                    Box::new(move || {
                        if opened {
                            wb.sc_close_compare_choices(false);
                        } else {
                            wb.sc_open_compare_choices();
                        }
                    }),
                )
            }
            GuidedStepId::Normalise
            | GuidedStepId::Clusters
            | GuidedStepId::Names
            | GuidedStepId::Pathways
                if finished(step.status) =>
            {
                b(
                    if toggled { "Hide Choices" } else { "Change..." },
                    Box::new(move || wb.guided_toggle_choices(id)),
                )
            }
            _ => return None,
        });
    }
    Some(match id {
        GuidedStepId::Samples => b(
            "Change...",
            Box::new(move || {
                let (import, add) = (wb.clone(), wb.clone());
                drop(popup_menu(vec![
                    MenuItem::new("Add Factor").on_select(move || {
                        crate::quick::samples::view::show_edit(
                            &add,
                            crate::quick::samples::SampleEdit::AddFactor,
                        )
                    }),
                    MenuItem::new("Import a Sample Sheet...")
                        .on_select(move || import.quick_import_sheet()),
                ]));
            }),
        ),
        GuidedStepId::Quality if single_cell => {
            let opened = s.sc.form.as_ref()?.cutoff_fields.is_some();
            b(
                if opened { "Hide Choices" } else { "Change..." },
                Box::new(move || {
                    if opened {
                        wb.sc_close_cutoffs(false);
                    } else {
                        wb.sc_open_cutoffs();
                    }
                }),
            )
        }
        GuidedStepId::Quality
        | GuidedStepId::Pathways
        | GuidedStepId::Clusters
        | GuidedStepId::Names => b(
            if toggled { "Hide Choices" } else { "Change..." },
            Box::new(move || wb.guided_toggle_choices(id)),
        ),
        // Before a run its choices show and the cutoffs have their own
        // Change… (part 3, F1); after it, Change… shows the choices above
        // the results and Hide Choices closes them.
        GuidedStepId::Changed if counts_table(q).is_some() && finished(step.status) => {
            let open = q.show_differential;
            b(
                if open { "Hide Choices" } else { "Change..." },
                Box::new(move || wb.update_quick(|q| q.show_differential = !open)),
            )
        }
        GuidedStepId::Compare
            if sc::compare::design(q)
                .is_some_and(|d| d.description().is_ok() && d.shares_only().is_none())
                && s.sc.compare.as_ref().is_some_and(|f| f.editor.is_none()) =>
        {
            b("Change...", Box::new(move || wb.sc_open_compare_choices()))
        }
        _ => return None,
    })
}

// ---- The FASTQ steps -----------------------------------------------------------

/// The FASTQ steps' lines in the rail: Your reads' summary, and where the
/// count is.
fn reads_rail(s: &Shown) -> Option<(String, String)> {
    use reads::pipeline::{Way, words as pw};
    let reads = s.analysis.reads.as_ref()?;
    let folder = reads::words::common_folder(&reads.selection).unwrap_or_default();
    let count_step = step(&s.analysis, GuidedStepId::CountReads);
    let finished_count = count_step.is_some_and(|step| finished(step.status));
    let guide = s.wb.guide.reads.get();
    if reads::is_cell_reads(&s.analysis) {
        let (label, mac) = device(s);
        let device = reads::words::Device { label: &label, mac };
        let count = guide
            .state
            .as_ref()
            .map(|state| {
                if reads::state_has_counts(state) {
                    reads::cells::ready(state)
                } else {
                    reads::words::top_line_cells(state, &device, reads.selection.organism)
                }
            })
            .or_else(|| count_step.and_then(|step| step.sentence.clone()))
            .unwrap_or_else(|| "count molecules and find cells".into());
        return Some((
            reads::words::cell_summary(&reads.selection.samples, &folder),
            count,
        ));
    }
    let in_use = reads::pipeline::in_use(&s.analysis);
    let (summary, quick_line) = reads::view::rail_summary(
        &reads.selection,
        &folder,
        guide.state.as_ref(),
        finished_count && in_use != Some(Way::Pipeline),
    );
    let pipeline = guide.pipeline.state.as_ref().filter(|st| pw::started(st));
    let pipeline_line = |state: &sandhill_proto::PipelineRunState| {
        if state.counts.is_some() {
            pw::done_sentence(state)
        } else {
            pw::rail_line(state).unwrap_or_else(|| reads::words::COUNT_PURPOSE.into())
        }
    };
    let quick_started = reads::pipeline::quick_started(&s.analysis, &guide);
    let quick_state = guide
        .state
        .as_ref()
        .filter(|st| reads::words::started_state(st));
    let count = match (in_use, pipeline) {
        (Some(Way::Pipeline), Some(_)) if quick_state.is_some_and(|q| q.counts.is_some()) => {
            "Counted both ways; the full pipeline’s table is in use".into()
        }
        (Some(Way::Pipeline), Some(state)) => match quick_state.and_then(reads::words::rail_beside)
        {
            Some(line) => line,
            None => pipeline_line(state),
        },
        (Some(Way::Pipeline), None) => count_step
            .and_then(|step| step.sentence.clone())
            .unwrap_or(quick_line),
        (Some(Way::Quick), Some(state)) if state.counts.is_some() => {
            "Counted both ways; the quick count’s table is in use".into()
        }
        (Some(Way::Quick), Some(state)) => pw::rail_beside(state).unwrap_or(quick_line),
        (None, Some(state)) if !quick_started => pipeline_line(state),
        _ => quick_line,
    };
    Some((summary, count))
}

fn device(s: &Shown) -> (String, bool) {
    (
        crate::welcome::host_label(&s.wb.host),
        s.wb.host == sandhill_link::LOCAL,
    )
}

fn reads_page_parts(
    s: &Shown,
) -> Option<(reads::ReadsGuide, sandhill_proto::ReadsSelection, bool)> {
    let r = s.analysis.reads.as_ref()?;
    let guide = s.wb.guide.reads.get();
    // As the background program allows (`run::can_edit_selection`): while
    // the quick check asks, or after the reference files were refused,
    // before any sample is counted, the samples and the organism can
    // change; the count is then reviewed again.
    let can_edit = guide.state.as_ref().is_some_and(|state| {
        state.completed_samples == 0
            && !reads::words::running(state.stage)
            && (state.quick_check.stage == sandhill_proto::ReadsCheckStage::Paused
                || (state.stage == sandhill_proto::ReadsStage::Failed
                    && state.failures.iter().any(|issue| {
                        issue.kind == sandhill_proto::ReadsFailureKind::ReferenceInput
                    })))
    });
    // Either way's start fixes the samples, as does being made from a run
    // of several experiments (counted there).
    let fixed = reads::made_from(&s.analysis).is_some()
        || !can_edit
            && (r.reference.is_some()
                || r.pipeline.is_some()
                || guide.started()
                || guide.pipeline.started());
    Some((guide, r.selection.clone(), fixed))
}

fn reads_actions(wb: &Workbench) -> reads::view::ReadsActions {
    let two = wb.clone();
    let (experiment, experiments, named, unnamed) =
        (wb.clone(), wb.clone(), wb.clone(), wb.clone());
    let (organism, reference, tick, menu, done, cancel, sheet, confirm, next, fix) = (
        wb.clone(),
        wb.clone(),
        wb.clone(),
        wb.clone(),
        wb.clone(),
        wb.clone(),
        wb.clone(),
        wb.clone(),
        wb.clone(),
        wb.clone(),
    );
    reads::view::ReadsActions {
        organism: std::rc::Rc::new(move |o| organism.reads_set_organism(o)),
        reference: std::rc::Rc::new(move |choice| reference.reads_reference_pick(choice)),
        tick: std::rc::Rc::new(move |row, on| tick.reads_tick(row, on)),
        menu: std::rc::Rc::new(move |ix| menu.reads_row_menu(ix)),
        rename_done: std::rc::Rc::new(move || done.reads_rename_done()),
        rename_cancel: std::rc::Rc::new(move || cancel.reads_rename_cancel()),
        sheet: std::rc::Rc::new(move || sheet.reads_choose_sheet()),
        confirm: std::rc::Rc::new(move |name| confirm.reads_confirm(name)),
        next: std::rc::Rc::new(move || next.reads_continue_from_reads()),
        fix: std::rc::Rc::new(move |action| fix.reads_fix(action)),
        two_samples: std::rc::Rc::new(move || two.reads_read_as_two()),
        experiment: std::rc::Rc::new(move |ix| experiment.reads_experiment_menu(ix)),
        experiments: std::rc::Rc::new(move |several| {
            experiments.reads_several_experiments(several)
        }),
        experiment_named: std::rc::Rc::new(move || named.reads_experiment_named()),
        experiment_cancel: std::rc::Rc::new(move || unnamed.reads_experiment_name_cancel()),
    }
}

fn atac_inputs(s: &Shown, footer: bool) -> View {
    let guide = s.wb.guide.reads.get();
    let Some(draft) = &guide.atac.draft else {
        return view();
    };
    let page = atac::inputs::Page {
        draft,
        guide: &guide,
        fixed: s
            .analysis
            .reads
            .as_ref()
            .is_some_and(|reads| reads.pipeline.is_some())
            || guide.pipeline.started()
            || guide.pipeline.sending,
        name: s.wb.guide.reads_text,
        planned: super::design::design(&s.analysis)
            .filter(|design| design.start == sandhill_proto::DesignStart::Planned)
            .and_then(|design| design.answers.as_ref())
            .and_then(|answers| answers.chip.as_ref()),
        compared: super::design::design(&s.analysis).map_or(&[], |design| &design.compared),
    };
    let actions = reads_actions(&s.wb);
    let chip = draft.chip.is_some();
    if footer {
        return if chip {
            atac::chip_inputs::footer(&page, &actions.next)
        } else {
            atac::inputs::footer(&page, &actions.next)
        };
    }
    let (edited, confirm) = (s.wb.clone(), s.wb.clone());
    let edited: reads::view::Act = std::rc::Rc::new(move || edited.atac_group_edited());
    let confirm: reads::view::Act = std::rc::Rc::new(move || confirm.atac_confirm());
    if chip {
        let (about, target, kind, control, two, spike) = (
            s.wb.clone(),
            s.wb.clone(),
            s.wb.clone(),
            s.wb.clone(),
            s.wb.clone(),
            s.wb.clone(),
        );
        let chip_actions = atac::chip_inputs::ChipActions {
            edited,
            confirm,
            about: std::rc::Rc::new(move |antibody| about.chip_about(antibody)),
            target: std::rc::Rc::new(move |t| target.chip_target(t)),
            spike_in: std::rc::Rc::new(move |kind| spike.chip_spike_in(kind)),
            control_kind: std::rc::Rc::new(move |sample, k| kind.chip_control_kind(sample, k)),
            control: std::rc::Rc::new(move |sample, c| control.chip_control(sample, c)),
            two_samples: std::rc::Rc::new(move || two.chip_read_as_two()),
        };
        return atac::chip_inputs::body(&page, &actions, &chip_actions);
    }
    atac::inputs::body(&page, &actions, &edited, &confirm)
}

fn atac_peaks(s: &Shown, footer: bool) -> View {
    use reads::pipeline::{Showing, Way, view as page};
    let guide = s.wb.guide.reads.get();
    let (label, _) = device(s);
    let showing = Showing {
        way: Way::Pipeline,
        two: false,
    };
    let Some(page) = pipeline_page(s, &guide, &label, showing) else {
        return view();
    };
    let a = pipeline_actions(&s.wb);
    if footer {
        page::footer(&page, &a)
    } else {
        page::body(&page, &a)
    }
}

fn atac_quality(s: &Shown, footer: bool) -> View {
    let guide = s.wb.guide.reads.get();
    let record = s
        .analysis
        .reads
        .as_ref()
        .and_then(|reads| reads.pipeline.as_ref())
        .and_then(|pipeline| pipeline.atac.as_ref());
    let samples = if let Some(record) = record {
        record.samples.clone()
    } else {
        guide
            .pipeline
            .state
            .as_ref()
            .map(|state| {
                state
                    .samples
                    .iter()
                    .filter_map(|row| row.atac.as_ref().map(|a| a.sample.clone()))
                    .collect()
            })
            .unwrap_or_default()
    };
    let quality = &guide.atac.quality;
    let organism = s
        .analysis
        .reads
        .as_ref()
        .map_or(sandhill_proto::ReadsOrganism::Human, |r| {
            r.selection.organism
        });
    let page = atac::quality::Page {
        report: quality.as_ref(),
        pipeline: &guide.pipeline,
        samples: &samples,
        wide: s.notes_beside(),
        organism,
        error: guide.atac.quality_error.as_deref(),
    };
    if s.analysis.kind == GuidedKind::ChipCut && !footer {
        // CUT&RUN and CUT&Tag by their authors' advice (Q1187).
        if let Some(choice) = s.analysis.chip().filter(|chip| chip.method.is_cut()) {
            return atac::cut_quality::body(&page, choice, &pipeline_actions(&s.wb), &s.wb);
        }
        let target = s.analysis.chip_target();
        return atac::chip_quality::body(&page, target, &pipeline_actions(&s.wb), &s.wb);
    }
    if footer {
        // Phase 2's steps follow once the region counts are handed over.
        let wb = s.wb.clone();
        let next = small_button(
            "Continue",
            Kind::Primary,
            !s.busy() && reads::counted(&s.analysis),
            move || wb.guided_open(GuidedStepId::Samples),
        )
        .test_id("guided-continue");
        return atac::quality::footer(&page, next);
    }
    atac::quality::body(&page, &pipeline_actions(&s.wb), &s.wb)
}

/// A plan's samples that didn't come, which its own line already names.
fn planned_missing(s: &Shown) -> Vec<String> {
    super::design::design(&s.analysis)
        .and_then(|design| design.sequenced.as_ref())
        .map(|sequenced| sequenced.missing.clone())
        .unwrap_or_default()
}

/// A Bulk RNA-seq analysis made from data may hold several experiments
/// (`docs/design/experiment-groups-plan.md`); a plan is one experiment's.
fn splits_experiments_allowed(s: &Shown) -> bool {
    s.analysis.kind == sandhill_proto::GuidedKind::BulkRnaseq
        && s.analysis
            .design
            .as_ref()
            .is_none_or(|design| design.start != sandhill_proto::DesignStart::Planned)
}

fn reads_page_body(s: &Shown) -> View {
    let Some((guide, selection, fixed)) = reads_page_parts(s) else {
        return view();
    };
    let (label, mac) = device(s);
    let page = reads::view::ReadsPage {
        device: reads::words::Device { label: &label, mac },
        selection: &selection,
        folder: reads::words::common_folder(&selection).unwrap_or_default(),
        sheet_name: selection
            .sample_sheet
            .as_deref()
            .map(|p| reads::words::file_name(p).to_string()),
        reads: &guide,
        fixed,
        rename: s.wb.guide.reads_text,
        reference_name: s.wb.guide.reads_reference_name,
        planned_missing: planned_missing(s),
        experiments: splits_experiments_allowed(s),
    };
    // An experiment's analysis says where it was counted.
    if let Some(line) = made_line(s) {
        return column()
            .gap(px(look::GAP_8))
            .child(line)
            .child(reads::view::reads_body(&page, &reads_actions(&s.wb)));
    }
    // The plan's lines on how the reads differ come first (section 6).
    match super::design::view::from_plan(s) {
        Some(lines) => column()
            .gap(px(look::GAP_8))
            .child(lines)
            .child(reads::view::reads_body(&page, &reads_actions(&s.wb))),
        None => reads::view::reads_body(&page, &reads_actions(&s.wb)),
    }
}

/// "Counted in Run …", with Open the Run, in an experiment's analysis made
/// from a run of several (`docs/design/experiment-groups-plan.md`,
/// section 3.4).
fn made_line(s: &Shown) -> Option<View> {
    let counted_in = reads::made_from(&s.analysis)?;
    let samples = s.analysis.reads.as_ref().map_or(0, |reads| {
        reads
            .selection
            .samples
            .iter()
            .filter(|r| r.included)
            .count()
    });
    Some(reads::experiments::counted_line(
        counted_in,
        samples,
        open_the_run(s),
    ))
}

fn reads_page_footer(s: &Shown) -> View {
    let Some((guide, selection, fixed)) = reads_page_parts(s) else {
        return view();
    };
    let (label, mac) = device(s);
    let page = reads::view::ReadsPage {
        device: reads::words::Device { label: &label, mac },
        selection: &selection,
        folder: String::new(),
        sheet_name: selection
            .sample_sheet
            .as_deref()
            .map(|p| reads::words::file_name(p).to_string()),
        reads: &guide,
        fixed,
        rename: s.wb.guide.reads_text,
        reference_name: s.wb.guide.reads_reference_name,
        planned_missing: planned_missing(s),
        experiments: splits_experiments_allowed(s),
    };
    reads::view::reads_footer(&page, &reads_actions(&s.wb))
}

fn count_actions(wb: &Workbench) -> reads::view::CountActions {
    let w = |f: fn(&Workbench)| -> reads::view::Act {
        let wb = wb.clone();
        std::rc::Rc::new(move || f(&wb))
    };
    let (allow, keep, table, way, fix) =
        (wb.clone(), wb.clone(), wb.clone(), wb.clone(), wb.clone());
    reads::view::CountActions {
        way: std::rc::Rc::new(move |w| way.reads_set_way(w)),
        review: w(Workbench::reads_review),
        cancel_review: w(Workbench::reads_cancel_review),
        start: w(Workbench::reads_start),
        script: w(|wb| wb.guide.reads.update(|r| r.show_script = !r.show_script)),
        allow: std::rc::Rc::new(move |on| allow.guide.reads.update(|r| r.allow_login_node = on)),
        change: w(Workbench::reads_toggle_choices),
        keep: std::rc::Rc::new(move |on| keep.reads_keep_trimmed(on)),
        apply: w(Workbench::reads_apply_choices),
        folder: w(Workbench::reads_reference_folder),
        server: w(Workbench::reads_use_server),
        space: w(Workbench::reads_free_space),
        stop_ask: w(|wb| wb.guide.reads.update(|r| r.stop_asked = true)),
        stop_cancel: w(|wb| wb.guide.reads.update(|r| r.stop_asked = false)),
        stop: w(Workbench::reads_stop),
        resume: w(Workbench::reads_continue),
        log: w(Workbench::reads_show_log),
        next: w(|wb| wb.guided_open_next(GuidedStepId::CountReads)),
        table: std::rc::Rc::new(move |name| table.reads_open_table(name)),
        fix: std::rc::Rc::new(move |action| fix.reads_fix(action)),
        map: Some(wb.quick_map_acts()),
    }
}

fn count_page<'a>(
    s: &'a Shown,
    step: &GuidedStep,
    guide: &'a reads::ReadsGuide,
    label: &'a str,
    mac: bool,
    showing: reads::pipeline::Showing,
) -> Option<reads::view::CountPage<'a>> {
    let r = s.analysis.reads.as_ref()?;
    let included = reads::view::included(&r.selection);
    // With the full pipeline's counts in use, the record's step and the
    // session's table are the pipeline's: the quick count's page reads its
    // own state.
    let in_use = reads::pipeline::in_use(&s.analysis);
    let genes = (in_use != Some(reads::pipeline::Way::Pipeline))
        .then(|| {
            counts_table(&s.q).and_then(|table| {
                s.q.tables
                    .iter()
                    .find(|t| t.name == table.name)
                    .map(|t| t.rows)
            })
        })
        .flatten();
    Some(reads::view::CountPage {
        device: reads::words::Device { label, mac },
        organism: r.selection.organism,
        samples: included.len(),
        paired: reads::words::layout_of(included.iter().copied())
            == sandhill_proto::ReadsLayout::PairedEnd,
        reads: guide,
        finished: in_use != Some(reads::pipeline::Way::Pipeline) && finished(step.status),
        today: chrono::Local::now().format("%Y-%m-%d").to_string(),
        default_folder: guide.plan.as_ref().is_none_or(|plan| {
            reads::words::parent_folder(&plan.reference.reference.folder)
                .ends_with("/.sandhill/references")
        }),
        cores: s.wb.guide.reads_cores,
        cells_loaded: s.wb.guide.reads_cells_loaded,
        genes,
        reads_bytes: included.iter().map(|x| reads::words::sample_bytes(x)).sum(),
        wide: s.notes_beside(),
        way_line: !reads::is_cell_reads(&s.analysis) && !mac && !showing.two && !guide.started(),
        pills: showing
            .two
            .then(|| pills_note(&s.analysis, guide, reads::pipeline::Way::Quick, false)),
        second: in_use == Some(reads::pipeline::Way::Pipeline) && !guide.started(),
        reference: r.reference.as_ref(),
    })
}

/// The line beside the Counts pills: which table is in use, and when the
/// two are compared (on Read quality, at the end of the step).
pub(crate) fn pills_note(
    analysis: &GuidedAnalysis,
    guide: &reads::ReadsGuide,
    picked: reads::pipeline::Way,
    on_quality: bool,
) -> Option<String> {
    use reads::pipeline::Way;
    let used = reads::pipeline::in_use(analysis)?;
    let (other_started, other_counted) = match used {
        Way::Quick => (guide.pipeline.started(), guide.pipeline.counted()),
        Way::Pipeline => (
            guide.started(),
            guide.state.as_ref().is_some_and(|s| s.counts.is_some()),
        ),
    };
    let (table, done, other) = match used {
        Way::Quick => (
            "The quick count’s table",
            "The quick count is done",
            "the pipeline",
        ),
        Way::Pipeline => (
            "The full pipeline’s table",
            "The full pipeline is done",
            "the quick count",
        ),
    };
    Some(if other_counted && on_quality {
        format!("{table} is in use. Both are compared at the end of this step.")
    } else if other_counted {
        format!("{table} is in use.")
    } else if picked != used && !other_started {
        format!("{done}; its table is in use.")
    } else if other_started {
        format!("{table} stays in use; Read quality compares the two once {other} is done.")
    } else {
        format!("{table} is in use.")
    })
}

fn pipeline_actions(wb: &Workbench) -> reads::pipeline::view::PipelineActions {
    let w = |f: fn(&Workbench)| -> reads::view::Act {
        let wb = wb.clone();
        std::rc::Rc::new(move || f(&wb))
    };
    let (way, allow, step_log, ask, transfer) =
        (wb.clone(), wb.clone(), wb.clone(), wb.clone(), wb.clone());
    reads::pipeline::view::PipelineActions {
        way: std::rc::Rc::new(move |w| way.reads_set_way(w)),
        review: w(Workbench::pipeline_review),
        cancel_review: w(Workbench::pipeline_cancel_review),
        start: w(Workbench::pipeline_start),
        files: w(|wb| {
            wb.guide
                .reads
                .update(|r| r.pipeline.show_files = !r.pipeline.show_files)
        }),
        allow: std::rc::Rc::new(move |on| {
            allow
                .guide
                .reads
                .update(|r| r.pipeline.allow_login_node = on)
        }),
        change: w(Workbench::pipeline_toggle_choices),
        apply: w(Workbench::pipeline_apply_choices),
        work_folder: w(Workbench::pipeline_work_folder),
        reference_folder: w(Workbench::reads_reference_folder),
        space: w(Workbench::reads_free_space),
        stop_ask: w(|wb| wb.guide.reads.update(|r| r.pipeline.stop_asked = true)),
        stop_cancel: w(|wb| wb.guide.reads.update(|r| r.pipeline.stop_asked = false)),
        stop: w(Workbench::pipeline_stop),
        resume: w(Workbench::pipeline_continue),
        resume_without_tracks: w(Workbench::pipeline_without_group_tracks),
        resume_with_fragment: {
            let wb = wb.clone();
            std::rc::Rc::new(move |sample| wb.pipeline_with_fragment(sample))
        },
        by_sample_size: w(Workbench::pipeline_by_sample_size),
        choose_control: w(|wb| wb.guided_open(GuidedStepId::Reads)),
        start_again: w(Workbench::guide_start_an_analysis),
        log: w(Workbench::pipeline_show_log),
        step_log: std::rc::Rc::new(move |path| step_log.pipeline_step_log(path)),
        map: Some(wb.map_acts(true)),
        ask_delete: std::rc::Rc::new(move |kind| ask.pipeline_ask_delete(kind)),
        cancel_ask: w(Workbench::pipeline_cancel_ask),
        delete: w(Workbench::pipeline_delete),
        pick_leave_out: w(Workbench::pipeline_pick_leave_out),
        leave_out: w(Workbench::pipeline_leave_out),
        repair: w(Workbench::pipeline_repair),
        organism: w(Workbench::pipeline_change_organism),
        next: w(|wb| {
            if wb.is_peaks() {
                wb.guided_open(GuidedStepId::ReadQuality);
            } else {
                wb.guided_open_next(GuidedStepId::CountReads);
            }
        }),
        table: w(Workbench::pipeline_open_table),
        transfer: std::rc::Rc::new(move |action| {
            transfer.reads_transfer_action(reads::reference_send::Sender::Pipeline, action)
        }),
    }
}

fn pipeline_page<'a>(
    s: &'a Shown,
    guide: &'a reads::ReadsGuide,
    label: &'a str,
    showing: reads::pipeline::Showing,
) -> Option<reads::pipeline::view::PipelinePage<'a>> {
    use reads::pipeline::{Way, words as pw};
    let r = s.analysis.reads.as_ref()?;
    let included = reads::view::included(&r.selection);
    let is_atac = s.analysis.kind.peaks();
    let record = r.pipeline.as_deref();
    let plan = guide.pipeline.plan.as_ref();
    let reference = plan
        .map(|p| p.reference.reference.clone())
        .filter(|r| !r.release.is_empty())
        .or_else(|| record.map(|p| p.reference.clone()))
        .or_else(|| r.reference.clone());
    let organism = reference
        .as_ref()
        .map(pw::organism_name)
        .unwrap_or_else(|| pw::organism_word(r.selection.organism).to_string());
    let release = plan
        .map(|p| (p.pipeline.name.clone(), p.pipeline.release.clone()))
        .or_else(|| record.map(|p| (p.name.clone(), p.release.clone())))
        .unwrap_or_else(|| {
            // A run under way with no review open and nothing handed over
            // yet: the method says which pipeline runs it (seen on the lab
            // server, 2026-12-09: CUT&RUN's run page said nf-core/chipseq).
            if s.analysis.chip().is_some_and(|chip| chip.method.is_cut()) {
                ("nf-core/cutandrun".into(), "3.3.0dev".into())
            } else if s.analysis.kind == GuidedKind::ChipCut {
                ("nf-core/chipseq".into(), "2.2.0dev".into())
            } else if is_atac {
                ("nf-core/atacseq".into(), "2.2.0dev".into())
            } else {
                ("nf-core/rnaseq".into(), "3.28.0".into())
            }
        });
    let container = plan
        .and_then(|p| p.containers.chosen.as_ref().map(|c| c.kind))
        .or_else(|| record.and_then(|p| p.container.as_ref().map(|c| c.kind)));
    let built = guide.pipeline.state.as_ref().is_some_and(|st| {
        st.setup.iter().any(|l| {
            l.step == sandhill_proto::PipelineSetupStep::BuildingStarIndex
                && l.state == sandhill_proto::PipelineStepState::Done
        })
    });
    let in_use = reads::pipeline::in_use(&s.analysis);
    let genes = (in_use == Some(Way::Pipeline))
        .then(|| {
            counts_table(&s.q).and_then(|table| {
                s.q.tables
                    .iter()
                    .find(|t| t.name == table.name)
                    .map(|t| t.rows)
            })
        })
        .flatten();
    let quality = if in_use == Some(Way::Pipeline) {
        step(&s.analysis, GuidedStepId::ReadQuality).and_then(|step| {
            serde_json::from_value::<sandhill_proto::ReadsQuality>(step.facts.clone()).ok()
        })
    } else {
        guide.pipeline.quality.clone()
    };
    Some(reads::pipeline::view::PipelinePage {
        device: reads::words::Device { label, mac: false },
        organism,
        samples: included.len(),
        input_bytes: included
            .iter()
            .map(|row| reads::words::sample_bytes(row))
            .sum(),
        groups_ready: !is_atac
            || !guide.saving
                && guide
                    .atac
                    .draft
                    .as_ref()
                    .is_some_and(|draft| !draft.pending),
        guide: &guide.pipeline,
        finished: record.is_some_and(|p| p.counts.is_some() || is_atac && p.atac.is_some()),
        cores: s.wb.guide.reads_cores,
        genes,
        wide: s.notes_beside(),
        pills: showing
            .two
            .then(|| pills_note(&s.analysis, guide, Way::Pipeline, false)),
        way_line: !is_atac && !showing.two && !guide.pipeline.started(),
        second: !is_atac && in_use == Some(Way::Quick) && !guide.pipeline.started(),
        now: reads::pipeline::run::now(),
        library: quality.as_ref().and_then(pw::library_line),
        release,
        reference,
        container,
        star_built_here: record.is_some_and(|p| p.star_built_here) || built,
        // A ChIP-cut analysis says ChIP-seq's words even without its
        // antibody's choice (the check aid's made-up run, 2026-12-09: its
        // finished page spoke of group tracks ChIP-seq doesn't make).
        chip: s.analysis.chip().map(|chip| chip.target).or_else(|| {
            (s.analysis.kind == GuidedKind::ChipCut).then(sandhill_proto::ChipTarget::default)
        }),
    })
}

fn count_page_body(s: &Shown, step: &GuidedStep) -> View {
    let guide = s.wb.guide.reads.get();
    let (label, mac) = device(s);
    let showing = reads::pipeline::showing(&s.analysis, &guide, !mac);
    if showing.way == reads::pipeline::Way::Pipeline {
        return match pipeline_page(s, &guide, &label, showing) {
            Some(page) => reads::pipeline::view::body(&page, &pipeline_actions(&s.wb)),
            None => view(),
        };
    }
    match count_page(s, step, &guide, &label, mac, showing) {
        Some(page) => reads::view::count_body(&page, &count_actions(&s.wb)),
        None => view(),
    }
}

fn count_page_footer(s: &Shown, step: &GuidedStep) -> View {
    let guide = s.wb.guide.reads.get();
    let (label, mac) = device(s);
    let showing = reads::pipeline::showing(&s.analysis, &guide, !mac);
    if showing.way == reads::pipeline::Way::Pipeline {
        return match pipeline_page(s, &guide, &label, showing) {
            Some(page) => reads::pipeline::view::footer(&page, &pipeline_actions(&s.wb)),
            None => view(),
        };
    }
    match count_page(s, step, &guide, &label, mac, showing) {
        Some(page) => reads::view::count_footer(&page, &count_actions(&s.wb)),
        None => view(),
    }
}

/// Which way's Read quality shows: the picked pill's when both counts are
/// there, else the one in use, else the way Count the reads shows.
fn quality_route(s: &Shown, guide: &reads::ReadsGuide) -> (reads::pipeline::Way, bool) {
    // An experiment's analysis made from a run shows the way it was made
    // from: the other way of counting is the run's.
    if reads::made_from(&s.analysis).is_some() {
        return (
            reads::pipeline::in_use(&s.analysis).unwrap_or_default(),
            false,
        );
    }
    let (_, mac) = device(s);
    let showing = reads::pipeline::showing(&s.analysis, guide, !mac);
    let way = if showing.two {
        showing.way
    } else {
        reads::pipeline::in_use(&s.analysis).unwrap_or(showing.way)
    };
    (way, showing.two)
}

fn quality_actions(wb: &Workbench, report: Option<String>) -> reads::quality::QualityActions {
    let (way, open, also, quick, leave, next) = (
        wb.clone(),
        wb.clone(),
        wb.clone(),
        wb.clone(),
        wb.clone(),
        wb.clone(),
    );
    reads::quality::QualityActions {
        way: std::rc::Rc::new(move |w| way.reads_set_way(w)),
        open_report: std::rc::Rc::new(move || {
            if let Some(report) = &report {
                open.guide_show_html(report);
            }
        }),
        also_run: std::rc::Rc::new(move || {
            also.reads_set_way(reads::pipeline::Way::Pipeline);
            also.guided_open(GuidedStepId::CountReads);
        }),
        also_count: std::rc::Rc::new(move || {
            quick.reads_set_way(reads::pipeline::Way::Quick);
            quick.guided_open(GuidedStepId::CountReads);
        }),
        leave_out: std::rc::Rc::new(move |sample| {
            leave.update_quick(|q| q.leaving_out = Some(sample))
        }),
        next: std::rc::Rc::new(move || next.guided_open_next(GuidedStepId::ReadQuality)),
    }
}

/// The measurements Read quality shows, with the step their figures are
/// read for: the record's for the count in use, else the other way's as
/// read beside it.
fn quality_shown(
    s: &Shown,
    step: &GuidedStep,
    guide: &reads::ReadsGuide,
    way: reads::pipeline::Way,
) -> Option<(sandhill_proto::ReadsQuality, GuidedStep)> {
    use reads::pipeline::Way;
    if !reads::counted(&s.analysis) {
        return None;
    }
    if reads::pipeline::in_use(&s.analysis) == Some(way) {
        let quality =
            serde_json::from_value::<sandhill_proto::ReadsQuality>(step.facts.clone()).ok()?;
        return Some((quality, step.clone()));
    }
    let quality = match way {
        Way::Pipeline => guide.pipeline.quality.clone(),
        Way::Quick => guide.quick_quality.clone(),
    }?;
    let mut shown = step.clone();
    shown.set_figures(quality.figures.clone());
    Some((quality, shown))
}

/// Both counts, side by side, at the end of Read quality once both ways
/// have counted.
fn compare_section(s: &Shown, step: &GuidedStep, guide: &reads::ReadsGuide) -> Option<View> {
    use reads::compare::view::{CompareActions, ComparePage, section};
    if reads::is_cell_reads(&s.analysis) {
        return None;
    }
    let comparison = guide.comparison.as_ref()?;
    let figure = comparison.figure.as_ref().map(|figure| {
        let mut shown = step.clone();
        shown.set_figures(vec![figure.clone()]);
        s.wb.sync_guide_figures(&shown);
        thumbnail(&s.wb, step.id, figure)
    });
    let (use_counts, report, changed) = (s.wb.clone(), s.wb.clone(), s.wb.clone());
    let actions = CompareActions {
        use_counts: std::rc::Rc::new(move |way| use_counts.reads_use_counts(way)),
        report: std::rc::Rc::new(move |on| report.reads_compare_report(on)),
        changed: std::rc::Rc::new(move || changed.reads_compare_changed()),
    };
    Some(section(
        ComparePage {
            comparison,
            chosen: guide.chosen,
            busy: guide.choosing
                || guide.running()
                || guide.pipeline.running()
                || matches!(
                    comparison.changed_state,
                    sandhill_proto::ReadsCompareChangedState::Running { .. }
                ),
            error: guide.choose_error.as_deref(),
            figure,
            now: reads::pipeline::run::now(),
        },
        &actions,
    ))
}

fn quality_page_body(s: &Shown, step: &GuidedStep) -> View {
    use reads::pipeline::Way;
    let guide = s.wb.guide.reads.get();
    let (_, mac) = device(s);
    let (way, two) = quality_route(s, &guide);
    let shown = quality_shown(s, step, &guide, way);
    let quality_step = super::step(&s.analysis, GuidedStepId::Quality);
    let left_out: Vec<String> = quality_step
        .map(|q| q.left_out.iter().map(|l| l.sample.clone()).collect())
        .unwrap_or_default();
    let figures = match &shown {
        Some((_, figure_step)) => {
            s.wb.sync_guide_figures(figure_step);
            figure_step
                .figures
                .iter()
                .map(|f| thumbnail(&s.wb, figure_step.id, f))
                .collect()
        }
        None => Vec::new(),
    };
    let leave_out = quality_step
        .filter(|q| !q.left_out.is_empty() || s.q.leaving_out.is_some())
        .map(|q| leave_out_row(s, q, s.busy()));
    let report = shown.as_ref().and_then(|(q, _)| q.multiqc_report.clone());
    let page = reads::quality::QualityPage {
        route: if reads::is_cell_reads(&s.analysis) {
            sandhill_proto::ReadsRoute::SingleCell
        } else {
            match way {
                Way::Pipeline => sandhill_proto::ReadsRoute::Pipeline,
                Way::Quick => sandhill_proto::ReadsRoute::Quick,
            }
        },
        quality: shown.as_ref().map(|(q, _)| q),
        figures,
        pills: two.then(|| pills_note(&s.analysis, &guide, way, true)),
        // An experiment's analysis keeps the counts it was made with:
        // the other way of counting is the run's.
        also_run: !reads::is_cell_reads(&s.analysis)
            && reads::made_from(&s.analysis).is_none()
            && !mac
            && way == Way::Quick
            && reads::counted(&s.analysis)
            && !reads::pipeline::pipeline_started(&s.analysis, &guide),
        also_count: !reads::is_cell_reads(&s.analysis)
            && reads::made_from(&s.analysis).is_none()
            && way == Way::Pipeline
            && reads::pipeline::in_use(&s.analysis) == Some(Way::Pipeline)
            && reads::counted(&s.analysis)
            && !reads::pipeline::quick_started(&s.analysis, &guide),
        compare: compare_section(s, step, &guide),
        leave_out,
        left_out,
        library_samples: s
            .analysis
            .reads
            .iter()
            .flat_map(|reads| &reads.selection.samples)
            .filter_map(|row| Some((row.name.clone(), row.sample_name.clone()?)))
            .collect(),
        wide: s.notes_beside(),
        experiments: s
            .analysis
            .reads
            .as_ref()
            .map(|reads| {
                let selection = &reads.selection;
                selection
                    .experiments()
                    .into_iter()
                    .map(|name| {
                        let samples = selection
                            .samples_of(name)
                            .into_iter()
                            .map(str::to_owned)
                            .collect();
                        (name.to_owned(), samples)
                    })
                    .collect()
            })
            .unwrap_or_default(),
        // Its copy of the run's MultiQC report covers the whole run.
        run_samples: reads::made_from(&s.analysis).map(|counted_in| {
            counted_in.other_samples
                + s.analysis.reads.as_ref().map_or(0, |reads| {
                    reads
                        .selection
                        .samples
                        .iter()
                        .filter(|r| r.included)
                        .count()
                })
        }),
    };
    // The plan's notes (stranded, the reads' median) come first; today's
    // checks still decide warnings (section 6).
    let notes = shown
        .as_ref()
        .and_then(|(quality, _)| super::design::view::quality_notes(s, quality));
    let body = reads::quality::body(page, &quality_actions(&s.wb, report));
    if let Some(line) = made_line(s) {
        return column().gap(px(look::GAP_8)).child(line).child(body);
    }
    match notes {
        Some(notes) => column().gap(px(look::GAP_8)).child(notes).child(body),
        None => body,
    }
}

fn quality_page_footer(s: &Shown) -> View {
    reads::quality::footer(reads::counted(&s.analysis), &quality_actions(&s.wb, None))
}
