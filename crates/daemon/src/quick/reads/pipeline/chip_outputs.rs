//! nf-core/chipseq's hand-over (`docs/design/chip-cut-plan.md`, section 10):
//! the antibody's merged peaks with their summits, their counts for the
//! samples only, the samples' usable reads, the tracks with each control's
//! marked, and Read quality.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    ATAC_COUNTS, ATAC_LIBRARY_SIZES, ATAC_REGIONS, AtacOutputs, GuidedAtacPipeline, GuidedLeftOut,
    GuidedPipeline, GuidedStatus, GuidedStepId, PIPELINE_RESULTS, PipelineStage,
};

use super::atac_outputs::{add_summits_from, kept, regions, write_counts};
use super::{
    SheetSample, StarUse, Work, atac, atac_quality, chip, chip_quality, events, update_record,
};
use crate::quick::reads::counts;

fn narrow(work: &Work) -> bool {
    work.plan
        .atac
        .as_ref()
        .and_then(|review| review.chip.as_ref())
        .is_none_or(|chip| chip.target.narrow())
}

/// The antibody's consensus folder and its files' stem, under the results:
/// nf-core/chipseq names both after the antibody.
fn consensus(work: &Work, active: &[SheetSample]) -> Option<String> {
    let antibody = active
        .iter()
        .filter_map(|sample| sample.atac.as_ref())
        .find_map(|row| row.assignment.antibody.clone())?;
    let kind = if narrow(work) {
        "narrow_peak"
    } else {
        "broad_peak"
    };
    Some(format!(
        "{PIPELINE_RESULTS}/bwa/merged_library/macs3/{kind}/consensus/{antibody}/{antibody}.consensus_peaks"
    ))
}

/// Each sample's and control's track and each sample's peaks; a control's
/// track takes the group of the samples it serves, drawn grey under it.
fn files(project: &Path, samples: &[SheetSample], narrow: bool) -> AtacOutputs {
    let mut out = AtacOutputs::default();
    for sample in samples {
        let Some(row) = &sample.atac else { continue };
        let id = row.pipeline_sample();
        let name = Some(sample.name.as_str());
        let group = if row.assignment.is_control() {
            // The served samples' group; one shared by several groups
            // is drawn under the last.
            samples
                .iter()
                .filter_map(|other| other.atac.as_ref())
                .filter(|other| other.assignment.control.as_deref() == Some(sample.name.as_str()))
                .map(|other| other.assignment.group.clone())
                .next_back()
        } else {
            Some(row.assignment.group.clone())
        };
        if !row.assignment.is_control() {
            out.peaks.extend(kept(
                project,
                chip_quality::sample_peak(&id, narrow),
                if narrow {
                    "Narrow peaks"
                } else {
                    "Broad peaks"
                },
                name,
                group.as_deref(),
            ));
        }
        if let Some(mut track) = kept(
            project,
            format!("{PIPELINE_RESULTS}/bwa/merged_library/bigwig/{id}.mLb.clN.bigWig"),
            if row.assignment.is_control() {
                "Control track"
            } else {
                "Sample track"
            },
            name,
            group.as_deref(),
        ) {
            track.control = row.assignment.control_kind;
            out.tracks.push(track);
        }
    }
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

/// The merged peaks, their counts and Read quality, written into the
/// analysis's record.
pub(super) fn hand_over(project: &Path, work: &Work, bwa_index: Option<String>) -> Result<()> {
    super::plain_dir(&project.join("results/peaks"))?;
    let active = work.active_samples();
    let narrow = narrow(work);
    let samples: Vec<SheetSample> = active
        .iter()
        .filter(|sample| {
            sample
                .atac
                .as_ref()
                .is_some_and(|row| !row.assignment.is_control())
        })
        .cloned()
        .collect();
    let mut outputs = files(project, &active, narrow);
    let stem = consensus(work, &active);
    let bed = stem
        .as_ref()
        .map(|stem| project.join(format!("{stem}.bed")));
    let counts_path = stem
        .as_ref()
        .map(|stem| project.join(format!("{stem}.featureCounts.tsv")));
    let counted_run = counts_path.as_ref().is_some_and(|path| path.is_file());
    let sizes = match &counts_path {
        Some(path) if counted_run => atac_quality::featurecounts_summary(
            &fs::read_to_string(path.with_extension("tsv.summary"))?,
            &samples,
        )?,
        _ => BTreeMap::new(),
    };
    let quality = chip_quality::measure(project, work, &active, &sizes)?;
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
    if let (Some(bed_path), Some(counts_path)) = (&bed, &counts_path)
        && counted_run
    {
        let mut regions = regions(bed_path)?;
        ensure!(!regions.is_empty(), "nf-core's merged peaks are empty.");
        if narrow {
            add_summits_from(project, &samples, &mut regions, |id| {
                chip_quality::sample_peak(id, true)
            })?;
        }
        let mut text = String::new();
        for region in &regions {
            // Wide peaks have no summit: the middle of the region (plan
            // section 10).
            let (start, end) = region.summit.map_or_else(
                || {
                    let middle = region.start + (region.end - region.start) / 2;
                    (middle, middle + 1)
                },
                |(_, pos)| (pos, pos + 1),
            );
            writeln!(
                text,
                "{}\t{}\t{}\t{}\t0\t.\t{start}\t{end}",
                region.chr,
                region.start,
                region.end,
                region.id()
            )?;
        }
        counted = write_counts(project, counts_path, &regions, &samples)?;
        ensure!(
            counted.len() == sizes.len() && counted.iter().all(|sample| sizes.contains_key(sample)),
            "featureCounts' summary and the peak counts name different samples."
        );
        crate::files::write_atomic(&project.join(ATAC_REGIONS), text.as_bytes())?;
        outputs.regions = Some(ATAC_REGIONS.into());
        outputs.region_count = regions.len();
    }
    for sample in &samples {
        if counted.contains(&sample.name) {
            continue;
        }
        let row = quality.samples.iter().find(|row| row.sample == sample.name);
        let trimmed = atac_quality::trimmed_lanes(project, sample);
        let failure = if trimmed.len() == sample.lanes.len()
            && trimmed
                .iter()
                .all(|(_, kept)| *kept < atac_quality::MIN_TRIMMED)
        {
            Some(atac::too_few_reads(&sample.name))
        } else if row.and_then(|row| row.peaks) == Some(0) {
            let control = sample
                .atac
                .as_ref()
                .and_then(|row| row.assignment.control.as_deref());
            Some(chip::no_peaks(&sample.name, control))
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
            .filter(|row| row.control.is_none() && row.peaks.is_some_and(|n| n > 0))
            .count();
        ensure!(
            with_peaks == 1,
            "nf-core didn't merge and count the peaks. Check the named samples and Show Log."
        );
    }
    let mut library_sizes = String::from("sample\tusable_fragments\n");
    for row in quality.samples.iter().filter(|row| row.control.is_none()) {
        if (counted.is_empty() || counted.contains(&row.sample))
            && let Some(usable) = row.usable_fragments
        {
            writeln!(library_sizes, "{}\t{usable}", row.sample)?;
        } else if counted.contains(&row.sample) {
            anyhow::bail!("The number of usable reads is missing for {}.", row.sample);
        }
    }
    crate::files::write_atomic(&project.join(ATAC_LIBRARY_SIZES), library_sizes.as_bytes())?;
    outputs.library_sizes = Some(ATAC_LIBRARY_SIZES.into());
    let review = work
        .plan
        .atac
        .as_ref()
        .context("The ChIP-seq review is missing.")?;
    let macs_gsize = review
        .macs_gsize
        .context("The effective genome size is missing.")?;
    let counts = (!counted.is_empty()).then(|| ATAC_COUNTS.to_owned());
    let antibody = review
        .chip
        .as_ref()
        .map_or_else(String::new, |chip| chip.antibody.clone());
    let message = if counts.is_none() {
        "Peaks are ready for one sample. nf-core needs peaks from two or more samples to merge and count them.".to_owned()
    } else {
        format!(
            "{} merged {antibody} peaks counted across {} samples.",
            outputs.region_count,
            counted.len()
        )
    };
    let controls: Vec<String> = samples
        .iter()
        .filter_map(|sample| {
            let row = sample.atac.as_ref()?;
            Some(format!(
                "{} against {}",
                sample.name,
                row.assignment.control.as_deref()?
            ))
        })
        .collect();
    let peaks_kind = if narrow {
        "narrow"
    } else if review.replicated_peaks() {
        "broad (a p-value cut-off of 0.01, as ENCODE's; the merged peaks those two replicates of a group share)"
    } else {
        "broad (a p-value cut-off of 0.01, as ENCODE's)"
    };
    let methods = format!(
        "{} at {}, BWA {}, MACS3 {peaks_kind} peaks of {antibody} against each sample's input DNA ({}), effective genome size {}.",
        work.plan.pipeline.name,
        work.plan.pipeline.commit,
        review.bwa_index.version,
        controls.join("; "),
        macs_gsize
    );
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
                mito_name: None,
                samples: active
                    .iter()
                    .filter_map(|sample| sample.atac.clone())
                    .collect(),
                group_tracks_skipped: false,
                gene_profile_skipped: false,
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
            step.methods = Some(methods.clone());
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
                .collect();
        }
        Ok(())
    })?;
    if let Some(file) = &counts {
        events::event(project, "handed_over", file, "")?;
    }
    events::stage(project, PipelineStage::Done, &message)
}

/// Read quality after a run that stopped.
pub(super) fn partial_quality(project: &Path, work: &Work) -> Result<()> {
    super::plain_dir(&project.join("results/peaks"))?;
    chip_quality::measure(project, work, &work.active_samples(), &BTreeMap::new())?;
    Ok(())
}
