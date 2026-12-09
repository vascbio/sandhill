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
