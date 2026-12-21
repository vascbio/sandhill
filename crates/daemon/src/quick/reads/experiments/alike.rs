//! Whether each sample's counts are most like those of its own
//! experiment's samples (`docs/design/experiment-groups-plan.md`, section
//! 3.4): the Experiments step's first line, from the run's table of all
//! samples. Each pair of samples is compared by the correlation of their
//! log counts per million over the genes the run detects; a sample whose
//! mean correlation with another experiment's samples is higher than with
//! its own experiment's may be in the wrong one, and is named.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use sandhill_proto::{ExperimentUnlike, ReadsSelection, ReadsSimilarity};

/// Genes with at least this many counts per million on average are
/// compared; the others are mostly noise.
const DETECTED_CPM: f64 = 1.0;

/// The samples, in the table's order, and each one's log2 counts per
/// million over the detected genes.
pub(crate) fn log_cpm(table: &Path) -> Result<(Vec<String>, Vec<Vec<f64>>)> {
    let text = fs::read_to_string(table)
        .with_context(|| format!("The count table {} can't be read.", table.display()))?;
    let mut lines = text.lines();
    let header = lines.next().context("The count table is empty.")?;
    let samples: Vec<String> = header.split('\t').skip(2).map(str::to_owned).collect();
    ensure!(!samples.is_empty(), "The count table has no samples.");
    let mut counts: Vec<Vec<f64>> = vec![Vec::new(); samples.len()];
    for line in lines.filter(|line| !line.is_empty()) {
        let values = line.split('\t').skip(2);
        let mut row = Vec::with_capacity(samples.len());
        for value in values {
            row.push(value.parse::<f64>().unwrap_or(0.).max(0.));
        }
        if row.len() != samples.len() {
            continue;
        }
        for (column, value) in counts.iter_mut().zip(row) {
            column.push(value);
        }
    }
    let totals: Vec<f64> = counts.iter().map(|c| c.iter().sum::<f64>()).collect();
    ensure!(
        totals.iter().all(|total| *total > 0.),
        "A sample in the count table has no counts."
    );
    let genes = counts[0].len();
    let cpm = |s: usize, g: usize| counts[s][g] * 1e6 / totals[s];
    let detected: Vec<usize> = (0..genes)
        .filter(|&g| {
            (0..samples.len()).map(|s| cpm(s, g)).sum::<f64>() / samples.len() as f64
                >= DETECTED_CPM
        })
        .collect();
    let values = (0..samples.len())
        .map(|s| detected.iter().map(|&g| (cpm(s, g) + 1.).log2()).collect())
        .collect();
    Ok((samples, values))
}

/// Pearson's correlation of two equally long series.
pub(crate) fn correlation(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len().min(b.len());
    if n < 2 {
        return 0.;
    }
    let mean = |x: &[f64]| x[..n].iter().sum::<f64>() / n as f64;
    let (ma, mb) = (mean(a), mean(b));
    let (mut ab, mut aa, mut bb) = (0., 0., 0.);
    for i in 0..n {
        let (x, y) = (a[i] - ma, b[i] - mb);
        ab += x * y;
        aa += x * x;
        bb += y * y;
    }
    if aa == 0. || bb == 0. {
        0.
    } else {
        ab / (aa * bb).sqrt()
    }
}

pub(super) fn similarity(
    samples: &[String],
    values: &[Vec<f64>],
    selection: &ReadsSelection,
) -> ReadsSimilarity {
    let mut ordered: Vec<usize> = (0..samples.len()).collect();
    let order: BTreeMap<_, _> = selection.experiments().into_iter().zip(0..).collect();
    ordered.sort_by_key(|&i| {
        selection
            .experiment_of(&samples[i])
            .and_then(|name| order.get(name))
            .copied()
            .unwrap_or(order.len())
    });
    let mut correlations = vec![vec![0.; ordered.len()]; ordered.len()];
    for (row, &i) in ordered.iter().enumerate() {
        for (col, &j) in ordered.iter().enumerate().take(row + 1) {
            let r = correlation(&values[i], &values[j]).clamp(-1., 1.) as f32;
            correlations[row][col] = r;
            correlations[col][row] = r;
        }
    }
    ReadsSimilarity {
        samples: ordered
            .into_iter()
            .map(|i| {
                let sample = &samples[i];
                (
                    sample.clone(),
                    selection.experiment_of(sample).map(str::to_owned),
                )
            })
            .collect(),
        correlations,
    }
}

/// The samples whose counts are most like another experiment's: each
/// sample of an experiment with two or more counted samples, compared by
/// its median correlation with its experiment's other samples and with
/// each other experiment's samples. The median, so one sample in the wrong
/// experiment doesn't make its experiment's other samples look unlike it.
pub(crate) fn unlike(
    samples: &[String],
    values: &[Vec<f64>],
    selection: &ReadsSelection,
) -> Vec<ExperimentUnlike> {
    let experiment = |s: usize| selection.experiment_of(&samples[s]);
    let mut members = BTreeMap::<&str, Vec<usize>>::new();
    for s in 0..samples.len() {
        if let Some(name) = experiment(s) {
            members.entry(name).or_default().push(s);
        }
    }
    let mut out = Vec::new();
    for s in 0..samples.len() {
        let Some(own) = experiment(s) else {
            continue;
        };
        let mean = |others: &[usize]| {
            let mut alike: Vec<f64> = others
                .iter()
                .copied()
                .filter(|&o| o != s)
                .map(|o| correlation(&values[s], &values[o]))
                .collect();
            alike.sort_by(f64::total_cmp);
            let n = alike.len();
            (n > 0).then(|| {
                if n % 2 == 1 {
                    alike[n / 2]
                } else {
                    (alike[n / 2 - 1] + alike[n / 2]) / 2.
                }
            })
        };
        let Some(with_own) = mean(&members[own]) else {
            continue;
        };
        let best = members
            .iter()
            .filter(|(name, _)| **name != own)
            .filter_map(|(name, others)| Some((*name, mean(others)?)))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((like, with_other)) = best
            && with_other > with_own
        {
            out.push(ExperimentUnlike {
                sample: samples[s].clone(),
                experiment: Some(own.to_owned()),
                like: like.to_owned(),
            });
        }
    }
    out
}
