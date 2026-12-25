//! Read quality for ChIP-seq, by ENCODE's standards
//! (`docs/design/chip-cut-plan.md`, section 9): reads, alignment, usable
//! reads, not-duplicates, reads in peaks, the strand cross-correlation, the
//! fingerprint against the control, peaks, and the controls' own rows.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use anyhow::Result;
use sandhill_proto::{
    AtacQuality, AtacQualitySample, ChipTarget, GuidedCheck, GuidedOutcome as Mark,
    PIPELINE_RESULTS,
};

use super::atac_quality::{self, InPeaks};
use super::{SheetSample, Work};

pub(crate) mod readers;

const TABLE: &str = "results/peaks/read_quality.tsv";
/// Points kept of each fingerprint curve.
const FINGERPRINT_POINTS: usize = 101;

pub(super) const NOTES: [&str; 3] = [
    "NSC and RSC come from the strand cross-correlation: ENCODE’s guidelines flag NSC under 1.05 and RSC under 0.8.",
    "Not duplicates stands in for ENCODE’s library complexity (NRF): above 0.9 is ideal, 0.8 to 0.9 compliant, 0.5 to 0.8 acceptable.",
    "Reads in peaks counts each read once across the antibody’s merged peaks.",
];

fn peak_folder(narrow: bool) -> &'static str {
    if narrow { "narrow_peak" } else { "broad_peak" }
}

/// A sample's peaks file under the results: MACS3 names it by nf-core's ID.
pub(super) fn sample_peak(id: &str, narrow: bool) -> String {
    let kind = if narrow { "narrowPeak" } else { "broadPeak" };
    format!(
        "{PIPELINE_RESULTS}/bwa/merged_library/macs3/{}/{id}_peaks.{kind}",
        peak_folder(narrow)
    )
}

fn count_lines(path: &Path) -> Option<u64> {
    let text = fs::read_to_string(path).ok()?;
    Some(
        text.lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .count() as u64,
    )
}

/// Picard's MarkDuplicates metrics: the share of reads that aren't
/// duplicates.
fn not_duplicates(text: &str) -> Option<f64> {
    let mut lines = text.lines().skip_while(|line| !line.starts_with("LIBRARY"));
    let header: Vec<&str> = lines.next()?.split('\t').collect();
    let values: Vec<&str> = lines.next()?.split('\t').collect();
    let at = header
        .iter()
        .position(|name| *name == "PERCENT_DUPLICATION")?;
    let share = values.get(at)?.trim().parse::<f64>().ok()?;
    (0.0..=1.0).contains(&share).then_some(1.0 - share)
}

fn flagstat(text: &str, label: &str) -> Option<u64> {
    text.lines().find_map(|line| {
        let (head, rest) = line.split_once(" + ")?;
        let (_, status) = rest.split_once(' ')?;
        (status == label
            || status
                .strip_prefix(label)
                .is_some_and(|suffix| suffix.starts_with(" (")))
        .then(|| head.trim().parse().ok())
        .flatten()
    })
}

/// One sample's or control's numbers from nf-core/chipseq's files.
pub(super) fn sample_numbers(
    project: &Path,
    sample: &SheetSample,
    narrow: bool,
) -> AtacQualitySample {
    let mut out = AtacQualitySample {
        sample: sample.name.clone(),
        paired: sample.paired,
        ..Default::default()
    };
    let Some(row) = &sample.atac else { return out };
    out.control = row.assignment.control_kind;
    out.against = row.assignment.control.clone();
    let id = row.pipeline_sample();
    let trimmed = atac_quality::trimmed_lanes(project, sample);
    if trimmed.len() == sample.lanes.len() {
        out.reads = Some(trimmed.iter().map(|(reads, _)| reads).sum());
        out.trimmed = Some(trimmed.iter().map(|(_, kept)| kept).sum());
    }
    out.read_length = sample
        .lanes
        .iter()
        .filter_map(|lane| crate::quick::reads::check::read_length(Path::new(&lane[0])))
        .min();
    let bam = project.join(PIPELINE_RESULTS).join("bwa/merged_library");
    let stats = bam.join("samtools_stats");
    if let Ok(text) = fs::read_to_string(stats.join(format!("{id}.mLb.mkD.sorted.bam.flagstat"))) {
        let mapped = flagstat(&text, "primary mapped").or_else(|| flagstat(&text, "mapped"));
        let total = flagstat(&text, "primary").or_else(|| flagstat(&text, "in total"));
        out.alignment = mapped
            .zip(total)
            .filter(|(m, t)| *t > 0 && m <= t)
            .map(|(m, t)| m as f64 / t as f64);
    }
    // The pinned release publishes only the filtered library's flagstat;
    // the duplicate-marked one, before filtering, is in MultiQC's data.
    if out.alignment.is_none() {
        out.alignment = multiqc_alignment(project, narrow, &id);
    }
    if let Ok(text) = fs::read_to_string(stats.join(format!("{id}.mLb.clN.sorted.bam.flagstat"))) {
        out.usable_fragments = if sample.paired {
            flagstat(&text, "read1")
        } else {
            flagstat(&text, "primary mapped").or_else(|| flagstat(&text, "mapped"))
        };
    }
    // The pinned release's names first, then the longer ones of other
    // releases (the readers were first written to the latter; ENCODE's
    // CTCF run, 2026-12-08, found the former).
    let first = |names: [String; 2]| {
        names
            .iter()
            .find_map(|name| fs::read_to_string(bam.join(name)).ok())
    };
    out.not_duplicates = first([
        format!("picard_metrics/{id}.mLb.mkD.sorted.metrics.txt"),
        format!("picard_metrics/{id}.mLb.mkD.sorted.MarkDuplicates.metrics.txt"),
    ])
    .and_then(|text| not_duplicates(&text));
    if let Some(found) = first([
        format!("phantompeakqualtools/{id}.spp.out"),
        format!("phantompeakqualtools/{id}.mLb.clN.spp.out"),
    ])
    .and_then(|text| readers::spp(&text))
    {
        out.nsc = Some(found.nsc);
        out.rsc = Some(found.rsc);
        out.fragment_length = found.fragment;
    }
    out.cross_correlation = first([
        format!("phantompeakqualtools/{id}.spp_correlation_mqc.tsv"),
        format!("phantompeakqualtools/{id}.mLb.clN.spp_correlation_mqc.tsv"),
    ])
    .map(|text| readers::correlation(&text))
    .unwrap_or_default();
    if !row.assignment.is_control() {
        out.peaks = count_lines(&project.join(sample_peak(&id, narrow)));
    }
    out
}

/// Each sample's fingerprint and its control's, from the sample's raw counts.
fn fingerprints(project: &Path, samples: &mut [AtacQualitySample], active: &[SheetSample]) {
    let folder = project
        .join(PIPELINE_RESULTS)
        .join("bwa/merged_library/deepTools/plotFingerprint");
    let ids: BTreeMap<String, String> = active
        .iter()
        .filter_map(|sample| Some((sample.atac.as_ref()?.pipeline_sample(), sample.name.clone())))
        .collect();
    for sample in active
        .iter()
        .filter(|s| s.atac.as_ref().is_some_and(|r| !r.assignment.is_control()))
    {
        let Some(id) = sample
            .atac
            .as_ref()
            .map(sandhill_proto::AtacSample::pipeline_sample)
        else {
            continue;
        };
        let Ok(text) =
            fs::read_to_string(folder.join(format!("{id}.mLb.clN.plotFingerprint.raw.txt")))
        else {
            continue;
        };
        for curve in readers::fingerprint(&text, FINGERPRINT_POINTS) {
            let Some(name) = ids.get(&curve.label) else {
                continue;
            };
            if let Some(row) = samples.iter_mut().find(|row| row.sample == *name)
                && row.fingerprint.is_empty()
            {
                row.fingerprint = curve.curve;
            }
        }
    }
}

/// Measures every sample and control, judges them and saves the report.
/// Measures again a finished run's samples whose saved measurement lacks
/// numbers its files hold (one saved by an older Sandhill whose readers
/// looked for other names), keeping the hand-over's reads in peaks.
pub(super) fn remeasure(project: &Path, work: &Work, saved: &AtacQuality) -> Result<AtacQuality> {
    let in_peaks: BTreeMap<String, InPeaks> = saved
        .samples
        .iter()
        .filter_map(|row| {
            Some((
                row.sample.clone(),
                InPeaks {
                    assigned: row.fragments_assigned?,
                    total: row.fragments_counted?,
                },
            ))
        })
        .collect();
    measure(project, work, &work.active_samples(), &in_peaks)
}

/// Whether a saved measurement misses what every sample's files give:
/// the cross-correlation and the share aligned.
pub(super) fn stale(saved: &AtacQuality) -> bool {
    saved
        .samples
        .iter()
        .any(|row| row.control.is_none() && row.nsc.is_none() && row.alignment.is_none())
}

pub(super) fn measure(
    project: &Path,
    work: &Work,
    active: &[SheetSample],
    assignments: &BTreeMap<String, InPeaks>,
) -> Result<AtacQuality> {
    let target = target(work);
    let narrow = target.narrow();
    let mut samples: Vec<AtacQualitySample> = active
        .iter()
        .map(|sample| {
            let mut row = sample_numbers(project, sample, narrow);
            if let Some(frip) = assignments.get(&sample.name) {
                row.fragments_assigned = Some(frip.assigned);
                row.fragments_counted = Some(frip.total);
                row.frip = (frip.total > 0).then_some(frip.assigned as f64 / frip.total as f64);
            }
            row
        })
        .collect();
    fingerprints(project, &mut samples, active);
    let mut quality = AtacQuality {
        sentence: String::new(),
        samples,
        encode_tss: false,
        checks: Vec::new(),
        advisories: Vec::new(),
        notes: Vec::new(),
        table: TABLE.into(),
        multiqc_report: multiqc_report(project, narrow),
        ataqv_report: None,
        figures: Vec::new(),
        figure_notes: Vec::new(),
    };
    assess(&mut quality, target);
    save(project, &quality)?;
    Ok(quality)
}

fn target(work: &Work) -> ChipTarget {
    work.plan
        .atac
        .as_ref()
        .and_then(|review| review.chip.as_ref())
        .map(|chip| chip.target)
        .unwrap_or_default()
}

/// MultiQC's page for sharp or wide peaks, whichever the run made.
pub(crate) fn multiqc_for_view(project: &Path) -> Option<String> {
    multiqc_report(project, true).or_else(|| multiqc_report(project, false))
}

/// MultiQC's report, named `multiqc_report.html` or, with the title
/// Sandhill gives it, `<title>_multiqc_report.html`.
fn multiqc_report(project: &Path, narrow: bool) -> Option<String> {
    let folder = format!("{PIPELINE_RESULTS}/multiqc/{}", peak_folder(narrow));
    let plain = format!("{folder}/multiqc_report.html");
    if project.join(&plain).is_file() {
        return Some(plain);
    }
    let mut titled = fs::read_dir(project.join(&folder))
        .ok()?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name().into_string().ok()?;
            (name.ends_with("_multiqc_report.html") && entry.path().is_file())
                .then(|| format!("{folder}/{name}"))
        });
    let path = titled.next()?;
    titled.next().is_none().then_some(path)
}

/// The share of reads aligned before filtering, from MultiQC's first
/// samtools flagstat section (the duplicate-marked library).
fn multiqc_alignment(project: &Path, narrow: bool, id: &str) -> Option<f64> {
    let report = multiqc_report(project, narrow)?;
    let data = format!("{}_data", report.strip_suffix(".html")?);
    let text = fs::read_to_string(
        project
            .join(data)
            .join("multiqc_samtools_flagstat_samtools-1.yaml"),
    )
    .ok()?;
    let (mapped, total) = readers::multiqc_flagstat(&text, id)?;
    (total > 0 && mapped <= total).then_some(mapped as f64 / total as f64)
}

fn save(project: &Path, quality: &AtacQuality) -> Result<()> {
    let mut text = String::from(
        "sample\tcontrol\tpaired_end\treads_or_pairs\tread_length\talignment\tusable\tnot_duplicates\tfrip\tnsc\trsc\tfragment_length\tpeaks\n",
    );
    fn cell(value: Option<impl ToString>) -> String {
        value.map_or_else(|| "NA".into(), |value| value.to_string())
    }
    for row in &quality.samples {
        let values = [
            row.sample.clone(),
            row.control
                .map_or_else(|| "NA".into(), |kind| kind.label().to_owned()),
            row.paired.to_string(),
            cell(row.reads),
            cell(row.read_length),
            cell(row.alignment),
            cell(row.usable_fragments),
            cell(row.not_duplicates),
            cell(row.frip),
            cell(row.nsc),
            cell(row.rsc),
            cell(row.fragment_length),
            cell(row.peaks),
        ];
        writeln!(text, "{}", values.join("\t"))?;
    }
    crate::files::write_atomic(&project.join(TABLE), text.as_bytes())?;
    crate::files::write_atomic(
        &project.join(atac_quality::QUALITY),
        &serde_json::to_vec_pretty(quality)?,
    )
}

fn millions(n: u64) -> String {
    format!("{:.1}", n as f64 / 1_000_000.0)
}

fn listed(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn whole(n: f64) -> String {
    let n = n.round() as u64;
    let text = n.to_string();
    let mut out = String::new();
    for (i, c) in text.chars().enumerate() {
        if i > 0 && (text.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// ENCODE's marks (plan section 9): only a failed check is a warning; a
/// middle band is a plain note.
pub(crate) fn assess(quality: &mut AtacQuality, target: ChipTarget) {
    let wide = target == ChipTarget::BroadMark;
    let (enough, least) = if wide { (45.0, 20.0) } else { (20.0, 10.0) };
    let unit = |row: &AtacQualitySample| if row.paired { "fragments" } else { "reads" };
    let mut checks = Vec::new();
    let mut notes = Vec::new();
    for row in &mut quality.samples {
        row.checks.clear();
    }
    let samples: Vec<usize> = (0..quality.samples.len())
        .filter(|&i| quality.samples[i].control.is_none())
        .collect();
    let controls: Vec<usize> = (0..quality.samples.len())
        .filter(|&i| quality.samples[i].control.is_some())
        .collect();
    let warn = |quality: &mut AtacQuality, at: &[usize], text: String| {
        for &i in at {
            quality.samples[i].checks.push(GuidedCheck {
                outcome: Mark::Warning,
                text: text.clone(),
            });
        }
        GuidedCheck {
            outcome: Mark::Warning,
            text,
        }
    };
    // Usable reads.
    let usable: Vec<(usize, f64)> = samples
        .iter()
        .filter_map(|&i| Some((i, quality.samples[i].usable_fragments? as f64 / 1e6)))
        .collect();
    let low: Vec<(usize, f64)> = usable.iter().copied().filter(|(_, v)| *v < least).collect();
    if !low.is_empty() {
        let names: Vec<&str> = low
            .iter()
            .map(|(i, _)| quality.samples[*i].sample.as_str())
            .collect();
        let values: Vec<String> = low.iter().map(|(_, v)| format!("{v:.1}")).collect();
        let what = if wide {
            format!("ENCODE’s earlier line for a wide mark; today it asks for {enough:.0} million")
        } else {
            "what ENCODE calls too low for a transcription factor or sharp mark".to_owned()
        };
        let text = format!(
            "{} {} fewer than {least:.0} million usable {} ({} million), {what}.",
            listed(&names),
            if names.len() == 1 { "has" } else { "have" },
            unit(&quality.samples[low[0].0]),
            listed(&values.iter().map(String::as_str).collect::<Vec<_>>()),
        );
        let at: Vec<usize> = low.iter().map(|(i, _)| *i).collect();
        checks.push(warn(quality, &at, text));
    }
    let middle: Vec<(usize, f64)> = usable
        .iter()
        .copied()
        .filter(|(_, v)| *v >= least && *v < enough)
        .collect();
    if !middle.is_empty() {
        let names: Vec<&str> = middle
            .iter()
            .map(|(i, _)| quality.samples[*i].sample.as_str())
            .collect();
        let (lo, hi) = middle.iter().fold((f64::MAX, 0.0_f64), |(lo, hi), (_, v)| {
            (lo.min(*v), hi.max(*v))
        });
        let range = if (hi - lo).abs() < 0.05 {
            format!("{lo:.1}")
        } else {
            format!("{lo:.1} to {hi:.1}")
        };
        notes.push(if wide {
            format!(
                "{} {} {range} million usable {}: under ENCODE’s {enough:.0} million for a wide mark.",
                listed(&names),
                if names.len() == 1 { "has" } else { "have" },
                unit(&quality.samples[middle[0].0])
            )
        } else {
            format!(
                "{} {} {range} million usable {}: under ENCODE’s {enough:.0} million for a transcription factor, what ENCODE calls low read depth.",
                listed(&names),
                if names.len() == 1 { "has" } else { "have" },
                unit(&quality.samples[middle[0].0])
            )
        });
    }
    let fine: Vec<&str> = usable
        .iter()
        .filter(|(_, v)| *v >= enough)
        .map(|(i, _)| quality.samples[*i].sample.as_str())
        .collect();
    if wide && !fine.is_empty() && fine.len() < usable.len() {
        notes.insert(
            0,
            format!(
                "Only {} {} ENCODE’s {enough:.0} million usable reads for a wide mark.",
                listed(&fine),
                if fine.len() == 1 { "reaches" } else { "reach" }
            ),
        );
    }
    // Alignment.
    let unaligned: Vec<usize> = samples
        .iter()
        .chain(&controls)
        .copied()
        .filter(|&i| quality.samples[i].alignment.is_some_and(|a| a < 0.8))
        .collect();
    for i in unaligned {
        let text = format!(
            "{}: {:.1}% aligned, under 80%. Check the organism and the reads.",
            quality.samples[i].sample,
            quality.samples[i].alignment.unwrap_or_default() * 100.0
        );
        checks.push(warn(quality, &[i], text));
    }
    // Not duplicates.
    for &i in &samples {
        let row = &quality.samples[i];
        let Some(value) = row.not_duplicates else {
            continue;
        };
        if value < 0.5 {
            let text = format!(
                "{}: not duplicates {value:.2}, under ENCODE’s 0.5: few distinct fragments.",
                row.sample
            );
            checks.push(warn(quality, &[i], text));
        } else if value < 0.8 {
            notes.push(format!(
                "{}’s not duplicates, {value:.2}, is in ENCODE’s acceptable band (0.5 to 0.8).",
                row.sample
            ));
        }
    }
    // Reads in peaks.
    let frip_low: Vec<usize> = samples
        .iter()
        .copied()
        .filter(|&i| quality.samples[i].frip.is_some_and(|f| f < 0.01))
        .collect();
    for i in frip_low.iter().copied() {
        let text = format!(
            "{}: {:.1}% of its reads in peaks, under ENCODE’s 1%.",
            quality.samples[i].sample,
            quality.samples[i].frip.unwrap_or_default() * 100.0
        );
        checks.push(warn(quality, &[i], text));
    }
    // Strand cross-correlation.
    let measured: Vec<usize> = samples
        .iter()
        .copied()
        .filter(|&i| quality.samples[i].nsc.is_some() && quality.samples[i].rsc.is_some())
        .collect();
    if wide {
        if measured
            .iter()
            .any(|&i| quality.samples[i].nsc < Some(1.05) || quality.samples[i].rsc < Some(0.8))
        {
            notes.push("NSC and RSC are low. For a wide mark that is expected: its reads spread over whole genes instead of piling up around one place.".into());
        }
    } else {
        let mut both = Vec::new();
        for &i in &measured {
            let row = &quality.samples[i];
            let (nsc, rsc) = (row.nsc.unwrap_or_default(), row.rsc.unwrap_or_default());
            if nsc < 1.05 && rsc < 0.8 {
                both.push(i);
            } else if nsc < 1.05 || rsc < 0.8 {
                notes.push(format!(
                    "{}: NSC {nsc:.2} and RSC {rsc:.2}; ENCODE repeats a replicate when both are under 1.05 and 0.8.",
                    row.sample
                ));
            }
        }
        for i in both {
            let row = &quality.samples[i];
            let text = format!(
                "{}: NSC {:.2} and RSC {:.2}, both under ENCODE’s lines (1.05 and 0.8). Its antibody pulled down little.",
                row.sample,
                row.nsc.unwrap_or_default(),
                row.rsc.unwrap_or_default()
            );
            checks.push(warn(quality, &[i], text));
        }
    }
    // Peaks against the median.
    let mut counts: Vec<f64> = samples
        .iter()
        .filter_map(|&i| quality.samples[i].peaks.map(|n| n as f64))
        .collect();
    counts.sort_by(f64::total_cmp);
    if counts.len() >= 2 {
        let median = (counts[(counts.len() - 1) / 2] + counts[counts.len() / 2]) / 2.0;
        for &i in &samples {
            if let Some(n) = quality.samples[i]
                .peaks
                .filter(|n| (*n as f64) * 3.0 < median)
            {
                let text = format!(
                    "{} has {} peaks, under a third of the study’s median ({}).",
                    quality.samples[i].sample,
                    whole(n as f64),
                    whole(median)
                );
                checks.push(warn(quality, &[i], text));
            }
        }
    }
    // Read length.
    let short: Vec<(&str, u32)> = quality
        .samples
        .iter()
        .filter_map(|row| Some((row.sample.as_str(), row.read_length.filter(|n| *n < 50)?)))
        .collect();
    if !short.is_empty() {
        let names: Vec<&str> = short.iter().map(|(name, _)| *name).collect();
        let lengths: std::collections::BTreeSet<u32> = short.iter().map(|(_, n)| *n).collect();
        let length = lengths
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(" and ");
        notes.push(format!(
            "{} {} {length}-base reads, under ENCODE’s 50: fewer of them place in only one spot.",
            listed(&names),
            if names.len() == 1 { "has" } else { "have" }
        ));
    }
    // Controls: their depth, and their low RSC as it should be.
    let mut shallow = Vec::new();
    for &c in &controls {
        let control = &quality.samples[c];
        let Some(depth) = control.usable_fragments else {
            continue;
        };
        let served: Vec<&str> = samples
            .iter()
            .map(|&i| &quality.samples[i])
            .filter(|row| row.against.as_deref() == Some(control.sample.as_str()))
            .filter(|row| row.usable_fragments.is_some_and(|n| n > depth))
            .map(|row| row.sample.as_str())
            .collect();
        if !served.is_empty() {
            shallow.push((control.sample.clone(), millions(depth), listed(&served)));
        }
    }
    for (control, depth, served) in shallow {
        notes.push(format!(
            "{control} has fewer usable reads ({depth} million) than {served}, which it serves."
        ));
    }
    // A control's RSC well above 1 is not what input DNA or IgG shows:
    // said on its own (K562's paired-end input on ENCODE's H3K27me3,
    // 2026-12-09: 15.37, its 25-base second reads read poorly).
    // Several are named in one note, and for paired-end reads RSC is only
    // a rough guide (LNCaP's four 2×38 inputs, 7.66 to 11.94; Juanjose,
    // 2026-12-09, Q1170).
    const UNUSUAL_RSC: f64 = 1.5;
    let unusual: Vec<&AtacQualitySample> = controls
        .iter()
        .map(|&c| &quality.samples[c])
        .filter(|row| row.rsc.is_some_and(|v| v >= UNUSUAL_RSC))
        .collect();
    if !unusual.is_empty() {
        let kind = if unusual
            .iter()
            .all(|row| row.control == Some(sandhill_proto::ChipControlKind::Igg))
        {
            "IgG"
        } else if unusual
            .iter()
            .all(|row| row.control == Some(sandhill_proto::ChipControlKind::InputDna))
        {
            "input DNA"
        } else {
            "a control"
        };
        let mut note = if let [one] = unusual.as_slice() {
            format!(
                "{}’s RSC, {:.2}, is unusual for {kind}, which should show no piling up: look at its curve in the strand cross-correlation.",
                one.sample,
                one.rsc.unwrap_or_default()
            )
        } else {
            let values: Vec<f64> = unusual.iter().filter_map(|row| row.rsc).collect();
            let low = values.iter().copied().fold(f64::INFINITY, f64::min);
            let high = values.iter().copied().fold(0.0, f64::max);
            let names: Vec<&str> = unusual.iter().map(|row| row.sample.as_str()).collect();
            format!(
                "{} have RSC of {low:.2} to {high:.2}, unusual for {kind}, which should show no piling up: look at their curves in the strand cross-correlation.",
                listed(&names)
            )
        };
        if unusual.iter().any(|row| row.paired) {
            note.push_str(" For paired-end reads, RSC is only a rough guide.");
        }
        notes.push(note);
    }
    let rsc: Vec<f64> = controls
        .iter()
        .filter_map(|&c| quality.samples[c].rsc)
        .filter(|v| *v < UNUSUAL_RSC)
        .collect();
    if !rsc.is_empty() {
        let (lo, hi) = rsc
            .iter()
            .fold((f64::MAX, 0.0_f64), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
        let kind = controls
            .first()
            .and_then(|&c| quality.samples[c].control)
            .map_or("input DNA", |kind| {
                if kind == sandhill_proto::ChipControlKind::Igg {
                    "IgG"
                } else {
                    "input DNA"
                }
            });
        let range = if (hi - lo).abs() < 0.005 {
            format!("{lo:.2}")
        } else {
            format!("{lo:.2} to {hi:.2}")
        };
        notes.push(format!(
            "The controls’ NSC near 1 and RSC of {range} are as {kind} should be: it has no protein for reads to pile up around."
        ));
    }
    // What passed, said once.
    let mut passed = Vec::new();
    if !usable.is_empty() && low.is_empty() {
        passed.push(format!(
            "Every sample has {least:.0} million usable {} or more.",
            unit(&quality.samples[usable[0].0])
        ));
    }
    if samples.iter().any(|&i| quality.samples[i].frip.is_some()) && frip_low.is_empty() {
        passed.push("Every sample has more than 1% of its reads in peaks.".into());
    }
    if !wide
        && !measured.is_empty()
        && measured
            .iter()
            .all(|&i| quality.samples[i].nsc >= Some(1.05) && quality.samples[i].rsc >= Some(0.8))
    {
        passed.push("Every sample’s NSC and RSC are above ENCODE’s lines, 1.05 and 0.8: its reads pile up on both sides of the protein’s places.".into());
    }
    if counts.len() >= 2
        && !checks
            .iter()
            .any(|check| check.text.contains("third of the study"))
    {
        passed.push("Every sample has peaks within a third of the study’s median.".into());
    }
    quality.checks = checks
        .into_iter()
        .chain(passed.into_iter().map(|text| GuidedCheck {
            outcome: Mark::Pass,
            text,
        }))
        .collect();
    quality.advisories = notes;
    quality.notes = NOTES.iter().map(|line| (*line).into()).collect();
    quality.sentence = sentence(&quality.samples);
}

fn sentence(samples: &[AtacQualitySample]) -> String {
    let (controls, kept): (Vec<_>, Vec<_>) = samples.iter().partition(|row| row.control.is_some());
    let reads: Vec<u64> = samples.iter().filter_map(|row| row.reads).collect();
    let usable: Vec<u64> = kept.iter().filter_map(|row| row.usable_fragments).collect();
    let frip: Vec<f64> = kept.iter().filter_map(|row| row.frip).collect();
    let range = |values: &[u64]| {
        let lo = values.iter().min().copied().unwrap_or_default();
        let hi = values.iter().max().copied().unwrap_or_default();
        if lo == hi {
            millions(lo)
        } else {
            format!("{} to {}", millions(lo), millions(hi))
        }
    };
    let mut text = format!(
        "{} {} and {} {}",
        kept.len(),
        if kept.len() == 1 { "sample" } else { "samples" },
        controls.len(),
        if controls.len() == 1 {
            "control"
        } else {
            "controls"
        }
    );
    if !reads.is_empty() {
        let _ = write!(text, ", {} million reads each", range(&reads));
    }
    if !usable.is_empty() {
        let _ = write!(text, "; {} million usable in the samples", range(&usable));
    }
    if !frip.is_empty() {
        let lo = frip.iter().copied().fold(f64::MAX, f64::min) * 100.0;
        let hi = frip.iter().copied().fold(0.0, f64::max) * 100.0;
        let _ = write!(text, "; {lo:.1} to {hi:.1}% of reads in peaks");
    }
    text.push('.');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, usable: f64, nsc: f64, rsc: f64, peaks: u64) -> AtacQualitySample {
        AtacQualitySample {
            sample: name.into(),
            usable_fragments: Some((usable * 1e6) as u64),
            nsc: Some(nsc),
            rsc: Some(rsc),
            peaks: Some(peaks),
            frip: Some(0.2),
            not_duplicates: Some(0.9),
            alignment: Some(0.97),
            read_length: Some(51),
            against: Some(format!("{name}_input")),
            ..Default::default()
        }
    }

    fn control(name: &str, usable: f64, rsc: f64) -> AtacQualitySample {
        AtacQualitySample {
            sample: name.into(),
            control: Some(sandhill_proto::ChipControlKind::InputDna),
            usable_fragments: Some((usable * 1e6) as u64),
            nsc: Some(1.01),
            rsc: Some(rsc),
            alignment: Some(0.97),
            read_length: Some(36),
            ..Default::default()
        }
    }

    fn quality(samples: Vec<AtacQualitySample>) -> AtacQuality {
        AtacQuality {
            sentence: String::new(),
            samples,
            encode_tss: false,
            checks: Vec::new(),
            advisories: Vec::new(),
            notes: Vec::new(),
            table: String::new(),
            multiqc_report: None,
            ataqv_report: None,
            figures: Vec::new(),
            figure_notes: Vec::new(),
        }
    }

    #[test]
    fn a_control_with_an_unusual_rsc_is_said_on_its_own() {
        let mut q = quality(vec![
            row("K562_3", 67.0, 1.01, 0.99, 2_064),
            control("K562_input_1", 14.8, 0.71),
            control("K562_input_3", 20.9, 15.37),
        ]);
        assess(&mut q, ChipTarget::BroadMark);
        assert!(
            q.advisories
                .iter()
                .any(|n| n.contains("RSC of 0.71 are as input DNA should be")),
            "{:?}",
            q.advisories
        );
        assert!(
            q.advisories
                .iter()
                .any(|n| n.starts_with("K562_input_3’s RSC, 15.37, is unusual for input DNA"))
        );
        assert!(!q.advisories.iter().any(|n| n.contains("15.37 are as")));
    }

    #[test]
    fn controls_with_an_unusual_rsc_are_named_in_one_note() {
        // LNCaP's four paired-end inputs (Q1170).
        let paired = |name: &str, rsc: f64| AtacQualitySample {
            paired: true,
            ..control(name, 40.0, rsc)
        };
        let mut q = quality(vec![
            row("R1881_AR_rep1", 61.7, 1.34, 2.92, 88_239),
            paired("R1881_input_rep1", 11.94),
            paired("R1881_input_rep2", 9.45),
            paired("Vehicle_input_rep1", 10.30),
            paired("Vehicle_input_rep2", 7.66),
        ]);
        assess(&mut q, ChipTarget::Factor);
        let notes: Vec<&String> = q
            .advisories
            .iter()
            .filter(|n| n.contains("unusual for"))
            .collect();
        assert_eq!(notes.len(), 1, "{:?}", q.advisories);
        assert_eq!(
            notes[0],
            "R1881_input_rep1, R1881_input_rep2, Vehicle_input_rep1 and Vehicle_input_rep2 have RSC of 7.66 to 11.94, unusual for input DNA, which should show no piling up: look at their curves in the strand cross-correlation. For paired-end reads, RSC is only a rough guide."
        );
    }

    #[test]
    fn a_measurement_without_cross_correlation_or_alignment_is_stale() {
        let mut empty = row("K562_CTCF_rep1", 15.0, 2.0, 1.5, 50_000);
        empty.nsc = None;
        empty.alignment = None;
        assert!(stale(&quality(vec![
            empty,
            control("K562_input_rep1", 20.0, 0.4)
        ])));
        assert!(!stale(&quality(vec![row(
            "K562_CTCF_rep1",
            15.0,
            2.0,
            1.5,
            50_000
        )])));
        // A control has neither by design, and doesn't make it stale.
        let mut input = control("K562_input_rep1", 20.0, 0.4);
        input.nsc = None;
        input.alignment = None;
        assert!(!stale(&quality(vec![input])));
    }

    #[test]
    fn a_wide_mark_under_encodes_line_is_said_without_being_asked() {
        let mut q = quality(vec![
            row("K562_1", 14.2, 1.04, 0.62, 31_204),
            row("K562_3", 61.5, 1.06, 0.88, 41_377),
            row("GM12878_2", 8.1, 1.03, 0.55, 9_904),
            control("K562_1_input", 22.9, 0.34),
        ]);
        assess(&mut q, ChipTarget::BroadMark);
        let warnings: Vec<_> = q
            .checks
            .iter()
            .filter(|c| c.outcome == Mark::Warning)
            .collect();
        assert!(
            warnings[0]
                .text
                .contains("fewer than 20 million usable reads"),
            "{warnings:?}"
        );
        assert!(warnings[0].text.contains("today it asks for 45 million"));
        assert!(
            q.advisories
                .iter()
                .any(|n| n.contains("Only K562_3 reaches ENCODE’s 45 million"))
        );
        assert!(
            q.advisories
                .iter()
                .any(|n| n.contains("For a wide mark that is expected"))
        );
        assert!(
            q.advisories
                .iter()
                .any(|n| n.contains("as input DNA should be"))
        );
        assert!(
            !warnings.iter().any(|w| w.text.contains("NSC")),
            "a note at most for a wide mark"
        );
        assert!(
            warnings
                .iter()
                .any(|w| w.text.contains("third of the study"))
        );
    }

    #[test]
    fn a_transcription_factor_with_good_numbers_has_notes_but_no_warning() {
        let mut q = quality(vec![
            row("K562_CTCF_1", 15.9, 2.41, 1.62, 52_310),
            row("K562_CTCF_2", 21.8, 2.86, 1.71, 49_877),
            control("K562_CTCF_1_input", 9.1, 0.41),
        ]);
        assess(&mut q, ChipTarget::Factor);
        assert!(
            q.checks.iter().all(|c| c.outcome == Mark::Pass),
            "{:?}",
            q.checks
        );
        assert!(q.advisories.iter().any(|n| n.contains("low read depth")));
        assert!(q.advisories.iter().any(|n| n.contains("36-base reads")));
        assert!(
            q.advisories
                .iter()
                .any(|n| n.contains("fewer usable reads (9.1 million) than K562_CTCF_1"))
        );
        assert!(q.sentence.starts_with("2 samples and 1 control"));
    }

    #[test]
    fn picards_duplication_gives_the_share_not_duplicated() {
        let text = "## METRICS CLASS\tpicard\nLIBRARY\tUNPAIRED_READS_EXAMINED\tPERCENT_DUPLICATION\tESTIMATED_LIBRARY_SIZE\nlib\t100\t0.121\t500\n";
        assert!((not_duplicates(text).unwrap() - 0.879).abs() < 1e-9);
    }
}
