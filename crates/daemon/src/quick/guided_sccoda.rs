//! The optional scCODA packages and the pinned environments that asked for them.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::{Result, ensure};
use sandhill_proto::GuidedPythonMeasurements;
use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct Lock {
    pub conda: Vec<String>,
    pub pip: Vec<String>,
    pub platforms: BTreeMap<String, GuidedPythonMeasurements>,
}

pub(super) static LOCK: LazyLock<Lock> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../assets/quick/sandhill-sccoda.json"))
        .expect("the shipped scCODA add-on package list")
});

fn marker(prefix: &Path) -> PathBuf {
    prefix.join("conda-meta/.sandhill-sccoda")
}

pub(super) fn requested(prefix: &Path) -> bool {
    marker(prefix)
        .symlink_metadata()
        .is_ok_and(|metadata| metadata.is_file())
}

/// Keep the choice even if an approved install is interrupted or a package is removed.
pub(super) fn record_choice(prefix: &Path) -> Result<()> {
    let path = marker(prefix);
    if let Ok(metadata) = path.symlink_metadata() {
        ensure!(
            metadata.is_file(),
            "The scCODA add-on record is not a regular file."
        );
        return Ok(());
    }
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    Ok(())
}
