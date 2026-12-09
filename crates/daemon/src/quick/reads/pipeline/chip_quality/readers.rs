//! Readers for nf-core/chipseq's own quality files: phantompeakqualtools'
//! strand cross-correlation and deepTools' fingerprint
//! (`docs/design/chip-cut-plan.md`, sections 3 and 9).

/// phantompeakqualtools' `run_spp.R -out` line for one sample.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Spp {
    /// The reads the tool read.
    pub reads: Option<u64>,
    /// The fragment length with the highest correlation, in bases.
    pub fragment: Option<i32>,
    pub nsc: f64,
    pub rsc: f64,
}

/// The first data line of an `spp.out` file: tab-separated, the file, the
/// reads, the fragment lengths (a comma list, best first), their
/// correlations, the read length, its correlation, the lowest point and
/// its correlation, NSC, RSC and the quality tag.
pub(crate) fn spp(text: &str) -> Option<Spp> {
    let line = text
        .lines()
        .find(|line| !line.trim().is_empty() && !line.starts_with('#'))?;
    let fields: Vec<&str> = line.split('\t').collect();
    if fields.len() < 10 {
        return None;
    }
    let number = |field: &str| field.trim().parse::<f64>().ok().filter(|v| v.is_finite());
    Some(Spp {
        reads: fields[1].trim().parse().ok(),
        fragment: fields[2]
            .split(',')
            .next()
            .and_then(|first| first.trim().parse().ok()),
        nsc: number(fields[8])?,
        rsc: number(fields[9])?,
    })
}

/// nf-core's `*.spp_correlation_mqc.tsv`: MultiQC's `#` lines, then
/// `shift,correlation` rows, in order of shift.
pub(crate) fn correlation(text: &str) -> Vec<(i32, f64)> {
    let mut rows: Vec<(i32, f64)> = text
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            // MultiQC's file: "shift value", a space between (the pinned
            // nf-core/chipseq on ENCODE's CTCF, 2026-12-08); commas too.
            let line = line.trim();
            let (shift, value) = line
                .split_once(',')
                .or_else(|| line.split_once(char::is_whitespace))?;
            let shift = shift.trim().parse::<f64>().ok()?;
            let value = value.trim().parse::<f64>().ok().filter(|v| v.is_finite())?;
            (shift.is_finite() && shift.fract() == 0.0).then_some((shift as i32, value))
        })
        .collect();
    rows.sort_by_key(|row| row.0);
    rows.dedup_by_key(|row| row.0);
    rows
}

/// One sample's mapped and total reads from MultiQC's samtools flagstat
/// data (`ID:` then indented `mapped_passed:` and `total_passed:`).
pub(crate) fn multiqc_flagstat(text: &str, id: &str) -> Option<(u64, u64)> {
    let mut lines = text
        .lines()
        .skip_while(|line| line.trim_end() != format!("{id}:"))
        .skip(1)
        .take_while(|line| line.starts_with(' '));
    let (mut mapped, mut total) = (None, None);
    // Only the two fields: others may be `.nan` (no paired reads).
    let number = |value: &str| value.trim().parse::<f64>().ok().filter(|v| *v >= 0.0);
    for line in lines.by_ref() {
        match line.trim().split_once(':') {
            Some(("mapped_passed", value)) => mapped = number(value).map(|v| v as u64),
            Some(("total_passed", value)) => total = number(value).map(|v| v as u64),
            _ => {}
        }
    }
    mapped.zip(total)
}

/// One BAM file's fingerprint: its label and the curve as `points` pairs of
/// the share of bins and the share of reads, both from zero to one, the
/// emptiest bins first (as deepTools draws it).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Fingerprint {
    pub label: String,
    pub curve: Vec<(f64, f64)>,
}

/// deepTools' `--outRawCounts` file: a `#plotFingerprint` line, the
/// quoted labels, then one row of counts per sampled bin.
pub(crate) fn fingerprint(text: &str, points: usize) -> Vec<Fingerprint> {
    let mut lines = text.lines().filter(|line| !line.trim().is_empty());
    let mut labels = Vec::new();
    for line in lines.by_ref() {
        if line.starts_with("#") {
            continue;
        }
        labels = line
            .split('\t')
            .map(|label| label.trim().trim_matches('\'').to_owned())
            .collect();
        break;
    }
    if labels.is_empty() {
        return Vec::new();
    }
    let mut columns: Vec<Vec<f64>> = vec![Vec::new(); labels.len()];
    for line in lines {
        let values: Vec<f64> = line
            .split('\t')
            .filter_map(|value| value.trim().parse::<f64>().ok())
            .collect();
        if values.len() != labels.len() || values.iter().any(|v| !v.is_finite() || *v < 0.0) {
            continue;
        }
        for (column, value) in columns.iter_mut().zip(values) {
            column.push(value);
        }
    }
    labels
        .into_iter()
        .zip(columns)
        .filter_map(|(label, mut counts)| {
            let total: f64 = counts.iter().sum();
            if counts.len() < 2 || total <= 0.0 {
                return None;
            }
            counts.sort_by(f64::total_cmp);
            let mut running = 0.0;
            let cumulative: Vec<f64> = counts
                .iter()
                .map(|count| {
                    running += count;
                    running / total
                })
                .collect();
            let n = cumulative.len();
            let points = points.max(2);
            let curve = (0..points)
                .map(|i| {
                    let x = i as f64 / (points - 1) as f64;
                    let at = ((x * n as f64).ceil() as usize).clamp(1, n) - 1;
                    (x, if i == 0 { 0.0 } else { cumulative[at] })
                })
                .collect();
            Some(Fingerprint { label, curve })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn spp_reads_nsc_rsc_and_the_best_fragment_length() {
        let line = "K562_CTCF_REP1.mLb.clN.sorted.bam\t6087212\t195,1500\t0.2195,0.1980\t35\t0.1704\t1500\t0.1513\t1.450891\t1.564903\t2\n";
        let read = spp(line).unwrap();
        assert_eq!(read.reads, Some(6_087_212));
        assert_eq!(read.fragment, Some(195));
        assert!((read.nsc - 1.450891).abs() < 1e-9);
        assert!((read.rsc - 1.564903).abs() < 1e-9);
        assert_eq!(spp("too\tshort\n"), None);
        assert_eq!(spp("a\t1\t2\t3\t4\t5\t6\t7\tNaN\t0.5\t1\n"), None);
    }

    #[test]
    fn the_correlation_skips_multiqc_header_lines_and_sorts_by_shift() {
        let text = "#id: 'strand_shift_correlation'\n#plot_type: 'linegraph'\n10,0.21\n-5,0.20\n0,0.205\nx,1\n";
        assert_eq!(correlation(text), vec![(-5, 0.20), (0, 0.205), (10, 0.21)]);
        // The pinned release writes "shift value", a space between
        // (ENCODE's CTCF run, 2026-12-08).
        let real = "#id: 'strand_shift_correlation'\n#description: \"generated using run_spp.R\n#              <a href='x'>y</a>.\"\n1495 0.0425549556655091\n1500 0.0425577619667439\n";
        assert_eq!(
            correlation(real),
            vec![(1495, 0.0425549556655091), (1500, 0.0425577619667439)]
        );
    }

    #[test]
    fn multiqcs_flagstat_data_gives_one_samples_mapped_and_total_reads() {
        let text = "GM12878_REP1:\n  mapped_failed_pct: .nan\n  mapped_passed: 7431783\n  properly paired_passed_pct: .nan\n  total_passed: 12420905\nGM12878_REP2:\n  mapped_passed: 17360759.0\n  total_passed: 23711782.0\n";
        assert_eq!(
            multiqc_flagstat(text, "GM12878_REP1"),
            Some((7_431_783, 12_420_905))
        );
        assert_eq!(
            multiqc_flagstat(text, "GM12878_REP2"),
            Some((17_360_759, 23_711_782))
        );
        assert_eq!(multiqc_flagstat(text, "GM12878_REP"), None);
    }

    #[test]
    fn a_fingerprint_rises_from_zero_to_one_for_each_labelled_file() {
        let text = "#plotFingerprint --outRawCounts\n'K562_CTCF_REP1'\t'K562_input_REP1'\n0\t2\n0\t2\n10\t2\n0\t2\n";
        let curves = fingerprint(text, 5);
        assert_eq!(curves.len(), 2);
        assert_eq!(curves[0].label, "K562_CTCF_REP1");
        assert_eq!(curves[0].curve.first(), Some(&(0.0, 0.0)));
        assert_eq!(curves[0].curve.last(), Some(&(1.0, 1.0)));
        // All of the sample's reads are in one bin of four: flat, then up.
        assert_eq!(curves[0].curve[2], (0.5, 0.0));
        // The input's are spread evenly: the diagonal.
        assert_eq!(curves[1].curve[2], (0.5, 0.5));
    }

    proptest! {
        /// Any counts give curves that start at zero, never fall, and end at one.
        #[test]
        fn fingerprint_curves_never_fall(rows in prop::collection::vec((0u32..1000, 0u32..1000), 2..60), points in 2usize..50) {
            let mut text = String::from("#plotFingerprint --outRawCounts\n'a'\t'b'\n");
            for (a, b) in &rows {
                text.push_str(&format!("{a}\t{b}\n"));
            }
            for curve in fingerprint(&text, points) {
                prop_assert_eq!(curve.curve.len(), points);
                prop_assert_eq!(curve.curve[0], (0.0, 0.0));
                prop_assert!((curve.curve[points - 1].1 - 1.0).abs() < 1e-9);
                for pair in curve.curve.windows(2) {
                    prop_assert!(pair[1].0 > pair[0].0);
                    prop_assert!(pair[1].1 + 1e-12 >= pair[0].1);
                }
            }
        }
    }
}
