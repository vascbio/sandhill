//! Apptainer's and Singularity's cache and temporary files, kept on the
//! disk beside the finished images (Juanjose, 2026-12-08, Q1009) and
//! cleared after each run (Juanjose, 2026-12-09, Q1108): converting
//! nf-core/chipseq's images left 9.2 GB of layers there that no run reads
//! again.
//!
//! Two analyses may share one images folder. Each run holds the folder's
//! `.in-use` file while it may convert images, and only a run that ends
//! with no other holding it clears the cache, so a conversion in progress
//! is never taken from under the other run.

use std::fs::{self, File};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use sandhill_proto::PipelineContainerKind;

/// The cache and temporary files' folder beside the images.
pub(crate) fn folder(images: &Path, container: PipelineContainerKind) -> PathBuf {
    images.join(format!(".{}-scratch", container.profile()))
}

/// The two folders the run script points the container system at.
const PARTS: [&str; 2] = ["cache", "tmp"];

/// A run's hold on the scratch folder, from before it starts until it ends.
pub(super) struct InUse {
    file: File,
    folder: PathBuf,
}

/// Holds the scratch folder when the run's container system keeps one
/// beside its images. None for Docker, or without an images folder.
pub(super) fn hold(images: Option<&Path>, container: PipelineContainerKind) -> Option<InUse> {
    if !matches!(
        container,
        PipelineContainerKind::Apptainer | PipelineContainerKind::Singularity
    ) {
        return None;
    }
    let images = images.filter(|images| images.is_absolute())?;
    let folder = folder(images, container);
    fs::create_dir_all(&folder).ok()?;
    let file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(folder.join(".in-use"))
        .ok()?;
    // Waits only while another run is clearing the folder.
    file.lock_shared().ok()?;
    Some(InUse { file, folder })
}

impl InUse {
    /// Clears the cache and temporary files unless another run still holds
    /// the folder; that run clears them when it ends. Says how much it
    /// cleared in the run's log.
    pub(super) fn clear(self) {
        // A program another thread starts may hold a copy of a finished
        // run's lock for a moment, until it has started: ask a few times.
        let mut free = false;
        for _ in 0..10 {
            if self.file.try_lock().is_ok() {
                free = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        if !free {
            println!("Another run is using Apptainer's cache beside the images; it clears it.");
            return;
        }
        let mut cleared = 0;
        for part in PARTS {
            let path = self.folder.join(part);
            let Ok(meta) = path.symlink_metadata() else {
                continue;
            };
            if !meta.is_dir() {
                continue;
            }
            let bytes = crate::quick::reads::reference::bytes(&path).unwrap_or(0);
            if remove(&path).is_ok() {
                cleared += bytes;
            } else {
                println!("Apptainer's {part} folder beside the images couldn't be cleared.");
            }
        }
        if cleared > 0 {
            println!(
                "Cleared {} of Apptainer's leftover layers beside the images.",
                crate::quick::reads::plan::size(cleared)
            );
        }
    }
}

/// Removes a folder of the container system's own files. Unpacked layers
/// may hold folders without write permission, so those are opened up for
/// the owner and the removal tried again. Links are never followed.
fn remove(path: &Path) -> std::io::Result<()> {
    if fs::remove_dir_all(path).is_ok() {
        return Ok(());
    }
    open_up(path);
    fs::remove_dir_all(path)
}

fn open_up(path: &Path) {
    let Ok(meta) = path.symlink_metadata() else {
        return;
    };
    if !meta.is_dir() {
        return;
    }
    let _ = fs::set_permissions(
        path,
        fs::Permissions::from_mode(meta.permissions().mode() | 0o700),
    );
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            open_up(&entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(folder: &Path) {
        for part in PARTS {
            let inner = folder.join(part).join("blob/sha256");
            fs::create_dir_all(&inner).unwrap();
            fs::write(inner.join("layer"), vec![0u8; 4096]).unwrap();
        }
    }

    #[test]
    fn the_last_run_to_end_clears_the_layers_and_keeps_the_images() {
        let root = tempfile::tempdir().unwrap();
        let images = root.path().join("images");
        fs::create_dir_all(&images).unwrap();
        fs::write(images.join("bwa.img"), b"image").unwrap();
        let first = hold(Some(&images), PipelineContainerKind::Apptainer).unwrap();
        let second = hold(Some(&images), PipelineContainerKind::Apptainer).unwrap();
        let scratch = folder(&images, PipelineContainerKind::Apptainer);
        assert_eq!(scratch, images.join(".apptainer-scratch"));
        fill(&scratch);

        // Another run still converting: nothing is taken from under it.
        first.clear();
        assert!(scratch.join("cache/blob/sha256/layer").is_file());
        assert!(scratch.join("tmp/blob/sha256/layer").is_file());

        second.clear();
        assert!(!scratch.join("cache").exists());
        assert!(!scratch.join("tmp").exists());
        assert!(images.join("bwa.img").is_file());
        assert!(scratch.is_dir());
    }

    #[test]
    fn folders_without_write_permission_are_cleared_too() {
        let root = tempfile::tempdir().unwrap();
        let images = root.path().join("images");
        let run = hold(Some(&images), PipelineContainerKind::Singularity).unwrap();
        let scratch = folder(&images, PipelineContainerKind::Singularity);
        fill(&scratch);
        let locked = scratch.join("tmp/blob");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
        run.clear();
        assert!(!scratch.join("tmp").exists());
        assert!(!scratch.join("cache").exists());
    }

    #[test]
    fn a_link_in_the_scratch_folder_is_removed_not_followed() {
        let root = tempfile::tempdir().unwrap();
        let images = root.path().join("images");
        let elsewhere = root.path().join("results");
        fs::create_dir_all(&elsewhere).unwrap();
        fs::write(elsewhere.join("keep.txt"), b"keep").unwrap();
        let run = hold(Some(&images), PipelineContainerKind::Apptainer).unwrap();
        let scratch = folder(&images, PipelineContainerKind::Apptainer);
        fs::create_dir_all(scratch.join("cache")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, scratch.join("cache/results")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, scratch.join("tmp")).unwrap();
        run.clear();
        assert!(!scratch.join("cache").exists());
        assert!(scratch.join("tmp").symlink_metadata().is_ok());
        assert!(elsewhere.join("keep.txt").is_file());
    }

    #[test]
    fn docker_and_relative_folders_hold_nothing() {
        let root = tempfile::tempdir().unwrap();
        assert!(hold(Some(root.path()), PipelineContainerKind::Docker).is_none());
        assert!(hold(None, PipelineContainerKind::Apptainer).is_none());
        assert!(hold(Some(Path::new("images")), PipelineContainerKind::Apptainer).is_none());
    }
}
