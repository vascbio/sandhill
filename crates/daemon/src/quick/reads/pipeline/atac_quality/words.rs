//! Read quality's ENCODE bands and the words shown beside the figures.

use sandhill_proto::{AtacQualitySample, GuidedCheck, GuidedOutcome as Mark, ReadsOrganism};

pub(super) const NOTES: [&str; 3] = [
    "BWA places almost every read somewhere, so the aligned share says little about the organism. The high-quality share (nonduplicate, properly paired autosomal reads at mapping quality 30 or more) is checked too: under 50% asks whether the organism, duplicates or mitochondria are the cause.",
    "Mitochondrial reads are counted before filtering; their cost shows in usable fragments.",
    "Sandhill’s FRiP counts each fragment once across the consensus regions. ENCODE’s benchmark uses its own reproducible peaks, so compare with care.",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Measure {
    Alignment,
    Usable,
    Nonduplicate,
    FragmentSizes,
    Tss,
    Frip,
    Peaks,
    HighQuality,
}

enum Assessment {
    Check(GuidedCheck),
    Note(String),
}

impl Measure {
    const ALL: [Self; 8] = [
        Self::Alignment,
        Self::Usable,
        Self::Nonduplicate,
        Self::FragmentSizes,
        Self::Tss,
        Self::Frip,
        Self::Peaks,
        Self::HighQuality,
    ];

    fn value(self, s: &AtacQualitySample) -> Option<f64> {
        match self {
            Self::Alignment => Some(s.alignment? * 100.),
            Self::Usable => Some(s.usable_fragments? as f64 / 1_000_000.),
            Self::Nonduplicate => Some((1. - s.duplicate_autosomal?) * 100.),
            Self::FragmentSizes => {
                super::fragment_pattern(&s.fragment_sizes).map(|ok| if ok { 1. } else { 0. })
            }
            Self::Tss => s.tss_enrichment,
            Self::Frip => Some(s.frip? * 100.),
            Self::Peaks => s.peaks.map(|n| n as f64),
            Self::HighQuality => Some(s.high_quality_autosomal_share? * 100.),
        }
    }

    fn check(
        self,
        sample: &AtacQualitySample,
        value: f64,
        organism: ReadsOrganism,
        median: f64,
    ) -> Option<Assessment> {
        let name = &sample.sample;
        let (outcome, text) = match self {
            Self::Alignment => (
                band(value, 80., 95., false),
                format!(
                    "{name}: {value:.1}% aligned. ENCODE says above 95% is ideal and above 80% may be acceptable."
                ),
            ),
            Self::Usable => {
                let outcome = band(value, 10., 25., true);
                let unit = if sample.paired { "fragments" } else { "reads" };
                let depth = if (9.95..10.).contains(&value) || (24.95..25.).contains(&value) {
                    format!("{value:.6}").trim_end_matches('0').into()
                } else {
                    format!("{value:.1}")
                };
                let detail = if outcome == Some(Mark::Fail) {
                    "This is below Sandhill’s warning line of 10 million."
                } else {
                    "ENCODE’s target is 25 million per replicate."
                };
                (
                    outcome,
                    format!("{name}: {depth} million usable {unit}. {detail}"),
                )
            }
            Self::Nonduplicate => (
                band(value, 70., 90., false),
                format!(
                    "{name}: {value:.1}% of autosomal reads are nonduplicates. The ENCODE library-complexity bands are above 90%, 70–90%, and below 70%. This is a stand-in for ENCODE’s NRF."
                ),
            ),
            Self::FragmentSizes => {
                if value > 0. {
                    (
                        Some(Mark::Pass),
                        format!(
                            "{name}: Both fragment-size features are visible, a peak under 100 bases and a bump from 147 to 294."
                        ),
                    )
                } else {
                    (
                        Some(Mark::Warning),
                        format!(
                            "{name}: Sandhill’s fragment-size check did not find both features. ENCODE expects a peak under 100 bases and a bump from 147 to 294 bases."
                        ),
                    )
                }
            }
            Self::Tss => {
                let (acceptable, ideal, source) = tss_bands(organism)?;
                (
                    band(value, acceptable, ideal, false),
                    format!(
                        "{name}: TSS enrichment is {value:.1}. {source} are below {acceptable}, {acceptable}–{ideal}, and above {ideal}."
                    ),
                )
            }
            Self::Frip => (
                band(value, 20., 30., false),
                format!(
                    "{name}: {value:.1}% of fragments counted were in consensus regions. ENCODE’s peak benchmark is above 30%, with above 20% acceptable."
                ),
            ),
            Self::Peaks => {
                let peaks = whole(value);
                if value * 3. < median {
                    (
                        Some(Mark::Warning),
                        format!(
                            "{name}: {peaks} peaks, fewer than a third of the study median ({}).",
                            whole(median)
                        ),
                    )
                } else if value == 0. {
                    return None;
                } else {
                    (Some(Mark::Pass), format!("{name}: {peaks} peaks."))
                }
            }
            Self::HighQuality if value < 50. => (
                Some(Mark::Warning),
                format!(
                    "{name}: {value:.1}% are high-quality autosomal alignments. Check the organism, duplicate and mitochondrial shares."
                ),
            ),
            Self::HighQuality => return None,
        };
        Some(match outcome {
            Some(outcome) => Assessment::Check(GuidedCheck { outcome, text }),
            None => Assessment::Note(text),
        })
    }

    fn pass(
        self,
        passed: &[(usize, f64)],
        samples: &[AtacQualitySample],
        organism: ReadsOrganism,
        flagged: bool,
    ) -> Option<GuidedCheck> {
        let n = passed.len();
        let scope = if n == samples.len() {
            "in every sample".to_string()
        } else if flagged {
            format!(
                "in the other {n} {}",
                if n == 1 { "sample" } else { "samples" }
            )
        } else {
            format!(
                "in {n} measured {}",
                if n == 1 { "sample" } else { "samples" }
            )
        };
        let values = || passed.iter().map(|&(_, value)| value);
        let pct = |value| format!("{value:.1}%");
        let one = |value| format!("{value:.1}");
        let text = match self {
            Self::Alignment => format!(
                "Aligned: {}, above ENCODE’s 95% {scope}.",
                range(values(), pct)?
            ),
            Self::Usable => {
                let unit = read_unit(passed.iter().map(|&(i, _)| &samples[i]), "fragments");
                let unit = format!("Usable {unit}");
                format!(
                    "{unit}: {} million {scope}, at or above ENCODE’s 25 million per replicate.",
                    range(values(), one)?
                )
            }
            Self::Nonduplicate => format!(
                "Nonduplicates: {} of autosomal reads, in ENCODE’s best band (above 90%) {scope}. A stand-in for ENCODE’s NRF.",
                range(values(), pct)?
            ),
            Self::FragmentSizes => {
                passed.first()?;
                format!(
                    "Fragment sizes: both features {scope}, a peak under 100 bases and a bump from 147 to 294."
                )
            }
            Self::Tss => {
                let (_, ideal, source) = tss_bands(organism)?;
                format!(
                    "TSS enrichment: {}, above {ideal} {scope} ({source}).",
                    range(values(), one)?
                )
            }
            Self::Frip => format!(
                "FRiP: {} of fragments in the consensus regions, above 30% {scope}.",
                range(values(), |n| format!("{n:.0}%"))?
            ),
            Self::Peaks => {
                if flagged {
                    format!(
                        "Peaks: {} in the other samples, at least a third of the median.",
                        range(values(), whole)?
                    )
                } else {
                    format!(
                        "Peaks: {} per sample; none under a third of the median.",
                        range(values(), whole)?
                    )
                }
            }
            Self::HighQuality => return None,
        };
        Some(GuidedCheck {
            outcome: Mark::Pass,
            text,
        })
    }
}

fn band(value: f64, acceptable: f64, ideal: f64, include_ideal: bool) -> Option<Mark> {
    if value > ideal || (include_ideal && value == ideal) {
        Some(Mark::Pass)
    } else if value >= acceptable {
        None
    } else {
        Some(Mark::Fail)
    }
}

fn tss_bands(organism: ReadsOrganism) -> Option<(f64, f64, &'static str)> {
    match organism {
        ReadsOrganism::Human => Some((5., 7., "ENCODE’s GRCh38 bands")),
        ReadsOrganism::Mouse => Some((10., 15., "ENCODE’s mm10 bands, proposed for GRCm39")),
        _ => None,
    }
}

pub(super) fn assess(
    samples: &mut [AtacQualitySample],
    organism: ReadsOrganism,
) -> (Vec<GuidedCheck>, Vec<String>) {
    let mut peaks: Vec<_> = samples.iter().filter_map(|sample| sample.peaks).collect();
    peaks.sort_unstable();
    let median = if peaks.is_empty() {
        0.
    } else {
        (peaks[(peaks.len() - 1) / 2] as f64 + peaks[peaks.len() / 2] as f64) / 2.
    };
    for sample in samples.iter_mut() {
        sample.checks.clear();
    }
    let mut passes = Vec::new();
    let mut flags = Vec::new();
    let mut advisories = Vec::new();
    for measure in Measure::ALL {
        let mut passed = Vec::new();
        let before = flags.len();
        let before_notes = advisories.len();
        for (i, sample) in samples.iter_mut().enumerate() {
            if let Some(value) = measure.value(sample)
                && let Some(assessment) = measure.check(sample, value, organism, median)
            {
                match assessment {
                    Assessment::Check(check) => {
                        if check.outcome == Mark::Pass {
                            passed.push((i, value));
                        } else {
                            flags.push(check.clone());
                        }
                        sample.checks.push(check);
                    }
                    Assessment::Note(note) => advisories.push(note),
                }
            }
        }
        let has_other_bands = flags.len() != before || advisories.len() != before_notes;
        passes.extend(measure.pass(&passed, samples, organism, has_other_bands));
    }
    passes.extend(flags);
    (passes, advisories)
}

fn read_unit<'a>(
    samples: impl Iterator<Item = &'a AtacQualitySample> + Clone,
    paired: &'static str,
) -> &'static str {
    match (
        samples.clone().any(|s| s.paired),
        samples.clone().any(|s| !s.paired),
    ) {
        (true, true) if paired == "read pairs" => "reads or read pairs",
        (true, true) => "reads or fragments",
        (false, true) => "reads",
        _ => paired,
    }
}

fn range(values: impl Iterator<Item = f64>, format: impl Fn(f64) -> String) -> Option<String> {
    let mut values = values;
    let first = values.next()?;
    let (low, high) = values.fold((first, first), |(low, high), n| (low.min(n), high.max(n)));
    let (low, high) = (format(low), format(high));
    Some(if low == high {
        low
    } else {
        format!("{low} to {high}")
    })
}

fn whole(value: f64) -> String {
    let raw = format!("{value:.0}");
    let mut output = String::new();
    for (i, digit) in raw.char_indices() {
        if i != 0 && (raw.len() - i).is_multiple_of(3) {
            output.push(',');
        }
        output.push(digit);
    }
    output
}

pub(super) fn sentence(samples: &[AtacQualitySample]) -> String {
    let n = samples.len();
    let mut sentence = format!("{n} {}", if n == 1 { "sample" } else { "samples" });
    if let Some(reads) = range(
        samples
            .iter()
            .filter_map(|s| s.reads.map(|n| n as f64 / 1_000_000.)),
        |n| format!("{n:.0}"),
    ) {
        let unit = read_unit(samples.iter(), "read pairs");
        let each = if n > 1 { " each" } else { "" };
        sentence.push_str(&format!(", {reads} million {unit}{each}"));
    }
    if let Some(usable) = range(
        samples.iter().filter_map(|s| Measure::Usable.value(s)),
        |n| format!("{n:.1}"),
    ) {
        let unit = read_unit(samples.iter(), "fragments");
        sentence.push_str(&format!("; {usable} million usable {unit}"));
    }
    if let Some(tss) = range(samples.iter().filter_map(|s| s.tss_enrichment), |n| {
        format!("{n:.1}")
    }) {
        sentence.push_str(&format!("; TSS enrichment {tss}"));
    }
    sentence.push('.');
    sentence
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_failed_bands_get_warning_marks() {
        use Measure::*;

        let sample = AtacQualitySample {
            sample: "GM12878_1".into(),
            paired: true,
            ..Default::default()
        };
        let fail = Some(Mark::Fail);
        let pass = Some(Mark::Pass);
        let warning = Some(Mark::Warning);
        let cases = [
            (Usable, 9.999999, Some(fail)),
            (Usable, 10., Some(None)),
            (Usable, 24.999999, Some(None)),
            (Usable, 25., Some(pass)),
            (Nonduplicate, 69.999, Some(fail)),
            (Nonduplicate, 70., Some(None)),
            (Nonduplicate, 90., Some(None)),
            (Nonduplicate, 90.001, Some(pass)),
            (Tss, 4.999, Some(fail)),
            (Tss, 5., Some(None)),
            (Tss, 7., Some(None)),
            (Tss, 7.001, Some(pass)),
            (Alignment, 79.999, Some(fail)),
            (Alignment, 80., Some(None)),
            (Alignment, 95., Some(None)),
            (Alignment, 95.001, Some(pass)),
            (Frip, 19.999, Some(fail)),
            (Frip, 20., Some(None)),
            (Frip, 30., Some(None)),
            (Frip, 30.001, Some(pass)),
            (FragmentSizes, 0., Some(warning)),
            (FragmentSizes, 1., Some(pass)),
            (Peaks, 9., Some(warning)),
            (Peaks, 10., Some(pass)),
            (HighQuality, 49.999, Some(warning)),
            (HighQuality, 50., None),
        ];
        for (measure, value, expected) in cases {
            let outcome = measure
                .check(&sample, value, ReadsOrganism::Human, 30.)
                .map(|assessment| match assessment {
                    Assessment::Check(check) => Some(check.outcome),
                    Assessment::Note(_) => None,
                });
            assert_eq!(outcome, expected, "{measure:?} at {value}");
        }
        let mut samples = [AtacQualitySample {
            usable_fragments: Some(22_552_218),
            duplicate_autosomal: Some(0.205),
            tss_enrichment: Some(5.5),
            ..sample
        }];
        let (checks, advisories) = assess(&mut samples, ReadsOrganism::Human);
        assert!(checks.is_empty());
        assert!(samples[0].checks.is_empty());
        assert_eq!(advisories.len(), 3);
        assert_eq!(
            advisories[0],
            "GM12878_1: 22.6 million usable fragments. ENCODE’s target is 25 million per replicate."
        );
    }
}
