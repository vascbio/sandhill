//! The linear range from a dilution series (phase 5 of
//! `docs/design/western-qpcr-plan.md`, Q1162 and Q1203): the longest run
//! of neighbouring loads over which an antibody's signal follows the
//! amount loaded in proportion, judged by a straight line on log–log axes
//! reaching R² 0.98 (`BLOT_LINEAR_R2`) with a slope of 0.8 to 1.25
//! (`BLOT_LINEAR_SLOPE`), three steps at least. A signal in proportion to
//! the load (Janes 2015: y = bx) is a slope of 1 on log–log axes; 0.8 to
//! 1.25 is the same distance either side of 1 on the log scale, so a
//! twofold difference in load reads between 1.74-fold and 2.38-fold. A
//! rule fixed in code, so a series is read the same way on every blot.

use sandhill_proto::{BLOT_LINEAR_R2, BLOT_LINEAR_SLOPE};

/// The fewest steps a range is found from.
pub(crate) const FEWEST: usize = 3;

/// A run of neighbouring loads and its log–log line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Run {
    /// The lowest and highest load in the run, µg.
    pub low: f64,
    pub high: f64,
    pub r2: f64,
    pub slope: f64,
}

/// The straight line through `points` (x, y): its slope and R².
pub(crate) fn fit(points: &[(f64, f64)]) -> Option<(f64, f64)> {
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
    Some((sxy / sxx, sxy * sxy / (sxx * syy)))
}

/// Whether a log–log slope is the signal in proportion to the load.
pub(crate) fn in_proportion(slope: f64) -> bool {
    slope >= BLOT_LINEAR_SLOPE.0 && slope <= BLOT_LINEAR_SLOPE.1
}

/// The longest run of `points` (µg, signal) whose log–log line is
/// straight (R² 0.98 or more) and rising, and that `keep` accepts by its
/// slope; the better fit when two are as long. Signals at or below 0
/// can't be on log axes and are left out.
fn longest(points: &[(f64, f64)], keep: impl Fn(f64) -> bool) -> Option<Run> {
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
    let mut best: Option<(usize, usize, f64, f64)> = None;
    for i in 0..logs.len() {
        for j in (i + FEWEST - 1)..logs.len() {
            let Some((slope, r2)) = fit(&logs[i..=j]) else {
                continue;
            };
            if r2 < BLOT_LINEAR_R2 || slope <= 0.0 || !keep(slope) {
                continue;
            }
            let better = best.is_none_or(|(a, b, r, _)| {
                let (len, old) = (j - i, b - a);
                len > old || (len == old && r2 > r)
            });
            if better {
                best = Some((i, j, r2, slope));
            }
        }
    }
    best.map(|(i, j, r2, slope)| Run {
        low: usable[i].0,
        high: usable[j].0,
        r2,
        slope,
    })
}

/// The range: the longest run that follows the load in proportion.
pub(crate) fn range(points: &[(f64, f64)]) -> Option<Run> {
    longest(points, in_proportion)
}

/// The longest straight run whatever its slope, to say why there is no
/// range: a band that grows faster or slower than the load.
pub(crate) fn straight(points: &[(f64, f64)]) -> Option<Run> {
    longest(points, |_| true)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOADS: [f64; 5] = [40.0, 20.0, 10.0, 5.0, 2.5];

    #[test]
    fn a_band_in_step_with_the_load_is_linear_over_the_whole_series() {
        let points: Vec<(f64, f64)> = LOADS.iter().map(|&l| (l, 1000.0 * l)).collect();
        let r = range(&points).unwrap();
        assert_eq!((r.low, r.high), (2.5, 40.0));
        assert!(r.r2 > 0.999);
        assert!((r.slope - 1.0).abs() < 1e-9);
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
        let r = range(&points).unwrap();
        assert_eq!((r.low, r.high), (2.5, 10.0));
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
        assert_eq!(range(&points).map(|r| (r.low, r.high)), Some((10.0, 40.0)));
        let flat: Vec<(f64, f64)> = LOADS.iter().map(|&l| (l, 5_000.0)).collect();
        assert_eq!(range(&flat), None);
    }

    /// Q1203: a straight line is not enough. Pillai-Kastoori's ACTB rose
    /// five- to eightfold for each doubling of the load under 5 µg (a
    /// log–log R² of 1.00, a slope near 2.7); a band that grows as the
    /// load squared, or as its square root, has no range, and the words
    /// can say how steep it was.
    #[test]
    fn a_straight_band_out_of_proportion_with_the_load_has_no_range() {
        let power = |p: f64| -> Vec<(f64, f64)> { LOADS.iter().map(|&l| (l, l.powf(p))).collect() };
        for p in [2.7, 2.0, 1.3, 0.75, 0.5] {
            assert_eq!(range(&power(p)), None, "slope {p}");
            let s = straight(&power(p)).unwrap();
            assert!((s.slope - p).abs() < 1e-9 && (s.low, s.high) == (2.5, 40.0));
        }
        // Inside the window, near either end.
        for p in [0.81, 1.0, 1.24] {
            assert_eq!(
                range(&power(p)).map(|r| (r.low, r.high)),
                Some((2.5, 40.0)),
                "slope {p}"
            );
        }
        // A steep start, then in proportion: the range is the second part.
        let points = [
            (1.25, 0.004),
            (2.5, 0.031),
            (5.0, 0.17),
            (10.0, 0.34),
            (20.0, 0.66),
            (40.0, 1.35),
        ];
        let r = range(&points).unwrap();
        assert_eq!((r.low, r.high), (5.0, 40.0));
        assert!(in_proportion(r.slope));
    }
}
