//! A Guide figure's options (`docs/design/figure-options-plan.md`):
//! Options… under a figure of the Bulk RNA-seq and ATAC-seq Guides opens
//! them in its step, in place of the step's figures. A change draws the
//! figure again half a second later into `.sandhill/figure-preview/`,
//! quietly; Keep makes that picture the figure's own and records its
//! options in its request, Cancel forgets them. The colours are the
//! project's: keeping new ones draws the step's other figures again.

pub mod view;

#[cfg(test)]
mod tests;

use std::time::Duration;

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, FigureOption, GuidedAnalysis, GuidedFigure, GuidedStatus, GuidedStepId, QuickColours,
    QuickCutoffs, QuickFactor, QuickFactorPalette, QuickFigure, QuickPlot, QuickRequest,
    QuickResult, QuickSettings, figure_options, parse_names,
};

use super::{comparison_label, finished, step, step_mut};
use crate::guide::figures;
use crate::workbench::Workbench;

/// How often a waiting preview looks whether R is free.
const WAIT: Duration = Duration::from_millis(400);
/// Figures drawn again after Options…, counted by those drawn (Q927).
pub const REDRAW_PHASE: &str = "Drawing the figures again";

pub(super) fn use_current_label_rule(plot: QuickPlot, settings: &mut QuickSettings) {
    if matches!(plot, QuickPlot::Volcano | QuickPlot::Ma) && !settings.regions {
        settings.label_beyond_threshold.get_or_insert(true);
    }
}

/// Which colour a swatch sets: a change colour, or the `n`-th group's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Swatch {
    Higher,
    Lower,
    Unchanged,
    Group(usize),
}

/// The options panel of one figure, open in its step.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    /// Which opening of a panel this is: answers for an earlier one are
    /// dropped.
    pub opened: u64,
    pub step: GuidedStepId,
    pub plot: QuickPlot,
    /// The figure's table, which with `plot` names its request.
    pub table: String,
    /// The figure's picture in `results/figures/` and its name.
    pub file: String,
    pub label: String,
    /// "R1881 vs Vehicle".
    pub comparison: Option<String>,
    /// The request's settings, without options.
    pub settings: QuickSettings,
    pub cutoffs: QuickCutoffs,
    /// The options as chosen so far (the typed ones are read from the
    /// window's inputs before each drawing).
    pub figure: QuickFigure,
    /// The project's colours as chosen so far, and as they were.
    pub colours: QuickColours,
    pub kept_colours: QuickColours,
    /// The preview's picture, as a `data:` URL.
    pub preview: Option<String>,
    /// Bumped by every change; `drawn` is the one the preview shows and
    /// `drawing` the one R is drawing.
    pub generation: u64,
    pub drawn: Option<u64>,
    pub drawing: Option<u64>,
    /// R is busy with a step: the preview waits.
    pub waiting: bool,
    /// Why the last drawing didn't change the picture.
    pub note: Option<String>,
    /// Names typed that the table lacks, and on ATAC-seq names with no
    /// changed region.
    pub not_found: Vec<String>,
    pub unnamed: Vec<String>,
    pub no_changed: Vec<String>,
    /// Other comparisons' volcanoes take the same options on Keep.
    pub same_for_all: bool,
    /// Keep was pressed while the newest options were still drawing.
    pub keep_asked: bool,
    /// Preview was pressed while an earlier drawing was in flight: the
    /// newest options are drawn when it ends (nothing else draws them).
    pub preview_asked: bool,
    pub keeping: bool,
    /// The swatch whose Other Colour… field is open.
    pub other_colour: Option<Swatch>,
    /// The analysis's factors, for Colour by… and Shape by… (Q1363).
    pub factors: Vec<QuickFactor>,
}

impl Panel {
    /// "Volcano options · R1881 vs Vehicle".
    /// The panel without what a drawing changes: what the options column
    /// is made from, so a drawing that comes back doesn't make it again.
    pub fn choices(&self) -> Panel {
        Panel {
            preview: None,
            drawn: None,
            drawing: None,
            waiting: false,
            note: None,
            keep_asked: false,
            preview_asked: false,
            keeping: false,
            ..self.clone()
        }
    }

    pub fn title(&self) -> String {
        match &self.comparison {
            Some(c) => format!("{} options · {c}", self.label),
            None => format!("{} options", self.label),
        }
    }

    pub fn has(&self, option: FigureOption) -> bool {
        if self.plot == QuickPlot::Ma
            && self.settings.regions
            && matches!(
                option,
                FigureOption::Labelled | FigureOption::LabelGenes | FigureOption::OnlyNamedGenes
            )
        {
            return false;
        }
        figure_options(self.plot).is_some_and(|options| options.contains(&option))
    }

    pub fn edits_cutoffs(&self) -> bool {
        self.step == GuidedStepId::Changed
            && matches!(self.plot, QuickPlot::Volcano | QuickPlot::Ma)
    }

    pub fn only_beyond_cutoff(&self) -> bool {
        self.settings.label_beyond_threshold != Some(false)
    }

    fn label_rule(&self) -> Option<bool> {
        (matches!(self.plot, QuickPlot::Volcano | QuickPlot::Ma) && !self.settings.regions)
            .then(|| self.only_beyond_cutoff())
    }

    /// The settings drawn: the samples coloured, and shaped, by the
    /// factors chosen (Q1363).
    pub fn drawn_settings(&self) -> QuickSettings {
        let mut settings = self.settings.clone();
        settings.figure = Some(self.figure.clone());
        settings.cutoffs = self.cutoffs;
        use_current_label_rule(self.plot, &mut settings);
        apply_plot_factors(self.plot, &mut settings, &self.factors);
        settings
    }

    /// The factors with at least one sample in the figure.
    pub fn available_factors(&self) -> impl Iterator<Item = &QuickFactor> {
        self.factors
            .iter()
            .filter(|f| has_samples(&self.settings, f))
    }

    pub fn gone(&self) -> Vec<String> {
        self.figure
            .colour_by
            .iter()
            .chain(&self.figure.shape_by)
            .chain(&self.figure.heatmap_factors)
            .filter(|name| !self.available_factors().any(|f| &f.name == *name))
            .cloned()
            .collect()
    }

    pub fn toggle_heatmap_factor(&mut self, name: &str) {
        if let Some(index) = self.figure.heatmap_factors.iter().position(|f| f == name) {
            self.figure.heatmap_factors.remove(index);
        } else if self.available_factors().any(|f| f.name == name) {
            self.figure.heatmap_factors.push(name.to_owned());
        }
    }

    /// Factors coloured in this figure, in the order of the heatmap bars.
    pub fn palette_factors(&self) -> Vec<String> {
        let settings = self.drawn_settings();
        if settings.heatmap_annotations.is_empty() {
            settings
                .group_name
                .filter(|name| self.available_factors().any(|f| f.name == *name))
                .into_iter()
                .collect()
        } else {
            settings
                .heatmap_annotations
                .into_iter()
                .map(|f| f.name)
                .collect()
        }
    }

    pub fn set_factor_palette(&mut self, factor: &str, palette: Option<QuickFactorPalette>) {
        if let Some(palette) = palette {
            self.colours
                .factor_palettes
                .insert(factor.to_owned(), palette);
        } else {
            self.colours.factor_palettes.remove(factor);
        }
        self.other_colour = None;
    }

    /// Swatches for levels that take the project defaults. A factor using
    /// its own palette takes all its colours from that palette.
    pub fn colour_groups(&self) -> Vec<Vec<String>> {
        let settings = self.drawn_settings();
        if settings.heatmap_annotations.is_empty() {
            if settings
                .group_name
                .as_ref()
                .is_some_and(|name| self.colours.factor_palettes.contains_key(name))
            {
                Vec::new()
            } else {
                vec![sandhill_proto::group_names(&settings)]
            }
        } else {
            settings
                .heatmap_annotations
                .into_iter()
                .filter(|f| !self.colours.factor_palettes.contains_key(&f.name))
                .map(|f| {
                    f.levels
                        .into_iter()
                        .filter(|level| f.assignments.iter().any(|(_, value)| value == level))
                        .collect()
                })
                .collect()
        }
    }

    pub fn group_swatches(&self) -> Vec<(String, String)> {
        let mut swatches = Vec::new();
        for groups in self.colour_groups() {
            for (at, name) in groups.iter().enumerate() {
                if !swatches.iter().any(|(shown, _)| shown == name) {
                    swatches.push((name.clone(), self.colours.group(name, at, groups.len())));
                }
            }
        }
        swatches
    }

    /// The request drawn with the options and colours as chosen.
    pub fn request(&self) -> QuickRequest {
        let mut settings = self.drawn_settings();
        settings.colours = Some(self.colours.clone());
        QuickRequest::Plot {
            plot: self.plot,
            table: self.table.clone(),
            settings: Box::new(settings),
            output: None,
        }
    }

    pub fn busy(&self) -> bool {
        self.drawing.is_some() || self.waiting || self.drawn != Some(self.generation)
    }

    /// Keep saves the picture drawn with exactly these options: never
    /// one drawn before a change that failed.
    pub fn can_keep(&self) -> bool {
        !self.keeping && self.preview.is_some() && self.note.is_none()
    }
}

/// Quality check's figures (Q1363): the samples coloured by the factor
/// Colour by… chose, the grouping when it chose none or the analysis no
/// longer has it, and the PCA's dots shaped by the factor Shape by… chose,
/// one shape when none or gone. Only a figure that offers them changes;
/// with no factors at all the settings stay as they were made.
pub fn apply_factors(settings: &mut QuickSettings, factors: &[QuickFactor]) {
    if factors.is_empty() {
        return;
    }
    let figure = settings.figure.clone().unwrap_or_default();
    let has = |s: &QuickSettings, name: &str| {
        factors.iter().find(|f| f.name == name).filter(|f| {
            f.assignments
                .iter()
                .any(|(sample, _)| s.samples.contains(sample))
        })
    };
    // The grouping: the first factor some of these samples are in, as the
    // step made it (`colour_factor`).
    let grouping = factors.iter().find(|f| {
        f.assignments
            .iter()
            .any(|(sample, _)| settings.samples.contains(sample))
    });
    let colour = figure
        .colour_by
        .as_deref()
        .and_then(|name| has(settings, name))
        .or(grouping);
    if let Some(factor) = colour {
        let (pairs, levels, name) = levels_of(settings, factor);
        settings.groups = pairs;
        settings.group_levels = levels;
        settings.group_name = Some(name);
    }
    match figure
        .shape_by
        .as_deref()
        .and_then(|name| has(settings, name))
    {
        Some(factor) => {
            let (pairs, levels, name) = levels_of(settings, factor);
            settings.shapes = pairs;
            settings.shape_levels = levels;
            settings.shape_name = Some(name);
        }
        None => {
            settings.shapes.clear();
            settings.shape_levels.clear();
            settings.shape_name = None;
        }
    }
}

/// The samples' levels of `factor`, its levels and its name.
fn levels_of(
    settings: &QuickSettings,
    factor: &QuickFactor,
) -> (Vec<(String, String)>, Vec<String>, String) {
    let pairs = factor
        .assignments
        .iter()
        .filter(|(sample, _)| settings.samples.contains(sample))
        .cloned()
        .collect();
    (pairs, factor.levels.clone(), factor.name.clone())
}

fn has_samples(settings: &QuickSettings, factor: &QuickFactor) -> bool {
    factor
        .assignments
        .iter()
        .any(|(sample, _)| settings.samples.contains(sample))
}

fn use_heatmap_options(figure: &mut QuickFigure) {
    // A previously saved correlation plot had a single Colour by choice.
    if let Some(name) = figure.colour_by.take()
        && figure.heatmap_factors.is_empty()
    {
        figure.heatmap_factors.push(name);
    }
}

fn apply_plot_factors(plot: QuickPlot, settings: &mut QuickSettings, factors: &[QuickFactor]) {
    let Some(options) = figure_options(plot) else {
        return;
    };
    if options.contains(&FigureOption::ColourBy) {
        apply_factors(settings, factors);
    } else if options.contains(&FigureOption::HeatmapFactors) {
        if let Some(figure) = settings.figure.as_mut() {
            use_heatmap_options(figure);
        }
        if matches!(plot, QuickPlot::Correlation | QuickPlot::VariableHeatmap) {
            // Restore Quality check's default grouping, even for a saved
            // correlation whose old Colour by choice replaced it.
            let grouping = factors.iter().find(|f| has_samples(settings, f));
            crate::quick::apply_colour(settings, grouping);
        }
        let names = settings
            .figure
            .as_ref()
            .into_iter()
            .flat_map(|f| &f.heatmap_factors);
        settings.heatmap_annotations = names
            .filter_map(|name| {
                factors
                    .iter()
                    .find(|f| f.name == *name && has_samples(settings, f))
            })
            .map(|f| {
                let (assignments, levels, name) = levels_of(settings, f);
                QuickFactor {
                    name,
                    levels,
                    assignments,
                }
            })
            .collect();
    }
}

/// Resolve the options against the samples of a newly made plot request.
pub fn apply_factors_all(requests: &mut [QuickRequest], factors: &[QuickFactor]) {
    for request in requests {
        if let QuickRequest::Plot { plot, settings, .. } = request {
            apply_plot_factors(*plot, settings, factors);
        }
    }
}

/// The figure saved as `file` in `step`, and the request that drew it.
pub fn figure_request<'a>(
    analysis: &'a GuidedAnalysis,
    id: GuidedStepId,
    file: &str,
) -> Option<(&'a GuidedFigure, &'a QuickRequest)> {
    let step = step(analysis, id)?;
    let figure = step.figures.iter().find(|f| f.file == file)?;
    let request = step
        .requests
        .iter()
        .find(|r| sandhill_proto::draws_figure(r, figure))?;
    Some((figure, request))
}

/// Whether `recorded` draws the same figure as `drawn`: the same kind and
/// table, and for a figure saved from the Signal the same name.
pub fn same_request(recorded: &QuickRequest, drawn: &QuickRequest) -> bool {
    let QuickRequest::Plot {
        plot,
        table,
        settings,
        ..
    } = drawn
    else {
        return false;
    };
    let label = sandhill_proto::figure_label(*plot, settings).unwrap_or_default();
    sandhill_proto::draws(recorded, *plot, table, &label)
}

/// Whether the figure the panel opened on is still recorded as it was:
/// the same request, its settings unchanged but for the options. A step
/// run again, or new cutoffs, make Keep refuse.
pub fn still_current(analysis: &GuidedAnalysis, panel: &Panel) -> bool {
    figure_request(analysis, panel.step, &panel.file).is_some_and(|(_, request)| {
        let QuickRequest::Plot {
            plot,
            table,
            settings,
            ..
        } = request
        else {
            return false;
        };
        let mut plain = (**settings).clone();
        plain.figure = None;
        plain.colours = None;
        plain.label_beyond_threshold = panel.settings.label_beyond_threshold;
        *plot == panel.plot && *table == panel.table && plain == panel.settings
    })
}

/// Whether a saved figure has options, and they are the user's own.
pub fn figure_has_options(analysis: &GuidedAnalysis, id: GuidedStepId, file: &str) -> Option<bool> {
    if !super::slides_report(analysis) {
        return None;
    }
    let (_, request) = figure_request(analysis, id, file)?;
    let QuickRequest::Plot { plot, settings, .. } = request else {
        return None;
    };
    figure_options(*plot)?;
    Some(QuickFigure::is_own(*plot, settings) || settings.label_beyond_threshold == Some(false))
}

/// The project's colours: its own, else Sandhill's.
pub fn project_colours(analysis: &GuidedAnalysis) -> QuickColours {
    analysis.figure_colours.clone().unwrap_or_default()
}

/// Keep: the figure's request records the options and colours it was
/// drawn with, its picture is the kept file, the project takes the
/// colours, and the Report is out of date. Nothing else changes: not the
/// step's other figures, its counts or its sentence.
pub fn apply_keep(analysis: &mut GuidedAnalysis, panel: &Panel, kept: &str) {
    apply_settings(analysis, panel);
    if let Some(step) = step_mut(analysis, panel.step)
        && !step.figures.iter().any(|f| f.file == kept)
    {
        let mut figures = step.figures.clone();
        figures.push(GuidedFigure {
            file: kept.to_string(),
            label: panel.label.clone(),
            plot: Some(panel.plot),
            table: Some(panel.table.clone()),
        });
        step.set_figures(figures);
    }
    report_out_of_date(analysis);
}

fn apply_settings(analysis: &mut GuidedAnalysis, panel: &Panel) {
    if panel.colours != QuickColours::sandhill() || analysis.figure_colours.is_some() {
        analysis.figure_colours = Some(panel.colours.clone());
    }
    if let Some(step) = step_mut(analysis, panel.step) {
        for request in &mut step.requests {
            if sandhill_proto::draws(request, panel.plot, &panel.table, &panel.label)
                && let QuickRequest::Plot { settings, .. } = request
            {
                settings.figure = Some(panel.figure.clone());
                settings.colours = Some(panel.colours.clone());
                settings.label_beyond_threshold = panel.label_rule();
                apply_plot_factors(panel.plot, settings, &panel.factors);
            }
        }
    }
}

/// Stage the kept options on a copy. Every plot of Changed then gets the
/// same cutoffs in recut, including comparisons other than the open one.
pub(super) fn prepare_cutoff_options(
    analysis: &mut GuidedAnalysis,
    panel: &Panel,
) -> Vec<(GuidedStepId, QuickRequest)> {
    let mut elsewhere = Vec::new();
    for (id, request) in redraws(analysis, panel) {
        if id == panel.step {
            if let Some(step) = step_mut(analysis, id)
                && let QuickRequest::Plot {
                    plot,
                    table,
                    settings,
                    ..
                } = &request
            {
                let label = sandhill_proto::figure_label(*plot, settings).unwrap_or_default();
                if let Some(previous) = step
                    .requests
                    .iter_mut()
                    .find(|r| sandhill_proto::draws(r, *plot, table, &label))
                {
                    *previous = request;
                }
            }
        } else {
            elsewhere.push((id, request));
        }
    }
    apply_settings(analysis, panel);
    elsewhere
}

fn report_out_of_date(analysis: &mut GuidedAnalysis) {
    if let Some(report) = step_mut(analysis, GuidedStepId::Report)
        && finished(report.status)
    {
        report.status = GuidedStatus::OutOfDate;
    }
}

/// The figures drawn again after Keep: with new colours, every other
/// figure with options in the project; with "The same for every
/// comparison's volcano", the step's other volcanoes with these options,
/// each keeping its own group names. Each comes with its step.
pub fn redraws(analysis: &GuidedAnalysis, panel: &Panel) -> Vec<(GuidedStepId, QuickRequest)> {
    let recolour = panel.colours != panel.kept_colours;
    let new_palettes = panel.colours.factor_palettes != panel.kept_colours.factor_palettes;
    let mut out = Vec::new();
    for step in &analysis.steps {
        if !finished(step.status) && step.id != panel.step {
            continue;
        }
        for request in &step.requests {
            let QuickRequest::Plot {
                plot,
                table,
                settings,
                output,
            } = request
            else {
                continue;
            };
            let shown = step
                .figures
                .iter()
                .any(|f| sandhill_proto::draws_figure(request, f));
            if (step.id == panel.step
                && sandhill_proto::draws(request, panel.plot, &panel.table, &panel.label))
                || figure_options(*plot).is_none()
                || !shown
            {
                continue;
            }
            let mut settings = settings.clone();
            let mut changed = false;
            if panel.same_for_all && step.id == panel.step && *plot == panel.plot {
                let mut figure = panel.figure.clone();
                figure.group_titles = settings
                    .figure
                    .as_ref()
                    .and_then(|f| f.group_titles.clone());
                settings.figure = Some(figure);
                settings.label_beyond_threshold = panel.label_rule();
                changed = true;
            }
            if recolour {
                settings.colours = Some(panel.colours.clone());
                if new_palettes {
                    // Older heatmaps saved only the levels visible in that
                    // comparison. Named palettes use the project's full order.
                    apply_plot_factors(*plot, &mut settings, &panel.factors);
                }
                changed = true;
            }
            if changed {
                use_current_label_rule(*plot, &mut settings);
                out.push((
                    step.id,
                    QuickRequest::Plot {
                        plot: *plot,
                        table: table.clone(),
                        settings,
                        output: output.clone(),
                    },
                ));
            }
        }
    }
    out
}

/// After a step's plot requests are made fresh (it ran again): each takes
/// the options of the earlier request for the same kind of figure and the
/// same comparison, never matched by its table's name (which holds the
/// method), and the project's colours.
pub fn carry_options(
    earlier: &[QuickRequest],
    fresh: &mut [QuickRequest],
    colours: Option<&QuickColours>,
) {
    for request in fresh {
        let QuickRequest::Plot { plot, settings, .. } = request else {
            continue;
        };
        if figure_options(*plot).is_none() {
            continue;
        }
        // A figure saved from the Signal takes its own name's options.
        let name = |s: &QuickSettings| s.signal.as_ref().map(|signal| signal.name.clone());
        let before = earlier.iter().find_map(|r| match r {
            QuickRequest::Plot {
                plot: p,
                settings: s,
                ..
            } if p == plot
                && s.comparison == settings.comparison
                && (*plot != QuickPlot::SignalView || name(s) == name(settings)) =>
            {
                Some(s)
            }
            _ => None,
        });
        if let Some(before) = before {
            settings.figure = before.figure.clone();
            settings.label_beyond_threshold = before.label_beyond_threshold;
        }
        if let Some(colours) = colours {
            settings.colours = Some(colours.clone());
        }
    }
}

/// A number typed for an axis: empty (or not a positive number) is
/// automatic.
fn limit(text: &str) -> Option<f64> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n > 0.0)
}

/// A title typed: `None` when empty.
fn typed(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

static OPENED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl Workbench {
    /// Options… under a figure: its options in its step, drawn at once
    /// with the code of today (an older picture can differ a little).
    pub fn figure_options_open(&self, id: GuidedStepId, file: &str) {
        let Some(analysis) = self.guided_analysis() else {
            return;
        };
        let Some((figure, request)) = figure_request(&analysis, id, file) else {
            return;
        };
        let QuickRequest::Plot {
            plot,
            table,
            settings,
            ..
        } = request
        else {
            return;
        };
        let mut drawn = QuickFigure::drawn(*plot, settings);
        if figure_options(*plot)
            .is_some_and(|options| options.contains(&FigureOption::HeatmapFactors))
        {
            use_heatmap_options(&mut drawn);
        }
        let mut plain = (**settings).clone();
        plain.figure = None;
        plain.colours = None;
        let colours = project_colours(&analysis);
        let panel = Panel {
            opened: OPENED.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            step: id,
            plot: *plot,
            table: table.clone(),
            file: figure.file.clone(),
            label: figure.label.clone(),
            comparison: settings.comparison.as_ref().map(comparison_label),
            settings: plain,
            cutoffs: settings.cutoffs,
            figure: drawn.clone(),
            colours: colours.clone(),
            kept_colours: colours,
            preview: None,
            generation: 1,
            drawn: None,
            drawing: None,
            waiting: false,
            note: None,
            not_found: Vec::new(),
            unnamed: Vec::new(),
            no_changed: Vec::new(),
            same_for_all: false,
            keep_asked: false,
            preview_asked: false,
            keeping: false,
            other_colour: None,
            factors: self
                .with_quick_untracked(|q| crate::quick::factors(&q.card).to_vec())
                .unwrap_or_default(),
        };
        // The fields and the panel in one turn, so the dialog is drawn
        // once (a region drawn twice in a turn is made anew: nsh #6188).
        batch(|| {
            self.figure_inputs_from(&drawn);
            if panel.edits_cutoffs() {
                self.with_quick_untracked(|q| {
                    if let Some(i) = q.inputs {
                        i.figure_padj_cutoff.set(panel.cutoffs.padj.to_string());
                        i.figure_lfc_cutoff.set(panel.cutoffs.lfc.to_string());
                    }
                });
            }
            self.guide.options.set(Some(panel));
        });
        self.figure_options_draw_when_free(1);
    }

    /// The typed fields as the options have them.
    fn figure_inputs_from(&self, figure: &QuickFigure) {
        let number = |n: Option<f64>| n.map(|n| format!("{n}")).unwrap_or_default();
        let (up, down) = figure
            .group_titles
            .clone()
            .or_else(|| figure.panel_titles.clone())
            .unwrap_or_default();
        let values = [
            figure.label_genes.join(", "),
            number(figure.fold_change_limit),
            number(figure.significance_limit),
            up,
            down,
            figure.title.clone().unwrap_or_default(),
            number(figure.scale_limit),
        ];
        self.with_quick_untracked(|q| {
            if let Some(inputs) = q.inputs {
                for (signal, value) in [
                    inputs.figure_genes,
                    inputs.figure_fold,
                    inputs.figure_significance,
                    inputs.figure_up,
                    inputs.figure_down,
                    inputs.figure_title,
                    inputs.figure_scale,
                ]
                .into_iter()
                .zip(values)
                {
                    signal.set(value);
                }
                inputs.figure_colour.set(String::new());
            }
        });
    }

    /// Changes the panel's options or colours. Nothing is drawn: Preview
    /// draws them, Keep draws them and saves them (Juanjose, 2026-12-15:
    /// "在option里修改火山图或者其他图的参数会立即应用").
    pub fn figure_options_change(&self, change: impl FnOnce(&mut Panel)) {
        self.guide.options.update(|o| {
            if let Some(panel) = o.as_mut() {
                change(panel);
                panel.generation += 1;
            }
        });
    }

    /// Preview: the typed fields read, and the options drawn in the dialog
    /// when they changed since the picture it shows.
    pub fn figure_options_preview(&self) {
        self.figure_options_read_typed();
        let Some(panel) = self.guide.options.get_untracked() else {
            return;
        };
        if panel.keeping || panel.drawn == Some(panel.generation) {
            return;
        }
        if panel.drawing.is_some() {
            // Drawn when the drawing in flight ends.
            self.guide.options.update(|o| {
                if let Some(p) = o.as_mut() {
                    p.preview_asked = true;
                }
            });
            return;
        }
        self.figure_options_draw_when_free(panel.generation);
    }

    /// The typed fields into the panel's options (read only by Preview,
    /// Keep and the check aid: typing draws nothing); whether they changed.
    fn figure_options_read_typed(&self) -> bool {
        let read = |pick: fn(&crate::quick::Inputs) -> Signal<String>| self.quick_input(pick);
        let genes = parse_names(&read(|i| i.figure_genes));
        let fold = limit(&read(|i| i.figure_fold));
        let significance = limit(&read(|i| i.figure_significance));
        let up = read(|i| i.figure_up).trim().to_string();
        let down = read(|i| i.figure_down).trim().to_string();
        let title = typed(&read(|i| i.figure_title));
        let scale = limit(&read(|i| i.figure_scale));
        let padj_cutoff = read(|i| i.figure_padj_cutoff);
        let lfc_cutoff = read(|i| i.figure_lfc_cutoff);
        let mut generation = None;
        self.guide.options.update(|o| {
            let Some(panel) = o.as_mut() else {
                return;
            };
            let mut figure = panel.figure.clone();
            figure.label_genes = genes;
            figure.fold_change_limit = fold;
            figure.significance_limit = significance;
            if panel.has(FigureOption::GroupTitles) {
                figure.group_titles = Some((up, down));
            } else if panel.has(FigureOption::PanelTitles) {
                // Both empty: Sandhill's titles.
                figure.panel_titles = (!up.is_empty() || !down.is_empty()).then_some((up, down));
            }
            if panel.has(FigureOption::Title) {
                figure.title = title;
            }
            if panel.has(FigureOption::ScaleLimit) {
                figure.scale_limit = scale;
            }
            let cutoffs = if panel.edits_cutoffs() {
                crate::quick::view::typed_cutoffs(
                    &padj_cutoff,
                    &lfc_cutoff,
                    panel.settings.cutoffs,
                    panel.settings.omnibus,
                )
            } else {
                panel.cutoffs
            };
            if figure != panel.figure || cutoffs != panel.cutoffs {
                panel.figure = figure;
                panel.cutoffs = cutoffs;
                panel.generation += 1;
                generation = Some(panel.generation);
            }
        });
        generation.is_some()
    }

    /// Draws `generation` once R is free, unless a newer change came.
    fn figure_options_draw_when_free(&self, generation: u64) {
        let wb = self.clone();
        self.task(async move {
            loop {
                let open = wb.guide.options.get_untracked();
                let state = wb
                    .with_quick_untracked(|q| {
                        let panel = open.as_ref()?;
                        Some((
                            panel.generation,
                            panel.drawing,
                            q.busy.is_some() || q.guide_draft.is_some() || q.loaded_in.is_none(),
                        ))
                    })
                    .flatten();
                let Some((newest, drawing, busy)) = state else {
                    return;
                };
                if newest != generation || drawing.is_some() {
                    // A newer change draws itself; a drawing in flight
                    // draws the newest when it ends.
                    return;
                }
                if !busy {
                    break;
                }
                wb.guide.options.update(|o| {
                    if let Some(panel) = o.as_mut() {
                        panel.waiting = true;
                    }
                });
                timer(WAIT).await;
            }
            wb.figure_options_draw();
        });
    }

    /// Draws the panel's newest options into the preview.
    fn figure_options_draw(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some((session, panel)) = self
            .with_quick_untracked(|q| {
                Some((q.loaded_in.clone()?, self.guide.options.get_untracked()?))
            })
            .flatten()
        else {
            return;
        };
        let generation = panel.generation;
        self.guide.options.update(|o| {
            if let Some(p) = o.as_mut() {
                p.drawing = Some(generation);
                p.waiting = false;
            }
        });
        let call = daemon.call::<QuickResult>(Call::GuidedFigureDraw {
            session,
            project: project.clone(),
            step: panel.step,
            request: panel.request(),
        });
        let wb = self.clone();
        self.task(async move {
            let outcome = match call.await {
                Ok(result) => match result.figures.first() {
                    Some(figure) => match figures::preview_path(&project, &figure.file) {
                        Some(path) => match figures::read_picture(&daemon, path).await {
                            Ok(url) => Ok((url, result)),
                            Err(why) => Err(why.to_string()),
                        },
                        None => Err("The preview isn't where Sandhill draws previews.".into()),
                    },
                    None => Err(result
                        .sentence
                        .or(result.problem.map(|p| p.message))
                        .unwrap_or_else(|| "R drew nothing with these options.".into())),
                },
                Err(err) => Err(format!("{err:#}")),
            };
            let mut again = None;
            let mut keep = false;
            wb.guide.options.update(|o| {
                let Some(p) = o.as_mut().filter(|p| p.opened == panel.opened) else {
                    return;
                };
                p.drawing = None;
                match outcome {
                    Ok((url, result)) => {
                        p.preview = Some(url);
                        p.drawn = Some(generation);
                        p.note = None;
                        let names = |key: &str| -> Vec<String> {
                            result.facts[key]
                                .as_array()
                                .map(|names| {
                                    names
                                        .iter()
                                        .filter_map(|n| n.as_str().map(str::to_string))
                                        .collect()
                                })
                                .unwrap_or_default()
                        };
                        p.not_found = names("not_found");
                        p.unnamed = names("unnamed");
                        p.no_changed = names("no_changed_region");
                    }
                    Err(why) => {
                        // The last picture stays; one line says why.
                        p.drawn = Some(generation);
                        p.note = Some(why);
                    }
                }
                // Only Preview or Keep draws the newest options (Juanjose,
                // 2026-12-15): a change made during a drawing waits.
                if p.generation != generation && (p.preview_asked || p.keep_asked) {
                    p.preview_asked = false;
                    again = Some(p.generation);
                } else if p.keep_asked {
                    p.keep_asked = false;
                    keep = p.can_keep();
                }
            });
            if let Some(newest) = again {
                wb.figure_options_draw_when_free(newest);
            } else if keep {
                wb.figure_options_keep();
            }
        });
    }

    /// The check aid's `option KEY VALUE` (`guide::checks`): one option
    /// changed as its control changes it.
    pub fn figure_options_check(&self, key: &str, value: &str) -> Result<(), String> {
        let number = || {
            value
                .parse::<u32>()
                .map_err(|_| format!("not a number: {value:?}"))
        };
        let shown = || match value {
            "shown" => Ok(true),
            "hidden" => Ok(false),
            _ => Err(format!("shown or hidden, not {value:?}")),
        };
        let swatch = |name: &str| match name {
            "higher" => Ok(Swatch::Higher),
            "lower" => Ok(Swatch::Lower),
            "unchanged" => Ok(Swatch::Unchanged),
            group => group
                .strip_prefix("group-")
                .and_then(|n| n.parse().ok())
                .map(Swatch::Group)
                .ok_or(format!("no swatch {group:?}")),
        };
        let typed = |pick: fn(&crate::quick::Inputs) -> Signal<String>| {
            self.with_quick_untracked(|q| q.inputs.map(|i| pick(&i).set(value.to_string())));
            self.figure_options_read_typed();
        };
        match key {
            "padj-cutoff" => typed(|i| i.figure_padj_cutoff),
            "fold-change-cutoff" => typed(|i| i.figure_lfc_cutoff),
            "scheme" => {
                let scheme = match value {
                    "sandhill" => sandhill_proto::QuickColourScheme::Sandhill,
                    "colour-blind" => sandhill_proto::QuickColourScheme::ColourBlind,
                    "own" => sandhill_proto::QuickColourScheme::Own,
                    _ => return Err(format!("no scheme {value:?}")),
                };
                self.figure_options_change(move |p| p.colours.set_scheme(scheme));
            }
            "colour" => {
                let (which, code) = value.split_once(' ').ok_or("colour WHICH CODE")?;
                let swatch = swatch(which)?;
                let code = sandhill_proto::parse_colour(code)
                    .map(|c| c.hex())
                    .or_else(|| {
                        sandhill_proto::NAMED_COLOURS
                            .iter()
                            .find(|(_, name, _)| name.eq_ignore_ascii_case(code))
                            .map(|(_, _, c)| (*c).to_string())
                    })
                    .ok_or(format!("no colour {code:?}"))?;
                self.figure_options_change(move |p| {
                    let groups: Vec<_> = p
                        .group_swatches()
                        .into_iter()
                        .map(|(name, _)| name)
                        .collect();
                    view::set_colour(&mut p.colours, swatch, &code, &groups);
                });
            }
            "other" => {
                let swatch = swatch(value)?;
                self.guide.options.update(|o| {
                    if let Some(p) = o.as_mut() {
                        p.other_colour = Some(swatch);
                    }
                });
            }
            "labelled" => {
                let n = number()?;
                self.figure_options_change(move |p| p.figure.labelled = Some(n));
            }
            "text" => {
                let n = f64::from(number()?);
                self.figure_options_change(move |p| p.figure.text_size = Some(n));
            }
            "dots" => {
                let dots = match value {
                    "by_average" => sandhill_proto::QuickDots::ByAverage,
                    "small" => sandhill_proto::QuickDots::Small,
                    "medium" => sandhill_proto::QuickDots::Medium,
                    "large" => sandhill_proto::QuickDots::Large,
                    _ => return Err(format!("no dots {value:?}")),
                };
                self.figure_options_change(move |p| p.figure.dots = Some(dots));
            }
            "terms" => {
                let n = number()?;
                self.figure_options_change(move |p| p.figure.terms = Some(n));
            }
            "wrap" => {
                let n = number()?;
                self.figure_options_change(move |p| p.figure.wrap = Some(n));
            }
            "genes-shown" => {
                let n = number()?;
                self.figure_options_change(move |p| p.figure.genes_shown = Some(n));
            }
            "only-named-genes" => {
                let on = shown()?;
                self.figure_options_change(move |p| p.figure.only_named_genes = Some(on));
            }
            "gene-names" => {
                let on = shown()?;
                self.figure_options_change(move |p| p.figure.gene_names = Some(on));
            }
            "sample-names" => {
                let on = shown()?;
                self.figure_options_change(move |p| p.figure.sample_names = Some(on));
            }
            // Colour by… a factor, or `grouping`; Shape by… a factor, or
            // `none` (Q1363).
            "factor-palette" => {
                let (name, palette) = value
                    .rsplit_once(' ')
                    .ok_or("factor-palette FACTOR PALETTE")?;
                let palette = if palette == "project" {
                    None
                } else {
                    Some(
                        serde_json::from_value::<QuickFactorPalette>(serde_json::Value::String(
                            palette.to_owned(),
                        ))
                        .map_err(|_| format!("no factor palette {palette:?}"))?,
                    )
                };
                let name = name.to_string();
                self.figure_options_change(move |p| p.set_factor_palette(&name, palette));
            }
            "heatmap-factor" => {
                let name = value.to_owned();
                self.figure_options_change(move |p| p.toggle_heatmap_factor(&name));
            }
            "colour-by" => {
                let name = (value != "grouping").then(|| value.to_string());
                self.figure_options_change(move |p| p.figure.colour_by = name.clone());
            }
            "shape-by" => {
                let name = (value != "none").then(|| value.to_string());
                self.figure_options_change(move |p| p.figure.shape_by = name.clone());
            }
            // A Signal figure's Groups | Every sample.
            "tracks" => {
                let every = match value {
                    "groups" => false,
                    "every" => true,
                    _ => return Err(format!("groups or every, not {value:?}")),
                };
                self.figure_options_change(move |p| p.figure.every_sample = Some(every));
            }
            "same" => {
                let on = value == "on";
                self.guide.options.update(|o| {
                    if let Some(p) = o.as_mut() {
                        p.same_for_all = on;
                    }
                });
            }
            "genes" => typed(|i| i.figure_genes),
            "fold" => typed(|i| i.figure_fold),
            "significance" => typed(|i| i.figure_significance),
            "up" => typed(|i| i.figure_up),
            "down" => typed(|i| i.figure_down),
            "title" => typed(|i| i.figure_title),
            "scale" => typed(|i| i.figure_scale),
            _ => return Err(format!("no option {key:?}")),
        }
        Ok(())
    }

    /// Reset to Sandhill's: every option of this figure as Sandhill draws
    /// it; the project's colours stay (they have their own reset).
    pub fn figure_options_reset(&self) {
        let Some(sandhill) = self
            .guide
            .options
            .get_untracked()
            .map(|p| QuickFigure::sandhill(p.plot, &p.settings))
        else {
            return;
        };
        self.figure_inputs_from(&sandhill);
        self.figure_options_change(move |panel| {
            panel.figure = sandhill;
            panel.settings.label_beyond_threshold = None;
        });
    }

    /// Cancel (or Escape): the panel closes and nothing changes.
    pub fn figure_options_cancel(&self) {
        // Nothing drawn for it is kept; the page under it stays as it was.
        self.guide.options.set(None);
    }

    /// Keep: the preview becomes the figure's picture and its options are
    /// recorded; with new colours, the other figures are drawn again.
    pub fn figure_options_keep(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        // What was typed is drawn first, then kept.
        self.figure_options_read_typed();
        let Some(panel) = self.guide.options.get_untracked() else {
            return;
        };
        if panel.keeping {
            return;
        }
        if panel.busy() {
            // Kept once the newest options are drawn.
            self.guide.options.update(|o| {
                if let Some(p) = o.as_mut() {
                    p.keep_asked = true;
                }
            });
            if panel.drawing.is_none() && !panel.waiting {
                self.figure_options_draw_when_free(panel.generation);
            }
            return;
        }
        if !panel.can_keep() {
            return;
        }
        let current = self
            .with_quick_untracked(|q| {
                q.analysis
                    .as_ref()
                    .is_some_and(|a| still_current(a, &panel))
            })
            .unwrap_or(false);
        if !current {
            self.guide.options.update(|o| {
                if let Some(p) = o.as_mut() {
                    p.note = Some(
                        "The step ran again since these options opened. Cancel, then open Options… again."
                            .into(),
                    );
                }
            });
            return;
        }
        if panel.edits_cutoffs() && panel.cutoffs != panel.settings.cutoffs {
            self.guided_recut(panel.cutoffs, Some(panel));
            return;
        }
        self.guide.options.update(|o| {
            if let Some(p) = o.as_mut() {
                p.keeping = true;
                p.keep_asked = false;
            }
        });
        let call = daemon.call::<String>(Call::GuidedFigureKeep {
            project,
            step: panel.step,
            request: panel.request(),
        });
        let wb = self.clone();
        self.task(async move {
            match call.await {
                Ok(kept) => {
                    let mut again = Vec::new();
                    // One turn: the page under the dialog is drawn once,
                    // where it was scrolled to (nsh #6188).
                    batch(|| {
                        wb.guided_update(|analysis| {
                            apply_keep(analysis, &panel, &kept);
                            again = redraws(analysis, &panel);
                        });
                        wb.guide.options.set(None);
                    });
                    // The kept picture read again, the old one shown
                    // until it comes: the page stays where it was.
                    wb.refresh_guide_figures(panel.step);
                    wb.guided_redraw_figures(again);
                }
                Err(err) => wb.guide.options.update(|o| {
                    if let Some(p) = o.as_mut() {
                        p.keeping = false;
                        p.note = Some(format!("Could not keep the figure: {err:#}"));
                    }
                }),
            }
        });
    }

    /// Draws `figures` again in their steps, one after another, saying
    /// "Drawing the figures again: 2 of 3…" (a counted phase in the footer),
    /// and records each as drawn.
    pub fn guided_redraw_figures(&self, figures: Vec<(GuidedStepId, QuickRequest)>) {
        if figures.is_empty() {
            return;
        }
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some(session) = self.with_quick_untracked(|q| q.loaded_in.clone()).flatten() else {
            return;
        };
        let total = figures.len();
        let wb = self.clone();
        self.update_quick(|q| q.busy = Some(format!("Drawing the figures again: 1 of {total}…")));
        self.task(async move {
            let mut drawn = Vec::new();
            let mut failed = None;
            for (at, (id, request)) in figures.into_iter().enumerate() {
                wb.update_quick(|q| {
                    q.busy = Some(format!("Drawing the figures again: {} of {total}…", at + 1));
                    // Counted, with its thin bar, by the figures drawn
                    // (Juanjose, 2026-12-07, Q927).
                    q.phase = (total > 1).then(|| {
                        crate::quick::guided::running::Phase::new(
                            REDRAW_PHASE,
                            at as u64,
                            total as u64,
                        )
                    });
                });
                let run = daemon
                    .call::<QuickResult>(Call::QuickRun {
                        session: session.clone(),
                        project: project.clone(),
                        request: request.clone(),
                        guided_step: Some(id),
                    })
                    .await;
                match run {
                    Ok(result) if result.problem.is_none() && !result.figures.is_empty() => {
                        drawn.push((id, request));
                    }
                    Ok(result) => {
                        failed = result.sentence.or(result.problem.map(|p| p.message));
                    }
                    Err(err) => failed = Some(format!("{err:#}")),
                }
            }
            wb.guided_update(|analysis| {
                for (id, request) in &drawn {
                    if let Some(step) = step_mut(analysis, *id) {
                        for recorded in &mut step.requests {
                            if same_request(recorded, request) {
                                *recorded = request.clone();
                            }
                        }
                    }
                }
            });
            let steps: std::collections::HashSet<GuidedStepId> =
                drawn.iter().map(|(id, _)| *id).collect();
            for id in steps {
                wb.guide.figures.invalidate(id);
            }
            wb.update_quick(|q| {
                q.busy = None;
                q.error = failed;
            });
        });
    }
}
