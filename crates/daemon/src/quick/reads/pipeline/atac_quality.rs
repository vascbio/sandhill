//! Read nf-core/atacseq's per-replicate quality files.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;

use anyhow::{Context, Result, ensure};
use sandhill_proto::{ATAC_ATAQV, AtacQuality, AtacQualitySample, PIPELINE_RESULTS, ReadsOrganism};
use serde::Deserialize;

use super::nf_core::ATACSEQ;
use super::{SheetSample, Work, atac_outputs, quality};

mod figures;
mod tss;
mod words;

pub(super) const QUALITY: &str = ".sandhill/pipeline/atac-quality.json";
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
    (d > 0 && n <= d).then_some(n as f64 / d as f64)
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
    #[serde(default)]
    fragment_length_counts: Vec<(u32, u64, Option<f64>)>,
}

fn ataqv(project: &Path, id: &str) -> Option<AtaqvMetrics> {
    let json = project.join(PIPELINE_RESULTS).join(format!(
        "bwa/merged_library/ataqv/narrow_peak/{id}.ataqv.json"
    ));
    let [report]: [AtaqvReport; 1] = serde_json::from_slice(&fs::read(json).ok()?).ok()?;
    Some(report.metrics)
}

fn apply_ataqv(sample: &mut AtacQualitySample, metrics: &AtaqvMetrics) {
    sample.mitochondrial =
        fraction(metrics.total_mitochondrial_reads, metrics.total_reads).or(sample.mitochondrial);
    sample.duplicate_autosomal = fraction(
        metrics.duplicate_autosomal_reads,
        metrics.total_autosomal_reads,
    );
    if sample.paired {
        sample.high_quality_autosomal_share = fraction(metrics.hqaa, metrics.total_reads);
    }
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
    let metrics = ataqv(project, &id);
    if let Some(metrics) = &metrics {
        apply_ataqv(&mut out, metrics);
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

fn multiqc_report(project: &Path) -> Option<String> {
    let default = ATACSEQ.multiqc;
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

/// Measures every sample, draws Read quality's figures with `rscript` and
/// saves the report.
pub(super) fn measure(
    project: &Path,
    work: &Work,
    active: &[SheetSample],
    assignments: &BTreeMap<String, InPeaks>,
    rscript: Option<&Path>,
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
    let source_samples: Vec<_> = active.iter().filter_map(|row| row.atac.clone()).collect();
    let scores = tss::measure(project, work, active);
    apply_tss(&mut samples, &source_samples, scores.as_ref());
    let (checks, advisories) = words::assess(&mut samples, organism);
    let has = |path: &str| project.join(path).is_file().then(|| path.into());
    let mut quality = AtacQuality {
        sentence: words::sentence(&samples),
        samples,
        encode_tss: scores.is_some(),
        checks,
        advisories,
        notes: words::NOTES.iter().map(|line| (*line).into()).collect(),
        table: TABLE.into(),
        multiqc_report: multiqc_report(project),
        ataqv_report: has(ATAC_ATAQV),
        figures: Vec::new(),
        figure_notes: Vec::new(),
    };
    let groups = active
        .iter()
        .filter_map(|sample| {
            let row = sample.atac.as_ref()?;
            Some((sample.name.clone(), row.assignment.group.clone()))
        })
        .collect();
    figures::draw(
        project,
        &mut quality,
        &groups,
        !assignments.is_empty(),
        rscript,
    );
    save(project, &quality)?;
    Ok(quality)
}

fn apply_tss(
    samples: &mut [AtacQualitySample],
    sources: &[sandhill_proto::AtacSample],
    scores: Option<&BTreeMap<String, f64>>,
) {
    for sample in samples {
        sample.tss_enrichment = sources
            .iter()
            .find(|row| row.assignment.sample == sample.sample)
            .and_then(|row| scores?.get(&row.pipeline_sample()).copied());
    }
}

fn save(project: &Path, quality: &AtacQuality) -> Result<()> {
    let mut text = String::from(
        "sample\tpaired_end\treads_or_pairs\ttrimmed\talignment\thigh_quality_autosomal_share\tusable_fragments\tmitochondrial\tduplicate_autosomal\ttss_enrichment\tfrip\tfragments_assigned\tfragments_counted\tpeaks\n",
    );
    fn cell(value: Option<impl ToString>) -> String {
        value.map_or_else(|| "NA".into(), |value| value.to_string())
    }
    for row in &quality.samples {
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
    crate::files::write_atomic(&project.join(TABLE), text.as_bytes())?;
    crate::files::write_atomic(&project.join(QUALITY), &serde_json::to_vec_pretty(quality)?)
}

pub(crate) fn saved(project: &Path) -> Option<AtacQuality> {
    serde_json::from_slice(&fs::read(project.join(QUALITY)).ok()?).ok()
}

/// Supply a legacy Read quality record with the report figures, using only
/// the measurements already saved with the finished analysis.
pub(crate) fn figures_for_report(
    project: &Path,
    reads: &sandhill_proto::GuidedReads,
) -> Vec<sandhill_proto::GuidedFigure> {
    let Some(mut quality) = saved(project) else {
        return Vec::new();
    };
    if !quality.figures.is_empty()
        && quality
            .figures
            .iter()
            .all(|figure| project.join(&figure.file).is_file())
    {
        return quality.figures;
    }
    let groups = reads
        .atac
        .iter()
        .flat_map(|atac| &atac.assignments)
        .map(|row| (row.sample.clone(), row.group.clone()))
        .collect();
    let consensus = quality.samples.iter().any(|sample| sample.frip.is_some());
    let rscript = super::run::rscript(project, &super::run::Rscript::Find);
    figures::draw(
        project,
        &mut quality,
        &groups,
        consensus,
        rscript.as_deref(),
    );
    quality.figures
}

/// Apply the current bands to the saved measurements.
pub(crate) fn for_view(project: &Path) -> Option<AtacQuality> {
    let mut report = saved(project)?;
    if let Ok(analysis) = crate::quick::guided::read(project)
        && analysis.kind == sandhill_proto::GuidedKind::ChipCut
    {
        // CUT&RUN and CUT&Tag: their own marks (Q1187) and MultiQC's place;
        // never ChIP-seq's readers, which know nf-core/chipseq's files
        // (seen on the lab server, 2026-12-09: ENCODE's 10 million showed).
        if let Some(chip) = analysis.chip().filter(|chip| chip.method.is_cut()) {
            let spike = chip.spike_in == sandhill_proto::ChipSpikeIn::EColi;
            // The run's own scale factors, read again each time, so a run
            // measured before Q1254 shows them too.
            let factors = spike
                .then(|| super::work(project).ok())
                .flatten()
                .map(|work| super::cutrun_quality::scale_factors(project, &work))
                .unwrap_or_default();
            super::cutrun_quality::assess(&mut report, chip.method, chip.target, spike, &factors);
            report.multiqc_report = super::cutrun_quality::multiqc_report(project);
            return Some(report);
        }
        // A measurement saved before the readers knew the pinned names is
        // measured again from the run's small files, once, and saved.
        if super::chip_quality::stale(&report)
            && let Ok(work) = super::work(project)
            && let Ok(_lock) = super::try_lock(project)
            && let Ok(fresh) = super::chip_quality::remeasure(project, &work, &report)
        {
            report = fresh;
        }
        super::chip_quality::assess(&mut report, analysis.chip_target());
        report.multiqc_report = super::chip_quality::multiqc_for_view(project);
        return Some(report);
    }
    let mut updated_tss = false;
    let lock = (!report.encode_tss)
        .then(|| super::try_lock(project).ok())
        .flatten();
    if lock.is_some() {
        report = saved(project)?;
        if !report.encode_tss
            && let Ok(work) = super::work(project)
        {
            let active = work.active_samples();
            if let Some(scores) = tss::measure(project, &work, &active) {
                let sources: Vec<_> = active.into_iter().filter_map(|row| row.atac).collect();
                apply_tss(&mut report.samples, &sources, Some(&scores));
                report.encode_tss = true;
                updated_tss = true;
            }
        }
    }
    if !report.encode_tss {
        apply_tss(&mut report.samples, &[], None);
    }
    report.multiqc_report = multiqc_report(project);
    let analysis = crate::quick::guided::read(project).ok();
    let pipeline = analysis
        .as_ref()
        .and_then(|a| a.reads.as_ref()?.pipeline.as_ref());
    if let Some(pipeline) = pipeline {
        let samples = pipeline.atac.as_ref().map_or(&[][..], |atac| &atac.samples);
        update_words(project, &mut report, Some(&pipeline.reference), samples);
    } else if let Ok(work) = super::work(project) {
        let samples: Vec<_> = work
            .active_samples()
            .into_iter()
            .filter_map(|row| row.atac)
            .collect();
        let reference = work.plan.reference.reference;
        update_words(project, &mut report, Some(&reference), &samples);
    } else {
        let reference = analysis
            .as_ref()
            .and_then(|a| a.reads.as_ref()?.reference.as_ref());
        update_words(project, &mut report, reference, &[]);
    }
    if updated_tss && let Err(error) = save(project, &report) {
        tracing::warn!(%error, "could not save updated ATAC TSS enrichment");
    }
    Some(report)
}

fn update_words(
    project: &Path,
    report: &mut AtacQuality,
    reference: Option<&sandhill_proto::ReadsReferenceUsed>,
    source_samples: &[sandhill_proto::AtacSample],
) {
    let organism = reference
        .filter(|reference| reference.origin.is_gencode())
        .map_or(ReadsOrganism::Other, |reference| reference.organism);
    // Records before the screens left out single-end ataqv numbers.
    if report.sentence.starts_with("Read quality for ") {
        for sample in report.samples.iter_mut().filter(|sample| !sample.paired) {
            if let Some(metrics) = source_samples
                .iter()
                .find(|row| row.assignment.sample == sample.sample)
                .and_then(|row| ataqv(project, &row.pipeline_sample()))
            {
                apply_ataqv(sample, &metrics);
            }
        }
    }
    (report.checks, report.advisories) = words::assess(&mut report.samples, organism);
    report.sentence = words::sentence(&report.samples);
    report.notes = words::NOTES.iter().map(|line| (*line).into()).collect();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiqc_opens_the_default_or_one_title_prefixed_report_on_reopen() {
        let temporary = crate::quick::test_common::tempdir().unwrap();
        let project = temporary.path();
        let default = Path::new(ATACSEQ.multiqc);
        let folder = default.parent().unwrap();
        fs::create_dir_all(project.join(folder)).unwrap();
        fs::create_dir_all(project.join(QUALITY).parent().unwrap()).unwrap();
        let previous = AtacQuality {
            sentence: "4 samples.".into(),
            samples: Vec::new(),
            encode_tss: true,
            checks: Vec::new(),
            advisories: Vec::new(),
            notes: Vec::new(),
            table: TABLE.into(),
            multiqc_report: None,
            ataqv_report: None,
            figures: Vec::new(),
            figure_notes: Vec::new(),
        };
        fs::write(
            project.join(QUALITY),
            serde_json::to_vec(&previous).unwrap(),
        )
        .unwrap();
        let report = || for_view(project).unwrap().multiqc_report;

        let prefixed = folder.join("atac-encode-reads-analysis_multiqc_report.html");
        let second = folder.join("another_multiqc_report.html");
        fs::write(
            project.join(folder).join("summary.html"),
            "<html>Summary</html>",
        )
        .unwrap();
        assert_eq!(report(), None);
        fs::write(project.join(&prefixed), "<html>MultiQC</html>").unwrap();
        assert_eq!(report().as_deref(), prefixed.to_str());
        fs::write(project.join(&second), "<html>Another report</html>").unwrap();
        assert_eq!(report(), None);
        fs::write(project.join(default), "<html>Default report</html>").unwrap();
        assert_eq!(report().as_deref(), default.to_str());
    }
}
