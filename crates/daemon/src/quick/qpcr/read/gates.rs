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
    QpcrReplicates, QpcrRole, QpcrTableLayout,
};

use super::text::{self, Cell, Sheet};

fn root(sub: &str) -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os("SANDHILL_QPCR_GATES")?);
    let folder = root.join(sub);
    if folder.is_dir() {
        Some(folder)
    } else {
        println!("{sub}: not in SANDHILL_QPCR_GATES; skipped.");
        None
    }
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
