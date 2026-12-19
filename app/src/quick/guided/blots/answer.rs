//! The workbench's side of a Western blot's answer (phase 4,
//! `docs/design/western-qpcr-plan.md`, sections 6 to 9): Normalise worked
//! out on the device, its two figures drawn in the project's R; Compare
//! groups' tests and figure run in R from the samples' table the device
//! wrote (RT-qPCR's, in a blot's words); the blot for a figure and the
//! uncropped blots cut on the device from the imager's own pictures. R
//! starts with Normalise: the first four steps need none.

use nsh_core::prelude::*;
use sandhill_proto::{
    BLOTS_COMPARE, BLOTS_LOADING, BLOTS_SAMPLES, BlotDivide, BlotFigureOptions, BlotShow, Call,
    GuidedAnalysis, GuidedCheck, GuidedOutcome, GuidedStatus, GuidedStepId, ImageComparison,
    ImageGroupTest, QpcrCompareSettings, QpcrPlotSettings, QuickPlot, QuickRequest, QuickSettings,
};

use super::BlotsGuide;
use crate::quick::guided::figure_options::carry_options;
use crate::quick::guided::{outdate_after, step, step_mut};
use crate::workbench::Workbench;

/// The R names the steps' tables are read in under.
pub const LOADING: &str = "blot_loading";
/// Normalise's linear range table (phase 5).
pub const LINEAR: &str = "blot_linear_range";
pub const SAMPLES: &str = "blot_samples";
pub const COMPARE: &str = "blot_compare";

/// The kept samples' groups in Your samples' order, the reference group
/// first, and each sample with its group.
pub fn groups(
    analysis: &GuidedAnalysis,
    reference: Option<&str>,
) -> (Vec<String>, Vec<(String, String)>) {
    let Some(blots) = analysis.blots.as_deref() else {
        return (Vec::new(), Vec::new());
    };
    let factor = blots.samples.group_factor.as_deref().unwrap_or("group");
    let mut levels: Vec<String> = Vec::new();
    let mut pairs = Vec::new();
    for row in blots.samples.rows.iter().filter(|r| r.keep) {
        let group = row
            .factors
            .get(factor)
            .cloned()
            .unwrap_or_else(|| row.sample.clone());
        if !levels.contains(&group) {
            levels.push(group.clone());
        }
        pairs.push((row.sample.clone(), group));
    }
    if let Some(at) = reference.and_then(|r| levels.iter().position(|g| g == r)) {
        let first = levels.remove(at);
        levels.insert(0, first);
    }
    (levels, pairs)
}

/// The groups in Your samples' order, `reference` first, from the
/// Western blot record alone (what the pages have).
pub fn groups_of(blots: &sandhill_proto::GuidedBlots, reference: Option<&str>) -> Vec<String> {
    let factor = blots.samples.group_factor.as_deref().unwrap_or("group");
    let mut levels: Vec<String> = Vec::new();
    for row in blots.samples.rows.iter().filter(|r| r.keep) {
        let group = row
            .factors
            .get(factor)
            .cloned()
            .unwrap_or_else(|| row.sample.clone());
        if !levels.contains(&group) {
            levels.push(group);
        }
    }
    if let Some(at) = reference.and_then(|r| levels.iter().position(|g| g == r)) {
        let first = levels.remove(at);
        levels.insert(0, first);
    }
    levels
}

/// The group the folds are of: Normalise's.
pub fn reference(analysis: &GuidedAnalysis) -> Option<String> {
    analysis
        .blots
        .as_deref()
        .and_then(|b| b.normalise.as_ref())
        .and_then(|n| n.reference.clone())
}

/// "Band ÷ total protein": what each value is, for the figure's axis.
pub fn measure(analysis: &GuidedAnalysis) -> String {
    match analysis
        .blots
        .as_deref()
        .and_then(|b| b.normalise.as_ref())
        .map(|n| &n.divide)
    {
        Some(BlotDivide::Total) | None => "Band ÷ total protein".into(),
        Some(BlotDivide::Protein(p)) => format!("Band ÷ {p}"),
        Some(BlotDivide::Nothing) => "Band".into(),
    }
}

/// The comparison Compare groups last ran, else Sandhill's: Normalise's
/// reference group; with more than one blot, each blot a block (Q1024).
pub fn comparison(analysis: &GuidedAnalysis) -> ImageComparison {
    let earlier = step(analysis, GuidedStepId::CompareGroups).and_then(|s| {
        s.requests.iter().find_map(|r| match r {
            QuickRequest::QpcrCompare { settings, .. } => Some(settings.comparison.clone()),
            _ => None,
        })
    });
    earlier.unwrap_or_else(|| {
        let several = analysis
            .blots
            .as_deref()
            .and_then(|b| b.normalise.as_ref())
            .is_some_and(|n| n.several);
        ImageComparison {
            reference: reference(analysis),
            test: if several {
                ImageGroupTest::Blocked
            } else {
                ImageGroupTest::Automatic
            },
            ..ImageComparison::default()
        }
    })
}

fn plot_settings(
    levels: &[String],
    pairs: &[(String, String)],
    qpcr: QpcrPlotSettings,
) -> Box<QuickSettings> {
    Box::new(QuickSettings {
        group_levels: levels.to_vec(),
        groups: pairs.to_vec(),
        group_name: Some("group".into()),
        qpcr: Some(Box::new(qpcr)),
        ..QuickSettings::default()
    })
}

/// Normalise's requests: the loading table read in, the loading control
/// in each lane, and the housekeeping protein against total protein when
/// both were measured.
pub fn normalise_requests(analysis: &GuidedAnalysis) -> Vec<QuickRequest> {
    let reference = reference(analysis);
    let (levels, pairs) = groups(analysis, reference.as_deref());
    let both = analysis
        .blots
        .as_deref()
        .and_then(|b| b.normalise.as_ref())
        .is_some_and(|n| {
            n.lanes
                .iter()
                .any(|l| l.total.is_some() && l.housekeeping.is_some())
        });
    // A blot with no loading control measured (a dilution series alone,
    // say: phase 5's real run) has no loading figure to draw, and asking
    // for it would stop the figures after it.
    let any = analysis
        .blots
        .as_deref()
        .and_then(|b| b.normalise.as_ref())
        .is_some_and(|n| {
            n.lanes
                .iter()
                .any(|l| l.total.is_some() || l.housekeeping.is_some())
        });
    let settings = || {
        plot_settings(
            &levels,
            &pairs,
            QpcrPlotSettings {
                reference: reference.clone(),
                ..QpcrPlotSettings::default()
            },
        )
    };
    let mut out = Vec::new();
    if any {
        out.push(QuickRequest::Load {
            file: BLOTS_LOADING.into(),
            sheet: None,
            name: LOADING.into(),
        });
        out.push(QuickRequest::Plot {
            plot: QuickPlot::BlotLoading,
            table: LOADING.into(),
            settings: settings(),
            output: None,
        });
    }
    if both {
        out.push(QuickRequest::Plot {
            plot: QuickPlot::BlotHousekeeping,
            table: LOADING.into(),
            settings: settings(),
            output: None,
        });
    }
    // Phase 5 (Q1162): the linear range, when a dilution series was run.
    let series = analysis
        .blots
        .as_deref()
        .and_then(|b| b.normalise.as_ref())
        .is_some_and(|n| !n.linear.is_empty());
    if series {
        out.push(QuickRequest::Load {
            file: sandhill_proto::BLOTS_LINEAR.into(),
            sheet: None,
            name: LINEAR.into(),
        });
        out.push(QuickRequest::Plot {
            plot: QuickPlot::BlotLinear,
            table: LINEAR.into(),
            settings: settings(),
            output: None,
        });
    }
    out
}

/// Compare groups' requests: the samples' table read in, the tests, each
/// protein by group (drawn `western-figure`).
pub fn compare_requests(
    analysis: &GuidedAnalysis,
    comparison: ImageComparison,
) -> Vec<QuickRequest> {
    let (levels, pairs) = groups(analysis, comparison.reference.as_deref());
    let reference = levels.first().cloned();
    let fixed = comparison.test == ImageGroupTest::Fixed;
    let comparison = ImageComparison {
        reference: reference.clone(),
        ..comparison
    };
    vec![
        QuickRequest::Load {
            file: BLOTS_SAMPLES.into(),
            sheet: None,
            name: SAMPLES.into(),
        },
        QuickRequest::QpcrCompare {
            table: SAMPLES.into(),
            settings: Box::new(QpcrCompareSettings {
                output: COMPARE.into(),
                file: String::new(),
                comparison,
                group_levels: levels.clone(),
                blots: true,
            }),
        },
        QuickRequest::Plot {
            plot: QuickPlot::QpcrByGroup,
            table: SAMPLES.into(),
            settings: plot_settings(
                &levels,
                &pairs,
                QpcrPlotSettings {
                    reference,
                    tests: Some(COMPARE.into()),
                    measure: Some(measure(analysis)),
                    fixed,
                },
            ),
            output: None,
        },
    ]
}

/// Compare groups' checks: the warning that stays on a display copy, then
/// R's, warnings first.
pub fn compare_checks(analysis: &GuidedAnalysis, from_r: Vec<GuidedCheck>) -> Vec<GuidedCheck> {
    let mut checks = Vec::new();
    if analysis
        .blots
        .as_deref()
        .is_some_and(|b| b.edits.only_picture)
    {
        checks.push(GuidedCheck {
            outcome: GuidedOutcome::Warning,
            text: sandhill_proto::BLOT_DISPLAY_WARNING.into(),
        });
    }
    let (warnings, passes): (Vec<GuidedCheck>, Vec<GuidedCheck>) = from_r
        .into_iter()
        .partition(|c| c.outcome != GuidedOutcome::Pass);
    checks.extend(warnings);
    checks.extend(passes);
    checks
}

impl Workbench {
    /// Runs `run` in the Guide's R, starting it first when it isn't yet.
    fn blots_in_r(&self, run: impl FnOnce(&Workbench) + 'static) {
        let Some((ready, starting)) = self.with_quick_untracked(|q| {
            (
                q.loaded_in.is_some(),
                q.busy.as_deref() == Some("Starting R…"),
            )
        }) else {
            return;
        };
        if ready {
            run(self);
        } else {
            self.guided_start_r_then(run, !starting);
        }
    }

    /// Normalise saved with these choices (none: as they were), its
    /// figures drawn again in R; with `confirm` Compare groups runs next.
    pub fn blots_normalise(
        &self,
        divide: Option<BlotDivide>,
        show: Option<BlotShow>,
        reference: Option<String>,
        confirm: bool,
    ) {
        let draw = show.is_none() || divide.is_some() || reference.is_some();
        self.blots_send_after(
            move |project, revision| Call::SaveBlotNormalise {
                project,
                revision,
                divide,
                show,
                reference,
                confirm,
            },
            Some(GuidedStepId::Normalise),
            Some(move |wb: &Workbench| {
                if confirm {
                    wb.blots_compare(None);
                } else if draw {
                    wb.blots_draw_normalise();
                }
            }),
        );
    }

    /// Normalise's figures, drawn in R from its loading table.
    pub fn blots_draw_normalise(&self) {
        self.blots_in_r(|wb| {
            let Some(analysis) = wb.guided_analysis() else {
                return;
            };
            let mut requests = normalise_requests(&analysis);
            if requests.is_empty() {
                return;
            }
            let (earlier, colours) = wb.guided_figure_options_before(GuidedStepId::Normalise);
            carry_options(&earlier, &mut requests, colours.as_ref());
            wb.guided_run(
                Some(GuidedStepId::Normalise),
                "Drawing the loading control…",
                requests,
                async |wb, requests, results| {
                    let figures = results
                        .into_iter()
                        .flat_map(|result| result.figures)
                        .collect();
                    wb.guided_commit(|analysis| {
                        if let Some(step) = step_mut(analysis, GuidedStepId::Normalise) {
                            step.requests = requests;
                            step.figures.clear();
                            step.set_figures(figures);
                        }
                    })
                    .await;
                },
            );
        });
    }

    /// Bands' Continue: the bands kept, then Normalise worked out with
    /// Sandhill's choice and opened.
    pub fn blots_open_normalise(&self) {
        self.blots_normalise(None, None, None, false);
    }

    /// Normalise's Change…: the group the folds are of.
    pub fn blots_normalise_change(&self, open: bool) {
        self.blots_update(|g| g.normalise_change = open);
    }

    /// Compare groups run in R with this comparison (none: the one it
    /// last ran, else Sandhill's), then the blot for a figure made again.
    pub fn blots_compare(&self, chosen: Option<ImageComparison>) {
        self.update_quick(|q| q.step_open = Some(GuidedStepId::CompareGroups));
        self.blots_update(|g| g.changing = None);
        self.blots_in_r(move |wb| {
            let Some(analysis) = wb.guided_analysis() else {
                return;
            };
            let chosen = chosen.unwrap_or_else(|| comparison(&analysis));
            let mut requests = compare_requests(&analysis, chosen);
            let (earlier, colours) = wb.guided_figure_options_before(GuidedStepId::CompareGroups);
            carry_options(&earlier, &mut requests, colours.as_ref());
            wb.guided_run(
                Some(GuidedStepId::CompareGroups),
                "Comparing the groups…",
                requests,
                async |wb, requests, mut results| {
                    let figures = results
                        .iter_mut()
                        .skip(2)
                        .flat_map(|result| std::mem::take(&mut result.figures))
                        .collect();
                    let compared = results.into_iter().nth(1).unwrap_or_default();
                    let from_r: Vec<GuidedCheck> =
                        serde_json::from_value(compared.facts["checks"].clone())
                            .unwrap_or_default();
                    wb.guided_commit(|analysis| {
                        let checks = compare_checks(analysis, from_r);
                        let warned = checks.iter().any(|c| c.outcome != GuidedOutcome::Pass);
                        if let Some(step) = step_mut(analysis, GuidedStepId::CompareGroups) {
                            step.status = if warned {
                                GuidedStatus::Warning
                            } else {
                                GuidedStatus::Done
                            };
                            step.requests = requests;
                            step.checks = checks;
                            step.sentence = compared.sentence.clone();
                            step.methods = compared.facts["methods"].as_str().map(str::to_string);
                            step.facts = compared.facts.clone();
                            step.outputs = vec![BLOTS_COMPARE.into()];
                            step.figures.clear();
                            step.set_figures(figures);
                        }
                        outdate_after(analysis, GuidedStepId::CompareGroups);
                    })
                    .await;
                    wb.blots_reload_after(None, Some(|wb: &Workbench| wb.blots_make_figure(None)));
                },
            );
        });
    }

    /// Compare groups' Change…: the panel opens with the comparison as it ran.
    pub fn blots_change_open(&self, open: bool) {
        let chosen = open
            .then(|| self.guided_analysis().map(|a| comparison(&a)))
            .flatten();
        self.blots_update(|g| g.changing = chosen);
    }

    /// A choice in Change…, kept until Compare Again.
    pub fn blots_change(&self, edit: impl FnOnce(&mut ImageComparison)) {
        self.blots_update(|g| {
            if let Some(c) = g.changing.as_mut() {
                edit(c);
            }
        });
    }

    pub fn blots_compare_again(&self) {
        let chosen = self.guide.blots.with_untracked(|g| g.changing.clone());
        if let Some(chosen) = chosen {
            self.blots_compare(Some(chosen));
        }
    }

    /// The blot for a figure and the uncropped blots made again on the
    /// device as they were.
    pub fn blots_make_figure(&self, options: Option<BlotFigureOptions>) {
        let options = options.unwrap_or_else(|| {
            self.guide.blots.with_untracked(|g| {
                g.blots
                    .as_ref()
                    .and_then(|b| b.figure.as_ref())
                    .map(|f| f.options.clone())
                    .unwrap_or_default()
            })
        });
        self.blots_send(
            move |project, revision| Call::MakeBlotFigure {
                project,
                revision,
                options,
            },
            None,
        );
    }

    /// The blot figure's Options…: a dialog over the window (Q1378),
    /// opened with its choices as they are.
    pub fn blots_figure_options(&self, open: bool) {
        let now = self.guide.blots.with_untracked(|g| {
            g.blots
                .as_ref()
                .and_then(|b| b.figure.as_ref())
                .map(|f| f.options.clone())
                .unwrap_or_default()
        });
        let opened = self
            .guide
            .blot_options
            .with_untracked(|o| o.as_ref().map_or(0, |o| o.opened))
            + 1;
        self.guide
            .blot_options
            .set(open.then(|| super::BlotOptions {
                opened,
                chosen: now.clone(),
                drawn: now,
                ..super::BlotOptions::default()
            }));
    }

    /// A choice in the blot figure's Options…: nothing draws until Preview
    /// or Keep.
    pub fn blots_figure_option(&self, edit: impl FnOnce(&mut BlotFigureOptions, &BlotsGuide)) {
        let g = self.guide.blots.get_untracked();
        self.guide.blot_options.update(|o| {
            if let Some(o) = o.as_mut() {
                edit(&mut o.chosen, &g);
            }
        });
    }

    /// Preview: the figure with the choices as they are, drawn into the
    /// previews' folder; the analysis is left as it is.
    pub fn blots_figure_preview(&self) {
        let (Some(daemon), Some(project), Some(revision)) = (
            self.daemon(),
            self.project_path(),
            self.guide.blots.with_untracked(BlotsGuide::revision),
        ) else {
            return;
        };
        let Some(open) = self.guide.blot_options.get_untracked() else {
            return;
        };
        if open.drawing || open.keeping {
            return;
        }
        self.guide.blot_options.update(|o| {
            if let Some(o) = o.as_mut() {
                o.drawing = true;
                o.note = None;
            }
        });
        let chosen = open.chosen.clone();
        let call = daemon.call::<String>(Call::PreviewBlotFigure {
            project: project.clone(),
            revision,
            options: chosen.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let drawn = match call.await {
                Ok(file) => crate::guide::figures::read_picture(
                    &daemon,
                    format!("{}/{file}", project.trim_end_matches('/')),
                )
                .await
                .map_err(|e| e.to_string()),
                Err(err) => Err(format!("{err:#}")),
            };
            wb.guide.blot_options.update(|o| {
                let Some(o) = o.as_mut().filter(|o| o.opened == open.opened) else {
                    return;
                };
                o.drawing = false;
                match drawn {
                    Ok(url) => {
                        o.preview = Some(url);
                        o.drawn = chosen;
                    }
                    Err(err) => o.note = Some(err),
                }
            });
        });
    }

    /// Keep: the blot for a figure and the uncropped blots cut again with
    /// the choices; the dialog closes once they are.
    pub fn blots_figure_keep(&self) {
        let (Some(daemon), Some(project), Some(revision)) = (
            self.daemon(),
            self.project_path(),
            self.guide.blots.with_untracked(BlotsGuide::revision),
        ) else {
            return;
        };
        let Some(open) = self.guide.blot_options.get_untracked() else {
            return;
        };
        if open.keeping {
            return;
        }
        self.guide.blot_options.update(|o| {
            if let Some(o) = o.as_mut() {
                o.keeping = true;
                o.note = None;
            }
        });
        let call = daemon.call::<sandhill_proto::GuidedBlots>(Call::MakeBlotFigure {
            project: project.clone(),
            revision,
            options: open.chosen.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let kept = call.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            match kept {
                Ok(_) => {
                    wb.guide.blot_options.set(None);
                    wb.blots_reload_after(None, None::<fn(&Workbench)>);
                }
                Err(err) => wb.guide.blot_options.update(|o| {
                    if let Some(o) = o.as_mut().filter(|o| o.opened == open.opened) {
                        o.keeping = false;
                        o.note = Some(format!("{err:#}"));
                    }
                }),
            }
        });
    }

    /// Save the Blot Figure…: a copy where the person chooses, as TIFF,
    /// PNG or PDF by the name's ending (TIFF when it has none of those).
    pub fn blots_save_figure(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some(figure) = self
            .guide
            .blots
            .with_untracked(|g| g.blots.as_ref().and_then(|b| b.figure.clone()))
        else {
            return;
        };
        let source = move |to: &str| {
            let lower = to.to_lowercase();
            let from = if lower.ends_with(".png") {
                &figure.png
            } else if lower.ends_with(".pdf") {
                &figure.pdf
            } else {
                &figure.tiff
            };
            format!("{}/{from}", project.trim_end_matches('/'))
        };
        if self.host != sandhill_link::LOCAL {
            crate::welcome::folder_dialog::save_project_file(
                self,
                self.project_chooser,
                "Save the Blot Figure",
                self.project_path(),
                "blot-figure.tif".into(),
                None,
                move |to, replace_mtime_ms| Call::SaveFileCopy {
                    from: source(&to),
                    to,
                    replace_mtime_ms,
                },
            );
            return;
        }
        let answer =
            pick_save_path(nsh_core::file_dialog::SaveDialog::new().file_name("blot-figure.tif"));
        let notice = self.notice;
        self.task(async move {
            let Ok(Some(to)) = answer.await else {
                return;
            };
            let to = to.display().to_string();
            let from = source(&to);
            // The save panel asked before replacing a file already there.
            let _ = daemon
                .call::<serde_json::Value>(Call::DeletePath {
                    path: to.clone(),
                    trash: true,
                })
                .await;
            let copied = daemon
                .call::<serde_json::Value>(Call::CopyPath {
                    from,
                    to: to.clone(),
                })
                .await;
            match copied {
                Ok(_) => notice.notice(format!("Saved {to}")),
                Err(err) => notice.problem(format!("The blot figure wasn’t saved: {err:#}")),
            }
        });
    }

    /// Compare groups' Continue: the Report.
    pub fn blots_continue_compare(&self) {
        self.update_quick(|q| q.step_open = Some(GuidedStepId::Report));
    }
}
