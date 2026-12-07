//! Read quality's four figures as PNG files for the report, drawn by base R
//! from the measurements (`assets/quick/atac-read-quality.R`). The app draws
//! the same four on screen from the same numbers.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Result, anyhow};
use sandhill_proto::{AtacQuality, GuidedFigure};

use super::super::plain_dir;

/// The measurement tables the R reads, beside Read quality's own table.
const TABLES: &str = "results/peaks/read_quality_figures";
/// Where the Guide keeps every step's figures.
const FOLDER: &str = "results/figures";
/// Each figure's file stem, as R names it, and its label.
const FIGURES: [(&str, &str); 4] = [
    ("fragment-sizes", "Fragment sizes"),
    ("gene-starts", "Signal around gene starts"),
    ("usable-fragments", "Usable fragments per sample"),
    ("fragments-in-regions", "Fragments in consensus regions"),
];
const PLOTS: &str = include_str!("../../../../../assets/quick/atac-read-quality.R");
const NO_R: &str =
    "Drawing them needs R: the analysis's, Sandhill's counting R, or one on this server.";

/// Writes the measurement tables and draws the figures, recording them on
/// `quality`, or a note for each figure left out. Never fails the step.
pub(super) fn draw(
    project: &Path,
    quality: &mut AtacQuality,
    groups: &BTreeMap<String, String>,
    consensus: bool,
    rscript: Option<&Path>,
) {
    let made = tables(project, quality, groups).and_then(|()| match rscript {
        Some(rscript) => figures(project, quality, consensus, rscript),
        None => Err(anyhow!(NO_R)),
    });
    (quality.figures, quality.figure_notes) = match made {
        Ok(made) => made,
        Err(error) => (Vec::new(), skipped(&format!("{error}"))),
    };
}

fn skipped(reason: &str) -> Vec<String> {
    FIGURES
        .iter()
        .map(|(_, label)| format!("{label} skipped. {reason}"))
        .collect()
}

fn clean(text: &str) -> String {
    text.replace(['\t', '\r', '\n'], " ")
}

/// A missing or non-finite number is an empty cell.
fn number(value: Option<f64>) -> String {
    value
        .filter(|n| n.is_finite())
        .map(|n| n.to_string())
        .unwrap_or_default()
}

/// `samples.tsv`, `fragment_sizes.tsv` and `gene_starts.tsv`, as the R's
/// functions take them.
fn tables(project: &Path, quality: &AtacQuality, groups: &BTreeMap<String, String>) -> Result<()> {
    for folder in ["results", "results/peaks", TABLES] {
        plain_dir(&project.join(folder))?;
    }
    let mut samples = String::from("sample\tgroup\tpaired_end\tusable_fragments\tfrip\n");
    let mut sizes = String::from("sample\tlength\tcount\n");
    let mut starts = String::from("sample\toffset\tsignal\n");
    for row in &quality.samples {
        let name = clean(&row.sample);
        writeln!(
            samples,
            "{name}\t{}\t{}\t{}\t{}",
            groups
                .get(&row.sample)
                .map_or_else(String::new, |g| clean(g)),
            row.paired,
            row.usable_fragments
                .map_or_else(String::new, |n| n.to_string()),
            number(row.frip),
        )?;
        for (length, count) in &row.fragment_sizes {
            writeln!(sizes, "{name}\t{length}\t{count}")?;
        }
        for &(offset, signal) in row.tss_profile.iter().filter(|(_, s)| s.is_finite()) {
            writeln!(starts, "{name}\t{offset}\t{signal}")?;
        }
    }
    let folder = project.join(TABLES);
    for (file, text) in [
        ("samples.tsv", samples),
        ("fragment_sizes.tsv", sizes),
        ("gene_starts.tsv", starts),
    ] {
        crate::files::write_atomic(&folder.join(file), text.as_bytes())?;
    }
    Ok(())
}

/// Runs the R without the person's R libraries and keeps what it drew as
/// `results/figures/read-quality-<name>.png`.
fn figures(
    project: &Path,
    quality: &AtacQuality,
    consensus: bool,
    rscript: &Path,
) -> Result<(Vec<GuidedFigure>, Vec<String>)> {
    let out = project.join(FOLDER);
    plain_dir(&out)?;
    let temp = tempfile::tempdir_in(&out)?;
    // Longer than Rscript's -e takes, so it runs from a file.
    let program = temp.path().join("atac-read-quality.R");
    fs::write(&program, PLOTS)?;
    let status = Command::new(rscript)
        .arg("--vanilla")
        .arg(&program)
        .arg(TABLES)
        .arg(temp.path())
        .env_remove("R_HOME")
        .env_remove("R_LIBS")
        .env_remove("R_LIBS_USER")
        .env_remove("R_LIBS_SITE")
        .current_dir(project)
        .stdin(Stdio::null())
        .status()?;
    let samples = &quality.samples;
    let measured = [
        samples
            .iter()
            .any(|s| s.fragment_sizes.iter().any(|&(_, n)| n > 0)),
        samples.iter().any(|s| !s.tss_profile.is_empty()),
        samples.iter().any(|s| s.usable_fragments.is_some()),
        samples.iter().any(|s| s.frip.is_some()),
    ];
    let missing = "the needed measurements are missing.";
    let unmeasured = [
        if samples.iter().all(|s| !s.paired) {
            "every sample is single-end: fragment sizes need paired-end reads."
        } else {
            missing
        },
        missing,
        missing,
        if consensus {
            missing
        } else {
            "there are no consensus regions: they need two or more samples with peaks."
        },
    ];
    let mut figures = Vec::new();
    let mut notes = Vec::new();
    for (((stem, label), measured), unmeasured) in FIGURES.iter().zip(measured).zip(unmeasured) {
        let source = temp.path().join(format!("{stem}.png"));
        let name = format!("read-quality-{stem}.png");
        if source.is_file() {
            fs::rename(&source, out.join(&name))?;
            figures.push(GuidedFigure {
                file: format!("{FOLDER}/{name}"),
                label: (*label).into(),
                plot: None,
                table: None,
            });
        } else {
            let reason = if !measured {
                unmeasured
            } else if !status.success() {
                "R stopped while drawing it."
            } else {
                "R couldn't draw it."
            };
            let note = format!("{label} skipped because {reason}");
            eprintln!("{note}");
            notes.push(note);
        }
    }
    Ok((figures, notes))
}
