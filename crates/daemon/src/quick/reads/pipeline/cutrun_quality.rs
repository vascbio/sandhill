//! Read quality for CUT&RUN and CUT&Tag, by the advice of the methods'
//! authors, the makers of the kits and nf-core (`docs/design/chip-cut-plan.md`,
//! section 9; marks approved by Juanjose on 2026-12-09, Q1187): read pairs,
//! alignment, the share on chrM before the suspect list removes it,
//! duplicates, usable fragments, fragment sizes, fragments in peaks from
//! Sandhill's count, the spike-in's reads and share, and peaks.
//!
//! Where the numbers come from in the pinned nf-core/cutandrun (`4dbdddb2`):
//! Bowtie2's log for each library (pairs and alignment, and the spike-in's
//! own log), the duplicate-marked library's flagstat (every library; the
//! controls' duplicates removed in their own), the fragment lengths nf-core
//! writes for the samples, SEACR's peaks, and the raw alignment's idxstats
//! in its step's work folder (nf-core doesn't publish it).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use anyhow::Result;
use sandhill_proto::{
    AtacQuality, AtacQualitySample, AtacSample, ChipMethod, ChipSpikeIn, ChipTarget, CutCaller,
    GuidedCheck, GuidedOutcome as Mark, PIPELINE_RESULTS,
};

use super::atac_quality::{self, InPeaks};
use super::cutrun::nf_id;
use super::{SheetSample, Work, events, quality};

const TABLE: &str = "results/peaks/read_quality.tsv";
/// nf-core's line for a spike-in to scale by (its usage page).
pub(super) const SPIKE_LEAST: u64 = 1000;
/// Where nf-core writes each library's scale factor with
/// `dump_scale_factors`: in the folder Nextflow was started from, beside
/// the sheet Sandhill wrote, not in the results.
const SCALE_FACTORS: &str = "pipeline/scale-factors.csv";

/// The run's own scale factors, by Sandhill's name for each sample and
/// control. nf-core writes one line a library, controls too, with no
/// header: its id, its group and the factor, 10,000 divided by the
/// library's *E. coli* read pairs (1 when there are none), read in its
/// code at `4dbdddb2`.
pub(crate) fn scale_factors(project: &Path, work: &Work) -> BTreeMap<String, f64> {
    let rows = work
        .plan
        .atac
        .as_ref()
        .map_or(&[][..], |review| review.samples.as_slice());
    factors_in(project, rows)
}

fn factors_in(project: &Path, rows: &[AtacSample]) -> BTreeMap<String, f64> {
    fs::read_to_string(project.join(SCALE_FACTORS))
        .map(|text| factors_by_name(&text, rows))
        .unwrap_or_default()
}

fn factors_by_name(text: &str, rows: &[AtacSample]) -> BTreeMap<String, f64> {
    let by_id: BTreeMap<&str, f64> = text
        .lines()
        .filter_map(|line| {
            let mut fields = line.trim().split(',');
            let id = fields.next()?.trim();
            let _group = fields.next()?;
            let factor = fields.next()?.trim().parse::<f64>().ok()?;
            (factor.is_finite() && factor > 0.0).then_some((id, factor))
        })
        .collect();
    rows.iter()
        .filter_map(|row| {
            let factor = by_id.get(nf_id(row).as_str())?;
            Some((row.assignment.sample.clone(), *factor))
        })
        .collect()
}

/// The method's words for the notes under the table.
fn notes(method: ChipMethod, spike: bool, target: ChipTarget) -> Vec<String> {
    let name = if method == ChipMethod::CutTag {
        "CUT&Tag"
    } else {
        "CUT&RUN"
    };
    let mut notes = vec![format!(
        "{name} has no ENCODE standard. The marks here come from the method’s authors, the makers of the kits and nf-core, and are advice, not pass lines."
    )];
    if method == ChipMethod::CutTag {
        notes.push("Duplicates are kept in the samples, as nf-core does by default: the enzyme often cuts the same place in different cells.".into());
    }
    if spike {
        notes.push("Spike-in reads are each library’s read pairs aligned to the E. coli genome, named in Your reads; the share is of all its read pairs after trimming. Its reads are only counted, never analysed.".into());
    }
    notes.push("chrM is the share of aligned fragments on the mitochondrial chromosome, counted before the suspect list, which covers the whole chromosome, leaves them out.".into());
    if target.is_mark() || method == ChipMethod::CutTag {
        notes.push("Fragments in peaks counts each fragment once across the antibody’s merged peaks, from Sandhill’s count.".into());
    }
    notes
}

fn results(project: &Path) -> std::path::PathBuf {
    project.join(PIPELINE_RESULTS)
}

/// A library's peaks file under the results: SEACR's, or MACS2's first
/// six columns as nf-core's `PEAK_TO_BED` writes them (Q1229).
pub(super) fn sample_peak(id: &str, caller: CutCaller) -> String {
    match caller {
        CutCaller::Seacr => format!(
            "{PIPELINE_RESULTS}/03_peak_calling/04_called_peaks/seacr/{id}.seacr.peaks.stringent.bed"
        ),
        CutCaller::Macs2 => format!(
            "{PIPELINE_RESULTS}/03_peak_calling/04_called_peaks/macs2/{id}.macs2.peaks.cut.bed"
        ),
    }
}

/// The caller the run's controls gave: MACS2 against Input DNA, else SEACR.
pub(super) fn caller(work: &Work) -> CutCaller {
    work.plan
        .atac
        .as_ref()
        .and_then(|review| CutCaller::of(review.samples.iter().map(|s| &s.assignment)))
        .unwrap_or(CutCaller::Seacr)
}

fn count_lines(path: &Path) -> Option<u64> {
    let text = fs::read_to_string(path).ok()?;
    Some(
        text.lines()
            .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
            .count() as u64,
    )
}

/// Bowtie2's summary: read pairs, and pairs aligned concordantly once or
/// more (nf-core's `bt2_total_aligned`), and the overall alignment rate.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Bowtie2 {
    pub pairs: u64,
    pub aligned: u64,
    pub rate: Option<f64>,
}

pub(super) fn bowtie2_log(text: &str) -> Option<Bowtie2> {
    let mut out = Bowtie2::default();
    let mut seen = false;
    let number = |line: &str| line.split_whitespace().next()?.parse::<u64>().ok();
    for line in text.lines().map(str::trim) {
        if line.ends_with("reads; of these:") {
            out.pairs = number(line)?;
            seen = true;
        } else if line.contains("aligned concordantly exactly 1 time")
            || line.contains("aligned concordantly >1 times")
        {
            out.aligned += number(line).unwrap_or_default();
        } else if let Some(rate) = line.strip_suffix("% overall alignment rate") {
            out.rate = rate.trim().parse::<f64>().ok().map(|p| p / 100.0);
        }
    }
    seen.then_some(out)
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

/// nf-core's fragment lengths: two columns, the length and its count
/// (halves where a pair's two reads were each counted).
pub(super) fn fragment_lengths(text: &str) -> Vec<(u32, u64)> {
    let mut bins = BTreeMap::<u32, f64>::new();
    for line in text.lines() {
        let mut fields = line.split_whitespace();
        let (Some(length), Some(count)) = (fields.next(), fields.next()) else {
            continue;
        };
        let (Ok(length), Ok(count)) = (length.parse::<u32>(), count.parse::<f64>()) else {
            continue;
        };
        if length > 0 && count > 0.0 {
            *bins.entry(length).or_default() += count;
        }
    }
    bins.into_iter()
        .map(|(length, count)| (length, count.round() as u64))
        .filter(|(_, count)| *count > 0)
        .collect()
}

/// The share of fragments shorter than 120 bases: what a transcription
/// factor protects (Skene and Henikoff 2017).
fn under_120(bins: &[(u32, u64)]) -> Option<f64> {
    let total: u64 = bins.iter().map(|(_, n)| n).sum();
    let short: u64 = bins.iter().filter(|(l, _)| *l < 120).map(|(_, n)| n).sum();
    (total > 0).then_some(short as f64 / total as f64)
}

/// A hill at one nucleosome (about 140 to 250 bases) and another at two
/// (about 280 to 450), on counts smoothed over 21 bases.
pub(super) fn nucleosomes(bins: &[(u32, u64)]) -> Option<bool> {
    if bins.is_empty() {
        return None;
    }
    let mut counts = vec![0_u64; 600];
    for &(length, value) in bins {
        if let Some(count) = counts.get_mut(length as usize) {
            *count = value;
        }
    }
    let smooth: Vec<u64> = counts.windows(21).map(|w| w.iter().sum()).collect();
    let high = smooth.iter().copied().max()?;
    let hill = |start: usize, end: usize| {
        (start..end).any(|i| {
            let j = i - 10;
            smooth[j] > 0
                && smooth[j] >= high.div_ceil(30)
                && smooth[j] > smooth[j - 30]
                && smooth[j] > smooth[j + 30]
        })
    };
    Some(hill(140, 250) && hill(280, 450))
}

/// The share of a library's aligned reads on chrM, from the raw
/// alignment's idxstats in its step's work folder.
fn mitochondrial(project: &Path, id: &str) -> Option<f64> {
    let progress = events::read_progress(project).ok()?;
    let task = progress.tasks.values().find(|task| {
        task.tag.as_deref() == Some(id)
            && task.process.contains(":ALIGN_BOWTIE2:")
            && task.process.ends_with(":SAMTOOLS_IDXSTATS")
            && task.process.contains(":BAM_SORT_STATS_SAMTOOLS:")
            && !task.process.contains("SPIKEIN")
    })?;
    let text =
        fs::read_to_string(Path::new(task.workdir.as_deref()?).join(format!("{id}.idxstats")))
            .ok()?;
    let mut chrm = None;
    let mut total = 0_u64;
    for line in text.lines() {
        let mut fields = line.split('\t');
        let (Some(name), Some(_), Some(mapped)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let mapped: u64 = mapped.parse().ok()?;
        total += mapped;
        if matches!(name, "chrM" | "MT" | "chrMT" | "M") {
            chrm = Some(mapped);
        }
    }
    (total > 0).then(|| chrm.unwrap_or(0) as f64 / total as f64)
}

/// One library's numbers from nf-core/cutandrun's files.
pub(super) fn sample_numbers(
    project: &Path,
    sample: &SheetSample,
    spike: bool,
    caller: CutCaller,
) -> AtacQualitySample {
    let mut out = AtacQualitySample {
        sample: sample.name.clone(),
        paired: sample.paired,
        ..Default::default()
    };
    let Some(row) = &sample.atac else { return out };
    out.control = row.assignment.control_kind;
    out.against = row.assignment.control.clone();
    let id = nf_id(row);
    let base = results(project);
    let trimmed = ["_2", "_1"].iter().find_map(|mate| {
        fs::read_to_string(base.join(format!(
            "01_prealign/trimgalore/{id}{mate}.fastq.gz_trimming_report.txt"
        )))
        .ok()
        .and_then(|text| quality::trimmed_report(&text))
    });
    let target =
        fs::read_to_string(base.join(format!("02_alignment/bowtie2/target/log/{id}.bowtie2.log")))
            .ok()
            .and_then(|text| bowtie2_log(&text));
    out.reads = trimmed.map(|(reads, _)| reads).or(target.map(|t| t.pairs));
    out.trimmed = target.map(|t| t.pairs).or(trimmed.map(|(_, kept)| kept));
    out.alignment = target.and_then(|t| t.rate);
    out.read_length = sample
        .lanes
        .iter()
        .filter_map(|lane| crate::quick::reads::check::read_length(Path::new(&lane[0])))
        .min();
    if let Ok(text) =
        fs::read_to_string(base.join(format!("02_alignment/bowtie2/target/markdup/{id}.flagstat")))
    {
        let mapped = flagstat(&text, "primary mapped").or_else(|| flagstat(&text, "mapped"));
        let duplicates =
            flagstat(&text, "primary duplicates").or_else(|| flagstat(&text, "duplicates"));
        out.duplicates = mapped
            .zip(duplicates)
            .filter(|(m, d)| *m > 0 && d <= m)
            .map(|(m, d)| d as f64 / m as f64);
        if !row.assignment.is_control() {
            out.usable_fragments = flagstat(&text, "read1");
        }
    }
    if row.assignment.is_control() {
        // A control's duplicates are left out before SEACR compares with it.
        out.usable_fragments = fs::read_to_string(
            base.join(format!("02_alignment/bowtie2/target/dedup/{id}.flagstat")),
        )
        .ok()
        .and_then(|text| flagstat(&text, "read1"));
    } else {
        out.peaks = count_lines(&project.join(sample_peak(&id, caller)));
        if let Ok(text) = fs::read_to_string(base.join(format!(
            "03_peak_calling/06_fragments_from_bams/{id}.frags.len.txt"
        ))) {
            out.fragment_sizes = fragment_lengths(&text);
            out.under_120 = under_120(&out.fragment_sizes);
        }
    }
    out.mitochondrial = mitochondrial(project, &id);
    if spike
        && let Some(found) = fs::read_to_string(base.join(format!(
            "02_alignment/bowtie2/spikein/log/{id}.spikein.bowtie2.log"
        )))
        .ok()
        .and_then(|text| bowtie2_log(&text))
    {
        out.spike_in_reads = Some(found.aligned);
        out.spike_in_share = (found.pairs > 0).then_some(found.aligned as f64 / found.pairs as f64);
    }
    out
}

/// The choices the run was reviewed with.
fn choice(work: &Work) -> sandhill_proto::ChipChoice {
    work.plan
        .atac
        .as_ref()
        .and_then(|review| review.chip.clone())
        .unwrap_or_default()
}

/// Measures every sample and control, judges them and saves the report.
pub(super) fn measure(
    project: &Path,
    work: &Work,
    active: &[SheetSample],
    assignments: &BTreeMap<String, InPeaks>,
) -> Result<AtacQuality> {
    let chip = choice(work);
    let spike = chip.spike_in == ChipSpikeIn::EColi;
    // The chrM share comes from a work folder Delete the Work Folder
    // removes: once measured, it is kept from the saved report.
    let saved = atac_quality::saved(project);
    let samples: Vec<AtacQualitySample> = active
        .iter()
        .map(|sample| {
            let mut row = sample_numbers(project, sample, spike, caller(work));
            if row.mitochondrial.is_none() {
                row.mitochondrial = saved
                    .as_ref()
                    .and_then(|q| q.samples.iter().find(|s| s.sample == row.sample))
                    .and_then(|s| s.mitochondrial);
            }
            if let Some(frip) = assignments.get(&sample.name) {
                row.fragments_assigned = Some(frip.assigned);
                row.fragments_counted = Some(frip.total);
                row.frip = (frip.total > 0).then_some(frip.assigned as f64 / frip.total as f64);
            }
            row
        })
        .collect();
    let mut quality = AtacQuality {
        sentence: String::new(),
        samples,
        encode_tss: false,
        checks: Vec::new(),
        advisories: Vec::new(),
        notes: Vec::new(),
        table: TABLE.into(),
        multiqc_report: multiqc_report(project),
        ataqv_report: None,
        figures: Vec::new(),
        figure_notes: Vec::new(),
    };
    assess(
        &mut quality,
        chip.method,
        chip.target,
        spike,
        &scale_factors(project, work),
    );
    save(project, &quality)?;
    Ok(quality)
}

/// nf-core/cutandrun's MultiQC page, plain or with Sandhill's title.
pub(crate) fn multiqc_report(project: &Path) -> Option<String> {
    let default = sandhill_proto::CUT_MULTIQC;
    if project.join(default).is_file() {
        return Some(default.into());
    }
    let folder = Path::new(default).parent()?;
    let mut reports = fs::read_dir(project.join(folder))
        .ok()?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name();
            let prefix = name.to_str()?.strip_suffix("multiqc_report.html")?;
            (!prefix.is_empty() && entry.path().is_file()).then(|| folder.join(name))
        });
    let path = reports.next()?;
    if reports.next().is_some() {
        return None;
    }
    path.to_str().map(str::to_owned)
}

fn save(project: &Path, quality: &AtacQuality) -> Result<()> {
    let mut text = String::from(
        "sample\tcontrol\tread_pairs\talignment\tchrM\tduplicates\tusable_fragments\tunder_120\tfragments_in_peaks\tspike_in_reads\tspike_in_share\tpeaks\n",
    );
    fn cell(value: Option<impl ToString>) -> String {
        value.map_or_else(|| "NA".into(), |value| value.to_string())
    }
    for row in &quality.samples {
        let values = [
            row.sample.clone(),
            row.control
                .map_or_else(|| "NA".into(), |kind| kind.label().to_owned()),
            cell(row.reads),
            cell(row.alignment),
            cell(row.mitochondrial),
            cell(row.duplicates),
            cell(row.usable_fragments),
            cell(row.under_120),
            cell(row.frip),
            cell(row.spike_in_reads),
            cell(row.spike_in_share),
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
    format!("{:.2}", n as f64 / 1_000_000.0)
}

fn listed(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn whole(n: u64) -> String {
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

fn percent(share: f64) -> String {
    let p = share * 100.0;
    if p >= 10.0 {
        format!("{p:.0}%")
    } else if p >= 0.1 {
        format!("{p:.1}%")
    } else {
        format!("{p:.2}%")
    }
}

fn has(n: usize) -> &'static str {
    if n == 1 { "has" } else { "have" }
}

/// "About N times": to the nearest 10 from 20 up; none under 2.
fn about_times(ratio: f64) -> Option<u64> {
    let times = if ratio >= 20.0 {
        (ratio / 10.0).round() * 10.0
    } else {
        ratio.round()
    };
    (times >= 2.0).then_some(times as u64)
}

/// A scale factor as nf-core's numbers are read: three figures, 44.6,
/// 21.1, 0.13 or 1.
fn factor(value: f64) -> String {
    if value >= 1000.0 {
        return whole(value.round() as u64);
    }
    let decimals = (2 - value.log10().floor() as i32).max(0) as usize;
    let text = format!("{value:.decimals$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// How far a thin sample's track was scaled above its control's, by the
/// run's own scale factors (Juanjose, 2026-12-11, Q1254).
fn above_control(
    quality: &AtacQuality,
    i: usize,
    factors: &BTreeMap<String, f64>,
) -> Option<String> {
    let row = &quality.samples[i];
    let against = row.against.as_deref()?;
    let control = quality
        .samples
        .iter()
        .find(|c| c.sample == against && c.control.is_some())?;
    let kind = control.control?.label();
    let own = *factors.get(&row.sample)?;
    let theirs = *factors.get(against)?;
    let times = about_times(own / theirs)?;
    Some(if row.spike_in_reads == Some(0) {
        format!(
            " Its {kind}’s track was scaled by {}, leaving its own about {} times above it.",
            factor(theirs),
            whole(times)
        )
    } else {
        format!(
            " By the run’s scale factors, {} against {}, its track was scaled about {} times above its {kind}’s.",
            factor(own),
            factor(theirs),
            whole(times)
        )
    })
}

/// The marks of plan section 9 (Q1187): only a warning stops to be read;
/// the rest are notes. `factors` are the run's own scale factors by
/// sample name, from [`scale_factors`].
pub(crate) fn assess(
    quality: &mut AtacQuality,
    method: ChipMethod,
    target: ChipTarget,
    spike: bool,
    factors: &BTreeMap<String, f64>,
) {
    let mut checks = Vec::new();
    let mut notes = Vec::new();
    let mut passed = Vec::new();
    for row in &mut quality.samples {
        row.checks.clear();
    }
    let samples: Vec<usize> = (0..quality.samples.len())
        .filter(|&i| quality.samples[i].control.is_none())
        .collect();
    let libraries: Vec<usize> = (0..quality.samples.len()).collect();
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
    let names = |quality: &AtacQuality, at: &[usize]| -> Vec<String> {
        at.iter()
            .map(|&i| quality.samples[i].sample.clone())
            .collect()
    };
    // Spike-in reads: too few to scale by (nf-core's 1,000).
    if spike {
        let few: Vec<usize> = libraries
            .iter()
            .copied()
            .filter(|&i| {
                quality.samples[i]
                    .spike_in_reads
                    .is_some_and(|n| n < SPIKE_LEAST)
            })
            .collect();
        for &i in &few {
            let row = &quality.samples[i];
            // The other samples' reads, the IgG's aside: tracks are compared
            // with tracks.
            let others: Vec<f64> = samples
                .iter()
                .filter(|&&j| j != i && !few.contains(&j))
                .filter_map(|&j| quality.samples[j].spike_in_reads.map(|n| n as f64))
                .collect();
            let mut text = format!(
                "{} has {} reads from the spike-in, under nf-core’s 1,000: too few to scale by.",
                row.sample,
                whole(row.spike_in_reads.unwrap_or_default())
            );
            if let (Some(n), false) = (row.spike_in_reads.filter(|n| *n > 0), others.is_empty()) {
                let mean = others.iter().sum::<f64>() / others.len() as f64;
                if let Some(times) = about_times(mean / n as f64) {
                    let _ = write!(
                        text,
                        " Scaled by them, its track would be about {times} times the others’, and so would the signal its peaks are found and compared by."
                    );
                }
            } else if row.spike_in_reads == Some(0) {
                text.push_str(
                    " With none, nf-core leaves it unscaled beside samples scaled by theirs.",
                );
            }
            if let Some(above) = above_control(quality, i, factors) {
                text.push_str(&above);
            }
            checks.push(warn(quality, &[i], text));
        }
        let outside: Vec<usize> = samples
            .iter()
            .copied()
            .filter(|&i| !few.contains(&i))
            .filter(|&i| {
                quality.samples[i]
                    .spike_in_share
                    .is_some_and(|s| !(0.002..=0.05).contains(&s))
            })
            .collect();
        for &i in &outside {
            let row = &quality.samples[i];
            notes.push(format!(
                "{} has {} of its reads from the spike-in, outside the 0.2 to 5% the makers of the kits advise.",
                row.sample,
                percent(row.spike_in_share.unwrap_or_default())
            ));
        }
        let within: Vec<usize> = samples
            .iter()
            .copied()
            .filter(|&i| !few.contains(&i) && !outside.contains(&i))
            .filter(|&i| quality.samples[i].spike_in_share.is_some())
            .collect();
        if !within.is_empty() {
            let shares: Vec<String> = within
                .iter()
                .map(|&i| percent(quality.samples[i].spike_in_share.unwrap_or_default()))
                .collect();
            let mut note = format!(
                "{} {} {} of their reads from the spike-in, within the 0.2 to 5% the makers of the kits advise.",
                listed(
                    &names(quality, &within)
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                ),
                has(within.len()),
                listed(&shares.iter().map(String::as_str).collect::<Vec<_>>()),
            );
            let igg: Vec<f64> = libraries
                .iter()
                .filter(|&&i| quality.samples[i].control.is_some())
                .filter_map(|&i| quality.samples[i].spike_in_share)
                .collect();
            if !igg.is_empty() {
                let lo = igg.iter().copied().fold(f64::INFINITY, f64::min);
                let hi = igg.iter().copied().fold(0.0, f64::max);
                let range = if (hi - lo).abs() < 0.0005 {
                    percent(lo)
                } else {
                    format!("{} to {}", percent(lo), percent(hi))
                };
                // Input DNA holds the cells' DNA, so no higher share is
                // expected of it (Q1229).
                if libraries.iter().any(|&i| {
                    quality.samples[i].control == Some(sandhill_proto::ChipControlKind::InputDna)
                }) {
                    let _ = write!(note, " The Input DNA’s is {range}.");
                } else {
                    let _ = write!(note, " The IgG’s {range} is higher, as it should be.");
                }
            }
            notes.push(note);
        }
        if few.is_empty()
            && libraries
                .iter()
                .any(|&i| quality.samples[i].spike_in_reads.is_some())
        {
            passed.push(format!(
                "Every sample has {} spike-in reads or more, enough to scale by.",
                whole(SPIKE_LEAST)
            ));
        }
    }
    // Alignment.
    let unaligned: Vec<usize> = libraries
        .iter()
        .copied()
        .filter(|&i| quality.samples[i].alignment.is_some_and(|a| a < 0.8))
        .collect();
    for &i in &unaligned {
        let text = format!(
            "{}: {} aligned, under 80%. Check the organism and the reads.",
            quality.samples[i].sample,
            percent(quality.samples[i].alignment.unwrap_or_default())
        );
        checks.push(warn(quality, &[i], text));
    }
    if unaligned.is_empty()
        && libraries
            .iter()
            .any(|&i| quality.samples[i].alignment.is_some())
    {
        passed.push(
            "Every library has more than 80% of its fragments aligned to the human genome.".into(),
        );
    }
    // Usable fragments and read pairs.
    let usable: Vec<(usize, u64)> = samples
        .iter()
        .filter_map(|&i| Some((i, quality.samples[i].usable_fragments?)))
        .collect();
    let too_few: Vec<usize> = usable
        .iter()
        .filter(|(_, n)| *n < 1_000_000)
        .map(|(i, _)| *i)
        .collect();
    for &i in &too_few {
        let text = format!(
            "{} has {} million usable fragments, under 1 million: too few for a reliable profile.",
            quality.samples[i].sample,
            millions(quality.samples[i].usable_fragments.unwrap_or_default())
        );
        checks.push(warn(quality, &[i], text));
    }
    let middle: Vec<usize> = usable
        .iter()
        .filter(|(_, n)| (1_000_000..3_000_000).contains(n))
        .map(|(i, _)| *i)
        .collect();
    let few_pairs: Vec<usize> = samples
        .iter()
        .copied()
        .filter(|&i| quality.samples[i].reads.is_some_and(|n| n < 3_000_000))
        .collect();
    if !middle.is_empty() || !few_pairs.is_empty() {
        let mut at: Vec<usize> = middle.iter().chain(&few_pairs).copied().collect();
        at.sort_unstable();
        at.dedup();
        let who = names(quality, &at);
        let pairs: Vec<String> = at
            .iter()
            .filter_map(|&i| quality.samples[i].reads.filter(|n| *n < 3_000_000))
            .map(millions)
            .collect();
        let fragments: Vec<String> = at
            .iter()
            .filter_map(|&i| {
                quality.samples[i]
                    .usable_fragments
                    .filter(|n| *n < 3_000_000)
            })
            .map(millions)
            .collect();
        let mut parts = Vec::new();
        if !pairs.is_empty() {
            parts.push(format!(
                "{} million read pairs",
                listed(&pairs.iter().map(String::as_str).collect::<Vec<_>>())
            ));
        }
        if !fragments.is_empty() {
            parts.push(format!(
                "{} million usable fragments",
                listed(&fragments.iter().map(String::as_str).collect::<Vec<_>>())
            ));
        }
        let mut note = format!(
            "{} {} {}: under the 3 million the method’s authors find enough for most marks.",
            listed(&who.iter().map(String::as_str).collect::<Vec<_>>()),
            has(at.len()),
            parts.join(", and ")
        );
        if target.is_mark() {
            note.push_str(" For an abundant mark, 1 million can be enough.");
        }
        notes.push(note);
    }
    if !usable.is_empty() && too_few.is_empty() {
        passed.push(if middle.is_empty() {
            "Every sample has 3 million usable fragments or more.".into()
        } else {
            "Every sample has 1 million usable fragments or more.".into()
        });
    }
    // Duplicates: a note above 20% for CUT&RUN; shown for CUT&Tag.
    if method == ChipMethod::CutRun {
        let high: Vec<usize> = samples
            .iter()
            .copied()
            .filter(|&i| quality.samples[i].duplicates.is_some_and(|d| d > 0.2))
            .collect();
        for &i in &high {
            notes.push(format!(
                "{} has {} duplicates, over the 20% the makers of the kits advise for CUT&RUN.",
                quality.samples[i].sample,
                percent(quality.samples[i].duplicates.unwrap_or_default())
            ));
        }
        if high.is_empty()
            && samples
                .iter()
                .any(|&i| quality.samples[i].duplicates.is_some())
        {
            passed.push("Duplicates are under 20% in every sample.".into());
        }
    }
    let igg_dups: Vec<f64> = libraries
        .iter()
        .filter(|&&i| quality.samples[i].control.is_some())
        .filter_map(|&i| quality.samples[i].duplicates)
        .collect();
    if !igg_dups.is_empty() {
        let lo = igg_dups.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = igg_dups.iter().copied().fold(0.0, f64::max);
        let range = if (hi - lo).abs() < 0.005 {
            percent(lo)
        } else {
            format!("{} to {}", percent(lo), percent(hi))
        };
        let input = libraries.iter().any(|&i| {
            quality.samples[i].control == Some(sandhill_proto::ChipControlKind::InputDna)
        });
        notes.push(if input {
            format!(
                "The Input DNA’s duplicates, {range}, are left out of the Input DNA only, by nf-core, before MACS2 compares each sample with it."
            )
        } else {
            format!(
                "The IgG’s duplicates, {range}, are expected to be high in a control with little DNA; nf-core leaves them out of the IgG only."
            )
        });
    }
    // Fragment sizes.
    if target.is_mark() {
        let measured: Vec<(usize, bool)> = samples
            .iter()
            .filter_map(|&i| Some((i, nucleosomes(&quality.samples[i].fragment_sizes)?)))
            .collect();
        let flat: Vec<usize> = measured
            .iter()
            .filter(|(_, ok)| !ok)
            .map(|(i, _)| *i)
            .collect();
        if !measured.is_empty() && flat.is_empty() {
            passed.push(if measured.len() == 1 {
                "The sample’s fragment sizes show one and two nucleosomes.".into()
            } else {
                "Every sample’s fragment sizes show one and two nucleosomes.".into()
            });
        } else if !flat.is_empty() {
            let who = names(quality, &flat);
            notes.push(format!(
                "{}’s fragment sizes show no clear hills at one and two nucleosomes, which a histone mark usually leaves.",
                listed(&who.iter().map(String::as_str).collect::<Vec<_>>())
            ));
        }
    } else {
        let shares: Vec<(usize, f64)> = samples
            .iter()
            .filter_map(|&i| Some((i, quality.samples[i].under_120?)))
            .collect();
        let few_short: Vec<usize> = shares
            .iter()
            .filter(|(_, s)| *s < 0.5)
            .map(|(i, _)| *i)
            .collect();
        if !shares.is_empty() && few_short.is_empty() {
            passed.push("More than half of each sample’s fragments are under 120 bases: the size a transcription factor protects.".into());
        } else if !few_short.is_empty() {
            // A note only, saying the peaks are what to judge (Juanjose,
            // 2026-12-10, Q1206): the Henikoff lab's CTCF had 13% to 23%
            // under 120 bases and peaks 95.8% in ENCODE's.
            let who: Vec<&str> = few_short
                .iter()
                .map(|&i| quality.samples[i].sample.as_str())
                .collect();
            let shares: Vec<String> = few_short
                .iter()
                .map(|&i| percent(quality.samples[i].under_120.unwrap_or_default()))
                .collect();
            let one = who.len() == 1;
            notes.push(format!(
                "{} {} {} of {} fragments under 120 bases, the size a transcription factor protects. {} often carries nucleosome-sized fragments around a factor, so the peaks are what to judge.",
                listed(&who),
                if one { "has" } else { "have" },
                listed(&shares.iter().map(String::as_str).collect::<Vec<_>>()),
                if one { "its" } else { "their" },
                method.label(),
            ));
        }
    }
    // Fragments in peaks: a note under 20% for a histone mark.
    if target.is_mark() {
        for &i in &samples {
            if let Some(frip) = quality.samples[i].frip.filter(|f| *f < 0.2) {
                notes.push(format!(
                    "{} has {} of its fragments in peaks, under the 20% expected of a histone mark.",
                    quality.samples[i].sample,
                    percent(frip)
                ));
            }
        }
    }
    // Peaks against the median, and replicates of a group.
    let mut counts: Vec<u64> = samples
        .iter()
        .filter_map(|&i| quality.samples[i].peaks)
        .collect();
    counts.sort_unstable();
    if counts.len() >= 2 {
        let median = (counts[(counts.len() - 1) / 2] + counts[counts.len() / 2]) as f64 / 2.0;
        let mut low = Vec::new();
        for &i in &samples {
            if let Some(n) = quality.samples[i]
                .peaks
                .filter(|n| (*n as f64) * 3.0 < median)
            {
                low.push(i);
                let text = format!(
                    "{} has {} peaks, under a third of the study’s median ({}).",
                    quality.samples[i].sample,
                    whole(n),
                    whole(median.round() as u64)
                );
                checks.push(warn(quality, &[i], text));
            }
        }
        let lo = counts[0] as f64;
        let hi = counts[counts.len() - 1] as f64;
        if low.is_empty() {
            if lo > 0.0 && hi / lo > 3.0 {
                notes.push(format!(
                    "The samples’ peaks differ more than 3-fold, {} to {}: replicates usually have about as many.",
                    whole(counts[0]),
                    whole(counts[counts.len() - 1])
                ));
            } else if counts.len() == 2 {
                passed.push(format!(
                    "The two samples have about as many peaks: {} and {}.",
                    whole(counts[0]),
                    whole(counts[1])
                ));
            } else {
                passed.push("Every sample has peaks within a third of the study’s median.".into());
            }
        }
    }
    if !spike {
        notes.push(
            "No spike-in was named in Your reads, so samples are compared by their own size."
                .into(),
        );
    }
    quality.checks = checks
        .into_iter()
        .chain(passed.into_iter().map(|text| GuidedCheck {
            outcome: Mark::Pass,
            text,
        }))
        .collect();
    quality.advisories = notes;
    quality.notes = self::notes(method, spike, target);
    quality.sentence = sentence(&quality.samples);
}

fn sentence(samples: &[AtacQualitySample]) -> String {
    let (controls, kept): (Vec<_>, Vec<_>) = samples.iter().partition(|row| row.control.is_some());
    let pairs: Vec<u64> = samples.iter().filter_map(|row| row.reads).collect();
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
    let plural =
        |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    let mut text = plural(kept.len(), "sample", "samples");
    if !controls.is_empty() {
        let _ = write!(
            text,
            " and {}",
            plural(controls.len(), "control", "controls")
        );
    }
    if !pairs.is_empty() {
        let _ = write!(text, ", {} million read pairs each", range(&pairs));
    }
    if !usable.is_empty() {
        let _ = write!(
            text,
            "; {} million usable fragments in the samples",
            range(&usable)
        );
    }
    if !frip.is_empty() {
        let lo = frip.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = frip.iter().copied().fold(0.0, f64::max);
        if (hi - lo).abs() < 0.0005 {
            let _ = write!(text, "; {} of fragments in peaks", percent(lo));
        } else {
            let _ = write!(
                text,
                "; {} to {} of fragments in peaks",
                percent(lo),
                percent(hi)
            );
        }
    }
    text.push('.');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bowtie2s_summary_gives_pairs_concordant_pairs_and_the_rate() {
        let log = "2984630 reads; of these:\n  2984630 (100.00%) were paired; of these:\n    124950 (4.19%) aligned concordantly 0 times\n    2263130 (75.83%) aligned concordantly exactly 1 time\n    596550 (19.99%) aligned concordantly >1 times\n95.81% overall alignment rate\n";
        let found = bowtie2_log(log).unwrap();
        assert_eq!((found.pairs, found.aligned), (2_984_630, 2_859_680));
        assert!((found.rate.unwrap() - 0.9581).abs() < 1e-9);
        assert_eq!(bowtie2_log("nothing"), None);
    }

    #[test]
    fn fragment_lengths_add_halves_and_find_nucleosomes() {
        let mut text = String::new();
        for length in 20..600_u32 {
            let l = f64::from(length);
            let value = 1000.0 * (-((l - 180.0) / 30.0).powi(2) / 2.0).exp()
                + 400.0 * (-((l - 360.0) / 40.0).powi(2) / 2.0).exp()
                + 5.0;
            let _ = writeln!(text, "{length}\t{value:.1}");
        }
        text.push_str("50\t0.5\n");
        let bins = fragment_lengths(&text);
        assert!(bins.iter().all(|(_, n)| *n > 0));
        assert_eq!(nucleosomes(&bins), Some(true));
        assert!(under_120(&bins).is_some_and(|s| s < 0.2));
        // A transcription factor: mostly short fragments, no second hill.
        let short: Vec<(u32, u64)> = (20..400)
            .map(|l| (l, if l < 120 { 500 } else { 10 }))
            .collect();
        assert_eq!(nucleosomes(&short), Some(false));
        assert!(under_120(&short).is_some_and(|s| s > 0.5));
    }

    fn row(name: &str, control: bool) -> AtacQualitySample {
        AtacQualitySample {
            sample: name.into(),
            paired: true,
            control: control.then_some(sandhill_proto::ChipControlKind::Igg),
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
            table: TABLE.into(),
            multiqc_report: None,
            ataqv_report: None,
            figures: Vec::new(),
            figure_notes: Vec::new(),
        }
    }

    /// The Henikoff lab's CTCF CUT&RUN (2026-12-10): mostly
    /// nucleosome-sized fragments, one note that says the peaks are what to
    /// judge, no warning (Q1206).
    #[test]
    fn a_factors_long_fragments_are_one_note_that_points_to_the_peaks() {
        let mut samples = Vec::new();
        for (name, share) in [
            ("K562_CTCF_rep1", 0.234),
            ("K562_CTCF_rep2", 0.133),
            ("K562_CTCF_rep3", 0.169),
        ] {
            let mut r = row(name, false);
            r.alignment = Some(0.9);
            r.usable_fragments = Some(5_500_000);
            r.under_120 = Some(share);
            samples.push(r);
        }
        let mut q = quality(samples);
        assess(
            &mut q,
            ChipMethod::CutRun,
            ChipTarget::Factor,
            false,
            &BTreeMap::new(),
        );
        assert!(
            q.checks.iter().all(|c| c.outcome != Mark::Warning),
            "{:?}",
            q.checks
        );
        let notes: Vec<&String> = q
            .advisories
            .iter()
            .filter(|a| a.contains("under 120 bases"))
            .collect();
        assert_eq!(notes.len(), 1, "{:?}", q.advisories);
        assert_eq!(
            notes[0],
            "K562_CTCF_rep1, K562_CTCF_rep2 and K562_CTCF_rep3 have 23%, 13% and 17% of their fragments under 120 bases, the size a transcription factor protects. CUT&RUN often carries nucleosome-sized fragments around a factor, so the peaks are what to judge."
        );
    }

    #[test]
    fn a_sample_under_a_thousand_spike_in_reads_is_warned_about_and_scaled_out() {
        let mut samples = Vec::new();
        for (name, reads, share) in [
            ("K562_CTCF_rep1", 31_600, 0.0062),
            ("K562_CTCF_rep2", 32_700, 0.0071),
            ("K562_CTCF_rep3", 640, 0.0002),
        ] {
            let mut r = row(name, false);
            r.spike_in_reads = Some(reads);
            r.spike_in_share = Some(share);
            r.alignment = Some(0.95);
            r.usable_fragments = Some(4_000_000);
            r.under_120 = Some(0.6);
            r.duplicates = Some(0.1);
            samples.push(r);
        }
        let mut igg = row("K562_IgG_rep1", true);
        igg.spike_in_reads = Some(113_100);
        igg.spike_in_share = Some(0.029);
        samples.push(igg);
        let mut q = quality(samples);
        assess(
            &mut q,
            ChipMethod::CutRun,
            ChipTarget::Factor,
            true,
            &BTreeMap::new(),
        );
        let warnings: Vec<&GuidedCheck> = q
            .checks
            .iter()
            .filter(|c| c.outcome == Mark::Warning)
            .collect();
        assert_eq!(warnings.len(), 1, "{:?}", q.checks);
        assert!(
            warnings[0]
                .text
                .starts_with("K562_CTCF_rep3 has 640 reads from the spike-in")
        );
        assert!(warnings[0].text.contains("about 50 times"));
        assert!(
            q.checks
                .iter()
                .any(|c| c.text.starts_with("More than half"))
        );
        assert!(
            q.advisories
                .iter()
                .any(|a| a.contains("within the 0.2 to 5%") && a.contains("IgG"))
        );
        assert_eq!(q.samples[2].checks.len(), 1);

        // With the run's scale factors, the figure against its IgG follows
        // the one against the other samples (Q1254).
        q.samples[2].against = Some("K562_IgG_rep1".into());
        let factors = BTreeMap::from([
            ("K562_CTCF_rep3".to_owned(), 10_000.0 / 640.0),
            ("K562_IgG_rep1".to_owned(), 10_000.0 / 113_100.0),
        ]);
        assess(
            &mut q,
            ChipMethod::CutRun,
            ChipTarget::Factor,
            true,
            &factors,
        );
        assert_eq!(
            q.samples[2].checks[0].text,
            "K562_CTCF_rep3 has 640 reads from the spike-in, under nf-core’s 1,000: too few to scale by. Scaled by them, its track would be about 50 times the others’, and so would the signal its peaks are found and compared by. By the run’s scale factors, 15.6 against 0.0884, its track was scaled about 180 times above its IgG’s."
        );
    }

    fn library(sample: &str, group: &str, replicate: u32, control: Option<&str>) -> AtacSample {
        let is_control = control.is_none();
        AtacSample {
            assignment: sandhill_proto::AtacAssignment {
                sample: sample.into(),
                group: if is_control {
                    String::new()
                } else {
                    group.into()
                },
                replicate,
                control: control.map(str::to_owned),
                control_kind: is_control.then_some(sandhill_proto::ChipControlKind::Igg),
                ..Default::default()
            },
            pipeline_group: group.into(),
            pipeline_replicate: replicate,
        }
    }

    /// nf-core's file as its code writes it: no header, its id, its group
    /// and the factor, controls too, sorted by id.
    #[test]
    fn nf_cores_scale_factors_are_read_by_each_librarys_id() {
        let rows = [
            library("K562_K27me3_rep1", "H3K27me3", 1, Some("K562_IgG_rep1")),
            library("K562_K27me3_rep2", "H3K27me3", 2, Some("K562_IgG_rep2")),
            library("K562_IgG_rep1", "IgG", 1, None),
            library("K562_IgG_rep2", "IgG", 2, None),
            library("K562_K27me3_rep3", "H3K27me3", 3, Some("K562_IgG_rep1")),
        ];
        let project = tempfile::tempdir().unwrap();
        assert!(factors_in(project.path(), &rows).is_empty());
        fs::create_dir(project.path().join("pipeline")).unwrap();
        fs::write(
            project.path().join(SCALE_FACTORS),
            "H3K27me3_R1,H3K27me3,44.6428571429\nH3K27me3_R2,H3K27me3,21.0970464135\nIgG_1_R1,IgG_1,0.1298701299\nIgG_2_R1,IgG_2,0.1298701299\nnot,a factor\n",
        )
        .unwrap();
        let factors = factors_in(project.path(), &rows);
        assert_eq!(factors.len(), 4, "{factors:?}");
        assert!((factors["K562_K27me3_rep1"] - 44.642_857_142_9).abs() < 1e-9);
        assert!((factors["K562_K27me3_rep2"] - 21.097_046_413_5).abs() < 1e-9);
        assert!((factors["K562_IgG_rep2"] - 0.129_870_129_9).abs() < 1e-12);
        // A library nf-core didn't list has no factor, so no figure.
        assert!(!factors.contains_key("K562_K27me3_rep3"));
        assert_eq!(
            [
                44.642_857_142_9,
                21.097_046_413_5,
                0.129_870_129_9,
                1.0,
                0.5,
                343.2,
                12_345.6
            ]
            .map(factor),
            ["44.6", "21.1", "0.13", "1", "0.5", "343", "12,346"]
        );
    }

    /// The CUT&Tag tutorial's K562 H3K27me3 with IgG and *E. coli* named,
    /// run on the lab server on 2026-12-11: nf-core's scale factors 44.6 and
    /// 21.1 for the samples (about 224 and 474 *E. coli* reads), 0.13 for
    /// each IgG (about 77,000), and SEACR found 204,983 and 304,875 peaks
    /// against 5,713 and 1,779 by the samples' own size (Q1254).
    #[test]
    fn the_k562_h3k27me3_warning_says_how_far_above_its_igg_each_track_was_scaled() {
        let rows = [
            library("K562_K27me3_rep1", "H3K27me3", 1, Some("K562_IgG_rep1")),
            library("K562_K27me3_rep2", "H3K27me3", 2, Some("K562_IgG_rep2")),
            library("K562_IgG_rep1", "IgG", 1, None),
            library("K562_IgG_rep2", "IgG", 2, None),
        ];
        let factors = factors_by_name(
            "H3K27me3_R1,H3K27me3,44.6428571429\nH3K27me3_R2,H3K27me3,21.0970464135\nIgG_1_R1,IgG_1,0.1298701299\nIgG_2_R1,IgG_2,0.1298701299\n",
            &rows,
        );
        let mut samples = Vec::new();
        for (name, reads, igg) in [
            ("K562_K27me3_rep1", 224, "K562_IgG_rep1"),
            ("K562_K27me3_rep2", 474, "K562_IgG_rep2"),
        ] {
            let mut r = row(name, false);
            r.against = Some(igg.into());
            r.spike_in_reads = Some(reads);
            samples.push(r);
        }
        for name in ["K562_IgG_rep1", "K562_IgG_rep2"] {
            let mut r = row(name, true);
            r.spike_in_reads = Some(77_000);
            samples.push(r);
        }
        let mut q = quality(samples);
        assess(
            &mut q,
            ChipMethod::CutTag,
            ChipTarget::BroadMark,
            true,
            &factors,
        );
        let warnings: Vec<&str> = q
            .checks
            .iter()
            .filter(|c| c.outcome == Mark::Warning)
            .map(|c| c.text.as_str())
            .collect();
        assert_eq!(
            warnings,
            [
                "K562_K27me3_rep1 has 224 reads from the spike-in, under nf-core’s 1,000: too few to scale by. By the run’s scale factors, 44.6 against 0.13, its track was scaled about 340 times above its IgG’s.",
                "K562_K27me3_rep2 has 474 reads from the spike-in, under nf-core’s 1,000: too few to scale by. By the run’s scale factors, 21.1 against 0.13, its track was scaled about 160 times above its IgG’s.",
            ]
        );
        // Each sample's own row carries the same words.
        assert_eq!(q.samples[1].checks[0].text, warnings[1]);
        assert!(q.samples[2].checks.is_empty() && q.samples[3].checks.is_empty());

        // Without the run's file there is no figure, and the first
        // sentence is as before.
        let mut plain = quality(q.samples.clone());
        assess(
            &mut plain,
            ChipMethod::CutTag,
            ChipTarget::BroadMark,
            true,
            &BTreeMap::new(),
        );
        assert_eq!(
            plain.checks[0].text,
            "K562_K27me3_rep1 has 224 reads from the spike-in, under nf-core’s 1,000: too few to scale by."
        );
    }

    /// A sample with no *E. coli* reads is left at 1 beside its IgG's
    /// factor; a thin IgG gets no figure of its own, and a sample scaled
    /// less than twice its IgG none either.
    #[test]
    fn a_sample_with_no_spike_in_reads_is_named_against_its_iggs_factor() {
        let mut samples = Vec::new();
        for (name, reads) in [("K562_CTCF_rep1", 0), ("K562_CTCF_rep2", 592)] {
            let mut r = row(name, false);
            r.against = Some("K562_IgG_rep1".into());
            r.spike_in_reads = Some(reads);
            samples.push(r);
        }
        let mut igg = row("K562_IgG_rep1", true);
        igg.spike_in_reads = Some(860);
        samples.push(igg);
        let factors = BTreeMap::from([
            ("K562_CTCF_rep1".to_owned(), 1.0),
            ("K562_CTCF_rep2".to_owned(), 10_000.0 / 592.0),
            ("K562_IgG_rep1".to_owned(), 10_000.0 / 860.0),
        ]);
        let mut q = quality(samples);
        assess(
            &mut q,
            ChipMethod::CutRun,
            ChipTarget::Factor,
            true,
            &factors,
        );
        let warnings: Vec<&str> = q
            .checks
            .iter()
            .filter(|c| c.outcome == Mark::Warning)
            .map(|c| c.text.as_str())
            .collect();
        assert_eq!(
            warnings,
            [
                "K562_CTCF_rep1 has 0 reads from the spike-in, under nf-core’s 1,000: too few to scale by. With none, nf-core leaves it unscaled beside samples scaled by theirs.",
                "K562_CTCF_rep2 has 592 reads from the spike-in, under nf-core’s 1,000: too few to scale by.",
                "K562_IgG_rep1 has 860 reads from the spike-in, under nf-core’s 1,000: too few to scale by.",
            ]
        );
        // Beside an IgG at 0.13, the unscaled sample stands about 8 times
        // above it.
        let factors = BTreeMap::from([
            ("K562_CTCF_rep1".to_owned(), 1.0),
            ("K562_IgG_rep1".to_owned(), 10_000.0 / 77_000.0),
        ]);
        assess(
            &mut q,
            ChipMethod::CutRun,
            ChipTarget::Factor,
            true,
            &factors,
        );
        assert_eq!(
            q.checks[0].text,
            "K562_CTCF_rep1 has 0 reads from the spike-in, under nf-core’s 1,000: too few to scale by. With none, nf-core leaves it unscaled beside samples scaled by theirs. Its IgG’s track was scaled by 0.13, leaving its own about 8 times above it."
        );
    }

    #[test]
    fn small_tutorial_libraries_get_a_note_not_a_warning() {
        let mut samples = Vec::new();
        for (name, pairs, usable, peaks) in [
            ("K562_K4me3_rep1", 1_581_710, 1_210_000, 13_906),
            ("K562_K4me3_rep2", 1_885_056, 1_460_000, 15_212),
        ] {
            let mut r = row(name, false);
            r.reads = Some(pairs);
            r.usable_fragments = Some(usable);
            r.peaks = Some(peaks);
            r.alignment = Some(0.97);
            r.frip = Some(0.4);
            samples.push(r);
        }
        let mut q = quality(samples);
        assess(
            &mut q,
            ChipMethod::CutTag,
            ChipTarget::SharpMark,
            false,
            &BTreeMap::new(),
        );
        assert!(
            q.checks.iter().all(|c| c.outcome == Mark::Pass),
            "{:?}",
            q.checks
        );
        assert!(
            q.advisories
                .iter()
                .any(|a| a.contains("under the 3 million"))
        );
        assert!(
            q.checks
                .iter()
                .any(|c| c.text.contains("about as many peaks"))
        );
        assert!(
            q.notes
                .iter()
                .any(|n| n.starts_with("CUT&Tag has no ENCODE standard"))
        );
    }
}
