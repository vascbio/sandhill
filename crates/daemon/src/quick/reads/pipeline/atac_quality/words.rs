//! Read quality's ENCODE bands and the words shown beside the figures.

use sandhill_proto::{AtacQualitySample, GuidedCheck, GuidedOutcome as Mark, ReadsOrganism};

pub(super) const NOTES: [&str; 3] = [
    "BWA places almost every read somewhere, so the aligned share says little about the organism. The high-quality share (nonduplicate, properly paired autosomal reads at mapping quality 30 or more) is checked too: under 50% asks whether the organism, duplicates or mitochondria are the cause.",
    "Mitochondrial reads are counted before filtering; their cost shows in usable fragments.",
    "Sandhill’s FRiP counts each fragment once across the consensus regions. ENCODE’s benchmark uses its own reproducible peaks, so compare with care.",
];

#[derive(Clone, Copy, PartialEq, Eq)]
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
    ) -> Option<GuidedCheck> {
        let name = &sample.sample;
        let (outcome, text) = match self {
            Self::Alignment => (
                band(value, 80., 95.),
                format!(
                    "{name}: {value:.1}% aligned. ENCODE says above 95% is ideal and above 80% may be acceptable."
                ),
            ),
            Self::Usable => {
                let outcome = if value >= 25. {
                    Mark::Pass
                } else if value >= 10. {
                    Mark::Warning
                } else {
                    Mark::Fail
                };
                let unit = if sample.paired { "fragments" } else { "reads" };
                (
                    outcome,
                    format!(
                        "{name}: {value:.1} million usable {unit}. ENCODE’s target is 25 million per replicate; Sandhill flags fewer than 10 million."
                    ),
                )
            }
            Self::Nonduplicate => (
                band(value, 70., 90.),
                format!(
                    "{name}: {value:.1}% of autosomal reads are nonduplicates. The ENCODE library-complexity bands are above 90%, 70–90%, and below 70%. This is a stand-in for ENCODE’s NRF."
                ),
            ),
            Self::FragmentSizes => {
                if value > 0. {
                    (
                        Mark::Pass,
                        format!(
                            "{name}: Both fragment-size features are visible, a peak under 100 bases and a bump from 147 to 294."
                        ),
                    )
                } else {
                    (
                        Mark::Warning,
                        format!(
                            "{name}: Sandhill’s fragment-size check did not find both features. ENCODE expects a peak under 100 bases and a bump from 147 to 294 bases."
                        ),
                    )
                }
            }
            Self::Tss => {
                let (acceptable, ideal, source) = tss_bands(organism)?;
                (
                    band(value, acceptable, ideal),
                    format!(
                        "{name}: TSS enrichment is {value:.1}. {source} are below {acceptable}, {acceptable}–{ideal}, and above {ideal}."
                    ),
                )
            }
            Self::Frip => (
                band(value, 20., 30.),
                format!(
                    "{name}: {value:.1}% of fragments counted were in consensus regions. ENCODE’s peak benchmark is above 30%, with above 20% acceptable."
                ),
            ),
            Self::Peaks => {
                let peaks = whole(value);
                if value * 3. < median {
                    (
                        Mark::Warning,
                        format!(
                            "{name}: {peaks} peaks, fewer than a third of the study median ({}).",
                            whole(median)
                        ),
                    )
                } else if value == 0. {
                    return None;
                } else {
                    (Mark::Pass, format!("{name}: {peaks} peaks."))
                }
            }
            Self::HighQuality if value < 50. => (
                Mark::Warning,
                format!(
                    "{name}: {value:.1}% are high-quality autosomal alignments. Check the organism, duplicate and mitochondrial shares."
                ),
            ),
            Self::HighQuality => return None,
        };
        Some(GuidedCheck { outcome, text })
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

fn band(value: f64, acceptable: f64, ideal: f64) -> Mark {
    if value > ideal {
        Mark::Pass
    } else if value >= acceptable {
        Mark::Warning
    } else {
        Mark::Fail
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
) -> Vec<GuidedCheck> {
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
    for measure in Measure::ALL {
        let mut passed = Vec::new();
        let before = flags.len();
        for (i, sample) in samples.iter_mut().enumerate() {
            if let Some(value) = measure.value(sample)
                && let Some(check) = measure.check(sample, value, organism, median)
            {
                if check.outcome == Mark::Pass {
                    passed.push((i, value));
                } else {
                    flags.push(check.clone());
                }
                sample.checks.push(check);
            }
        }
        passes.extend(measure.pass(&passed, samples, organism, flags.len() != before));
    }
    passes.extend(flags);
    passes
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
