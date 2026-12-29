//! Reference genes and relative expression (`docs/design/western-qpcr-plan.md`,
//! sections 13 and 14), worked out here so every number can be checked
//! against the published answers (Livak and Schmittgen's Table 1; the
//! geNorm paper's data, as NormqPCR's vignette prints it) without R.
//!
//! Everything is on the scale of doublings: a well's Cq weighted by its
//! target's efficiency, `Cq × log2(E)` with E = 2 at 100% (the "common
//! base" way of Ganger and colleagues, and qBase's). A sample's reference
//! genes are averaged on that scale (the geometric mean of their amounts),
//! and a target's relative expression in the sample is that average less
//! the target's own: −ΔCq at 100% with one reference gene, so a
//! difference between groups is the familiar 2^−ΔΔCq.

use std::collections::BTreeMap;

use sandhill_proto::{GuidedQpcr, QpcrEfficiency, QpcrRole, QpcrTargetKind};

use super::checks::{sd, used};

/// log2 of a target's efficiency: 1 at 100% (exact doubling).
pub(crate) fn log2_efficiency(percent: f64) -> f64 {
    (1.0 + percent / 100.0).log2()
}

/// geNorm's stability M of each gene (Vandesompele and others, 2002): for
/// each gene, the spread (SD) across samples of its log2 ratio to each
/// other gene, averaged over the other genes. `log2` holds each gene's
/// log2 amounts (or minus its doublings) in the same samples; a sample
/// missing a gene is left out of that pair.
pub(crate) fn genorm_m(log2: &[(String, Vec<Option<f64>>)]) -> Vec<(String, f64)> {
    let mut out = Vec::new();
    for (j, (gene, a)) in log2.iter().enumerate() {
        let mut spreads = Vec::new();
        for (k, (_, b)) in log2.iter().enumerate() {
            if j == k {
                continue;
            }
            let ratios: Vec<f64> = a
                .iter()
                .zip(b)
                .filter_map(|(x, y)| Some(x.as_ref()? - y.as_ref()?))
                .collect();
            if ratios.len() >= 2 {
                spreads.push(sd(&ratios));
            }
        }
        if !spreads.is_empty() {
            out.push((
                gene.clone(),
                spreads.iter().sum::<f64>() / spreads.len() as f64,
            ));
        }
    }
    out
}

/// geNorm's steps: M of every gene, the least steady left out, and again
/// until two remain. Each step sorted steadiest first, as NormqPCR prints
/// it. The ranking: the last two together first, then the others in the
/// reverse order they were left out.
pub(crate) struct Genorm {
    pub steps: Vec<Vec<(String, f64)>>,
    /// Read by the geNorm gate, against the paper's Table 3.
    #[allow(dead_code)]
    pub ranking: Vec<String>,
    /// geNorm's pairwise variation V n/n+1: how much the normalising
    /// factor of the n steadiest genes changes when the next is added
    /// (V2/3 first).
    pub variation: Vec<(usize, f64)>,
}

pub(crate) fn genorm(log2: &[(String, Vec<Option<f64>>)]) -> Option<Genorm> {
    if log2.len() < 2 {
        return None;
    }
    let mut left: Vec<(String, Vec<Option<f64>>)> = log2.to_vec();
    let mut steps = Vec::new();
    let mut dropped = Vec::new();
    loop {
        let mut m = genorm_m(&left);
        if m.len() != left.len() {
            return None;
        }
        m.sort_by(|a, b| a.1.total_cmp(&b.1));
        steps.push(m.clone());
        if left.len() <= 2 {
            break;
        }
        let worst = m.last().expect("two or more").0.clone();
        dropped.push(worst.clone());
        left.retain(|(g, _)| *g != worst);
    }
    let mut ranking: Vec<String> = steps
        .last()
        .expect("one step")
        .iter()
        .map(|m| m.0.clone())
        .collect();
    ranking.extend(dropped.iter().rev().cloned());
    // V n/n+1 over the samples where all n+1 genes were measured.
    let by_name: BTreeMap<&str, &Vec<Option<f64>>> =
        log2.iter().map(|(g, v)| (g.as_str(), v)).collect();
    let samples = log2[0].1.len();
    let mut variation = Vec::new();
    for n in 2..ranking.len() {
        let diffs: Vec<f64> = (0..samples)
            .filter_map(|s| {
                let values: Vec<f64> = ranking[..=n]
                    .iter()
                    .map(|g| by_name[g.as_str()][s])
                    .collect::<Option<_>>()?;
                let first = values[..n].iter().sum::<f64>() / n as f64;
                let next = values.iter().sum::<f64>() / (n + 1) as f64;
                Some(first - next)
            })
            .collect();
        if diffs.len() >= 2 {
            variation.push((n, sd(&diffs)));
        }
    }
    Some(Genorm {
        steps,
        ranking,
        variation,
    })
}

/// One sample's mean Cq of each target, from its wells left in.
pub(crate) type SampleCq = BTreeMap<String, BTreeMap<String, f64>>;

/// What the wells measured, sample by sample (section 14's first step):
/// each kept sample's wells of each target averaged, after the wells left
/// out, omitted on the machine, of a target not used or of a sample not
/// kept. A well with no Cq adds nothing; a sample whose every well of a
/// target has none is "not detected" for it.
#[derive(Debug, Default)]
pub(crate) struct Measured {
    pub cq: SampleCq,
    /// (sample, target): wells with a Cq, and wells.
    pub wells: BTreeMap<(String, String), (u32, u32)>,
    /// Each kept sample's group, and its block (experiment) when the
    /// samples were matched.
    pub groups: BTreeMap<String, String>,
    pub blocks: BTreeMap<String, String>,
    /// The groups in the order Your samples lists them.
    pub group_order: Vec<String>,
    /// Each target's log2 of its efficiency.
    pub efficiency: BTreeMap<String, f64>,
    pub references: Vec<String>,
    pub interest: Vec<String>,
}

impl Measured {
    pub(crate) fn of(qpcr: &GuidedQpcr) -> Self {
        let mut m = Measured::default();
        let group_factor = qpcr.samples.group_factor.as_deref().unwrap_or("group");
        let batch = qpcr.samples.batch_factor.as_deref();
        for row in qpcr.samples.rows.iter().filter(|r| r.keep) {
            let group = row
                .factors
                .get(group_factor)
                .cloned()
                .unwrap_or_else(|| row.sample.clone());
            if !m.group_order.contains(&group) {
                m.group_order.push(group.clone());
            }
            m.groups.insert(row.sample.clone(), group);
            if let Some(b) = batch.and_then(|b| row.factors.get(b)) {
                m.blocks.insert(row.sample.clone(), b.clone());
            }
        }
        for t in &qpcr.targets {
            if t.needs_efficiency() {
                continue;
            }
            let percent = match &t.efficiency {
                QpcrEfficiency::NeedsChoice => continue,
                QpcrEfficiency::Assumed => 100.0,
                QpcrEfficiency::Standards => t.standards.as_ref().map_or(100.0, |f| f.efficiency),
                QpcrEfficiency::Typed { percent, .. } => *percent,
            };
            m.efficiency
                .insert(t.target.clone(), log2_efficiency(percent));
            match t.kind {
                QpcrTargetKind::Reference => m.references.push(t.target.clone()),
                QpcrTargetKind::Interest => m.interest.push(t.target.clone()),
                QpcrTargetKind::NotUsed => {}
            }
        }
        let mut sums: BTreeMap<(String, String), (f64, u32)> = BTreeMap::new();
        // Each gene's later plates moved onto its first (Q1161).
        let moved = super::calibrate::offsets(qpcr);
        for u in used(&qpcr.plates, &qpcr.targets, &qpcr.samples, &qpcr.left_out) {
            let w = u.well;
            if w.role != QpcrRole::Sample
                || !m.groups.contains_key(&w.sample)
                || w.target.is_empty()
            {
                continue;
            }
            let key = (w.sample.clone(), w.target.clone());
            let count = m.wells.entry(key.clone()).or_default();
            count.1 += 1;
            if let Some(cq) = w.cq {
                count.0 += 1;
                let by = moved
                    .get(&(w.target.clone(), u.plate.id.clone()))
                    .copied()
                    .unwrap_or(0.0);
                let sum = sums.entry(key).or_default();
                sum.0 += cq - by;
                sum.1 += 1;
            }
        }
        for ((sample, target), (sum, n)) in sums {
            m.cq.entry(sample)
                .or_default()
                .insert(target, sum / f64::from(n));
        }
        m
    }
}

/// A target's relative expression in each sample, log2 (doublings),
/// against the average of `references`; none where the target or a
/// reference gene has no Cq in that sample.
pub(crate) fn relative_expression(
    cq: &SampleCq,
    efficiency: &BTreeMap<String, f64>,
    references: &[String],
    target: &str,
) -> BTreeMap<String, Option<f64>> {
    let weight = |gene: &str| efficiency.get(gene).copied().unwrap_or(1.0);
    cq.iter()
        .map(|(sample, by_target)| {
            let refs: Option<Vec<f64>> = references
                .iter()
                .map(|r| by_target.get(r).map(|c| c * weight(r)))
                .collect();
            let value = match (refs, by_target.get(target)) {
                (Some(refs), Some(t)) if !refs.is_empty() => {
                    Some(refs.iter().sum::<f64>() / refs.len() as f64 - t * weight(target))
                }
                _ => None,
            };
            (sample.clone(), value)
        })
        .collect()
}

/// How far a reference gene moves between each group and the reference
/// group when measured against the other reference genes, in cycles
/// (section 13's check that tells "less RNA" from "this gene changed").
pub(crate) fn shifts(
    cq: &SampleCq,
    efficiency: &BTreeMap<String, f64>,
    references: &[String],
    gene: &str,
    groups: &BTreeMap<String, String>,
    reference_group: &str,
) -> Vec<(String, f64)> {
    let others: Vec<String> = references.iter().filter(|r| *r != gene).cloned().collect();
    if others.is_empty() {
        return Vec::new();
    }
    // The gene against the others' average: minus its relative expression.
    let against = relative_expression(cq, efficiency, &others, gene);
    let mut by_group: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    for (sample, value) in &against {
        if let (Some(v), Some(g)) = (value, groups.get(sample)) {
            by_group.entry(g.as_str()).or_default().push(-v);
        }
    }
    let Some(base) = by_group
        .get(reference_group)
        .map(|v| v.iter().sum::<f64>() / v.len() as f64)
    else {
        return Vec::new();
    };
    by_group
        .iter()
        .filter(|(g, _)| **g != reference_group)
        .map(|(g, v)| (g.to_string(), v.iter().sum::<f64>() / v.len() as f64 - base))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn cq(rows: &[(&str, &[(&str, f64)])]) -> SampleCq {
        rows.iter()
            .map(|(s, t)| {
                (
                    s.to_string(),
                    t.iter().map(|(g, c)| (g.to_string(), *c)).collect(),
                )
            })
            .collect()
    }

    /// Livak and Schmittgen 2001, Table 1's averages: brain c-myc 30.49
    /// and GAPDH 23.63, kidney 27.03 and 22.66. One reference gene at 100%,
    /// −ΔCq is exactly 2^−ΔΔCq's exponent.
    #[test]
    fn one_reference_gene_at_100_percent_is_minus_delta_cq() {
        let samples = cq(&[
            ("brain", &[("c-myc", 30.485), ("GAPDH", 23.625)]),
            ("kidney", &[("c-myc", 27.025), ("GAPDH", 22.66)]),
        ]);
        let e = BTreeMap::new();
        let y = relative_expression(&samples, &e, &["GAPDH".into()], "c-myc");
        assert!((y["brain"].unwrap() + 6.86).abs() < 1e-9);
        assert!((y["kidney"].unwrap() + 4.365).abs() < 1e-9);
        let ddcq = y["brain"].unwrap() - y["kidney"].unwrap();
        assert!((ddcq + 2.495).abs() < 1e-9);
        assert!((2f64.powf(-ddcq) - 5.637).abs() < 1e-3);
    }

    #[test]
    fn several_reference_genes_are_averaged_on_the_doubling_scale() {
        let samples = cq(&[("s", &[("T", 25.0), ("R1", 18.0), ("R2", 20.0)])]);
        let e: BTreeMap<String, f64> = [("T".into(), log2_efficiency(90.0))].into();
        let y = relative_expression(&samples, &e, &["R1".into(), "R2".into()], "T");
        let expected = 19.0 - 25.0 * 1.9f64.log2();
        assert!((y["s"].unwrap() - expected).abs() < 1e-12);
        // A reference gene missing in the sample: nothing made up.
        let gone = cq(&[("s", &[("T", 25.0), ("R1", 18.0)])]);
        let y = relative_expression(&gone, &e, &["R1".into(), "R2".into()], "T");
        assert_eq!(y["s"], None);
    }

    #[test]
    fn genorm_leaves_out_the_least_steady_gene_each_step() {
        // B and C move together; A wanders.
        let genes = vec![
            (
                "A".to_string(),
                vec![Some(0.0), Some(2.0), Some(-1.0), Some(3.0)],
            ),
            (
                "B".to_string(),
                vec![Some(1.0), Some(1.1), Some(0.9), Some(1.05)],
            ),
            (
                "C".to_string(),
                vec![Some(2.0), Some(2.1), Some(1.9), Some(2.05)],
            ),
        ];
        let g = genorm(&genes).unwrap();
        assert_eq!(g.steps.len(), 2);
        assert_eq!(g.steps[0].last().unwrap().0, "A");
        assert_eq!(g.ranking, ["B", "C", "A"]);
        // B and C differ by exactly 1 everywhere: M 0.
        assert!(g.steps[1].iter().all(|(_, m)| m.abs() < 1e-12));
        assert_eq!(g.variation.len(), 1);
    }

    #[test]
    fn a_reference_gene_that_moves_alone_shows_its_shift() {
        let mut rows = Vec::new();
        for (s, group, r1, r2, r3) in [
            ("c1", "Control", 18.0, 20.0, 22.0),
            ("c2", "Control", 18.2, 20.2, 22.2),
            ("t1", "Treated", 18.5, 20.5, 23.5),
            ("t2", "Treated", 18.3, 20.3, 23.3),
        ] {
            rows.push((s, group, r1, r2, r3));
        }
        let samples: SampleCq = rows
            .iter()
            .map(|(s, _, a, b, c)| {
                (
                    s.to_string(),
                    [
                        ("R1".to_string(), *a),
                        ("R2".to_string(), *b),
                        ("R3".to_string(), *c),
                    ]
                    .into(),
                )
            })
            .collect();
        let groups: BTreeMap<String, String> = rows
            .iter()
            .map(|(s, g, ..)| (s.to_string(), g.to_string()))
            .collect();
        let refs: Vec<String> = vec!["R1".into(), "R2".into(), "R3".into()];
        let e = BTreeMap::new();
        let r3 = shifts(&samples, &e, &refs, "R3", &groups, "Control");
        assert_eq!(r3.len(), 1);
        assert!((r3[0].1 - 1.0).abs() < 1e-9, "{r3:?}");
        let r1 = shifts(&samples, &e, &refs, "R1", &groups, "Control");
        assert!((r1[0].1 + 0.5).abs() < 1e-9, "{r1:?}");
    }

    proptest! {
        /// Adding the same number of cycles to every Cq of a sample (more
        /// or less RNA) changes no relative expression.
        #[test]
        fn loading_changes_no_relative_expression(
            t in 15.0f64..35.0, r1 in 15.0f64..30.0, r2 in 15.0f64..30.0, load in -3.0f64..3.0,
        ) {
            let e = BTreeMap::new();
            let refs = vec!["R1".to_string(), "R2".to_string()];
            let a = cq(&[("s", &[("T", t), ("R1", r1), ("R2", r2)])]);
            let b = cq(&[("s", &[("T", t + load), ("R1", r1 + load), ("R2", r2 + load)])]);
            let ya = relative_expression(&a, &e, &refs, "T")["s"].unwrap();
            let yb = relative_expression(&b, &e, &refs, "T")["s"].unwrap();
            prop_assert!((ya - yb).abs() < 1e-9);
        }

        /// M doesn't change when every amount of a sample is doubled.
        #[test]
        fn m_ignores_how_much_each_sample_gave(
            values in proptest::collection::vec(proptest::collection::vec(-5.0f64..5.0, 4), 3),
            load in proptest::collection::vec(-3.0f64..3.0, 4),
        ) {
            let genes: Vec<(String, Vec<Option<f64>>)> = values
                .iter()
                .enumerate()
                .map(|(i, v)| (format!("G{i}"), v.iter().map(|x| Some(*x)).collect()))
                .collect();
            let shifted: Vec<(String, Vec<Option<f64>>)> = values
                .iter()
                .enumerate()
                .map(|(i, v)| (format!("G{i}"), v.iter().zip(&load).map(|(x, l)| Some(x + l)).collect()))
                .collect();
            let a = genorm_m(&genes);
            let b = genorm_m(&shifted);
            for (x, y) in a.iter().zip(&b) {
                prop_assert!((x.1 - y.1).abs() < 1e-9);
            }
        }
    }
}
