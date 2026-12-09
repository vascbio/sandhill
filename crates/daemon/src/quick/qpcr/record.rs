//! The RT-qPCR record: found, made, read again and saved step by step.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use sandhill_proto::*;

pub(crate) fn find(_folder: &Path) -> Result<QpcrFound> {
    bail!("not built yet")
}

pub(crate) fn create(_parent: &str, _name: &str, _root: &Path) -> Result<PathBuf> {
    bail!("not built yet")
}

pub(crate) fn read_project(_project: &Path) -> Result<GuidedQpcr> {
    bail!("not built yet")
}

pub(crate) fn save_plates(
    _project: &Path,
    _expected: u64,
    _edits: QpcrEdits,
    _confirm: bool,
) -> Result<GuidedQpcr> {
    bail!("not built yet")
}

pub(crate) fn save_targets(
    _project: &Path,
    _expected: u64,
    _targets: Vec<QpcrTargetChoice>,
) -> Result<GuidedQpcr> {
    bail!("not built yet")
}

pub(crate) fn save_samples(
    _project: &Path,
    _expected: u64,
    _samples: ImageSamples,
) -> Result<GuidedQpcr> {
    bail!("not built yet")
}

pub(crate) fn save_wells(
    _project: &Path,
    _expected: u64,
    _left_out: Vec<QpcrLeftOut>,
    _confirm: bool,
) -> Result<GuidedQpcr> {
    bail!("not built yet")
}
