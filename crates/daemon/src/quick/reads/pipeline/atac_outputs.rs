//! Publish ATAC consensus regions, their counts and the outputs they came from.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;
use std::fs;
use std::io::{BufRead, BufReader, BufWriter, Write as IoWrite};
use std::path::Path;

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    ATAC_ATAQV, ATAC_COUNTS, ATAC_LIBRARY_SIZES, ATAC_REGIONS, AtacKeptFile, AtacOutputs,
    GuidedAtacPipeline, GuidedLeftOut, GuidedPipeline, GuidedStatus, GuidedStepId,
    PIPELINE_RESULTS, PipelineAlignments, PipelineOutputFile, PipelineOutputKind, PipelineStage,
};

use super::{SheetSample, StarUse, Work, atac, atac_quality, events, update_record};
use crate::quick::guided;
use crate::quick::reads::counts;

const CONSENSUS: &str = "bwa/merged_library/macs3/narrow_peak/consensus/consensus_peaks.mLb.clN";
pub(super) const LEFT_OUT_AFTER_FINISH: &str = "Left out of the region counts after finding peaks.";

pub(super) fn sample_peak(id: &str) -> String {
    format!("{PIPELINE_RESULTS}/bwa/merged_library/macs3/narrow_peak/{id}.mLb.clN_peaks.narrowPeak")
}

pub(super) fn column_sample(column: &str, samples: &[SheetSample]) -> Result<String> {
    let name = Path::new(column)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(column);
    // nf-core/atacseq's and nf-core/chipseq's filtered libraries, or the
    // duplicate-marked ones Sandhill counts for nf-core/cutandrun.
    let (id, cut) = match name.strip_suffix(".mLb.clN.sorted.bam") {
        Some(id) => (id, false),
        None => (
            name.strip_suffix(".target.markdup.sorted.bam")
                .with_context(|| format!("Unknown alignment column {column} in featureCounts."))?,
            true,
        ),
    };
    samples
        .iter()
        .find(|sample| {
            sample.atac.as_ref().is_some_and(|row| {
                if cut {
                    super::cutrun::nf_id(row) == id
                } else {
                    row.pipeline_sample() == id
                }
            })
        })
        .map(|sample| sample.name.clone())
        .with_context(|| format!("featureCounts listed an unknown sample {id}."))
}

#[derive(Debug)]
pub(super) struct Region {
    pub chr: String,
    pub start: u64,
    pub end: u64,
    pub source_id: String,
    pub summit: Option<(f64, u64)>,
}

impl Region {
    pub(super) fn id(&self) -> String {
        format!("{}:{}-{}", self.chr, self.start + 1, self.end)
    }
}

pub(super) fn regions(path: &Path) -> Result<Vec<Region>> {
    let mut regions = Vec::new();
    for line in BufReader::new(fs::File::open(path)?).lines() {
        let line = line?;
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split('\t');
        let [chr, start, end, id] = std::array::from_fn(|_| fields.next().unwrap_or_default());
        let start = start.parse::<u64>()?;
        let end = end.parse::<u64>()?;
        ensure!(
            end > start && !chr.is_empty() && !id.is_empty(),
            "Invalid consensus region in {}.",
            path.display()
        );
        regions.push(Region {
            chr: chr.into(),
            start,
            end,
            source_id: id.into(),
            summit: None,
        });
    }
    regions.sort_by(|a, b| (&a.chr, a.start, a.end).cmp(&(&b.chr, b.start, b.end)));
    ensure!(
        regions
            .windows(2)
            .all(|pair| pair[0].chr != pair[1].chr || pair[0].end <= pair[1].start),
        "The consensus regions overlap."
    );
    Ok(regions)
}

fn add_summits(project: &Path, samples: &[SheetSample], regions: &mut [Region]) -> Result<()> {
    add_summits_from(project, samples, regions, sample_peak)
}

/// The strongest summit in each region, from the samples' narrow peaks.
pub(super) fn add_summits_from(
    project: &Path,
    samples: &[SheetSample],
    regions: &mut [Region],
    peaks: impl Fn(&str) -> String,
) -> Result<()> {
    for sample in samples {
        let Some(row) = &sample.atac else { continue };
        let path = project.join(peaks(&row.pipeline_sample()));
        let Ok(file) = fs::File::open(path) else {
            continue;
        };
        for line in BufReader::new(file).lines() {
            let line = line?;
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let fields: Vec<_> = line.split('\t').collect();
            let [chr, start, end, _, _, _, signal, _, _, offset] = fields.as_slice() else {
                continue;
            };
            if *offset == "-1" {
                continue;
            }
            let pos = start
                .parse::<u64>()?
                .checked_add(offset.parse()?)
                .context("A peak summit is too large.")?;
            let signal = signal.parse::<f64>()?;
            if pos >= end.parse::<u64>()? || !signal.is_finite() {
                continue;
            }
            let i = regions.partition_point(|region| {
                region.chr.as_str() < *chr || (region.chr == *chr && region.end <= pos)
            });
            if let Some(region) = regions.get_mut(i)
                && region.chr == *chr
                && region.start <= pos
                && pos < region.end
                && region
                    .summit
                    .is_none_or(|(old, at)| signal > old || (signal == old && pos < at))
            {
                region.summit = Some((signal, pos));
            }
        }
    }
    Ok(())
}

pub(super) fn write_counts(
    project: &Path,
    path: &Path,
    regions: &[Region],
    samples: &[SheetSample],
) -> Result<Vec<String>> {
    let mut lines = BufReader::new(fs::File::open(path)?).lines();
    let mut names = Vec::new();
    for line in &mut lines {
        let line = line?;
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut columns = line.split('\t');
        ensure!(
            columns
                .by_ref()
                .take(6)
                .eq(["Geneid", "Chr", "Start", "End", "Strand", "Length"]),
            "featureCounts' columns have changed."
        );
        names = columns
            .map(|name| column_sample(name, samples))
            .collect::<Result<Vec<_>>>()?;
        break;
    }
    ensure!(
        !names.is_empty() && names.iter().collect::<HashSet<_>>().len() == names.len(),
        "featureCounts needs one column per counted sample."
    );
    let by_id: HashMap<_, _> = regions
        .iter()
        .enumerate()
        .map(|(i, row)| (row.source_id.as_str(), i))
        .collect();
    ensure!(
        by_id.len() == regions.len(),
        "nf-core repeated a region name."
    );
    let mut counts: Vec<Option<Vec<u64>>> = vec![None; regions.len()];
    for line in lines {
        let line = line?;
        if line.is_empty() {
            continue;
        }
        let mut cols = line.split('\t');
        let [id, chr, start, end, _, _] = std::array::from_fn(|_| cols.next().unwrap_or_default());
        let i = *by_id
            .get(id)
            .with_context(|| format!("featureCounts listed unknown region {id}."))?;
        let region = &regions[i];
        // This upstream pin copies the zero-based BED start into the
        // one-based SAF. Use the BED for coordinates, even after upstream fixes it.
        let start = start.parse::<u64>()?;
        ensure!(
            region.chr == chr
                && (start == region.start || start == region.start + 1)
                && end.parse::<u64>()? == region.end,
            "The coordinates for {id} in featureCounts and the consensus BED disagree."
        );
        let row = cols
            .map(str::parse::<u64>)
            .collect::<std::result::Result<Vec<_>, _>>()?;
        ensure!(
            row.len() == names.len() && counts[i].is_none(),
            "Invalid counts for region {id}."
        );
        counts[i] = Some(row);
    }
    let mut table = format!("region_id\t{}\n", names.join("\t"));
    for (region, row) in regions.iter().zip(counts) {
        let row = row.with_context(|| format!("featureCounts omitted {}.", region.id()))?;
        write!(table, "{}", region.id())?;
        for value in row {
            write!(table, "\t{value}")?;
        }
        table.push('\n');
    }
    crate::files::write_atomic(&project.join(ATAC_COUNTS), table.as_bytes())?;
    Ok(names)
}

fn files(project: &Path, samples: &[SheetSample], skip_tracks: bool) -> AtacOutputs {
    let mut out = AtacOutputs::default();
    let mut groups = BTreeMap::new();
    for sample in samples {
        let Some(row) = &sample.atac else { continue };
        let id = row.pipeline_sample();
        let group = row.assignment.group.as_str();
        groups.insert(row.pipeline_group.as_str(), group);
        let name = Some(sample.name.as_str());
        out.peaks.extend(kept(
            project,
            sample_peak(&id),
            "Narrow peaks",
            name,
            Some(group),
        ));
        out.tracks.extend(kept(
            project,
            format!("{PIPELINE_RESULTS}/bwa/merged_library/bigwig/{id}.mLb.clN.bigWig"),
            "Sample track",
            name,
            Some(group),
        ));
    }
    for (id, group) in groups {
        out.peaks.extend(kept(project, format!("{PIPELINE_RESULTS}/bwa/merged_replicate/macs3/narrow_peak/{id}.mRp.clN_peaks.narrowPeak"), "Group narrow peaks", None, Some(group)));
        if !skip_tracks {
            out.tracks.extend(kept(
                project,
                format!("{PIPELINE_RESULTS}/bwa/merged_replicate/bigwig/{id}.mRp.clN.bigWig"),
                "Group track",
                None,
                Some(group),
            ));
        }
    }
    out.ataqv_report = project
        .join(ATAC_ATAQV)
        .is_file()
        .then(|| ATAC_ATAQV.into());
    out.genome = fs::read_dir(project.join(PIPELINE_RESULTS).join("genome"))
        .ok()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .find_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            (name.ends_with(".fa") || name.ends_with(".fasta"))
                .then(|| {
                    kept(
                        project,
                        format!("{PIPELINE_RESULTS}/genome/{name}"),
                        "Genome copy",
                        None,
                        None,
                    )
                })
                .flatten()
        });
    out
}

pub(super) fn kept(
    project: &Path,
    path: String,
    label: &str,
    sample: Option<&str>,
    group: Option<&str>,
) -> Option<AtacKeptFile> {
    let meta = project.join(&path).symlink_metadata().ok()?;
    meta.is_file().then(|| AtacKeptFile {
        path,
        label: label.into(),
        sample: sample.map(str::to_owned),
        group: group.map(str::to_owned),
        bytes: meta.len(),
        control: None,
        scale: None,
    })
}

pub(super) fn alignments(project: &Path, work: &Work) -> Option<PipelineAlignments> {
    let mut found = Vec::new();
    let samples = work.active_samples();
    let mut add = |path: String, kind, name| {
        if let Some(file) = kept(project, path, "Alignment", name, None) {
            found.push(PipelineOutputFile {
                path: file.path,
                sample: file.sample,
                kind,
                bytes: file.bytes,
            });
        }
    };
    for sample in &samples {
        let Some(row) = &sample.atac else { continue };
        let base = format!(
            "{PIPELINE_RESULTS}/bwa/merged_library/{}.mLb.clN.sorted",
            row.pipeline_sample()
        );
        add(
            format!("{base}.bam"),
            PipelineOutputKind::Alignment,
            Some(&sample.name),
        );
        for index in ["bai", "bam.bai", "csi", "bam.csi"] {
            add(
                format!("{base}.{index}"),
                PipelineOutputKind::AlignmentIndex,
                Some(&sample.name),
            );
        }
    }
    let groups: HashSet<_> = samples
        .iter()
        .filter_map(|sample| sample.atac.as_ref().map(|row| &row.pipeline_group))
        .collect();
    for group in groups {
        let base = format!("{PIPELINE_RESULTS}/bwa/merged_replicate/{group}.mRp.clN.sorted");
        add(format!("{base}.bam"), PipelineOutputKind::Alignment, None);
        for index in ["bai", "bam.bai", "csi", "bam.csi"] {
            add(
                format!("{base}.{index}"),
                PipelineOutputKind::AlignmentIndex,
                None,
            );
        }
    }
    if found.is_empty() {
        return None;
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    Some(PipelineAlignments {
        folder: format!("{PIPELINE_RESULTS}/bwa"),
        bytes: found.iter().map(|file| file.bytes).sum(),
        files: found,
    })
}

/// Change the input table without rerunning peak calling or changing any of
/// the published peak, region or quality measurements.
pub(super) fn leave_out(project: &Path, sample: &str) -> Result<()> {
    let _record = guided::record_lock(project)?;
    let mut analysis = guided::read(project)?;
    let step = analysis
        .steps
        .iter_mut()
        .find(|step| step.id == GuidedStepId::FindPeaks)
        .context("Find the peaks is missing from this analysis.")?;
    if step.left_out.iter().any(|row| row.sample == sample) {
        return Ok(());
    }
    let pipeline = analysis
        .reads
        .as_mut()
        .and_then(|reads| reads.pipeline.as_mut())
        .filter(|pipeline| pipeline.counts.as_deref() == Some(ATAC_COUNTS))
        .context("There are no region counts to change.")?;
    let column = pipeline
        .samples
        .iter()
        .position(|name| name == sample)
        .context("Choose a sample from the region counts.")?
        + 1;
    ensure!(
        pipeline.samples.len() > 1,
        "Keep at least one sample in the region counts."
    );

    let path = project.join(ATAC_COUNTS);
    ensure!(
        path.symlink_metadata()?.is_file(),
        "The region counts have moved."
    );
    let mut lines = BufReader::new(fs::File::open(&path)?).lines();
    let header = lines.next().context("The region counts are empty.")??;
    let expected = format!("region_id\t{}", pipeline.samples.join("\t"));
    let width = pipeline.samples.len() + 1;
    pipeline.samples.remove(column - 1);
    let without = format!("region_id\t{}", pipeline.samples.join("\t"));
    let backup = if header == expected {
        let folder = tempfile::tempdir_in(project.join("results/peaks"))?;
        let replacement = folder.path().join("counts.tsv");
        let mut output = BufWriter::new(fs::File::create(&replacement)?);
        writeln!(output, "{without}")?;
        for line in lines {
            let line = line?;
            let mut fields: Vec<_> = line.split('\t').collect();
            ensure!(
                fields.len() == width,
                "A region counts row has the wrong number of columns."
            );
            fields.remove(column);
            writeln!(output, "{}", fields.join("\t"))?;
        }
        output.flush()?;
        output.get_ref().sync_all()?;
        fs::set_permissions(&replacement, fs::metadata(&path)?.permissions())?;
        let original = folder.path().join("original.tsv");
        fs::hard_link(&path, &original)?;
        fs::rename(&replacement, &path)?;
        Some((folder, original))
    } else {
        // If the daemon stopped after replacing the file, the same action
        // can finish updating the record on the next request.
        ensure!(header == without, "The region counts columns have changed.");
        for line in lines {
            ensure!(
                line?.split('\t').count() == width - 1,
                "A region counts row has the wrong number of columns."
            );
        }
        None
    };

    step.left_out.push(GuidedLeftOut {
        sample: sample.into(),
        reason: LEFT_OUT_AFTER_FINISH.into(),
    });
    let update = counts::set_input(project, &mut analysis, ATAC_COUNTS)
        .and_then(|()| guided::save_record(project, &analysis));
    if let Err(error) = update {
        if let Some((folder, original)) = backup
            && let Err(restore) = fs::rename(&original, &path)
        {
            let saved = folder.keep();
            return Err(error.context(format!(
                "Couldn't restore the original region counts: {restore}. They are in {}.",
                saved.display()
            )));
        }
        return Err(error);
    }
    Ok(())
}

/// Hands the finished run over: region counts, Read quality (its figures
/// drawn with `rscript`) and both steps' records.
pub(super) fn hand_over(
    project: &Path,
    work: &Work,
    bwa_index: Option<String>,
    rscript: Option<&Path>,
) -> Result<()> {
    super::plain_dir(&project.join("results/peaks"))?;
    let active = work.active_samples();
    let mut outputs = files(project, &active, work.skip_group_tracks);
    let base = project.join(PIPELINE_RESULTS).join(CONSENSUS);
    let counts_path = base.with_file_name("consensus_peaks.mLb.clN.featureCounts.tsv");
    let summary = counts_path.with_extension("tsv.summary");
    let sizes = if counts_path.is_file() {
        atac_quality::featurecounts_summary(&fs::read_to_string(&summary)?, &active)?
    } else {
        BTreeMap::new()
    };
    let quality = atac_quality::measure(project, work, &active, &sizes, rscript)?;
    let version = |tool: &str| {
        work.plan
            .tools
            .packages
            .iter()
            .find(|package| package.name == tool)
            .and_then(|package| package.version.clone())
            .unwrap_or_default()
    };
    let mut left_out: Vec<_> = work
        .leave_out
        .iter()
        .map(|(sample, reason)| GuidedLeftOut {
            sample: sample.clone(),
            reason: reason.clone(),
        })
        .collect();
    let mut counted = Vec::new();
    if counts_path.is_file() {
        let mut regions = regions(&base.with_extension("clN.bed"))?;
        ensure!(!regions.is_empty(), "nf-core's consensus BED is empty.");
        add_summits(project, &active, &mut regions)?;
        let mut bed = String::new();
        for region in &regions {
            let id = region.id();
            let (start, end) = region
                .summit
                .map_or((region.start, region.start), |(_, pos)| (pos, pos + 1));
            writeln!(
                bed,
                "{}\t{}\t{}\t{id}\t0\t.\t{start}\t{end}",
                region.chr, region.start, region.end
            )?;
        }
        counted = write_counts(project, &counts_path, &regions, &active)?;
        ensure!(
            counted.len() == sizes.len() && counted.iter().all(|sample| sizes.contains_key(sample)),
            "featureCounts' summary and consensus counts name different samples."
        );
        crate::files::write_atomic(&project.join(ATAC_REGIONS), bed.as_bytes())?;
        outputs.regions = Some(ATAC_REGIONS.into());
        outputs.region_count = regions.len();
    }
    for sample in &active {
        if counted.contains(&sample.name) {
            continue;
        }
        let trimmed = atac_quality::trimmed_lanes(project, sample);
        let number = quality
            .samples
            .iter()
            .find(|row| row.sample == sample.name)
            .and_then(|row| row.peaks);
        let failure = if trimmed.len() == sample.lanes.len()
            && trimmed
                .iter()
                .all(|(_, kept)| *kept < atac_quality::MIN_TRIMMED)
        {
            Some(atac::too_few_reads(&sample.name))
        } else if number == Some(0) {
            Some(atac::no_peaks(&sample.name))
        } else if !counted.is_empty() {
            Some(super::failure::step_failed(
                "SUBREAD_FEATURECOUNTS",
                Some(&sample.name),
                None,
            ))
        } else {
            None
        };
        if let Some(issue) = failure {
            events::event(project, "failure", "", &serde_json::to_string(&issue)?)?;
            left_out.push(GuidedLeftOut {
                sample: sample.name.clone(),
                reason: issue.message,
            });
        }
    }
    if counted.is_empty() {
        let with_peaks = quality
            .samples
            .iter()
            .filter(|row| row.peaks.is_some_and(|n| n > 0))
            .count();
        ensure!(
            with_peaks == 1,
            "nf-core didn't write consensus counts. Check the named samples and Show Log."
        );
    }
    let mut library_sizes = String::from("sample\tusable_fragments\n");
    for sample in &quality.samples {
        if (counted.is_empty() || counted.contains(&sample.sample))
            && let Some(fragments) = sample.usable_fragments
        {
            writeln!(library_sizes, "{}\t{fragments}", sample.sample)?;
        } else if counted.contains(&sample.sample) {
            anyhow::bail!(
                "The number of usable fragments is missing for {}.",
                sample.sample
            );
        }
    }
    crate::files::write_atomic(&project.join(ATAC_LIBRARY_SIZES), library_sizes.as_bytes())?;
    outputs.library_sizes = Some(ATAC_LIBRARY_SIZES.into());
    let review = work
        .plan
        .atac
        .as_ref()
        .context("The ATAC review is missing.")?;
    let macs_gsize = review
        .macs_gsize
        .context("The effective genome size is missing.")?;
    let counts = (!counted.is_empty()).then(|| ATAC_COUNTS.to_owned());
    let message = if counts.is_none() {
        "Peaks are ready for one sample. nf-core needs peaks from at least two samples to write consensus counts.".to_owned()
    } else {
        format!(
            "{} consensus regions counted across {} samples.",
            outputs.region_count,
            counted.len()
        )
    };
    update_record(project, |analysis| {
        if let Some(file) = &counts {
            counts::set_input(project, analysis, file)?;
        }
        let reads = analysis
            .reads
            .as_mut()
            .context("This analysis doesn't start from FASTQ.")?;
        reads.pipeline = Some(Box::new(GuidedPipeline {
            name: work.plan.pipeline.name.clone(),
            release: work.plan.pipeline.release.clone(),
            commit: work.plan.pipeline.commit.clone(),
            nextflow_version: version("Nextflow"),
            java_version: version("Java"),
            container: Some(work.container.clone()),
            reference: work.plan.reference.reference.clone(),
            gencode: false,
            star_index: None,
            star_built_here: false,
            counts: counts.clone(),
            samples: counted.clone(),
            atac: Some(GuidedAtacPipeline {
                bwa_index,
                bwa_version: review.bwa_index.version.clone(),
                bwa_built_here: work.star == StarUse::Build,
                reference_files: review.reference_files.clone(),
                macs_gsize,
                mito_name: review.mito_name.clone(),
                samples: active
                    .iter()
                    .filter_map(|sample| sample.atac.clone())
                    .collect(),
                group_tracks_skipped: work.skip_group_tracks,
                gene_profile_skipped: work
                    .plan
                    .files
                    .iter()
                    .any(|file| file.text.contains(super::files::NO_GENE_BODY_MATRIX)),
                outputs: outputs.clone(),
            }),
        }));
        if let Some(step) = analysis
            .steps
            .iter_mut()
            .find(|step| step.id == GuidedStepId::FindPeaks)
        {
            step.status = if left_out.is_empty() {
                GuidedStatus::Done
            } else {
                GuidedStatus::Warning
            };
            step.sentence = Some(message.clone());
            step.outputs = counts
                .iter()
                .cloned()
                .chain(outputs.regions.clone())
                .chain(outputs.library_sizes.clone())
                .collect();
            step.left_out = left_out;
            step.methods = Some(format!(
                "{} at {}, BWA {}, MACS3 narrow peaks, effective genome size {}.",
                work.plan.pipeline.name,
                work.plan.pipeline.commit,
                review.bwa_index.version,
                macs_gsize
            ));
        }
        if let Some(step) = analysis
            .steps
            .iter_mut()
            .find(|step| step.id == GuidedStepId::ReadQuality)
        {
            step.facts = serde_json::to_value(&quality)?;
            step.checks = quality.checks.clone();
            step.status = if step
                .checks
                .iter()
                .any(|check| check.outcome != sandhill_proto::GuidedOutcome::Pass)
            {
                GuidedStatus::Warning
            } else {
                GuidedStatus::Done
            };
            step.sentence = Some(quality.sentence.clone());
            step.figures.clear();
            step.outputs = std::iter::once(quality.table.clone())
                .chain(quality.multiqc_report.clone())
                .chain(quality.ataqv_report.clone())
                .collect();
            step.set_figures(quality.figures.clone());
        }
        Ok(())
    })?;
    if let Some(file) = &counts {
        events::event(project, "handed_over", file, "")?;
    }
    events::stage(project, PipelineStage::Done, &message)
}

/// Read quality after a run that stopped. Its figures aren't drawn: the
/// step isn't recorded, and the failure shouldn't wait for R.
pub(super) fn partial_quality(project: &Path, work: &Work) -> Result<()> {
    super::plain_dir(&project.join("results/peaks"))?;
    atac_quality::measure(
        project,
        work,
        &work.active_samples(),
        &BTreeMap::new(),
        None,
    )?;
    Ok(())
}
