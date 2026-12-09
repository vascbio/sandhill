//! The readers: each machine's export read into plates of wells exactly as
//! the file holds them, as phase 0 found real files to be
//! (`docs/design/western-qpcr-plan.md`, "Phase 0: the measured trial" and
//! its changes 1 to 6). The person's changes are applied elsewhere
//! (`super::record`), on top of what these return; nothing here guesses a
//! Cq or drops a well.

mod applied;
mod cfx;
mod columns;
pub(crate) mod curves;
mod lightcycler;
mod rdml;
mod swap;
mod table;
mod text;
mod values;

#[cfg(test)]
mod gates;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use sandhill_proto::{QpcrLayout, QpcrPlate, QpcrTableAnswer, QpcrWell};

/// CFX's other exports beside Cq Results: read through it, never alone.
const CFX_COMPANIONS: [&str; 10] = [
    "melt curve",
    "quantification summary",
    "quantification plate view",
    "quantification amplification",
    "end point results",
    "standard curve results",
    "gene expression results",
    "allelic discrimination",
    "run information",
    "quantification cq results",
];

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The layout of a file, by its name and first bytes; none for a file that
/// isn't an export Sandhill reads.
pub(crate) fn sniff(path: &Path) -> Option<QpcrLayout> {
    let name = file_name(path).to_ascii_lowercase();
    let ext = text::extension(path);
    if ext == "rdml" || ext == "xml" {
        return rdml::looks(path).then_some(QpcrLayout::Rdml);
    }
    if !(text::is_workbook(path) || text::is_text(path)) {
        return None;
    }
    if name.contains("quantification cq results") {
        return Some(QpcrLayout::Cfx);
    }
    if name.contains(" - ") && CFX_COMPANIONS.iter().any(|c| name.contains(c)) {
        return None;
    }
    let sheets = text::sheets(path).ok()?;
    detect(&sheets)
}

/// The layout of these sheets by their headings.
fn detect(sheets: &[text::Sheet]) -> Option<QpcrLayout> {
    for sheet in sheets {
        if cfx::header(sheet).is_some() {
            return Some(QpcrLayout::Cfx);
        }
        let results = applied::results_section(sheet);
        if let Some(head) = applied::header(&results) {
            return Some(if applied::is_v2(&results, &head) {
                QpcrLayout::QuantStudio2
            } else {
                QpcrLayout::AppliedBiosystems
            });
        }
        if lightcycler::header(sheet).is_some() {
            return Some(QpcrLayout::LightCycler);
        }
    }
    sheets
        .iter()
        .any(|sheet| table::guess(sheet, "").is_some())
        .then_some(QpcrLayout::Table)
}

/// Why a file Sandhill knows but doesn't read is set aside (a machine's
/// own run file, a CFX file other than Cq Results), with how to export
/// from that machine's software; none for files to ignore quietly.
pub(crate) fn aside_reason(path: &Path) -> Option<String> {
    let reason = match text::extension(path).as_str() {
        "pcrd" => {
            "CFX's own run file. In CFX Maestro or CFX Manager open it, export all data sheets, and add the Quantification Cq Results file it writes."
        }
        "eds" => {
            "An Applied Biosystems run file (QuantStudio, ViiA 7, StepOne). In its software open it, export the Results as .xlsx or .txt, and add that file."
        }
        "sds" => {
            "An older Applied Biosystems run file. In its software export the Results as .txt or .xls, and add that file."
        }
        "ixo" => {
            "The LightCycler 480's own run file. In its software export the Cp table as text, or the run as RDML, and add that file."
        }
        "lc96p" => {
            "The LightCycler 96's own run file. In its software export the results, or the run as RDML, and add that file."
        }
        "rex" => {
            "The Rotor-Gene Q's own run file. In its software export the results as a table, or the run as RDML, and add that file."
        }
        "amxd" => {
            "The AriaMx's own run file. In its software export the results as a table, or the run as RDML, and add that file."
        }
        _ => return None,
    };
    Some(reason.to_string())
}

/// CFX: the Melt Curve Peak Results file beside a Quantification Cq
/// Results file, paired by their shared name before " - ".
pub(crate) fn cfx_melt_partner(cq_results: &Path) -> Option<PathBuf> {
    let name = file_name(cq_results);
    let lower = name.to_ascii_lowercase();
    let at = lower.find("quantification cq results")?;
    let prefix = lower[..at].to_string();
    let folder = cq_results.parent()?;
    let ext = text::extension(cq_results);
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder)
        .ok()?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| {
            let other = file_name(path).to_ascii_lowercase();
            other.strip_prefix(&prefix).is_some_and(|rest| {
                rest.starts_with("melt curve peak results")
                    && (text::is_workbook(path) || text::is_text(path))
            })
        })
        .collect();
    // The same kind of file first, then by name.
    found.sort_by_key(|path| (text::extension(path) != ext, file_name(path)));
    found.into_iter().next()
}

/// Reads one export into its plates: one for a file, one for each sheet
/// that holds a plate. `file` is the name the plates carry (`data/…`);
/// `melt` is CFX's Melt Curve Peak Results. A plain table's plate carries
/// its columns and Sandhill's guess, and wells read with that guess.
pub(crate) fn read(
    path: &Path,
    layout: QpcrLayout,
    file: &str,
    melt: Option<&Path>,
) -> Result<Vec<QpcrPlate>> {
    let name = file_name(path);
    let plates = match layout {
        QpcrLayout::Cfx => {
            let sheets = text::sheets(path).with_context(|| format!("Could not read {name}."))?;
            let melt = match melt {
                Some(melt) => Some(
                    text::sheets(melt)
                        .with_context(|| format!("Could not read {}.", file_name(melt)))?,
                ),
                None => None,
            };
            cfx::read(&sheets, file, &name, melt.as_deref())?
        }
        QpcrLayout::AppliedBiosystems | QpcrLayout::QuantStudio2 => {
            let sheets = text::sheets(path).with_context(|| format!("Could not read {name}."))?;
            applied::read(&sheets, layout, file, &name)?
        }
        QpcrLayout::LightCycler => {
            let sheets = text::sheets(path).with_context(|| format!("Could not read {name}."))?;
            lightcycler::read(&sheets, file, &name)?
        }
        QpcrLayout::Rdml => rdml::read(path, file, &name)?,
        QpcrLayout::Table => table::read(path, file, &name)?,
    };
    ensure!(!plates.is_empty(), "No plate was found in {name}.");
    Ok(plates)
}

/// A plain table's wells, read with these columns: the guess, or the
/// person's answer. A wide table's replicate columns wait for Q1055's
/// answer: without it, no wells.
pub(crate) fn table_wells(
    path: &Path,
    sheet: Option<&str>,
    answer: &QpcrTableAnswer,
) -> Result<Vec<QpcrWell>> {
    table::table_wells(path, sheet, answer)
}

/// Whether a table answered this way names no target, so the plate's
/// target is typed once.
pub(crate) fn table_needs_target(answer: &QpcrTableAnswer) -> bool {
    table::needs_target(answer)
}

/// `A01`, `a1` and `A1` are `A1`; none for a name that isn't a well.
pub(crate) fn well_name(text: &str) -> Option<String> {
    values::well_name(text)
}

/// The gene a file's name gives, as the swap's guess takes it.
pub(crate) fn target_from_name(file_name: &str) -> Option<String> {
    swap::target_from_name(file_name)
}

/// The first sheet with anything in it, as its cells' text (a number in
/// its shortest form): for Explore a Table's tables of measurements read
/// from a file (statistics phase 1), with the same decoding as the
/// machines' text exports. At most 2,000 rows and 100 columns.
pub(crate) fn cells(path: &Path) -> Result<Vec<Vec<String>>> {
    let sheets = text::sheets(path)?;
    let Some(sheet) = sheets
        .into_iter()
        .find(|s| s.rows.iter().any(|r| r.iter().any(|c| !c.is_empty())))
    else {
        return Ok(Vec::new());
    };
    ensure!(
        sheet.rows.len() <= 2000 && sheet.rows.iter().all(|r| r.len() <= 100),
        "This table is too large for a table of measurements: at most 2,000 rows and 100 columns."
    );
    Ok(sheet
        .rows
        .iter()
        .map(|r| r.iter().map(text::Cell::text).collect())
        .collect())
}

#[cfg(test)]
mod measurement_cells {
    use super::cells;

    /// A CSV of measurements by group reads as its cells' text, a name
    /// over each column; nothing is turned into a number here.
    #[test]
    fn a_csv_of_measurements_reads_as_its_cells() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("psa.csv");
        std::fs::write(&file, ",Vehicle,R1881\nExp 1,5.2,39.0\nExp 2,n.d.,17.8\n").unwrap();
        assert_eq!(
            cells(&file).unwrap(),
            vec![
                vec!["", "Vehicle", "R1881"],
                vec!["Exp 1", "5.2", "39.0"],
                vec!["Exp 2", "n.d.", "17.8"],
            ]
        );
        let big = dir.path().join("big.tsv");
        std::fs::write(&big, "x\n".repeat(2001)).unwrap();
        assert!(cells(&big).is_err());
    }
}
