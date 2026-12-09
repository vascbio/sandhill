//! Bio-Rad CFX (CFX Maestro, CFX Manager): the Quantification Cq Results
//! export, `.xlsx`, `.xls`, `.csv` or `.txt`, as phase 0 found Kerwin's
//! files: an empty first column, `Well` zero-padded (`A01`), `Fluor`,
//! `Target`, `Content` (`Unkn`, `Unkn-3` the third replicate group, `Std`,
//! `NTC`, `NRT`, `Pos`, `Neg`), `Sample`, `Biological Set Name`, `Cq`
//! (`NaN` for none) and `Starting Quantity (SQ)`; a `Run Information` sheet
//! with the software's version; the melt peaks in a file of their own,
//! Melt Curve Peak Results, one row for each peak and `None` for none.

use std::collections::BTreeMap;

use anyhow::{Result, bail};
use sandhill_proto::{QpcrLayout, QpcrPlate, QpcrRole, QpcrWell};

use super::columns::Header;
use super::text::{Cell, Sheet};
use super::values::{amount, cq, is_cq_heading, role_of, size_of, well_name};

const WELL: &[&str] = &["well", "wellposition", "pos", "position"];
const TARGET: &[&str] = &["target", "targetname", "gene", "genename", "assay"];
const CONTENT: &[&str] = &["content", "type", "sampletype", "welltype"];
const SAMPLE: &[&str] = &["sample", "samplename", "name"];
const FLUOR: &[&str] = &["fluor", "fluorophore", "dye", "reporter"];
const QUANTITY: &[&str] = &["startingquantitysq", "sq", "startingquantity", "quantity"];

/// The Cq Results table's heading row: a well, a Cq, and what the well
/// holds (Content) or its target, as CFX writes them even when renamed.
pub(crate) fn header(sheet: &Sheet) -> Option<Header> {
    Header::find(sheet, |h| {
        h.has(WELL)
            && h.col_by(is_cq_heading).is_some()
            && h.has(CONTENT)
            && (h.has(TARGET) || h.has(FLUOR))
    })
}

/// The plate of a Cq Results export, with the melt peaks when given.
pub(crate) fn read(
    sheets: &[Sheet],
    file: &str,
    file_name: &str,
    melt: Option<&[Sheet]>,
) -> Result<Vec<QpcrPlate>> {
    let Some((sheet, head)) = sheets
        .iter()
        .find_map(|sheet| header(sheet).map(|head| (sheet, head)))
    else {
        bail!("{file_name} has no CFX Cq Results table: no row holds Well, Content and Cq.");
    };
    let well_col = head.col(WELL).expect("found with a well");
    let cq_col = head.col_by(is_cq_heading).expect("found with a Cq");
    let target_col = head.col(TARGET);
    let content_col = head.col(CONTENT);
    let sample_col = head.col(SAMPLE);
    let fluor_col = head.col(FLUOR);
    let quantity_col = head.col(QUANTITY);
    let mut wells: Vec<QpcrWell> = Vec::new();
    for row in head.row + 1..sheet.rows.len() {
        // Rows without a well (empty lines, notes) are not wells.
        let Some(name) = well_name(&sheet.cell(row, well_col).text()) else {
            continue;
        };
        let mut well = QpcrWell::new(name);
        let text = |col: Option<usize>| col.map(|c| sheet.cell(row, c).text()).unwrap_or_default();
        well.target = text(target_col).trim().to_string();
        well.sample = text(sample_col).trim().to_string();
        let (role, group) = role_of(&text(content_col));
        well.role = role;
        well.group = group;
        let (value, none) = cq(sheet.cell(row, cq_col), sheet.comma);
        well.cq = value;
        well.no_cq = none;
        well.dye = Some(text(fluor_col).trim().to_string()).filter(|d| !d.is_empty());
        if role == QpcrRole::Standard {
            well.quantity = quantity_col.and_then(|c| amount(sheet.cell(row, c), sheet.comma));
        }
        wells.push(well);
    }
    if wells.is_empty() {
        bail!("{file_name} has a Cq Results table with no wells.");
    }
    if let Some(melt) = melt {
        add_melt(&mut wells, melt);
    }
    let software = run_information(sheets);
    let needs_target = target_col.is_none() || wells.iter().all(|w| w.target.is_empty());
    let swap = if target_col.is_some() && sample_col.is_some() {
        super::swap::detect(&wells, file_name)
    } else {
        None
    };
    Ok(vec![QpcrPlate {
        id: file.to_string(),
        file: file.to_string(),
        sheet: None,
        layout: QpcrLayout::Cfx,
        size: size_of(wells.iter().map(|w| w.well.as_str())),
        machine: Some("Bio-Rad CFX".into()),
        software,
        thresholds: Vec::new(),
        melt_file: None,
        wells,
        swap,
        needs_target,
        target_guess: None,
        table: None,
        notes: sheet.notes.clone(),
    }])
}

/// The software and its version, from the Run Information sheet:
/// `CFX Manager Version` 3.1 is "CFX Manager 3.1".
fn run_information(sheets: &[Sheet]) -> Option<String> {
    for sheet in sheets {
        for row in &sheet.rows {
            let key = row.first().map(Cell::text).unwrap_or_default();
            let key = key.trim();
            let lower = key.to_ascii_lowercase();
            if (lower.starts_with("cfx manager") || lower.starts_with("cfx maestro"))
                && lower.ends_with("version")
            {
                let value = row
                    .iter()
                    .skip(1)
                    .map(Cell::text)
                    .find(|v| !v.trim().is_empty())?;
                let product = key[..key.len() - "version".len()].trim();
                return Some(format!("{product} {}", value.trim()));
            }
        }
    }
    None
}

/// Melt Curve Peak Results: each well's peaks in the file's order; `None`
/// or an empty cell is no peak.
fn add_melt(wells: &mut [QpcrWell], melt: &[Sheet]) {
    let mut peaks: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for sheet in melt {
        let Some(head) = Header::find(sheet, |h| h.has(WELL) && h.has(&["melttemperature"])) else {
            continue;
        };
        let well_col = head.col(WELL).expect("found with a well");
        let temp_col = head.col(&["melttemperature"]).expect("found with it");
        for row in head.row + 1..sheet.rows.len() {
            let Some(name) = well_name(&sheet.cell(row, well_col).text()) else {
                continue;
            };
            if let Some(t) = amount(sheet.cell(row, temp_col), sheet.comma) {
                peaks.entry(name).or_default().push(t);
            } else {
                peaks.entry(name).or_default();
            }
        }
    }
    for well in wells {
        if let Some(found) = peaks.get(&well.well) {
            well.melt = found.clone();
        }
    }
}
