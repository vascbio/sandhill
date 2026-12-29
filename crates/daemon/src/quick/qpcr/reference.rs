//! Reference genes (`docs/design/western-qpcr-plan.md`, section 13) and
//! the table of each sample's relative expression that Compare groups
//! tests (section 14). The numbers are worked out here, in the daemon,
//! where the gates check them; R draws the figures and runs the tests.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Result, ensure};
use sandhill_proto::{
    GuidedCheck, GuidedOutcome, GuidedQpcr, GuidedStatus, GuidedStepId, QPCR_REFERENCE_CQ,
    QPCR_SAMPLES, QPCR_STABILITY, QpcrReferenceGene, QpcrReferences, qpcr_half_up,
    qpcr_one_reference,
};

use super::expression::{Measured, genorm, relative_expression, shifts};
use super::record::{
    advance, and_list, done, downstream, index, number, qpcr_mut, read_analysis, remember_targets,
    revision, write_table,
};
use crate::quick::guided;

/// A reference gene that moves alone by more than this between the
/// groups, in cycles (1.4-fold), answers to the treatment (**proposal**).
pub(super) const MOVES: f64 = 0.5;
/// geNorm's M: under 0.5 is usual in alike samples, up to 1 across unlike
/// tissues [P11].
const STEADY: f64 = 0.5;
const UNLIKE: f64 = 1.0;
/// geNorm's V: under 0.15 one more gene is not required [P12].
const V_ENOUGH: f64 = 0.15;

/// The group the others are measured from: a control's usual name, else
/// the first group Your samples lists.
pub(crate) fn control_guess(groups: &[String]) -> Option<String> {
    let word = |g: &str| -> String {
        g.chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
            .to_lowercase()
    };
    let tiers: [&[&str]; 3] = [
        &[
            "sinc",
            "siluc",
            "sictrl",
            "sicontrol",
            "sicon",
            "sint",
            "scramble",
            "scrambled",
            "scr",
            "nontargeting",
            "shnc",
            "shctrl",
            "shluc",
            "shscr",
            "nc",
            "neg",
        ],
        &[
            "vehicle",
            "veh",
            "dmso",
            "control",
            "ctrl",
            "ctl",
            "con",
            "mock",
            "pbs",
            "ev",
            "emptyvector",
            "empty",
        ],
        &[
            "untreated",
            "untransfected",
            "untransfec",
            "baseline",
            "wt",
            "wildtype",
            "parental",
        ],
    ];
    for tier in tiers {
        if let Some(g) = groups.iter().find(|g| tier.contains(&word(g).as_str())) {
            return Some(g.clone());
        }
    }
    groups.first().cloned()
}

fn cycles(x: f64) -> String {
    let text = qpcr_half_up(x, 2);
    if x >= 0.0 {
        format!("+{text}")
    } else {
        text.replace('-', "−")
    }
}

fn two(x: f64) -> String {
    qpcr_half_up(x, 2)
}

fn number_word(n: usize) -> String {
    match n {
        2 => "two".into(),
        3 => "three".into(),
        4 => "four".into(),
        _ => n.to_string(),
    }
}

/// Reference genes' table and checks from the record, with the person's
/// ticks (`chosen`) or, until they choose, every reference gene.
pub(crate) fn references(qpcr: &GuidedQpcr, chosen: Option<Vec<String>>) -> QpcrReferences {
    let m = Measured::of(qpcr);
    let genes = m.references.clone();
    let reference_group = control_guess(&m.group_order);
    let samples: Vec<&String> = m.groups.keys().collect();
    let log2: Vec<(String, Vec<Option<f64>>)> = genes
        .iter()
        .map(|g| {
            let w = m.efficiency.get(g).copied().unwrap_or(1.0);
            let values = samples
                .iter()
                .map(|s| m.cq.get(*s).and_then(|t| t.get(g)).map(|c| -c * w))
                .collect();
            (g.clone(), values)
        })
        .collect();
    let measured: Vec<(String, Vec<Option<f64>>)> = log2
        .iter()
        .filter(|(_, v)| v.iter().flatten().count() >= 2)
        .cloned()
        .collect();
    let stability = genorm(&measured);
    let m_of = |gene: &str| -> Option<f64> {
        stability
            .as_ref()
            .and_then(|g| g.steps.first())
            .and_then(|first| first.iter().find(|(n, _)| n == gene).map(|x| x.1))
    };
    let used: Vec<String> = match &chosen {
        Some(list) => genes.iter().filter(|g| list.contains(g)).cloned().collect(),
        None => genes.clone(),
    };
    let rows: Vec<QpcrReferenceGene> = genes
        .iter()
        .map(|g| {
            let moved = reference_group.as_deref().map_or_else(Vec::new, |r| {
                shifts(&m.cq, &m.efficiency, &genes, g, &m.groups, r)
            });
            let cqs: Vec<f64> = m.cq.values().filter_map(|t| t.get(g).copied()).collect();
            QpcrReferenceGene {
                gene: g.clone(),
                mean_cq: (!cqs.is_empty()).then(|| cqs.iter().sum::<f64>() / cqs.len() as f64),
                samples: cqs.len() as u32,
                moves: moved.iter().any(|(_, s)| s.abs() > MOVES),
                shifts: moved,
                m: m_of(g),
                used: used.contains(g),
            }
        })
        .collect();
    let variation = stability
        .as_ref()
        .map(|g| g.variation.iter().map(|(n, v)| (*n as u32, *v)).collect())
        .unwrap_or_default();
    let mut refs = QpcrReferences {
        genes: rows,
        reference_group,
        variation,
        chosen,
        checks: Vec::new(),
    };
    refs.checks = checks(&refs, &m);
    refs
}

fn checks(refs: &QpcrReferences, m: &Measured) -> Vec<GuidedCheck> {
    let mut warnings = Vec::new();
    let mut passes = Vec::new();
    let names: Vec<String> = refs.genes.iter().map(|g| g.gene.clone()).collect();
    let used: Vec<String> = refs
        .genes
        .iter()
        .filter(|g| g.used)
        .map(|g| g.gene.clone())
        .collect();
    let group = refs.reference_group.clone().unwrap_or_default();
    if names.len() >= 2 && m.group_order.len() >= 2 {
        let mut largest: f64 = 0.0;
        for g in &refs.genes {
            for (other, shift) in &g.shifts {
                largest = largest.max(shift.abs());
                if shift.abs() > MOVES {
                    let against = if names.len() == 2 {
                        "the other reference gene".to_string()
                    } else {
                        format!("the other {}", number_word(names.len() - 1))
                    };
                    warnings.push(format!(
                        "{} moves against {against} by {} cycles between {group} and {other}: it may answer to the treatment. Untick it if so.",
                        g.gene,
                        cycles(*shift)
                    ));
                }
            }
        }
        if !refs.genes.iter().any(|g| g.moves) {
            let against = if names.len() == 2 {
                "the other".to_string()
            } else {
                format!("the other {}", number_word(names.len() - 1))
            };
            passes.push(format!(
                "No reference gene moves against {against} by more than {MOVES} cycles between the groups (the largest shift is {}).",
                two(largest)
            ));
        }
    }
    let ms: Vec<f64> = refs.genes.iter().filter_map(|g| g.m).collect();
    if names.len() >= 3 && !ms.is_empty() {
        let low = ms.iter().copied().fold(f64::INFINITY, f64::min);
        let high = ms.iter().copied().fold(0.0, f64::max);
        let all = if ms.len() == 3 {
            "All three are".to_string()
        } else {
            format!("All {} are", ms.len())
        };
        if high <= STEADY {
            passes.push(format!(
                "{all} steady against each other: M from {} to {}, under {STEADY}.",
                two(low),
                two(high)
            ));
        } else if high <= UNLIKE {
            passes.push(format!(
                "M from {} to {}: under 1, usual across unlike samples; under {STEADY} is usual in alike ones.",
                two(low),
                two(high)
            ));
        } else {
            let worst = refs
                .genes
                .iter()
                .filter(|g| g.m.is_some_and(|x| x > UNLIKE))
                .map(|g| g.gene.clone())
                .collect::<Vec<_>>();
            warnings.push(format!(
                "{} {} unsteady against the others: M above 1 (up to {}).",
                and_list(&worst),
                if worst.len() == 1 { "is" } else { "are" },
                two(high)
            ));
        }
        if let Some((_, v)) = refs.variation.first()
            && *v < V_ENOUGH
        {
            passes.push(format!(
                "Two reference genes would already do: adding a third changes their average little (geNorm's V2/3 is {}, under {V_ENOUGH}).",
                two(*v)
            ));
        }
    } else if names.len() == 2
        && let Some(spread) = ms.first()
    {
        passes.push(format!(
            "{} and {} keep the same distance in every sample within {} cycles (the spread of their difference).",
            names[0],
            names[1],
            two(*spread)
        ));
    }
    for g in &refs.genes {
        let missing: Vec<String> = m
            .groups
            .keys()
            .filter(|s| m.cq.get(*s).is_none_or(|t| !t.contains_key(&g.gene)))
            .cloned()
            .collect();
        if g.used && !missing.is_empty() {
            warnings.push(format!(
                "{} has no Cq in {}: {} no relative expression.",
                g.gene,
                and_list(&missing),
                if missing.len() == 1 {
                    "that sample has"
                } else {
                    "those samples have"
                }
            ));
        }
    }
    match used.len() {
        0 => warnings.push("Tick at least one reference gene.".into()),
        1 => {} // The warning that stays says it (Q1028).
        n => passes.push(format!(
            "{} reference genes are in use. The MIQE guidelines ask for more than one, each shown to be steady.",
            n
        )),
    }
    if let [one] = used.as_slice() {
        warnings.push(qpcr_one_reference(one));
    }
    warnings
        .into_iter()
        .map(|text| GuidedCheck {
            outcome: GuidedOutcome::Warning,
            text,
        })
        .chain(passes.into_iter().map(|text| GuidedCheck {
            outcome: GuidedOutcome::Pass,
            text,
        }))
        .collect()
}

/// The step's line in the list: "GAPDH, HPRT1 and TBP, all steady".
fn summary(refs: &QpcrReferences) -> String {
    let used: Vec<String> = refs
        .genes
        .iter()
        .filter(|g| g.used)
        .map(|g| g.gene.clone())
        .collect();
    let moving = refs.genes.iter().filter(|g| g.used && g.moves).count();
    match (used.len(), moving) {
        (0, _) => "No reference gene in use".into(),
        (1, _) => format!("{} alone, unchecked", used[0]),
        (2, 0) => format!("{}, steady", and_list(&used)),
        (_, 0) => format!("{}, all steady", and_list(&used)),
        (_, 1) => format!("{}, one moves", and_list(&used)),
        (_, n) => format!("{}, {n} move", and_list(&used)),
    }
}

/// The methods paragraph: the genes, how they were checked, and how the
/// relative expression was worked out (sections 13 and 14).
fn methods(refs: &QpcrReferences, qpcr: &GuidedQpcr) -> String {
    let used: Vec<String> = refs
        .genes
        .iter()
        .filter(|g| g.used)
        .map(|g| g.gene.clone())
        .collect();
    let mut text = match used.len() {
        1 => format!(
            "{} was the only reference gene, so its stability could not be checked against another.",
            used[0]
        ),
        _ => format!("The reference genes were {}.", and_list(&used)),
    };
    let ms: Vec<f64> = refs
        .genes
        .iter()
        .filter(|g| g.used)
        .filter_map(|g| g.m)
        .collect();
    if refs.genes.len() >= 2 {
        let largest = refs
            .genes
            .iter()
            .flat_map(|g| g.shifts.iter().map(|s| s.1.abs()))
            .fold(0.0, f64::max);
        text.push_str(&format!(
            " Each was measured against the others between the groups (the largest shift from {} was {} cycles",
            refs.reference_group.as_deref().unwrap_or("the reference group"),
            two(largest)
        ));
        if refs.genes.len() >= 3 && !ms.is_empty() {
            let low = ms.iter().copied().fold(f64::INFINITY, f64::min);
            let high = ms.iter().copied().fold(0.0, f64::max);
            text.push_str(&format!(
                "), and geNorm's stability M (Vandesompele et al. 2002) was {} to {}.",
                two(low),
                two(high)
            ));
        } else {
            text.push_str(").");
        }
    }
    let efficiencies = efficiency_words(qpcr);
    text.push_str(&format!(
        " Each sample's technical replicates were averaged for each target; each average was weighted by its target's amplification efficiency (Cq × log2 E, E = 2 at 100%; {efficiencies}), and the reference genes' average on that scale (the geometric mean of their amounts) was taken from each target's, giving each target's relative expression in each sample on a log2 scale. With one reference gene at 100% this is −ΔCq (Livak and Schmittgen 2001)."
    ));
    text
}

/// "100% assumed for every target" or each target's efficiency.
pub(crate) fn efficiency_words(qpcr: &GuidedQpcr) -> String {
    use sandhill_proto::{QpcrEfficiency, QpcrTargetKind};
    let used: Vec<_> = qpcr
        .targets
        .iter()
        .filter(|t| t.kind != QpcrTargetKind::NotUsed)
        .collect();
    if qpcr.efficiency_notes().is_empty()
        && used
            .iter()
            .all(|t| matches!(t.efficiency, QpcrEfficiency::Assumed))
    {
        return "100% assumed for every target".into();
    }
    let parts: Vec<String> = used
        .iter()
        .map(|t| match &t.efficiency {
            QpcrEfficiency::NeedsChoice => format!("{} efficiency pending", t.target),
            QpcrEfficiency::Assumed => format!("{} 100% assumed", t.target),
            QpcrEfficiency::Standards => match &t.standards {
                Some(f) => format!(
                    "{} {}% from a standard curve",
                    t.target,
                    qpcr_half_up(f.efficiency, 1)
                ),
                None => format!("{} 100% assumed", t.target),
            },
            QpcrEfficiency::Typed { percent, source } => format!(
                "{} {}% ({})",
                t.target,
                qpcr_half_up(*percent, 1),
                source.trim()
            ),
        })
        .collect();
    let mut words = and_list(&parts);
    for note in qpcr.efficiency_notes() {
        words.push_str(". ");
        words.push_str(note.trim_end_matches('.'));
    }
    words
}

/// Writes Reference genes' two tables, and on Continue the table of
/// relative expression Compare groups tests.
fn write_tables(
    project: &Path,
    qpcr: &GuidedQpcr,
    refs: &QpcrReferences,
    samples: bool,
) -> Result<()> {
    let m = Measured::of(qpcr);
    let used: Vec<String> = refs
        .genes
        .iter()
        .filter(|g| g.used)
        .map(|g| g.gene.clone())
        .collect();
    let mut rows = Vec::new();
    for (sample, group) in &m.groups {
        for g in &refs.genes {
            let wells = m.wells.get(&(sample.clone(), g.gene.clone()));
            rows.push(vec![
                sample.clone(),
                group.clone(),
                g.gene.clone(),
                number(m.cq.get(sample).and_then(|t| t.get(&g.gene)).copied()),
                wells.map_or(0, |w| w.0).to_string(),
                g.used.to_string(),
            ]);
        }
    }
    write_table(
        project,
        QPCR_REFERENCE_CQ,
        &["sample", "group", "gene", "mean_cq", "wells", "used"],
        rows,
    )?;
    let others: Vec<String> = m
        .group_order
        .iter()
        .filter(|g| Some(*g) != refs.reference_group.as_ref())
        .cloned()
        .collect();
    let mut headers = vec!["gene", "mean_cq", "samples", "m", "used", "moves"];
    let shift_heads: Vec<String> = others.iter().map(|g| format!("shift_{g}")).collect();
    headers.extend(shift_heads.iter().map(String::as_str));
    let rows = refs
        .genes
        .iter()
        .map(|g| {
            let mut row = vec![
                g.gene.clone(),
                number(g.mean_cq),
                g.samples.to_string(),
                number(g.m),
                g.used.to_string(),
                g.moves.to_string(),
            ];
            row.extend(
                others
                    .iter()
                    .map(|o| number(g.shifts.iter().find(|(n, _)| n == o).map(|s| s.1))),
            );
            row
        })
        .collect();
    write_table(project, QPCR_STABILITY, &headers, rows)?;
    if !samples {
        return Ok(());
    }
    let mut rows = Vec::new();
    let per_target: BTreeMap<&String, BTreeMap<String, Option<f64>>> = m
        .interest
        .iter()
        .map(|t| (t, relative_expression(&m.cq, &m.efficiency, &used, t)))
        .collect();
    let percent = |t: &str| 100.0 * (2f64.powf(m.efficiency.get(t).copied().unwrap_or(1.0)) - 1.0);
    for (sample, group) in &m.groups {
        for t in &m.interest {
            let wells = m
                .wells
                .get(&(sample.clone(), t.clone()))
                .copied()
                .unwrap_or_default();
            rows.push(vec![
                sample.clone(),
                group.clone(),
                m.blocks.get(sample).cloned().unwrap_or_default(),
                t.clone(),
                wells.0.to_string(),
                wells.1.to_string(),
                number(m.cq.get(sample).and_then(|x| x.get(t)).copied()),
                number(Some(percent(t))),
                number(per_target[t].get(sample).copied().flatten()),
                used.join("+"),
            ]);
        }
    }
    write_table(
        project,
        QPCR_SAMPLES,
        &[
            "sample",
            "group",
            "block",
            "target",
            "wells_with_cq",
            "wells",
            "mean_cq",
            "efficiency",
            "relative_log2",
            "reference_genes",
        ],
        rows,
    )
}

/// Reference genes saved: the ticks, the tables, and on Continue
/// (`confirm`) the step and `results/qpcr/samples.tsv`.
pub(crate) fn save_references(
    project: &Path,
    expected: u64,
    used: Option<Vec<String>>,
    confirm: bool,
) -> Result<GuidedQpcr> {
    let _guard = guided::record_lock(project)?;
    let mut analysis = read_analysis(project)?;
    revision(&analysis, expected)?;
    ensure!(
        done(&analysis, GuidedStepId::WellChecks),
        "Continue Replicates and blanks first."
    );
    let at = index(&analysis, GuidedStepId::ReferenceGenes)?;
    let qpcr = qpcr_mut(&mut analysis);
    if let Some(reason) = qpcr.efficiency_block() {
        anyhow::bail!("{reason}");
    }
    let chosen = used.or_else(|| qpcr.references.as_ref().and_then(|r| r.chosen.clone()));
    let refs = references(qpcr, chosen);
    ensure!(
        !refs.genes.is_empty(),
        "Mark at least one target as a reference gene in Targets."
    );
    let in_use = refs.genes.iter().filter(|g| g.used).count();
    ensure!(!confirm || in_use > 0, "Tick at least one reference gene.");
    let changed = qpcr.references.as_ref().is_none_or(|r| {
        r.genes
            .iter()
            .map(|g| g.used)
            .ne(refs.genes.iter().map(|g| g.used))
    });
    write_tables(project, qpcr, &refs, confirm)?;
    let sentence = summary(&refs);
    let method = methods(&refs, qpcr);
    let checks = refs.checks.clone();
    qpcr.references = Some(refs);
    remember_targets(qpcr);
    let step = &mut analysis.steps[at];
    step.checks = checks.clone();
    step.sentence = Some(sentence);
    step.methods = Some(method);
    for file in [QPCR_REFERENCE_CQ, QPCR_STABILITY] {
        if !step.outputs.iter().any(|o| o == file) {
            step.outputs.push(file.into());
        }
    }
    if confirm {
        if !step.outputs.iter().any(|o| o == QPCR_SAMPLES) {
            step.outputs.push(QPCR_SAMPLES.into());
        }
        step.status = if checks.iter().any(|c| c.outcome == GuidedOutcome::Warning) {
            GuidedStatus::Warning
        } else {
            GuidedStatus::Done
        };
        downstream(&mut analysis, at);
    } else if changed && step.status != GuidedStatus::NotRun {
        step.status = GuidedStatus::OutOfDate;
        downstream(&mut analysis, at);
    }
    advance(project, analysis)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_control_group_is_guessed_from_its_name() {
        let g = |names: &[&str]| {
            control_guess(&names.iter().map(|s| s.to_string()).collect::<Vec<_>>())
        };
        assert_eq!(
            g(&["Untransfec", "siLUC", "PTEN"]).as_deref(),
            Some("siLUC")
        );
        assert_eq!(g(&["R1881", "Vehicle", "Enza"]).as_deref(), Some("Vehicle"));
        assert_eq!(g(&["KO", "WT"]).as_deref(), Some("WT"));
        assert_eq!(g(&["A", "B"]).as_deref(), Some("A"));
        assert_eq!(g(&[]), None);
    }
}
