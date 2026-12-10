//! The full pipeline's rows in Sandhill's Files: kept STAR indexes, the
//! tools' images beside the references, and Nextflow's copy of the
//! pipeline with its plugins. Each is listed with its size and removed
//! only when asked in its row and no run uses it.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    PipelineGeneFileEntry, PipelineStorage, PipelineStorageFolder, PipelineStorageItem,
    PipelineWorkFolderEntry, SIGNAL_GENE_DIR,
};

use super::events::read_progress;
use super::{atac_guide, index, outputs, plan};
use crate::quick::reads::reference::{self, pipeline as sources};
use crate::quick::reads::tools::NEXTFLOW;

fn folder_row(folder: &Path, in_use: bool) -> Option<PipelineStorageFolder> {
    let meta = fs::symlink_metadata(folder).ok()?;
    if !meta.is_dir() {
        return None;
    }
    let files = fs::read_dir(folder).map_or(0, |entries| entries.count());
    Some(PipelineStorageFolder {
        folder: folder.to_string_lossy().into_owned(),
        bytes: reference::bytes(folder).unwrap_or(0),
        files,
        in_use,
        analyses: Vec::new(),
        releases: Vec::new(),
    })
}

/// "nf-core/cutandrun 3.3.0dev": a pinned pipeline as the rows name it.
fn release_of(pipeline: &super::nf_core::Pipeline) -> String {
    let pin = pipeline.pin();
    format!("{} {}", pin.name, pin.release)
}

/// The pinned pipelines Nextflow has fetched into its folder, in
/// Sandhill's order (each under `assets/<repository>`).
fn fetched(nextflow_home: &Path) -> Vec<String> {
    super::nf_core::ALL
        .iter()
        .filter(|pipeline| {
            nextflow_home
                .join("assets")
                .join(pipeline.pin().repository())
                .join(".git")
                .is_dir()
        })
        .map(|pipeline| release_of(pipeline))
        .collect()
}

/// Nextflow's copy of the pipelines and its plugins, in Sandhill's folder.
fn pipelines_folder() -> Result<PathBuf> {
    Ok(plan::nextflow_home(&NEXTFLOW.environment()?))
}

/// `running` says whether a full pipeline job runs on this device.
pub(crate) fn list(record: &Path, running: bool) -> Result<PipelineStorage> {
    let work_folders = outputs::outside_work_folders(record)?
        .into_iter()
        .map(|(folder, project)| PipelineWorkFolderEntry {
            name: crate::quick::guided::read(&project).ok().map(|a| a.name),
            bytes: folder
                .is_dir()
                .then(|| read_progress(&project).ok()?.work_bytes)
                .flatten(),
            in_use: project.join(".sandhill").is_dir() && super::try_lock(&project).is_err(),
            folder: folder.to_string_lossy().into_owned(),
            project: project.to_string_lossy().into_owned(),
        })
        .collect();
    Ok(PipelineStorage {
        star_indexes: index::list(record)?,
        images: folder_row(&plan::images_folder(record)?, running),
        pipelines: folder_row(&pipelines_folder()?, running).map(|mut row| {
            row.releases = fetched(Path::new(&row.folder));
            row
        }),
        work_folders,
        gene_files: gene_files(record)?,
    })
}

/// The Signal tab's gene files kept in the managed releases
/// (`docs/design/done/genome-browser-plan.md`, section 7): each with its
/// receipt, its size and whether it is being made now.
fn gene_files(record: &Path) -> Result<Vec<PipelineGeneFileEntry>> {
    let mut entries = Vec::new();
    for root in sources::roots(record)? {
        let Ok(releases) = fs::read_dir(&root) else {
            continue;
        };
        for release in releases.flatten().map(|entry| entry.path()) {
            if !sources::managed(&release) {
                continue;
            }
            let folder = release.join(SIGNAL_GENE_DIR);
            let file = folder.join(crate::signal::genes::FILE);
            let (Some(saved), Ok(meta)) = (atac_guide::receipt(&folder), fs::metadata(&file))
            else {
                continue;
            };
            entries.push(PipelineGeneFileEntry {
                folder: folder.to_string_lossy().into_owned(),
                label: crate::signal::kept::label_of_annotation(&saved.annotation),
                bytes: meta.len(),
                built_on: saved.built_on,
                making: atac_guide::gene_table_lock_now(&folder).is_err(),
                analyses: Vec::new(),
            });
        }
    }
    entries.sort_by(|a, b| a.folder.cmp(&b.folder));
    Ok(entries)
}

/// Notes an ATAC-seq analysis among its gene file's users.
fn note_gene_file_user(list: &mut PipelineStorage, project: &Path, name: &str) {
    let Ok(place) = crate::signal::kept::place(project) else {
        return;
    };
    // The rows' folders are under the canonical reference folder.
    let folder = place.folder.canonicalize().unwrap_or(place.folder);
    let folder = folder.to_string_lossy();
    if let Some(entry) = list.gene_files.iter_mut().find(|e| e.folder == folder) {
        entry.analyses.push(sandhill_proto::ReadsReferenceAnalysis {
            project: project.to_string_lossy().into_owned(),
            name: name.to_owned(),
            counting: false,
        });
    }
}

/// Removes a kept gene file: its file and receipt, and the folder once
/// empty. Refused while it is being made.
fn remove_gene_file(record: &Path, folder: &Path) -> Result<()> {
    let release = folder.parent().context("The gene file has moved.")?;
    ensure!(
        folder
            .file_name()
            .is_some_and(|name| name == SIGNAL_GENE_DIR)
            && sources::roots(record)?
                .iter()
                .any(|root| release.parent() == Some(root.as_path()))
            && sources::managed(release)
            && release.canonicalize()? == release
            && folder.canonicalize()? == folder,
        "This isn't a gene file Sandhill kept."
    );
    atac_guide::receipt(folder).context("This isn't a gene file Sandhill kept.")?;
    let _lock = atac_guide::gene_table_lock_now(folder)
        .ok()
        .context("Sandhill is making this gene file now. Remove it once it is made.")?;
    let file = folder.join(crate::signal::genes::FILE);
    for path in [
        file.clone(),
        folder.join(sandhill_proto::ATAC_GENE_TABLE_RECEIPT),
    ] {
        if path.is_file() {
            fs::remove_file(&path)
                .with_context(|| format!("Couldn't remove {}.", path.display()))?;
        }
    }
    let _ = fs::remove_dir(folder);
    crate::signal::kept::forget(&file);
    Ok(())
}

/// Notes an analysis among the rows' users ("used by …"): every full
/// pipeline run uses Nextflow's copy of the pipeline, a run with Apptainer
/// or Singularity uses the images here (Docker keeps its own), and a run
/// uses the STAR index it built or was given.
pub(crate) fn note_user(list: &mut PipelineStorage, project: &Path, counting: bool) {
    let Ok(analysis) = crate::quick::guided::read(project) else {
        return;
    };
    if analysis.kind.peaks() {
        note_gene_file_user(list, project, &analysis.name);
    }
    let work = super::work(project).ok();
    let record = analysis
        .reads
        .as_ref()
        .and_then(|reads| reads.pipeline.as_ref());
    if work.is_none() && record.is_none() {
        return;
    }
    let user = sandhill_proto::ReadsReferenceAnalysis {
        project: project.to_string_lossy().into_owned(),
        name: analysis.name.clone(),
        counting,
    };
    if let Some(row) = &mut list.pipelines {
        row.analyses.push(user.clone());
    }
    let images = work
        .as_ref()
        .and_then(|work| work.images.as_ref())
        .map(|folder| folder.to_string_lossy().into_owned());
    if let Some(row) = list
        .images
        .as_mut()
        .filter(|row| images.as_deref() == Some(row.folder.as_str()))
    {
        row.analyses.push(user.clone());
        // The images serve the pipeline this analysis runs.
        let pipeline = work
            .as_ref()
            .map(|work| release_of(work.pipeline()))
            .or_else(|| record.map(|record| format!("{} {}", record.name, record.release)));
        if let Some(pipeline) = pipeline
            && !row.releases.contains(&pipeline)
        {
            row.releases.push(pipeline);
        }
    }
    let star = record
        .and_then(|record| record.star_index.clone())
        .or_else(|| record.and_then(|record| record.atac.as_ref()?.bwa_index.clone()))
        .or_else(|| {
            work.and_then(|work| match work.star {
                super::StarUse::Use { folder } => Some(folder),
                super::StarUse::Build => None,
            })
        });
    if let Some(entry) =
        star.and_then(|star| list.star_indexes.iter_mut().find(|e| e.folder == star))
    {
        entry.in_use |= counting;
        entry.analyses.push(user);
    }
}

/// Removes a row; a work folder whose analysis is there goes by the delete
/// job instead (the server starts it).
pub(crate) fn remove(record: &Path, item: &PipelineStorageItem, running: bool) -> Result<()> {
    match item {
        PipelineStorageItem::WorkFolder { folder } => {
            let (folder, project) = outputs::outside_work_folders(record)?
                .into_iter()
                .find(|(listed, _)| listed == Path::new(folder))
                .context("This isn't a work folder Sandhill made.")?;
            outputs::remove_orphan(&folder, &project)
        }
        PipelineStorageItem::StarIndex { folder } => index::remove(record, Path::new(folder)),
        PipelineStorageItem::GeneFile { folder } => remove_gene_file(record, Path::new(folder)),
        PipelineStorageItem::Images { folder } => {
            ensure!(!running, "A full pipeline run is using the images.");
            let expected = plan::images_folder(record)?;
            ensure!(
                Path::new(folder) == expected,
                "This isn't the images folder Sandhill uses."
            );
            remove_images(&expected)
        }
        PipelineStorageItem::Pipelines { folder } => {
            ensure!(
                !running,
                "A full pipeline run is using Nextflow's copy of the pipeline."
            );
            let expected = pipelines_folder()?;
            ensure!(
                Path::new(folder) == expected,
                "This isn't Nextflow's folder in Sandhill's folder."
            );
            if expected.is_dir() {
                fs::remove_dir_all(&expected)
                    .with_context(|| format!("Couldn't remove {}.", expected.display()))?;
            }
            Ok(())
        }
    }
}

/// Removes only the images Nextflow fetched for the pinned release.
fn remove_images(folder: &Path) -> Result<()> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let meta = fs::symlink_metadata(entry.path())?;
        if meta.is_file() && (name.ends_with(".img") || name.ends_with(".sif")) {
            fs::remove_file(entry.path())?;
        }
    }
    let _ = fs::remove_dir(folder);
    Ok(())
}

#[cfg(test)]
mod tests {
    /// Nextflow's folder names each pipeline it holds with its pinned
    /// version, in Sandhill's order, not nf-core/rnaseq for every one.
    #[test]
    fn the_pipelines_row_names_each_fetched_pipeline_and_version() {
        let temporary = crate::quick::test_common::tempdir().unwrap();
        let home = temporary.path();
        assert!(super::fetched(home).is_empty());
        for pipeline in [
            &super::super::nf_core::CUTANDRUN,
            &super::super::nf_core::CHIPSEQ,
        ] {
            std::fs::create_dir_all(
                home.join("assets")
                    .join(pipeline.pin().repository())
                    .join(".git"),
            )
            .unwrap();
        }
        let chip = super::super::nf_core::CHIPSEQ.pin();
        let cut = super::super::nf_core::CUTANDRUN.pin();
        assert_eq!(
            super::fetched(home),
            [
                format!("{} {}", chip.name, chip.release),
                format!("{} {}", cut.name, cut.release),
            ]
        );
        assert_eq!(super::fetched(home)[1], "nf-core/cutandrun 3.3.0dev");
    }
}
