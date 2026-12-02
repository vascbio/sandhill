//! What a run leaves: the alignments (kept, listed with their size, and
//! deleted only when asked in their row) and the work folder (inside the
//! analysis, or on another disk chosen with Change… and remembered per
//! server; deleted by a job when asked, since hundreds of GB take minutes).

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    PIPELINE_FOLDER, PIPELINE_RESULTS, PipelineAlignments, PipelineDeleteKind, PipelineDeletePlan,
    PipelineOutputFile, PipelineOutputKind, PipelineWorkFolder, PipelineWorkFolders,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{Work, names, sample_of};
use crate::quick::reads::reference;

/// Marks a work folder Sandhill made outside an analysis, naming it.
const MARKER: &str = ".sandhill-pipeline-work";
const DELETING: &str = ".sandhill/pipeline/deleting";
const DELETE_PLAN: &str = ".sandhill/pipeline/delete.json";

#[derive(Default, Serialize, Deserialize)]
struct Choice {
    current: Option<PathBuf>,
}

fn prefs(record: &Path) -> PathBuf {
    record.with_file_name("pipeline-work-folders.json")
}

fn choice(record: &Path) -> Result<Choice> {
    match fs::read(prefs(record)) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Choice::default()),
        Err(error) => Err(error.into()),
    }
}

pub(crate) fn work_folders(record: &Path) -> Result<PipelineWorkFolders> {
    let current = choice(record)?.current;
    Ok(PipelineWorkFolders {
        free_bytes: current.as_deref().and_then(|path| {
            let dir = path.ancestors().find(|dir| dir.is_dir())?;
            crate::system::disk(dir).map(|disk| disk.available)
        }),
        folder: current.map(|path| path.to_string_lossy().into_owned()),
    })
}

/// Change… where new work folders go on this server; null puts them inside
/// each analysis. An analysis keeps the folder it was approved with.
pub(crate) fn set_work_folder(record: &Path, chosen: Option<&str>) -> Result<PipelineWorkFolders> {
    let current = chosen
        .map(|path| {
            let path = Path::new(path);
            ensure!(
                path.is_absolute() && !path.components().any(|c| c == Component::ParentDir),
                "Choose a full path for the work folders."
            );
            let existing = path
                .ancestors()
                .find(|dir| dir.exists())
                .context("Can't reach that folder.")?;
            ensure!(existing.is_dir(), "{} isn't a folder.", existing.display());
            ensure!(
                reference::writable(existing),
                "Sandhill can't write to {}.",
                existing.display()
            );
            let tail = path.strip_prefix(existing)?;
            let base = existing.canonicalize()?;
            Ok(if tail.as_os_str().is_empty() {
                base
            } else {
                base.join(tail)
            })
        })
        .transpose()?;
    crate::files::write_atomic(
        &prefs(record),
        &serde_json::to_vec_pretty(&Choice { current })?,
    )?;
    work_folders(record)
}

/// Work folders Sandhill made on another disk under the current choice:
/// each with the analysis its marker names.
pub(crate) fn outside_work_folders(record: &Path) -> Result<Vec<(PathBuf, PathBuf)>> {
    let Some(base) = choice(record)?.current else {
        return Ok(Vec::new());
    };
    let Ok(entries) = fs::read_dir(&base) else {
        return Ok(Vec::new());
    };
    Ok(entries
        .flatten()
        .filter_map(|entry| {
            let parent = entry.path();
            let project = fs::read_to_string(parent.join(MARKER)).ok()?;
            Some((parent.join("work"), PathBuf::from(project)))
        })
        .collect())
}

/// Removes a work folder whose analysis is gone, by its marker.
pub(crate) fn remove_orphan(folder: &Path, project: &Path) -> Result<()> {
    let parent = folder.parent().context("The work folder has no parent.")?;
    ensure!(
        fs::read_to_string(parent.join(MARKER)).is_ok_and(|text| Path::new(&text) == project),
        "{} doesn't carry Sandhill's marker.",
        parent.display()
    );
    ensure!(
        !project.join(".sandhill").exists(),
        "The analysis is still there."
    );
    if folder.is_dir() {
        fs::remove_dir_all(folder)?;
    }
    fs::remove_file(parent.join(MARKER))?;
    let _ = fs::remove_dir(parent);
    Ok(())
}

/// The work folder for a new approval of this analysis.
pub(crate) fn work_folder_for(project: &Path, record: &Path) -> Result<PathBuf> {
    Ok(match choice(record)?.current {
        Some(base) => {
            let name = project
                .file_name()
                .map(|name| name.to_string_lossy().replace(char::is_whitespace, "-"))
                .unwrap_or_else(|| "analysis".into());
            let digest = Sha256::digest(project.to_string_lossy().as_bytes());
            let id: String = digest.iter().take(4).map(|b| format!("{b:02x}")).collect();
            base.join(format!("{name}-{id}")).join("work")
        }
        None => project.join(PIPELINE_FOLDER).join("work"),
    })
}

pub(crate) fn inside(project: &Path, work_folder: &Path) -> bool {
    work_folder.ends_with(Path::new(PIPELINE_FOLDER).join("work"))
        && work_folder
            .parent()
            .and_then(Path::parent)
            .is_some_and(|root| same_project(root, project))
}

fn same_project(a: &Path, b: &Path) -> bool {
    a == b
        || a.canonicalize()
            .is_ok_and(|a| b.canonicalize().is_ok_and(|b| a == b))
}

/// Makes the work folder's parent outside the analysis, with Sandhill's
/// marker naming the analysis, so Delete never touches another folder.
pub(crate) fn prepare_work_folder(project: &Path, work_folder: &Path) -> Result<()> {
    if inside(project, work_folder) {
        fs::create_dir_all(work_folder)?;
        return Ok(());
    }
    let parent = work_folder
        .parent()
        .context("The work folder has no parent.")?;
    fs::create_dir_all(parent)?;
    let marker = parent.join(MARKER);
    match fs::read_to_string(&marker) {
        Ok(text) => ensure!(
            same_project(Path::new(&text), project),
            "{} belongs to another analysis.",
            parent.display()
        ),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            crate::files::write_atomic(&marker, project.to_string_lossy().as_bytes())?
        }
        Err(error) => return Err(error.into()),
    }
    fs::create_dir_all(work_folder)?;
    Ok(())
}

pub(crate) fn deleting(project: &Path) -> bool {
    project.join(DELETING).is_file()
}

/// The work folder's row; its size is the one measured when Nextflow
/// last ended, since walking hundreds of GB on every look would be slow.
pub(crate) fn work_folder_view(
    project: &Path,
    work: &Work,
    busy: bool,
    measured: Option<u64>,
) -> PipelineWorkFolder {
    PipelineWorkFolder {
        path: work.work_folder.to_string_lossy().into_owned(),
        bytes: measured.filter(|_| !busy && work.work_folder.is_dir()),
        inside_analysis: inside(project, &work.work_folder),
        deleting: deleting(project),
    }
}

fn out(project: &Path) -> PathBuf {
    project.join(PIPELINE_RESULTS).join("star_salmon")
}

/// One BAM per sample with its index, and the bigWig coverage files.
pub(crate) fn alignments(project: &Path, work: &Work) -> Option<PipelineAlignments> {
    if work.assay() == super::Assay::Atac {
        return super::atac_outputs::alignments(project, work);
    }
    let all = names(work);
    let folder = out(project);
    let mut files = Vec::new();
    let mut add = |dir: &Path, relative: &str| {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let kind = if name.ends_with(".markdup.sorted.bam") {
                PipelineOutputKind::Alignment
            } else if name.ends_with(".markdup.sorted.bam.bai")
                || name.ends_with(".markdup.sorted.bam.csi")
            {
                PipelineOutputKind::AlignmentIndex
            } else if name.ends_with(".bigWig") {
                PipelineOutputKind::Coverage
            } else {
                continue;
            };
            let Ok(meta) = fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let stem = name.split('.').next().unwrap_or(&name);
            files.push(PipelineOutputFile {
                path: format!("{relative}/{name}"),
                sample: sample_of(stem, &all).map(str::to_owned),
                kind,
                bytes: meta.len(),
            });
        }
    };
    add(&folder, &format!("{PIPELINE_RESULTS}/star_salmon"));
    add(
        &folder.join("bigwig"),
        &format!("{PIPELINE_RESULTS}/star_salmon/bigwig"),
    );
    if files.is_empty() {
        return None;
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Some(PipelineAlignments {
        folder: format!("{PIPELINE_RESULTS}/star_salmon"),
        bytes: files.iter().map(|file| file.bytes).sum(),
        files,
    })
}

/// What a Delete asked in its row removes.
pub(crate) fn delete_plan(
    project: &Path,
    work: &Work,
    kind: PipelineDeleteKind,
    counted: bool,
) -> Result<PipelineDeletePlan> {
    match kind {
        PipelineDeleteKind::Alignments => {
            let found = alignments(project, work).context("There are no alignments to delete.")?;
            Ok(PipelineDeletePlan {
                review: None,
                kind,
                paths: found
                    .files
                    .iter()
                    .map(|file| project.join(&file.path).to_string_lossy().into_owned())
                    .collect(),
                bytes: found.bytes,
                consequence: "Making them again means running the full pipeline again.".into(),
            })
        }
        PipelineDeleteKind::WorkFolder => {
            ensure!(
                work.work_folder.is_dir(),
                "The work folder is already gone."
            );
            let mut paths = vec![work.work_folder.to_string_lossy().into_owned()];
            let record = project.join(PIPELINE_FOLDER).join(".nextflow");
            if record.is_dir() {
                paths.push(record.to_string_lossy().into_owned());
            }
            Ok(PipelineDeletePlan {
                review: None,
                kind,
                bytes: reference::bytes(&work.work_folder)?,
                paths,
                consequence: if counted {
                    match work.assay() {
                        super::Assay::Rna => "Continue Counting won't be possible after this.",
                        super::Assay::Atac => {
                            "Continue Finding Peaks won't be possible after this."
                        }
                    }
                    .into()
                } else {
                    "The next start begins from the start.".into()
                },
            })
        }
    }
}

fn under(path: &Path, folder: &Path) -> bool {
    path.starts_with(folder) && path != folder
}

/// Deletes the reviewed alignments; they are plain files nf-core copied.
pub(crate) fn delete_alignments(project: &Path, plan: &PipelineDeletePlan) -> Result<()> {
    let work = super::work(project)?;
    let folder = if work.assay() == super::Assay::Atac {
        project.join(PIPELINE_RESULTS).join("bwa")
    } else {
        out(project)
    };
    for path in &plan.paths {
        let path = Path::new(path);
        ensure!(
            under(path, &folder) && fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file()),
            "{} isn't one of the pipeline's alignments.",
            path.display()
        );
        fs::remove_file(path)?;
    }
    Ok(())
}

/// Run by the delete job: removes the work folder and Nextflow's record of
/// it, only where Sandhill put them.
pub(crate) fn delete_work_folder(project: &Path, plan: &PipelineDeletePlan) -> Result<()> {
    let work = super::work(project)?;
    crate::files::write_atomic(&project.join(DELETING), b"")?;
    let result = (|| -> Result<()> {
        for path in &plan.paths {
            let path = Path::new(path);
            let record = project.join(PIPELINE_FOLDER).join(".nextflow");
            if path == record {
                if record.is_dir() {
                    fs::remove_dir_all(&record)?;
                }
                continue;
            }
            ensure!(
                path == work.work_folder,
                "{} isn't this analysis's work folder.",
                path.display()
            );
            if !inside(project, path) {
                let parent = path.parent().context("The work folder has no parent.")?;
                ensure!(
                    fs::read_to_string(parent.join(MARKER))
                        .is_ok_and(|text| same_project(Path::new(&text), project)),
                    "{} doesn't carry Sandhill's marker for this analysis.",
                    parent.display()
                );
            }
            println!("Deleting {}.", path.display());
            if path.is_dir() {
                fs::remove_dir_all(path)?;
            }
            if !inside(project, path)
                && let Some(parent) = path.parent()
            {
                let _ = fs::remove_file(parent.join(MARKER));
                let _ = fs::remove_dir(parent);
            }
        }
        super::events::event(project, "work_deleted", "", "")?;
        Ok(())
    })();
    let _ = fs::remove_file(project.join(DELETING));
    result
}

/// Clears a stale deleting mark left by a job that ended abruptly.
pub(crate) fn clear_deleting(project: &Path) {
    let _ = fs::remove_file(project.join(DELETING));
}

/// The delete job: Sandhill's own command, which checks the reviewed plan
/// again before it removes anything.
pub(crate) fn delete_launch(
    executable: &Path,
    project: &Path,
    plan: &PipelineDeletePlan,
    title: &str,
) -> Result<crate::terminal::Launch> {
    ensure!(
        plan.kind == PipelineDeleteKind::WorkFolder,
        "Only the work folder is deleted by a job."
    );
    crate::files::write_atomic(&project.join(DELETE_PLAN), &serde_json::to_vec(plan)?)?;
    Ok(crate::terminal::Launch {
        kind: sandhill_proto::TERMINAL_JOB.into(),
        title: title.into(),
        program: executable.to_path_buf(),
        args: vec![
            "pipeline-delete".into(),
            "--project".into(),
            project.to_string_lossy().into_owned(),
        ],
        env: Vec::new(),
        cwd: project.to_path_buf(),
        project: Some(project.to_string_lossy().into_owned()),
        options: Default::default(),
        size: None,
        job: None,
    })
}

/// Run by the delete job.
#[doc(hidden)]
pub fn delete_job(project: &Path) -> Result<()> {
    let plan: PipelineDeletePlan = serde_json::from_slice(
        &fs::read(project.join(DELETE_PLAN)).context("The reviewed delete is missing.")?,
    )?;
    let _lock = super::try_lock(project)?;
    let result = delete_work_folder(project, &plan);
    let _ = fs::remove_file(project.join(DELETE_PLAN));
    match &result {
        Ok(()) => println!("The work folder is deleted."),
        Err(error) => println!("{error:#}"),
    }
    result
}
