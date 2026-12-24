//! Figures that a step's page doesn't have, or has in other colours than
//! the project's (Juanjose, 2026-12-23, phase 4 of
//! `docs/design/done/guide-background-plan.md`): a run that ended between its
//! tables and its figures leaves the first, and figures that weren't drawn
//! again after new colours stay as they were. The page names them.

use sandhill_daemon::quick::{run::saved_label, step_kept::bulk};
use sandhill_proto::{
    GuidedAnalysis, GuidedStatus, GuidedStep, QuickColours, QuickPlot, QuickRequest, QuickSettings,
    figure_options, group_names, shows_groups,
};

use super::figure_options::{project_colours, view::uses_change_colours};
use super::finished;
use super::images::words::and_list;
use crate::quick::plot_label;

/// What `step`'s page says of them, if anything.
pub fn line(analysis: &GuidedAnalysis, step: &GuidedStep) -> Option<String> {
    if !bulk(analysis.kind) {
        return None;
    }
    if finished(step.status) {
        let earlier = names(earlier_colours(analysis, step))?;
        return Some(format!(
            "Figures still in the earlier colours: {earlier}. Run the step again to draw them in \
             the project’s colours."
        ));
    }
    let left = names(missing(step))?;
    Some(format!(
        "Figures still to be drawn: {left}. Run the step again to draw them."
    ))
}

/// Each kind once, however many comparisons it is drawn for.
fn names(figures: Vec<String>) -> Option<String> {
    let mut each: Vec<&str> = Vec::new();
    for name in &figures {
        if !each.contains(&&**name) {
            each.push(name);
        }
    }
    (!each.is_empty()).then(|| and_list(&each))
}

fn plots(step: &GuidedStep) -> impl Iterator<Item = (&QuickRequest, QuickPlot, &QuickSettings)> {
    step.requests.iter().filter_map(|request| match request {
        QuickRequest::Plot { plot, settings, .. } => Some((request, *plot, &**settings)),
        _ => None,
    })
}

/// The figures of a step whose tables are saved without them.
pub fn missing(step: &GuidedStep) -> Vec<String> {
    if step.status != GuidedStatus::OutOfDate {
        return Vec::new();
    }
    let there = |request: &QuickRequest| {
        let mut figures = step.figures.iter();
        figures.any(|figure| sandhill_proto::draws_figure(request, figure))
    };
    plots(step)
        .filter(|(request, ..)| !there(request))
        .map(|(request, plot, _)| {
            saved_label(step.id, request).unwrap_or_else(|| plot_label(plot).to_owned())
        })
        .collect()
}

/// The figures of a finished step that new colours didn't reach.
pub fn earlier_colours(analysis: &GuidedAnalysis, step: &GuidedStep) -> Vec<String> {
    let project = project_colours(analysis);
    let earlier = plots(step).filter(|(_, plot, settings)| {
        figure_options(*plot).is_some() && !same_colours(*plot, settings, &project)
    });
    earlier
        .filter_map(|(request, ..)| {
            let mut figures = step.figures.iter();
            let figure = figures.find(|f| sandhill_proto::draws_figure(request, f))?;
            Some(figure.label.clone())
        })
        .collect()
}

/// Whether a figure drawn with `settings` has the colours that `project`
/// gives it: of the changes, the groups and the factors that it shows.
fn same_colours(plot: QuickPlot, settings: &QuickSettings, project: &QuickColours) -> bool {
    let drawn = settings.colours.clone().unwrap_or_default();
    let changes = |c: &QuickColours| {
        [
            &c.higher,
            &c.higher_light,
            &c.lower,
            &c.lower_light,
            &c.unchanged,
        ]
        .map(Clone::clone)
    };
    if uses_change_colours(plot) && changes(&drawn) != changes(project) {
        return false;
    }
    if !shows_groups(plot) {
        return true;
    }
    let names = group_names(settings);
    let groups = |c: &QuickColours| -> Vec<String> {
        let each = names.iter().enumerate();
        each.map(|(at, name)| c.group(name, at, names.len()))
            .collect()
    };
    let factors = settings.heatmap_annotations.iter();
    let mut factors = factors
        .map(|factor| &factor.name)
        .chain(&settings.group_name);
    groups(&drawn) == groups(project)
        && factors.all(|name| drawn.factor_palettes.get(name) == project.factor_palettes.get(name))
}

#[cfg(test)]
mod tests {
    use sandhill_proto::{GuidedFigure, QuickColourScheme};
    use serde_json::json;

    use super::*;

    fn plot(kind: QuickPlot, table: &str, colours: Option<QuickColours>) -> QuickRequest {
        QuickRequest::Plot {
            plot: kind,
            table: table.into(),
            settings: Box::new(QuickSettings {
                groups: vec![("a".into(), "Vehicle".into()), ("b".into(), "R1881".into())],
                colours,
                ..QuickSettings::default()
            }),
            output: None,
        }
    }

    fn drawn(kind: QuickPlot, table: &str) -> GuidedFigure {
        let label = match kind {
            QuickPlot::Pca => "PCA",
            QuickPlot::Volcano => "Volcano",
            _ => "MA plot",
        };
        serde_json::from_value(json!({
            "plot": kind, "table": table, "label": label,
            "file": format!("results/figures/{table}-{kind:?}.png"),
        }))
        .unwrap()
    }

    fn analysis(status: GuidedStatus) -> GuidedAnalysis {
        let mut analysis: GuidedAnalysis = serde_json::from_value(json!({
            "version": 1, "kind": "bulk-rnaseq", "name": "airway", "inputs": [],
            "steps": [{"id": "changed", "status": "not-run"}],
        }))
        .unwrap();
        analysis.steps[0].status = status;
        analysis
    }

    /// Tables without their figures: each kind of figure is named once,
    /// and only once the tables are there.
    #[test]
    fn figures_that_a_step_has_not_are_named() {
        let mut analysis = analysis(GuidedStatus::OutOfDate);
        let kinds = [QuickPlot::Volcano, QuickPlot::Ma];
        for table in ["one", "two"] {
            for kind in kinds {
                analysis.steps[0].requests.push(plot(kind, table, None));
            }
        }
        let says = |a: &GuidedAnalysis| line(a, &a.steps[0]);
        assert_eq!(
            says(&analysis).unwrap(),
            "Figures still to be drawn: Volcano and MA plot. Run the step again to draw them."
        );
        analysis.steps[0].status = GuidedStatus::NotRun;
        assert_eq!(says(&analysis), None);
        // An older result that is only out of date has its figures.
        analysis.steps[0].status = GuidedStatus::OutOfDate;
        for table in ["one", "two"] {
            for kind in kinds {
                analysis.steps[0].figures.push(drawn(kind, table));
            }
        }
        assert_eq!(says(&analysis), None);
        analysis.steps[0].figures.pop();
        assert_eq!(
            says(&analysis).unwrap(),
            "Figures still to be drawn: MA plot. Run the step again to draw them."
        );
    }

    /// New colours that a figure wasn't drawn again with, and only those
    /// that it shows.
    #[test]
    fn figures_in_earlier_colours_are_named() {
        let mut analysis = analysis(GuidedStatus::Done);
        let old = QuickColours::default();
        for kind in [QuickPlot::Volcano, QuickPlot::Pca] {
            // One from before figures had colours of their own, too.
            let colours = (kind == QuickPlot::Pca).then(|| old.clone());
            analysis.steps[0].requests.push(plot(kind, "one", colours));
            analysis.steps[0].figures.push(drawn(kind, "one"));
        }
        let names = |a: &GuidedAnalysis| earlier_colours(a, &a.steps[0]);
        assert_eq!(names(&analysis), Vec::<String>::new());
        analysis.figure_colours = Some(QuickColours::of(QuickColourScheme::ColourBlind));
        assert_eq!(names(&analysis), ["Volcano", "PCA"]);
        assert_eq!(
            line(&analysis, &analysis.steps[0]).unwrap(),
            "Figures still in the earlier colours: Volcano and PCA. Run the step again to \
             draw them in the project’s colours."
        );
        // Another group's colour, or one of the changes'.
        let mut own = old.clone();
        own.groups.push(("Untreated".into(), "#000000".into()));
        analysis.figure_colours = Some(own.clone());
        assert_eq!(names(&analysis), Vec::<String>::new());
        own.groups.push(("Vehicle".into(), "#000000".into()));
        analysis.figure_colours = Some(own);
        assert_eq!(names(&analysis), ["PCA"]);
        let mut own = old;
        own.set_higher("#112233");
        analysis.figure_colours = Some(own);
        assert_eq!(names(&analysis), ["Volcano"]);
    }
}
