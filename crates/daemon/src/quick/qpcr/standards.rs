//! A target's standard curve (section 11): its Cq against the log of the
//! amount, fitted by least squares over every standard well; the slope,
//! the efficiency 100 × (10^(−1/slope) − 1) with its 95% interval from
//! the slope's, and R².

use sandhill_proto::QpcrStandardFit;

/// The fit, or none with fewer than three dilution steps.
pub(super) fn fit(points: &[(f64, f64)]) -> Option<QpcrStandardFit> {
    let points: Vec<(f64, f64)> = points
        .iter()
        .filter(|(amount, cq)| *amount > 0.0 && amount.is_finite() && cq.is_finite())
        .map(|&(amount, cq)| (amount.log10(), cq))
        .collect();
    let mut steps: Vec<f64> = points.iter().map(|&(x, _)| x).collect();
    steps.sort_by(f64::total_cmp);
    steps.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    if steps.len() < 3 {
        return None;
    }
    let n = points.len() as f64;
    let mx = points.iter().map(|p| p.0).sum::<f64>() / n;
    let my = points.iter().map(|p| p.1).sum::<f64>() / n;
    let sxx: f64 = points.iter().map(|p| (p.0 - mx).powi(2)).sum();
    let sxy: f64 = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let syy: f64 = points.iter().map(|p| (p.1 - my).powi(2)).sum();
    if sxx <= 0.0 {
        return None;
    }
    let slope = sxy / sxx;
    let intercept = my - slope * mx;
    let residual: f64 = points
        .iter()
        .map(|p| (p.1 - intercept - slope * p.0).powi(2))
        .sum();
    let r2 = if syy > 0.0 { 1.0 - residual / syy } else { 1.0 };
    let efficiency = |s: f64| (s < 0.0).then(|| 100.0 * (10f64.powf(-1.0 / s) - 1.0));
    let df = points.len() - 2;
    let (low, high) = if df == 0 {
        (None, None)
    } else {
        let half = t_975(df as f64) * (residual / df as f64 / sxx).sqrt();
        // A steeper slope is a lower efficiency.
        (efficiency(slope - half), efficiency(slope + half))
    };
    Some(QpcrStandardFit {
        slope,
        intercept,
        r2,
        efficiency: efficiency(slope).unwrap_or(f64::MAX).min(1e6),
        low,
        high,
        wells: points.len() as u32,
        steps: steps.len() as u32,
        logs: steps.last().unwrap_or(&0.0) - steps.first().unwrap_or(&0.0),
    })
}

/// Student's t at 97.5%, for a two-sided 95% interval.
pub(super) fn t_975(df: f64) -> f64 {
    let (mut lo, mut hi) = (0.0, 1000.0);
    for _ in 0..200 {
        let mid = (lo + hi) / 2.0;
        if two_sided_p(mid, df) > 0.05 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo + hi) / 2.0
}

fn two_sided_p(t: f64, df: f64) -> f64 {
    incomplete_beta(df / 2.0, 0.5, df / (df + t * t))
}

/// The regularised incomplete beta function I_x(a, b).
fn incomplete_beta(a: f64, b: f64, x: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let front =
        (ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * x.ln() + b * (1.0 - x).ln()).exp();
    if x < (a + 1.0) / (a + b + 2.0) {
        front * continued_fraction(a, b, x) / a
    } else {
        1.0 - front * continued_fraction(b, a, 1.0 - x) / b
    }
}

fn continued_fraction(a: f64, b: f64, x: f64) -> f64 {
    let tiny = 1e-300;
    let mut c = 1.0;
    let mut d = 1.0 - (a + b) * x / (a + 1.0);
    d = 1.0 / if d.abs() < tiny { tiny } else { d };
    let mut h = d;
    for m in 1..300 {
        let m = f64::from(m);
        let m2 = 2.0 * m;
        for aa in [
            m * (b - m) * x / ((a + m2 - 1.0) * (a + m2)),
            -(a + m) * (a + b + m) * x / ((a + m2) * (a + m2 + 1.0)),
        ] {
            d = 1.0 + aa * d;
            d = 1.0 / if d.abs() < tiny { tiny } else { d };
            c = 1.0 + aa / c;
            c = if c.abs() < tiny { tiny } else { c };
            h *= d * c;
        }
        if (d * c - 1.0).abs() < 1e-15 {
            break;
        }
    }
    h
}

/// ln Γ(x), Lanczos' approximation (g = 7, nine terms).
fn ln_gamma(x: f64) -> f64 {
    const G: [f64; 9] = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    if x < 0.5 {
        return (std::f64::consts::PI / (std::f64::consts::PI * x).sin()).ln() - ln_gamma(1.0 - x);
    }
    let x = x - 1.0;
    let mut sum = G[0];
    for (i, g) in G.iter().enumerate().skip(1) {
        sum += g / (x + i as f64);
    }
    let t = x + 7.5;
    0.5 * (2.0 * std::f64::consts::PI).ln() + (x + 0.5) * t.ln() - t + sum.ln()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_quantiles_match_the_printed_tables() {
        for (df, t) in [
            (1.0, 12.7062),
            (2.0, 4.3027),
            (4.0, 2.7764),
            (10.0, 2.2281),
            (13.0, 2.1604),
            (30.0, 2.0423),
        ] {
            assert!((t_975(df) - t).abs() < 1e-3, "df {df}: {}", t_975(df));
        }
    }

    #[test]
    fn exact_doubling_fits_one_hundred_percent() {
        // A slope of −log2(10) is exactly 100%.
        let slope = -1.0 / 2f64.log10();
        let points: Vec<_> = (0..5)
            .flat_map(|step| {
                let amount = 10f64.powi(step);
                let cq = 35.0 + slope * f64::from(step);
                [(amount, cq), (amount, cq)]
            })
            .collect();
        let fit = fit(&points).unwrap();
        assert!((fit.slope - slope).abs() < 1e-9);
        assert!((fit.efficiency - 100.0).abs() < 1e-6);
        assert!((fit.r2 - 1.0).abs() < 1e-12);
        assert_eq!((fit.wells, fit.steps), (10, 5));
        assert!((fit.logs - 4.0).abs() < 1e-12);
        // No scatter: the interval closes on the efficiency.
        assert!((fit.low.unwrap() - 100.0).abs() < 1e-6);
        assert!((fit.high.unwrap() - 100.0).abs() < 1e-6);
    }

    #[test]
    fn a_small_worked_curve() {
        // Worked by hand: x = 0, 1, 2, y = 30, 26.7, 23.2.
        // mean x 1, mean y 26.633…; sxx 2; sxy −6.8; slope −3.4;
        // intercept 30.0333…; residuals −0.0333, 0.0667, −0.0333;
        // residual 0.006667; se 0.057735; t(1) 12.7062, so the slope's
        // interval is −4.134 to −2.666: 74.6% to 137.1%.
        let fit = fit(&[(1.0, 30.0), (10.0, 26.7), (100.0, 23.2)]).unwrap();
        assert!((fit.slope + 3.4).abs() < 1e-12);
        assert!((fit.intercept - 30.033_333_333).abs() < 1e-8);
        let e = 100.0 * (10f64.powf(1.0 / 3.4) - 1.0);
        assert!((fit.efficiency - e).abs() < 1e-9, "{}", fit.efficiency);
        assert!((fit.efficiency - 96.84).abs() < 0.01);
        let half = 12.7062 * (0.006_666_667f64 / 2.0).sqrt();
        let low = 100.0 * (10f64.powf(-1.0 / (-3.4 - half)) - 1.0);
        let high = 100.0 * (10f64.powf(-1.0 / (-3.4 + half)) - 1.0);
        assert!((fit.low.unwrap() - low).abs() < 0.05, "{:?} {low}", fit.low);
        assert!(
            (fit.high.unwrap() - high).abs() < 0.05,
            "{:?} {high}",
            fit.high
        );
        assert!((low - 74.57).abs() < 0.05 && (high - 137.1).abs() < 0.1);
        assert!((fit.r2 - (1.0 - 0.006_666_667 / 23.126_667)).abs() < 1e-6);
    }

    #[test]
    fn two_steps_are_not_a_curve() {
        assert!(fit(&[(1.0, 30.0), (10.0, 26.7), (10.0, 26.6)]).is_none());
        assert!(fit(&[(0.0, 30.0), (10.0, 26.7), (100.0, 23.2)]).is_none());
    }
}
