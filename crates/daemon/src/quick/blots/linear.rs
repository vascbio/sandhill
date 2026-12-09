//! The linear range from a dilution series (phase 5 of
//! `docs/design/western-qpcr-plan.md`, Q1162): the longest run of
//! neighbouring loads over which an antibody's signal follows the amount
//! loaded, judged by a straight line on log–log axes reaching R² 0.98
//! (`BLOT_LINEAR_R2`), three steps at least. A rule fixed in code, so a
//! series is read the same way on every blot.

use sandhill_proto::BLOT_LINEAR_R2;

/// The fewest steps a range is found from.
pub(crate) const FEWEST: usize = 3;

/// R² of the straight line through `points` (x, y).
pub(crate) fn r_squared(points: &[(f64, f64)]) -> Option<f64> {
    let n = points.len() as f64;
    if points.len() < 2 {
        return None;
    }
    let mx = points.iter().map(|p| p.0).sum::<f64>() / n;
    let my = points.iter().map(|p| p.1).sum::<f64>() / n;
    let sxx: f64 = points.iter().map(|p| (p.0 - mx).powi(2)).sum();
    let syy: f64 = points.iter().map(|p| (p.1 - my).powi(2)).sum();
    let sxy: f64 = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    if sxx <= 0.0 || syy <= 0.0 {
        return None;
    }
    Some(sxy * sxy / (sxx * syy))
}

/// The run of loads that follows the amount: (lowest µg, highest µg, R²),
/// from (µg, signal) pairs; signals at or below 0 can't be on log axes
/// and are left out. Longest run first, then the better fit.
pub(crate) fn range(points: &[(f64, f64)]) -> Option<(f64, f64, f64)> {
    let mut usable: Vec<(f64, f64)> = points
        .iter()
        .copied()
        .filter(|&(load, signal)| load > 0.0 && signal > 0.0)
        .collect();
    usable.sort_by(|a, b| a.0.total_cmp(&b.0));
    let logs: Vec<(f64, f64)> = usable
        .iter()
        .map(|&(x, y)| (x.log10(), y.log10()))
        .collect();
    let mut best: Option<(usize, usize, f64)> = None;
    for i in 0..logs.len() {
        for j in (i + FEWEST - 1)..logs.len() {
            let Some(r2) = r_squared(&logs[i..=j]) else {
                continue;
            };
            // The signal must rise with the load, and fit the line.
            let rises = logs[j].1 > logs[i].1;
            if r2 < BLOT_LINEAR_R2 || !rises {
                continue;
            }
            let better = best.is_none_or(|(a, b, r)| {
                let (len, old) = (j - i, b - a);
                len > old || (len == old && r2 > r)
            });
            if better {
                best = Some((i, j, r2));
            }
        }
    }
    best.map(|(i, j, r2)| (usable[i].0, usable[j].0, r2))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOADS: [f64; 5] = [40.0, 20.0, 10.0, 5.0, 2.5];

    #[test]
    fn a_band_in_step_with_the_load_is_linear_over_the_whole_series() {
        let points: Vec<(f64, f64)> = LOADS.iter().map(|&l| (l, 1000.0 * l)).collect();
        let (low, high, r2) = range(&points).unwrap();
        assert_eq!((low, high), (2.5, 40.0));
        assert!(r2 > 0.999);
    }

    /// The planted top-out: GAPDH follows the load to 10 µg and then
    /// hardly grows, as the drawn blot shows it; its range is 2.5 to 10.
    #[test]
    fn a_band_that_tops_out_ends_its_range_where_it_flattens() {
        let signal = |l: f64| {
            if l <= 10.0 {
                900.0 * l
            } else {
                9_000.0 + 60.0 * (l - 10.0)
            }
        };
        let points: Vec<(f64, f64)> = LOADS.iter().map(|&l| (l, signal(l))).collect();
        let (low, high, _) = range(&points).unwrap();
        assert_eq!((low, high), (2.5, 10.0));
    }

    #[test]
    fn too_few_steps_or_a_flat_band_give_no_range() {
        assert_eq!(range(&[(40.0, 5.0), (20.0, 2.5)]), None);
        // The faintest steps had no band: three steps are still enough.
        let points = [
            (40.0, 4.0),
            (20.0, 2.0),
            (10.0, 1.0),
            (5.0, 0.0),
            (2.5, -3.0),
        ];
        assert_eq!(range(&points).map(|r| (r.0, r.1)), Some((10.0, 40.0)));
        let flat: Vec<(f64, f64)> = LOADS.iter().map(|&l| (l, 5_000.0)).collect();
        assert_eq!(range(&flat), None);
    }
}
