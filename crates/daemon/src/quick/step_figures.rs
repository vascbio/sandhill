//! The figures that follow a step's tables (phase 4 of
//! `docs/design/done/guide-background-plan.md`): Find changed genes' and
//! regions' for each comparison, with the Signal's
//! (`docs/design/done/genome-browser-plan.md`, section 6), and Pathways'.
//! Whoever draws them asks for the same ones, with the choices of the
//! moment Run was pressed.

use sandhill_proto::{
    GuidedAnalysis, GuidedKind, GuidedStepId, QuickCard, QuickComparison, QuickEnrichMethod,
    QuickEnrichSettings, QuickPlot, QuickRequest, QuickResult, QuickSettings, QuickSignal,
    QuickSignalTrack, SIGNAL_TOP_REGIONS, signal_tracks,
};

use super::card;
use super::figure_choices::{apply_factors_all, carry_options, use_current_label_rule};
use super::step_kept::comparison_label;
use super::step_result::{finished, step};

/// The columns Nearby genes adds to the results: the nearest gene's symbol
/// labels regions, its Ensembl ID gives Pathways its genes.
pub const NEAREST_GENE: &str = "nearest_gene";

pub fn nearby_ran(analysis: &GuidedAnalysis) -> bool {
    step(analysis, GuidedStepId::NearbyGenes).is_some_and(|s| finished(s.status))
}

/// The result plots' settings for regions: opened and closed, labelled by
/// the nearest gene.
pub fn plot_settings(settings: &mut QuickSettings, nearby: bool, kind: GuidedKind) {
    settings.regions = true;
    settings.chip = kind == GuidedKind::ChipCut;
    if nearby {
        settings.label = Some(NEAREST_GENE.into());
    }
}

/// The levels the Signal orders its groups by, as the tab does: the first
/// factor's levels that hold every track's group.
pub fn levels_for(card: &QuickCard, tracks: &[QuickSignalTrack]) -> Vec<String> {
    card::factors(card)
        .iter()
        .map(|f| f.levels.clone())
        .find(|levels| tracks.iter().all(|t| levels.contains(&t.group)))
        .unwrap_or_default()
}

/// A comparison's plot `settings` as a Signal figure's: the run's tracks,
/// the samples left out and the groups in the tab's order, with `signal`'s
/// own stretch and genes.
pub fn signal_settings(
    analysis: &GuidedAnalysis,
    card: &QuickCard,
    settings: &QuickSettings,
    signal: QuickSignal,
) -> QuickSettings {
    let (tracks, left_out) = signal_tracks(analysis);
    let mut settings = settings.clone();
    settings.figure = None;
    settings.colours = None;
    let levels = levels_for(card, &tracks);
    if !levels.is_empty() {
        settings.group_levels = levels;
    }
    settings.signal = Some(Box::new(QuickSignal {
        tracks,
        left_out,
        ..signal
    }));
    settings
}

/// The step's own picture for the comparison `table`, drawn with the
/// comparison's plot `settings`; none when the run kept no tracks.
pub fn top_request(
    analysis: &GuidedAnalysis,
    card: &QuickCard,
    table: &str,
    settings: &QuickSettings,
) -> Option<QuickRequest> {
    if signal_tracks(analysis).0.is_empty() {
        return None;
    }
    let signal = QuickSignal {
        regions: Some(SIGNAL_TOP_REGIONS),
        ..Default::default()
    };
    Some(QuickRequest::Plot {
        plot: QuickPlot::SignalTop,
        table: table.to_string(),
        settings: Box::new(signal_settings(analysis, card, settings, signal)),
        output: None,
    })
}

/// The figures saved from the Signal before the step ran again, to draw
/// again with it: each with the fresh settings of its comparison (whose
/// table can change with the method), the run's tracks, and its own
/// stretch, genes and options. A comparison that is gone takes its
/// figures with it.
pub fn carried_views(
    analysis: &GuidedAnalysis,
    card: &QuickCard,
    earlier: &[QuickRequest],
    fresh: &[QuickRequest],
) -> Vec<QuickRequest> {
    let mut out = Vec::new();
    for request in earlier {
        let QuickRequest::Plot {
            plot: QuickPlot::SignalView,
            settings,
            ..
        } = request
        else {
            continue;
        };
        let Some(signal) = settings.signal.as_deref() else {
            continue;
        };
        let Some((table, base)) = fresh.iter().find_map(|r| match r {
            QuickRequest::Plot {
                plot: QuickPlot::Volcano,
                table,
                settings: s,
                ..
            } if s.comparison == settings.comparison => Some((table, s)),
            _ => None,
        }) else {
            continue;
        };
        let mut carried = signal_settings(analysis, card, base, signal.clone());
        carried.figure.clone_from(&settings.figure);
        carried.colours = analysis.figure_colours.clone().or(settings.colours.clone());
        out.push(QuickRequest::Plot {
            plot: QuickPlot::SignalView,
            table: table.clone(),
            settings: Box::new(carried),
            output: None,
        });
    }
    out
}

/// A result's plots: the first is drawn after the run, the others are a
/// click away.
pub fn result_plots(method: QuickEnrichMethod) -> &'static [QuickPlot] {
    if method.is_gsea() {
        &[
            QuickPlot::GseaVolcano,
            QuickPlot::GseaRidge,
            QuickPlot::GseaBar,
        ]
    } else {
        &[QuickPlot::EnrichmentDot, QuickPlot::EnrichmentBar]
    }
}

/// Draws `plot` of a result, from its object (or `results/<object>.rds`
/// after a restart), titled by what it compares.
pub fn plot_request(plot: QuickPlot, settings: &QuickEnrichSettings) -> QuickRequest {
    QuickRequest::Plot {
        plot,
        table: settings.object.clone(),
        settings: Box::new(QuickSettings {
            comparison: settings.comparison.clone(),
            // Regions' panels say "More open in" (the figure's options).
            regions: settings.regions.is_some(),
            ..QuickSettings::default()
        }),
        output: None,
    }
}

/// Whether a result found terms or gene sets to plot.
pub fn found_any(result: &QuickResult) -> bool {
    ["up", "down"]
        .into_iter()
        .any(|side| result.facts[side].as_u64().is_some_and(|n| n > 0))
}

/// Find changed genes' or regions' figures, for each of the results
/// `tables` on the `card`. `earlier` are the requests the step had before
/// this run, whose figures' options these take over; so are the figures
/// saved from the Signal, drawn again with the step.
pub fn changed_figures(
    analysis: &GuidedAnalysis,
    card: &QuickCard,
    earlier: &[QuickRequest],
    tables: &[String],
) -> Vec<QuickRequest> {
    let regions = analysis.kind.peaks();
    let mut figures = Vec::new();
    for table in tables {
        let Some(card_table) = card.tables.iter().find(|t| t.name == *table) else {
            continue;
        };
        let mut settings = card::settings(card, card_table, "");
        // Regions: the MA plot first, said as opened and closed.
        let order = if regions {
            plot_settings(&mut settings, nearby_ran(analysis), analysis.kind);
            [QuickPlot::Ma, QuickPlot::Volcano, QuickPlot::ResultsHeatmap]
        } else {
            [QuickPlot::Volcano, QuickPlot::Ma, QuickPlot::ResultsHeatmap]
        };
        for plot in order {
            if plot == QuickPlot::Ma && settings.mean.is_none() {
                continue;
            }
            figures.push(QuickRequest::Plot {
                plot,
                settings: Box::new(settings.clone()),
                table: table.clone(),
                output: None,
            });
        }
        // Regions: the signal at the most changed ones, from the run's
        // tracks (genome-browser-plan, section 6).
        if regions {
            figures.extend(top_request(analysis, card, table, &settings));
        }
    }
    carry_options(earlier, &mut figures, analysis.figure_colours.as_ref());
    figures.extend(carried_views(analysis, card, earlier, &figures));
    apply_factors_all(&mut figures, card::factors(card));
    label_as_now(&mut figures);
    figures
}

/// Pathways' figures: each result's that found terms or gene sets.
pub fn pathway_figures(
    analysis: &GuidedAnalysis,
    earlier: &[QuickRequest],
    requests: &[QuickRequest],
    results: &[QuickResult],
) -> Vec<QuickRequest> {
    let mut figures = Vec::new();
    for (request, result) in requests.iter().zip(results) {
        if let QuickRequest::Enrich { settings, .. } = request
            && found_any(result)
        {
            let plots = result_plots(settings.choices.method);
            figures.extend(plots.iter().map(|&plot| plot_request(plot, settings)));
        }
    }
    carry_options(earlier, &mut figures, analysis.figure_colours.as_ref());
    label_as_now(&mut figures);
    figures
}

/// Which genes a volcano or MA plot names, for figures from before that
/// could be chosen.
pub fn label_as_now(figures: &mut [QuickRequest]) {
    for request in figures {
        if let QuickRequest::Plot { plot, settings, .. } = request {
            use_current_label_rule(*plot, settings);
        }
    }
}

/// What a figure shows: "GBM vs control", or its table's name.
pub fn shows(request: &QuickRequest) -> String {
    let QuickRequest::Plot {
        table, settings, ..
    } = request
    else {
        return String::new();
    };
    let comparison: Option<&QuickComparison> = settings.comparison.as_ref();
    comparison.map_or_else(|| table.clone(), comparison_label)
}
