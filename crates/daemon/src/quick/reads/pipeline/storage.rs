//! The full pipeline's rows in Sandhill's Files: kept STAR indexes, the
//! tools' images beside the references, and Nextflow's copy of the
//! pipeline with its plugins. Each is listed with its size and removed
//! only when asked in its row and no run uses it.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use sandhill_proto::{PipelineStorage, PipelineStorageFolder, PipelineStorageItem};

use super::{index, plan};
use crate::quick::reads::reference;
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
    })
}

/// Nextflow's copy of the pipelines and its plugins, in Sandhill's folder.
fn pipelines_folder() -> Result<PathBuf> {
    Ok(plan::nextflow_home(&NEXTFLOW.environment()?))
}

/// `running` says whether a full pipeline job runs on this device.
pub(crate) fn list(record: &Path, running: bool) -> Result<PipelineStorage> {
    Ok(PipelineStorage {
        star_indexes: index::list(record)?,
        images: folder_row(&plan::images_folder(record)?, running),
        pipelines: folder_row(&pipelines_folder()?, running),
    })
}

pub(crate) fn remove(record: &Path, item: &PipelineStorageItem, running: bool) -> Result<()> {
    match item {
        PipelineStorageItem::StarIndex { folder } => index::remove(record, Path::new(folder)),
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
