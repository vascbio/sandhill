//! The review before anything installs or downloads: the server's lines,
//! the container system or what's missing, sandhill-nextflow, the pinned
//! pipeline and its images, the reference and the STAR index, each disk
//! with its purposes, the time, and the four files.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use sandhill_proto::{
    GuidedAnalysis, GuidedKind, PipelineContainerKind, PipelineContainers, PipelineImage,
    PipelineOptions, PipelinePlan, PipelineProblem, PipelineProblemKind as Problem,
    PipelineReference, PipelineRelease, PipelineStarIndexState, ReadsToolsState,
};

use super::nf_core::{self, Pipeline};
use super::{StarUse, atac, chip, files, index, outputs, sheet_samples};
use crate::quick::reads::plan::{Disks, disk_problem, size};
use crate::quick::reads::reference::{self, pipeline as sources};
use crate::quick::reads::tools::{NEXTFLOW, Spec};

pub(crate) const MIN_CORES: u32 = 16;
pub(crate) const MIN_MEMORY: u64 = 64_000_000_000;
/// The memory left for the system and the daemon.
pub(crate) const SPARE_MEMORY: u64 = 8_000_000_000;
/// About 500 GB for 12 samples of 30 million pairs (an estimate).
pub(crate) const TYPICAL_FREE: u64 = 500_000_000_000;

/// The server's numbers, from the background program; tests pass their own.
#[derive(Debug, Clone)]
pub(crate) struct Device {
    pub cores: u32,
    pub memory: Option<u64>,
    /// Intel or AMD Linux.
    pub linux: bool,
    /// sandhill-nextflow's folder in Sandhill's folder.
    pub environment: PathBuf,
}

impl Device {
    pub(crate) fn here() -> Result<Self> {
        Ok(Self {
            cores: crate::system::cores(),
            memory: crate::system::memory().map(|memory| memory.total),
            linux: cfg!(all(target_os = "linux", target_arch = "x86_64")),
            environment: NEXTFLOW.environment()?,
        })
    }
}

/// The processors a run uses unless Change… says otherwise: all but two.
/// The rule stopped at 16 until 2026-12-12; on the lab server's 32 that
/// left room for one 12-processor alignment at a time (Juanjose, Q1262,
/// `docs/design/performance-plan.md`, phase 2). Memory is still its own
/// limit.
pub(crate) fn default_cores(cores: u32) -> u32 {
    cores.saturating_sub(2).max(1)
}

/// Nextflow's home: pipelines and plugins inside Sandhill's folder, never
/// in `~/.nextflow`.
pub(crate) fn nextflow_home(environment: &Path) -> PathBuf {
    environment.join("nextflow-home")
}

/// Nextflow's name for a cached Apptainer or Singularity image.
pub(crate) fn image_file(uri: &str) -> String {
    let rest = uri.split_once("://").map_or(uri, |(_, rest)| rest);
    format!("{}.img", rest.replace([':', '/'], "-"))
}

pub(crate) fn images_folder(record: &Path) -> Result<PathBuf> {
    Ok(reference::root(record)?.join("images"))
}

pub(super) fn release(
    pipeline: &Pipeline,
    container: PipelineContainerKind,
    images: Option<&Path>,
    nextflow_home: &Path,
) -> PipelineRelease {
    let pin = pipeline.pin();
    let images_list: Vec<PipelineImage> = pin
        .images
        .iter()
        .map(|image| PipelineImage {
            steps: image.steps.clone(),
            tools: image.tools.clone(),
            bytes: image.bytes,
            ready: images.is_some_and(|folder| {
                let uri = image.uri(container);
                std::fs::metadata(folder.join(image_file(uri))).is_ok_and(|meta| {
                    if uri == image.singularity {
                        meta.len() == image.bytes
                    } else {
                        meta.is_file() && meta.len() > 0
                    }
                })
            }),
        })
        .collect();
    let image_bytes = images_list.iter().map(|image| image.bytes).sum();
    // Converting a Docker image left its layers in Apptainer's cache:
    // 15.2 GB for images of about 9.7 GB (measured, chip-cut plan phase 0).
    let scratch_bytes = if images.is_some() {
        pin.images
            .iter()
            .zip(&images_list)
            .filter(|(image, listed)| {
                !listed.ready && image.uri(container).starts_with("docker://")
            })
            .map(|(image, _)| image.bytes)
            .sum::<u64>()
            .saturating_mul(8)
            / 5
    } else {
        0
    };
    let image_download_bytes = if images.is_some() {
        images_list
            .iter()
            .filter(|image| !image.ready)
            .map(|image| image.bytes)
            .sum()
    } else {
        0
    };
    PipelineRelease {
        name: pin.name.clone(),
        release: pin.release.clone(),
        commit: pin.commit.clone(),
        nextflow_minimum: pin.nextflow_minimum.clone(),
        plugins: pin.plugins.clone(),
        star_version: pin.star_version.clone(),
        salmon_version: pin.salmon_version.clone(),
        settings: pipeline.review_settings.into(),
        images: images_list,
        image_bytes,
        image_download_bytes,
        images_folder: images.map(|folder| folder.to_string_lossy().into_owned()),
        scratch_bytes,
        fetched: nextflow_home
            .join("assets")
            .join(pin.repository())
            .join(".git")
            .is_dir(),
    }
}

/// The release folder the run uses: the quick count's when it ran, else
/// the reference folder chosen for this device.
pub(super) fn sources_for(analysis: &GuidedAnalysis, record: &Path) -> Result<sources::Sources> {
    let reads = analysis
        .reads
        .as_ref()
        .context("This analysis doesn't start from FASTQ.")?;
    match &reads.reference {
        Some(used) => sources::sources_for(used),
        None => sources::sources(&reference::root(record)?, &reads.selection),
    }
}

/// The genome and GTF the approved review names, as the run finds them
/// now. The run and the files sent from This Mac use the same check, so
/// the server accepts exactly what Continue will use.
pub(in crate::quick::reads) fn reviewed_sources(
    analysis: &GuidedAnalysis,
    record: &Path,
    reviewed: &PipelineReference,
) -> Result<sources::Sources> {
    let found = sources_for(analysis, record)?;
    let same = |at: usize, file: &sandhill_proto::ReadsReferenceFile| {
        reviewed
            .files
            .get(at)
            .is_some_and(|f| f.name == file.name && f.md5 == file.md5)
    };
    anyhow::ensure!(
        found.release.to_string_lossy() == reviewed.folder
            && same(0, &found.genome)
            && same(1, &found.annotation),
        "The reference has changed since the review. Review the full pipeline again."
    );
    Ok(found)
}

/// A run's compressed reads, single-end and paired-end apart: paired-end
/// reads cost ChIP-seq about twice as much a GB (Q1169).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ReadBytes {
    pub single: u64,
    pub paired: u64,
}

impl ReadBytes {
    pub(crate) fn total(self) -> u64 {
        self.single.saturating_add(self.paired)
    }
}

/// Bulk RNA-seq's estimate, on all the reads.
pub(super) fn rnaseq_estimate(bytes: ReadBytes, cores: u32, building: bool) -> u64 {
    estimate(bytes.total(), cores, building)
}

/// About 18 hours for 60 GB of compressed reads on 14 cores, plus the STAR
/// index once (estimates until a real run measures them).
pub(super) fn estimate(input_bytes: u64, cores: u32, building: bool) -> u64 {
    let reads = input_bytes
        .saturating_mul(1080)
        .div_ceil(1_000_000_000)
        .saturating_mul(14)
        .div_ceil(u64::from(cores.max(1)));
    reads.max(3600) + if building { index::BUILD_SECONDS } else { 0 }
}

pub(crate) fn prepare(
    project: &Path,
    analysis: &GuidedAnalysis,
    record: &Path,
    options: PipelineOptions,
    device: &Device,
    found: PipelineContainers,
) -> Result<PipelinePlan> {
    let Some(pipeline) = nf_core::for_analysis(analysis) else {
        anyhow::bail!(match analysis.kind {
            GuidedKind::Immunofluorescence => "Immunofluorescence analyses use image readers.",
            _ => "The full pipeline counts bulk RNA-seq reads. Single-cell reads use simpleaf.",
        })
    };
    let server = &pipeline.server;
    let (minimum_cores, minimum_memory_bytes, typical_free_bytes) = (
        server.minimum_cores,
        server.minimum_memory_bytes,
        server.typical_free_bytes,
    );
    anyhow::ensure!(
        options
            .pipeline
            .is_none_or(|requested| requested == pipeline.name),
        "Choose the pipeline for this analysis."
    );
    let peaks = pipeline.hand_over == nf_core::HandOver::Peaks;
    let mut problems = Vec::new();
    let mut problem = |kind, text: String| problems.push(PipelineProblem { kind, text });
    let samples = sheet_samples(project, analysis, &Default::default())?;
    let sample_problems = (pipeline.sheet_problems)(&samples);
    let read_length = if peaks && sample_problems.is_empty() {
        match atac::read_length(&samples) {
            Ok(length) => Some(length),
            Err(error) => {
                problem(Problem::Samples, format!("{error:#}"));
                None
            }
        }
    } else {
        None
    };
    for text in sample_problems {
        problem(Problem::Samples, text);
    }
    if !device.linux {
        problem(Problem::System, pipeline.needs_linux.into());
    }
    if server.firm_minimum && device.cores < minimum_cores {
        problem(
            Problem::Cores,
            format!(
                "This server has {} cores. The full pipeline needs {minimum_cores}.",
                device.cores
            ),
        );
    }
    if server.firm_minimum {
        match device.memory {
            Some(memory) if memory >= minimum_memory_bytes => {}
            memory => problem(
                Problem::Memory,
                format!(
                    "{} The full pipeline needs {}: STAR keeps the genome index in memory.",
                    memory.map_or_else(
                        || "Sandhill couldn't read this server's memory.".to_owned(),
                        |bytes| format!("This server has {} of memory.", size(bytes))
                    ),
                    size(minimum_memory_bytes)
                ),
            ),
        }
    } else if device.memory.is_none_or(|memory| memory <= SPARE_MEMORY) {
        problem(
            Problem::Memory,
            "Sandhill needs the server's memory total and leaves 8 GB for the system.".into(),
        );
    }
    let cores_to_use = options.cores.unwrap_or_else(|| default_cores(device.cores));
    if !(2..=device.cores.max(2)).contains(&cores_to_use) {
        problem(
            Problem::Cores,
            format!("Choose between 2 and {} cores.", device.cores),
        );
    }
    let memory_to_use_bytes = device
        .memory
        .map_or(0, |memory| memory.saturating_sub(SPARE_MEMORY));
    if let Some(text) = &found.problem {
        problem(Problem::Containers, text.clone());
    }
    let container = found
        .chosen
        .as_ref()
        .map_or(PipelineContainerKind::Apptainer, |system| system.kind);
    let environment = device.environment.clone();
    let tools = NEXTFLOW.plan(&environment);
    if device.linux && tools.state != ReadsToolsState::Ready && !NEXTFLOW.can_install(&environment)
    {
        problem(
            Problem::Tools,
            "A different environment is using the sandhill-nextflow folder.".into(),
        );
    }
    let nextflow_home = nextflow_home(&environment);
    let images = match container {
        PipelineContainerKind::Apptainer | PipelineContainerKind::Singularity => {
            Some(images_folder(record)?)
        }
        _ => None,
    };
    let release = release(pipeline, container, images.as_deref(), &nextflow_home);
    let sources = match sources_for(analysis, record) {
        Ok(sources) => Some(sources),
        Err(error) => {
            problem(Problem::Reference, format!("{error:#}"));
            None
        }
    };
    let work_folder = outputs::work_folder_for(project, record)?;
    if files::sheet_for_params(project, &nextflow_home)
        .to_string_lossy()
        .contains(char::is_whitespace)
    {
        problem(
            Problem::Other,
            format!(
                "nf-core refuses a sheet path with spaces, and Sandhill's folder {} has one.",
                nextflow_home.display()
            ),
        );
    }
    let input_bytes: u64 = samples.iter().map(|sample| sample.bytes).sum();
    let read_bytes = ReadBytes {
        single: samples.iter().filter(|s| !s.paired).map(|s| s.bytes).sum(),
        paired: samples.iter().filter(|s| s.paired).map(|s| s.bytes).sum(),
    };
    let mut atac_review = peaks.then(|| match analysis.chip() {
        Some(chip) if pipeline.name == sandhill_proto::PipelineName::Chipseq => {
            chip::review(sources.as_ref(), &samples, read_length, chip.clone())
        }
        Some(chip) if pipeline.name == sandhill_proto::PipelineName::Cutandrun => {
            super::cutrun::review(sources.as_ref(), &samples, read_length, chip.clone())
        }
        _ => atac::review(sources.as_ref(), &samples, read_length),
    });
    if let Some(review) = &mut atac_review
        && (device.cores < minimum_cores
            || device
                .memory
                .is_some_and(|memory| memory < minimum_memory_bytes))
    {
        review.warnings.push("The server is below the initial estimate of 8 cores and 32 GB. The first lab run will establish the server requirements.".into());
    }
    let (reference, star) = match &sources {
        Some(sources) => {
            if let Err(error) = sources::usable(&sources.release) {
                problem(Problem::Reference, format!("{error:#}"));
            }
            if !reference::writable(&sources.release) {
                problem(
                    Problem::Reference,
                    format!(
                        "Sandhill can't write to {}. Choose another reference folder.",
                        sources.release.display()
                    ),
                );
            }
            // nf-core refuses genome and GTF paths with any space, and the
            // containers read them where they are, so no link can help.
            if [sources.genome_path(), sources.annotation_path()]
                .iter()
                .any(|path| path.to_string_lossy().contains(char::is_whitespace))
            {
                problem(
                    Problem::Reference,
                    format!(
                        "nf-core refuses file paths with spaces, and the reference folder {} has one. Choose another reference folder with Change….",
                        sources.release.display()
                    ),
                );
            }
            let (star_index, star) = if let Some(review) = &atac_review {
                let index = &review.bwa_index;
                (unused_star(), use_index(index.state, &index.folder))
            } else {
                let index = index::status(&sources.release, &sources.genome, &sources.annotation);
                let star = use_index(index.state, &index.folder);
                (index, star)
            };
            let (download_bytes, copy_bytes) = sources.missing();
            (
                Some(PipelineReference {
                    reference: sources.reference.reference.clone(),
                    folder: sources.release.to_string_lossy().into_owned(),
                    files: vec![sources.genome.clone(), sources.annotation.clone()],
                    download_bytes,
                    copy_bytes,
                    gencode: sources.gencode && pipeline.takes_gencode,
                    star_index,
                }),
                star,
            )
        }
        None => (None, StarUse::Build),
    };
    let building = star == StarUse::Build;
    let mut space = Disks::default();
    let star_room = if building {
        pipeline.index.build_bytes
    } else {
        0
    };
    let ((results_multiple, results_extra), (work_multiple, work_extra)) =
        (server.results_room, server.work_room);
    space.add(
        project,
        "Results with alignments",
        input_bytes
            .saturating_mul(results_multiple)
            .saturating_add(results_extra + star_room),
    )?;
    space.add(
        &work_folder,
        "Work folder",
        input_bytes
            .saturating_mul(work_multiple)
            .saturating_add(work_extra + star_room),
    )?;
    if let Some(reference) = &reference {
        space.add(
            Path::new(&reference.folder),
            pipeline.index.disk_label,
            reference
                .download_bytes
                .saturating_add(reference.copy_bytes)
                .saturating_add(star_room)
                .saturating_add(if server.filtered_annotation {
                    reference.files.get(1).map_or(0, |file| file.bytes)
                } else {
                    0
                }),
        )?;
    }
    if let Some(images) = &images {
        space.add(
            images,
            "Tools' images",
            release
                .image_download_bytes
                .saturating_add(release.scratch_bytes),
        )?;
    }
    space.add(&environment, NEXTFLOW.purpose, Spec::needed(&tools))?;
    let space = space.finish();
    for disk in space.iter().filter(|disk| !disk.enough) {
        problem(Problem::Disk, disk_problem(disk));
    }
    let scheduler = ["sbatch", "qsub", "bsub"]
        .into_iter()
        .find(|program| crate::agents::find(program).is_some())
        .map(str::to_owned);
    let tools_download = if tools.state == ReadsToolsState::Ready {
        0
    } else {
        tools.download_bytes
    };
    let download_bytes = tools_download
        .saturating_add(reference.as_ref().map_or(0, |r| r.download_bytes))
        .saturating_add(release.image_download_bytes);
    let files = match &sources {
        Some(sources) => files::render(&files::Inputs {
            pipeline,
            project,
            analysis_name: &analysis.name,
            samples: &samples,
            fasta: &sources.genome_path(),
            gtf: &sources.annotation_path(),
            gencode: sources.gencode,
            atac: atac_review.as_ref(),
            star: &star,
            cores: cores_to_use,
            memory_bytes: memory_to_use_bytes.max(1 << 30),
            container,
            images: images.as_deref(),
            work_folder: &work_folder,
            tools: Path::new(&tools.folder),
            nextflow_home: &nextflow_home,
        })?,
        None => Vec::new(),
    };
    let reference = reference.unwrap_or_else(|| PipelineReference {
        reference: analysis
            .reads
            .as_ref()
            .and_then(|reads| reads.reference.clone())
            .unwrap_or_else(placeholder_reference),
        folder: String::new(),
        files: Vec::new(),
        download_bytes: 0,
        copy_bytes: 0,
        gencode: false,
        star_index: if peaks {
            unused_star()
        } else {
            sandhill_proto::PipelineStarIndex {
                state: PipelineStarIndexState::BuiltByThisRun,
                folder: String::new(),
                star_version: pipeline.index_version().into(),
                bytes: None,
                built_on: None,
                build_bytes: pipeline.index.build_bytes,
                build_seconds: pipeline.index.build_seconds,
                builder: None,
            }
        },
    });
    Ok(PipelinePlan {
        review: None,
        options,
        device_cores: device.cores,
        memory_bytes: device.memory,
        minimum_cores,
        minimum_memory_bytes,
        typical_free_bytes,
        cores_to_use,
        memory_to_use_bytes,
        scheduler,
        containers: found,
        tools,
        pipeline: release,
        reference,
        work_folder: work_folder.to_string_lossy().into_owned(),
        space,
        download_bytes,
        estimated_seconds: Some((server.estimate)(read_bytes, cores_to_use, building)),
        problems,
        files,
        atac: atac_review,
    })
}

pub(super) fn use_index(state: PipelineStarIndexState, folder: &str) -> StarUse {
    match state {
        PipelineStarIndexState::Kept => StarUse::Use {
            folder: folder.into(),
        },
        _ => StarUse::Build,
    }
}

fn unused_star() -> sandhill_proto::PipelineStarIndex {
    sandhill_proto::PipelineStarIndex {
        state: PipelineStarIndexState::BuiltByThisRun,
        folder: String::new(),
        star_version: String::new(),
        bytes: None,
        built_on: None,
        build_bytes: 0,
        build_seconds: 0,
        builder: None,
    }
}

fn placeholder_reference() -> sandhill_proto::ReadsReferenceUsed {
    sandhill_proto::ReadsReferenceUsed {
        organism: sandhill_proto::ReadsOrganism::Other,
        release: String::new(),
        genome: String::new(),
        index: sandhill_proto::ReadsIndex::Full,
        folder: String::new(),
        salmon_version: String::new(),
        origin: Default::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nextflow_names_cached_images_from_their_address() {
        assert_eq!(
            image_file(
                "https://community-cr-prod.seqera.io/docker/registry/v2/blobs/sha256/52/52cc/data"
            ),
            "community-cr-prod.seqera.io-docker-registry-v2-blobs-sha256-52-52cc-data.img"
        );
        assert_eq!(
            image_file("quay.io/biocontainers/fq:0.12.0--h9ee0642_0"),
            "quay.io-biocontainers-fq-0.12.0--h9ee0642_0.img"
        );
    }

    #[test]
    fn the_estimate_is_hours_for_a_typical_study() {
        let hours = estimate(60_000_000_000, 14, true) / 3600;
        assert!((12..=24).contains(&hours), "{hours}");
        assert_eq!(estimate(1_000, 14, false), 3600);
    }

    #[test]
    fn a_run_takes_all_but_two_processors_unless_told() {
        // The lab server's 32 give 30, enough for two 12-processor
        // alignments and a 6-processor step; the rule stopped at 16 before
        // (Q1262).
        assert_eq!(default_cores(32), 30);
        assert_eq!(default_cores(16), 14);
        assert_eq!(default_cores(64), 62);
        assert_eq!(default_cores(2), 1);
        assert_eq!(default_cores(0), 1);
    }

    #[test]
    fn the_pinned_images_add_up() {
        let release = release(
            &nf_core::RNASEQ,
            PipelineContainerKind::Docker,
            None,
            Path::new("/nonexistent"),
        );
        assert_eq!(release.images.len(), 27);
        assert_eq!(release.image_bytes, 7_362_899_968);
        assert_eq!(release.image_download_bytes, 0);
        assert_eq!(release.commit, "f24c6c0e9469d04975d87c3a8bf9020800978782");
    }
}
