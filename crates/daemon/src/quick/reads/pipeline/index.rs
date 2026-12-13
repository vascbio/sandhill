//! The STAR index, once per device. The first full run builds it with
//! nf-core's own `--save_reference`; once that step has finished and the
//! saved copy matches the work folder's, Sandhill moves it into the
//! release folder as its own entry, with a receipt, and later runs pass
//! `--star_index`. A second run starting while the first builds it waits
//! through a lock of its own.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    PIPELINE_RESULTS, PipelineStarIndex, PipelineStarIndexEntry, PipelineStarIndexState,
    ReadsReferenceFile, ReadsReferenceUsed,
};
use serde::{Deserialize, Serialize};

use super::nf_core::{ATACSEQ, CUTANDRUN, Pipeline, RNASEQ};
use crate::quick::reads::reference::{self, pipeline as sources};
use crate::quick::record;

/// About 30 GB on disk and an hour on 16 cores for human (estimates until
/// a real run measures them).
pub(crate) const BUILD_BYTES: u64 = 32_000_000_000;
pub(crate) const BUILD_SECONDS: u64 = 3600;
pub(crate) const BWA_BUILD_BYTES: u64 = 6_000_000_000;
/// BWA's human index: measured on the lab server at 38.2 and 38.9 minutes
/// on its one processor (2026-12-12, two runs of ENCODE's ATAC-seq); 40
/// minutes, where the first estimate said an hour and a half.
pub(crate) const BWA_BUILD_SECONDS: u64 = 2400;
/// Bowtie2's human index: measured on the lab server (2026-12-09, the CUT&Tag
/// tutorial's first run), 4.19 GB built in 10 min 17 s on 16 cores; a
/// quarter of an hour allows a slower server.
pub(crate) const BOWTIE2_BUILD_BYTES: u64 = 4_200_000_000;
pub(crate) const BOWTIE2_BUILD_SECONDS: u64 = 900;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Receipt {
    pub reference: ReadsReferenceUsed,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub star_version: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub bwa_version: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub bowtie2_version: String,
    pub pipeline: String,
    pub commit: String,
    pub genome: ReadsReferenceFile,
    pub annotation: ReadsReferenceFile,
    pub built_on: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub built_by: Option<String>,
    pub bytes: u64,
    pub index_identity: String,
    /// How long STAR took to build it, from the run's trace.
    #[serde(default)]
    pub build_seconds: Option<u64>,
}

/// The analysis whose run holds the build lock, written into the lock file
/// while it is held.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Builder {
    pub project: String,
    pub name: String,
    #[serde(default)]
    pub started_at: Option<u64>,
}

/// The kept index's folder: its own name, else a name an earlier Sandhill
/// kept the same index under (ATAC-seq's `bwa-0.7.19-atacseq-2.2.0dev`).
pub(super) fn folder(pipeline: &Pipeline, release: &Path) -> PathBuf {
    let at = release.join(pipeline.index_name());
    if receipt(pipeline, &at).is_some() {
        return at;
    }
    pipeline
        .earlier_index_names()
        .into_iter()
        .map(|name| release.join(name))
        .find(|old| receipt(pipeline, old).is_some())
        .unwrap_or(at)
}

fn build_lock_path(pipeline: &Pipeline, release: &Path) -> PathBuf {
    release.join(format!(".{}-build.lock", pipeline.index_name()))
}

fn usage_lock_path(folder: &Path) -> PathBuf {
    let name = folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    folder.with_file_name(format!(".{name}.lock"))
}

/// The lock a run holds while it builds the index, until it is kept.
pub(super) fn build_lock(pipeline: &Pipeline, release: &Path, wait: bool) -> io::Result<File> {
    sources::lock(&build_lock_path(pipeline, release), wait, false)
}

/// Names the analysis building the index, inside the lock it holds.
pub(crate) fn claim(lock: &File, project: &Path, name: &str) -> Result<()> {
    use std::io::{Seek, Write};
    let builder = Builder {
        project: project.to_string_lossy().into_owned(),
        name: name.to_owned(),
        started_at: Some(super::events::now()),
    };
    let mut file = lock;
    file.set_len(0)?;
    file.seek(io::SeekFrom::Start(0))?;
    file.write_all(&serde_json::to_vec(&builder)?)?;
    Ok(())
}

/// The analysis building the release's index now, when a run holds the
/// lock and has named itself.
pub(super) fn builder(pipeline: &Pipeline, release: &Path) -> Option<Builder> {
    let held = release.is_dir()
        && build_lock(pipeline, release, false)
            .is_err_and(|error| error.kind() == std::io::ErrorKind::WouldBlock);
    if !held {
        return None;
    }
    serde_json::from_slice(&fs::read(build_lock_path(pipeline, release)).ok()?).ok()
}

/// A run's shared lease on a kept index; removal takes it alone.
pub(crate) fn usage_lease(folder: &Path, shared: bool) -> io::Result<File> {
    sources::lock(&usage_lock_path(folder), shared, shared)
}

pub(super) fn receipt(pipeline: &Pipeline, folder: &Path) -> Option<Receipt> {
    let meta = fs::symlink_metadata(folder).ok()?;
    if !meta.is_dir() {
        return None;
    }
    serde_json::from_slice(&fs::read(folder.join(pipeline.index.receipt)).ok()?).ok()
}

fn same_file(left: &ReadsReferenceFile, right: &ReadsReferenceFile) -> bool {
    left.name == right.name && left.md5 == right.md5 && left.sha256 == right.sha256
}

/// A kept index made from these exact files, still as Sandhill left it.
pub(super) fn kept(
    pipeline: &Pipeline,
    release: &Path,
    genome: &ReadsReferenceFile,
    annotation: &ReadsReferenceFile,
) -> Option<Receipt> {
    let at = folder(pipeline, release);
    let saved = receipt(pipeline, &at)?;
    (saved.star_version == pipeline.pin().star_version
        && saved.bwa_version == pipeline.pin().bwa_version
        && saved.bowtie2_version == pipeline.pin().bowtie2_version
        && (!pipeline.index.same_commit_only || saved.commit == pipeline.pin().commit)
        && same_file(&saved.genome, genome)
        && same_file(&saved.annotation, annotation)
        && record::directory_identity(&at.join("index")).as_deref()
            == Some(saved.index_identity.as_str()))
    .then_some(saved)
}

/// The review's line on the index.
pub(crate) fn status(
    release: &Path,
    genome: &ReadsReferenceFile,
    annotation: &ReadsReferenceFile,
) -> PipelineStarIndex {
    let found = status_for(&RNASEQ, release, genome, annotation);
    PipelineStarIndex {
        state: found.state,
        folder: found.folder,
        star_version: RNASEQ.index_version().into(),
        bytes: found.bytes,
        built_on: found.built_on,
        build_bytes: found.build_bytes,
        build_seconds: found.build_seconds,
        builder: found.builder,
    }
}

pub(super) fn status_for(
    pipeline: &Pipeline,
    release: &Path,
    genome: &ReadsReferenceFile,
    annotation: &ReadsReferenceFile,
) -> sandhill_proto::PipelineBwaIndex {
    let at = folder(pipeline, release);
    let saved = kept(pipeline, release, genome, annotation);
    let held = release.is_dir()
        && build_lock(pipeline, release, false)
            .is_err_and(|error| error.kind() == std::io::ErrorKind::WouldBlock);
    let builder = held.then(|| builder(pipeline, release)).flatten();
    let state = if saved.is_some() {
        PipelineStarIndexState::Kept
    } else if held {
        PipelineStarIndexState::BuildingElsewhere
    } else {
        PipelineStarIndexState::BuiltByThisRun
    };
    let builder = builder.filter(|_| state == PipelineStarIndexState::BuildingElsewhere);
    sandhill_proto::PipelineBwaIndex {
        state,
        folder: at.to_string_lossy().into_owned(),
        version: pipeline.index_version().into(),
        bytes: saved.as_ref().map(|saved| saved.bytes),
        built_on: saved.as_ref().map(|saved| saved.built_on.clone()),
        built_by: saved.and_then(|saved| saved.built_by),
        build_bytes: if state == PipelineStarIndexState::Kept {
            0
        } else {
            pipeline.index.build_bytes
        },
        build_seconds: if state == PipelineStarIndexState::Kept {
            0
        } else {
            pipeline.index.build_seconds
        },
        builder_started_at: builder.as_ref().and_then(|builder| builder.started_at),
        builder: builder.map(|builder| builder.name),
    }
}

/// A small count in words, as the failure says it.
fn number_word(n: usize) -> String {
    [
        "no", "one", "two", "three", "four", "five", "six", "seven", "eight",
    ]
    .get(n)
    .map_or_else(|| n.to_string(), |word| (*word).to_owned())
}

/// Relative file names and sizes, to compare two copies of an index.
fn listing(root: &Path) -> Result<BTreeMap<PathBuf, u64>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let meta = fs::symlink_metadata(entry.path())?;
            if meta.is_dir() {
                pending.push(entry.path());
            } else {
                // A step's output may be a link into its work folder.
                let size = fs::metadata(entry.path())?.len();
                files.insert(entry.path().strip_prefix(root)?.to_path_buf(), size);
            }
        }
    }
    Ok(files)
}

/// The copy nf-core saved into the results.
pub(super) fn saved_copy(pipeline: &Pipeline, project: &Path) -> PathBuf {
    project.join(PIPELINE_RESULTS).join(pipeline.index.saved)
}

pub(super) fn published(pipeline: &Pipeline, project: &Path, built: &Path) -> bool {
    let Ok(expected) = listing(built) else {
        return false;
    };
    !expected.is_empty()
        && listing(&saved_copy(pipeline, project)).is_ok_and(|saved| saved == expected)
}

/// Moves the saved index into the release folder once it matches the work
/// folder's: renamed on the same disk, copied across disks.
#[allow(clippy::too_many_arguments)]
pub(super) fn keep(
    pipeline: &Pipeline,
    project: &Path,
    release: &Path,
    built: &Path,
    reference: &ReadsReferenceUsed,
    genome: &ReadsReferenceFile,
    annotation: &ReadsReferenceFile,
    build_seconds: Option<u64>,
    check: &dyn Fn() -> Result<()>,
) -> Result<PathBuf> {
    let tool = pipeline.index.tool;
    let saved = saved_copy(pipeline, project);
    let expected = listing(built)
        .with_context(|| format!("The {tool} index in the work folder can't be read."))?;
    ensure!(!expected.is_empty(), "The built {tool} index is empty.");
    let files = pipeline.index.files;
    ensure!(
        files.iter().all(|suffix| {
            expected
                .iter()
                .any(|(path, bytes)| *bytes > 0 && path.to_string_lossy().ends_with(suffix))
        }),
        "The built {tool} index is missing one of its {} files.",
        number_word(files.len())
    );
    ensure!(
        listing(&saved).ok().as_ref() == Some(&expected),
        "nf-core's saved {tool} index doesn't match the work folder's yet."
    );
    let at = folder(pipeline, release);
    sources::with_release_lock(release, check, || {
        if kept(pipeline, release, genome, annotation).is_some() {
            // A continued run saves reused steps' files into the results
            // again: the index is kept already, so that copy goes.
            fs::remove_dir_all(&saved)?;
            return Ok(at.clone());
        }
        ensure!(
            !at.exists(),
            "{} already exists and isn't a {tool} index Sandhill kept.",
            at.display()
        );
        let temporary = release.join(format!(".building-{}", pipeline.index_name()));
        if temporary.exists() {
            fs::remove_dir_all(&temporary)?;
        }
        fs::create_dir(&temporary)?;
        let index = temporary.join("index");
        let result = (|| -> Result<()> {
            if fs::rename(&saved, &index).is_err() {
                copy_tree(&saved, &index, check)?;
            }
            ensure!(
                listing(&index)? == expected,
                "The kept {tool} index doesn't match the one the run built."
            );
            let receipt = Receipt {
                reference: reference.clone(),
                star_version: pipeline.pin().star_version.clone(),
                bwa_version: pipeline.pin().bwa_version.clone(),
                bowtie2_version: pipeline.pin().bowtie2_version.clone(),
                pipeline: pipeline.pin().label(),
                commit: pipeline.pin().commit.clone(),
                genome: genome.clone(),
                annotation: annotation.clone(),
                built_on: record::today(),
                built_by: if pipeline.index.names_builder {
                    crate::quick::guided::read(project)
                        .ok()
                        .map(|record| record.name)
                } else {
                    None
                },
                bytes: reference::bytes(&index)?,
                index_identity: record::directory_identity(&index)
                    .with_context(|| format!("Couldn't identify the kept {tool} index."))?,
                build_seconds,
            };
            crate::files::write_atomic(
                &temporary.join(pipeline.index.receipt),
                &serde_json::to_vec_pretty(&receipt)?,
            )?;
            fs::rename(&temporary, &at)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(&temporary);
        }
        result?;
        if saved.exists() {
            // Copied across disks: the results' copy is no longer needed.
            fs::remove_dir_all(&saved)?;
        }
        Ok(at.clone())
    })
}

fn copy_tree(from: &Path, to: &Path, check: &dyn Fn() -> Result<()>) -> Result<()> {
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        check()?;
        let entry = entry?;
        let target = to.join(entry.file_name());
        if fs::metadata(entry.path())?.is_dir() {
            copy_tree(&entry.path(), &target, check)?;
        } else {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// Every kept STAR index under the reference folders.
pub(crate) fn list(record_path: &Path) -> Result<Vec<PipelineStarIndexEntry>> {
    let mut entries = Vec::new();
    for root in sources::roots(record_path)? {
        let Ok(releases) = fs::read_dir(&root) else {
            continue;
        };
        for release in releases.flatten().map(|entry| entry.path()) {
            if !sources::managed(&release) {
                continue;
            }
            for entry in fs::read_dir(&release)?.flatten() {
                let path = entry.path();
                let Some((pipeline, saved)) = kept_receipt(&path) else {
                    continue;
                };
                let tool = pipeline.index.tool;
                entries.push(PipelineStarIndexEntry {
                    in_use: usage_lease(&path, false).is_err(),
                    bytes: reference::bytes(&path.join("index")).unwrap_or(saved.bytes),
                    folder: path.to_string_lossy().into_owned(),
                    tool: if tool == "STAR" {
                        String::new()
                    } else {
                        tool.into()
                    },
                    star_version: match tool {
                        "BWA" => saved.bwa_version,
                        "Bowtie2" => saved.bowtie2_version,
                        _ => saved.star_version,
                    },
                    pipeline: saved.pipeline,
                    built_on: saved.built_on,
                    reference: saved.reference,
                    analyses: Vec::new(),
                });
            }
        }
    }
    entries.sort_by(|a, b| a.folder.cmp(&b.folder));
    Ok(entries)
}

/// A kept index's receipt and the record of a pipeline that keeps it:
/// STAR's, the BWA index ATAC-seq and ChIP-seq share, or CUT&RUN's and
/// CUT&Tag's Bowtie2 index.
fn kept_receipt(folder: &Path) -> Option<(&'static Pipeline, Receipt)> {
    receipt(&RNASEQ, folder)
        .map(|saved| (&RNASEQ, saved))
        .or_else(|| receipt(&ATACSEQ, folder).map(|saved| (&ATACSEQ, saved)))
        .or_else(|| receipt(&CUTANDRUN, folder).map(|saved| (&CUTANDRUN, saved)))
}

/// Removes an idle kept index; the release's checked downloads go too
/// when it was the last index there.
pub(crate) fn remove(record_path: &Path, folder: &Path) -> Result<()> {
    let release = folder.parent().context("The index has moved.")?;
    ensure!(
        sources::roots(record_path)?
            .iter()
            .any(|root| release.parent() == Some(root.as_path()))
            && release.canonicalize()? == release
            && folder.canonicalize()? == folder
            && sources::managed(release),
        "This is not an index Sandhill kept."
    );
    let (pipeline, saved) = kept_receipt(folder).context("This is not an index Sandhill kept.")?;
    let tool = pipeline.index.tool;
    ensure!(
        record::directory_identity(&folder.join("index")).as_deref()
            == Some(saved.index_identity.as_str()),
        "The {tool} index has changed since Sandhill kept it."
    );
    let _lease = usage_lease(folder, false)
        .with_context(|| format!("A pipeline run is using this {tool} index."))?;
    let _builder = build_lock(pipeline, release, false)
        .with_context(|| format!("A pipeline run is building a {tool} index here."))?;
    fs::remove_dir_all(folder)?;
    sources::remove_unused_sources(release)
}
