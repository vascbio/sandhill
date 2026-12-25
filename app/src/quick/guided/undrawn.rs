//! Figures that a step's page doesn't have, or has in other colours than
//! the project's (Juanjose, 2026-12-23, phase 4 of
//! `docs/design/done/guide-background-plan.md`): a run that ended between its
//! tables and its figures leaves the first, and figures that weren't drawn
//! again after new colours stay as they were. The page names them, and
//! offers to draw the first from the tables that are there (Juanjose,
//! 2026-12-24), as long as these and what they were made from are as they
//! were (`step_undrawn`).

use nsh_core::prelude::*;
use sandhill_daemon::quick::{run::saved_label, step_kept::bulk, step_result, step_undrawn};
use sandhill_proto::{
    Call, GuidedAnalysis, GuidedStep, GuidedStepId, QuickColours, QuickPlot, QuickRequest,
    QuickSettings, StepRunWork, figure_options, group_names, shows_groups,
};

use super::carried::Handed;
use super::figure_options::{project_colours, view::uses_change_colours};
use super::images::words::and_list;
use super::view::Shown;
use super::{finished, running};
use crate::look;
use crate::quick::view::{gp, line, small_button};
use crate::quick::{Quick, plot_label};
use crate::welcome::widgets::Kind;
use crate::workbench::Workbench;

/// Whether the figures that `id` lacks can be drawn from its tables, as far
/// as it is known: the background program looks at the tables.
fn drawable(q: &Quick, analysis: &GuidedAnalysis, id: GuidedStepId) -> Option<bool> {
    if !step_undrawn::in_date(analysis, &q.card, id) {
        return Some(false);
    }
    Some(q.runs.drawable.as_ref()?.contains(&id))
}

/// What `step`'s page says of them, if anything; `drawable` as above.
fn says(analysis: &GuidedAnalysis, step: &GuidedStep, drawable: Option<bool>) -> Option<String> {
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
    let again = if drawable == Some(false) {
        " Run the step again to draw them."
    } else {
        ""
    };
    Some(format!("Figures still to be drawn: {left}.{again}"))
}

/// The same on the Report's page, for a step before it.
fn says_before(analysis: &GuidedAnalysis, step: &GuidedStep, drawable: bool) -> Option<String> {
    let left = names(missing(step)).filter(|_| bulk(analysis.kind))?;
    let name = step.id.label_in(analysis.kind);
    let again = if drawable {
        ""
    } else {
        " Run that step again to draw them."
    };
    Some(format!(
        "{name} still has figures to be drawn: {left}.{again}"
    ))
}

/// A line that says so, with the button that draws them where it can be.
fn with_button(s: &Shown, id: GuidedStepId, said: String, draws: bool) -> View {
    let wb = s.wb.clone();
    let button = draws.then(|| {
        small_button(DRAW, Kind::Plain, !s.busy(), move || {
            wb.guided_draw_missing(id);
        })
        .test_id("draw-missing")
    });
    let said = line(said, gp().muted)
        .max_w(|| px(look::reading_measure()))
        .test_id("figures-left");
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(look::GAP_8))
        .child(said)
        .children(button)
}

const DRAW: &str = "Draw Missing Figures";

/// What `step`'s page has of them.
pub fn on_page(s: &Shown, step: &GuidedStep) -> Vec<View> {
    let there = |id| drawable(&s.q, &s.analysis, id);
    if step.id != GuidedStepId::Report {
        let draws = there(step.id);
        let said = says(&s.analysis, step, draws);
        let draws = draws == Some(true) && !finished(step.status);
        let own = said.map(|said| with_button(s, step.id, said, draws));
        return own.into_iter().collect();
    }
    let before = s.analysis.steps.iter().filter_map(|step| {
        let draws = there(step.id);
        let said = says_before(&s.analysis, step, draws != Some(false))?;
        Some(with_button(s, step.id, said, draws == Some(true)))
    });
    before.collect()
}

/// While they are drawn, in place of the step's choices.
pub fn drawing(q: &Quick, id: GuidedStepId) -> Option<View> {
    let work = q.work.as_ref()?;
    let ours = work.step == Some(id) && work.kind == sandhill_proto::StepRunKind::Missing;
    ours.then(|| {
        let said = "The tables stay as they are while the missing figures are drawn.";
        view().child(line(said, gp().muted).test_id("figures-drawing"))
    })
}

impl Workbench {
    /// Draws the figures that `id` lacks from the tables that are there:
    /// the background program carries it, as any run.
    pub(crate) fn guided_draw_missing(&self, id: GuidedStepId) {
        let requests = self.guided_analysis().and_then(|analysis| {
            let lacks = step_undrawn::missing(step_result::step(&analysis, id)?);
            Some(lacks.into_iter().cloned().collect::<Vec<_>>())
        });
        let Some(requests) = requests.filter(|requests| !requests.is_empty()) else {
            return;
        };
        self.guided_hand_over(Handed {
            step: Some(id),
            words: format!("{}…", running::MISSING),
            requests,
            work: StepRunWork::Missing,
        });
    }

    /// Whether the missing figures of `id` can be drawn (tracked).
    pub(crate) fn guided_draws_missing(&self, id: GuidedStepId) -> bool {
        self.with_quick(|q| {
            let analysis = q.analysis.as_ref()?;
            drawable(q, analysis, id)
        })
        .flatten()
            == Some(true)
    }

    /// Asks which steps' missing figures can be drawn: when the project
    /// opens, its Guide or a step comes to the front, and a run has ended.
    pub(crate) fn guided_ask_drawable(&self) {
        let lacks = self.with_quick_untracked(|q| {
            let mut steps = q.analysis.iter().flat_map(|a| &a.steps);
            steps.any(|step| step.undrawn.is_some())
        });
        let (Some(true), Some(daemon), Some(project)) = (lacks, self.daemon(), self.project_path())
        else {
            return;
        };
        let wb = self.clone();
        self.task(async move {
            // After the saves that are on their way.
            let steps = daemon
                .call_in_order::<Vec<GuidedStepId>>(Call::DrawableFigures {
                    project: project.clone(),
                })
                .await
                .unwrap_or_else(|err| {
                    tracing::warn!("cannot ask for the figures to be drawn: {err:#}");
                    Vec::new()
                });
            if wb.project_path().as_ref() == Some(&project) {
                wb.update_quick(|q| q.runs.drawable = Some(steps));
            }
        });
    }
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
fn missing(step: &GuidedStep) -> Vec<String> {
    let names = step_undrawn::missing(step)
        .into_iter()
        .filter_map(|request| {
            let QuickRequest::Plot { plot, .. } = request else {
                return None;
            };
            Some(saved_label(step.id, request).unwrap_or_else(|| plot_label(*plot).to_owned()))
        });
    names.collect()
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
    use sandhill_proto::{GuidedFigure, GuidedStatus, QuickColourScheme};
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
        let says = |a: &GuidedAnalysis| super::says(a, &a.steps[0], Some(false));
        assert_eq!(
            says(&analysis).unwrap(),
            "Figures still to be drawn: Volcano and MA plot. Run the step again to draw them."
        );
        // The button beside it draws them; until that is known, neither.
        for drawable in [Some(true), None] {
            assert_eq!(
                super::says(&analysis, &analysis.steps[0], drawable).unwrap(),
                "Figures still to be drawn: Volcano and MA plot."
            );
        }
        let before = |drawable| says_before(&analysis, &analysis.steps[0], drawable).unwrap();
        assert_eq!(
            before(true),
            "Find changed genes still has figures to be drawn: Volcano and MA plot."
        );
        assert_eq!(
            before(false),
            "Find changed genes still has figures to be drawn: Volcano and MA plot. Run that \
             step again to draw them."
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
            says(&analysis, &analysis.steps[0], None).unwrap(),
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
