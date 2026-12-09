//! The raw amplification curves (phase 5 of
//! `docs/design/western-qpcr-plan.md`, Q1163): each well's fluorescence,
//! cycle by cycle, as the export holds it, for the RDES table. A CFX
//! keeps them in its own file beside the Cq Results ("Quantification
//! Amplification Results", one per dye); an Applied Biosystems or
//! QuantStudio results workbook in its "Amplification Data" sheet (Rn).
//! Nothing here is worked out again from the curves: they are kept.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::text::{self, Cell, Sheet};
use super::well_name;

/// What the values are, in the methods' words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CurveValues {
    /// CFX Maestro's RFU, as its Amplification Results hold them.
    CfxRfu,
    /// Applied Biosystems' Rn: the reporter's fluorescence over the
    /// passive reference's, before any baseline is taken off.
    AppliedRn,
}

/// One plate's curves: each well's values from cycle 1.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Curves {
    pub values: CurveValues,
    pub dye: Option<String>,
    pub wells: BTreeMap<String, Vec<f64>>,
}

impl Curves {
    /// The most cycles any well has.
    pub(crate) fn cycles(&self) -> usize {
        self.wells.values().map(Vec::len).max().unwrap_or(0)
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// CFX's Quantification Amplification Results beside a Cq Results file:
/// the same name up to "Quantification Cq Results", SYBR's first.
pub(crate) fn cfx_partner(cq_results: &Path) -> Option<PathBuf> {
    let lower = file_name(cq_results).to_ascii_lowercase();
    let at = lower.find("quantification cq results")?;
    let prefix = lower[..at].to_string();
    let folder = cq_results.parent()?;
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder)
        .ok()?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| {
            let other = file_name(path).to_ascii_lowercase();
            other.strip_prefix(&prefix).is_some_and(|rest| {
                rest.starts_with("quantification amplification results")
                    && (text::is_workbook(path) || text::is_text(path))
            })
        })
        .collect();
    found.sort_by_key(|path| {
        let name = file_name(path).to_ascii_lowercase();
        (!name.contains("sybr"), name)
    });
    found.into_iter().next()
}

/// The dye a CFX file names after "Results_": "SYBR", "FAM".
fn cfx_dye(path: &Path) -> Option<String> {
    let name = file_name(path);
    let stem = name.rsplit_once('.').map_or(name.as_str(), |(s, _)| s);
    let at = stem.to_ascii_lowercase().rfind("results_")? + "results_".len();
    let dye = stem[at..].trim();
    (!dye.is_empty()).then(|| dye.to_string())
}

fn number(cell: &Cell) -> Option<f64> {
    match cell {
        Cell::Number(v) => Some(*v),
        Cell::Text(t) => t.trim().replace(',', ".").parse().ok(),
        Cell::Empty => None,
    }
}

/// A CFX Amplification Results file: a Cycle column, then one column for
/// each well.
pub(crate) fn read_cfx(path: &Path) -> Option<Curves> {
    let sheets = text::sheets(path).ok()?;
    for sheet in &sheets {
        if let Some(curves) = cfx_sheet(sheet) {
            return Some(Curves {
                dye: cfx_dye(path).or_else(|| sheet.name.clone()),
                ..curves
            });
        }
    }
    None
}

fn cfx_sheet(sheet: &Sheet) -> Option<Curves> {
    let (head, row) = sheet.rows.iter().enumerate().find_map(|(i, r)| {
        r.iter()
            .position(|c| c.text().trim().eq_ignore_ascii_case("cycle"))
            .map(|col| (i, (col, r)))
    })?;
    let (cycle_col, header) = row;
    let wells: Vec<(usize, String)> = header
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != cycle_col)
        .filter_map(|(i, c)| well_name(&c.text()).map(|w| (i, w)))
        .collect();
    if wells.is_empty() {
        return None;
    }
    let mut out: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for r in &sheet.rows[head + 1..] {
        let Some(cycle) = r.get(cycle_col).and_then(number) else {
            continue;
        };
        if cycle < 1.0 {
            continue;
        }
        for (col, well) in &wells {
            let value = r.get(*col).and_then(number).unwrap_or(f64::NAN);
            out.entry(well.clone()).or_default().push(value);
        }
    }
    (!out.is_empty()).then_some(Curves {
        values: CurveValues::CfxRfu,
        dye: None,
        wells: out,
    })
}

/// An Applied Biosystems results workbook's Amplification Data sheet:
/// a row for each well and cycle, with Rn.
pub(crate) fn read_applied(path: &Path) -> Option<Curves> {
    let sheets = text::sheets(path).ok()?;
    let named = sheets.iter().find(|s| {
        s.name
            .as_deref()
            .is_some_and(|n| n.trim().eq_ignore_ascii_case("amplification data"))
    });
    // A text export keeps them in its "[Amplification Data]" section.
    let section = || {
        sheets.iter().find_map(|s| {
            let at = s.rows.iter().position(|r| {
                r.first()
                    .is_some_and(|c| c.text().trim().eq_ignore_ascii_case("[amplification data]"))
            })?;
            let rows: Vec<Vec<Cell>> = s.rows[at + 1..]
                .iter()
                .take_while(|r| !r.first().is_some_and(|c| c.text().trim().starts_with('[')))
                .cloned()
                .collect();
            Some(Sheet {
                name: None,
                rows,
                comma: s.comma,
                notes: Vec::new(),
            })
        })
    };
    let owned;
    let sheet = match named {
        Some(sheet) => sheet,
        None => {
            owned = section()?;
            &owned
        }
    };
    let (head, header) = sheet.rows.iter().enumerate().find(|(_, r)| {
        let names: Vec<String> = r
            .iter()
            .map(|c| c.text().trim().to_ascii_lowercase())
            .collect();
        names.iter().any(|n| n == "cycle") && names.iter().any(|n| n == "rn")
    })?;
    let col = |name: &str| {
        header
            .iter()
            .position(|c| c.text().trim().eq_ignore_ascii_case(name))
    };
    let well = col("well position").or_else(|| col("well"))?;
    let (cycle, rn) = (col("cycle")?, col("rn")?);
    let mut out: BTreeMap<String, Vec<(usize, f64)>> = BTreeMap::new();
    for r in &sheet.rows[head + 1..] {
        let (Some(name), Some(c), Some(v)) = (
            r.get(well).and_then(|c| well_name(&c.text())),
            r.get(cycle).and_then(number),
            r.get(rn).and_then(number),
        ) else {
            continue;
        };
        if c >= 1.0 {
            out.entry(name).or_default().push((c as usize, v));
        }
    }
    let wells: BTreeMap<String, Vec<f64>> = out
        .into_iter()
        .map(|(w, mut v)| {
            v.sort_by_key(|p| p.0);
            v.dedup_by_key(|p| p.0);
            (w, v.into_iter().map(|p| p.1).collect())
        })
        .collect();
    (!wells.is_empty()).then_some(Curves {
        values: CurveValues::AppliedRn,
        dye: None,
        wells,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cfx_amplification_file_reads_each_wells_curve() {
        let dir = tempfile::tempdir().unwrap();
        let cq = dir.path().join("run -  Quantification Cq Results.csv");
        std::fs::write(&cq, "x").unwrap();
        let amp = dir
            .path()
            .join("run -  Quantification Amplification Results_SYBR.csv");
        std::fs::write(
            &amp,
            ",Cycle,A1,A2,B1\n,1,101.5,99,100\n,2,102,100.5,101\n,3,150,101,140\n",
        )
        .unwrap();
        assert_eq!(cfx_partner(&cq).as_deref(), Some(amp.as_path()));
        let curves = read_cfx(&amp).unwrap();
        assert_eq!(curves.dye.as_deref(), Some("SYBR"));
        assert_eq!(curves.cycles(), 3);
        assert_eq!(curves.wells["A1"], [101.5, 102.0, 150.0]);
        assert_eq!(curves.wells["B1"], [100.0, 101.0, 140.0]);
    }
}
