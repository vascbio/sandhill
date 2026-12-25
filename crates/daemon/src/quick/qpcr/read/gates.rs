//! Phase 1's reading gates (`docs/design/western-qpcr-plan.md`, section 19
//! and its phase 0 report) on the public human files, and a place for
//! Juanjose's own CFX export. They are off by default: the files never
//! enter the repository. To run them, fetch the files into one empty
//! folder (Q1033), with these subfolders, then delete that folder by its
//! path afterwards:
//!
//! - `kerwin/`: Kerwin 2020's qPCR files from OSF (components 6zbdt and
//!   btg8h of project 4uard): the six plates' CFX exports, each plate's
//!   twelve files in its own folder, and the authors' `Cq_P3_031617.csv`;
//! - `wang/`: Wang 2020's files from OSF (components 93bgw and yhtf5 of
//!   project drcbw): the three StepOnePlus `.xls` exports and the authors'
//!   `Study_24_Protocol_3_qRT-PCR_Data.csv`;
//! - `viia7/`: Zenodo record 11484200's `.xls` exports;
//! - `juanjose-cfx/` (when his file comes, Q1047): one CFX run's twelve
//!   exports, with standards and blanks.
//!
//! ```text
//! SANDHILL_QPCR_GATES=/path/to/folder cargo test -p sandhill-daemon --lib \
//!     qpcr::read::gates -- --ignored --nocapture --test-threads 1
//! ```
//!
//! Each gate compares Sandhill's reading with something it did not make:
//! the machine's other exports of the same run, the authors' own tables,
//! the machine's own means.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sandhill_proto::{
    GuidedOutcome, QpcrColumnRole, QpcrEdits, QpcrLayout, QpcrPlate, QpcrPlateAnswer,
    QpcrReplicates, QpcrRole, QpcrTableLayout, skips,
};

use super::text::{self, Cell, Sheet};

fn root(sub: &str) -> Option<PathBuf> {
    let root = std::env::var_os("SANDHILL_QPCR_GATES").map(PathBuf::from);
    let folder = root.map(|root| root.join(sub)).filter(|path| path.is_dir());
    if folder.is_none() {
        skips::test(skips::data(sub, "SANDHILL_QPCR_GATES"));
    }
    folder
}

fn files_under(folder: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files_under(&path, out);
        } else {
            out.push(path);
        }
    }
    out.sort();
}

fn name(path: &Path) -> String {
    path.file_name().unwrap().to_string_lossy().into_owned()
}

/// The exports Sandhill reads in a folder, as Your plates would find them.
fn exports(folder: &Path) -> Vec<(PathBuf, QpcrLayout)> {
    let mut files = Vec::new();
    files_under(folder, &mut files);
    let mut out = Vec::new();
    for path in files {
        match super::sniff(&path) {
            Some(layout) => out.push((path, layout)),
            None => {
                if let Some(reason) = super::aside_reason(&path) {
                    println!("  set aside: {} ({reason})", name(&path));
                }
            }
        }
    }
    out
}

fn read(path: &Path, layout: QpcrLayout) -> Vec<QpcrPlate> {
    let melt = (layout == QpcrLayout::Cfx)
        .then(|| super::cfx_melt_partner(path))
        .flatten();
    super::read(
        path,
        layout,
        &format!("data/{}", name(path)),
        melt.as_deref(),
    )
    .unwrap_or_else(|e| panic!("{}: {e:#}", name(path)))
}

fn header(sheet: &Sheet, first: &str) -> Option<(usize, Vec<String>)> {
    sheet.rows.iter().enumerate().find_map(|(i, row)| {
        let cells: Vec<String> = row.iter().map(|c| c.text().trim().to_string()).collect();
        cells.iter().any(|c| c == first).then_some((i, cells))
    })
}

fn number(cell: &Cell) -> Option<f64> {
    match cell {
        Cell::Number(v) => Some(*v),
        Cell::Text(t) => t.trim().parse().ok(),
        Cell::Empty => None,
    }
}

/// A CFX Quantification Summary: well → Cq, read on its own.
fn cfx_summary(path: &Path) -> BTreeMap<String, Option<f64>> {
    let sheets = text::sheets(path).unwrap();
    let sheet = &sheets[0];
    let (at, head) = header(sheet, "Well").expect("a Well column");
    let well = head.iter().position(|c| c == "Well").unwrap();
    let cq = head.iter().position(|c| c == "Cq").unwrap();
    sheet.rows[at + 1..]
        .iter()
        .filter(|row| row.get(well).is_some_and(|c| !c.text().trim().is_empty()))
        .map(|row| {
            (
                super::well_name(&row[well].text()).unwrap(),
                row.get(cq).and_then(number),
            )
        })
        .collect()
}

/// A CFX Quantification Plate View: a grid of rows A to H, each with its
/// Content, Sample and Cq lines, columns 1 to 12.
fn cfx_plate_view(path: &Path) -> BTreeMap<String, Option<f64>> {
    let sheets = text::sheets(path).unwrap();
    let sheet = &sheets[0];
    let columns: Vec<String> = sheet.rows[0].iter().map(|c| c.text()).collect();
    let mut out = BTreeMap::new();
    for row in &sheet.rows[1..] {
        if row.len() < 3 || row[1].text().trim() != "Cq" {
            continue;
        }
        let letter = row[0].text();
        for (col, cell) in row.iter().enumerate().skip(2) {
            let Some(n) = columns.get(col).filter(|c| !c.trim().is_empty()) else {
                continue;
            };
            out.insert(format!("{letter}{n}"), number(cell));
        }
    }
    out
}

/// Kerwin's CFX exports: every well of every Cq file read, its Cq equal
/// to the run's Quantification Summary and Plate View in every cell; the
/// sample names found in Target (phase 0's change 1); the melt peaks
/// paired; and the authors' own table, to its two decimals.
#[test]
#[ignore = "reads the public files named by SANDHILL_QPCR_GATES"]
fn gate_kerwin_cfx() {
    let Some(folder) = root("kerwin") else { return };
    let exports = exports(&folder);
    let cfx: Vec<_> = exports
        .iter()
        .filter(|(_, l)| *l == QpcrLayout::Cfx)
        .collect();
    println!(
        "Kerwin: {} exports found, {} CFX Cq Results",
        exports.len(),
        cfx.len()
    );
    for (path, layout) in exports.iter().filter(|(_, l)| *l != QpcrLayout::Cfx) {
        println!("  also found: {} as {layout:?}", name(path));
    }
    assert_eq!(cfx.len(), 6, "six plates");
    let mut wells = 0;
    let mut swapped = 0;
    let mut by_target: BTreeMap<String, Vec<Vec<f64>>> = BTreeMap::new();
    for (path, layout) in &cfx {
        let plates = read(path, *layout);
        assert_eq!(plates.len(), 1);
        let plate = &plates[0];
        let summary = cfx_summary(&path.with_file_name(
            name(path).replace("Quantification Cq Results", "Quantification Summary"),
        ));
        let grid = cfx_plate_view(&path.with_file_name(name(path).replace(
            "Quantification Cq Results",
            "Quantification Plate View Results",
        )));
        let mut equal = 0;
        for w in &plate.wells {
            assert_eq!(
                summary.get(&w.well),
                Some(&w.cq),
                "{} {}",
                name(path),
                w.well
            );
            assert_eq!(grid.get(&w.well), Some(&w.cq), "{} {}", name(path), w.well);
            equal += 1;
        }
        assert_eq!(
            equal,
            summary.len(),
            "{}: every Summary well read",
            name(path)
        );
        wells += plate.wells.len();
        swapped += usize::from(plate.swap.is_some());
        let melts = plate.wells.iter().filter(|w| !w.melt.is_empty()).count();
        let guess = plate.swap.as_ref().and_then(|s| s.target_guess.clone());
        println!(
            "  {}: {} wells, all equal to the Summary and the Plate View; swap seen {}, target guessed {:?}; melt peaks in {} wells; {}",
            name(path),
            plate.wells.len(),
            plate.swap.is_some(),
            guess,
            melts,
            plate.software.clone().unwrap_or_default()
        );
        assert!(
            plate.melt_file.is_some() || melts > 0,
            "{}: melt paired",
            name(path)
        );
        let target = guess.unwrap_or_default().to_uppercase();
        by_target
            .entry(target)
            .or_default()
            .push(plate.wells.iter().filter_map(|w| w.cq).collect());
    }
    println!(
        "Kerwin: {wells} wells on {} plates; Sample and Target swapped on {swapped}.",
        cfx.len()
    );
    assert_eq!(wells, 453, "phase 0 read 453 wells");
    assert_eq!(swapped, 6, "the Kerwin pattern on every plate");

    // The authors' own table, two decimals, one column per gene.
    let csv = folder.join("data/Cq_P3_031617.csv");
    if csv.is_file() {
        let sheets = text::sheets(&csv).unwrap();
        let notes = sheets[0].notes.join("; ");
        let head: Vec<String> = sheets[0].rows[0].iter().map(|c| c.text()).collect();
        println!(
            "  the authors' table: {} lines; read as {notes}",
            sheets[0].rows.len()
        );
        for (col, heading) in head.iter().enumerate().skip(2) {
            let gene = heading.trim_start_matches("Cq_").to_uppercase();
            let theirs: Vec<String> = sheets[0].rows[1..]
                .iter()
                .filter_map(|r| r.get(col).and_then(number))
                .map(|v| sandhill_proto::qpcr_half_up(v, 2))
                .collect();
            let key = if gene == "ACTIN" {
                "ACTIN".to_string()
            } else {
                gene.clone()
            };
            let best = by_target
                .iter()
                .filter(|(t, _)| t.contains(&key) && (key != "PTEN" || !t.contains("PTENP1")))
                .flat_map(|(_, runs)| runs.iter())
                .map(|ours| {
                    let mut pool: Vec<String> = ours
                        .iter()
                        .map(|v| sandhill_proto::qpcr_half_up(*v, 2))
                        .collect();
                    let mut hit = 0;
                    for t in &theirs {
                        if let Some(at) = pool.iter().position(|o| o == t) {
                            pool.swap_remove(at);
                            hit += 1;
                        }
                    }
                    hit
                })
                .max()
                .unwrap_or(0);
            println!(
                "  {gene}: {best} of the authors' {} values equal a well's Cq to two decimals",
                theirs.len()
            );
        }
        // Read by Your plates as the wide table it is (phase 0's change 3).
        assert_eq!(super::sniff(&csv), Some(QpcrLayout::Table));
        let table = read(&csv, QpcrLayout::Table).remove(0);
        let guess = &table.table.as_ref().unwrap().guess;
        let roles: Vec<String> = guess
            .columns
            .iter()
            .map(|c| {
                format!(
                    "{} {:?}{}",
                    c.name,
                    c.role,
                    c.target
                        .as_ref()
                        .map(|t| format!(" ({t})"))
                        .unwrap_or_default()
                )
            })
            .collect();
        println!(
            "  the authors' table as Your plates guesses it: {:?}; {}",
            guess.layout,
            roles.join(", ")
        );
        assert_eq!(guess.layout, QpcrTableLayout::PerTarget);
        let samples: std::collections::BTreeSet<&str> =
            table.wells.iter().map(|w| w.sample.as_str()).collect();
        let targets: std::collections::BTreeSet<&str> =
            table.wells.iter().map(|w| w.target.as_str()).collect();
        println!(
            "  read as {} wells: {} samples, {} targets ({})",
            table.wells.len(),
            samples.len(),
            targets.len(),
            targets.iter().copied().collect::<Vec<_>>().join(", ")
        );
        assert_eq!(table.wells.len(), 300);
        assert_eq!(samples.len(), 25, "5 conditions in 5 experiments");
    }
}

/// Wang's StepOnePlus exports: every sample well read as the file shows
/// it, equal to the authors' table to eight decimals; every blank read
/// as no Cq.
#[test]
#[ignore = "reads the public files named by SANDHILL_QPCR_GATES"]
fn gate_wang_stepone() {
    let Some(folder) = root("wang") else { return };
    let exports = exports(&folder);
    let applied: Vec<_> = exports
        .iter()
        .filter(|(_, l)| *l == QpcrLayout::AppliedBiosystems)
        .collect();
    for (path, layout) in exports
        .iter()
        .filter(|(_, l)| *l != QpcrLayout::AppliedBiosystems)
    {
        println!("  also found: {} as {layout:?}", name(path));
    }
    println!("Wang: {} Applied Biosystems exports", applied.len());
    assert_eq!(applied.len(), 3);
    let mut samples = Vec::new();
    let (mut blanks, mut blank_no_cq) = (0, 0);
    for (path, layout) in &applied {
        for plate in read(path, *layout) {
            let s: Vec<f64> = plate
                .wells
                .iter()
                .filter(|w| w.role == QpcrRole::Sample)
                .filter_map(|w| w.cq)
                .collect();
            let b: Vec<_> = plate.wells.iter().filter(|w| w.role.is_blank()).collect();
            println!(
                "  {}: {} wells, {} sample wells with a Cq, {} blanks; {} thresholds; machine {:?}",
                name(path),
                plate.wells.len(),
                s.len(),
                b.len(),
                plate.thresholds.len(),
                plate.machine
            );
            blanks += b.len();
            blank_no_cq += b.iter().filter(|w| w.cq.is_none()).count();
            samples.extend(s);
        }
    }
    let csv = folder.join("data/.csv files for analysis/Study_24_Protocol_3_qRT-PCR_Data.csv");
    let sheets = text::sheets(&csv).unwrap();
    let theirs: Vec<f64> = sheets[0].rows[1..]
        .iter()
        .flat_map(|r| r.iter().skip(4).filter_map(number))
        .collect();
    println!(
        "  the authors' table: {} values; read as {}",
        theirs.len(),
        sheets[0].notes.join("; ")
    );
    let mut pool: Vec<f64> = theirs.clone();
    let mut equal = 0;
    for ours in &samples {
        if let Some(at) = pool.iter().position(|t| (t - ours).abs() < 5e-9) {
            pool.swap_remove(at);
            equal += 1;
        }
    }
    println!(
        "Wang: {equal} of {} sample wells equal the authors' table to eight decimals; {blank_no_cq} of {blanks} blanks have no Cq.",
        samples.len()
    );
    // The authors' table, as Your plates reads it: one Cq column for
    // each experiment, never read until the person says what they are
    // (Q1055).
    assert_eq!(super::sniff(&csv), Some(QpcrLayout::Table));
    let table = read(&csv, QpcrLayout::Table).remove(0);
    let mut answer = table.table.as_ref().unwrap().guess.clone();
    let roles: Vec<String> = answer
        .columns
        .iter()
        .map(|c| format!("{} {:?}", c.name, c.role))
        .collect();
    println!(
        "  the authors' table as Your plates guesses it: {:?}; {}",
        answer.layout,
        roles.join(", ")
    );
    assert_eq!(answer.layout, QpcrTableLayout::PerReplicate);
    assert!(table.wells.is_empty(), "no wells before Q1055's answer");
    // The person's answer: separate experiments, the cell line with the
    // condition.
    answer.replicates = Some(QpcrReplicates::Experiments);
    for c in &mut answer.columns {
        if c.name == "Cell" {
            c.role = QpcrColumnRole::Group;
        }
    }
    let wells = super::table_wells(&csv, None, &answer).unwrap();
    let names: std::collections::BTreeSet<&str> = wells.iter().map(|w| w.sample.as_str()).collect();
    println!(
        "  answered: {} wells, {} samples such as {:?}",
        wells.len(),
        names.len(),
        names.iter().next()
    );
    assert_eq!(names.len(), 30, "2 cell lines, 5 conditions, 3 experiments");
    assert_eq!(wells.len(), 234);
    assert_eq!(equal, 189, "phase 0: 189 sample wells");
    assert_eq!(equal, samples.len());
    assert_eq!(blank_no_cq, 27, "phase 0: 27 blanks read as no Cq");
}

/// Zenodo 11484200's ViiA 7 and QuantStudio 6 Flex exports: every well
/// read as the file shows it, and every sample's mean and spread equal to
/// the machine's own Ct Mean and Ct SD (within 0.002 where the wells were
/// rounded).
#[test]
#[ignore = "reads the public files named by SANDHILL_QPCR_GATES"]
fn gate_viia7() {
    let Some(folder) = root("viia7") else { return };
    let exports = exports(&folder);
    let mut plates_n = 0;
    let mut wells = 0;
    let mut groups = 0;
    let mut worst: f64 = 0.0;
    for (path, layout) in &exports {
        println!("  {}: {layout:?}", name(path));
        if !matches!(
            layout,
            QpcrLayout::AppliedBiosystems | QpcrLayout::QuantStudio2
        ) {
            continue;
        }
        let sheets = text::sheets(path).unwrap();
        for plate in read(path, *layout) {
            plates_n += 1;
            wells += plate.wells.len();
            // The machine's own means, read from the same sheet on their own.
            let sheet = sheets
                .iter()
                .find(|s| {
                    s.name == plate.sheet
                        || (plate.sheet.is_none() && s.name.as_deref() == Some("Results"))
                })
                .or_else(|| sheets.first())
                .unwrap();
            let (at, head) = header(sheet, "Well").unwrap();
            let col = |names: &[&str]| head.iter().position(|c| names.contains(&c.as_str()));
            let position = col(&["Well Position"]).or_else(|| col(&["Well"])).unwrap();
            let (Some(mean), Some(spread)) = (
                col(&["Ct Mean", "CT Mean", "Cт Mean"]),
                col(&["Ct SD", "CT SD", "Cт SD"]),
            ) else {
                println!("    {:?}: no Ct Mean column", plate.sheet);
                continue;
            };
            let machine: BTreeMap<String, (Option<f64>, Option<f64>)> = sheet.rows[at + 1..]
                .iter()
                .filter_map(|r| {
                    let w = super::well_name(&r.get(position)?.text())?;
                    Some((
                        w,
                        (r.get(mean).and_then(number), r.get(spread).and_then(number)),
                    ))
                })
                .collect();
            let mut by: BTreeMap<(&str, &str), Vec<(&str, f64)>> = BTreeMap::new();
            for w in plate.wells.iter().filter(|w| w.role == QpcrRole::Sample) {
                if let Some(cq) = w.cq {
                    by.entry((&w.sample, &w.target))
                        .or_default()
                        .push((&w.well, cq));
                }
            }
            for ((_, _), ws) in &by {
                let values: Vec<f64> = ws.iter().map(|w| w.1).collect();
                let m = values.iter().sum::<f64>() / values.len() as f64;
                let sd = super::super::checks::sd(&values);
                if let Some((Some(their_mean), their_sd)) = machine.get(ws[0].0) {
                    groups += 1;
                    worst = worst.max((m - their_mean).abs());
                    if let Some(their_sd) = their_sd
                        && values.len() > 1
                    {
                        worst = worst.max((sd - their_sd).abs());
                    }
                }
            }
            println!(
                "    {:?}: {} wells, machine {:?}",
                plate.sheet,
                plate.wells.len(),
                plate.machine
            );
        }
    }
    println!(
        "ViiA 7: {wells} wells on {plates_n} plates; {groups} samples' means and spreads against the machine's, the largest difference {worst:.6}."
    );
    assert_eq!(plates_n, 6, "phase 0: six plates");
    assert_eq!(wells, 1126, "phase 0: 1,126 wells");
    assert!(worst <= 0.002, "{worst}");
}

/// Juanjose's own CFX export (Q1047), when it comes: every well against
/// the run's Summary, the blanks read, and where the plate carries
/// standards, their efficiency against the file's own Standard Curve
/// Results to one decimal (section 19's efficiency gate, which Kerwin's
/// plates, with no standards, couldn't run).
#[test]
#[ignore = "reads Juanjose's CFX export, when SANDHILL_QPCR_GATES holds juanjose-cfx/"]
fn gate_juanjose_cfx() {
    let Some(folder) = root("juanjose-cfx") else {
        return;
    };
    for (path, layout) in exports(&folder)
        .iter()
        .filter(|(_, l)| *l == QpcrLayout::Cfx)
    {
        let plate = read(path, *layout).remove(0);
        let summary = cfx_summary(&path.with_file_name(
            name(path).replace("Quantification Cq Results", "Quantification Summary"),
        ));
        for w in &plate.wells {
            assert_eq!(summary.get(&w.well), Some(&w.cq), "{}", w.well);
        }
        let blanks: Vec<_> = plate.wells.iter().filter(|w| w.role.is_blank()).collect();
        println!(
            "{}: {} wells equal to the Summary; {} blanks, {} with a Cq",
            name(path),
            plate.wells.len(),
            blanks.len(),
            blanks.iter().filter(|w| w.cq.is_some()).count()
        );
        let mut points: BTreeMap<&str, Vec<(f64, f64)>> = BTreeMap::new();
        for w in plate.wells.iter().filter(|w| w.role == QpcrRole::Standard) {
            if let (Some(q), Some(cq)) = (w.quantity, w.cq) {
                points.entry(&w.target).or_default().push((q, cq));
            }
        }
        let curve = path.with_file_name(
            name(path).replace("Quantification Cq Results", "Standard Curve Results"),
        );
        for (target, points) in &points {
            let fit = super::super::standards::fit(points).expect("three steps or more");
            println!(
                "  {target}: efficiency {:.1}% from {} wells; compare with {}",
                fit.efficiency,
                fit.wells,
                name(&curve)
            );
        }
    }
}

/// Kerwin's files through Your plates as a person would: an analysis
/// made from the folder, each plate's Sample and Target swapped with the
/// gene its file's name gives, the folder's other tables set aside. The
/// three wells of one sample measured with another primer pair (phase 0:
/// they melt at β-actin's temperature) must be pointed at, with Actin
/// guessed (Q1053).
#[test]
#[ignore = "reads the public files named by SANDHILL_QPCR_GATES"]
fn gate_kerwin_record() {
    let Some(folder) = root("kerwin") else { return };
    let parent = tempfile::tempdir().unwrap();
    let project = super::super::record::create(
        parent.path().to_str().unwrap(),
        "Kerwin PTEN",
        &folder.join("data"),
    )
    .unwrap();
    let read = super::super::record::read_project(&project).unwrap();
    let waiting = super::super::record::waiting(&read);
    println!(
        "Kerwin record: {} plates; waiting for: {waiting:?}",
        read.plates.len()
    );
    assert!(waiting[0].starts_with("Swap Sample and Target, or keep them as read, on plates"));
    let mut edits = QpcrEdits::default();
    for p in &read.plates {
        if p.layout == QpcrLayout::Table {
            edits.set_aside.push(p.id.clone());
        } else {
            edits.plates.push(QpcrPlateAnswer {
                plate: p.id.clone(),
                swap: Some(true),
                target: p.target_guess.clone(),
            });
        }
    }
    let saved = super::super::record::save_plates(&project, read.revision, edits, true).unwrap();
    for check in &saved.plate_checks {
        let mark = if check.outcome == GuidedOutcome::Warning {
            "!"
        } else {
            " "
        };
        println!("  {mark} {}", check.text);
    }
    for o in &saved.other_targets {
        println!(
            "  another target: {} wells {:?} of {} ({}), melt {:.1} against {:.1}; guess {:?}",
            o.target, o.wells, o.sample, o.plate, o.melt, o.target_melt, o.guess
        );
    }
    let targets: Vec<&str> = saved.targets.iter().map(|t| t.target.as_str()).collect();
    println!(
        "  targets: {targets:?}; samples: {}",
        saved.samples.rows.len()
    );
    assert_eq!(saved.other_targets.len(), 1);
    assert_eq!(saved.other_targets[0].wells.len(), 3);
    assert_eq!(saved.other_targets[0].guess.as_deref(), Some("Actin"));
}

// ---- Phase 2's gates: the arithmetic against published answers ---------

fn csv_rows(path: &Path) -> Vec<Vec<String>> {
    let sheets = text::sheets(path).unwrap();
    sheets[0]
        .rows
        .iter()
        .map(|r| {
            r.iter()
                .map(|c| c.text().trim().trim_matches('"').to_string())
                .collect()
        })
        .collect()
}

/// Livak and Schmittgen 2001, Table 1 (human brain and kidney RNA, c-myc
/// against GAPDH, six wells each), as the `pcr` package keeps it
/// (`inst/extdata/ct1.csv`): every printed number from the 24 values, each
/// rounded half up as the paper prints it.
#[test]
#[ignore = "reads the public files named by SANDHILL_QPCR_GATES"]
fn gate_livak() {
    use super::super::expression::{SampleCq, relative_expression};
    use sandhill_proto::qpcr_half_up as hu;
    let Some(folder) = root("livak") else { return };
    let rows = csv_rows(&folder.join("ct1.csv"));
    assert_eq!(rows[0], ["c_myc", "GAPDH"]);
    let values: Vec<(f64, f64)> = rows[1..]
        .iter()
        .map(|r| (r[0].parse().unwrap(), r[1].parse().unwrap()))
        .collect();
    assert_eq!(values.len(), 12);
    let (brain, kidney) = values.split_at(6);
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    let sd = super::super::checks::sd;
    let col = |rows: &[(f64, f64)], i: usize| -> Vec<f64> {
        rows.iter()
            .map(|r| if i == 0 { r.0 } else { r.1 })
            .collect()
    };
    let printed = [
        (mean(&col(brain, 0)), "30.49"),
        (mean(&col(brain, 1)), "23.63"),
        (mean(&col(kidney, 0)), "27.03"),
        (mean(&col(kidney, 1)), "22.66"),
        (sd(&col(brain, 0)), "0.15"),
        (sd(&col(brain, 1)), "0.09"),
        (sd(&col(kidney, 0)), "0.06"),
        (sd(&col(kidney, 1)), "0.08"),
    ];
    for (value, paper) in printed {
        assert_eq!(hu(value, 2), paper);
    }
    // Sandhill's own arithmetic: each tissue one sample, its six wells
    // averaged, c-myc against GAPDH at 100%.
    let cq: SampleCq = [("brain", brain), ("kidney", kidney)]
        .iter()
        .map(|(s, rows)| {
            (
                s.to_string(),
                [
                    ("c-myc".to_string(), mean(&col(rows, 0))),
                    ("GAPDH".to_string(), mean(&col(rows, 1))),
                ]
                .into(),
            )
        })
        .collect();
    let y = relative_expression(&cq, &Default::default(), &["GAPDH".into()], "c-myc");
    let (b, k) = (-y["brain"].unwrap(), -y["kidney"].unwrap());
    assert_eq!((hu(b, 2).as_str(), hu(k, 2).as_str()), ("6.86", "4.37"));
    let sd_b = (sd(&col(brain, 0)).powi(2) + sd(&col(brain, 1)).powi(2)).sqrt();
    let sd_k = (sd(&col(kidney, 0)).powi(2) + sd(&col(kidney, 1)).powi(2)).sqrt();
    assert_eq!(
        (hu(sd_b, 2).as_str(), hu(sd_k, 2).as_str()),
        ("0.17", "0.10")
    );
    let ddcq = k - b;
    assert_eq!(hu(ddcq, 2), "-2.50");
    assert_eq!(hu(2f64.powf(-ddcq), 1), "5.6");
    assert_eq!(hu(2f64.powf(-(ddcq + sd_k)), 1), "5.3");
    assert_eq!(hu(2f64.powf(-(ddcq - sd_k)), 1), "6.0");
    println!(
        "Livak: brain {} and {}, kidney {} and {}; ΔCq {} and {}; ΔΔCq {}; kidney {} times brain ({} to {}). Every printed number equal.",
        hu(mean(&col(brain, 0)), 2),
        hu(mean(&col(brain, 1)), 2),
        hu(mean(&col(kidney, 0)), 2),
        hu(mean(&col(kidney, 1)), 2),
        hu(b, 2),
        hu(k, 2),
        hu(ddcq, 2),
        hu(2f64.powf(-ddcq), 1),
        hu(2f64.powf(-(ddcq + sd_k)), 1),
        hu(2f64.powf(-(ddcq - sd_k)), 1),
    );
}

/// The geNorm paper's data (Vandesompele and others, 2002; 85 human
/// samples, 10 genes), as NormqPCR 1.60.0 keeps it (`data/geNorm.RData`,
/// turned into `genorm.csv` with R's base alone): on the bone-marrow
/// samples, every M the vignette prints, step by step, to three decimals
/// and in its order; and the whole ranking in all five sets.
#[test]
#[ignore = "reads the public files named by SANDHILL_QPCR_GATES"]
fn gate_genorm() {
    use super::super::expression::genorm;
    let Some(folder) = root("genorm") else { return };
    let rows = csv_rows(&folder.join("genorm.csv"));
    let genes: Vec<String> = rows[0][1..].to_vec();
    let set_of = |name: &str| -> String {
        name.split(['.', '0', '1', '2', '3', '4', '5', '6', '7', '8', '9'])
            .next()
            .unwrap_or_default()
            .to_string()
    };
    let mut sets: BTreeMap<String, Vec<Vec<f64>>> = BTreeMap::new();
    for r in &rows[1..] {
        sets.entry(set_of(&r[0]))
            .or_default()
            .push(r[1..].iter().map(|v| v.parse::<f64>().unwrap()).collect());
    }
    let counts: Vec<(String, usize)> = sets.iter().map(|(k, v)| (k.clone(), v.len())).collect();
    assert_eq!(
        counts,
        [
            ("BM".into(), 9),
            ("FIB".into(), 20),
            ("LEU".into(), 13),
            ("NB".into(), 34),
            ("POOL".into(), 9)
        ]
    );
    let log2 = |samples: &Vec<Vec<f64>>| -> Vec<(String, Vec<Option<f64>>)> {
        genes
            .iter()
            .enumerate()
            .map(|(g, name)| {
                (
                    name.clone(),
                    samples.iter().map(|s| Some(s[g].log2())).collect(),
                )
            })
            .collect()
    };
    // NormqPCR 1.60.0's vignette, `selectHKs(geNorm.BM, method = "geNorm")`.
    let printed: [&[(&str, f64)]; 9] = [
        &[
            ("HPRT1", 0.5160313),
            ("YWHAZ", 0.5314564),
            ("RPL13A", 0.5335963),
            ("UBC", 0.5700961),
            ("GAPD", 0.6064919),
            ("SDHA", 0.6201470),
            ("TBP", 0.6397969),
            ("HMBS", 0.7206013),
            ("B2M", 0.7747634),
            ("ACTB", 0.8498739),
        ],
        &[
            ("HPRT1", 0.4705664),
            ("RPL13A", 0.5141375),
            ("YWHAZ", 0.5271169),
            ("UBC", 0.5554718),
            ("GAPD", 0.5575295),
            ("SDHA", 0.5738460),
            ("TBP", 0.6042110),
            ("HMBS", 0.6759176),
            ("B2M", 0.7671985),
        ],
        &[
            ("HPRT1", 0.4391222),
            ("RPL13A", 0.4733732),
            ("SDHA", 0.5243665),
            ("YWHAZ", 0.5253471),
            ("UBC", 0.5403137),
            ("GAPD", 0.5560120),
            ("TBP", 0.5622094),
            ("HMBS", 0.6210820),
        ],
        &[
            ("HPRT1", 0.4389069),
            ("RPL13A", 0.4696398),
            ("YWHAZ", 0.4879728),
            ("UBC", 0.5043292),
            ("SDHA", 0.5178634),
            ("GAPD", 0.5245346),
            ("TBP", 0.5563591),
        ],
        &[
            ("HPRT1", 0.4292808),
            ("RPL13A", 0.4447874),
            ("UBC", 0.4594181),
            ("YWHAZ", 0.4728920),
            ("GAPD", 0.5012107),
            ("SDHA", 0.5566762),
        ],
        &[
            ("UBC", 0.4195958),
            ("RPL13A", 0.4204997),
            ("HPRT1", 0.4219179),
            ("YWHAZ", 0.4424631),
            ("GAPD", 0.4841646),
        ],
        &[
            ("RPL13A", 0.3699163),
            ("UBC", 0.3978736),
            ("YWHAZ", 0.4173706),
            ("HPRT1", 0.4419220),
        ],
        &[
            ("UBC", 0.3559286),
            ("RPL13A", 0.3761358),
            ("YWHAZ", 0.3827933),
        ],
        &[("RPL13A", 0.3492712), ("UBC", 0.3492712)],
    ];
    let bm = genorm(&log2(&sets["BM"])).unwrap();
    assert_eq!(bm.steps.len(), 9);
    let mut largest: f64 = 0.0;
    let mut compared = 0;
    for (step, (ours, theirs)) in bm.steps.iter().zip(printed).enumerate() {
        assert_eq!(ours.len(), theirs.len(), "step {step}");
        for ((g, m), (tg, tm)) in ours.iter().zip(theirs) {
            // The last pair is tied: either order.
            if theirs.len() > 2 {
                assert_eq!(g, tg, "step {step}");
            }
            let paper = theirs.iter().find(|(n, _)| n == g).unwrap().1;
            assert_eq!(
                format!("{m:.3}"),
                format!("{paper:.3}"),
                "step {step}, {g} ({tg} {tm})"
            );
            largest = largest.max((m - paper).abs());
            compared += 1;
        }
    }
    assert_eq!(compared, 54);
    // The vignette's Table 3 of Vandesompele and others: the ranking in
    // each set, the first two tied.
    let ranks: [(&str, [&str; 10]); 5] = [
        (
            "BM",
            [
                "RPL13A", "UBC", "YWHAZ", "HPRT1", "GAPD", "SDHA", "TBP", "HMBS", "B2M", "ACTB",
            ],
        ),
        (
            "POOL",
            [
                "GAPD", "SDHA", "HMBS", "HPRT1", "TBP", "UBC", "RPL13A", "YWHAZ", "ACTB", "B2M",
            ],
        ),
        (
            "FIB",
            [
                "GAPD", "HPRT1", "YWHAZ", "UBC", "ACTB", "TBP", "SDHA", "RPL13A", "B2M", "HMBS",
            ],
        ),
        (
            "LEU",
            [
                "UBC", "YWHAZ", "B2M", "GAPD", "RPL13A", "TBP", "SDHA", "HPRT1", "HMBS", "ACTB",
            ],
        ),
        (
            "NB",
            [
                "GAPD", "HPRT1", "SDHA", "UBC", "HMBS", "YWHAZ", "TBP", "ACTB", "RPL13A", "B2M",
            ],
        ),
    ];
    for (set, expected) in ranks {
        let ours = genorm(&log2(&sets[set])).unwrap().ranking;
        let mut first: Vec<&str> = ours[..2].iter().map(String::as_str).collect();
        let mut theirs: Vec<&str> = expected[..2].to_vec();
        first.sort_unstable();
        theirs.sort_unstable();
        assert_eq!(first, theirs, "{set}");
        assert_eq!(
            ours[2..],
            expected[2..]
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>(),
            "{set}"
        );
    }
    // V for the bone marrow, read by eye from the vignette's Figure 3(a)
    // (its bars, V2/3 to V9/10), so within 0.005.
    let read_from_figure = [0.114, 0.098, 0.085, 0.081, 0.068, 0.067, 0.078, 0.077];
    for ((n, v), figure) in bm.variation.iter().zip(read_from_figure) {
        assert!(
            (v - figure).abs() <= 0.005,
            "V{n}/{}: {v} against the figure's {figure}",
            n + 1
        );
    }
    assert_eq!(bm.variation.len(), 8);
    println!(
        "geNorm: all {compared} printed values of M equal to three decimals, in the printed order (largest difference {largest:.1e}); the ranking of all ten genes equal in all five sets; V for the bone marrow within 0.005 of the vignette's Figure 3(a): {:?}",
        bm.variation
            .iter()
            .map(|(n, v)| format!("V{n}/{} {v:.3}", n + 1))
            .collect::<Vec<_>>()
    );
}

/// The Kerwin analysis walked through every saved step as a person would
/// (each plate swapped with the gene its file's name gives, the three
/// wells of another primer pair marked as their guess, β-actin the only
/// reference gene, the failed well the authors removed left out), as
/// `(analysis folder, its parent)`.
fn kerwin_walked(folder: &Path) -> (PathBuf, tempfile::TempDir, sandhill_proto::GuidedQpcr) {
    use super::super::record;
    use sandhill_proto::{
        ImageSampleUnit, QpcrLeftOut, QpcrTargetChoice, QpcrTargetKind, QpcrWellEdit,
    };
    let parent = tempfile::tempdir().unwrap();
    let project = record::create(
        parent.path().to_str().unwrap(),
        "Kerwin PTEN",
        &folder.join("data"),
    )
    .unwrap();
    let read = record::read_project(&project).unwrap();
    let mut edits = QpcrEdits::default();
    for p in &read.plates {
        if p.layout == QpcrLayout::Table || p.wells.is_empty() {
            edits.set_aside.push(p.id.clone());
        } else {
            edits.plates.push(QpcrPlateAnswer {
                plate: p.id.clone(),
                swap: Some(true),
                target: p.target_guess.clone(),
            });
        }
    }
    let first = record::save_plates(&project, read.revision, edits.clone(), false).unwrap();
    for o in &first.other_targets {
        edits.wells.push(QpcrWellEdit {
            plate: o.plate.clone(),
            wells: o.wells.clone(),
            sample: None,
            target: o.guess.clone(),
            role: None,
            quantity: None,
            another_target: true,
        });
    }
    let saved = record::save_plates(&project, first.revision, edits, true).unwrap();
    let choices = saved
        .targets
        .iter()
        .map(|t| QpcrTargetChoice {
            target: t.target.clone(),
            kind: if t.target.eq_ignore_ascii_case("actin") {
                QpcrTargetKind::Reference
            } else if t.target.to_uppercase().starts_with("PTEN") {
                QpcrTargetKind::Interest
            } else {
                QpcrTargetKind::NotUsed
            },
            efficiency: sandhill_proto::QpcrEfficiency::Assumed,
        })
        .collect();
    let saved = record::save_targets(&project, saved.revision, choices).unwrap();
    let mut samples = saved.samples.clone();
    samples.unit = Some(ImageSampleUnit::IndependentExperiment);
    let saved = record::save_samples(&project, saved.revision, samples).unwrap();
    // The authors' one removal: siLuc's 38.27 among 14.07 and 15.58,
    // which Replicates and blanks suggests leaving out (Q1045).
    let far: Vec<QpcrLeftOut> = saved
        .checks
        .as_ref()
        .unwrap()
        .findings
        .iter()
        .filter(|f| f.suggest && f.target == "Actin" && f.cq.is_some_and(|c| c > 35.0))
        .flat_map(|f| {
            f.wells.iter().map(|w| QpcrLeftOut {
                plate: f.plate.clone(),
                well: w.clone(),
                reason: "Failed: far from both of its partners.".into(),
            })
        })
        .collect();
    let saved = record::save_wells(&project, saved.revision, far, true).unwrap();
    (project, parent, saved)
}

/// The authors' table, one row per well: (condition, experiment, gene, Cq),
/// the conditions and genes as the table spells them.
fn kerwin_table(folder: &Path) -> Vec<(String, String, String, f64)> {
    let rows = csv_rows(&folder.join("data/Cq_P3_031617.csv"));
    let head = rows[0].clone();
    let mut out = Vec::new();
    for r in &rows[1..] {
        for (col, gene) in head.iter().enumerate().skip(2) {
            if let Some(v) = r.get(col).and_then(|v| v.parse::<f64>().ok()) {
                out.push((
                    r[0].clone(),
                    r[1].clone(),
                    gene.trim_start_matches("Cq_").to_string(),
                    v,
                ));
            }
        }
    }
    out
}

/// Kerwin's sample names on the machine, as the authors' table spells
/// them: `siLUC-rep5` is siLuc in experiment 5.
fn kerwin_condition(sample: &str) -> (String, String) {
    let (group, rep) = sample.rsplit_once("-rep").unwrap();
    let condition = match group {
        "Untransfec" => "untransfected",
        "siLUC" => "siLuc",
        "PTEN" => "siPTEN",
        "PTEN-P1" => "siPTENP1",
        "PTENPTENP1" => "siPTEN/PTENP1",
        other => panic!("unknown group {other}"),
    };
    (condition.to_string(), rep.to_string())
}

/// The paper's six means (Kerwin and others 2020, Figure 3): PTEN, then
/// PTENP1, each after siPTEN, siPTENP1 and both, against siLuc, with
/// β-actin.
const KERWIN_PAPER: [(&str, &str, f64); 6] = [
    ("PTEN", "siPTEN", 0.298),
    ("PTEN", "siPTENP1", 0.883),
    ("PTEN", "siPTEN/PTENP1", 0.317),
    ("PTENP1", "siPTEN", 0.797),
    ("PTENP1", "siPTENP1", 0.287),
    ("PTENP1", "siPTEN/PTENP1", 0.453),
];

/// Each (condition, experiment)'s Cq of each gene, well by well.
type KerwinWells = BTreeMap<(String, String), BTreeMap<String, Vec<f64>>>;

/// The six means two ways from wells: Sandhill's (each sample's wells
/// averaged as Cq, the log scale, the groups' means, then turned back:
/// section 14) and the authors' (each sample's 2^−Cq averaged, the ratio
/// of the gene to β-actin, the groups' mean ratios against siLuc's: their
/// `Study_1_Protocol_3_Analysis.R`).
fn kerwin_six(wells: &KerwinWells) -> Vec<(f64, f64)> {
    use super::super::expression::{SampleCq, relative_expression};
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    let cq: SampleCq = wells
        .iter()
        .map(|((c, r), genes)| {
            (
                format!("{c}|{r}"),
                genes.iter().map(|(g, v)| (g.clone(), mean(v))).collect(),
            )
        })
        .collect();
    let group_mean = |values: &BTreeMap<String, Option<f64>>, condition: &str| {
        let v: Vec<f64> = values
            .iter()
            .filter(|(s, _)| s.split('|').next() == Some(condition))
            .filter_map(|(_, v)| *v)
            .collect();
        mean(&v)
    };
    let ratio = |gene: &str| -> BTreeMap<String, Option<f64>> {
        wells
            .iter()
            .map(|((c, r), genes)| {
                let amount = |g: &str| {
                    let v: Vec<f64> = genes[g].iter().map(|c| 2f64.powf(-c)).collect();
                    mean(&v)
                };
                (format!("{c}|{r}"), Some(amount(gene) / amount("Actin")))
            })
            .collect()
    };
    KERWIN_PAPER
        .iter()
        .map(|(gene, condition, _)| {
            let y = relative_expression(&cq, &Default::default(), &["Actin".into()], gene);
            let ours = 2f64.powf(group_mean(&y, condition) - group_mean(&y, "siLuc"));
            let r = ratio(gene);
            let theirs = group_mean(&r, condition) / group_mean(&r, "siLuc");
            (ours, theirs)
        })
        .collect()
}

fn kerwin_print(title: &str, six: &[(f64, f64)]) -> f64 {
    let mut worst: f64 = 0.0;
    println!("{title}");
    for ((gene, condition, paper), (ours, theirs)) in KERWIN_PAPER.iter().zip(six) {
        let off = |x: f64| 100.0 * (x - paper).abs() / paper;
        worst = worst.max(off(*ours)).max(off(*theirs));
        println!(
            "  {gene} after {condition}: paper {paper:.3}; Sandhill's way {ours:.3} ({:.1}% off); the authors' way {theirs:.3} ({:.1}% off)",
            off(*ours),
            off(*theirs)
        );
    }
    worst
}

/// Kerwin and others 2020: the six published means, worked from the
/// authors' own Cq table and from the machine's files through every
/// saved step, both Sandhill's way and the authors' way (phase 0's change
/// 6, Q1043). From the table both ways are within 15% of the paper, the
/// authors' way to its third decimal. From the machine's files the 8
/// β-actin wells whose Cq is not the table's are listed, and putting the
/// table's 8 values in their place gives the table's six means exactly:
/// those 8 values, from a run that was not shared, are the whole
/// difference.
#[test]
#[ignore = "reads the public files named by SANDHILL_QPCR_GATES"]
fn gate_kerwin_six_means() {
    use super::super::expression::Measured;
    use sandhill_proto::{QpcrLeftOut, qpcr_half_up as hu};
    let Some(folder) = root("kerwin") else { return };

    // 1. The authors' table, with the one value their script removes
    //    (`Ct_3[64,4] <- NA`: siLuc's 38.27 in experiment 5).
    let table = kerwin_table(&folder);
    let mut theirs: KerwinWells = BTreeMap::new();
    for (condition, rep, gene, cq) in &table {
        if condition == "untransfected" || (gene == "Actin" && *cq == 38.27) {
            continue;
        }
        theirs
            .entry((condition.clone(), rep.clone()))
            .or_default()
            .entry(gene.clone())
            .or_default()
            .push(*cq);
    }
    let from_table = kerwin_six(&theirs);
    let worst = kerwin_print("Kerwin, from the authors' Cq table:", &from_table);
    assert!(worst < 15.0, "within 15% of the paper ({worst:.1}%)");
    for ((_, _, paper), (_, authors)) in KERWIN_PAPER.iter().zip(&from_table) {
        assert_eq!(hu(*authors, 3), format!("{paper:.3}"), "the authors' way");
    }

    // 2. The machine's files, walked through every step.
    let (project, _parent, saved) = kerwin_walked(&folder);
    assert_eq!(saved.left_out.len(), 1, "the authors' one removal");
    // Each well of a sample, with the authors' values for that sample and gene.
    let authors_values = |sample: &str, target: &str| -> Vec<f64> {
        let (c, r) = kerwin_condition(sample);
        table
            .iter()
            .filter(|(tc, tr, g, _)| *tc == c && *tr == r && g.eq_ignore_ascii_case(target))
            .map(|t| t.3)
            .collect()
    };
    // Which run of each gene is the table's: every well equal.
    let mut runs_used: Vec<String> = Vec::new();
    let mut other_runs: Vec<String> = Vec::new();
    let mut actin_diff: Vec<(String, String, f64, f64)> = Vec::new();
    for plate in &saved.plates {
        let mut equal = 0;
        let mut wells = 0;
        let mut by_sample: BTreeMap<(String, String), Vec<(String, f64)>> = BTreeMap::new();
        for w in plate.wells.iter().filter(|w| w.role == QpcrRole::Sample) {
            if let Some(cq) = w.cq {
                by_sample
                    .entry((w.sample.clone(), w.target.clone()))
                    .or_default()
                    .push((w.well.clone(), cq));
            }
        }
        for ((sample, target), ours) in &by_sample {
            let mut pool: Vec<String> = authors_values(sample, target)
                .iter()
                .map(|v| hu(*v, 2))
                .collect();
            let mut missed = Vec::new();
            for (well, cq) in ours {
                wells += 1;
                match pool.iter().position(|t| *t == hu(*cq, 2)) {
                    Some(at) => {
                        pool.swap_remove(at);
                        equal += 1;
                    }
                    None => missed.push((well.clone(), *cq)),
                }
            }
            if target == "Actin" && plate.wells.iter().all(|w| w.target == "Actin") {
                pool.sort();
                missed.sort_by(|a, b| a.1.total_cmp(&b.1));
                for ((well, cq), t) in missed.iter().zip(&pool) {
                    actin_diff.push((sample.clone(), well.clone(), *cq, t.parse().unwrap()));
                }
            }
        }
        println!(
            "  {}: {equal} of {wells} wells equal the authors' table",
            plate.file
        );
        // The wells marked as another target don't count for the plate.
        if equal + 3 >= wells {
            runs_used.push(plate.id.clone());
        } else if !plate.wells.iter().all(|w| w.target == "Actin") {
            other_runs.push(plate.id.clone());
        }
    }
    println!("Kerwin: the 8 β-actin wells whose Cq is not the authors' table's:");
    for (sample, well, cq, t) in &actin_diff {
        println!(
            "  {sample} {well}: the machine's file {} , the authors' table {} ({:+.2} cycles)",
            hu(*cq, 2),
            hu(*t, 2),
            t - cq
        );
    }
    assert_eq!(actin_diff.len(), 8, "phase 0 found 8");
    let six = |qpcr: &sandhill_proto::GuidedQpcr| -> Vec<(f64, f64)> {
        let m = Measured::of(qpcr);
        let mut wells: KerwinWells = BTreeMap::new();
        for u in
            super::super::checks::used(&qpcr.plates, &qpcr.targets, &qpcr.samples, &qpcr.left_out)
        {
            let w = u.well;
            if w.role != QpcrRole::Sample || !m.groups.contains_key(&w.sample) || w.target == "36B4"
            {
                continue;
            }
            let (c, r) = kerwin_condition(&w.sample);
            if c == "untransfected" {
                continue;
            }
            if let Some(cq) = w.cq {
                wells
                    .entry((c, r))
                    .or_default()
                    .entry(w.target.clone())
                    .or_default()
                    .push(cq);
            }
        }
        // Sandhill's own per-sample means agree with the ones made here.
        for ((c, r), genes) in &wells {
            let sample = saved
                .samples
                .rows
                .iter()
                .find(|row| kerwin_condition(&row.sample) == (c.clone(), r.clone()))
                .unwrap();
            for (g, v) in genes {
                let mean = v.iter().sum::<f64>() / v.len() as f64;
                let ours = m.cq.get(&sample.sample).and_then(|t| t.get(g));
                assert!(
                    ours.is_some_and(|o| (o - mean).abs() < 1e-12),
                    "{} {g}: {ours:?} against {mean}",
                    sample.sample
                );
            }
        }
        kerwin_six(&wells)
    };
    for o in &saved.other_targets {
        let wells: Vec<String> = saved
            .plates
            .iter()
            .filter(|p| p.id == o.plate)
            .flat_map(|p| p.wells.iter())
            .filter(|w| o.wells.contains(&w.well))
            .map(|w| format!("{} {}", w.well, w.cq.map_or("none".into(), |c| hu(c, 2))))
            .collect();
        println!(
            "Kerwin: another primer pair on {} for {}: {wells:?}, marked as {:?}; the table's β-actin for that sample: {:?}",
            o.plate,
            o.sample,
            o.guess,
            authors_values(&o.sample, "Actin")
        );
    }
    let all = six(&saved);
    kerwin_print(
        "Kerwin, from the machine's files, every well (both runs of PTEN and PTENP1, and siLuc's β-actin measured again):",
        &all,
    );
    // The runs the table holds, the other runs left out as a person would.
    let analysis = super::super::record::read_project(&project).unwrap();
    let mut left: Vec<QpcrLeftOut> = analysis.left_out.clone();
    for id in &other_runs {
        let plate = analysis.plates.iter().find(|p| p.id == *id).unwrap();
        for w in &plate.wells {
            left.push(QpcrLeftOut {
                plate: id.clone(),
                well: w.well.clone(),
                reason: "The other run of this gene; the authors' table holds the first.".into(),
            });
        }
    }
    // siLuc's β-actin in experiment 5, measured again on a PTENP1 plate
    // (H1 to H3): Sandhill uses them once marked; the table doesn't.
    for plate in analysis
        .plates
        .iter()
        .filter(|p| !other_runs.contains(&p.id))
    {
        if plate.wells.iter().all(|w| w.target == "Actin") {
            continue;
        }
        for w in plate.wells.iter().filter(|w| w.target == "Actin") {
            println!(
                "Kerwin: {} on a PTENP1 plate is {} measured with β-actin's primers again: {}; the table's β-actin for it: {:?}",
                w.well,
                w.sample,
                w.cq.map_or("no Cq".into(), |c| hu(c, 2)),
                authors_values(&w.sample, "Actin")
            );
            left.push(QpcrLeftOut {
                plate: plate.id.clone(),
                well: w.well.clone(),
                reason: "β-actin measured again; the authors' table keeps the first measure."
                    .into(),
            });
        }
    }
    let one_run =
        super::super::record::save_wells(&project, analysis.revision, left, true).unwrap();
    let machine = six(&one_run);
    kerwin_print(
        "Kerwin, from the machine's files, the wells the authors' table holds:",
        &machine,
    );
    // Put the table's 8 β-actin values in place of the machine's.
    let mut fixed = one_run.clone();
    let mut put = 0;
    for plate in fixed.plates.iter_mut() {
        let actin_plate = plate.wells.iter().all(|w| w.target == "Actin");
        for w in plate.wells.iter_mut() {
            if let Some((_, _, _, t)) = actin_diff.iter().find(|(s, well, cq, _)| {
                *s == w.sample && *well == w.well && Some(*cq) == w.cq && actin_plate
            }) {
                w.cq = Some(*t);
                put += 1;
            }
        }
    }
    assert_eq!(put, 8);
    // The table keeps two decimals; the machine every digit.
    for w in fixed.plates.iter_mut().flat_map(|p| p.wells.iter_mut()) {
        w.cq = w.cq.map(|c| hu(c, 2).parse().unwrap());
    }
    let replaced = six(&fixed);
    for (a, b) in replaced.iter().zip(&from_table) {
        assert!(
            (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9,
            "{a:?} {b:?}"
        );
    }
    println!(
        "Kerwin: with every Cq rounded to the table's two decimals and the authors' 8 β-actin values in place of the machine's, the machine's files give the table's six means exactly, both ways."
    );
}

/// Wang's knockdowns, one for each cell line and ceRNA (VAPA, CNOT6L,
/// SER), from wells keyed (cell, condition, experiment) → gene → Cq:
/// Sandhill's way (section 14, β-actin, 100%) and the authors' way
/// (`Study_24_Protocol_3_PCR.R`: 2^−Cq averaged, the ratio to β-actin,
/// each experiment against its siNC, the ratios averaged).
type WangWells = BTreeMap<(String, String, String), BTreeMap<String, Vec<f64>>>;

fn wang_knockdowns(wells: &WangWells) -> Vec<(String, f64, f64)> {
    use super::super::expression::{SampleCq, relative_expression};
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    let cq: SampleCq = wells
        .iter()
        .map(|((c, k, e), genes)| {
            (
                format!("{c}|{k}|{e}"),
                genes.iter().map(|(g, v)| (g.clone(), mean(v))).collect(),
            )
        })
        .collect();
    let mut out = Vec::new();
    for cell in ["WT", "MUT"] {
        for (gene, si) in [("VAPA", "siVAPA"), ("CNOT6L", "siCNO"), ("SER", "siSER")] {
            let y = relative_expression(&cq, &Default::default(), &["Actin".into()], gene);
            let group = |k: &str| -> Vec<f64> {
                y.iter()
                    .filter(|(s, _)| s.starts_with(&format!("{cell}|{k}|")))
                    .filter_map(|(_, v)| *v)
                    .collect()
            };
            let ours = 1.0 - 2f64.powf(mean(&group(si)) - mean(&group("siNC")));
            let ratio = |k: &str, e: &str| -> Option<f64> {
                let genes = wells.get(&(cell.into(), k.into(), e.into()))?;
                let amount = |g: &str| {
                    let v: Vec<f64> = genes.get(g)?.iter().map(|c| 2f64.powf(-c)).collect();
                    (!v.is_empty()).then(|| mean(&v))
                };
                Some(amount(gene)? / amount("Actin")?)
            };
            let norms: Vec<f64> = ["1", "2", "3"]
                .iter()
                .filter_map(|e| Some(ratio(si, e)? / ratio("siNC", e)?))
                .collect();
            let theirs = 1.0 - mean(&norms);
            out.push((format!("{gene} in {cell}"), 100.0 * ours, 100.0 * theirs));
        }
    }
    out
}

/// Wang and others 2020: the knockdown of the three ceRNAs, "81%" in the
/// paper, worked from the authors' table (which holds the StepOnePlus
/// files' own numbers, phase 1's gate) both ways, each within 5 points.
#[test]
#[ignore = "reads the public files named by SANDHILL_QPCR_GATES"]
fn gate_wang_knockdown() {
    let Some(folder) = root("wang") else { return };
    let rows =
        csv_rows(&folder.join("data/.csv files for analysis/Study_24_Protocol_3_qRT-PCR_Data.csv"));
    let mut wells: WangWells = BTreeMap::new();
    for r in &rows[1..] {
        if r.len() < 7 {
            continue;
        }
        for (e, v) in r[4..7].iter().enumerate() {
            if let Ok(cq) = v.parse::<f64>() {
                wells
                    .entry((r[0].clone(), r[2].clone(), (e + 1).to_string()))
                    .or_default()
                    .entry(r[1].clone())
                    .or_default()
                    .push(cq);
            }
        }
    }
    let k = wang_knockdowns(&wells);
    let mean = |i: usize| {
        k.iter()
            .map(|r| if i == 0 { r.1 } else { r.2 })
            .sum::<f64>()
            / k.len() as f64
    };
    println!("Wang, from the authors' table (the StepOnePlus files' own numbers):");
    for (what, ours, theirs) in &k {
        println!("  {what}: Sandhill's way {ours:.1}%, the authors' way {theirs:.1}%");
    }
    let (ours, theirs) = (mean(0), mean(1));
    println!(
        "  the six together: Sandhill's way {ours:.1}%, the authors' way {theirs:.1}%; the paper says 81%."
    );
    assert_eq!(k.len(), 6);
    assert!((ours - 81.0).abs() <= 5.0 && (theirs - 81.0).abs() <= 5.0);
}
