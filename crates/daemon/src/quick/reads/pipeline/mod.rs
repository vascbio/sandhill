//! The full pipeline, nf-core/rnaseq, on one server (FASTQ phase 4a). The
//! daemon owns the review and the record; a job runs Sandhill's worker,
//! which starts Nextflow, so a run outlives quitting, lost connections and
//! daemon restarts. Its record has its own folder and lock, so the quick
//! count and the full pipeline never share files in one analysis.

mod apptainer;
mod atac;
pub(crate) mod atac_guide;
mod atac_outputs;
pub(crate) mod atac_quality;
mod chip;
mod chip_outputs;
pub(crate) mod chip_quality;
pub(crate) mod containers;
mod cutrun;
mod cutrun_outputs;
mod cutrun_quality;
mod events;
mod failure;
pub(crate) mod fastq_checksums;
pub(crate) mod files;
mod handover;
pub(crate) mod index;
pub(crate) mod map;
pub(crate) mod nf_core;
pub mod outputs;
pub(crate) mod plan;
pub(crate) mod quality;
pub mod run;
mod scratch;
mod state;
pub(crate) mod storage;

#[cfg(test)]
pub(in crate::quick::reads) mod tests;

#[cfg(test)]
mod both_tests;

#[cfg(test)]
mod real_tests;

#[cfg(test)]
mod atac_tests;

#[cfg(test)]
mod golden_tests;

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    AtacSample, GuidedAnalysis, GuidedInputRole, PipelineContainer, PipelinePlan,
};
use serde::{Deserialize, Serialize};

use super::{FileLock, samples};
use crate::quick::guided;

const CONTROL: &str = ".sandhill/pipeline";
const PROGRESS: &str = ".sandhill/pipeline/progress.tsv";
const WORK: &str = ".sandhill/pipeline/approved.json";
const QUALITY: &str = ".sandhill/pipeline/quality.json";
const LOCK: &str = ".sandhill/.pipeline.lock";
/// The settled free-space reserve: the smaller of 10% of a disk and 20 GB.
const RESERVE: u64 = 20_000_000_000;

/// The pinned release, its tools' versions and the images its default
/// route uses, with their measured sizes.
#[derive(Deserialize)]
pub(crate) struct Pin {
    pub name: String,
    pub release: String,
    pub commit: String,
    pub nextflow_minimum: String,
    pub plugins: Vec<String>,
    pub star_version: String,
    pub salmon_version: String,
    #[serde(default)]
    pub bwa_version: String,
    #[serde(default)]
    pub bowtie2_version: String,
    pub images: Vec<PinnedImage>,
}

#[derive(Deserialize)]
pub(crate) struct PinnedImage {
    pub steps: Vec<String>,
    pub tools: Vec<String>,
    pub singularity: String,
    #[serde(default)]
    pub apptainer: Option<String>,
    pub bytes: u64,
}

pub(crate) static PIN: LazyLock<Pin> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../../assets/quick/nf-core-rnaseq.json"))
        .expect("the shipped nf-core/rnaseq pin")
});

pub(crate) static ATAC_PIN: LazyLock<Pin> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../../assets/quick/nf-core-atacseq.json"
    ))
    .expect("the shipped nf-core/atacseq pin")
});

pub(crate) static CHIP_PIN: LazyLock<Pin> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../../assets/quick/nf-core-chipseq.json"
    ))
    .expect("the shipped nf-core/chipseq pin")
});

pub(crate) static CUT_PIN: LazyLock<Pin> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../../assets/quick/nf-core-cutandrun.json"
    ))
    .expect("the shipped nf-core/cutandrun pin")
});

impl PinnedImage {
    pub(super) fn uri(&self, container: sandhill_proto::PipelineContainerKind) -> &str {
        if container == sandhill_proto::PipelineContainerKind::Apptainer {
            self.apptainer.as_deref().unwrap_or(&self.singularity)
        } else {
            &self.singularity
        }
    }
}

impl Pin {
    /// `nf-core/rnaseq 3.28.0`.
    pub(crate) fn label(&self) -> String {
        format!("{} {}", self.name, self.release)
    }

    /// Where nf-core's repository is fetched from.
    pub(crate) fn repository(&self) -> &str {
        &self.name
    }
}

/// The samples as the sheet names them: each lane's reads where they
/// really are, since containers can't follow Sandhill's links.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SheetSample {
    pub name: String,
    pub paired: bool,
    /// One `[read 1, read 2]` per lane; read 2 is empty for single-end.
    pub lanes: Vec<[String; 2]>,
    pub bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atac: Option<AtacSample>,
}

/// How this run gets its STAR index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum StarUse {
    /// `save_reference: true`; Sandhill keeps the index after the run.
    Build,
    /// `star_index` points at a kept index.
    Use { folder: String },
}

/// The approved review, what the worker runs and Continue repeats.
#[derive(Serialize, Deserialize)]
pub(crate) struct Work {
    pub plan: PipelinePlan,
    pub samples: Vec<SheetSample>,
    pub container: PipelineContainer,
    pub environment: PathBuf,
    pub nextflow_home: PathBuf,
    pub work_folder: PathBuf,
    pub images: Option<PathBuf>,
    pub star: StarUse,
    #[serde(default)]
    pub leave_out: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skip_group_tracks: bool,
    /// nf-core's sample IDs MACS3 is told the fragment length of
    /// (Continue with 200 Bases).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fixed_fragment: Vec<String>,
}

impl Work {
    /// The pipeline this review was made for.
    pub(crate) fn pipeline(&self) -> &'static nf_core::Pipeline {
        nf_core::for_plan(&self.plan)
    }

    /// What the map is drawn for: the active samples, the groups' tracks
    /// left out after Continue without them, the spike-in named.
    pub(crate) fn map_run<'a>(&self, active: &'a [SheetSample]) -> map::RunOf<'a> {
        map::RunOf {
            samples: active,
            groups_pass: if self.skip_group_tracks {
                &["bigwig"]
            } else {
                &[]
            },
            spike_in: self.plan.atac.as_ref().is_some_and(files::names_spike_in),
        }
    }

    /// The method a run of nf-core/cutandrun is for (its map is the same
    /// for CUT&RUN and CUT&Tag; the legend names it).
    pub(crate) fn cut_method(&self) -> Option<sandhill_proto::ChipMethod> {
        self.plan
            .atac
            .as_ref()
            .and_then(|review| review.chip.as_ref())
            .map(|chip| chip.method)
            .filter(|method| method.is_cut())
    }

    fn active_samples(&self) -> Vec<SheetSample> {
        let mut kept: Vec<_> = self
            .samples
            .iter()
            .filter(|sample| !self.leave_out.contains_key(&sample.name))
            .cloned()
            .collect();
        if self.pipeline().numbers_replicates && !self.leave_out.is_empty() {
            let mut groups = BTreeMap::<String, Vec<&mut AtacSample>>::new();
            for row in kept.iter_mut().filter_map(|sample| sample.atac.as_mut()) {
                groups
                    .entry(row.pipeline_group.clone())
                    .or_default()
                    .push(row);
            }
            for rows in groups.values_mut() {
                rows.sort_by_key(|row| row.assignment.replicate);
                for (i, row) in rows.iter_mut().enumerate() {
                    row.pipeline_replicate = i as u32 + 1;
                }
            }
        }
        kept
    }

    fn sample_for_tag<'a>(
        &self,
        tag: &str,
        active: &'a [SheetSample],
        names: &'a [String],
    ) -> Option<&'a str> {
        (self.pipeline().sample_for_tag)(tag, active, names)
    }
}

pub(crate) fn has_work(project: &Path) -> bool {
    project.join(WORK).is_file()
}

pub(crate) fn work(project: &Path) -> Result<Work> {
    let text =
        fs::read(project.join(WORK)).context("Review the full pipeline before starting it.")?;
    Ok(serde_json::from_slice(&text)?)
}

fn save_work(project: &Path, work: &Work) -> Result<()> {
    crate::files::write_atomic(&project.join(WORK), &serde_json::to_vec_pretty(work)?)
}

/// The analysis's own lock for the pipeline, held by the worker for the
/// whole run and briefly by every change to its files.
pub(crate) fn try_lock(project: &Path) -> Result<FileLock> {
    ensure!(
        project.join(".sandhill").symlink_metadata()?.is_dir(),
        "The analysis record folder has moved."
    );
    let file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(project.join(LOCK))?;
    file.try_lock()
        .context("This analysis is already running the full pipeline.")?;
    Ok(FileLock(file))
}

/// The settled reserve for a disk of this size.
pub(crate) fn reserve(total: u64) -> u64 {
    total.div_ceil(10).min(RESERVE)
}

/// Your reads' included samples, in the sheet's shape. A sample left out
/// after a failure stays out of the sheet.
pub(crate) fn sheet_samples(
    project: &Path,
    analysis: &GuidedAnalysis,
    leave_out: &BTreeMap<String, String>,
) -> Result<Vec<SheetSample>> {
    let sources: std::collections::HashMap<&str, &str> = analysis
        .inputs
        .iter()
        .filter(|input| input.role == GuidedInputRole::Fastq)
        .map(|input| (input.file.as_str(), input.source.as_str()))
        .collect();
    let bytes: std::collections::HashMap<&str, u64> = analysis
        .inputs
        .iter()
        .map(|input| (input.file.as_str(), input.bytes.unwrap_or(0)))
        .collect();
    let mut rows = Vec::new();
    let empty = Vec::new();
    let mut atac = if analysis.kind.peaks() {
        let reads = analysis
            .reads
            .as_ref()
            .context("Choose FASTQ files in Your reads.")?;
        let groups = reads
            .atac
            .as_deref()
            .filter(|groups| !groups.needs_confirmation)
            .context("Confirm the groups to continue.")?;
        super::atac_samples::assign(&reads.selection.samples, &groups.assignments, true)?
    } else {
        empty
    }
    .into_iter()
    .map(|row| (row.assignment.sample.clone(), row))
    .collect::<BTreeMap<_, _>>();
    for sample in samples(project, analysis)? {
        if leave_out.contains_key(&sample.name) {
            continue;
        }
        let mut lanes = Vec::new();
        let mut size = 0_u64;
        for lane in &sample.lanes {
            let mut pair = [String::new(), String::new()];
            for (mate, link) in lane.iter().enumerate().take(2) {
                let source = sources
                    .get(link.as_str())
                    .context("A read input is missing its original file.")?;
                // The link names the file Sandhill counted; its target is
                // where the reads really are.
                let real = fs::canonicalize(project.join(link))
                    .or_else(|_| fs::canonicalize(source))
                    .with_context(|| format!("{source} can't be found."))?;
                pair[mate] = real.to_string_lossy().into_owned();
                size = size.saturating_add(bytes.get(link.as_str()).copied().unwrap_or(0));
            }
            lanes.push(pair);
        }
        rows.push(SheetSample {
            paired: lanes.first().is_some_and(|lane| !lane[1].is_empty()),
            atac: atac.remove(&sample.name),
            name: sample.name,
            lanes,
            bytes: size,
        });
    }
    ensure!(!rows.is_empty(), "Keep at least one sample to count.");
    Ok(rows)
}

/// What nf-core's sheet refuses: a sample name with a space, a file name
/// with a space or an ending other than `.fq`, `.fastq`, `.fq.gz` or
/// `.fastq.gz` (lowercase).
pub(crate) fn sheet_problems(samples: &[SheetSample]) -> Vec<String> {
    let mut problems = Vec::new();
    for sample in samples {
        if sample.name.chars().any(char::is_whitespace) {
            problems.push(format!(
                "nf-core refuses the sample name \"{}\": it has a space.",
                sample.name
            ));
        }
        for path in sample
            .lanes
            .iter()
            .flatten()
            .filter(|path| !path.is_empty())
        {
            let name = Path::new(path)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let reason = if name.chars().any(char::is_whitespace) {
                Some("its name has a space")
            } else if ![".fq", ".fastq", ".fq.gz", ".fastq.gz"]
                .iter()
                .any(|ending| name.ends_with(ending) && name.len() > ending.len())
            {
                Some("nf-core needs a lowercase .fastq.gz, .fq.gz, .fastq or .fq ending")
            } else {
                None
            };
            if let Some(reason) = reason {
                problems.push(format!(
                    "nf-core refuses {}'s file {name}: {reason}. Rename the file, or use the quick count.",
                    sample.name
                ));
            }
        }
    }
    problems
}

/// A sample name a tag from nf-core's steps belongs to: the name itself, or
/// the name with nf-core's `_T1`, `_T2`… for a sample's separate runs.
pub(crate) fn sample_of<'a>(tag: &str, names: &'a [String]) -> Option<&'a str> {
    let tag = tag.trim();
    names
        .iter()
        .filter(|name| {
            tag == name.as_str()
                || tag.strip_prefix(name.as_str()).is_some_and(|rest| {
                    rest.strip_prefix("_T")
                        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
                })
        })
        .max_by_key(|name| name.len())
        .map(String::as_str)
}

fn plain_dir(path: &Path) -> Result<()> {
    super::run::plain_dir(path)
}

pub(crate) fn names(work: &Work) -> Vec<String> {
    work.samples
        .iter()
        .map(|sample| sample.name.clone())
        .collect()
}

/// sandhill-nextflow's review for R and Python, with Check and Repair.
pub(crate) fn tools_review(record: &Path) -> Result<sandhill_proto::ReadsToolsReview> {
    super::tools::NEXTFLOW.review(record)
}

/// What the full pipeline hands to the analysis, once its counts are made.
pub(crate) fn handed(project: &Path) -> Result<Option<crate::quick::reads::counts::Handed>> {
    if !has_work(project) {
        return Ok(None);
    }
    handover::handed(project, &work(project)?)
}

/// The page's state: from the progress file, the folders and the job.
pub(crate) fn run_state(
    project: &Path,
    terminal: Option<&sandhill_proto::TerminalInfo>,
    deleting: bool,
) -> Result<sandhill_proto::PipelineRunState> {
    state::state(project, terminal, deleting)
}

/// One metro map station's samples, for its popup.
pub(crate) fn station_detail(
    project: &Path,
    terminal: Option<&sandhill_proto::TerminalInfo>,
    station: &str,
) -> Result<sandhill_proto::PipelineStationDetail> {
    state::station_detail(project, terminal, station)
}

/// Reads and saves the record under its lock.
pub(crate) fn update_record(
    project: &Path,
    change: impl FnOnce(&mut GuidedAnalysis) -> Result<()>,
) -> Result<()> {
    let _record = guided::record_lock(project)?;
    let mut analysis = guided::read(project)?;
    change(&mut analysis)?;
    guided::save_record(project, &analysis)
}
