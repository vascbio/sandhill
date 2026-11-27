//! Use the pin's conda-forge OpenMP in wheels that ship a private copy.

use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct SharedOpenmp {
    pub package: String,
    pub provider: String,
    runtime: PathBuf,
    link: PathBuf,
    // PyPI offers two manylinux builds. Pip chooses the one for the host.
    wheel_files: Vec<PathBuf>,
}

impl SharedOpenmp {
    fn wheel_library(&self, root: &Path) -> Result<PathBuf> {
        let mut found = None;
        for path in &self.wheel_files {
            let path = root.join(path);
            match path.symlink_metadata() {
                Ok(_) => {
                    ensure!(
                        found.is_none(),
                        "More than one OpenMP file was found in {}.",
                        self.package
                    );
                    found = Some(path);
                }
                Err(error) if error.kind() == ErrorKind::NotFound => (),
                Err(error) => return Err(error.into()),
            }
        }
        found.with_context(|| format!("The OpenMP file in {} is missing.", self.package))
    }

    fn paths(&self, prefix: &Path) -> Result<(PathBuf, PathBuf)> {
        let root = prefix.canonicalize()?;
        let library = self.wheel_library(&root)?;
        let parent = library
            .parent()
            .context("The wheel's OpenMP folder is missing.")?;
        ensure!(
            parent.canonicalize()? == parent,
            "The wheel's OpenMP folder must be inside sandhill-omicverse."
        );
        let shared = root.join(&self.runtime).canonicalize()?;
        ensure!(
            shared.starts_with(root.join("lib")) && shared.is_file(),
            "The shared OpenMP library must be inside sandhill-omicverse."
        );
        ensure!(
            parent.join(&self.link).canonicalize()? == shared,
            "The OpenMP link must point to the environment's library."
        );
        Ok((library, shared))
    }

    pub fn check(&self, prefix: &Path) -> Result<()> {
        let (library, shared) = self.paths(prefix)?;
        ensure!(
            fs::read_link(&library).is_ok_and(|link| link == self.link)
                && library.canonicalize()? == shared,
            "{} needs to use the OpenMP library from conda-forge's {}.",
            self.package,
            self.provider
        );
        Ok(())
    }

    /// Only after the approved pip install, in the prefix Sandhill owns.
    pub fn link(&self, prefix: &Path) -> Result<()> {
        let (library, _) = self.paths(prefix)?;
        if fs::read_link(&library).is_ok_and(|link| link == self.link) {
            return Ok(());
        }
        ensure!(
            library.symlink_metadata()?.is_file(),
            "The wheel did not install a regular OpenMP library for {}.",
            self.package
        );
        let parent = library
            .parent()
            .context("The wheel's OpenMP folder is missing.")?;
        let stage = tempfile::Builder::new()
            .prefix(".sandhill-openmp-")
            .tempdir_in(parent)?;
        let link = stage.path().join("openmp");
        symlink(&self.link, &link)?;
        fs::rename(link, library)?;
        Ok(())
    }
}
