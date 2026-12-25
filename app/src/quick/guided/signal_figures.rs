//! The Signal's figures kept with Find changed regions (phase 3 of
//! `docs/design/done/genome-browser-plan.md`, section 6; Juanjose, 2026-12-07,
//! Q944): the step's own picture, the signal at the most changed regions,
//! drawn with the step's other figures; and the figures saved from the
//! Signal tab with Save as Figure, each named after what it shows ("Signal
//! at KLK3"), drawn again when the step runs again or takes new cutoffs,
//! and removed from the step on request. R draws them all from the run's
//! bigWig tracks; the report, the slides and the scripts place them as
//! the step's other figures.

use std::time::Duration;

use nsh_core::prelude::*;
use sandhill_proto::{
    GuidedAnalysis, GuidedFigure, GuidedStepId, QuickCard, QuickFigure, QuickPlot, QuickRequest,
    QuickSettings, QuickSignal, SignalGene, SignalPlace, StepRunWork,
};

use super::carried::Handed;
use super::figure_options::project_colours;
use super::{finished, report_out_of_date, step, step_mut};
use crate::guide::figures::{self, Thumbnail};
use crate::quick::Quick;
use crate::workbench::Workbench;
use sandhill_daemon::quick::step_figures::{signal_settings, top_request};

/// How often a figure waiting for R looks whether R is free.
const WAIT: Duration = Duration::from_millis(400);

/// The first comparison's table and plot settings, which a figure saved
/// from the Signal is drawn with (the Signal's list is that comparison's):
/// none until Find changed regions has run.
pub fn view_base(analysis: &GuidedAnalysis) -> Option<(String, QuickSettings)> {
    let changed = step(analysis, GuidedStepId::Changed).filter(|s| finished(s.status))?;
    let first = changed.requests.iter().find_map(|r| match r {
        QuickRequest::Differential { settings, .. } => settings.outputs.first(),
        _ => None,
    })?;
    changed.requests.iter().find_map(|r| match r {
        QuickRequest::Plot {
            plot: QuickPlot::Volcano,
            table,
            settings,
            ..
        } if *table == first.name => Some((table.clone(), (**settings).clone())),
        _ => None,
    })
}

/// What Save as Figure saves: the stretch on screen as the tab shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedView {
    /// "KLK3", or the place.
    pub name: String,
    pub place: SignalPlace,
    /// Each sample's track under its group.
    pub every: bool,
    pub genes: Vec<SignalGene>,
    pub annotation: String,
    pub genome: String,
}

/// The request that draws `view` for the analysis, with the project's
/// colours: none until Find changed regions has run.
pub fn view_request(
    analysis: &GuidedAnalysis,
    card: &QuickCard,
    view: &SavedView,
) -> Option<QuickRequest> {
    let (table, base) = view_base(analysis)?;
    let signal = QuickSignal {
        name: view.name.clone(),
        place: Some(view.place.clone()),
        genes: view.genes.clone(),
        annotation: view.annotation.clone(),
        genome: view.genome.clone(),
        ..Default::default()
    };
    let mut settings = signal_settings(analysis, card, &base, signal);
    settings.figure = Some(QuickFigure {
        every_sample: Some(view.every),
        ..Default::default()
    });
    settings.colours = Some(project_colours(analysis));
    Some(QuickRequest::Plot {
        plot: QuickPlot::SignalView,
        table,
        settings: Box::new(settings),
        output: None,
    })
}

/// Remove: a figure saved from the Signal leaves the step, and so the
/// report, the slides and the scripts once written again; its picture
/// stays in `results/figures/`. Whether there was one.
pub fn remove_view(analysis: &mut GuidedAnalysis, file: &str) -> bool {
    let Some(step) = step_mut(analysis, GuidedStepId::Changed) else {
        return false;
    };
    let Some(figure) = step
        .figures
        .iter()
        .find(|f| f.file == file && f.plot == Some(QuickPlot::SignalView))
        .cloned()
    else {
        return false;
    };
    step.requests
        .retain(|r| !sandhill_proto::draws_figure(r, &figure));
    let figures = step
        .figures
        .iter()
        .filter(|f| f.file != file)
        .cloned()
        .collect();
    step.set_figures(figures);
    report_out_of_date(analysis);
    true
}

/// The figures saved from the Signal, in the order saved.
pub fn saved_views(analysis: &GuidedAnalysis) -> Vec<GuidedFigure> {
    step(analysis, GuidedStepId::Changed)
        .map(|s| {
            s.figures
                .iter()
                .filter(|f| f.plot == Some(QuickPlot::SignalView))
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// A figure that the Signal tab asked for, until it is there.
#[derive(Debug, Clone, PartialEq)]
pub struct Asked {
    /// It opens in the plot window.
    pub open: bool,
}

/// Where a figure drawn on its own is, as the Signal tab says it.
#[derive(Debug, Clone, PartialEq)]
pub enum Saving {
    Waiting(String),
    Drawing(String),
    Failed(String),
}

/// What a figure drawn on its own does about the analysis's R.
#[derive(Debug, PartialEq)]
enum Turn {
    Draws,
    /// It waits for R, which is to do this first.
    Waits(&'static str),
    /// R has stopped or couldn't start: there is nothing to wait for.
    Never,
}

fn turn(q: &Quick) -> Turn {
    let busy = q.busy.is_some() || q.guide_draft.is_some();
    match (q.loaded_in.is_some(), busy) {
        (true, false) => Turn::Draws,
        (true, true) => Turn::Waits("finish what it is doing"),
        // Its project was just opened: R starts once the card is read, and
        // the Signal can be there before it.
        (false, _) if busy || !q.card_read => Turn::Waits("start"),
        (false, _) => Turn::Never,
    }
}

impl Workbench {
    /// Whether Save as Figure can draw: Find changed regions has run, and
    /// why not when it can't.
    pub fn signal_figure_blocked(&self) -> Option<&'static str> {
        let ready = self
            .with_quick(|q| q.analysis.as_ref().and_then(view_base).is_some())
            .unwrap_or(false);
        (!ready).then_some("Find changed regions first: the figure is kept with that step.")
    }

    /// Save as Figure in the Signal tab: R draws the stretch on screen,
    /// with the tab's tracks, in the project's colours; the figure is kept
    /// with Find changed regions ("Signal at KLK3", replacing one of the
    /// same name) and opens in the plot window, where Save draws it at a
    /// paper's size.
    pub fn signal_save_figure(&self, view: SavedView) {
        let request = self
            .with_quick_untracked(|q| {
                let analysis = q.analysis.as_ref()?;
                view_request(analysis, &q.card, &view)
            })
            .flatten();
        let Some(request) = request else {
            self.signal.inner().saving.set(Some(Saving::Failed(
                "Find changed regions first: the figure is kept with that step.".into(),
            )));
            return;
        };
        let label = sandhill_proto::signal_label(&view.name);
        self.guided_draw_one(request, label, true);
    }

    /// Draws the step's own picture for the comparison `table` when it has
    /// none (an analysis from before it), and keeps it.
    pub fn guided_draw_signal_top(&self, table: &str) {
        let request = self
            .with_quick_untracked(|q| {
                let analysis = q.analysis.as_ref()?;
                let changed = step(analysis, GuidedStepId::Changed)?;
                let settings = changed.requests.iter().find_map(|r| match r {
                    QuickRequest::Plot {
                        plot: QuickPlot::Volcano,
                        table: t,
                        settings,
                        ..
                    } if t == table => Some(settings.clone()),
                    _ => None,
                })?;
                let mut request = top_request(analysis, &q.card, table, &settings)?;
                if let QuickRequest::Plot { settings, .. } = &mut request {
                    settings.colours = Some(project_colours(analysis));
                }
                Some(request)
            })
            .flatten();
        if let Some(request) = request {
            self.guided_draw_one(request, sandhill_proto::SIGNAL_TOP_LABEL.to_string(), false);
        }
    }

    /// Draws one figure of Find changed regions once R is free, keeps it
    /// with the step, and with `open` opens it in the plot window.
    fn guided_draw_one(&self, request: QuickRequest, label: String, open: bool) {
        let (wb, project) = (self.clone(), self.project_path());
        self.task(async move {
            // R may be running a step, or starting: the figure waits its
            // turn. Without an R session there is nothing to wait for: it
            // says so, and the button can be pressed again.
            loop {
                if wb.project_path() != project {
                    // The words, and the button they dim, are the tab's in
                    // every project.
                    wb.signal.inner().saving.set(None);
                    return;
                }
                let first = match wb.with_quick_untracked(turn).unwrap_or(Turn::Never) {
                    Turn::Draws => break,
                    Turn::Waits(first) => first,
                    Turn::Never => {
                        wb.signal.inner().saving.set(Some(Saving::Failed(format!(
                            "{label} needs the analysis's R, which hasn't started. Open the Guide, then save again."
                        ))));
                        return;
                    }
                };
                wb.signal.inner().saving.set(Some(Saving::Waiting(format!(
                    "{label} waits for R to {first}…"
                ))));
                timer(WAIT).await;
            }
            wb.signal
                .inner()
                .saving
                .set(Some(Saving::Drawing(format!("Drawing {label} in R…"))));
            let words = format!("Drawing {label}…");
            wb.update_quick(|q| q.runs.figure = Some(Asked { open }));
            wb.guided_hand_over(Handed {
                step: None,
                words,
                requests: vec![request],
                work: StepRunWork::Figure,
            });
        });
    }

    /// The figure `file` is kept with Find changed regions: shown where it
    /// was asked for.
    pub(super) fn guided_view_drawn(&self, file: &str) {
        let Some(asked) = self.guided_asked_figure() else {
            return;
        };
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let (wb, file) = (self.clone(), file.to_string());
        self.task(async move {
            // The picture first, also in place of one of the same name: the
            // plot window shows only one that was read.
            let picture = match figures::figure_path(&project, &file) {
                Some(path) => figures::read_picture(&daemon, path).await.ok(),
                None => None,
            };
            if wb.project_path().as_ref() != Some(&project) {
                return;
            }
            wb.guide.figures.steps.update(|steps| {
                let entry = steps.entry(GuidedStepId::Changed).or_default();
                match picture {
                    Some(url) => entry.insert(file.clone(), Thumbnail::Ready(url, None)),
                    None => entry.remove(&file),
                };
            });
            wb.signal.inner().saving.set(None);
            if asked.open {
                wb.open_guide_figure(GuidedStepId::Changed, &file);
            }
        });
    }

    /// Remove… under a figure saved from the Signal: asked in its row.
    pub fn guided_ask_remove_view(&self, file: Option<String>) {
        self.update_quick(|q| q.removing_figure = file);
    }

    /// The figure leaves the step; its picture stays on disk.
    pub fn guided_remove_view(&self, file: &str) {
        self.update_quick(|q| q.removing_figure = None);
        self.guided_update(|analysis| {
            remove_view(analysis, file);
        });
    }
}

#[cfg(test)]
mod tests {
    use sandhill_daemon::quick::step_figures::{self, carried_views};
    use sandhill_daemon::quick::step_kept::add_figure;

    use super::*;
    use sandhill_proto::{
        GuidedKind, GuidedLanguage, GuidedStatus, GuidedStep, QuickComparison, QuickDeOutput,
        QuickDeSettings,
    };

    #[test]
    fn a_figure_waits_for_r_to_start_and_says_when_there_is_none() {
        // Its project was just opened: the card is read, then R starts, and
        // then it reads the tables.
        let mut q = Quick::default();
        assert_eq!(turn(&q), Turn::Waits("start"));
        q.card_read = true;
        q.busy = Some("Starting R…".into());
        assert_eq!(turn(&q), Turn::Waits("start"));
        q.loaded_in = Some("guide-r".into());
        q.busy = Some("Reading your tables…".into());
        assert_eq!(turn(&q), Turn::Waits("finish what it is doing"));
        q.busy = None;
        assert_eq!(turn(&q), Turn::Draws);
        // R didn't start, or stopped.
        q.loaded_in = None;
        assert_eq!(turn(&q), Turn::Never);
    }

    fn comparison(higher: &str) -> QuickComparison {
        QuickComparison {
            higher: higher.into(),
            lower: "Vehicle".into(),
        }
    }

    fn plot(plot: QuickPlot, table: &str, higher: &str) -> QuickRequest {
        QuickRequest::Plot {
            plot,
            table: table.into(),
            settings: Box::new(QuickSettings {
                comparison: Some(comparison(higher)),
                regions: true,
                ..Default::default()
            }),
            output: None,
        }
    }

    fn analysis() -> GuidedAnalysis {
        let mut changed = GuidedStep::new(GuidedStepId::Changed);
        changed.status = GuidedStatus::Done;
        let differential: QuickDeSettings = serde_json::from_value(serde_json::json!({
            "method": "deseq2",
            "design": {"formula": "~ condition", "factors": []},
            "gene": "region",
            "samples": [],
            "outputs": [{"name": "regions_deseq2_R1881_vs_Vehicle",
                         "comparison": {"higher": "R1881", "lower": "Vehicle"},
                         "contrast": {"kind": "levels", "factor": "condition",
                                      "higher": "R1881", "lower": "Vehicle"}}],
            "normalized": "regions_deseq2_normalized",
            "directory": "results"
        }))
        .unwrap();
        let _: &QuickDeOutput = &differential.outputs[0];
        changed.requests = vec![
            QuickRequest::Differential {
                table: "region_counts".into(),
                settings: Box::new(differential),
            },
            plot(
                QuickPlot::Volcano,
                "regions_deseq2_R1881_vs_Vehicle",
                "R1881",
            ),
        ];
        let mut report = GuidedStep::new(GuidedStepId::Report);
        report.status = GuidedStatus::Done;
        GuidedAnalysis {
            version: 1,
            kind: GuidedKind::BulkAtacseq,
            language: GuidedLanguage::R,
            name: "LNCaP".into(),
            inputs: Vec::new(),
            reads: None,
            imaging: None,
            qpcr: None,
            blots: None,
            geo_symbol_package: None,
            steps: vec![changed, report],
            report_file: None,
            report_sha256: None,
            design: None,
            figure_colours: None,
        }
    }

    fn view(name: &str) -> SavedView {
        SavedView {
            name: name.into(),
            place: SignalPlace {
                chromosome: "chr19".into(),
                start: 50_840_000,
                end: 50_884_000,
                detail: 32,
            },
            every: true,
            genes: Vec::new(),
            annotation: "GENCODE 50".into(),
            genome: "GRCh38".into(),
        }
    }

    fn drawn(request: &QuickRequest, file: &str) -> GuidedFigure {
        let QuickRequest::Plot {
            plot,
            table,
            settings,
            ..
        } = request
        else {
            unreachable!()
        };
        GuidedFigure {
            file: file.into(),
            label: sandhill_proto::figure_label(*plot, settings)
                .unwrap_or_else(|| sandhill_proto::SIGNAL_TOP_LABEL.into()),
            plot: Some(*plot),
            table: Some(table.clone()),
        }
    }

    /// Saving keeps each name once, leaves the step's other figures, and
    /// puts the Report out of date; Remove takes one away and nothing else.
    #[test]
    fn saved_figures_are_kept_by_name_and_removed_alone() {
        let mut analysis = analysis();
        let card = QuickCard::default();
        let klk3 = view_request(&analysis, &card, &view("KLK3")).unwrap();
        let QuickRequest::Plot { settings, .. } = &klk3 else {
            unreachable!()
        };
        assert_eq!(settings.figure.as_ref().unwrap().every_sample, Some(true));
        assert_eq!(settings.signal.as_ref().unwrap().name, "KLK3");
        assert_eq!(
            settings.comparison.as_ref().unwrap().higher,
            "R1881",
            "the first comparison's"
        );
        add_figure(&mut analysis, klk3.clone(), drawn(&klk3, "a-klk3.png"));
        let fkbp5 = view_request(&analysis, &card, &view("FKBP5")).unwrap();
        add_figure(&mut analysis, fkbp5.clone(), drawn(&fkbp5, "a-fkbp5.png"));
        // KLK3 again, zoomed: it replaces the first, under the same name.
        let mut again = view("KLK3");
        again.place.end = 50_870_000;
        let klk3_again = view_request(&analysis, &card, &again).unwrap();
        add_figure(
            &mut analysis,
            klk3_again.clone(),
            drawn(&klk3_again, "a-klk3.png"),
        );
        let labels: Vec<String> = saved_views(&analysis)
            .iter()
            .map(|f| f.label.clone())
            .collect();
        assert_eq!(labels, ["Signal at FKBP5", "Signal at KLK3"]);
        let changed = step(&analysis, GuidedStepId::Changed).unwrap();
        let views = changed
            .requests
            .iter()
            .filter(|r| {
                matches!(
                    r,
                    QuickRequest::Plot {
                        plot: QuickPlot::SignalView,
                        ..
                    }
                )
            })
            .count();
        assert_eq!(views, 2);
        assert!(changed.requests.contains(&klk3_again));
        assert_eq!(
            step(&analysis, GuidedStepId::Report).unwrap().status,
            GuidedStatus::OutOfDate
        );
        // Remove FKBP5: its request and figure go; KLK3 and the volcano stay.
        assert!(remove_view(&mut analysis, "a-fkbp5.png"));
        let changed = step(&analysis, GuidedStepId::Changed).unwrap();
        assert!(!changed.requests.contains(&fkbp5));
        assert!(changed.requests.contains(&klk3_again));
        assert!(changed.requests.iter().any(|r| matches!(
            r,
            QuickRequest::Plot {
                plot: QuickPlot::Volcano,
                ..
            }
        )));
        assert_eq!(saved_views(&analysis).len(), 1);
        assert!(!remove_view(&mut analysis, "a-fkbp5.png"));
    }

    /// The step run again: each saved figure is drawn again with its
    /// comparison's fresh table (the method changed) and keeps its stretch
    /// and options; a figure whose comparison is gone is not.
    #[test]
    fn saved_figures_follow_their_comparison_when_the_step_runs_again() {
        let analysis = analysis();
        let card = QuickCard::default();
        let klk3 = view_request(&analysis, &card, &view("KLK3")).unwrap();
        let mut gone = klk3.clone();
        if let QuickRequest::Plot { settings, .. } = &mut gone {
            settings.comparison = Some(comparison("DHT"));
            settings.signal.as_mut().unwrap().name = "TMPRSS2".into();
        }
        let fresh = [plot(
            QuickPlot::Volcano,
            "regions_edger_R1881_vs_Vehicle",
            "R1881",
        )];
        let carried = carried_views(&analysis, &card, &[klk3, gone], &fresh);
        assert_eq!(carried.len(), 1);
        let QuickRequest::Plot {
            plot,
            table,
            settings,
            ..
        } = &carried[0]
        else {
            unreachable!()
        };
        assert_eq!(*plot, QuickPlot::SignalView);
        assert_eq!(table, "regions_edger_R1881_vs_Vehicle");
        assert_eq!(step_figures::shows(&carried[0]), "R1881 vs Vehicle");
        let signal = settings.signal.as_ref().unwrap();
        assert_eq!(signal.name, "KLK3");
        assert_eq!(signal.place.as_ref().unwrap().start, 50_840_000);
        assert_eq!(settings.figure.as_ref().unwrap().every_sample, Some(true));
    }

    /// Change…'s new cutoffs draw the step's figures again and put them
    /// back together: a saved figure and the step's own picture are among
    /// them, with the new cutoffs, so neither is lost.
    #[test]
    fn new_cutoffs_draw_the_signals_figures_again() {
        let mut analysis = analysis();
        let card = QuickCard::default();
        let klk3 = view_request(&analysis, &card, &view("KLK3")).unwrap();
        add_figure(&mut analysis, klk3.clone(), drawn(&klk3, "a-klk3.png"));
        let (table, settings) = view_base(&analysis).unwrap();
        let top = top_request(&analysis, &card, &table, &settings);
        assert!(top.is_none(), "no tracks in this record, so no picture");
        let cutoffs = sandhill_proto::QuickCutoffs {
            padj: 0.01,
            lfc: 2.0,
        };
        let again = super::super::recut(&mut analysis, cutoffs);
        let views: Vec<&QuickRequest> = again
            .iter()
            .filter(|r| {
                matches!(
                    r,
                    QuickRequest::Plot {
                        plot: QuickPlot::SignalView,
                        ..
                    }
                )
            })
            .collect();
        assert_eq!(views.len(), 1, "{again:?}");
        let QuickRequest::Plot { settings, .. } = views[0] else {
            unreachable!()
        };
        assert_eq!(settings.cutoffs, cutoffs);
        assert_eq!(settings.signal.as_ref().unwrap().name, "KLK3");
    }

    /// Before Find changed regions has run, Save as Figure has nothing to
    /// be kept with.
    #[test]
    fn nothing_is_saved_before_find_changed_regions() {
        let mut analysis = analysis();
        step_mut(&mut analysis, GuidedStepId::Changed)
            .unwrap()
            .status = GuidedStatus::NotRun;
        assert!(view_request(&analysis, &QuickCard::default(), &view("KLK3")).is_none());
    }
}
