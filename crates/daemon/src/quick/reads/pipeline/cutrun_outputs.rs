//! nf-core/cutandrun's hand-over (`docs/design/chip-cut-plan.md`, section
//! 10): the antibody's peaks merged across every sample, each with the
//! middle of SEACR's strongest stretch as its summit; Sandhill's count of
//! the fragments in them (Q983), in nf-core/chipseq's featureCounts image
//! with nf-core/chipseq's settings; the samples' usable fragments, and
//! their spike-in reads when one was named; the tracks with each IgG's
//! marked; and Read quality.
//!
//! nf-core/cutandrun stops at the merged peaks: it counts nothing in them
//! (read in its code at `4dbdddb2`). Sandhill counts the samples'
//! duplicate-marked alignments, the files SEACR's tracks were made from.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead, BufReader, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    ATAC_COUNTS, ATAC_LIBRARY_SIZES, ATAC_REGIONS, AtacOutputs, ChipSpikeIn, GuidedAtacPipeline,
    GuidedLeftOut, GuidedPipeline, GuidedStatus, GuidedStepId, PIPELINE_RESULTS,
    PipelineAlignments, PipelineContainerKind, PipelineOutputFile, PipelineOutputKind,
    PipelineStage,
};

use super::atac_outputs::{Region, kept, write_counts};
use super::cutrun::nf_id;
use super::run::Reported;
use super::{
    SheetSample, StarUse, Work, atac_quality, cutrun, cutrun_quality, events, plan, update_record,
};
use crate::quick::reads::counts;

/// The peaks nf-core merged across every sample (`consensus_peak_mode: all`),
/// named by the caller.
fn consensus(caller: sandhill_proto::CutCaller) -> String {
    format!(
        "results/pipeline/03_peak_calling/05_consensus_peaks/all_samples.{}.consensus.peak_counts.bed",
        caller.name()
    )
}
/// Sandhill's count: its regions, table, summary and log.
const COUNTS: &str = "results/peaks/fragment_counts";
/// The featureCounts image nf-core/chipseq's pin names, for Docker.
const SUBREAD_DOCKER: &str = "quay.io/biocontainers/subread:2.1.1--h577a1d6_0";

/// A library's alignment as SEACR's track was made from it: the samples'
/// duplicates marked and kept, the IgG's removed.
pub(super) fn bam(row: &sandhill_proto::AtacSample) -> String {
    let id = nf_id(row);
    if row.assignment.is_control() {
        format!("{PIPELINE_RESULTS}/02_alignment/bowtie2/target/dedup/{id}.target.dedup.sorted.bam")
    } else {
        format!(
            "{PIPELINE_RESULTS}/02_alignment/bowtie2/target/markdup/{id}.target.markdup.sorted.bam"
        )
    }
}

/// A library's track. Under CPM nf-core scales each IgG's by 0.5 (its
/// `igg_scale_factor`): the Signal draws it at its own size (Q1188).
pub(super) fn track(id: &str) -> String {
    format!("{PIPELINE_RESULTS}/03_peak_calling/03_bed_to_bigwig/{id}.bigWig")
}

/// The merged peaks, each with the middle of its strongest stretch as its
/// summit: SEACR's peaks have none (plan section 4). nf-core's file lists,
/// for each merged peak, its peaks' highest signals (column 7) and the
/// stretches where they are highest (column 8).
pub(super) fn consensus_regions(path: &Path) -> Result<Vec<Region>> {
    let mut regions = Vec::new();
    for line in BufReader::new(fs::File::open(path)?).lines() {
        let line = line?;
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        ensure!(
            fields.len() >= 3,
            "A merged peak in {} is short.",
            path.display()
        );
        let chr = fields[0];
        let start = fields[1].parse::<u64>()?;
        let end = fields[2].parse::<u64>()?;
        ensure!(
            end > start && !chr.is_empty(),
            "Invalid merged peak in {}.",
            path.display()
        );
        let mut summit = None;
        if let (Some(signals), Some(stretches)) = (fields.get(6), fields.get(7)) {
            for (signal, stretch) in signals.split(',').zip(stretches.split(',')) {
                let Ok(signal) = signal.trim().parse::<f64>() else {
                    continue;
                };
                let Some((_, span)) = stretch.trim().rsplit_once(':') else {
                    continue;
                };
                let Some((a, b)) = span.split_once('-') else {
                    continue;
                };
                let (Ok(a), Ok(b)) = (a.parse::<u64>(), b.parse::<u64>()) else {
                    continue;
                };
                let middle = (a + b) / 2;
                if (start..end).contains(&middle)
                    && summit.is_none_or(|(best, _): (f64, u64)| signal > best)
                {
                    summit = Some((signal, middle));
                }
            }
        }
        // MACS2's merged peaks carry each peak's score and no strongest
        // stretch (Q1229): the middle of the highest-scoring peak.
        if summit.is_none()
            && let (Some(starts), Some(ends), Some(scores)) =
                (fields.get(3), fields.get(4), fields.get(6))
        {
            for ((a, b), score) in starts
                .split(',')
                .zip(ends.split(','))
                .zip(scores.split(','))
            {
                let (Ok(a), Ok(b), Ok(score)) = (
                    a.trim().parse::<u64>(),
                    b.trim().parse::<u64>(),
                    score.trim().parse::<f64>(),
                ) else {
                    continue;
                };
                let middle = (a + b) / 2;
                if (start..end).contains(&middle)
                    && summit.is_none_or(|(best, _): (f64, u64)| score > best)
                {
                    summit = Some((score, middle));
                }
            }
        }
        let mut region = Region {
            chr: chr.into(),
            start,
            end,
            source_id: String::new(),
            summit,
        };
        region.source_id = region.id();
        regions.push(region);
    }
    regions.sort_by(|a, b| (&a.chr, a.start, a.end).cmp(&(&b.chr, b.start, b.end)));
    ensure!(
        regions
            .windows(2)
            .all(|pair| pair[0].chr != pair[1].chr || pair[0].end <= pair[1].start),
        "nf-core's merged peaks overlap."
    );
    Ok(regions)
}

/// featureCounts' own region format: one-based starts.
fn saf(regions: &[Region]) -> String {
    let mut text = String::from("GeneID\tChr\tStart\tEnd\tStrand\n");
    for region in regions {
        let _ = writeln!(
            text,
            "{}\t{}\t{}\t{}\t+",
            region.id(),
            region.chr,
            region.start + 1,
            region.end
        );
    }
    text
}

/// The featureCounts image in the images folder, fetched once by Sandhill:
/// Nextflow never pulls it for nf-core/cutandrun.
fn subread_image(work: &Work) -> Result<PathBuf> {
    let image = work
        .pipeline()
        .pin()
        .images
        .iter()
        .find(|image| {
            image
                .steps
                .iter()
                .any(|step| step == "SANDHILL_FEATURECOUNTS")
        })
        .context("The CUT&RUN pin names no featureCounts image.")?;
    let folder = work
        .images
        .as_ref()
        .context("The images folder is unavailable.")?;
    let at = folder.join(plan::image_file(&image.singularity));
    if fs::metadata(&at).is_ok_and(|meta| meta.len() == image.bytes) {
        return Ok(at);
    }
    fs::create_dir_all(folder)?;
    let part = folder.join(format!(".{}.part", plan::image_file(&image.singularity)));
    let response = crate::quick::download::agent()
        .get(&image.singularity)
        .call()
        .context("The featureCounts image couldn't be fetched.")?;
    let mut body = crate::quick::download::Body::open(response)?;
    let mut output = fs::File::create(&part)?;
    let mut buffer = vec![0; 512 * 1024];
    loop {
        let n = body.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        output.write_all(&buffer[..n])?;
    }
    body.complete("The featureCounts image ended early.")?;
    output.sync_all()?;
    ensure!(
        fs::metadata(&part)?.len() == image.bytes,
        "The featureCounts image isn't the pinned one."
    );
    fs::rename(&part, &at)?;
    Ok(at)
}

/// Sandhill's count of each sample's fragments in the merged peaks, with
/// nf-core/chipseq's settings (`-F SAF -O --fracOverlap 0.2`, and pairs as
/// fragments). Returns the table's path; its summary is beside it.
pub(super) fn count(
    project: &Path,
    work: &Work,
    regions: &[Region],
    samples: &[SheetSample],
) -> Result<PathBuf> {
    let folder = project.join(COUNTS);
    fs::create_dir_all(&folder)?;
    crate::files::write_atomic(&folder.join("regions.saf"), saf(regions).as_bytes())?;
    let results = project.join(PIPELINE_RESULTS);
    let bams: Vec<String> = samples
        .iter()
        .filter_map(|sample| sample.atac.as_ref())
        .map(|row| {
            let path = bam(row);
            let inside = path
                .strip_prefix(&format!("{PIPELINE_RESULTS}/"))
                .unwrap_or(&path);
            format!("/results/{inside}")
        })
        .collect();
    ensure!(!bams.is_empty(), "No sample's alignment to count.");
    let cores = work.plan.cores_to_use.clamp(1, 16).to_string();
    let mut args: Vec<String> = [
        "featureCounts",
        "-F",
        "SAF",
        "-O",
        "--fracOverlap",
        "0.2",
        "-p",
        "--countReadPairs",
        "-T",
        &cores,
        "-a",
        "/counts/regions.saf",
        "-o",
        "/counts/peak_counts.tsv",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    args.extend(bams);
    let results_bind = format!("{}:/results:ro", results.display());
    let counts_bind = format!("{}:/counts", folder.display());
    let mut command = Command::new(&work.container.path);
    command.current_dir("/");
    match work.container.kind {
        PipelineContainerKind::Apptainer | PipelineContainerKind::Singularity => {
            let image = subread_image(work)?;
            command.args([
                "exec",
                "--cleanenv",
                "--contain",
                "--no-home",
                "--bind",
                &results_bind,
                "--bind",
                &counts_bind,
            ]);
            command.arg(image);
        }
        PipelineContainerKind::Docker => {
            command.args([
                "run",
                "--rm",
                "--network=none",
                "--volume",
                &results_bind,
                "--volume",
                &counts_bind,
                SUBREAD_DOCKER,
            ]);
        }
        PipelineContainerKind::Podman => {
            anyhow::bail!("No container system can run featureCounts.")
        }
    }
    command.args(&args);
    let log = fs::File::create(folder.join("featureCounts.log"))?;
    command
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    let status = command.status().context("featureCounts couldn't start.")?;
    let table = folder.join("peak_counts.tsv");
    let tail = fs::read_to_string(folder.join("featureCounts.log"))
        .unwrap_or_default()
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default()
        .to_owned();
    ensure!(
        status.success() && table.is_file(),
        "featureCounts stopped{}",
        if tail.is_empty() {
            ".".to_owned()
        } else {
            format!(": {tail}")
        }
    );
    Ok(table)
}

/// Each sample's and each IgG's track and each sample's peaks; an IgG's
/// track takes the group of the samples it serves, drawn grey under it.
/// Scaled by each sample's own size, nf-core halves each IgG's track
/// (`igg_scale_factor: 0.5`); the Signal draws it at its own size (Q1188).
/// nf-core/cutandrun's copy of the genome: `00_genome` keeps only its
/// index and sizes, and the sequence is copied beside the IGV session, so
/// Motifs reads it there (seen on LNCaP's androgen receptor runs,
/// 2026-12-10).
pub(super) fn genome_copy(project: &Path) -> Option<sandhill_proto::AtacKeptFile> {
    ["04_reporting/igv", "00_genome"].iter().find_map(|dir| {
        fs::read_dir(project.join(PIPELINE_RESULTS).join(dir))
            .ok()?
            .filter_map(Result::ok)
            .find_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                (name.ends_with(".fa") || name.ends_with(".fasta"))
                    .then(|| {
                        kept(
                            project,
                            format!("{PIPELINE_RESULTS}/{dir}/{name}"),
                            "Genome copy",
                            None,
                            None,
                        )
                    })
                    .flatten()
            })
    })
}

fn files(
    project: &Path,
    samples: &[SheetSample],
    halved_igg: bool,
    caller: sandhill_proto::CutCaller,
) -> AtacOutputs {
    let mut out = AtacOutputs {
        genome: genome_copy(project),
        ..AtacOutputs::default()
    };
    for sample in samples {
        let Some(row) = &sample.atac else { continue };
        let id = nf_id(row);
        let name = Some(sample.name.as_str());
        let group = if row.assignment.is_control() {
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
                cutrun_quality::sample_peak(&id, caller),
                "Peaks",
                name,
                group.as_deref(),
            ));
        }
        if let Some(mut file) = kept(
            project,
            track(&id),
            if row.assignment.is_control() {
                "Control track"
            } else {
                "Sample track"
            },
            name,
            group.as_deref(),
        ) {
            file.control = row.assignment.control_kind;
            if halved_igg && row.assignment.is_control() {
                file.scale = Some(2);
            }
            out.tracks.push(file);
        }
    }
    out
}

/// The alignments the run keeps, listed for Delete the Alignments.
pub(crate) fn alignments(project: &Path, work: &Work) -> Option<PipelineAlignments> {
    let mut found = Vec::new();
    for sample in work.active_samples() {
        let Some(row) = &sample.atac else { continue };
        let base = bam(row);
        for (path, kind) in [
            (base.clone(), PipelineOutputKind::Alignment),
            (format!("{base}.bai"), PipelineOutputKind::AlignmentIndex),
        ] {
            if let Some(file) = kept(project, path, "Alignment", Some(&sample.name), None) {
                found.push(PipelineOutputFile {
                    path: file.path,
                    sample: file.sample,
                    kind,
                    bytes: file.bytes,
                });
            }
        }
    }
    if found.is_empty() {
        return None;
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    Some(PipelineAlignments {
        folder: format!("{PIPELINE_RESULTS}/02_alignment"),
        bytes: found.iter().map(|file| file.bytes).sum(),
        files: found,
    })
}

/// The merged peaks, Sandhill's count and Read quality, written into the
/// analysis's record.
pub(super) fn hand_over(project: &Path, work: &Work, index_folder: Option<String>) -> Result<()> {
    super::plain_dir(&project.join("results/peaks"))?;
    let active = work.active_samples();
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
    let review = work
        .plan
        .atac
        .as_ref()
        .context("The CUT&RUN review is missing.")?;
    let chip = review.chip.clone().unwrap_or_default();
    let spike = chip.spike_in == ChipSpikeIn::EColi;
    let caller = cutrun_quality::caller(work);
    let mut outputs = files(project, &active, !spike, caller);
    let consensus = project.join(consensus(caller));
    let mut sizes = BTreeMap::new();
    let mut counted = Vec::new();
    if consensus.is_file() {
        let mut regions = consensus_regions(&consensus)?;
        ensure!(!regions.is_empty(), "nf-core's merged peaks are empty.");
        events::event(project, "counting", "running", "")?;
        let table = match count(project, work, &regions, &samples) {
            Ok(table) => table,
            Err(error) => {
                events::event(project, "counting", "failed", "")?;
                let mut issue = cutrun::count_failed(&format!("{error:#}"));
                issue.step_log = Some(
                    project
                        .join(COUNTS)
                        .join("featureCounts.log")
                        .to_string_lossy()
                        .into_owned(),
                );
                issue.tool = Some("featureCounts".into());
                // Read quality still shows what nf-core measured.
                let _ = cutrun_quality::measure(project, work, &active, &BTreeMap::new());
                return Err(Reported(issue).into());
            }
        };
        sizes = atac_quality::featurecounts_summary(
            &fs::read_to_string(table.with_extension("tsv.summary"))?,
            &samples,
        )?;
        for region in &mut regions {
            region.source_id = region.id();
        }
        counted = write_counts(project, &table, &regions, &samples)?;
        ensure!(
            counted.len() == sizes.len() && counted.iter().all(|sample| sizes.contains_key(sample)),
            "featureCounts' summary and the peak counts name different samples."
        );
        let mut text = String::new();
        for region in &regions {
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
        crate::files::write_atomic(&project.join(ATAC_REGIONS), text.as_bytes())?;
        outputs.regions = Some(ATAC_REGIONS.into());
        outputs.region_count = regions.len();
        events::event(project, "counting", "done", "")?;
    }
    let quality = cutrun_quality::measure(project, work, &active, &sizes)?;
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
    for sample in &samples {
        if counted.contains(&sample.name) {
            continue;
        }
        let row = quality.samples.iter().find(|row| row.sample == sample.name);
        let failure = if row.and_then(|row| row.usable_fragments) == Some(0) {
            Some(cutrun::no_fragments(&sample.name))
        } else if row.and_then(|row| row.peaks) == Some(0) {
            let control = sample
                .atac
                .as_ref()
                .and_then(|row| row.assignment.control.as_deref());
            Some(super::chip::no_peaks(&sample.name, control))
        } else if !counted.is_empty() {
            Some(super::failure::step_failed(
                "featureCounts",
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
            "nf-core didn't merge the peaks. Check the named samples and Show Log."
        );
    }
    let mut library_sizes = String::from("sample\tusable_fragments");
    if spike {
        library_sizes.push_str("\tspike_in_reads");
    }
    library_sizes.push('\n');
    for row in quality.samples.iter().filter(|row| row.control.is_none()) {
        if !(counted.is_empty() || counted.contains(&row.sample)) {
            continue;
        }
        let usable = row.usable_fragments.with_context(|| {
            format!(
                "The number of usable fragments is missing for {}.",
                row.sample
            )
        })?;
        write!(library_sizes, "{}\t{usable}", row.sample)?;
        if spike {
            write!(
                library_sizes,
                "\t{}",
                row.spike_in_reads
                    .map_or_else(|| "NA".into(), |n| n.to_string())
            )?;
        }
        library_sizes.push('\n');
    }
    crate::files::write_atomic(&project.join(ATAC_LIBRARY_SIZES), library_sizes.as_bytes())?;
    outputs.library_sizes = Some(ATAC_LIBRARY_SIZES.into());
    let counts = (!counted.is_empty()).then(|| ATAC_COUNTS.to_owned());
    let antibody = chip.antibody.clone();
    let message = if counts.is_none() {
        "Peaks are ready for one sample. nf-core merges the peaks only when two or more samples have them.".to_owned()
    } else {
        format!(
            "{} merged {antibody} peaks; Sandhill counted the fragments in them in {} samples.",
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
    let caller = cutrun_quality::caller(work);
    let against = if controls.is_empty() {
        "SEACR 1.3 stringent peaks, without a control, keeping each sample's strongest 5% of regions".to_owned()
    } else if caller == sandhill_proto::CutCaller::Macs2 {
        format!(
            "MACS2 2.2.7.1 {} peaks against each sample's Input DNA ({}), q below 0.01",
            if chip.target.narrow() {
                "narrow"
            } else {
                "broad"
            },
            controls.join("; ")
        )
    } else {
        format!(
            "SEACR 1.3 stringent peaks against each sample's IgG ({}), compared with half its signal (nf-core's igg_scale_factor 0.5)",
            controls.join("; ")
        )
    };
    let scaling = if spike {
        "each library scaled by its read pairs aligned to the E. coli K-12 MG1655 genome (NCBI RefSeq GCF_000005845.2), 10,000 divided by them"
    } else {
        "each library scaled by its own size (CPM)"
    };
    let methods = format!(
        "{} at {}, Bowtie2 {}, the CUT&RUN suspect list (Nordin and others 2023), the peaks of {antibody}: {against}, {scaling}. The peaks were merged across every sample, and Sandhill counted each sample's fragments in them with featureCounts (subread 2.1.1; -F SAF -O --fracOverlap 0.2 -p --countReadPairs).",
        work.plan.pipeline.name, work.plan.pipeline.commit, review.bwa_index.version,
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
                bwa_index: index_folder,
                bwa_version: review.bwa_index.version.clone(),
                bwa_built_here: work.star == StarUse::Build,
                reference_files: review.reference_files.clone(),
                macs_gsize: 0,
                mito_name: review.mito_name.clone(),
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
    cutrun_quality::measure(project, work, &work.active_samples(), &BTreeMap::new())?;
    Ok(())
}

/// A failed run's samples with nothing left after aligning and filtering:
/// SEACR stopped the run on them (nf-core/cutandrun's issue 303).
pub(super) fn empty_samples(project: &Path, work: &Work) -> Vec<String> {
    work.active_samples()
        .iter()
        .filter(|sample| {
            sample.atac.as_ref().is_some_and(|row| {
                let id = nf_id(row);
                let flagstat = project
                    .join(PIPELINE_RESULTS)
                    .join(format!("02_alignment/bowtie2/target/markdup/{id}.flagstat"));
                fs::read_to_string(flagstat).ok().and_then(|text| {
                    text.lines()
                        .find(|line| line.contains(" in total"))
                        .and_then(|line| line.split_whitespace().next()?.parse::<u64>().ok())
                }) == Some(0)
            })
        })
        .map(|sample| sample.name.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The genome's sequence beside the IGV session, where nf-core/cutandrun
    /// copies it; `00_genome`'s index alone isn't a copy.
    #[test]
    fn the_genome_copy_is_found_beside_the_igv_session() {
        let folder = crate::quick::test_common::tempdir().unwrap();
        let results = folder.path().join(PIPELINE_RESULTS);
        fs::create_dir_all(results.join("00_genome")).unwrap();
        fs::write(
            results.join("00_genome/genome.fa.fai"),
            "chr1\t10\t6\t10\t11\n",
        )
        .unwrap();
        assert!(genome_copy(folder.path()).is_none());
        fs::create_dir_all(results.join("04_reporting/igv")).unwrap();
        fs::write(
            results.join("04_reporting/igv/genome.fa"),
            ">chr1\nACGTACGTAC\n",
        )
        .unwrap();
        assert_eq!(
            genome_copy(folder.path()).map(|file| file.path),
            Some(format!("{PIPELINE_RESULTS}/04_reporting/igv/genome.fa"))
        );
    }

    /// MACS2's merged peaks (Q1229): starts, ends, names, scores, strands
    /// and files, no strongest stretch; the middle of the best-scoring peak.
    #[test]
    fn a_macs2_merged_peak_takes_the_middle_of_its_best_scoring_peak() {
        let folder = crate::quick::test_common::tempdir().unwrap();
        let path = folder.path().join("consensus.bed");
        fs::write(
            &path,
            "chr1\t1000\t2000\t1000,1500\t1400,2000\tR1_peak_1,R2_peak_7\t52,118\t.,.\tR1.macs2.peaks.cut.bed,R2.macs2.peaks.cut.bed\t2\n\
             chr1\t5000\t5600\t5000\t5600\tR1_peak_2\t30\t.\tR1.macs2.peaks.cut.bed\t1\n",
        )
        .unwrap();
        let regions = consensus_regions(&path).unwrap();
        assert_eq!(regions[0].summit, Some((118.0, 1750)));
        assert_eq!(regions[1].summit, Some((30.0, 5300)));
    }

    proptest::proptest! {
        /// Whatever the peaks and their scores, a merged peak's centre is
        /// one of its peaks' middles, inside the merged peak.
        #[test]
        fn a_macs2_merged_peaks_centre_lies_inside_it(
            start in 0u64..1_000_000,
            peaks in proptest::collection::vec((0u64..5_000, 1u64..2_000, 0u32..1_000), 1..6),
        ) {
            let end = start + peaks.iter().map(|(a, w, _)| a + w).max().unwrap() + 1;
            let starts: Vec<String> = peaks.iter().map(|(a, _, _)| (start + a).to_string()).collect();
            let ends: Vec<String> = peaks.iter().map(|(a, w, _)| (start + a + w).to_string()).collect();
            let scores: Vec<String> = peaks.iter().map(|(_, _, s)| s.to_string()).collect();
            // Nothing runs here whose processes would have to be ended.
            let folder = tempfile::tempdir().unwrap();
            let path = folder.path().join("consensus.bed");
            fs::write(
                &path,
                format!(
                    "chr1\t{start}\t{end}\t{}\t{}\tpeaks\t{}\t.\tfiles\t{}\n",
                    starts.join(","), ends.join(","), scores.join(","), peaks.len()
                ),
            )
            .unwrap();
            let regions = consensus_regions(&path).unwrap();
            let (_, middle) = regions[0].summit.unwrap();
            proptest::prop_assert!((start..end).contains(&middle));
            proptest::prop_assert!(peaks.iter().any(|(a, w, _)| (start + a + start + a + w) / 2 == middle));
        }
    }

    #[test]
    fn a_merged_peak_takes_the_middle_of_its_strongest_stretch() {
        let folder = crate::quick::test_common::tempdir().unwrap();
        let path = folder.path().join("consensus.bed");
        fs::write(
            &path,
            "chr1\t1000\t2000\t1000,1500\t1400,2000\t50,90\t4,9\tchr1:1100-1200,chr1:1600-1700\tK562_R1.seacr.peaks.stringent.bed,K562_R2.seacr.peaks.stringent.bed\t2\n\
             chr1\t5000\t5600\t5000\t5600\t30\t3\tchr1:5200-5300\tK562_R1.seacr.peaks.stringent.bed\t1\n",
        )
        .unwrap();
        let regions = consensus_regions(&path).unwrap();
        assert_eq!(regions.len(), 2);
        assert_eq!(regions[0].summit, Some((9.0, 1650)));
        assert_eq!(regions[1].summit, Some((3.0, 5250)));
        assert_eq!(regions[0].source_id, "chr1:1001-2000");
        assert_eq!(
            saf(&regions),
            "GeneID\tChr\tStart\tEnd\tStrand\nchr1:1001-2000\tchr1\t1001\t2000\t+\nchr1:5001-5600\tchr1\t5001\t5600\t+\n"
        );
    }
}
