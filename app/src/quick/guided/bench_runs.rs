//! What RT-qPCR's and a Western blot's steps share when R works for them
//! (Juanjose, 2026-12-22): how a step runs whatever state R is in, what of
//! it stands when the run ends early, and what its footer then offers.
//! Compare groups is all R's: it goes out of date and shows nothing older.
//! Reference genes' and Normalise's numbers are the background program's and
//! stand whatever R does; only their figures are R's, and the older ones go
//! before R starts, so that they never show as the new ones.

use nsh_core::prelude::*;
use sandhill_proto::{
    GuidedAnalysis, GuidedCheck, GuidedOutcome, GuidedStatus, GuidedStep, GuidedStepId,
    ImageComparison, ImageGroupTest, QuickRequest,
};

use super::blots::{self, is_blots};
use super::figure_options::carry_options;
use super::qpcr::{self, is_qpcr};
use super::view::Shown;
use super::{finished, outdate_after, step_mut};
use crate::quick::view::small_button;
use crate::welcome::widgets::Kind;
use crate::workbench::Workbench;

pub fn is_bench(analysis: &GuidedAnalysis) -> bool {
    is_qpcr(analysis) || is_blots(analysis)
}

/// The step of which only the figures are R's.
pub fn figures_only(analysis: &GuidedAnalysis, id: GuidedStepId) -> bool {
    match id {
        GuidedStepId::ReferenceGenes => is_qpcr(analysis),
        GuidedStepId::Normalise => is_blots(analysis),
        _ => false,
    }
}

/// Whether that step's numbers are there: its Continue needs no R.
pub fn numbers_ready(analysis: &GuidedAnalysis, id: GuidedStepId) -> bool {
    let qpcr = analysis.qpcr.as_deref();
    let blots = analysis.blots.as_deref();
    figures_only(analysis, id)
        && (qpcr.is_some_and(|q| q.references.is_some())
            || blots.is_some_and(|b| b.normalise.is_some()))
}

/// The steps R works for.
pub fn draws(analysis: &GuidedAnalysis, id: GuidedStepId) -> bool {
    figures_only(analysis, id) || is_bench(analysis) && id == GuidedStepId::CompareGroups
}

/// Whether R works for a step, or starts for one that waits for it. R
/// starting with nothing waiting yet keeps no one from going on.
pub fn drawing(s: &Shown) -> bool {
    let step = super::running::running_step(&s.q);
    s.q.busy.is_some() && (step.is_some() || s.q.rerun.is_some())
}

/// Whether the Guide's own footer shows for a step: while R works for it,
/// and when it says what went wrong, stopped, was stopped or isn't there.
pub fn guide_footer(s: &Shown, id: GuidedStepId) -> bool {
    draws(&s.analysis, id)
        && (drawing(s)
            || s.q.error.is_some()
            || s.q.stopped.is_some_and(|stopped| stopped.shows_on(id))
            || s.q.halted.is_some_and(|halted| halted.shows_on(id)))
}

/// Compare groups' run ended before its figures were drawn and saved: its
/// tests may be new and its figures old, so nothing of it stands, nor the
/// Report after it.
pub fn cut_short(analysis: &mut GuidedAnalysis, id: GuidedStepId) {
    if !is_bench(analysis) || id != GuidedStepId::CompareGroups {
        return;
    }
    if let Some(step) = step_mut(analysis, id)
        && finished(step.status)
    {
        step.status = GuidedStatus::OutOfDate;
    }
    outdate_after(analysis, id);
}

/// The comparison chosen in Change… whose run hasn't saved it yet, while the
/// analysis still has blots to take out if it does that.
fn tried(tried: &Option<ImageComparison>, analysis: &GuidedAnalysis) -> Option<ImageComparison> {
    let blocks = analysis
        .blots
        .as_deref()
        .is_none_or(blots::answer::can_block);
    tried
        .clone()
        .filter(|c| blocks || !matches!(c.test, ImageGroupTest::Blocked | ImageGroupTest::Fixed))
}

/// A comparison made earlier with the control group as it is now (Juanjose,
/// 2026-12-23). Another control starts from every group against it, as
/// choosing one in Change… does: pairs picked for the one before would leave
/// it out. Of the pairs that stay, none is of a group with itself or of a
/// group the analysis no longer has.
pub fn against(
    mut comparison: ImageComparison,
    control: Option<String>,
    groups: &[String],
) -> ImageComparison {
    if comparison.reference != control {
        comparison.reference = control;
        comparison.pairs.clear();
    }
    comparison
        .pairs
        .retain(|[a, b]| a != b && groups.contains(a) && groups.contains(b));
    comparison
}

/// Whether Change… is open, and whether a change is on its way to the
/// device.
fn changing(s: &Shown, id: GuidedStepId) -> (bool, bool) {
    if is_qpcr(&s.analysis) {
        s.wb.guide.qpcr.with(|g| (g.changing.is_some(), g.sending))
    } else {
        s.wb.guide.blots.with(|g| {
            let open = if id == GuidedStepId::Normalise {
                g.normalise_change
            } else {
                g.changing.is_some()
            };
            (open, g.sending)
        })
    }
}

/// Compare groups' comparison run again, starting R when it isn't there;
/// Normalise's figures drawn, when it has some to draw and none are there.
/// Reference genes' button is on its page, in the figures' place.
pub fn run_again(s: &Shown, step: &GuidedStep) -> Option<View> {
    let wb = s.wb.clone();
    let on = s.q.busy.is_none() && s.q.guide_draft.is_none() && !changing(s, step.id).1;
    let (label, kind, on, run): (_, _, _, fn(&Workbench)) = match step.id {
        GuidedStepId::CompareGroups => {
            let ran = finished(step.status);
            let before = if is_qpcr(&s.analysis) {
                GuidedStepId::ReferenceGenes
            } else {
                GuidedStepId::Normalise
            };
            (
                if ran || step.status == GuidedStatus::OutOfDate {
                    "Run Again"
                } else {
                    "Compare the Groups"
                },
                if ran { Kind::Plain } else { Kind::Primary },
                on && numbers_ready(&s.analysis, before),
                if is_qpcr(&s.analysis) {
                    |wb| wb.qpcr_compare(None)
                } else {
                    |wb| wb.blots_compare(None)
                },
            )
        }
        GuidedStepId::Normalise if step.figures.is_empty() => {
            let requests = blots::answer::normalise_requests(&s.analysis);
            let plot = |r: &&QuickRequest| matches!(r, QuickRequest::Plot { .. });
            let label = match requests.iter().filter(plot).count() {
                0 => return None,
                1 => "Draw the Figure",
                _ => "Draw the Figures",
            };
            (label, Kind::Plain, on, Workbench::blots_draw_normalise)
        }
        _ => return None,
    };
    Some(small_button(label, kind, on, move || run(&wb)).test_id("guided-run"))
}

/// Change… beside it, so that a choice R can't run is no dead end.
pub fn change(s: &Shown, id: GuidedStepId) -> Option<View> {
    let (name, open): (_, fn(&Workbench)) = match id {
        GuidedStepId::CompareGroups if is_qpcr(&s.analysis) => {
            ("qpcr-change-open", |wb| wb.qpcr_change_open(true))
        }
        GuidedStepId::CompareGroups => ("blots-change-open", |wb| wb.blots_change_open(true)),
        GuidedStepId::Normalise => ("blots-normalise-change-open", |wb| {
            wb.blots_normalise_change(true)
        }),
        _ => return None,
    };
    let (opened, sending) = changing(s, id);
    let on = s.q.busy.is_none() && !opened && !sending;
    let wb = s.wb.clone();
    Some(small_button("Change…", Kind::Plain, on, move || open(&wb)).test_id(name))
}

/// What is a Guide's own in Compare groups.
struct Compare {
    comparison: fn(&GuidedAnalysis) -> ImageComparison,
    /// One chosen earlier, with the control group as it is now.
    settle: fn(&GuidedAnalysis, ImageComparison) -> ImageComparison,
    requests: fn(&GuidedAnalysis, ImageComparison) -> Vec<QuickRequest>,
    checks: fn(&GuidedAnalysis, Vec<GuidedCheck>) -> Vec<GuidedCheck>,
    output: &'static str,
}

fn compare_of(analysis: &GuidedAnalysis) -> Compare {
    if is_qpcr(analysis) {
        Compare {
            comparison: qpcr::answer::comparison,
            settle: qpcr::answer::settle,
            requests: qpcr::answer::compare_requests,
            checks: qpcr::answer::compare_checks,
            // Its input, samples.tsv, is Reference genes'.
            output: sandhill_proto::QPCR_FOLD_CHANGES,
        }
    } else {
        Compare {
            comparison: blots::answer::comparison,
            settle: blots::answer::settle,
            requests: blots::answer::compare_requests,
            checks: blots::answer::compare_checks,
            output: sandhill_proto::BLOTS_COMPARE,
        }
    }
}

impl Workbench {
    /// Runs `run` in the Guide's R, starting it first when it isn't yet or
    /// has stopped. What went wrong before goes as it starts.
    fn bench_in_r(&self, run: impl FnOnce(&Workbench) + 'static) {
        let Some((ready, starting, stopped)) = self.with_quick_untracked(|q| {
            (
                q.loaded_in.is_some(),
                q.busy.as_deref() == Some("Starting R…"),
                q.stopped.is_some(),
            )
        }) else {
            return;
        };
        if ready {
            return run(self);
        }
        if stopped {
            self.guided_start_again(run);
        } else {
            self.update_quick(|q| q.error = None);
            self.guided_start_r_then(run, !starting);
        }
        self.update_quick(|q| {
            if q.not_ready {
                q.error = Some(super::ai_work::NO_R.into());
                q.rerun = None;
            }
        });
    }

    /// The figures of a step whose numbers are the background program's,
    /// drawn in R from its tables. The ones drawn before, of the numbers as
    /// they were, go first; with nothing measured to draw, R isn't asked.
    pub(super) fn bench_draw(
        &self,
        id: GuidedStepId,
        words: &'static str,
        requests: fn(&GuidedAnalysis) -> Vec<QuickRequest>,
    ) {
        self.guided_update(|analysis| {
            if let Some(step) = step_mut(analysis, id) {
                step.set_figures(Vec::new());
            }
        });
        if self
            .guided_analysis()
            .is_none_or(|analysis| requests(&analysis).is_empty())
        {
            return;
        }
        self.bench_in_r(move |wb| {
            let Some(analysis) = wb.guided_analysis() else {
                return;
            };
            let mut requests = requests(&analysis);
            let (earlier, colours) = wb.guided_figure_options_before(id);
            carry_options(&earlier, &mut requests, colours.as_ref());
            wb.guided_run(
                Some(id),
                words,
                requests,
                async move |wb, requests, results| {
                    let figures = results
                        .into_iter()
                        .flat_map(|result| result.figures)
                        .collect();
                    wb.guided_commit(|analysis| {
                        if let Some(step) = step_mut(analysis, id) {
                            step.requests = requests;
                            step.set_figures(figures);
                        }
                    })
                    .await;
                },
            );
        });
    }

    /// Compare groups run in R with this comparison (none: the one last
    /// chosen, if its run failed, else the one it last ran, else
    /// Sandhill's), then `after` once it is saved.
    pub(super) fn bench_compare(
        &self,
        chosen: Option<ImageComparison>,
        after: impl FnOnce(&Workbench) + 'static,
    ) {
        self.update_quick(|q| {
            q.step_open = Some(GuidedStepId::CompareGroups);
            // Kept until a run saves it.
            q.tried = chosen.clone().or(q.tried.take());
        });
        self.bench_in_r(move |wb| {
            let Some(analysis) = wb.guided_analysis() else {
                return;
            };
            let guide = compare_of(&analysis);
            let chosen = chosen.unwrap_or_else(|| wb.bench_comparison(&analysis));
            let mut requests = (guide.requests)(&analysis, chosen);
            let (earlier, colours) = wb.guided_figure_options_before(GuidedStepId::CompareGroups);
            carry_options(&earlier, &mut requests, colours.as_ref());
            wb.guided_run(
                Some(GuidedStepId::CompareGroups),
                "Comparing the groups…",
                requests,
                async move |wb, requests, mut results| {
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
                        let checks = (guide.checks)(analysis, from_r);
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
                            step.outputs = vec![guide.output.into()];
                            step.figures.clear();
                            step.set_figures(figures);
                        }
                        outdate_after(analysis, GuidedStepId::CompareGroups);
                    })
                    .await;
                    wb.update_quick(|q| q.tried = None);
                    after(wb);
                },
            );
        });
    }

    /// The comparison Compare groups runs next: what Change… opens with.
    pub(super) fn bench_comparison(&self, analysis: &GuidedAnalysis) -> ImageComparison {
        let guide = compare_of(analysis);
        self.with_quick_untracked(|q| tried(&q.tried, analysis))
            .flatten()
            .map(|tried| (guide.settle)(analysis, tried))
            .unwrap_or_else(|| (guide.comparison)(analysis))
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const GROUPS: [&str; 4] = ["Vehicle", "R1881", "Enza", "R1881 + Enza"];

    fn chosen(reference: Option<&str>, pairs: &[[&str; 2]]) -> ImageComparison {
        ImageComparison {
            reference: reference.map(Into::into),
            pairs: pairs.iter().map(|pair| pair.map(Into::into)).collect(),
            test: ImageGroupTest::Blocked,
            ..ImageComparison::default()
        }
    }

    /// Enza as the new control leaves no pair picked for Vehicle, "Enza
    /// against Enza" least of all; the test stays.
    #[test]
    fn another_control_starts_from_every_group_against_it() {
        let groups = GROUPS.map(String::from);
        let before = chosen(
            Some("Vehicle"),
            &[["Enza", "Vehicle"], ["R1881", "Vehicle"]],
        );
        let now = against(before.clone(), Some("Enza".into()), &groups);
        assert_eq!(now, chosen(Some("Enza"), &[]));
        // The same control leaves the pairs of groups that are still there.
        let same = against(before, Some("Vehicle".into()), &groups[..2]);
        assert_eq!(same, chosen(Some("Vehicle"), &[["R1881", "Vehicle"]]));
    }

    fn group() -> impl Strategy<Value = String> {
        // Now and then one that the analysis no longer has.
        prop_oneof![4 => prop::sample::select(&GROUPS[..]), 1 => Just("DHT")].prop_map(Into::into)
    }

    proptest! {
        #[test]
        fn a_comparison_has_the_control_given_and_no_pair_without_sense(
            before in prop::option::of(group()),
            pairs in prop::collection::vec([group(), group()], 0..6),
            control in prop::option::of(group()),
            kept in 0..=GROUPS.len(),
        ) {
            let groups: Vec<String> = GROUPS[..kept].iter().map(|g| (*g).into()).collect();
            let earlier = ImageComparison { reference: before, pairs, ..chosen(None, &[]) };
            let now = against(earlier.clone(), control.clone(), &groups);
            prop_assert_eq!(&now.reference, &control);
            for [a, b] in &now.pairs {
                prop_assert!(a != b && groups.contains(a) && groups.contains(b));
                prop_assert!(earlier.reference == control);
            }
            // Everything else stays, and doing it again changes nothing.
            let rest = |c: &ImageComparison| against(c.clone(), None, &[]);
            prop_assert_eq!(rest(&now), rest(&earlier));
            prop_assert_eq!(against(now.clone(), control, &groups), now);
        }
    }
}
