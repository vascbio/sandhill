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
/// A row's experiment, in a table that numbers them in a column.
const EXPERIMENT: &[&str] = &[
    "replicate",
    "experiment",
    "biologicalreplicate",
    "bioreplicate",
    "biorep",
    "repeat",
    "rep",
    "exp",
];

/// A Cq column named for its gene: `Cq_36B4`, `Ct GAPDH`, `GAPDH Cq`.
pub(crate) fn cq_target(name: &str) -> Option<String> {
    const WORDS: [&str; 4] = ["cq", "ct", "cт", "cp"];
    let name = name.trim();
    let lower = name.to_lowercase();
    let seps = [' ', '_', '-', '.', ':', '('];
    // A gene, never a number, nor another Cq word: "Cp-CT" could be either
    // end, so it names no gene for sure and the person chooses.
    let gene = |rest: &str| {
        !rest.is_empty()
            && !rest.bytes().all(|b| b.is_ascii_digit())
            && !WORDS.contains(&rest.to_lowercase().as_str())
    };
    for word in WORDS {
        if let Some(rest) = lower.strip_prefix(word)
            && rest.starts_with(seps)
        {
            let rest = name[name.len() - rest.len()..]
                .trim_matches(|c: char| seps.contains(&c) || c == ')');
            if gene(rest) {
                return Some(rest.to_string());
            }
        }
        if let Some(rest) = lower.strip_suffix(word)
            && rest.ends_with(seps)
        {
            let rest = name[..rest.len()].trim_matches(|c: char| seps.contains(&c));
            if gene(rest) {
                return Some(rest.to_string());
            }
        }
    }
    None
}

/// Small whole numbers only: experiment 1 to 5, not Cq values.
fn small_counts(sheet: &Sheet, head: usize, col: usize) -> bool {
    let mut any = false;
    for cell in column(sheet, head, col) {
        let value = match cell {
            Cell::Empty => continue,
            Cell::Number(v) => *v,
            Cell::Text(t) => match t.trim().parse::<f64>() {
                Ok(v) => v,
                Err(_) => return false,
            },
        };
        if value.fract() != 0.0 || !(0.0..=50.0).contains(&value) {
            return false;
        }
        any = true;
    }
    any
}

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
        "repeat",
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
            .filter(|&c| {
                !replicate_heading(&names[c])
                    && (cq_target(&names[c]).is_some() || gene_like(names[c].trim()))
                    && !small_counts(sheet, head, c)
            })
            .collect();
        // A column numbering the experiments names the sample with the
        // group (Kerwin's: the condition, then experiment 1 to 5).
        let experiment = find(EXPERIMENT).filter(|&c| small_counts(sheet, head, c));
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
                columns[c].target =
                    Some(cq_target(&names[c]).unwrap_or_else(|| names[c].trim().to_string()));
            }
            // No target column here: a column headed Target holds what
            // each row is (Kerwin's held the conditions).
            let sample = find(SAMPLE);
            match (sample, experiment) {
                (Some(s), _) => columns[s].role = QpcrColumnRole::Sample,
                (None, Some(e)) => {
                    columns[e].role = QpcrColumnRole::Experiment;
                    if let Some(g) = find(GROUP).or(target).or_else(|| text_col(&[Some(e)])) {
                        columns[g].role = QpcrColumnRole::Group;
                    }
                }
                (None, None) => {
                    if let Some(s) = find(GROUP).or(target).or_else(|| text_col(&[])) {
                        columns[s].role = QpcrColumnRole::Sample;
                    }
                }
            }
            let sample = columns
                .iter()
                .position(|c| c.role == QpcrColumnRole::Sample);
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
    // Every group column, read together: a cell line and a condition.
    let groups: Vec<usize> = answer
        .columns
        .iter()
        .filter(|c| c.role == QpcrColumnRole::Group)
        .filter_map(place)
        .collect();
    let experiment = with_role(QpcrColumnRole::Experiment);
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
        let group = groups
            .iter()
            .map(|&c| text(Some(c)))
            .filter(|v| !v.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let row_experiment = text(experiment);
        let base = match (answer.layout, sample) {
            (QpcrTableLayout::PerReplicate, _) | (_, None) => {
                if row_experiment.is_empty() || answer.layout == QpcrTableLayout::PerReplicate {
                    group
                } else {
                    format!("{group} {row_experiment}")
                }
            }
            (_, Some(_)) => text(sample),
        };
        if base.trim().is_empty() {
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
            if !row_experiment.is_empty() && answer.layout != QpcrTableLayout::PerReplicate {
                well.experiment = Some(row_experiment.clone());
            }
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
