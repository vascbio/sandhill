//! The review before anything installs or downloads: the server's lines,
//! the container system or what's missing, sandhill-nextflow, the pinned
//! pipeline and its images, the reference and the STAR index, each disk
//! with its purposes, the time, and the four files.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use sandhill_proto::{
    GuidedAnalysis, PipelineContainerKind, PipelineContainers, PipelineImage, PipelineOptions,
    PipelinePlan, PipelineProblem, PipelineProblemKind as Problem, PipelineReference,
    PipelineRelease, PipelineStarIndexState, ReadsToolsState,
};

use super::{PIN, StarUse, files, index, outputs, sheet_problems, sheet_samples};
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

pub(crate) fn release(images: Option<&Path>, nextflow_home: &Path) -> PipelineRelease {
    let images_list: Vec<PipelineImage> = PIN
        .images
        .iter()
        .map(|image| PipelineImage {
            steps: image.steps.clone(),
            tools: image.tools.clone(),
            bytes: image.bytes,
            ready: images.is_some_and(|folder| {
                std::fs::metadata(folder.join(image_file(&image.singularity)))
                    .is_ok_and(|meta| meta.len() == image.bytes)
            }),
        })
        .collect();
    let image_bytes = images_list.iter().map(|image| image.bytes).sum();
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
        name: PIN.name.clone(),
        release: PIN.release.clone(),
        commit: PIN.commit.clone(),
        nextflow_minimum: PIN.nextflow_minimum.clone(),
        plugins: PIN.plugins.clone(),
        star_version: PIN.star_version.clone(),
        salmon_version: PIN.salmon_version.clone(),
        settings: "nf-core's default settings".into(),
        images: images_list,
        image_bytes,
        image_download_bytes,
        images_folder: images.map(|folder| folder.to_string_lossy().into_owned()),
        fetched: nextflow_home
            .join("assets")
            .join(PIN.repository())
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

/// About 18 hours for 60 GB of compressed reads on 14 cores, plus the STAR
/// index once (estimates until a real run measures them).
fn estimate(input_bytes: u64, cores: u32, building: bool) -> u64 {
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
    anyhow::ensure!(
        analysis.kind == sandhill_proto::GuidedKind::BulkRnaseq,
        "The full pipeline counts bulk RNA-seq reads. Single-cell reads use simpleaf."
    );
    let mut problems = Vec::new();
    let mut problem = |kind, text: String| problems.push(PipelineProblem { kind, text });
    let samples = sheet_samples(project, analysis, &Default::default())?;
    for text in sheet_problems(&samples) {
        problem(Problem::Samples, text);
    }
    if !device.linux {
        problem(
            Problem::System,
            "The full pipeline runs on Intel or AMD Linux servers. Use the quick count on this device."
                .into(),
        );
    }
    if device.cores < MIN_CORES {
        problem(
            Problem::Cores,
            format!(
                "This server has {} cores. The full pipeline needs {MIN_CORES}.",
                device.cores
            ),
        );
    }
    match device.memory {
        Some(memory) if memory >= MIN_MEMORY => {}
        memory => problem(
            Problem::Memory,
            format!(
                "{} The full pipeline needs {}: STAR keeps the genome index in memory.",
                memory.map_or_else(
                    || "Sandhill couldn't read this server's memory.".to_owned(),
                    |bytes| format!("This server has {} of memory.", size(bytes))
                ),
                size(MIN_MEMORY)
            ),
        ),
    }
    let cores_to_use = options
        .cores
        .unwrap_or_else(|| device.cores.saturating_sub(2).clamp(1, 16));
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
    let pipeline = release(images.as_deref(), &nextflow_home);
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
            let star_index = index::status(&sources.release, &sources.genome, &sources.annotation);
            let star = match star_index.state {
                PipelineStarIndexState::Kept => StarUse::Use {
                    folder: star_index.folder.clone(),
                },
                _ => StarUse::Build,
            };
            let (download_bytes, copy_bytes) = sources.missing();
            (
                Some(PipelineReference {
                    reference: sources.reference.reference.clone(),
                    folder: sources.release.to_string_lossy().into_owned(),
                    files: vec![sources.genome.clone(), sources.annotation.clone()],
                    download_bytes,
                    copy_bytes,
                    gencode: sources.gencode,
                    star_index,
                }),
                star,
            )
        }
        None => (None, StarUse::Build),
    };
    let building = star == StarUse::Build;
    let mut space = Disks::default();
    let star_room = if building { index::BUILD_BYTES } else { 0 };
    space.add(
        project,
        "Results with alignments",
        input_bytes
            .saturating_mul(2)
            .saturating_add(5_000_000_000 + star_room),
    )?;
    space.add(
        &work_folder,
        "Work folder",
        input_bytes
            .saturating_mul(6)
            .saturating_add(40_000_000_000 + star_room),
    )?;
    if let Some(reference) = &reference {
        space.add(
            Path::new(&reference.folder),
            "Reference and STAR index",
            reference
                .download_bytes
                .saturating_add(reference.copy_bytes)
                .saturating_add(star_room),
        )?;
    }
    if let Some(images) = &images {
        space.add(images, "Tools' images", pipeline.image_download_bytes)?;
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
        .saturating_add(pipeline.image_download_bytes);
    let files = match &sources {
        Some(sources) => files::render(&files::Inputs {
            project,
            analysis_name: &analysis.name,
            samples: &samples,
            fasta: &sources.genome_path(),
            gtf: &sources.annotation_path(),
            gencode: sources.gencode,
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
        star_index: sandhill_proto::PipelineStarIndex {
            state: PipelineStarIndexState::BuiltByThisRun,
            folder: String::new(),
            star_version: PIN.star_version.clone(),
            bytes: None,
            built_on: None,
            build_bytes: index::BUILD_BYTES,
            build_seconds: index::BUILD_SECONDS,
            builder: None,
        },
    });
    Ok(PipelinePlan {
        review: None,
        options,
        device_cores: device.cores,
        memory_bytes: device.memory,
        minimum_cores: MIN_CORES,
        minimum_memory_bytes: MIN_MEMORY,
        typical_free_bytes: TYPICAL_FREE,
        cores_to_use,
        memory_to_use_bytes,
        scheduler,
        containers: found,
        tools,
        pipeline,
        reference,
        work_folder: work_folder.to_string_lossy().into_owned(),
        space,
        download_bytes,
        estimated_seconds: Some(estimate(input_bytes, cores_to_use, building)),
        problems,
        files,
    })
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
    fn the_pinned_images_add_up() {
        let release = release(None, Path::new("/nonexistent"));
        assert_eq!(release.images.len(), 27);
        assert_eq!(release.image_bytes, 7_362_899_968);
        assert_eq!(release.image_download_bytes, 0);
        assert_eq!(release.commit, "f24c6c0e9469d04975d87c3a8bf9020800978782");
    }
}
