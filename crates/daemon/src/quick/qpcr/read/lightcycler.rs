//! Roche LightCycler 480: the Cp table saved as text, often in UTF-16
//! (tidyqpcr's and ReadqPCR's readers, [P5]; Roche's own description was
//! not found): two lines, then `Include`, `Color`, `Pos`, `Name`, `Cp`,
//! `Concentration`, `Standard`, `Status`. It has no target column, so the
//! plate's target is typed once in Your plates.

use anyhow::{Result, bail};
use sandhill_proto::{QpcrLayout, QpcrPlate, QpcrRole, QpcrWell};

use super::columns::Header;
use super::text::Sheet;
use super::values::{amount, blank_by_name, cq, size_of, well_name};

pub(crate) fn header(sheet: &Sheet) -> Option<Header> {
    Header::find(sheet, |h| {
        h.has(&["pos"]) && h.has(&["name"]) && h.has(&["cp"])
    })
}

pub(crate) fn read(sheets: &[Sheet], file: &str, file_name: &str) -> Result<Vec<QpcrPlate>> {
    let Some((sheet, head)) = sheets
        .iter()
        .find_map(|sheet| header(sheet).map(|head| (sheet, head)))
    else {
        bail!("{file_name} has no LightCycler Cp table: no row holds Pos, Name and Cp.");
    };
    let pos = head.col(&["pos"]).expect("found with Pos");
    let name_col = head.col(&["name"]).expect("found with Name");
    let cp = head.col(&["cp"]).expect("found with Cp");
    let include = head.col(&["include"]);
    let standard = head.col(&["standard"]);
    let status = head.col(&["status"]);
    let mut wells = Vec::new();
    for row in head.row + 1..sheet.rows.len() {
        let Some(name) = well_name(&sheet.cell(row, pos).text()) else {
            continue;
        };
        let mut well = QpcrWell::new(name);
        well.sample = sheet.cell(row, name_col).text().trim().to_string();
        let (value, none) = cq(sheet.cell(row, cp), sheet.comma);
        well.cq = value;
        well.no_cq = none;
        well.omitted = include.is_some_and(|c| {
            let text = sheet.cell(row, c).text().to_ascii_lowercase();
            text.trim() == "false" || text.trim() == "no"
        });
        let known = standard.and_then(|c| amount(sheet.cell(row, c), sheet.comma));
        well.role = if let Some(amount) = known {
            well.quantity = Some(amount);
            QpcrRole::Standard
        } else {
            blank_by_name(&well.sample).unwrap_or(QpcrRole::Sample)
        };
        if let Some(c) = status {
            let text = sheet.cell(row, c).text();
            if !text.trim().is_empty() {
                well.flags.push(text.trim().to_string());
            }
        }
        wells.push(well);
    }
    if wells.is_empty() {
        bail!("{file_name} has a Cp table with no wells.");
    }
    Ok(vec![QpcrPlate {
        id: file.to_string(),
        file: file.to_string(),
        sheet: None,
        layout: QpcrLayout::LightCycler,
        size: size_of(wells.iter().map(|w| w.well.as_str())),
        machine: Some("Roche LightCycler 480".into()),
        software: None,
        thresholds: Vec::new(),
        melt_file: None,
        wells,
        swap: None,
        needs_target: true,
        target_guess: None,
        table: None,
        notes: sheet.notes.clone(),
    }])
}
