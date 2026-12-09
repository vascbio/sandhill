//! A plain table, read with the person's columns (section 10, and phase
//! 0's change 3): one row for each well, or wide, as both labs' own tables
//! were: one Cq column for each target (Kerwin's), or one for each
//! replicate (Wang's). The layout is guessed from the headings and marked
//! Guess until confirmed (Q1054). What replicate columns are, one sample's
//! wells or separate experiments, is never guessed (Q1055): until the
//! person says, such a table gives no wells.

use std::path::Path;

use anyhow::{Result, bail};
use sandhill_proto::{
    QpcrColumn, QpcrColumnRole, QpcrLayout, QpcrPlate, QpcrReplicates, QpcrRole, QpcrTable,
    QpcrTableAnswer, QpcrTableColumn, QpcrTableLayout, QpcrWell,
};

use super::text::{Cell, Sheet, sheets};
use super::values::{
    NO_CQ, amount, blank_by_name, cq, gene_like, heading, is_cq_heading, number, role_of, size_of,
    well_name,
};

const SAMPLE: &[&str] = &["sample", "samplename", "name", "sampleid", "samples"];
const TARGET: &[&str] = &[
    "target",
    "targetname",
    "gene",
    "genename",
    "genes",
    "assay",
    "detector",
    "primer",
    "primers",
];
const WELL: &[&str] = &["well", "wellposition", "position", "pos"];
const ROLE: &[&str] = &["task", "content", "type", "role", "sampletype"];
const QUANTITY: &[&str] = &[
    "quantity",
    "sq",
    "startingquantity",
    "concentration",
    "amount",
];
const GROUP: &[&str] = &["group", "condition", "treatment", "groups"];

/// The heading row of a table: the first row with two or more cells.
fn heading_row(sheet: &Sheet) -> Option<usize> {
    sheet
        .rows
        .iter()
        .take(50)
        .position(|row| row.iter().filter(|c| !c.is_empty()).count() >= 2)
}

/// A column's cells below the heading.
fn column(sheet: &Sheet, head: usize, col: usize) -> impl Iterator<Item = &Cell> {
    sheet.rows[head + 1..]
        .iter()
        .map(move |row| row.get(col).unwrap_or(&Cell::Empty))
}

/// Every non-empty cell is a number or a way of writing "no Cq", and at
/// least one is a number.
fn numeric(sheet: &Sheet, head: usize, col: usize) -> bool {
    let mut any = false;
    for cell in column(sheet, head, col) {
        match cell {
            Cell::Empty => {}
            Cell::Number(_) => any = true,
            Cell::Text(text) => {
                if number(text, sheet.comma).is_some() {
                    any = true;
                } else if !NO_CQ.contains(&text.trim().to_lowercase().as_str()) {
                    return false;
                }
            }
        }
    }
    any
}

/// `Rep 1`, `Ct1`, `Exp 2`, `R3`, `Replicate 3`, `Bio 1`, `1`: a numbered
/// replicate's heading.
pub(crate) fn replicate_heading(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    let rest = [
        "replicate",
        "experiment",
        "biorep",
        "rep",
        "exp",
        "bio",
        "run",
        "tech",
        "well",
        "ct",
        "cq",
        "cp",
        "r",
        "n",
    ]
    .iter()
    .find_map(|word| lower.strip_prefix(word))
    .unwrap_or(&lower);
    let rest = rest.trim_start_matches([' ', '_', '-', '.', '#']);
    !rest.is_empty() && rest.len() <= 2 && rest.bytes().all(|b| b.is_ascii_digit())
}

/// Sandhill's guess at a table's layout and columns; none when the sheet
/// doesn't look like Cq values at all.
pub(crate) fn guess(sheet: &Sheet, plate: &str) -> Option<QpcrTableAnswer> {
    let head = heading_row(sheet)?;
    let names: Vec<String> = sheet.rows[head].iter().map(Cell::text).collect();
    if sheet.rows.len() <= head + 1 {
        return None;
    }
    let plain: Vec<String> = names.iter().map(|n| heading(n)).collect();
    let find = |any: &[&str]| any.iter().find_map(|a| plain.iter().position(|p| p == a));
    let mut columns: Vec<QpcrColumn> = names
        .iter()
        .map(|name| QpcrColumn {
            name: name.trim().to_string(),
            role: QpcrColumnRole::NotUsed,
            target: None,
        })
        .collect();
    let numeric_cols: Vec<usize> = (0..names.len())
        .filter(|&c| !names[c].trim().is_empty() && numeric(sheet, head, c))
        .collect();
    let text_col = |skip: &[Option<usize>]| {
        (0..names.len()).find(|c| {
            !names[*c].trim().is_empty() && !numeric_cols.contains(c) && !skip.contains(&Some(*c))
        })
    };
    let target = find(TARGET);
    let well = find(WELL);
    let cq_col = names.iter().position(|n| is_cq_heading(n));
    let layout;
    if let Some(cq_col) = cq_col {
        layout = QpcrTableLayout::Long;
        columns[cq_col].role = QpcrColumnRole::Cq;
        let sample = find(SAMPLE).or_else(|| text_col(&[target, well]));
        for (col, role) in [
            (sample, QpcrColumnRole::Sample),
            (target, QpcrColumnRole::Target),
            (well, QpcrColumnRole::Well),
            (find(ROLE), QpcrColumnRole::Role),
            (find(QUANTITY), QpcrColumnRole::Quantity),
        ] {
            if let Some(col) = col
                && col != cq_col
            {
                columns[col].role = role;
            }
        }
    } else {
        let replicates: Vec<usize> = numeric_cols
            .iter()
            .copied()
            .filter(|&c| replicate_heading(&names[c]))
            .collect();
        let genes: Vec<usize> = numeric_cols
            .iter()
            .copied()
            .filter(|&c| !replicate_heading(&names[c]) && gene_like(names[c].trim()))
            .collect();
        if replicates.len() >= 2 {
            layout = QpcrTableLayout::PerReplicate;
            for &c in &replicates {
                columns[c].role = QpcrColumnRole::Cq;
            }
            if let Some(t) = target {
                columns[t].role = QpcrColumnRole::Target;
            }
            let group = find(GROUP)
                .or_else(|| find(SAMPLE))
                .or_else(|| text_col(&[target]));
            if let Some(g) = group.filter(|g| Some(*g) != target) {
                columns[g].role = QpcrColumnRole::Group;
            }
        } else if !genes.is_empty() {
            layout = QpcrTableLayout::PerTarget;
            for &c in &genes {
                columns[c].role = QpcrColumnRole::Cq;
                columns[c].target = Some(names[c].trim().to_string());
            }
            let sample = find(SAMPLE).or_else(|| text_col(&[]));
            if let Some(s) = sample {
                columns[s].role = QpcrColumnRole::Sample;
            }
            if let Some(w) = well.filter(|w| Some(*w) != sample) {
                columns[w].role = QpcrColumnRole::Well;
            }
        } else {
            return None;
        }
    }
    if !columns
        .iter()
        .any(|c| matches!(c.role, QpcrColumnRole::Sample | QpcrColumnRole::Group))
    {
        return None;
    }
    Some(QpcrTableAnswer {
        plate: plate.to_string(),
        layout,
        columns,
        replicates: None,
        confirmed: false,
    })
}

/// The sheets of a table that look like Cq values, each a plate.
pub(crate) fn read(path: &Path, file: &str, file_name: &str) -> Result<Vec<QpcrPlate>> {
    let all = sheets(path)?;
    let several = all.len() > 1;
    let mut plates = Vec::new();
    for sheet in &all {
        let id = match (&sheet.name, several) {
            (Some(name), true) => format!("{file}#{name}"),
            _ => file.to_string(),
        };
        let Some(answer) = guess(sheet, &id) else {
            continue;
        };
        let head = heading_row(sheet).expect("guessed with a heading");
        let table = QpcrTable {
            columns: sheet.rows[head]
                .iter()
                .enumerate()
                .map(|(col, cell)| QpcrTableColumn {
                    name: cell.text().trim().to_string(),
                    first: column(sheet, head, col)
                        .filter(|c| !c.is_empty())
                        .take(3)
                        .map(Cell::text)
                        .collect(),
                })
                .collect(),
            lines: sheet.rows.len() as u32,
            notes: sheet.notes.clone(),
            guess: answer.clone(),
        };
        let wells = wells_of(sheet, &answer);
        plates.push(QpcrPlate {
            id,
            file: file.to_string(),
            sheet: if several { sheet.name.clone() } else { None },
            layout: QpcrLayout::Table,
            size: size_of(wells.iter().map(|w| w.well.as_str())).filter(|_| {
                answer
                    .columns
                    .iter()
                    .any(|c| c.role == QpcrColumnRole::Well)
            }),
            machine: None,
            software: None,
            thresholds: Vec::new(),
            melt_file: None,
            needs_target: needs_target(&answer),
            target_guess: None,
            wells,
            swap: None,
            table: Some(table),
            notes: Vec::new(),
        });
    }
    if plates.is_empty() {
        bail!("{file_name} doesn't look like a table of Cq values.");
    }
    Ok(plates)
}

/// No column gives the target: it is typed once for the plate.
pub(crate) fn needs_target(answer: &QpcrTableAnswer) -> bool {
    match answer.layout {
        QpcrTableLayout::PerTarget => false,
        _ => !answer
            .columns
            .iter()
            .any(|c| c.role == QpcrColumnRole::Target),
    }
}

/// A table's wells with these columns.
pub(crate) fn table_wells(
    path: &Path,
    sheet: Option<&str>,
    answer: &QpcrTableAnswer,
) -> Result<Vec<QpcrWell>> {
    let all = sheets(path)?;
    let found = match sheet {
        Some(name) => all.iter().find(|s| s.name.as_deref() == Some(name)),
        None => all.first(),
    };
    let Some(found) = found else {
        bail!(
            "The sheet {} isn't in this workbook any more.",
            sheet.unwrap_or("?")
        );
    };
    Ok(wells_of(found, answer))
}

fn wells_of(sheet: &Sheet, answer: &QpcrTableAnswer) -> Vec<QpcrWell> {
    let Some(head) = heading_row(sheet) else {
        return Vec::new();
    };
    let names: Vec<String> = sheet.rows[head]
        .iter()
        .map(|c| c.text().trim().to_string())
        .collect();
    // Each answered column's place, by its heading.
    let place = |column: &QpcrColumn| names.iter().position(|n| *n == column.name);
    let with_role = |role: QpcrColumnRole| {
        answer
            .columns
            .iter()
            .find(|c| c.role == role)
            .and_then(place)
    };
    let sample = with_role(QpcrColumnRole::Sample);
    let group = with_role(QpcrColumnRole::Group);
    let target = with_role(QpcrColumnRole::Target);
    let well_col = with_role(QpcrColumnRole::Well);
    let role_col = with_role(QpcrColumnRole::Role);
    let quantity = with_role(QpcrColumnRole::Quantity);
    let cqs: Vec<(usize, &QpcrColumn)> = answer
        .columns
        .iter()
        .filter(|c| c.role == QpcrColumnRole::Cq)
        .filter_map(|c| place(c).map(|p| (p, c)))
        .collect();
    let mut out = Vec::new();
    if answer.layout == QpcrTableLayout::PerReplicate && answer.replicates.is_none() {
        return out;
    }
    for row in head + 1..sheet.rows.len() {
        let line = row + 1;
        let text = |col: Option<usize>| {
            col.map(|c| sheet.cell(row, c).text().trim().to_string())
                .unwrap_or_default()
        };
        let base = match answer.layout {
            QpcrTableLayout::PerReplicate => text(group.or(sample)),
            _ => text(sample.or(group)),
        };
        if base.is_empty() {
            continue;
        }
        let row_target = text(target);
        let (row_role, _) = match role_col {
            Some(_) => role_of(&text(role_col)),
            None => (blank_by_name(&base).unwrap_or(QpcrRole::Sample), None),
        };
        for (col, column) in &cqs {
            let mut well = match answer.layout {
                QpcrTableLayout::Long => QpcrWell::new(
                    well_col
                        .and_then(|c| well_name(&sheet.cell(row, c).text()))
                        .unwrap_or_else(|| format!("line {line}")),
                ),
                _ => QpcrWell::new(format!("line {line} · {}", column.name)),
            };
            well.sample = base.clone();
            well.target = match answer.layout {
                QpcrTableLayout::PerTarget => {
                    column.target.clone().unwrap_or_else(|| column.name.clone())
                }
                _ => row_target.clone(),
            };
            well.role = row_role;
            if answer.layout == QpcrTableLayout::PerReplicate
                && answer.replicates == Some(QpcrReplicates::Experiments)
            {
                well.sample = format!("{base} {}", column.name);
                well.experiment = Some(column.name.clone());
            }
            let (value, none) = cq(sheet.cell(row, *col), sheet.comma);
            well.cq = value;
            well.no_cq = none;
            if well.role == QpcrRole::Standard {
                well.quantity = quantity.and_then(|c| amount(sheet.cell(row, c), sheet.comma));
            }
            out.push(well);
        }
    }
    out
}
