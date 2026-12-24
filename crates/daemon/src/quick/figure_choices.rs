//! What a Guide's figure is drawn with beside its table
//! (`docs/design/figure-options-plan.md`): the options its earlier picture
//! had, the project's colours and the samples' factors. The windows ask
//! with these, and the background program when it goes on from a step's
//! tables to its figures (`step_figures`).

use sandhill_proto::{
    FigureOption, QuickColours, QuickFactor, QuickFigure, QuickPlot, QuickRequest, QuickSettings,
    figure_options,
};

use super::card::apply_colour;

pub fn use_current_label_rule(plot: QuickPlot, settings: &mut QuickSettings) {
    if matches!(plot, QuickPlot::Volcano | QuickPlot::Ma) && !settings.regions {
        settings.label_beyond_threshold.get_or_insert(true);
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

pub fn has_samples(settings: &QuickSettings, factor: &QuickFactor) -> bool {
    factor
        .assignments
        .iter()
        .any(|(sample, _)| settings.samples.contains(sample))
}

pub fn use_heatmap_options(figure: &mut QuickFigure) {
    // A previously saved correlation plot had a single Colour by choice.
    if let Some(name) = figure.colour_by.take()
        && figure.heatmap_factors.is_empty()
    {
        figure.heatmap_factors.push(name);
    }
}

pub fn apply_plot_factors(plot: QuickPlot, settings: &mut QuickSettings, factors: &[QuickFactor]) {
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
            apply_colour(settings, grouping);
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
