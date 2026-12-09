//! Applied Biosystems' exports, as phase 0 found Wang's StepOnePlus files
//! and Zenodo's ViiA 7 and QuantStudio 6 Flex files: header lines (two
//! cells, `* name = value`, or 2.x's `# name: value`), a table under a row
//! starting `Well`, then footer lines that are never trusted (the
//! `Endogenous Control` named there was a knocked-down gene on two of
//! Wang's plates). `Well Position` is the well's name; `Well` is a number
//! in 384-well files. The Cq is `CT`, `Ct`, `Cq`, or StepOnePlus's `Cт` with
//! a Cyrillic т. One plate for each sheet that holds such a table: the
//! ViiA 7 workbook keeps four plates as `Plate 1` to `Plate 4`.

use std::collections::BTreeMap;

use anyhow::{Result, bail};
use sandhill_proto::{QpcrLayout, QpcrPlate, QpcrRole, QpcrWell};

use super::columns::Header;
use super::text::{Cell, Sheet};
use super::values::{
    amount, cq, heading, is_cq_heading, role_of, size_of, well_name, well_of_number, yes, yes_or_no,
};

const WELL_POSITION: &[&str] = &["wellposition"];
const WELL: &[&str] = &["well"];
const SAMPLE: &[&str] = &["samplename", "sample"];
const TARGET: &[&str] = &["targetname", "target", "detectorname", "detector"];
const TASK: &[&str] = &["task"];
const REPORTER: &[&str] = &["reporter", "dye"];
const QUANTITY: &[&str] = &["quantity"];
const OMIT: &[&str] = &["omit"];
const THRESHOLD: &[&str] = &["ctthreshold", "threshold", "cqthreshold", "cтthreshold"];
const AMP_STATUS: &[&str] = &["ampstatus"];

/// Columns only Applied Biosystems' exports have, beside Task: a plain
/// table with Well, Sample, Target and Ct stays a table.
const AB_ONLY: &[&str] = &[
    "samplename",
    "targetname",
    "wellposition",
    "reporter",
    "detectorname",
];

/// The results table's heading row: `Well` first, a Cq, and Task or
/// another column only Applied Biosystems writes.
pub(crate) fn header(sheet: &Sheet) -> Option<Header> {
    Header::find(sheet, |h| {
        h.first() == Some("well")
            && h.col_by(is_cq_heading).is_some()
            && (h.has(TASK) || h.has(AB_ONLY))
            && !h.has(&["content", "fluor"])
    })
}

/// 2.x's layout: `#` header lines, or its own columns.
pub(crate) fn is_v2(sheet: &Sheet, head: &Header) -> bool {
    head.has(&["ampstatus", "cqconfidence", "ampscore"])
        || sheet.rows[..head.row].iter().any(|row| {
            row.first()
                .is_some_and(|c| c.text().trim_start().starts_with('#'))
        })
}

/// Only a text export's `[Results]` section (with the lines before the
/// first section): the others repeat the wells without their Cq.
pub(crate) fn results_section(sheet: &Sheet) -> Sheet {
    let section = |row: &Vec<Cell>| {
        let first = row.first().map(Cell::text).unwrap_or_default();
        let first = first.trim();
        (first.starts_with('[') && first.ends_with(']')).then(|| first.to_ascii_lowercase())
    };
    if !sheet.rows.iter().any(|row| section(row).is_some()) {
        return sheet.clone();
    }
    let mut rows = Vec::new();
    let mut keep = true;
    for row in &sheet.rows {
        if let Some(name) = section(row) {
            keep = name == "[results]";
            continue;
        }
        if keep {
            rows.push(row.clone());
        }
    }
    Sheet {
        rows,
        ..sheet.clone()
    }
}

/// Every plate in the export.
pub(crate) fn read(
    sheets: &[Sheet],
    layout: QpcrLayout,
    file: &str,
    file_name: &str,
) -> Result<Vec<QpcrPlate>> {
    let found: Vec<(Sheet, Header)> = sheets
        .iter()
        .map(results_section)
        .filter_map(|sheet| header(&sheet).map(|head| (sheet, head)))
        .collect();
    if found.is_empty() {
        bail!("{file_name} has no results table: no row starting Well with a Cq column.");
    }
    let several = found.len() > 1;
    let mut plates = Vec::new();
    for (sheet, head) in &found {
        let mut plate = plate(sheet, head, layout, file, file_name)?;
        if several {
            let name = sheet.name.clone().unwrap_or_default();
            plate.id = format!("{file}#{name}");
            plate.sheet = Some(name);
        }
        plates.push(plate);
    }
    Ok(plates)
}

/// The lines above the table, as names and values.
fn header_lines(sheet: &Sheet, until: usize) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for row in &sheet.rows[..until] {
        let cells: Vec<String> = row
            .iter()
            .map(Cell::text)
            .filter(|c| !c.trim().is_empty())
            .collect();
        let Some(first) = cells.first() else {
            continue;
        };
        let first = first.trim();
        let (key, value) = if let Some(rest) = first.strip_prefix('*') {
            match rest.split_once('=') {
                Some((k, v)) => (k.trim().to_string(), v.trim().to_string()),
                None => continue,
            }
        } else if let Some(rest) = first.strip_prefix('#') {
            match rest.split_once(':') {
                Some((k, v)) => (k.trim().to_string(), v.trim().to_string()),
                None => match cells.get(1) {
                    Some(v) => (rest.trim().trim_end_matches(':').to_string(), v.clone()),
                    None => continue,
                },
            }
        } else if let Some(value) = cells.get(1) {
            (
                first.trim_end_matches(':').to_string(),
                value.trim().to_string(),
            )
        } else {
            continue;
        };
        out.insert(key.to_ascii_lowercase(), value);
    }
    out
}

/// A flag column: an all-capitals heading of 2 to 12 letters whose values
/// are only yes, no or empty (`HIGHSD`, `MTP`, `AMPNC`, `NOAMP`...).
fn flag_columns(sheet: &Sheet, head: &Header, end: usize) -> Vec<usize> {
    head.names
        .iter()
        .enumerate()
        .filter(|(_, name)| {
            let name = name.trim();
            (2..=12).contains(&name.len())
                && name.chars().all(|c| c.is_ascii_uppercase() || c == '_')
        })
        .filter(|(col, _)| (head.row + 1..end).all(|row| yes_or_no(sheet.cell(row, *col))))
        .map(|(col, _)| col)
        .filter(|col| {
            let plain = &head.plain[*col];
            !matches!(plain.as_str(), "ct" | "cq" | "cт" | "omit" | "task")
        })
        .collect()
}

fn plate(
    sheet: &Sheet,
    head: &Header,
    layout: QpcrLayout,
    file: &str,
    file_name: &str,
) -> Result<QpcrPlate> {
    let meta = header_lines(sheet, head.row);
    let layout = if layout == QpcrLayout::Cfx || layout == QpcrLayout::Table {
        QpcrLayout::AppliedBiosystems
    } else if is_v2(sheet, head) {
        QpcrLayout::QuantStudio2
    } else {
        layout
    };
    let position_col = head.col(WELL_POSITION);
    let well_col = head.col(WELL).expect("found starting Well");
    let cq_col = head.col_by(is_cq_heading).expect("found with a Cq");
    let sample_col = head.col(SAMPLE);
    let target_col = head.col(TARGET);
    let task_col = head.col(TASK);
    let reporter_col = head.col(REPORTER);
    let quantity_col = head.col(QUANTITY);
    let omit_col = head.col(OMIT);
    let threshold_col = head.col(THRESHOLD);
    let amp_col = head.col(AMP_STATUS);
    let tm_cols: Vec<usize> = head
        .plain
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            p.strip_prefix("tm")
                .is_some_and(|n| n.is_empty() || n.bytes().all(|b| b.is_ascii_digit()))
        })
        .map(|(col, _)| col)
        .collect();
    // The table ends at its first row with no well.
    let end = (head.row + 1..sheet.rows.len())
        .find(|&row| {
            let position = position_col.map(|c| sheet.cell(row, c).text());
            let well = sheet.cell(row, well_col).text();
            position.as_deref().unwrap_or("").trim().is_empty() && well.trim().is_empty()
        })
        .unwrap_or(sheet.rows.len());
    let block_384 = meta
        .iter()
        .any(|(k, v)| k.contains("block type") && v.contains("384"));
    let numbered_past_96 = (head.row + 1..end).any(|row| {
        super::values::amount(sheet.cell(row, well_col), false).is_some_and(|n| n > 96.0)
    });
    let size = if block_384 || numbered_past_96 {
        384
    } else {
        96
    };
    let flags = flag_columns(sheet, head, end);
    let mut thresholds: Vec<(String, f64)> = Vec::new();
    let mut wells = Vec::new();
    for row in head.row + 1..end {
        let text = |col: Option<usize>| col.map(|c| sheet.cell(row, c).text()).unwrap_or_default();
        let name = position_col
            .and_then(|c| well_name(&sheet.cell(row, c).text()))
            .or_else(|| well_name(&sheet.cell(row, well_col).text()))
            .or_else(|| {
                amount(sheet.cell(row, well_col), false)
                    .filter(|n| n.fract() == 0.0 && *n >= 1.0)
                    .and_then(|n| well_of_number(n as u32, size))
            });
        let Some(name) = name else {
            continue;
        };
        let sample = text(sample_col).trim().to_string();
        let target = text(target_col).trim().to_string();
        let task = text(task_col);
        let (value, none) = cq(sheet.cell(row, cq_col), sheet.comma);
        // An empty well: nothing named in it and nothing measured.
        if sample.is_empty() && target.is_empty() && task.trim().is_empty() && value.is_none() {
            continue;
        }
        let mut well = QpcrWell::new(name);
        well.sample = sample;
        well.target = target;
        well.role = role_of(&task).0;
        well.cq = value;
        well.no_cq = none;
        well.dye = Some(text(reporter_col).trim().to_string()).filter(|d| !d.is_empty());
        well.omitted = omit_col.is_some_and(|c| yes(sheet.cell(row, c)));
        if well.role == QpcrRole::Standard {
            well.quantity = quantity_col.and_then(|c| amount(sheet.cell(row, c), sheet.comma));
        }
        for &col in &flags {
            if yes(sheet.cell(row, col)) {
                well.flags.push(head.names[col].trim().to_string());
            }
        }
        if let Some(col) = amp_col {
            let status = sheet.cell(row, col).text();
            let status = status.trim();
            if !status.is_empty() && heading(status) != "amp" {
                well.flags.push(status.to_string());
            }
        }
        for &col in &tm_cols {
            if let Some(t) = amount(sheet.cell(row, col), sheet.comma) {
                well.melt.push(t);
            }
        }
        if let Some(col) = threshold_col
            && !well.target.is_empty()
            && !thresholds.iter().any(|(t, _)| *t == well.target)
            && let Some(value) = amount(sheet.cell(row, col), sheet.comma)
        {
            thresholds.push((well.target.clone(), value));
        }
        wells.push(well);
    }
    if wells.is_empty() {
        bail!("{file_name} has a results table with no wells.");
    }
    let machine = ["instrument type", "instrument name", "instrument"]
        .iter()
        .find_map(|key| meta.get(*key))
        .cloned()
        .or(Some("Applied Biosystems".into()));
    let software = [
        "software name and version",
        "software version",
        "application version",
    ]
    .iter()
    .find_map(|key| meta.get(*key))
    .cloned();
    let needs_target = target_col.is_none() || wells.iter().all(|w| w.target.is_empty());
    let swap = if target_col.is_some() && sample_col.is_some() {
        super::swap::detect(&wells, file_name)
    } else {
        None
    };
    let named = size_of(wells.iter().map(|w| w.well.as_str()));
    Ok(QpcrPlate {
        id: file.to_string(),
        file: file.to_string(),
        sheet: None,
        layout,
        size: Some(if size == 384 {
            384
        } else {
            named.unwrap_or(96)
        }),
        machine,
        software,
        thresholds,
        melt_file: None,
        wells,
        swap,
        needs_target,
        target_guess: None,
        table: None,
        notes: sheet.notes.clone(),
    })
}
