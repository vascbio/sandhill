//! How a number is written in the tables beside a result. The sentence over
//! them, the figure and Methods are written by R (`stats.R`'s `num`, `sig2`,
//! `fixed`, `per_cent` and `pval`), and a number must read the same in both:
//! both round what R hands over, a number's 15 digits, and one halfway
//! between two goes where R's own `signif` and `round` put it (4.425 is
//! 4.42).

/// The number as R hands it over, 15 digits, whatever it was worked out as
/// here.
fn handed(x: f64) -> f64 {
    format!("{x:.14e}").parse().unwrap_or(x)
}

/// `x` to `digits` significant digits, as R's `signif` gives it.
fn signif(x: f64, digits: i32) -> f64 {
    let x = handed(x);
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    let after = digits - 1 - x.abs().log10().floor() as i32;
    let ten = 10f64.powi(after.abs());
    if after > 0 {
        (x * ten).round_ties_even() / ten
    } else {
        (x / ten).round_ties_even() * ten
    }
}

/// How many decimals show `digits` significant digits of a rounded number.
fn decimals(rounded: f64, digits: i32) -> usize {
    if rounded == 0.0 {
        return 0;
    }
    (digits - 1 - rounded.abs().log10().floor() as i32).max(0) as usize
}

/// The digits with thousands marked and a real minus.
fn marked(rounded: f64, digits: &str) -> String {
    let (whole, rest) = digits.split_at(digits.find('.').unwrap_or(digits.len()));
    let mut out = String::from(if rounded < 0.0 { "−" } else { "" });
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out + rest
}

/// A number as the Guides write it: three significant digits, a real
/// minus, thousands marked (`24.4`, `−0.7`, `1,250`).
pub fn num(x: f64) -> String {
    sig(x, 3)
}

/// A number to `digits` significant digits, as [`num`] writes it.
pub fn sig(x: f64, digits: i32) -> String {
    if !x.is_finite() {
        return "NA".into();
    }
    let rounded = signif(x, digits);
    let text = format!("{:.*}", decimals(rounded, digits), rounded.abs());
    let short = match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.'),
        false => &text,
    };
    marked(rounded, short)
}

/// A number to `digits` significant digits, keeping a last 0 (`0.70`,
/// `2.0`), as the drawings write an IC50 or a hazard ratio.
pub fn sig_kept(x: f64, digits: i32) -> String {
    if !x.is_finite() {
        return "NA".into();
    }
    let rounded = signif(x, digits);
    marked(
        rounded,
        &format!("{:.*}", decimals(rounded, digits), rounded.abs()),
    )
}

/// A number to so many decimals: a correlation, an absorbance.
pub fn fixed(x: f64, decimals: usize) -> String {
    format!("{:.*}", decimals, handed(x))
}

/// A share in whole per cents, or a difference of two in whole points.
pub fn per_cent(share: f64) -> i64 {
    (100.0 * handed(share)).round_ties_even() as i64
}

/// A p-value as the Guides write it: two decimals, more when small,
/// "< 0.0001" below that.
pub fn p_value(p: f64) -> String {
    if !p.is_finite() {
        return "NA".into();
    }
    match handed(p) {
        p if p < 1e-4 => "< 0.0001".into(),
        p if p < 0.001 => format!("{p:.4}"),
        p if p < 0.01 => format!("{p:.3}"),
        p => format!("{p:.2}"),
    }
}

/// "p < 0.0001" or "p = 0.08".
pub fn p_words(p: f64) -> String {
    if p.is_finite() && handed(p) < 1e-4 {
        "p < 0.0001".into()
    } else {
        format!("p = {}", p_value(p))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

    use proptest::prelude::*;
    use sandhill_daemon::quick::compare_script::STATS_R;
    use sandhill_daemon::test_runtime;

    use super::*;

    /// Everything a number is written as: with 3, 2 and 6 digits, with 2 and
    /// its last 0, to 2 and 0 decimals, as a share, as a p-value.
    fn written(x: f64) -> Vec<String> {
        vec![
            num(x),
            sig(x, 2),
            sig(x, 6),
            sig_kept(x, 2),
            fixed(x, 2),
            fixed(x, 0),
            match x.abs() <= 1.0 {
                true => format!("{}%", per_cent(x)),
                false => "no share".into(),
            },
            p_words(x),
        ]
    }

    /// The numbers of `tests/fixtures/written-numbers.json`, which the
    /// engine's test holds against R's own words
    /// (`the_words_about_a_figure_say_what_it_draws`).
    #[test]
    fn numbers_are_written_as_r_writes_them() {
        let text = include_str!("../../../../tests/fixtures/written-numbers.json");
        let cases: Vec<(f64, Vec<String>)> = serde_json::from_str(text).unwrap();
        for (x, want) in cases {
            assert_eq!(written(x), want, "{x}");
        }
        assert_eq!(num(f64::NAN), "NA");
        assert_eq!(p_words(f64::NAN), "p = NA");
    }

    /// An R that writes each number it is sent as the sentences do.
    struct R {
        child: Child,
        to: ChildStdin,
        from: BufReader<ChildStdout>,
        _folder: tempfile::TempDir,
    }

    impl R {
        fn start(rscript: &std::path::Path) -> Self {
            let folder = tempfile::tempdir().unwrap();
            let code = r#"
w <- sandhill_compare
from <- file("stdin", "r")
while (length(line <- readLines(from, 1L))) {
  x <- as.numeric(line)
  cat(w$num(x), w$num(x, 2L), w$num(x, 6L), w$sig2(x), w$fixed(x, 2L), w$fixed(x, 0L), if (abs(x) <= 1) w$pct(x) else "no share", w$pword(x), sep = "|")
  cat("\n")
  flush(stdout())
}
"#;
            let script = folder.path().join("write.R");
            std::fs::write(&script, format!("{STATS_R}\n{code}")).unwrap();
            let mut child = Command::new(rscript)
                .arg("--vanilla")
                .arg(&script)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            Self {
                to: child.stdin.take().unwrap(),
                from: BufReader::new(child.stdout.take().unwrap()),
                child,
                _folder: folder,
            }
        }

        fn written(&mut self, x: f64) -> Vec<String> {
            writeln!(self.to, "{}", bits(x)).unwrap();
            let mut line = String::new();
            self.from.read_line(&mut line).unwrap();
            line.trim_end().split('|').map(str::to_string).collect()
        }
    }

    impl Drop for R {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    /// The number itself, to its last bit, as R reads it.
    fn bits(x: f64) -> String {
        let sign = if x.is_sign_negative() { "-" } else { "" };
        if x == 0.0 {
            return format!("{sign}0");
        }
        let raw = x.abs().to_bits();
        let power = (raw >> 52) as i64 - 1023;
        format!("{sign}0x1.{:013x}p{power:+}", raw & ((1 << 52) - 1))
    }

    /// What a table's numbers can be: a few digits, so that many lie halfway
    /// between two; the same with what working them out leaves behind; any.
    fn numbers() -> impl Strategy<Value = f64> {
        let short = || (0..2_000_000i64, 0..9i32).prop_map(|(n, k)| n as f64 / 10f64.powi(k));
        let worked_out = (short(), -9..10i64)
            .prop_map(|(x, bits)| f64::from_bits((x.to_bits() as i64 + bits).max(0) as u64))
            .prop_filter("a number a table can hold", |x| *x == 0.0 || *x > 1e-300);
        let long = (1.0..10.0f64, -12..13i32).prop_map(|(x, k)| x * 10f64.powi(k));
        let share = (0..400u32, 1..400u32).prop_map(|(a, n)| f64::from(a.min(n)) / f64::from(n));
        (
            prop_oneof![short(), worked_out, long, share, 0.0..1.0f64],
            any::<bool>(),
        )
            .prop_map(|(x, below)| if below { -x } else { x })
    }

    /// A number reads the same in a table as in the sentence over it, on the
    /// figure and in Methods: R writes those, Sandhill the table, from the 15
    /// digits that R hands over.
    #[test]
    fn tables_write_a_number_as_r_does() {
        let Some(rscript) = test_runtime::test_rscript() else {
            return;
        };
        let r = RefCell::new(R::start(&rscript));
        proptest!(|(x in numbers())| {
            let handed_over: f64 = format!("{x:.14e}").parse().unwrap();
            prop_assert_eq!(written(handed_over), r.borrow_mut().written(x), "{:e}", x);
        });
    }

    proptest! {
        /// The table's number is the nearest one with its digits, and a
        /// number and its negative read alike.
        #[test]
        fn a_written_number_is_the_nearest(x in numbers()) {
            let read = |text: String| -> f64 {
                text.replace(',', "").replace('−', "-").parse().unwrap()
            };
            for digits in [2, 3, 6] {
                let y = read(sig(x, digits));
                prop_assert_eq!(read(sig_kept(x, digits)), y);
                if x == 0.0 {
                    prop_assert_eq!(y, 0.0);
                    continue;
                }
                let half = 0.5 * 10f64.powi(x.abs().log10().floor() as i32 + 1 - digits);
                prop_assert!((x - y).abs() <= half * (1.0 + 1e-6), "{} as {}", x, y);
                prop_assert_eq!(read(sig(-x, digits)), -y);
            }
        }
    }
}
