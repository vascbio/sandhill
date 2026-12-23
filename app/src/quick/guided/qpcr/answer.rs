//! The workbench's side of RT-qPCR's answer (phase 2,
//! `docs/design/western-qpcr-plan.md`, sections 13 to 15): Reference
//! genes saved on the device, its figures drawn in the project's R;
//! Compare groups' tests and figures run in R from the table of relative
//! expression the device wrote. R starts once Replicates and blanks is
//! done: the first four steps need none.

use sandhill_proto::{
    GuidedAnalysis, GuidedCheck, GuidedOutcome, GuidedStepId, ImageComparison, QPCR_REFERENCE_CQ,
    QPCR_SAMPLES, QPCR_STABILITY, QpcrCompareSettings, QpcrPlotSettings, QpcrReferences, QuickPlot,
    QuickRequest, QuickSettings, qpcr_lasting_warnings,
};

use super::QpcrGuide;
use crate::quick::guided::bench_runs::against;
use crate::quick::guided::step;
use crate::workbench::Workbench;

/// The R names the steps' tables are read in under.
pub const SAMPLES: &str = "qpcr_samples";
pub const FOLD_CHANGES: &str = "qpcr_fold_changes";
pub const REFERENCE_CQ: &str = "qpcr_reference_cq";
pub const STABILITY: &str = "qpcr_stability";

/// The kept samples' groups in Your samples' order, the reference group
/// first, and each sample with its group.
pub fn groups(
    analysis: &GuidedAnalysis,
    reference: Option<&str>,
) -> (Vec<String>, Vec<(String, String)>) {
    let Some(qpcr) = analysis.qpcr.as_deref() else {
        return (Vec::new(), Vec::new());
    };
    let factor = qpcr.samples.group_factor.as_deref().unwrap_or("group");
    let mut levels: Vec<String> = Vec::new();
    let mut pairs = Vec::new();
    for row in qpcr.samples.rows.iter().filter(|r| r.keep) {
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

/// A comparison chosen earlier, as the groups are now: a reference group
/// that Your samples no longer has gives way to the one Reference genes
/// guessed, as before any was chosen (Juanjose, 2026-12-23).
pub fn settle(analysis: &GuidedAnalysis, chosen: ImageComparison) -> ImageComparison {
    let (levels, _) = groups(analysis, None);
    let kept = chosen.reference.clone().filter(|r| levels.contains(r));
    let control = kept.or_else(|| guessed(analysis));
    against(chosen, control, &levels)
}

/// The reference group Reference genes guessed.
fn guessed(analysis: &GuidedAnalysis) -> Option<String> {
    let references = analysis.qpcr.as_deref()?.references.as_ref()?;
    references.reference_group.clone()
}

/// The comparison Compare groups last ran, else Sandhill's: the
/// reference group Reference genes guessed, Welch or Dunnett, Holm.
pub fn comparison(analysis: &GuidedAnalysis) -> ImageComparison {
    let earlier = step(analysis, GuidedStepId::CompareGroups).and_then(|s| {
        s.requests.iter().find_map(|r| match r {
            QuickRequest::QpcrCompare { settings, .. } => Some(settings.comparison.clone()),
            _ => None,
        })
    });
    settle(analysis, earlier.unwrap_or_default())
}

fn plot_settings(
    levels: &[String],
    pairs: &[(String, String)],
    reference: Option<String>,
    tests: Option<String>,
) -> Box<QuickSettings> {
    Box::new(QuickSettings {
        group_levels: levels.to_vec(),
        groups: pairs.to_vec(),
        group_name: Some("group".into()),
        qpcr: Some(Box::new(QpcrPlotSettings {
            reference,
            tests,
            ..QpcrPlotSettings::default()
        })),
        ..QuickSettings::default()
    })
}

/// Why Reference genes has no figure of geNorm's stability, which R draws
/// from three genes (`stability` in `assets/quick/qpcr.R`): the step's line
/// for a figure its data can't support (Juanjose, 2026-11-27), and never a
/// failed run, which lost the other figure too (Juanjose, 2026-12-22). None
/// when it can be drawn.
pub fn stability_skipped(references: &QpcrReferences) -> Option<String> {
    let steady = references.genes.iter().filter(|gene| gene.m.is_some());
    if references.genes.is_empty() || steady.count() >= 3 {
        return None;
    }
    let here = match references.genes.len() {
        1 => "there is one here",
        2 => "there are two here",
        _ => "fewer than three were measured in enough samples here",
    };
    Some(format!(
        "Stability figure skipped because it compares the reference genes with one another and needs three or more; {here}."
    ))
}

/// Reference genes' requests: its two tables read in, and the figures its
/// genes can be drawn in.
pub fn reference_requests(analysis: &GuidedAnalysis) -> Vec<QuickRequest> {
    let references = analysis.qpcr.as_deref().and_then(|q| q.references.as_ref());
    let steady = references.is_none_or(|r| stability_skipped(r).is_none());
    let reference = references.and_then(|r| r.reference_group.clone());
    let (levels, pairs) = groups(analysis, reference.as_deref());
    let mut requests = vec![
        QuickRequest::Load {
            file: QPCR_REFERENCE_CQ.into(),
            sheet: None,
            name: REFERENCE_CQ.into(),
        },
        QuickRequest::Load {
            file: QPCR_STABILITY.into(),
            sheet: None,
            name: STABILITY.into(),
        },
        QuickRequest::Plot {
            plot: QuickPlot::QpcrReferenceCq,
            table: REFERENCE_CQ.into(),
            settings: plot_settings(&levels, &pairs, reference.clone(), None),
            output: None,
        },
    ];
    if steady {
        requests.push(QuickRequest::Plot {
            plot: QuickPlot::QpcrStability,
            table: STABILITY.into(),
            settings: plot_settings(&levels, &pairs, reference, None),
            output: None,
        });
    }
    requests
}

/// Compare groups' requests: the samples' table read in (so the whole
/// analysis's script starts from it), the tests, the two figures.
pub fn compare_requests(
    analysis: &GuidedAnalysis,
    comparison: ImageComparison,
) -> Vec<QuickRequest> {
    let (levels, pairs) = groups(analysis, comparison.reference.as_deref());
    let reference = levels.first().cloned();
    let comparison = ImageComparison {
        reference: reference.clone(),
        ..comparison
    };
    vec![
        QuickRequest::Load {
            file: QPCR_SAMPLES.into(),
            sheet: None,
            name: SAMPLES.into(),
        },
        QuickRequest::QpcrCompare {
            table: SAMPLES.into(),
            settings: Box::new(QpcrCompareSettings {
                output: FOLD_CHANGES.into(),
                file: String::new(),
                comparison,
                group_levels: levels.clone(),
                blots: false,
            }),
        },
        QuickRequest::Plot {
            plot: QuickPlot::QpcrByGroup,
            table: SAMPLES.into(),
            settings: plot_settings(
                &levels,
                &pairs,
                reference.clone(),
                Some(FOLD_CHANGES.into()),
            ),
            output: None,
        },
        QuickRequest::Plot {
            plot: QuickPlot::QpcrFoldChanges,
            table: FOLD_CHANGES.into(),
            settings: plot_settings(&levels, &pairs, reference, None),
            output: None,
        },
    ]
}

/// Compare groups' checks: the warnings that stay (Q1027, Q1028), then
/// R's, then the wells left out.
pub fn compare_checks(analysis: &GuidedAnalysis, from_r: Vec<GuidedCheck>) -> Vec<GuidedCheck> {
    let Some(qpcr) = analysis.qpcr.as_deref() else {
        return from_r;
    };
    let mut checks: Vec<GuidedCheck> = qpcr_lasting_warnings(qpcr)
        .into_iter()
        .map(|text| GuidedCheck {
            outcome: GuidedOutcome::Warning,
            text,
        })
        .collect();
    let (warnings, passes): (Vec<GuidedCheck>, Vec<GuidedCheck>) = from_r
        .into_iter()
        .partition(|c| c.outcome != GuidedOutcome::Pass);
    checks.extend(warnings);
    checks.extend(passes);
    let left: Vec<String> = qpcr
        .left_out
        .iter()
        .map(|l| {
            let plate = qpcr
                .plates
                .iter()
                .position(|p| p.id == l.plate)
                .map_or_else(|| l.plate.clone(), |i| format!("plate {}", i + 1));
            format!("{plate}, {}", l.well)
        })
        .collect();
    match left.len() {
        0 => {}
        1 => checks.push(GuidedCheck {
            outcome: GuidedOutcome::Pass,
            text: format!(
                "1 well left out ({}). The reason is in the report.",
                left[0]
            ),
        }),
        n => checks.push(GuidedCheck {
            outcome: GuidedOutcome::Pass,
            text: format!(
                "{n} wells left out ({}). The reasons are in the report.",
                left.join("; ")
            ),
        }),
    }
    checks
}

impl Workbench {
    /// Reference genes saved with these ticks (none: Sandhill's, every
    /// reference gene), then its figures drawn when `draw`.
    pub fn qpcr_references(&self, used: Option<Vec<String>>, draw: bool) {
        self.qpcr_send_after(
            move |project, revision| sandhill_proto::Call::SaveQpcrReferences {
                project,
                revision,
                used,
                confirm: true,
            },
            Some(GuidedStepId::ReferenceGenes),
            draw.then(|| {
                Box::new(|wb: &Workbench| wb.qpcr_draw_references()) as Box<dyn FnOnce(&Workbench)>
            }),
        );
    }

    /// A reference gene ticked or unticked.
    pub fn qpcr_reference_use(&self, gene: String, on: bool) {
        let mut used: Vec<String> = self
            .guide
            .qpcr
            .with_untracked(|g: &QpcrGuide| {
                g.qpcr
                    .as_ref()
                    .and_then(|q| q.references.as_ref())
                    .map(|r| {
                        r.genes
                            .iter()
                            .filter(|x| x.used)
                            .map(|x| x.gene.clone())
                            .collect()
                    })
            })
            .unwrap_or_default();
        used.retain(|g| *g != gene);
        if on {
            used.push(gene);
        }
        self.qpcr_references(Some(used), false);
    }

    /// Reference genes' figures, drawn in R from its tables.
    pub fn qpcr_draw_references(&self) {
        self.bench_draw(
            GuidedStepId::ReferenceGenes,
            "Drawing the reference genes…",
            reference_requests,
        );
    }

    /// Reference genes' Continue: Compare groups runs when it hasn't, or
    /// is out of date; it opens either way.
    pub fn qpcr_continue_references(&self) {
        let fresh = self
            .guided_analysis()
            .and_then(|a| step(&a, GuidedStepId::CompareGroups).map(|s| s.status))
            .is_some_and(crate::quick::guided::finished);
        if fresh {
            self.guided_open(GuidedStepId::CompareGroups);
        } else {
            self.qpcr_compare(None);
        }
    }

    /// Compare groups run in R with this comparison (none: the one it
    /// last ran, else Sandhill's).
    pub fn qpcr_compare(&self, chosen: Option<ImageComparison>) {
        self.qpcr_update(|g| g.changing = None);
        self.bench_compare(chosen, |_| {});
    }

    /// Compare groups' Change…: the panel opens with the comparison as it
    /// ran, or as it was last chosen when that run failed.
    pub fn qpcr_change_open(&self, open: bool) {
        let chosen = open
            .then(|| self.guided_analysis().map(|a| self.bench_comparison(&a)))
            .flatten();
        self.qpcr_update(|g| g.changing = chosen);
    }

    /// A choice in Change…, kept until Compare Again.
    pub fn qpcr_change(&self, edit: impl FnOnce(&mut ImageComparison)) {
        self.qpcr_update(|g| {
            if let Some(c) = g.changing.as_mut() {
                edit(c);
            }
        });
    }

    pub fn qpcr_compare_again(&self) {
        let chosen = self.guide.qpcr.with_untracked(|g| g.changing.clone());
        if let Some(chosen) = chosen {
            self.qpcr_compare(Some(chosen));
        }
    }

    /// Compare groups' Continue: the Report.
    pub fn qpcr_continue_compare(&self) {
        self.update_quick(|q| q.step_open = Some(GuidedStepId::Report));
    }
}
