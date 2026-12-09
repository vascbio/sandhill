//! The Western blot gates on public blots (`docs/design/western-qpcr-plan.md`,
//! section 19 and phase 3). They need the sets in one folder named by
//! `SANDHILL_BLOT_GATES`, a subfolder each:
//!
//! - `lewis/`, `kerwin/`, `d9/`, `d10/`: fetched by
//!   `tests/blot_gates/fetch.py` (Lewis [D5], Kerwin [D1], Zenodo [D9] and
//!   [D10]);
//! - `starost/`, `radziwon/`, `pillai-kastoori/`: downloaded by hand
//!   (Q1048): Starost [D4] <https://doi.org/10.5061/dryad.jsxksn0pr> (one
//!   figure's zip), Radziwon [D6] <https://doi.org/10.5061/dryad.95x69p8z0>,
//!   Pillai-Kastoori [D7] <https://doi.org/10.17632/vwcy56z5jh.1> (only the
//!   zips shown to be human), each unzipped there;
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
    // The trial faint rule: the three near the noise and the twentieth.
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
fn lewis_zero_hour_c_myc_is_faint_by_the_trial_rule() {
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
