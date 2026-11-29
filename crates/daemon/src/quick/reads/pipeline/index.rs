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

use super::{Assay, PIN};
use crate::quick::reads::reference::{self, pipeline as sources};
use crate::quick::record;

/// About 30 GB on disk and an hour on 16 cores for human (estimates until
/// a real run measures them).
pub(crate) const BUILD_BYTES: u64 = 32_000_000_000;
pub(crate) const BUILD_SECONDS: u64 = 3600;
pub(crate) const BWA_BUILD_BYTES: u64 = 6_000_000_000;
pub(crate) const BWA_BUILD_SECONDS: u64 = 5400;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Receipt {
    pub reference: ReadsReferenceUsed,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub star_version: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub bwa_version: String,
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

impl Assay {
    pub(super) fn index_tool(self) -> &'static str {
        match self {
            Self::Rna => "STAR",
            Self::Atac => "BWA",
        }
    }

    pub(super) fn index_dir(self) -> &'static str {
        match self {
            Self::Rna => "star",
            Self::Atac => "bwa",
        }
    }

    pub(super) fn index_version(self) -> &'static str {
        match self {
            Self::Rna => &self.pin().star_version,
            Self::Atac => &self.pin().bwa_version,
        }
    }

    pub(super) fn index_name(self) -> String {
        format!(
            "{}-{}-{}-{}",
            self.index_dir(),
            self.index_version(),
            self.pin().name.trim_start_matches("nf-core/"),
            self.pin().release,
        )
    }

    pub(super) fn index_receipt(self) -> &'static str {
        match self {
            Self::Rna => sources::STAR_RECEIPT,
            Self::Atac => sources::BWA_RECEIPT,
        }
    }
}

pub(super) fn folder(assay: Assay, release: &Path) -> PathBuf {
    release.join(assay.index_name())
}

fn build_lock_path(assay: Assay, release: &Path) -> PathBuf {
    release.join(format!(".{}-build.lock", assay.index_name()))
}

fn usage_lock_path(folder: &Path) -> PathBuf {
    let name = folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    folder.with_file_name(format!(".{name}.lock"))
}

/// The lock a run holds while it builds the index, until it is kept.
pub(super) fn build_lock(assay: Assay, release: &Path, wait: bool) -> io::Result<File> {
    sources::lock(&build_lock_path(assay, release), wait, false)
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
pub(super) fn builder(assay: Assay, release: &Path) -> Option<Builder> {
    let held = release.is_dir()
        && build_lock(assay, release, false)
            .is_err_and(|error| error.kind() == std::io::ErrorKind::WouldBlock);
    if !held {
        return None;
    }
    serde_json::from_slice(&fs::read(build_lock_path(assay, release)).ok()?).ok()
}

/// A run's shared lease on a kept index; removal takes it alone.
pub(crate) fn usage_lease(folder: &Path, shared: bool) -> io::Result<File> {
    sources::lock(&usage_lock_path(folder), shared, shared)
}

pub(super) fn receipt(assay: Assay, folder: &Path) -> Option<Receipt> {
    let meta = fs::symlink_metadata(folder).ok()?;
    if !meta.is_dir() {
        return None;
    }
    serde_json::from_slice(&fs::read(folder.join(assay.index_receipt())).ok()?).ok()
}

fn same_file(left: &ReadsReferenceFile, right: &ReadsReferenceFile) -> bool {
    left.name == right.name && left.md5 == right.md5 && left.sha256 == right.sha256
}

/// A kept index made from these exact files, still as Sandhill left it.
pub(super) fn kept(
    assay: Assay,
    release: &Path,
    genome: &ReadsReferenceFile,
    annotation: &ReadsReferenceFile,
) -> Option<Receipt> {
    let at = folder(assay, release);
    let saved = receipt(assay, &at)?;
    (saved.star_version == assay.pin().star_version
        && saved.bwa_version == assay.pin().bwa_version
        && (assay == Assay::Rna || saved.commit == assay.pin().commit)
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
    let found = status_for(Assay::Rna, release, genome, annotation);
    PipelineStarIndex {
        state: found.state,
        folder: found.folder,
        star_version: PIN.star_version.clone(),
        bytes: found.bytes,
        built_on: found.built_on,
        build_bytes: found.build_bytes,
        build_seconds: found.build_seconds,
        builder: found.builder,
    }
}

pub(super) fn status_for(
    assay: Assay,
    release: &Path,
    genome: &ReadsReferenceFile,
    annotation: &ReadsReferenceFile,
) -> sandhill_proto::PipelineBwaIndex {
    let at = folder(assay, release);
    let saved = kept(assay, release, genome, annotation);
    let held = release.is_dir()
        && build_lock(assay, release, false)
            .is_err_and(|error| error.kind() == std::io::ErrorKind::WouldBlock);
    let builder = held.then(|| builder(assay, release)).flatten();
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
        version: assay.index_version().into(),
        bytes: saved.as_ref().map(|saved| saved.bytes),
        built_on: saved.as_ref().map(|saved| saved.built_on.clone()),
        built_by: saved.and_then(|saved| saved.built_by),
        build_bytes: if state == PipelineStarIndexState::Kept {
            0
        } else if assay == Assay::Rna {
            BUILD_BYTES
        } else {
            BWA_BUILD_BYTES
        },
        build_seconds: if state == PipelineStarIndexState::Kept {
            0
        } else if assay == Assay::Rna {
            BUILD_SECONDS
        } else {
            BWA_BUILD_SECONDS
        },
        builder_started_at: builder.as_ref().and_then(|builder| builder.started_at),
        builder: builder.map(|builder| builder.name),
    }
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
pub(super) fn saved_copy(assay: Assay, project: &Path) -> PathBuf {
    project
        .join(PIPELINE_RESULTS)
        .join("genome/index")
        .join(assay.index_dir())
}

pub(super) fn published(assay: Assay, project: &Path, built: &Path) -> bool {
    let Ok(expected) = listing(built) else {
        return false;
    };
    !expected.is_empty()
        && listing(&saved_copy(assay, project)).is_ok_and(|saved| saved == expected)
}

/// Moves the saved index into the release folder once it matches the work
/// folder's: renamed on the same disk, copied across disks.
#[allow(clippy::too_many_arguments)]
pub(super) fn keep(
    assay: Assay,
    project: &Path,
    release: &Path,
    built: &Path,
    reference: &ReadsReferenceUsed,
    genome: &ReadsReferenceFile,
    annotation: &ReadsReferenceFile,
    build_seconds: Option<u64>,
    check: &dyn Fn() -> Result<()>,
) -> Result<PathBuf> {
    let tool = assay.index_tool();
    let saved = saved_copy(assay, project);
    let expected = listing(built)
        .with_context(|| format!("The {tool} index in the work folder can't be read."))?;
    ensure!(!expected.is_empty(), "The built {tool} index is empty.");
    if assay == Assay::Atac {
        ensure!(
            [".amb", ".ann", ".bwt", ".pac", ".sa"]
                .into_iter()
                .all(|suffix| {
                    expected
                        .iter()
                        .any(|(path, bytes)| *bytes > 0 && path.to_string_lossy().ends_with(suffix))
                }),
            "The built BWA index is missing one of its five files."
        );
    }
    ensure!(
        listing(&saved).ok().as_ref() == Some(&expected),
        "nf-core's saved {tool} index doesn't match the work folder's yet."
    );
    let at = folder(assay, release);
    sources::with_release_lock(release, check, || {
        if kept(assay, release, genome, annotation).is_some() {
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
        let temporary = release.join(format!(".building-{}", assay.index_name()));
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
                star_version: assay.pin().star_version.clone(),
                bwa_version: assay.pin().bwa_version.clone(),
                pipeline: assay.pin().label(),
                commit: assay.pin().commit.clone(),
                genome: genome.clone(),
                annotation: annotation.clone(),
                built_on: record::today(),
                built_by: if assay == Assay::Atac {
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
                &temporary.join(assay.index_receipt()),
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
                let Some(saved) = receipt(Assay::Rna, &path) else {
                    continue;
                };
                entries.push(PipelineStarIndexEntry {
                    in_use: usage_lease(&path, false).is_err(),
                    bytes: reference::bytes(&path.join("index")).unwrap_or(saved.bytes),
                    folder: path.to_string_lossy().into_owned(),
                    star_version: saved.star_version,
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

/// Removes an idle kept index; the release's checked downloads go too
/// when it was the last index there.
pub(crate) fn remove(record_path: &Path, folder: &Path) -> Result<()> {
    let release = folder.parent().context("The STAR index has moved.")?;
    ensure!(
        sources::roots(record_path)?
            .iter()
            .any(|root| release.parent() == Some(root.as_path()))
            && release.canonicalize()? == release
            && folder.canonicalize()? == folder
            && sources::managed(release),
        "This is not a STAR index Sandhill kept."
    );
    let saved = receipt(Assay::Rna, folder).context("This is not a STAR index Sandhill kept.")?;
    ensure!(
        record::directory_identity(&folder.join("index")).as_deref()
            == Some(saved.index_identity.as_str()),
        "The STAR index has changed since Sandhill kept it."
    );
    let _lease =
        usage_lease(folder, false).context("A full pipeline run is using this STAR index.")?;
    let _builder = build_lock(Assay::Rna, release, false)
        .context("A full pipeline run is building a STAR index here.")?;
    fs::remove_dir_all(folder)?;
    sources::remove_unused_sources(release)
}
