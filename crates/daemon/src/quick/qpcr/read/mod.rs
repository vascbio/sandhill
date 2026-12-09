//! The readers: each machine's export read into plates of wells exactly as
//! the file holds them, as phase 0 found real files to be
//! (`docs/design/western-qpcr-plan.md`, "Phase 0: the measured trial" and
//! its changes 1 to 6). The person's changes are applied elsewhere
//! (`super::record`), on top of what these return; nothing here guesses a
//! Cq or drops a well.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use sandhill_proto::{QpcrLayout, QpcrPlate, QpcrTableAnswer, QpcrWell};

/// The layout of a file, by its name and first bytes; none for a file that
/// isn't an export Sandhill reads.
pub(crate) fn sniff(_path: &Path) -> Option<QpcrLayout> {
    None
}

/// Why a file Sandhill knows but doesn't read is set aside (a machine's
/// own run file, a CFX file other than Cq Results), with how to export
/// from that machine's software; none for files to ignore quietly.
pub(crate) fn aside_reason(_path: &Path) -> Option<String> {
    None
}

/// CFX: the Melt Curve Peak Results file beside a Quantification Cq
/// Results file, paired by their shared name before " - ".
pub(crate) fn cfx_melt_partner(_cq_results: &Path) -> Option<PathBuf> {
    None
}

/// Reads one export into its plates: one for a file, one for each sheet
/// that holds a plate. `file` is the name the plates carry (`data/…`);
/// `melt` is CFX's Melt Curve Peak Results. A plain table's plate carries
/// its columns and Sandhill's guess, and wells read with that guess.
pub(crate) fn read(
    _path: &Path,
    _layout: QpcrLayout,
    _file: &str,
    _melt: Option<&Path>,
) -> Result<Vec<QpcrPlate>> {
    bail!("Reading RT-qPCR exports isn't built yet.")
}

/// A plain table's wells, read with these columns: the guess, or the
/// person's answer. A wide table's replicate columns wait for Q1055's
/// answer: without it, no wells.
pub(crate) fn table_wells(
    _path: &Path,
    _sheet: Option<&str>,
    _answer: &QpcrTableAnswer,
) -> Result<Vec<QpcrWell>> {
    bail!("Reading RT-qPCR tables isn't built yet.")
}

/// `A01`, `a1` and `A1` are `A1`; none for a name that isn't a well.
pub(crate) fn well_name(_text: &str) -> Option<String> {
    None
}
