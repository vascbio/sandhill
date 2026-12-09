//! The Western blot gates on public blots (`docs/design/western-qpcr-plan.md`,
//! section 19 and phase 3). They need the sets in one folder named by
//! `SANDHILL_BLOT_GATES`, a subfolder each:
//!
//! - `lewis/`, `kerwin/`, `d9/`, `d10/`: fetched by
//!   `tests/blot_gates/fetch.py` (Lewis [D5], Kerwin [D1], Zenodo [D9] and
//!   [D10]);
//! - `starost/`, `radziwon/`, `pillai-kastoori/`: downloaded by hand
//!   (Q1048): Starost [D4] <https://doi.org/10.5061/dryad.jsxksn0pr> (one
//!   figure's zip: `Figure_1.zip` unzipped there, so `starost/Figure 1/`),
//!   Radziwon [D6] <https://doi.org/10.5061/dryad.95x69p8z0>
//!   (`Uncropped_Western_blots.zip` unzipped there), Pillai-Kastoori [D7]
//!   <https://doi.org/10.17632/vwcy56z5jh.1> (only archives shown to be
//!   human: on 2026-12-09 none was, since no file names its cells);
//! - `juanjose-odyssey/`: Juanjose's own Odyssey pictures, when he brings
//!   them (Q1047).
//!
//! Every subfolder present is read by the reading gate; the others are
//! skipped with a message. The files are data: the gates read them with
//! `-I` and never run anything in them. The picture Python is the test's
//! own (`SANDHILL_TEST_PYTHON`).

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

const MEASURER: &str = include_str!("../assets/quick/blots/blots.py");
const READING: &str = include_str!("blot_gates/reading.py");
const LEWIS: &str = include_str!("blot_gates/lewis.py");
const MADE_UP: &str = include_str!("blot_gates/made_up.py");
const SETS: [&str; 8] = [
    "lewis",
    "kerwin",
    "d9",
    "d10",
    "starost",
    "radziwon",
    "pillai-kastoori",
    "juanjose-odyssey",
];

fn gates() -> Option<(PathBuf, PathBuf)> {
    let Some(folder) = std::env::var_os("SANDHILL_BLOT_GATES") else {
        eprintln!(
            "skipping the Western blot gates: set SANDHILL_BLOT_GATES to the folder of public blots"
        );
        return None;
    };
    let python = common::python()?;
    let modules = common::python_command(&python)
        .args(["-c", "import numpy, scipy, tifffile; from PIL import Image"])
        .output()
        .unwrap();
    if !modules.status.success() {
        eprintln!(
            "skipping the Western blot gates: the test Python lacks NumPy, SciPy, tifffile or Pillow"
        );
        return None;
    }
    Some((PathBuf::from(folder), python))
}

/// Runs one gate script, kept with the measurer in a folder of the test's
/// own, and reads its one JSON line.
fn gate(python: &Path, script: &str, folder: &Path) -> Value {
    let dir = common::tempdir().unwrap();
    let measurer = dir.path().join("blots.py");
    let driver = dir.path().join("gate.py");
    fs::write(&measurer, MEASURER).unwrap();
    fs::write(&driver, script).unwrap();
    let run = common::python_command(python)
        .arg(&driver)
        .arg(python)
        .arg(&measurer)
        .arg(folder)
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    serde_json::from_slice(&run.stdout).unwrap()
}

/// The made-up pictures' gate needs no download: only the test's picture
/// Python.
#[test]
fn made_up_pictures_come_back_as_planted() {
    let Some(python) = common::python() else {
        return;
    };
    let modules = common::python_command(&python)
        .args(["-c", "import numpy, scipy, tifffile; from PIL import Image"])
        .output()
        .unwrap();
    if !modules.status.success() {
        eprintln!(
            "skipping the made-up blots: the test Python lacks NumPy, SciPy, tifffile or Pillow"
        );
        return;
    }
    let pictures = common::tempdir().unwrap();
    let r = gate(&python, MADE_UP, pictures.path());
    let f = |v: &Value| v.as_f64().unwrap();
    // Every lane found; each band within 2% on the flat ground and 5% on
    // the others, both backgrounds; each ratio within 2%; nothing faint.
    for (kind, most) in [("flat", 0.02), ("sloped", 0.05), ("uneven", 0.05)] {
        assert_eq!(r[kind]["lanes"], 10, "{kind}: {r}");
        for background in ["profile", "box"] {
            let m = &r[kind][background];
            assert!(f(&m["band"]) <= most, "{kind} {background}: {m}");
            assert!(f(&m["ratio"]) <= 0.02, "{kind} {background}: {m}");
            assert_eq!(m["faint"], serde_json::json!([]), "{kind} {background}");
        }
    }
    // Lanes at a slant with a marker: all found, the marker named, only
    // the saturated band flagged, the others within 2%.
    let slant = &r["slant"];
    assert_eq!(slant["lanes"], 10, "{slant}");
    assert!((f(&slant["slant"]) - 0.05).abs() < 0.015, "{slant}");
    assert_eq!(slant["marker"], 0, "{slant}");
    assert_eq!(slant["saturated"], serde_json::json!([4]), "{slant}");
    assert!(f(&slant["band"]) <= 0.02, "{slant}");
    // Bands that lean are followed lane to lane.
    let lean = &r["lean"];
    let peaks: Vec<i64> = lean["peaks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_i64().unwrap())
        .collect();
    assert_eq!(
        peaks,
        (0..10).map(|i| 250 + 9 * i).collect::<Vec<_>>(),
        "{lean}"
    );
    assert!(f(&lean["band"]) <= 0.02, "{lean}");
    // The faint mark: the three near the noise and the twentieth.
    assert_eq!(r["faint"], serde_json::json!([0, 1, 2, 3]), "{r}");
    // Float16's infinity and its top; a dark-band copy's 0; equal colours
    // read as grey, the transparency layer dropped.
    let read = &r["read"];
    assert_eq!(read["licor"]["float"], true);
    assert_eq!(read["licor"]["saturated"], 2);
    assert_eq!(read["darkcopy"]["dark_bands"], true);
    assert_eq!(read["darkcopy"]["top"], 0.0);
    assert_eq!(read["darkcopy"]["saturated"], 400);
    assert_eq!(read["equalrgba"]["colour"], "grey stored as colour");
    assert_eq!(read["equalrgba"]["alpha"], true);
    assert_eq!(read["equalrgba"]["saturated"], 400);
}

#[test]
fn every_public_tiff_reads_as_its_file_states() {
    let Some((root, python)) = gates() else {
        return;
    };
    let mut read = 0;
    for set in SETS {
        let folder = root.join(set);
        if !folder.is_dir() {
            eprintln!("reading gate: no {set}/ in {}", root.display());
            continue;
        }
        let result = gate(&python, READING, &folder);
        let problems = result["problems"].as_array().unwrap();
        assert!(problems.is_empty(), "{set}: {problems:?}");
        let count = result["read"].as_u64().unwrap();
        eprintln!("reading gate: {set}: {count} TIFFs read as their files state");
        read += count;
    }
    assert!(read > 0, "no TIFF in any set under {}", root.display());
}

#[test]
fn lewis_zero_hour_c_myc_is_marked_faint() {
    let Some((root, python)) = gates() else {
        return;
    };
    let folder = root.join("lewis");
    if !folder.join("Blot Images").is_dir() {
        eprintln!("skipping Lewis's faint band: no lewis/Blot Images/");
        return;
    }
    let result = gate(&python, LEWIS, &folder);
    // Phase 0 found 8, 8, 9 and 8 lanes (the ninth holds nothing).
    assert_eq!(result["lanes"], serde_json::json!([8, 8, 9, 8]));
    assert_eq!(result["zero_flagged"], 8, "{result}");
    assert_eq!(result["wrong"], serde_json::json!([]), "{result}");
    // Each lane's box on c-Myc, missing or not: β-actin 95 to 118 rows
    // below it in every lane on 2026-12-09.
    let gaps = result["gaps"].as_array().unwrap();
    assert_eq!(gaps.len(), 32);
    assert!(
        gaps.iter()
            .all(|g| (90..=125).contains(&g.as_i64().unwrap())),
        "{result}"
    );
}

const STAROST: &str = include_str!("blot_gates/starost.py");
const RADZIWON: &str = include_str!("blot_gates/radziwon.py");

/// One protein of one experiment in Starost's sheet for Figure 1E-F: the
/// experiment's day (Excel's day number), and each lane's group with its
/// value after the authors took their background off.
struct SheetBlot {
    day: u32,
    protein: String,
    lanes: Vec<(String, f64)>,
}

/// Reads the authors' sheet: a day number in column A starts an
/// experiment; a protein's name in A with "bkgd" in B below it starts a
/// block, whose lanes follow (group in B, value in D, the value with the
/// background taken off in F).
fn starost_sheet(path: &Path) -> Vec<SheetBlot> {
    use calamine::{Data, DataType, Reader, open_workbook_auto};
    let mut book = open_workbook_auto(path).unwrap();
    let range = book.worksheet_range_at(0).unwrap().unwrap();
    let number = |d: &Data| match d {
        Data::DateTime(t) => Some(t.as_f64()),
        other => other.as_f64(),
    };
    let at = |r: u32, c: u32| range.get_value((r, c));
    let text = |r: u32, c: u32| at(r, c).map(|d| d.to_string()).unwrap_or_default();
    let end = range.end().map(|(r, _)| r).unwrap_or(0);
    let mut out = Vec::new();
    let mut day = None;
    let mut r = 6;
    while r <= end {
        if let Some(n) = at(r, 0).and_then(number)
            && (40000.0..60000.0).contains(&n)
        {
            day = Some(n as u32);
        }
        let protein = text(r, 0);
        if let Some(d) = day
            && !protein.trim().is_empty()
            && text(r + 1, 1) == "bkgd"
        {
            let mut lanes = Vec::new();
            let mut k = r + 2;
            while !text(k, 1).trim().is_empty() && at(k, 3).and_then(number).is_some() {
                lanes.push((text(k, 1), at(k, 5).and_then(number).unwrap()));
                k += 1;
            }
            out.push(SheetBlot {
                day: d,
                protein: protein.trim().to_string(),
                lanes,
            });
            r = k;
        }
        r += 1;
    }
    out
}

fn pearson(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len() as f64;
    let (ma, mb) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
    let cov: f64 = a.iter().zip(b).map(|(x, y)| (x - ma) * (y - mb)).sum();
    let va: f64 = a.iter().map(|x| (x - ma).powi(2)).sum();
    let vb: f64 = b.iter().map(|y| (y - mb).powi(2)).sum();
    cov / (va * vb).sqrt()
}

/// The median difference of each lane's share of the blot (phase 0's
/// measure), over the lanes where the authors' share isn't zero.
fn median_share_difference(ours: &[f64], theirs: &[f64]) -> f64 {
    let (so, st) = (ours.iter().sum::<f64>(), theirs.iter().sum::<f64>());
    let mut d: Vec<f64> = ours
        .iter()
        .zip(theirs)
        .filter(|(_, t)| **t > 0.0)
        .map(|(o, t)| ((o / so) / (t / st) - 1.0).abs())
        .collect();
    d.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let m = d.len();
    if m % 2 == 1 {
        d[m / 2]
    } else {
        (d[m / 2 - 1] + d[m / 2]) / 2.0
    }
}

/// Starost's correlation (section 19, phase 4; Q1136): on each of the 14
/// ChemiDoc blots of Figure 1E-F, Sandhill's lane values against the
/// authors' (their sheet read here), under the profile and around the
/// box; the gate asks r ≥ 0.95 and a median difference ≤ 15% on each blot.
/// Told, not asserted, as Kerwin's: what is asserted is what Sandhill
/// must do, 13 lanes and 13 bands on every blot. Also told: the paper's
/// answer (each phospho protein ÷ its total, against the EGF MedGC lane,
/// by group over the three experiments), and the faint mark
/// (Q1046) by what each lane held.
#[test]
fn starost_lanes_are_told_against_the_authors_sheet() {
    let Some((root, python)) = gates() else {
        return;
    };
    let folder = root.join("starost");
    let sheet_path = folder
        .join("Figure 1/Figure 1E-F HeLa EGF wort siG3 siM18A")
        .join("Fig 1E-F HeLa EGF wort siG3 siM18A.xlsx");
    if !sheet_path.is_file() {
        eprintln!("skipping Starost's correlation: no starost/Figure 1/Figure 1E-F …/");
        return;
    }
    let sheet = starost_sheet(&sheet_path);
    assert_eq!(
        sheet.len(),
        14,
        "five proteins on days 1 and 3, four on day 2"
    );
    assert!(sheet.iter().all(|b| b.lanes.len() == 13));
    // Excel's day numbers of the three experiments, and their folders.
    let days = [
        (45395, "Blots JB 13-apr-24"),
        (45473, "Blots JB 30-jun-24"),
        (45547, "Blots JB 12-Sep-24"),
    ];
    let result = gate(&python, STAROST, &folder);
    let blots = result["blots"].as_array().unwrap();
    assert_eq!(blots.len(), 14);
    let volumes = |b: &Value, background: &str| -> Vec<f64> {
        b[background]["volumes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect()
    };
    let authors = |b: &Value| -> &SheetBlot {
        let day = days
            .iter()
            .find(|(_, f)| *f == b["day"].as_str().unwrap())
            .unwrap()
            .0;
        sheet
            .iter()
            .find(|s| s.day == day && s.protein == b["protein"].as_str().unwrap())
            .unwrap()
    };
    let mut passes = [0, 0];
    let mut by_hand = 0;
    for b in blots {
        assert_eq!(b["lanes"], 13, "{b}");
        let theirs: Vec<f64> = authors(b).lanes.iter().map(|l| l.1).collect();
        let mut line = Vec::new();
        for (i, background) in ["profile", "box"].iter().enumerate() {
            let ours = volumes(b, background);
            assert_eq!(ours.len(), 13, "a band in every lane: {b}");
            let (r, med) = (
                pearson(&ours, &theirs),
                median_share_difference(&ours, &theirs),
            );
            if r >= 0.95 && med <= 0.15 {
                passes[i] += 1;
            }
            line.push(format!(
                "{background}: r {r:.3}, {:.1}%{}",
                med * 100.0,
                if r >= 0.95 && med <= 0.15 {
                    " (pass)"
                } else {
                    ""
                }
            ));
        }
        by_hand += usize::from(b["hand"].as_bool().unwrap());
        eprintln!(
            "Starost: {} {} ({}; Sandhill found {} lanes{}): {}",
            b["day"].as_str().unwrap(),
            b["protein"].as_str().unwrap(),
            b["file"].as_str().unwrap(),
            b["found"],
            if b["hand"].as_bool().unwrap() {
                ", 13 counted by hand"
            } else {
                ""
            },
            line.join("; ")
        );
    }
    eprintln!(
        "Starost's gate: {} of 14 blots pass under the profile, {} around the box; lanes counted by hand on {by_hand} of 14",
        passes[0], passes[1]
    );

    // The EGFR and pEGFR blots once more with The whole band (Q1141), the
    // person's choice for a broad band; and whether Bands' warning of a
    // second peak joined on one side in most lanes (more than half of
    // those not faint, Q1156) shows as they were first measured.
    let lanes_of = |node: &Value, key: &str| -> Vec<u64> {
        node[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap())
            .collect()
    };
    let mut whole_passes = [0, 0];
    for b in blots.iter().filter(|b| b.get("whole").is_some()) {
        let theirs: Vec<f64> = authors(b).lanes.iter().map(|l| l.1).collect();
        let mut line = Vec::new();
        for (i, background) in ["profile", "box"].iter().enumerate() {
            let ours = volumes(&b["whole"], background);
            assert_eq!(ours.len(), 13, "a band in every lane: {b}");
            let (r, med) = (
                pearson(&ours, &theirs),
                median_share_difference(&ours, &theirs),
            );
            let pass = r >= 0.95 && med <= 0.15;
            whole_passes[i] += usize::from(pass);
            line.push(format!(
                "{background}: r {r:.3}, {:.1}%{}",
                med * 100.0,
                if pass { " (pass)" } else { "" }
            ));
        }
        let first = &b["profile"];
        let faint = lanes_of(first, "faint");
        let solid: Vec<u64> = (1..=13).filter(|l| !faint.contains(l)).collect();
        let joined = |key: &str| {
            let on = lanes_of(first, key);
            solid.iter().filter(|l| on.contains(l)).count()
        };
        let (below, above) = (joined("joined_below"), joined("joined_above"));
        let warned = solid.len() >= 2 && 2 * below.max(above) > solid.len();
        eprintln!(
            "Starost, the whole band: {} {}: {}; as first measured, a second peak joined below the box in {below} and above it in {above} of the {} lanes that aren't faint, so the warning {}",
            b["day"].as_str().unwrap(),
            b["protein"].as_str().unwrap(),
            line.join("; "),
            solid.len(),
            if warned { "shows" } else { "doesn't show" }
        );
    }
    eprintln!(
        "Starost's gate with The whole band on EGFR and pEGFR: {} of 6 pass under the profile, {} around the box",
        whole_passes[0], whole_passes[1]
    );

    // The paper's answer: phospho ÷ total in each lane, against the lane
    // of EGF MedGC (lane 2), by group over the three days.
    for (phospho, total, whole) in [
        ("pEGFR Y1068", "Total EGFR", false),
        ("pEGFR Y1068", "Total EGFR", true),
        ("pAKT S473", "Total AKT", false),
    ] {
        let node = |b: &'_ Value| -> Value { if whole { b["whole"].clone() } else { b.clone() } };
        let mut groups: Vec<(String, [Vec<f64>; 3])> = Vec::new();
        for (_, day) in days {
            let find = |p: &str| {
                blots
                    .iter()
                    .find(|b| b["day"] == day && b["protein"] == p)
                    .unwrap()
            };
            let (pb, tb) = (find(phospho), find(total));
            let (pa, ta) = (authors(pb), authors(tb));
            let mut values = [Vec::new(), Vec::new(), Vec::new()];
            for (i, background) in ["profile", "box"].iter().enumerate() {
                let (p, t) = (
                    volumes(&node(pb), background),
                    volumes(&node(tb), background),
                );
                let ratio: Vec<f64> = p.iter().zip(&t).map(|(p, t)| p / t).collect();
                values[i] = ratio.iter().map(|r| r / ratio[1]).collect();
            }
            let ratio: Vec<f64> = pa
                .lanes
                .iter()
                .zip(&ta.lanes)
                .map(|(p, t)| p.1 / t.1)
                .collect();
            values[2] = ratio.iter().map(|r| r / ratio[1]).collect();
            for (lane, (group, _)) in pa.lanes.iter().enumerate() {
                let at = match groups.iter().position(|g| g.0 == *group) {
                    Some(at) => at,
                    None => {
                        groups.push((group.clone(), Default::default()));
                        groups.len() - 1
                    }
                };
                for (k, v) in values.iter().enumerate() {
                    groups[at].1[k].push(v[lane]);
                }
            }
        }
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        for (group, v) in &groups {
            eprintln!(
                "Starost: {phospho} ÷ {total}{}, {group}: {:.3} under the profile, {:.3} around the box, the authors {:.3}",
                if whole { " with The whole band" } else { "" },
                mean(&v[0]),
                mean(&v[1]),
                mean(&v[2])
            );
        }
    }

    // The faint mark by what each lane held: no EGF (pEGFR almost
    // nothing; pAKT a small basal band), wortmannin (pAKT), and the rest.
    for background in ["profile", "box"] {
        let mut tally: Vec<(&str, [usize; 4])> = vec![
            ("starved, pEGFR", [0; 4]),
            ("starved, pAKT", [0; 4]),
            ("wortmannin, pAKT", [0; 4]),
            ("every other lane", [0; 4]),
        ];
        for b in blots {
            let protein = b["protein"].as_str().unwrap();
            let lanes_of = |key: &str| -> Vec<u64> {
                b[background][key]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_u64().unwrap())
                    .collect()
            };
            let (noise, tenth) = (lanes_of("below_noise"), lanes_of("below_tenth"));
            for (i, (group, _)) in authors(b).lanes.iter().enumerate() {
                let lane = i as u64 + 1;
                let kind = match (protein, group.as_str()) {
                    (p, g) if p.starts_with("pEGFR") && g.starts_with("starve") => 0,
                    (p, g) if p.starts_with("pAKT") && g.starts_with("starve") => 1,
                    (p, g) if p.starts_with("pAKT") && g.contains("Wort") => 2,
                    _ => 3,
                };
                let (n, t) = (noise.contains(&lane), tenth.contains(&lane));
                let c = &mut tally[kind].1;
                c[0] += 1;
                c[1] += usize::from(n);
                c[2] += usize::from(t);
                c[3] += usize::from(n || t);
            }
        }
        for (kind, c) in &tally {
            eprintln!(
                "Starost: faint mark ({background}), {kind}: {} lanes, {} under three times the noise, {} under a tenth, {} either",
                c[0], c[1], c[2], c[3]
            );
        }
    }
}

/// The faint mark (Q1046, Q1140) on Radziwon's blots, against what a person
/// sees in each lane before measuring (radziwon.py): told by half of the
/// rule; asserted, under the profile, that no clear band is marked and
/// every empty lane beside a band is. A blot with no band anywhere is told
/// only: there a tenth of the strongest lane is a tenth of noise.
#[test]
fn radziwon_faint_marks_are_told_against_what_a_person_sees() {
    let Some((root, python)) = gates() else {
        return;
    };
    let folder = root.join("radziwon");
    if !folder.join("Uncropped Western blots").is_dir() {
        eprintln!("skipping Radziwon's faint marks: no radziwon/Uncropped Western blots/");
        return;
    }
    let result = gate(&python, RADZIWON, &folder);
    let blots = result["blots"].as_array().unwrap();
    assert_eq!(blots.len(), 6);
    for background in ["profile", "box"] {
        // P, F, A, E: lanes, under the noise, under a tenth, either.
        let mut tally = [[0usize; 4]; 4];
        for b in blots {
            let eye = b["eye"].as_str().unwrap();
            let bands = b[background].as_array().unwrap();
            assert_eq!(bands.len(), 6, "{b}");
            let mut marks = Vec::new();
            for (seen, band) in eye.chars().zip(bands) {
                let (n, t) = (
                    band["noise"].as_bool().unwrap(),
                    band["tenth"].as_bool().unwrap(),
                );
                let k = "PFAE".find(seen).unwrap();
                tally[k][0] += 1;
                tally[k][1] += usize::from(n);
                tally[k][2] += usize::from(t);
                tally[k][3] += usize::from(n || t);
                marks.push(format!(
                    "{seen}{}",
                    match (n, t) {
                        (true, true) => " (noise, tenth)",
                        (true, false) => " (noise)",
                        (false, true) => " (tenth)",
                        _ => "",
                    }
                ));
                if background == "profile" {
                    match seen {
                        'P' => assert!(!n && !t, "a clear band marked faint: {b}"),
                        'A' => assert!(n || t, "an empty lane not marked: {b}"),
                        _ => {}
                    }
                }
            }
            eprintln!(
                "Radziwon: {} ({background}; Sandhill found {} lanes, 6 counted by hand): {}",
                b["blot"].as_str().unwrap(),
                b["found"],
                marks.join(", ")
            );
        }
        let kinds = [
            "a clear band",
            "faint but there",
            "nothing",
            "nothing on the whole blot",
        ];
        for (k, what) in kinds.iter().enumerate() {
            let c = tally[k];
            eprintln!(
                "Radziwon: faint mark ({background}), {what}: {} lanes, {} under three times the noise, {} under a tenth, {} either",
                c[0], c[1], c[2], c[3]
            );
        }
    }
}

const KERWIN: &str = include_str!("blot_gates/kerwin.py");

/// The published means of PTEN ÷ HSP90 against siLUC (Kerwin 2020,
/// Figure 3): siPTEN, siPTENP1, and both.
const KERWIN_PAPER: [(&str, f64); 3] = [("siPTEN", 0.41), ("siPTENP1", 0.65), ("siBoth", 0.17)];

/// Kerwin's ratios (section 19, phase 4) through the calls a person
/// makes: each exposure of each repeat is its own picture (ImageJ's
/// colour copies, each cropped to its own size, measured as "the only
/// picture I have"), named "HSP90, PTEN" top to bottom; the lanes found,
/// or counted by hand when they aren't; the two bands clicked in the
/// siLUC lane; Normalise by HSP90. Then, as the authors did, each blot's
/// lanes divided by its siLUC lane and the five repeats averaged, on the
/// exposure Sandhill's rule picks: the longest without a saturated band.
#[tokio::test]
async fn kerwin_pten_against_hsp90_is_measured_and_told_against_the_paper() {
    use sandhill_proto::client::Client;
    use sandhill_proto::*;
    use std::process::Stdio;
    use std::time::Duration;

    let Some((root, python)) = gates() else {
        return;
    };
    let source = root.join("kerwin/Data/Microscopy & Western Blots");
    if !source.is_dir() {
        eprintln!("skipping Kerwin's ratios: no kerwin/Data/Microscopy & Western Blots/");
        return;
    }
    let dir = common::tempdir().unwrap();
    let work = dir.path().canonicalize().unwrap();
    let pictures = work.join("kerwin-blots");
    fs::create_dir(&pictures).unwrap();
    for repeat in 1..=5 {
        let folder = ["Western Blot", "Western Blots"]
            .iter()
            .map(|f| source.join(format!("Repeat {repeat}")).join(f))
            .find(|f| f.is_dir())
            .unwrap();
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if name.ends_with(".tif") && !name.contains("Marker") && !name.contains("Ponceau") {
                fs::copy(&path, pictures.join(&name)).unwrap();
            }
        }
    }
    let home = work.join("home");
    fs::create_dir(&home).unwrap();
    let state = work.join("state");
    let mut command =
        common::subprocess::isolated_daemon(env!("CARGO_BIN_EXE_sandhilld"), &state, &home);
    command
        .envs(common::daemon_env(&work, false))
        .stdin(Stdio::null())
        .stderr(fs::File::create(work.join("daemon.log")).unwrap())
        .kill_on_drop(true);
    let _daemon = command.spawn().unwrap();
    let client: Client = common::subprocess::connect_when_ready(
        &state.join("sandhilld.sock"),
        Duration::from_millis(25),
    )
    .await
    .unwrap();

    let project: String = client
        .call(Call::CreateBlots {
            parent: work.to_string_lossy().into(),
            name: "Kerwin".into(),
            folder: pictures.to_string_lossy().into(),
        })
        .await
        .unwrap();
    let blots: GuidedBlots = client
        .call(Call::ReadBlots {
            project: project.clone(),
        })
        .await
        .unwrap();
    assert!(blots.pictures.iter().all(|p| p.display_copy.is_some()));
    let edits = BlotEdits {
        only_picture: true,
        pictures: blots
            .pictures
            .iter()
            .enumerate()
            .map(|(i, p)| BlotPictureEdit {
                id: p.id.clone(),
                protein: Some("HSP90, PTEN".into()),
                role: Some(BlotRole::Interest),
                membrane: Some(i as u32 + 1),
            })
            .collect(),
        ..BlotEdits::default()
    };
    let mut blots: GuidedBlots = client
        .call(Call::SaveBlots {
            project: project.clone(),
            revision: blots.revision,
            edits,
            confirm: true,
        })
        .await
        .unwrap();
    // Lanes: the marker, then the five groups in the authors' order.
    let groups = ["Untransfected", "siLUC", "siPTEN", "siPTENP1", "siBoth"];
    let repeat_of = |file: &str| -> u32 {
        let name = file.rsplit('/').next().unwrap();
        name["Repeat".len()..="Repeat".len()].parse().unwrap()
    };
    let mut counted_by_hand = 0;
    let membranes: Vec<(u32, String)> = blots
        .pictures
        .iter()
        .map(|p| (p.membrane, p.file.clone()))
        .collect();
    for (membrane, file) in &membranes {
        let mut lanes = blots
            .membranes
            .iter()
            .find(|m| m.membrane == *membrane)
            .map(|m| m.lanes.clone())
            .unwrap_or_default();
        if lanes.len() != 6 {
            counted_by_hand += 1;
            let helper = dir.path().join("kerwin.py");
            fs::write(&helper, KERWIN).unwrap();
            let request = serde_json::json!({"path": Path::new(&project).join(file), "ends": true});
            let run = common::python_command(&python)
                .arg(&helper)
                .arg(request.to_string())
                .output()
                .unwrap();
            assert!(
                run.status.success(),
                "{}",
                String::from_utf8_lossy(&run.stderr)
            );
            let ends: Value = serde_json::from_slice(&run.stdout).unwrap();
            let ends = (
                ends["ends"][0].as_f64().unwrap(),
                ends["ends"][1].as_f64().unwrap(),
            );
            blots = client
                .call(Call::FindBlotLanes {
                    project: project.clone(),
                    revision: blots.revision,
                    membrane: *membrane,
                    count: Some(6),
                    ends: Some(ends),
                    turn: None,
                })
                .await
                .unwrap();
            lanes = blots
                .membranes
                .iter()
                .find(|m| m.membrane == *membrane)
                .unwrap()
                .lanes
                .clone();
        }
        assert_eq!(lanes.len(), 6, "{file}");
        let repeat = repeat_of(file);
        lanes[0].holds = BlotLaneHolds::Marker;
        lanes[0].sample.clear();
        for (lane, group) in lanes[1..].iter_mut().zip(groups) {
            lane.holds = BlotLaneHolds::Sample;
            lane.sample = format!("{group}_{repeat}");
        }
        blots = client
            .call(Call::SaveBlotLanes {
                project: project.clone(),
                revision: blots.revision,
                membrane: *membrane,
                lanes,
                marker_sizes: Vec::new(),
                confirm: true,
            })
            .await
            .unwrap();
    }
    // Bands: HSP90 and PTEN clicked in the siLUC lane of each picture.
    let mut asks = Vec::new();
    for p in &blots.pictures {
        let m = blots
            .membranes
            .iter()
            .find(|m| m.membrane == p.membrane)
            .unwrap();
        let lane = &m.lanes[2];
        let request = serde_json::json!({
            "path": Path::new(&project).join(&p.file), "left": lane.left, "right": lane.right
        });
        let helper = dir.path().join("kerwin.py");
        fs::write(&helper, KERWIN).unwrap();
        let run = common::python_command(&python)
            .arg(&helper)
            .arg(request.to_string())
            .output()
            .unwrap();
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        let rows: Value = serde_json::from_slice(&run.stdout).unwrap();
        for (band, key) in [(0, "hsp90"), (1, "pten")] {
            asks.push(BlotAsk {
                picture: p.id.clone(),
                band,
                lane: 2,
                row: rows[key].as_f64().unwrap(),
                whole: false,
            });
        }
    }
    let blots: GuidedBlots = client
        .call(Call::MeasureBlotBands {
            project: project.clone(),
            revision: blots.revision,
            asks,
            fixes: Vec::new(),
            background: BlotBackground::UnderProfile,
            confirm: true,
        })
        .await
        .unwrap();
    let blots: GuidedBlots = client
        .call(Call::SaveBlotNormalise {
            project: project.clone(),
            revision: blots.revision,
            divide: Some(BlotDivide::Protein("HSP90".into())),
            show: None,
            reference: None,
            confirm: true,
        })
        .await
        .unwrap();
    let n = blots.normalise.clone().unwrap();
    assert_eq!(n.proteins, ["PTEN"]);
    assert!(n.offered.contains(&BlotDivide::Protein("HSP90".into())));

    // Each picture: PTEN ÷ HSP90 against its siLUC lane.
    let exposure = |file: &str| -> f64 {
        let name = file.rsplit('/').next().unwrap().to_lowercase();
        let digits: String = name["repeat1".len()..]
            .trim_start()
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        let value: f64 = digits.parse().unwrap();
        if name.contains("mt") {
            value * 60.0
        } else {
            value
        }
    };
    for c in &n.checks {
        eprintln!("Kerwin: Normalise: {}", c.text);
    }

    let mut table: Vec<(u32, f64, String, bool, [f64; 3])> = Vec::new();
    for p in &blots.pictures {
        let ratio = |group: &str| {
            n.rows
                .iter()
                .find(|r| r.picture == p.id && r.group == group)
                .and_then(|r| r.ratio)
        };
        let Some(silu) = ratio("siLUC") else {
            eprintln!(
                "Kerwin: {}: no siLUC value: {:?}",
                p.file,
                n.rows
                    .iter()
                    .filter(|r| r.picture == p.id)
                    .collect::<Vec<_>>()
            );
            continue;
        };
        let rel = [
            ratio("siPTEN").unwrap_or(0.0) / silu,
            ratio("siPTENP1").unwrap_or(0.0) / silu,
            ratio("siBoth").unwrap_or(0.0) / silu,
        ];
        let saturated = blots
            .bands
            .iter()
            .any(|b| b.picture == p.id && b.saturated > 0);
        table.push((
            repeat_of(&p.file),
            exposure(&p.file),
            p.file.clone(),
            saturated,
            rel,
        ));
    }
    table.sort_by(|a, b| (a.0, a.1).partial_cmp(&(b.0, b.1)).unwrap());
    for (repeat, seconds, file, saturated, rel) in &table {
        eprintln!(
            "Kerwin: repeat {repeat}, {seconds} s ({file}){}: siPTEN {:.3}, siPTENP1 {:.3}, both {:.3}",
            if *saturated { ", a saturated band" } else { "" },
            rel[0],
            rel[1],
            rel[2]
        );
    }
    // The exposure each way picks in each repeat: the rule (the longest
    // without a saturated band), and the middle one, as a person might.
    let mut ways: Vec<(&str, Vec<[f64; 3]>)> =
        vec![("the rule's", Vec::new()), ("the middle", Vec::new())];
    for repeat in 1..=5 {
        let of: Vec<_> = table.iter().filter(|t| t.0 == repeat).collect();
        if of.is_empty() {
            continue;
        }
        let pick = of
            .iter()
            .filter(|t| !t.3)
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
            .or_else(|| of.iter().min_by(|a, b| a.1.partial_cmp(&b.1).unwrap()))
            .unwrap();
        let middle = of[(of.len() - 1) / 2];
        eprintln!(
            "Kerwin: repeat {repeat}: the rule picks {} s, the middle is {} s",
            pick.1, middle.1
        );
        ways[0].1.push(pick.4);
        ways[1].1.push(middle.4);
    }
    let mut verdict = Vec::new();
    for (way, picked) in &ways {
        let mut misses = Vec::new();
        for (i, (name, paper)) in KERWIN_PAPER.iter().enumerate() {
            let values: Vec<f64> = picked.iter().map(|r| r[i]).collect();
            let mean = values.iter().sum::<f64>() / values.len() as f64;
            let logs: Vec<f64> = values
                .iter()
                .filter(|v| **v > 0.0)
                .map(|v| v.log2())
                .collect();
            let block = 2f64.powf(logs.iter().sum::<f64>() / logs.len() as f64);
            eprintln!(
                "Kerwin: {way} exposures, {name}: the authors' way {mean:.3} (paper {paper}); the experiment as a block {block:.3}"
            );
            if (mean - paper).abs() > 0.10 {
                misses.push(format!("{name} {mean:.3} against {paper}"));
            }
        }
        verdict.push(if misses.is_empty() {
            format!("{way} exposures: pass")
        } else {
            format!("{way} exposures: fail ({})", misses.join("; "))
        });
    }
    eprintln!(
        "Kerwin: lanes counted by hand on {counted_by_hand} of {} pictures",
        blots.pictures.len()
    );
    // The gate as written (section 19) is told, not asserted: these are
    // ImageJ's 8-bit display copies, each cropped to its own size, and
    // which exposure the authors measured isn't said (phase 0). What
    // Sandhill must do is asserted: every picture's lanes, and a PTEN and
    // an HSP90 band in each of the 5 sample lanes.
    eprintln!("Kerwin's gate: {}", verdict.join("; "));
    assert_eq!(
        n.rows.len(),
        blots.pictures.len() * 5,
        "a PTEN band in every sample lane"
    );
    assert!(blots.membranes.iter().all(|m| m.lanes.len() == 6));
}
