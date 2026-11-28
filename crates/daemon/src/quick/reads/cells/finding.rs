//! Ordmag and EmptyDrops_CR, ported from STAR 2.7.11b's
//! SoloFeature_cellFiltering.cpp and SoloFeature_emptyDrops_CR.cpp (STAR-MIT.txt).
//! The Good-Turing smoothing step follows David Elworthy's SimpleGoodTuring
//! implementation (SimpleGoodTuring-BSD.txt).

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::ops::Range;

use anyhow::Result;

/// Each droplet stores the indices and counts of its expressed genes.
pub type Droplet = Vec<(u32, u32)>;

#[derive(Clone)]
pub struct Options {
    pub expected_cells: usize,
    pub ambient_ranks: Range<usize>,
    pub min_candidate_molecules: u64,
    pub max_candidates: usize,
    pub simulations: u32,
    pub false_discovery_rate: f64,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            expected_cells: 3_000,
            ambient_ranks: 45_000..90_000,
            min_candidate_molecules: 500,
            max_candidates: 20_000,
            simulations: 10_000,
            false_discovery_rate: 0.01,
        }
    }
}

#[derive(Default)]
pub struct Calls {
    pub cells: Vec<usize>,
    pub minimum_molecules: u64,
    pub ordmag_cells: usize,
    pub ambient_droplets: usize,
    pub tested_droplets: usize,
}

pub fn find_cells(
    droplets: &[Droplet],
    genes: usize,
    options: &Options,
    stop: &dyn Fn() -> Result<()>,
) -> Result<Calls> {
    if droplets.is_empty() {
        return Ok(Calls::default());
    }
    let mut ranked: Vec<_> = droplets
        .iter()
        .enumerate()
        .map(|(index, counts)| {
            let total: u64 = counts.iter().map(|&(_, count)| u64::from(count)).sum();
            (Reverse(total), index)
        })
        .collect();
    ranked.sort_unstable();

    // The robust maximum is the 99th percentile of the expected top cells.
    let robust_rank = (0.01 * options.expected_cells as f64).round() as usize;
    let (Reverse(robust_maximum), _) = ranked[robust_rank.min(ranked.len() - 1)];
    let minimum = ((robust_maximum as f64 / 10.0).round() as u64).max(1);
    let above_cut = ranked.partition_point(|&(Reverse(total), _)| total >= minimum);
    let mut calls = Calls {
        cells: ranked[..above_cut]
            .iter()
            .map(|&(_, index)| index)
            .collect(),
        minimum_molecules: minimum,
        ordmag_cells: above_cut,
        ..Calls::default()
    };

    if above_cut == 0 || ranked.len() <= options.ambient_ranks.start {
        return Ok(calls);
    }

    // The lower bound for EmptyDrops candidates is 1% of the middle
    // ordmag cell's count, or the configured minimum if it is higher.
    let (Reverse(middle_cell), _) = ranked[above_cut / 2];
    let candidate_floor = options.min_candidate_molecules.max(middle_cell / 100);
    let candidates = &ranked[above_cut..];
    let eligible = candidates.partition_point(|&(Reverse(total), _)| total >= candidate_floor);
    let candidates = &candidates[..eligible.min(options.max_candidates)];
    if candidates.is_empty() {
        return Ok(calls);
    }

    let ambient = &ranked[options.ambient_ranks.start..options.ambient_ranks.end.min(ranked.len())];
    calls.ambient_droplets = ambient
        .iter()
        .filter(|&&(Reverse(total), _)| total > 0)
        .count();
    let Some(profile) = ambient_profile(droplets, ambient, genes) else {
        return Ok(calls);
    };
    calls.tested_droplets = candidates.len();
    let additions = empty_drops(droplets, candidates, &profile, options, stop)?;
    calls.cells.extend(additions);
    Ok(calls)
}

fn ambient_profile(
    droplets: &[Droplet],
    background: &[(Reverse<u64>, usize)],
    genes: usize,
) -> Option<Vec<f64>> {
    let mut detected = vec![false; genes];
    for &(gene, _) in droplets.iter().flatten() {
        detected[gene as usize] = true;
    }
    let mut pooled = vec![0_u64; genes];
    for &(_, barcode) in background {
        for &(gene, count) in &droplets[barcode] {
            pooled[gene as usize] += u64::from(count);
        }
    }

    let mut histogram: BTreeMap<u64, usize> = BTreeMap::new();
    for (&count, &seen) in pooled.iter().zip(&detected) {
        if seen {
            *histogram.entry(count).or_default() += 1;
        }
    }
    let unseen = histogram.remove(&0).unwrap_or_default();
    let (estimates, unseen_mass) = good_turing(&histogram)?;
    let unseen_weight = if unseen == 0 {
        0.0
    } else {
        unseen_mass / unseen as f64
    };
    let mut weights: Vec<_> = pooled
        .into_iter()
        .zip(detected)
        .map(|(count, seen)| match (count, seen) {
            (_, false) => 0.0,
            (0, true) => unseen_weight,
            (_, true) => estimates[&count],
        })
        .collect();
    let total = weights.iter().sum::<f64>();
    for weight in &mut weights {
        *weight /= total;
    }
    Some(weights)
}

/// Smooth the frequency of each positive count using Simple Good-Turing.
fn good_turing(histogram: &BTreeMap<u64, usize>) -> Option<(BTreeMap<u64, f64>, f64)> {
    if histogram.len() < 5 {
        return None;
    }
    let frequencies: Vec<_> = histogram
        .iter()
        .map(|(&count, &frequency)| (count, frequency))
        .collect();
    let observations = frequencies
        .iter()
        .map(|&(count, freq)| count as f64 * freq as f64)
        .sum::<f64>();
    let unseen_mass = *histogram.get(&1).unwrap_or(&0) as f64 / observations;

    let points: Vec<_> = frequencies
        .iter()
        .enumerate()
        .map(|(i, &(count, frequency))| {
            let previous = if i == 0 { 0 } else { frequencies[i - 1].0 };
            let following = frequencies
                .get(i + 1)
                .map_or(count + (count - previous), |row| row.0);
            (
                (count as f64).ln(),
                (2.0 * frequency as f64 / (following - previous) as f64).ln(),
            )
        })
        .collect();
    let (sum_x, sum_y) = points
        .iter()
        .fold((0.0, 0.0), |(sx, sy), &(x, y)| (sx + x, sy + y));
    let center_x = sum_x / points.len() as f64;
    let center_y = sum_y / points.len() as f64;
    let (variance, covariance) = points.iter().fold((0.0, 0.0), |(var, cov), &(x, y)| {
        (
            var + (x - center_x).powi(2),
            cov + (x - center_x) * (y - center_y),
        )
    });
    let slope = covariance / variance;

    let mut smoothing = false;
    let adjusted: Vec<_> = frequencies
        .iter()
        .map(|&(count, frequency)| {
            let next_count = (count + 1) as f64;
            let fitted = next_count * (slope * (next_count.ln() - (count as f64).ln())).exp();
            if !smoothing && let Some(&next_frequency) = histogram.get(&(count + 1)) {
                let ratio = next_frequency as f64 / frequency as f64;
                let observed = next_count * ratio;
                let uncertainty = next_count * (ratio * (1.0 + ratio) / frequency as f64).sqrt();
                if (observed - fitted).abs() > 1.96 * uncertainty {
                    return observed;
                }
            }
            smoothing = true;
            fitted
        })
        .collect();
    let corrected_total = frequencies
        .iter()
        .zip(&adjusted)
        .map(|(&(_, frequency), estimate)| frequency as f64 * estimate)
        .sum::<f64>();
    Some((
        frequencies
            .into_iter()
            .zip(adjusted)
            .map(|((count, _), adjusted)| (count, (1.0 - unseen_mass) * adjusted / corrected_total))
            .collect(),
        unseen_mass,
    ))
}

fn empty_drops(
    droplets: &[Droplet],
    candidates: &[(Reverse<u64>, usize)],
    profile: &[f64],
    options: &Options,
    stop: &dyn Fn() -> Result<()>,
) -> Result<Vec<usize>> {
    let (Reverse(maximum), _) = candidates[0];
    let maximum = maximum as usize;
    let logs: Vec<_> = (0..=maximum).map(|count| (count as f64).ln()).collect();
    let mut factorials = vec![0.0; maximum + 1];
    for n in 1..=maximum {
        factorials[n] = factorials[n - 1] + logs[n];
    }
    let log_profile: Vec<_> = profile.iter().map(|p| p.ln()).collect();

    // Group by depth so the same simulated sequence can be used for every
    // candidate. Each draw extends the previous multinomial likelihood.
    let mut depths: BTreeMap<usize, Vec<(usize, f64)>> = BTreeMap::new();
    for (position, &(Reverse(depth), barcode)) in candidates.iter().enumerate() {
        let depth = depth as usize;
        let log_probability =
            droplets[barcode]
                .iter()
                .fold(factorials[depth], |value, &(gene, count)| {
                    value - factorials[count as usize]
                        + log_profile[gene as usize] * f64::from(count)
                });
        depths
            .entry(depth)
            .or_default()
            .push((position, log_probability));
    }

    let mut draws = Vec::new();
    let mut sum = 0.0;
    for (gene, &p) in profile.iter().enumerate() {
        if p > 0.0 {
            sum += p;
            draws.push((sum, log_profile[gene]));
        }
    }
    let mut lower = vec![0_u32; candidates.len()];
    let mut simulated_counts = vec![0; draws.len()];
    for simulation in 1..=options.simulations {
        if simulation.is_multiple_of(8) {
            stop()?;
        }
        let mut seed = 19_760_110_u64 * u64::from(simulation);
        simulated_counts.fill(0);
        let mut probability = 0.0;
        let mut next_depth = depths.iter().peekable();
        for (count, &log_total) in logs.iter().enumerate().skip(1) {
            let random = uniform(&mut seed) * sum;
            let gene = draws
                .partition_point(|&(limit, _)| limit <= random)
                .min(draws.len() - 1);
            simulated_counts[gene] += 1;
            probability += draws[gene].1 + log_total - logs[simulated_counts[gene]];
            if let Some((&depth, observations)) = next_depth.peek().copied()
                && depth == count
            {
                for &(position, observed) in observations {
                    lower[position] += u32::from(probability < observed);
                }
                next_depth.next();
            }
        }
    }

    // The Benjamini-Hochberg step-up rule keeps all candidates up through
    // the last rank that satisfies the threshold.
    let mut p_values: Vec<_> = lower
        .into_iter()
        .enumerate()
        .map(|(position, below)| {
            (
                f64::from(below + 1) / (f64::from(options.simulations) + 1.0),
                position,
            )
        })
        .collect();
    p_values.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let discoveries = p_values
        .iter()
        .enumerate()
        .rfind(|&(index, &(p, _))| {
            p * p_values.len() as f64 <= options.false_discovery_rate * (index + 1) as f64
        })
        .map_or(0, |(index, _)| index + 1);
    Ok(p_values[..discoveries]
        .iter()
        .map(|&(_, position)| candidates[position].1)
        .collect())
}

/// SplitMix64 provides a reproducible stream for each simulation.
fn uniform(seed: &mut u64) -> f64 {
    *seed = seed.wrapping_add(0x9e3779b97f4a7c15);
    let mut bits = *seed;
    bits = (bits ^ (bits >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    bits = (bits ^ (bits >> 27)).wrapping_mul(0x94d049bb133111eb);
    ((bits ^ (bits >> 31)) >> 11) as f64 * (1.0 / (1_u64 << 53) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_cell_can_be_rescued_when_its_molecules_differ_from_empty_droplets() {
        let mut droplets = vec![vec![(5, 1000)]; 300];
        droplets.push(vec![(5, 80)]);
        for i in 0..2_600 {
            droplets.push(
                (0..5)
                    .map(|gene| (gene, 2 + (i + gene) % (3 + gene)))
                    .collect(),
            );
        }
        let options = Options {
            expected_cells: 300,
            ambient_ranks: 400..2900,
            min_candidate_molecules: 60,
            simulations: 300,
            ..Options::default()
        };
        let called = find_cells(&droplets, 6, &options, &|| Ok(())).unwrap();
        assert_eq!(called.ordmag_cells, 300);
        assert_eq!(called.tested_droplets, 1);
        assert_eq!(called.cells.len(), 301);
        assert!(called.cells.contains(&300));
    }
}
