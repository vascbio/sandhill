//! Read nf-core/atacseq's per-replicate quality files.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    ATAC_ATAQV, AtacQuality, AtacQualitySample, GuidedCheck, GuidedOutcome as Mark,
    PIPELINE_RESULTS, ReadsOrganism,
};
use serde::Deserialize;

use super::{Assay, SheetSample, Work, atac_outputs, quality};

const QUALITY: &str = ".sandhill/pipeline/atac-quality.json";
const TABLE: &str = "results/peaks/read_quality.tsv";
pub(super) const MIN_TRIMMED: u64 = 10_000;

#[derive(Clone, Copy, Default)]
pub(super) struct InPeaks {
    pub assigned: u64,
    pub total: u64,
}

/// featureCounts increments one status per input unit even with -O. An
/// assigned fragment can also contribute a count to several region rows.
pub(super) fn featurecounts_summary(
    text: &str,
    samples: &[SheetSample],
) -> Result<BTreeMap<String, InPeaks>> {
    let mut lines = text
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    let mut header = lines
        .next()
        .context("featureCounts' summary is empty.")?
        .split('\t');
    ensure!(
        header.next() == Some("Status"),
        "featureCounts' summary is missing its Status column."
    );
    let names = header
        .map(|name| atac_outputs::column_sample(name, samples))
        .collect::<Result<Vec<_>>>()?;
    let mut counts = vec![InPeaks::default(); names.len()];
    let mut assigned_seen = false;
    for line in lines {
        let mut fields = line.split('\t');
        let status = fields.next().unwrap_or_default();
        ensure!(
            status == "Assigned" || status.starts_with("Unassigned_"),
            "Unknown featureCounts status {status}."
        );
        if status == "Assigned" {
            ensure!(
                !assigned_seen,
                "featureCounts reported Assigned more than once."
            );
            assigned_seen = true;
        }
        for count in &mut counts {
            let value = fields
                .next()
                .context("A featureCounts summary row is short.")?
                .parse::<u64>()?;
            count.total = count
                .total
                .checked_add(value)
                .context("featureCounts reported too many fragments.")?;
            if status == "Assigned" {
                count.assigned = value;
            }
        }
        ensure!(
            fields.next().is_none(),
            "A featureCounts summary row has extra columns."
        );
    }
    ensure!(
        assigned_seen && !names.is_empty(),
        "featureCounts' summary has no assigned-fragment row."
    );
    let n = names.len();
    let result: BTreeMap<_, _> = names.into_iter().zip(counts).collect();
    ensure!(
        result.len() == n,
        "featureCounts repeated a sample in its summary."
    );
    Ok(result)
}

fn count(line: &str) -> Option<u64> {
    line.split_whitespace()
        .next()?
        .replace(',', "")
        .parse()
        .ok()
}

fn flagstat(text: &str, label: &str) -> Option<u64> {
    text.lines().find_map(|line| {
        let (head, rest) = line.split_once(" + ")?;
        let (_, status) = rest.split_once(' ')?;
        (status == label
            || status
                .strip_prefix(label)
                .is_some_and(|suffix| suffix.starts_with(" (")))
        .then(|| count(head))
        .flatten()
    })
}

fn fraction(n: Option<u64>, d: Option<u64>) -> Option<f64> {
    let (n, d) = (n?, d?);
    (d > 0 && n <= d).then(|| n as f64 / d as f64)
}

fn mitochondrial_idxstats(text: &str) -> Option<f64> {
    let mut mitochondrial = None;
    let mut total = 0_u64;
    for line in text.lines() {
        let mut fields = line.split('\t');
        let [sequence, _, mapped, unmapped] =
            std::array::from_fn(|_| fields.next().unwrap_or_default());
        let mapped = mapped.parse::<u64>().ok()?;
        total = total
            .checked_add(mapped)?
            .checked_add(unmapped.parse().ok()?)?;
        if matches!(sequence, "chrM" | "MT" | "chrMT" | "M") {
            mitochondrial = Some(mapped);
        }
    }
    fraction(mitochondrial, Some(total))
}

pub(super) fn trimmed_lanes(project: &Path, sample: &SheetSample) -> Vec<(u64, u64)> {
    let Some(row) = &sample.atac else {
        return Vec::new();
    };
    let id = row.pipeline_sample();
    let folder = project.join(PIPELINE_RESULTS).join("trimgalore/logs");
    (1..=sample.lanes.len())
        .filter_map(|i| {
            let mate = if sample.paired { "_2" } else { "" };
            let path = folder.join(format!("{id}_T{i}{mate}.fastq.gz_trimming_report.txt"));
            let text = fs::read_to_string(path).ok()?;
            quality::trimmed_report(&text)
        })
        .collect()
}

#[derive(Deserialize)]
struct AtaqvReport {
    metrics: AtaqvMetrics,
}

#[derive(Deserialize)]
struct AtaqvMetrics {
    total_reads: Option<u64>,
    hqaa: Option<u64>,
    total_autosomal_reads: Option<u64>,
    total_mitochondrial_reads: Option<u64>,
    duplicate_autosomal_reads: Option<u64>,
    tss_enrichment: Option<f64>,
    #[serde(default)]
    fragment_length_counts: Vec<(u32, u64, Option<f64>)>,
}

fn picard_sizes(text: &str) -> Vec<(u32, u64)> {
    let Some((_, histogram)) = text.split_once("## HISTOGRAM") else {
        return Vec::new();
    };
    histogram
        .lines()
        .skip(2)
        .map_while(|line| {
            let mut fields = line.split_whitespace();
            let length = fields.next()?.parse().ok()?;
            let count = fields.next()?.parse().ok()?;
            Some((length, count))
        })
        .collect()
}

fn profile(reader: impl BufRead) -> Option<Vec<(i32, f64)>> {
    let mut rows = reader.lines().skip(1);
    // The pinned reference-point matrix spans 3,000 bp either side of the
    // gene start. Its plotProfile output instead uses the scaled gene body.
    let dimensions = rows.next()?.ok()?;
    let width = dimensions
        .strip_prefix("#downstream:3000\tupstream:3000\tbody:0\tbin size:")?
        .split('\t')
        .next()?
        .parse::<i32>()
        .ok()?;
    if width <= 0 || 6000 % width != 0 {
        return None;
    }
    let mut bins = vec![(0.0, 0_usize); (6000 / width) as usize];
    for row in rows.skip(1) {
        let row = row.ok()?;
        let mut values = row.split('\t');
        for (sum, n) in &mut bins {
            let signal = values.next()?.parse::<f64>().ok()?;
            if signal.is_finite() {
                *sum += signal;
                *n += 1;
            }
        }
        if values.next().is_some() {
            return None;
        }
    }
    Some(
        bins.into_iter()
            .enumerate()
            .filter(|(_, (_, n))| *n > 0)
            .map(|(i, (sum, n))| ((i as i32) * width + width / 2 - 3000, sum / n as f64))
            .collect(),
    )
}

pub(super) fn sample_numbers(project: &Path, sample: &SheetSample) -> AtacQualitySample {
    let mut out = AtacQualitySample {
        sample: sample.name.clone(),
        paired: sample.paired,
        ..Default::default()
    };
    let Some(row) = &sample.atac else { return out };
    let id = row.pipeline_sample();
    let trimmed = trimmed_lanes(project, sample);
    if trimmed.len() == sample.lanes.len() {
        out.reads = Some(trimmed.iter().map(|(reads, _)| reads).sum());
        out.trimmed = Some(trimmed.iter().map(|(_, kept)| kept).sum());
    }
    let bam = project.join(PIPELINE_RESULTS).join("bwa/merged_library");
    let stats = bam.join("samtools_stats");
    if let Ok(text) = fs::read_to_string(stats.join(format!("{id}.mLb.mkD.sorted.bam.flagstat"))) {
        out.alignment = fraction(
            flagstat(&text, "primary mapped"),
            flagstat(&text, "primary"),
        )
        .or_else(|| fraction(flagstat(&text, "mapped"), flagstat(&text, "in total")));
    }
    if !sample.paired
        && let Ok(text) =
            fs::read_to_string(stats.join(format!("{id}.mLb.mkD.sorted.bam.idxstats")))
    {
        out.mitochondrial = mitochondrial_idxstats(&text);
    }
    if let Ok(text) = fs::read_to_string(stats.join(format!("{id}.mLb.clN.sorted.bam.flagstat"))) {
        out.usable_fragments = if sample.paired {
            flagstat(&text, "read1")
        } else {
            flagstat(&text, "primary mapped").or_else(|| flagstat(&text, "mapped"))
        };
    }
    let count_path = bam.join(format!(
        "macs3/narrow_peak/qc/{id}.mLb.clN_peaks.count_mqc.tsv"
    ));
    out.peaks = fs::read_to_string(count_path).ok().and_then(|text| {
        text.lines()
            .rfind(|line| !line.starts_with('#'))
            .and_then(|line| count(line.split_once('\t')?.1))
    });
    if out.peaks.is_none()
        && let Ok(file) = fs::File::open(project.join(atac_outputs::sample_peak(&id)))
    {
        out.peaks = BufReader::new(file)
            .lines()
            .try_fold(0, |n, line| {
                let line = line?;
                Ok::<_, std::io::Error>(n + u64::from(!line.is_empty() && !line.starts_with('#')))
            })
            .ok();
    }
    out
}

fn measure_sample(
    project: &Path,
    sample: &SheetSample,
    assigned: Option<InPeaks>,
) -> AtacQualitySample {
    let mut out = sample_numbers(project, sample);
    let Some(row) = &sample.atac else { return out };
    let id = row.pipeline_sample();
    let bam = project.join(PIPELINE_RESULTS).join("bwa/merged_library");
    let json = bam.join(format!("ataqv/narrow_peak/{id}.ataqv.json"));
    let metrics = fs::read(json).ok().and_then(|data| {
        let reports: Vec<AtaqvReport> = serde_json::from_slice(&data).ok()?;
        let [report]: [AtaqvReport; 1] = reports.try_into().ok()?;
        Some(report.metrics)
    });
    if let Some(metrics) = &metrics
        && sample.paired
    {
        out.mitochondrial = fraction(metrics.total_mitochondrial_reads, metrics.total_reads);
        out.duplicate_autosomal = fraction(
            metrics.duplicate_autosomal_reads,
            metrics.total_autosomal_reads,
        );
        out.high_quality_autosomal_share = fraction(metrics.hqaa, metrics.total_reads);
        out.tss_enrichment = metrics.tss_enrichment.filter(|n| n.is_finite() && *n >= 0.);
    }
    if sample.paired {
        let insert = bam.join(format!("picard_metrics/{id}.mLb.clN.insert_size_metrics"));
        out.fragment_sizes = fs::read_to_string(insert)
            .ok()
            .map(|text| picard_sizes(&text))
            .filter(|bins| !bins.is_empty())
            .or_else(|| {
                metrics.map(|metrics| {
                    metrics
                        .fragment_length_counts
                        .into_iter()
                        .map(|(length, reads, _)| (length, reads / 2))
                        .collect()
                })
            })
            .unwrap_or_default();
    }
    if let Ok(table) = fs::File::open(bam.join(format!(
        "deeptools/plotprofile/{id}.mLb.clN.reference_point.computeMatrix.vals.mat.tab"
    ))) {
        out.tss_profile = profile(BufReader::new(table)).unwrap_or_default();
    }
    if let Some(frip) = assigned {
        out.fragments_assigned = Some(frip.assigned);
        out.fragments_counted = Some(frip.total);
        out.frip = fraction(Some(frip.assigned), Some(frip.total));
    }
    out
}

fn fragment_pattern(bins: &[(u32, u64)]) -> Option<bool> {
    if bins.is_empty() {
        return None;
    }
    let mut counts = vec![0_u64; 320];
    for &(i, value) in bins {
        if let Some(count) = counts.get_mut(i as usize) {
            *count = value;
        }
    }
    let smooth: Vec<_> = counts
        .windows(11)
        .map(|window| window.iter().sum::<u64>())
        .collect();
    let high = smooth.iter().copied().max()?;
    let bump = |start, end| {
        (start..end).any(|i: usize| {
            let j = i - 5;
            smooth[j] > 0
                && smooth[j] >= high.div_ceil(20)
                && smooth[j] > smooth[j - 10]
                && smooth[j] > smooth[j + 10]
        })
    };
    Some(bump(17, 100) && bump(147, 295))
}

fn checks(
    sample: &AtacQualitySample,
    organism: ReadsOrganism,
    median_peaks: Option<u64>,
) -> Vec<GuidedCheck> {
    let mut checks = Vec::new();
    let mut add = |outcome, text| checks.push(GuidedCheck { outcome, text });
    let name = &sample.sample;
    let band = |value, acceptable, ideal| {
        if value > ideal {
            Mark::Pass
        } else if value >= acceptable {
            Mark::Warning
        } else {
            Mark::Fail
        }
    };
    if let Some(value) = sample.alignment {
        add(
            band(value, 0.80, 0.95),
            format!(
                "{name}: {:.1}% aligned. ENCODE says above 95% is ideal and above 80% may be acceptable.",
                value * 100.
            ),
        );
    }
    if let Some(share) = sample
        .high_quality_autosomal_share
        .filter(|value| *value < 0.5)
    {
        add(
            Mark::Warning,
            format!(
                "{name}: {:.1}% are high-quality autosomal alignments. Check the organism, duplicate and mitochondrial shares.",
                share * 100.
            ),
        );
    }
    if let Some(value) = sample.usable_fragments {
        let mark = if value >= 25_000_000 {
            Mark::Pass
        } else if value >= 10_000_000 {
            Mark::Warning
        } else {
            Mark::Fail
        };
        add(
            mark,
            format!(
                "{name}: {value} usable {}. ENCODE's target is 25 million per replicate. Sandhill flags fewer than 10 million.",
                if sample.paired { "fragments" } else { "reads" }
            ),
        );
    }
    if let Some(value) = sample.duplicate_autosomal {
        add(
            band(1. - value, 0.70, 0.90),
            format!(
                "{name}: {:.1}% of autosomal reads are nonduplicates. The ENCODE library-complexity bands are above 90%, 70–90%, and below 70%. This is a stand-in for ENCODE's NRF.",
                (1. - value) * 100.
            ),
        );
    }
    if let Some(ok) = fragment_pattern(&sample.fragment_sizes) {
        add(
            if ok { Mark::Pass } else { Mark::Warning },
            format!(
                "{name}: {} ENCODE expects both a peak under 100 bases and a bump from 147 to 294 bases.",
                if ok {
                    "Both fragment-size features are visible."
                } else {
                    "Sandhill's fragment-size check did not find both features."
                }
            ),
        );
    }
    let tss_bands = match organism {
        ReadsOrganism::Human => Some((5., 7., "ENCODE's GRCh38 bands")),
        ReadsOrganism::Mouse => Some((10., 15., "ENCODE's mm10 bands, proposed for GRCm39")),
        _ => None,
    };
    if let Some((value, (acceptable, ideal, source))) = sample.tss_enrichment.zip(tss_bands) {
        add(
            band(value, acceptable, ideal),
            format!(
                "{name}: TSS enrichment is {value:.1}. {source} are below {acceptable}, {acceptable}–{ideal}, and above {ideal}."
            ),
        );
    }
    if let Some(value) = sample.frip {
        add(
            band(value, 0.20, 0.30),
            format!(
                "{name}: {:.1}% of fragments counted were in consensus regions. ENCODE's peak benchmark is above 30%, with above 20% acceptable.",
                value * 100.
            ),
        );
    }
    if let Some((value, median)) = sample.peaks.zip(median_peaks)
        && value.saturating_mul(3) < median
    {
        add(
            Mark::Warning,
            format!("{name}: {value} peaks, fewer than a third of the study median ({median})."),
        );
    }
    checks
}

pub(super) fn measure(
    project: &Path,
    work: &Work,
    active: &[SheetSample],
    assignments: &BTreeMap<String, InPeaks>,
) -> Result<AtacQuality> {
    let reference = &work.plan.reference.reference;
    let organism = if reference.origin.is_gencode() {
        reference.organism
    } else {
        ReadsOrganism::Other
    };
    let mut samples: Vec<_> = active
        .iter()
        .map(|sample| measure_sample(project, sample, assignments.get(&sample.name).copied()))
        .collect();
    let mut peaks: Vec<_> = samples.iter().filter_map(|sample| sample.peaks).collect();
    peaks.sort_unstable();
    let median = (!peaks.is_empty()).then(|| {
        let a = peaks[(peaks.len() - 1) / 2];
        let b = peaks[peaks.len() / 2];
        a + (b - a) / 2
    });
    for sample in &mut samples {
        sample.checks = checks(sample, organism, median);
    }
    let mut text = String::from(
        "sample\tpaired_end\treads_or_pairs\ttrimmed\talignment\thigh_quality_autosomal_share\tusable_fragments\tmitochondrial\tduplicate_autosomal\ttss_enrichment\tfrip\tfragments_assigned\tfragments_counted\tpeaks\n",
    );
    fn cell(value: Option<impl ToString>) -> String {
        value.map_or_else(|| "NA".into(), |value| value.to_string())
    }
    for row in &samples {
        let values = [
            row.sample.clone(),
            row.paired.to_string(),
            cell(row.reads),
            cell(row.trimmed),
            cell(row.alignment),
            cell(row.high_quality_autosomal_share),
            cell(row.usable_fragments),
            cell(row.mitochondrial),
            cell(row.duplicate_autosomal),
            cell(row.tss_enrichment),
            cell(row.frip),
            cell(row.fragments_assigned),
            cell(row.fragments_counted),
            cell(row.peaks),
        ];
        writeln!(text, "{}", values.join("\t"))?;
    }
    let has = |path: &str| project.join(path).is_file().then(|| path.into());
    let quality = AtacQuality {
        sentence: format!("Read quality for {} samples.", samples.len()),
        samples,
        notes: vec![
            "BWA places most reads somewhere. The high-quality share counts nonduplicate, properly paired autosomal alignments with mapping quality at least 30.".into(),
            "Mitochondrial reads are shown before filtering, from ataqv for paired-end reads and the alignment index for single-end reads. Their cost is reflected in usable fragments.".into(),
            "Sandhill's FRiP counts each assigned fragment once across the consensus regions. ENCODE's benchmark uses its own reproducible peaks.".into(),
            "Single-end samples have no ataqv pair measurements or fragment-size check. Missing measurements are shown as unavailable.".into(),
        ],
        table: TABLE.into(),
        multiqc_report: has(Assay::Atac.multiqc()),
        ataqv_report: has(ATAC_ATAQV),
    };
    crate::files::write_atomic(&project.join(TABLE), text.as_bytes())?;
    crate::files::write_atomic(
        &project.join(QUALITY),
        &serde_json::to_vec_pretty(&quality)?,
    )?;
    Ok(quality)
}

pub(crate) fn saved(project: &Path) -> Option<AtacQuality> {
    serde_json::from_slice(&fs::read(project.join(QUALITY)).ok()?).ok()
}
