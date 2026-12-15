//! The Western blot Guide through the daemon's own requests
//! (`docs/design/western-qpcr-plan.md`, phase 3): pictures found and
//! linked, read with the test's picture Python, a figure's copy set aside
//! beside the imager's own, the lanes found on the total-protein picture,
//! "Confirm the Lanes and Samples", and the bands measured lane by lane.
//! The pictures are made up by the test, with known bands, and carry no
//! species.

mod common;

use std::fs;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use sandhill_proto::client::Client;
use sandhill_proto::*;
use tokio::process::Child;

async fn daemon(root: &Path) -> (Client, Child) {
    let home = root.join("home");
    fs::create_dir(&home).unwrap();
    let state = root.join("state");
    let mut command =
        common::subprocess::isolated_daemon(env!("CARGO_BIN_EXE_sandhilld"), &state, &home);
    command
        .envs(common::daemon_env(root, false))
        .stdin(Stdio::null())
        .stderr(fs::File::create(root.join("daemon.log")).unwrap())
        .kill_on_drop(true);
    let child = command.spawn().unwrap();
    let client = common::subprocess::connect_when_ready(
        &state.join("sandhilld.sock"),
        Duration::from_millis(25),
    )
    .await
    .unwrap();
    (client, child)
}

/// The test's picture Python, when it has the readers the Guide uses.
fn picture_python() -> Option<std::path::PathBuf> {
    let python = common::python()?;
    let modules = common::python_command(&python)
        .args(["-c", "import numpy, scipy, tifffile; from PIL import Image"])
        .output()
        .unwrap();
    if !modules.status.success() {
        eprintln!(
            "skipping Western blot: the isolated test environment needs NumPy, SciPy, tifffile and Pillow ({})",
            String::from_utf8_lossy(&modules.stderr).trim()
        );
        return None;
    }
    Some(python)
}

/// One membrane, 8 lanes 50 pixels wide every 68, on a 16-bit ground of
/// about 1,000: PSA at row 120 (lane 1 to 8: 3,000, 6,000, 9,000, 12,000,
/// then again), GAPDH at row 260 (20,000 each, 70,000 in lane 7, clipped
/// to 65,535) and a total-protein stain down every lane. Then a JPEG
/// "for the figure" and an Image Lab file.
const MADE_UP: &str = r#"
import sys
from pathlib import Path
import numpy as np
import tifffile
from PIL import Image
out = Path(sys.argv[1])
rng = np.random.default_rng(7)
h, w = 400, 600
y = np.arange(h)[:, None].astype(float)
x = np.arange(w)[None, :].astype(float)
centres = [60 + 68 * i for i in range(8)]
def across(c):
    return np.exp(-(((x - c) / 21.0) ** 8))
def ground():
    return 1000.0 + rng.normal(0, 20, (h, w))
psa = ground()
for c, a in zip(centres, [3000, 6000, 9000, 12000] * 2):
    psa += a * np.exp(-0.5 * ((y - 120) / 5.0) ** 2) * across(c)
gapdh = ground()
for i, c in enumerate(centres):
    gapdh += (70000 if i == 6 else 20000) * np.exp(-0.5 * ((y - 260) / 5.0) ** 2) * across(c)
total = ground()
for c, k in zip(centres, [1.0, 1.1, 0.9, 1.0, 1.05, 0.95, 1.0, 1.0]):
    total += 4000 * k * ((y > 40) & (y < 360)) * across(c)
for name, a in [("blot1_PSA.tif", psa), ("blot1_GAPDH.tif", gapdh), ("blot1_StainFree.tif", total)]:
    tifffile.imwrite(out / name, np.clip(np.round(a), 0, 65535).astype(np.uint16))
shown = np.clip((psa - 900) / 12000 * 255, 0, 255).astype(np.uint8)
Image.fromarray(255 - shown).convert("RGB").save(out / "Fig2_PSA_final.jpg", quality=90)
(out / "blot1.scn").write_bytes(b"Image Lab")
"#;

fn status(analysis: &GuidedAnalysis, id: GuidedStepId) -> GuidedStatus {
    analysis.steps.iter().find(|s| s.id == id).unwrap().status
}

async fn read(client: &Client, project: &str) -> GuidedAnalysis {
    client
        .call(Call::GuidedRead {
            project: project.to_owned(),
        })
        .await
        .unwrap()
}

#[tokio::test]
async fn pictures_lanes_samples_and_bands_from_made_up_blots() {
    let Some(python) = picture_python() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let pictures = root.join("pictures");
    fs::create_dir(&pictures).unwrap();
    let made = common::python_command(&python)
        .args(["-c", MADE_UP])
        .arg(&pictures)
        .output()
        .unwrap();
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
    let (client, _daemon) = daemon(&root).await;

    let found: BlotFound = client
        .call(Call::FindBlots {
            folder: pictures.to_string_lossy().into(),
        })
        .await
        .unwrap();
    assert_eq!(found.pictures.len(), 4);
    assert_eq!(found.aside.len(), 1);
    assert!(found.aside[0].reason.contains("Export for Analysis"));

    let project: String = client
        .call(Call::CreateBlots {
            parent: root.to_string_lossy().into(),
            name: "Made-up blots".into(),
            folder: pictures.to_string_lossy().into(),
        })
        .await
        .unwrap();
    let analysis = read(&client, &project).await;
    assert_eq!(analysis.kind, GuidedKind::WesternBlot);
    // Experiment design first, skipped in an analysis made from its
    // pictures (phase 5).
    assert!(analysis.design.as_ref().is_some_and(|d| d.skipped()));
    assert_eq!(
        analysis.steps.iter().map(|s| s.id).collect::<Vec<_>>(),
        [&[GuidedStepId::Design][..], GuidedKind::WesternBlot.steps()].concat()
    );
    assert!(
        analysis
            .inputs
            .iter()
            .all(|i| i.role == GuidedInputRole::BlotPicture)
    );
    assert!(Path::new(&project).join("data/blot1_PSA.tif").is_symlink());

    // Your blots: the imager's three, the figure's copy set aside.
    let blots: GuidedBlots = client
        .call(Call::ReadBlots {
            project: project.clone(),
        })
        .await
        .unwrap();
    let shows: Vec<(&str, Option<&str>, BlotRole, u32)> = blots
        .pictures
        .iter()
        .map(|p| (p.file.as_str(), p.protein.as_deref(), p.role, p.stored_bits))
        .collect();
    assert_eq!(
        shows,
        [
            (
                "data/blot1_GAPDH.tif",
                Some("GAPDH"),
                BlotRole::LoadingProtein,
                16
            ),
            ("data/blot1_PSA.tif", Some("PSA"), BlotRole::Interest, 16),
            (
                "data/blot1_StainFree.tif",
                Some("Total protein"),
                BlotRole::LoadingTotal,
                16
            ),
        ]
    );
    assert!(blots.pictures.iter().all(|p| p.membrane == 1));
    let gapdh = &blots.pictures[0];
    assert_eq!(gapdh.top, Some(65535.0));
    assert!(gapdh.saturated > 0);
    assert!(blots.pictures[1..].iter().all(|p| p.saturated == 0));
    assert!(blots.pictures.iter().all(|p| {
        p.display
            .as_deref()
            .is_some_and(|d| Path::new(&project).join(d).is_file())
    }));
    let figure = blots
        .aside
        .iter()
        .find(|a| a.file == "Fig2_PSA_final.jpg")
        .unwrap();
    assert!(figure.display_copy, "{figure:?}");
    let checks: Vec<&str> = blots
        .picture_checks
        .iter()
        .map(|c| c.text.as_str())
        .collect();
    assert_eq!(blots.picture_checks[0].outcome, GuidedOutcome::Warning);
    assert!(
        checks[0].starts_with("GAPDH: ") && checks[0].contains("(65,535)"),
        "{checks:?}"
    );
    assert!(
        checks
            .contains(&"All 3 pictures are the imager's own: 16-bit, one colour, not compressed."),
        "{checks:?}"
    );
    assert!(
        checks.contains(
            &"2 pictures set aside: 1 saved for a figure and 1 not a picture Sandhill measures."
        ),
        "{checks:?}"
    );

    // Continue: the lanes found on the total-protein picture.
    let blots: GuidedBlots = client
        .call(Call::SaveBlots {
            project: project.clone(),
            revision: blots.revision,
            edits: BlotEdits::default(),
            confirm: true,
        })
        .await
        .unwrap();
    let analysis = read(&client, &project).await;
    assert_eq!(
        status(&analysis, GuidedStepId::Blots),
        GuidedStatus::Warning
    );
    let membrane = &blots.membranes[0];
    assert_eq!(membrane.found_on, ["data/blot1_StainFree.tif"]);
    assert_eq!(membrane.lanes.len(), 8, "{:?}", membrane.lanes);
    for (lane, centre) in membrane
        .lanes
        .iter()
        .zip((0..8).map(|i| 60.0 + 68.0 * i as f64))
    {
        let middle = (lane.left + lane.right) / 2.0;
        assert!((middle - centre).abs() < 6.0, "{lane:?} against {centre}");
    }
    assert!(membrane.slant.abs() < 0.01);

    // "How many lanes?": 8 even lanes between two ends.
    let blots: GuidedBlots = client
        .call(Call::FindBlotLanes {
            project: project.clone(),
            revision: blots.revision,
            membrane: 1,
            count: Some(8),
            ends: Some((26.0, 570.0)),
            turn: None,
        })
        .await
        .unwrap();
    let membrane = &blots.membranes[0];
    assert!(membrane.by_hand);
    assert_eq!(membrane.lanes.len(), 8);
    assert!((membrane.lanes[0].left - 26.0).abs() < 1e-9);
    assert!((membrane.lanes[7].right - 570.0).abs() < 1e-9);

    // Names for each lane, then "Confirm the Lanes and Samples".
    let names = [
        "Veh_1", "Veh_2", "Veh_3", "Veh_4", "R1881_1", "R1881_2", "R1881_3", "R1881_4",
    ];
    let lanes: Vec<BlotLane> = membrane
        .lanes
        .iter()
        .zip(names)
        .map(|(lane, name)| BlotLane {
            sample: name.into(),
            ..lane.clone()
        })
        .collect();
    let refused = client
        .call::<GuidedBlots>(Call::SaveBlotLanes {
            project: project.clone(),
            revision: blots.revision,
            membrane: 1,
            lanes: membrane.lanes.clone(),
            marker_sizes: Vec::new(),
            confirm: true,
        })
        .await
        .unwrap_err();
    assert!(refused.to_string().contains("Name the sample"), "{refused}");
    let blots: GuidedBlots = client
        .call(Call::SaveBlotLanes {
            project: project.clone(),
            revision: blots.revision,
            membrane: 1,
            lanes,
            marker_sizes: Vec::new(),
            confirm: true,
        })
        .await
        .unwrap();
    let analysis = read(&client, &project).await;
    assert_eq!(status(&analysis, GuidedStepId::Lanes), GuidedStatus::Done);
    assert_eq!(status(&analysis, GuidedStepId::Samples), GuidedStatus::Done);
    assert_eq!(
        blots.samples.unit,
        Some(ImageSampleUnit::IndependentExperiment)
    );
    assert_eq!(blots.samples.group_factor.as_deref(), Some("group"));
    assert_eq!(blots.samples.batch_factor.as_deref(), Some("experiment"));
    let groups: Vec<(&str, &str, &str)> = blots
        .samples
        .rows
        .iter()
        .map(|r| {
            (
                r.sample.as_str(),
                r.factors["group"].as_str(),
                r.factors["experiment"].as_str(),
            )
        })
        .collect();
    assert_eq!(groups[0], ("Veh_1", "Veh", "1"));
    assert_eq!(groups[7], ("R1881_4", "R1881", "4"));
    let lanes_tsv = fs::read_to_string(Path::new(&project).join(BLOTS_LANES)).unwrap();
    assert!(lanes_tsv.starts_with("membrane\tlane\tleft\tright\tslant\tturn\tholds\tsample\n"));
    assert_eq!(lanes_tsv.lines().count(), 9);

    // Your samples: Veh is called Vehicle.
    let mut samples = blots.samples.clone();
    for row in &mut samples.rows {
        if row.factors["group"] == "Veh" {
            row.factors.insert("group".into(), "Vehicle".into());
        }
    }
    let blots: GuidedBlots = client
        .call(Call::SaveBlotSamples {
            project: project.clone(),
            revision: blots.revision,
            samples,
        })
        .await
        .unwrap();
    let table = fs::read_to_string(Path::new(&project).join(BLOTS_SAMPLE_GROUPS)).unwrap();
    assert!(table.contains("Veh_1\t1\ttrue\t1\tVehicle\n"), "{table}");

    // Bands: PSA clicked in lane 1, GAPDH in lane 1; total protein comes
    // with the lanes.
    let asks = vec![
        BlotAsk {
            picture: "data/blot1_PSA.tif".into(),
            band: 0,
            lane: 0,
            row: 121.0,
            whole: false,
        },
        BlotAsk {
            picture: "data/blot1_GAPDH.tif".into(),
            band: 0,
            lane: 0,
            row: 258.0,
            whole: false,
        },
    ];
    let blots: GuidedBlots = client
        .call(Call::MeasureBlotBands {
            project: project.clone(),
            revision: blots.revision,
            asks: asks.clone(),
            fixes: Vec::new(),
            background: BlotBackground::UnderProfile,
            confirm: true,
        })
        .await
        .unwrap();
    let psa: Vec<&BlotBand> = blots
        .bands
        .iter()
        .filter(|b| b.picture == "data/blot1_PSA.tif")
        .collect();
    assert_eq!(psa.len(), 8);
    let first = psa[0].volume;
    for (band, amp) in psa.iter().zip([1.0, 2.0, 3.0, 4.0, 1.0, 2.0, 3.0, 4.0]) {
        assert!((band.peak - 120.0).abs() <= 2.0, "{band:?}");
        let ratio = band.volume / first;
        assert!(
            (ratio - amp).abs() / amp < 0.03,
            "lane {}: {ratio}",
            band.lane
        );
        assert!(!band.faint && band.saturated == 0);
    }
    let gapdh: Vec<&BlotBand> = blots
        .bands
        .iter()
        .filter(|b| b.picture == "data/blot1_GAPDH.tif")
        .collect();
    assert_eq!(
        gapdh
            .iter()
            .filter(|b| b.saturated > 0)
            .map(|b| b.lane)
            .collect::<Vec<_>>(),
        [6]
    );
    assert_eq!(blots.totals.len(), 8);
    let totals: Vec<f64> = blots
        .totals
        .iter()
        .map(|t| t.volume / blots.totals[0].volume)
        .collect();
    for (got, want) in totals
        .iter()
        .zip([1.0, 1.1, 0.9, 1.0, 1.05, 0.95, 1.0, 1.0])
    {
        assert!((got - want).abs() / want < 0.03, "{totals:?}");
    }
    assert!(blots.radius.is_some_and(|r| r > 0.0));
    let analysis = read(&client, &project).await;
    assert_eq!(
        status(&analysis, GuidedStepId::Bands),
        GuidedStatus::Warning
    );
    assert!(
        blots.band_checks[0]
            .text
            .starts_with("GAPDH: the bands in lane 7 hold pixels at the top value."),
        "{:?}",
        blots.band_checks
    );
    let bands_tsv = fs::read_to_string(Path::new(&project).join(BLOTS_BANDS)).unwrap();
    assert!(bands_tsv.starts_with("picture\tshows\tband\tlane\tsample\tvolume\t"));
    assert_eq!(bands_tsv.lines().count(), 1 + 8 + 8 + 8);

    // Normalise: total protein is suggested, since GAPDH ran out of range
    // in lane 7; each PSA band is divided by its lane's total protein,
    // and Vehicle's samples average 1.
    let blots: GuidedBlots = client
        .call(Call::SaveBlotNormalise {
            project: project.clone(),
            revision: blots.revision,
            divide: None,
            show: None,
            reference: None,
            confirm: false,
        })
        .await
        .unwrap();
    let n = blots.normalise.clone().unwrap();
    assert_eq!(n.divide, BlotDivide::Total);
    assert_eq!(n.suggested, BlotDivide::Total);
    assert_eq!(n.why, "Suggested: GAPDH ran out of range in 1 lane.");
    assert_eq!(
        n.offered,
        [BlotDivide::Total, BlotDivide::Protein("GAPDH".into())]
    );
    assert_eq!(n.proteins, ["PSA"]);
    assert_eq!(n.reference.as_deref(), Some("Vehicle"));
    assert_eq!(n.blocks.as_deref(), Some("experiment"));
    assert!(!n.several);
    assert_eq!(n.rows.len(), 8);
    // PSA 1, 2, 3, 4 (twice) over total protein 1, 1.1, 0.9, 1, 1.05,
    // 0.95, 1, 1.
    let want = [
        1.0,
        2.0 / 1.1,
        3.0 / 0.9,
        4.0,
        1.0 / 1.05,
        2.0 / 0.95,
        3.0,
        4.0,
    ];
    let base = n.rows[0].ratio.unwrap();
    for (row, want) in n.rows.iter().zip(want) {
        let got = row.ratio.unwrap() / base;
        assert!(
            (got - want).abs() / want < 0.03,
            "{row:?}: {got} against {want}"
        );
    }
    let vehicle: f64 = want[..4].iter().map(|x: &f64| x.log2()).sum::<f64>() / 4.0;
    let fold = n.rows[7].fold.unwrap();
    let expected = 2f64.powf(4f64.log2() - vehicle);
    assert!(
        (fold - expected).abs() / expected < 0.03,
        "{fold} against {expected}"
    );
    assert!(
        n.checks[0]
            .text
            .starts_with("GAPDH holds pixels at the camera's top value in lane 7 (open circles)"),
        "{:?}",
        n.checks
    );
    assert!(n.checks.iter().any(|c| c.outcome == GuidedOutcome::Pass
        && c.text == "Total protein differs by 10% at most between lanes: that is the unevenness dividing by it takes out."));
    assert!(n.checks.iter().any(|c| c.text.starts_with(
        "Total protein doesn't follow the groups: the two groups' lanes average within"
    )));
    let lane7 = n.lanes.iter().find(|l| l.lane == 6).unwrap();
    assert!(lane7.housekeeping_saturated);
    let samples_tsv = fs::read_to_string(Path::new(&project).join(BLOTS_SAMPLES)).unwrap();
    let mut lines = samples_tsv.lines();
    assert_eq!(
        lines.next(),
        Some("sample\tgroup\tblock\tblot\ttarget\trelative_log2\tlanes\tdivided_by")
    );
    let first: Vec<&str> = lines.next().unwrap().split('\t').collect();
    assert_eq!(first[..5], ["Veh_1", "Vehicle", "1", "blot 1", "PSA"]);
    assert_eq!(first[6..], ["1", "total protein"]);
    assert_eq!(samples_tsv.lines().count(), 9);
    let normalised = fs::read_to_string(Path::new(&project).join(BLOTS_NORMALISED)).unwrap();
    assert!(normalised.starts_with("membrane\tlane\tsample\tgroup\texperiment\tprotein\t"));
    let loading = fs::read_to_string(Path::new(&project).join(BLOTS_LOADING)).unwrap();
    assert_eq!(loading.lines().count(), 9);
    let analysis = read(&client, &project).await;
    let step = analysis
        .steps
        .iter()
        .find(|s| s.id == GuidedStepId::Normalise)
        .unwrap();
    assert_eq!(step.status, GuidedStatus::NotRun);
    assert_eq!(
        step.sentence.as_deref(),
        Some("Normalised to total protein. 1 warning says why not GAPDH.")
    );
    // Normalise's figures, as R saves them on the step: Continue keeps
    // them among the step's outputs, so the Guide's next save of the
    // whole record is taken (the window found it refused once).
    let figure = "results/figures/normalise-loading.png";
    fs::create_dir_all(Path::new(&project).join("results/figures")).unwrap();
    fs::write(Path::new(&project).join(figure), b"\x89PNG\r\n\x1a\n").unwrap();
    let mut analysis = read(&client, &project).await;
    let step = analysis
        .steps
        .iter_mut()
        .find(|s| s.id == GuidedStepId::Normalise)
        .unwrap();
    step.set_figures(vec![GuidedFigure {
        file: figure.into(),
        label: "The loading control in each lane".into(),
        plot: Some(QuickPlot::BlotLoading),
        table: None,
    }]);
    client
        .call::<serde_json::Value>(Call::GuidedSave {
            project: project.clone(),
            analysis: Box::new(analysis),
        })
        .await
        .unwrap();
    // GAPDH chosen: its own saturated lane is said plainly, and lane 7
    // reads high; Continue settles the step with its warning.
    let blots: GuidedBlots = client
        .call(Call::SaveBlotNormalise {
            project: project.clone(),
            revision: blots.revision,
            divide: Some(BlotDivide::Protein("GAPDH".into())),
            show: Some(BlotShow::AsMeasured),
            reference: None,
            confirm: true,
        })
        .await
        .unwrap();
    let n = blots.normalise.clone().unwrap();
    assert_eq!(n.divide, BlotDivide::Protein("GAPDH".into()));
    assert_eq!(n.show, BlotShow::AsMeasured);
    assert!(n.checks[0].text.starts_with(
        "GAPDH holds pixels at the camera's top value in lane 7: it stops rising there"
    ));
    let analysis = read(&client, &project).await;
    assert_eq!(
        status(&analysis, GuidedStepId::Normalise),
        GuidedStatus::Warning
    );
    let normalise = analysis
        .steps
        .iter()
        .find(|s| s.id == GuidedStepId::Normalise)
        .unwrap();
    assert!(
        normalise.outputs.iter().any(|o| o == figure),
        "{normalise:?}"
    );
    assert!(normalise.outputs.iter().any(|o| o == BLOTS_SAMPLES));
    // A save of the whole record from an older copy keeps the device's
    // Western blot record, as RT-qPCR's.
    let mut stale = analysis.clone();
    stale.blots.as_mut().unwrap().normalise = None;
    client
        .call::<serde_json::Value>(Call::GuidedSave {
            project: project.clone(),
            analysis: Box::new(stale),
        })
        .await
        .unwrap();
    let kept = read(&client, &project).await;
    assert!(kept.blots.as_ref().unwrap().normalise.is_some());

    // The blot for a figure: PSA, then GAPDH, then total protein, cut from
    // the imager's own pictures, each with one linear range; and the
    // uncropped blots with the original files' SHA-256.
    let blots: GuidedBlots = client
        .call(Call::MakeBlotFigure {
            project: project.clone(),
            revision: blots.revision,
            options: BlotFigureOptions::default(),
        })
        .await
        .unwrap();
    let figure = blots.figure.clone().unwrap();
    assert_eq!(
        figure
            .strips
            .iter()
            .map(|s| s.protein.as_str())
            .collect::<Vec<_>>(),
        ["PSA", "GAPDH", "Total protein"]
    );
    assert!(figure.splits.is_empty());
    let psa = &figure.strips[0];
    assert!(
        psa.top < 110.0 && psa.bottom > 130.0 && psa.low < psa.high,
        "{psa:?}"
    );
    for file in [
        &figure.png,
        &figure.pdf,
        &figure.tiff,
        &figure.uncropped,
        &figure.originals,
    ] {
        assert!(Path::new(&project).join(file).is_file(), "{file}");
    }
    let originals = fs::read_to_string(Path::new(&project).join(&figure.originals)).unwrap();
    assert_eq!(originals.lines().count(), 4, "{originals}");
    assert!(originals.contains(&blots.pictures[1].sha256));
    if let Some(keep) = std::env::var_os("SANDHILL_KEEP_BLOT_FIGURE") {
        fs::copy(
            Path::new(&project).join(&figure.png),
            Path::new(&keep).join("blot-figure.png"),
        )
        .unwrap();
        fs::copy(
            Path::new(&project).join(&figure.uncropped),
            Path::new(&keep).join("uncropped-blots.pdf"),
        )
        .unwrap();
    }
    // Options…' Preview (Q1378): the picture alone, in the previews'
    // folder; the record, its revision and the figure kept as they were.
    let figure_bytes = fs::read(Path::new(&project).join(&figure.png)).unwrap();
    let preview: String = client
        .call(Call::PreviewBlotFigure {
            project: project.clone(),
            revision: blots.revision,
            options: BlotFigureOptions {
                lanes: vec![0, 1, 3],
                ..BlotFigureOptions::default()
            },
        })
        .await
        .unwrap();
    assert_eq!(preview, ".sandhill/figure-preview/blot-figure.png");
    let drawn = fs::read(Path::new(&project).join(&preview)).unwrap();
    assert!(drawn.starts_with(b"\x89PNG") && drawn != figure_bytes);
    let unchanged = read(&client, &project).await;
    let still = unchanged.blots.as_ref().unwrap();
    assert_eq!(still.revision, blots.revision);
    assert_eq!(still.figure, blots.figure);
    assert_eq!(
        fs::read(Path::new(&project).join(&figure.png)).unwrap(),
        figure_bytes
    );
    // Lanes 1, 2 and 4: lane 3 left out, so a dividing line stands
    // before the third lane shown.
    let blots: GuidedBlots = client
        .call(Call::MakeBlotFigure {
            project: project.clone(),
            revision: blots.revision,
            options: BlotFigureOptions {
                lanes: vec![0, 1, 3],
                proteins: vec!["PSA".into(), "Total protein".into()],
                ..BlotFigureOptions::default()
            },
        })
        .await
        .unwrap();
    let figure = blots.figure.clone().unwrap();
    assert_eq!(figure.splits, [2]);
    assert_eq!(figure.strips.len(), 2);

    // The report, written from the record before Compare groups ran: the
    // pictures' methods, Normalise's, the blot for a figure, the uncropped
    // blots and what journals ask; the slides and scripts beside it.
    let written: GuidedReportWritten = client
        .call(Call::GuidedReport {
            project: project.clone(),
            render: false,
        })
        .await
        .unwrap();
    let report = fs::read_to_string(Path::new(&project).join(&written.file)).unwrap();
    for part in [
        "A Western blot analysis made with Sandhill",
        "Western blots were imaged and saved as three 16-bit grey pictures of one membrane (the files name their software: tifffile.py).",
        "Each band's volume was divided by the GAPDH band in its own lane",
        "In the blot for a figure each strip was shown with one linear range applied to every pixel, with no gamma: PSA ",
        "## The blot for a figure",
        "![The blot for a figure](results/figures/blot/blot-figure.png)",
        "A line divides lanes that didn't sit side by side on the gel.",
        "## The uncropped blots",
        "(results/figures/uncropped/originals.tsv)",
        "## What journals ask, and where it is",
        "| Loading controls on the same blot (Nature) | Yes: total protein and GAPDH, on the same membrane as the bands. |",
        "| Whether the signal was linear with the amount loaded (JBC) | Not measured: no dilution series was loaded. |",
        "| Splices marked with a line; no splicing between blots (Nature, JBC) | 1 dividing line drawn; strips never join membranes. |",
        "| Antibodies with their catalogue, lot and RRID (JBC, EMBO) | Missing for GAPDH and PSA",
    ] {
        assert!(report.contains(part), "{part}\n\n{report}");
    }
    assert!(written.scripts.is_some(), "{written:?}");

    let profile: BlotProfile = client
        .call(Call::ReadBlotProfile {
            project: project.clone(),
            picture: "data/blot1_PSA.tif".into(),
            lane: 3,
        })
        .await
        .unwrap();
    assert_eq!(profile.profile.len(), profile.background.len());
    let at = (120 / profile.step) as usize;
    assert!(profile.profile[at] - profile.background[at] > 5000.0);

    // A box moved by hand is kept and marked; the other way of taking the
    // background changes the numbers only a little on a flat ground.
    let fix = BlotFix {
        picture: "data/blot1_PSA.tif".into(),
        band: 0,
        lane: 2,
        top: 105.0,
        bottom: 135.0,
    };
    let blots: GuidedBlots = client
        .call(Call::MeasureBlotBands {
            project: project.clone(),
            revision: blots.revision,
            asks,
            fixes: vec![fix],
            background: BlotBackground::AroundBox,
            confirm: false,
        })
        .await
        .unwrap();
    let fixed = blots
        .bands
        .iter()
        .find(|b| b.picture == "data/blot1_PSA.tif" && b.lane == 2)
        .unwrap();
    assert!(fixed.fixed && fixed.top == 105.0 && fixed.bottom == 135.0);
    let psa: Vec<f64> = blots
        .bands
        .iter()
        .filter(|b| b.picture == "data/blot1_PSA.tif")
        .map(|b| b.volume)
        .collect();
    assert!(((psa[3] / psa[0]) - 4.0).abs() / 4.0 < 0.03, "{psa:?}");
    let analysis = read(&client, &project).await;
    assert_eq!(
        status(&analysis, GuidedStepId::Bands),
        GuidedStatus::OutOfDate
    );

    // A lane taken away: the hand fix named a lane by its place, so it
    // goes, and the bands measured on the old lanes wait for Find the
    // Bands Again.
    let mut fewer = blots.membranes[0].lanes.clone();
    fewer.remove(0);
    let blots: GuidedBlots = client
        .call(Call::SaveBlotLanes {
            project: project.clone(),
            revision: blots.revision,
            membrane: 1,
            lanes: fewer,
            marker_sizes: Vec::new(),
            confirm: false,
        })
        .await
        .unwrap();
    assert!(blots.fixes.is_empty());
    assert!(blots.bands.is_empty() && blots.totals.is_empty());
    assert_eq!(blots.asks.len(), 2);
    assert!(
        blots
            .band_checks
            .iter()
            .any(|c| c.outcome == GuidedOutcome::Warning
                && c.text.starts_with("The lanes changed after")
                && c.text.contains("Find the Bands Again")),
        "{:?}",
        blots.band_checks
    );
    let bands_tsv = fs::read_to_string(Path::new(&project).join(BLOTS_BANDS)).unwrap();
    assert_eq!(bands_tsv.lines().count(), 1);

    // Straighten…: the pictures shown are turned as the measurer turns
    // them, so the lanes drawn on them line up.
    let blots: GuidedBlots = client
        .call(Call::FindBlotLanes {
            project: project.clone(),
            revision: blots.revision,
            membrane: 1,
            count: None,
            ends: None,
            turn: Some(2.0),
        })
        .await
        .unwrap();
    assert_eq!(blots.membranes[0].turn, 2.0);
    assert_eq!(blots.membranes[0].lanes.len(), 8);
    for picture in &blots.pictures {
        let shown = picture.display.as_deref().unwrap();
        assert!(shown.ends_with("-turn2-dark.png"), "{shown}");
        assert!(Path::new(&project).join(shown).is_file());
    }

    // Add Pictures…: a picture already here is skipped; a new one whose
    // name is taken goes under its folder's name.
    let more = root.join("more");
    fs::create_dir(&more).unwrap();
    fs::copy(
        pictures.join("blot1_GAPDH.tif"),
        more.join("blot1_GAPDH.tif"),
    )
    .unwrap();
    let made = common::python_command(&python)
        .args([
            "-c",
            "import sys, numpy as np, tifffile; tifffile.imwrite(sys.argv[1], np.full((400, 600), 900, np.uint16))",
        ])
        .arg(more.join("blot1_PSA.tif"))
        .output()
        .unwrap();
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
    let blots: GuidedBlots = client
        .call(Call::AddBlotPictures {
            project: project.clone(),
            revision: blots.revision,
            folder: more.to_string_lossy().into(),
        })
        .await
        .unwrap();
    assert_eq!(blots.pictures.len(), 4);
    assert!(
        blots
            .pictures
            .iter()
            .any(|p| p.file == "data/more/blot1_PSA.tif")
    );
    assert!(
        Path::new(&project)
            .join("data/more/blot1_PSA.tif")
            .is_symlink()
    );
    let analysis = read(&client, &project).await;
    assert_eq!(
        status(&analysis, GuidedStepId::Blots),
        GuidedStatus::OutOfDate
    );
    assert_eq!(analysis.inputs.len(), 5);
    let again = client
        .call::<GuidedBlots>(Call::AddBlotPictures {
            project: project.clone(),
            revision: blots.revision,
            folder: more.to_string_lossy().into(),
        })
        .await
        .unwrap_err();
    assert!(again.to_string().contains("No new pictures"), "{again}");
}

#[tokio::test]
async fn a_figures_copy_is_measured_only_when_it_is_the_only_picture() {
    let Some(python) = picture_python() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let pictures = root.join("pictures");
    fs::create_dir(&pictures).unwrap();
    let made = common::python_command(&python)
        .args(["-c", MADE_UP])
        .arg(&pictures)
        .output()
        .unwrap();
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
    let only = root.join("only");
    fs::create_dir(&only).unwrap();
    fs::rename(
        pictures.join("Fig2_PSA_final.jpg"),
        only.join("Fig2_PSA_final.jpg"),
    )
    .unwrap();
    let (client, _daemon) = daemon(&root).await;
    let project: String = client
        .call(Call::CreateBlots {
            parent: root.to_string_lossy().into(),
            name: "Only a figure".into(),
            folder: only.to_string_lossy().into(),
        })
        .await
        .unwrap();
    let blots: GuidedBlots = client
        .call(Call::ReadBlots {
            project: project.clone(),
        })
        .await
        .unwrap();
    assert_eq!(blots.pictures.len(), 1);
    assert_eq!(
        blots.pictures[0].display_copy.as_deref(),
        Some("a JPEG, saved for a figure")
    );
    assert!(
        blots
            .picture_checks
            .iter()
            .any(|c| c.text.contains("This is the only picture I have")),
        "{:?}",
        blots.picture_checks
    );
    let refused = client
        .call::<GuidedBlots>(Call::SaveBlots {
            project: project.clone(),
            revision: blots.revision,
            edits: BlotEdits::default(),
            confirm: true,
        })
        .await
        .unwrap_err();
    assert!(
        refused.to_string().contains("No picture is measured"),
        "{refused}"
    );
    let blots: GuidedBlots = client
        .call(Call::SaveBlots {
            project: project.clone(),
            revision: blots.revision,
            edits: BlotEdits {
                only_picture: true,
                ..BlotEdits::default()
            },
            confirm: true,
        })
        .await
        .unwrap();
    assert_eq!(blots.membranes.len(), 1);
    assert_eq!(
        blots.membranes[0].lanes.len(),
        8,
        "{:?}",
        blots.membranes[0].lanes
    );
    assert!(
        blots
            .picture_checks
            .iter()
            .any(|c| c.outcome == GuidedOutcome::Warning && c.text == BLOT_DISPLAY_WARNING)
    );
}

/// The imager's 16-bit pictures (named as Image Lab's), an ImageJ copy of
/// one stretched by 6 and clipped at 0 and 65,535, an ImageJ copy of the
/// other saved again unchanged, and alone an ImageJ 16-bit file never
/// stretched.
const IMAGEJ_COPIES: &str = r#"
import sys
from pathlib import Path
import numpy as np
import tifffile
out = Path(sys.argv[1])
rng = np.random.default_rng(11)
h, w = 300, 500
y = np.arange(h)[:, None].astype(float)
x = np.arange(w)[None, :].astype(float)
def blot(row, heights):
    a = 600.0 + rng.normal(0, 15, (h, w))
    for i, k in enumerate(heights):
        a += k * np.exp(-0.5 * ((y - row) / 5.0) ** 2) * np.exp(-(((x - (60 + 60 * i)) / 20.0) ** 8))
    return np.clip(np.round(a), 0, 65535).astype(np.uint16)
psa, gapdh = blot(120, [3000, 6000, 9000, 12000] * 2), blot(200, [20000] * 8)
both = out / "both"
both.mkdir()
tifffile.imwrite(both / "PSA.tif", psa, software="Image Lab Touch 2.3")
tifffile.imwrite(both / "GAPDH.tif", gapdh, software="Image Lab Touch 2.3")
stretched = np.clip(psa.astype(float) * 6 - 4000, 0, 65535).astype(np.uint16)
assert (stretched == 65535).any() and (stretched == 0).any()
tifffile.imwrite(both / "PSA.raw16.tif", stretched, imagej=True)
tifffile.imwrite(both / "GAPDH copy.tif", gapdh, imagej=True)
alone = out / "alone"
alone.mkdir()
tifffile.imwrite(alone / "PSA.tif", psa, imagej=True)
"#;

/// Q1142: ImageJ's 16-bit copies are set aside as the 8-bit copies are:
/// one with pixels at 65,535 (its contrast stretched), and one saved again
/// beside the imager's own pictures. A 16-bit file ImageJ saved, alone and
/// never stretched, is measured.
#[tokio::test]
async fn imagej_16_bit_copies_are_set_aside_beside_the_imagers_own() {
    let Some(python) = picture_python() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let made = common::python_command(&python)
        .args(["-c", IMAGEJ_COPIES])
        .arg(&root)
        .output()
        .unwrap();
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
    let (client, _daemon) = daemon(&root).await;
    let open = |name: &'static str, folder: &'static str| {
        let client = &client;
        let root = &root;
        async move {
            let project: String = client
                .call(Call::CreateBlots {
                    parent: root.to_string_lossy().into(),
                    name: name.into(),
                    folder: root.join(folder).to_string_lossy().into(),
                })
                .await
                .unwrap();
            client
                .call::<GuidedBlots>(Call::ReadBlots { project })
                .await
                .unwrap()
        }
    };

    let both = open("Copies beside", "both").await;
    let mut kept: Vec<&str> = both.pictures.iter().map(|p| p.file.as_str()).collect();
    kept.sort_unstable();
    assert_eq!(kept, ["data/GAPDH.tif", "data/PSA.tif"], "{both:?}");
    assert!(both.pictures.iter().all(|p| p.display_copy.is_none()));
    let reason = |file: &str| {
        both.aside
            .iter()
            .find(|a| a.file == file)
            .map(|a| (a.display_copy, a.reason.clone()))
            .unwrap_or_else(|| panic!("{file} not set aside: {:?}", both.aside))
    };
    let (copy, why) = reason("PSA.raw16.tif");
    assert!(copy, "{why}");
    assert!(
        why.contains("16 bits saved by ImageJ, with pixels at 65,535"),
        "{why}"
    );
    let (copy, why) = reason("GAPDH copy.tif");
    assert!(copy, "{why}");
    assert!(
        why.contains("16 bits saved by ImageJ, beside the imager's own pictures"),
        "{why}"
    );

    let alone = open("A copy alone", "alone").await;
    assert_eq!(alone.pictures.len(), 1, "{alone:?}");
    assert!(
        alone.pictures[0].software.starts_with("ImageJ"),
        "{:?}",
        alone.pictures[0].software
    );
    assert_eq!(alone.pictures[0].display_copy, None);
}

/// One membrane, 8 lanes as in MADE_UP: AR as a doublet, its upper peak at
/// row 150 (three fifths) and its lower at row 168 (two fifths), 1 to 4
/// times over across the lanes; and a total-protein stain for the lanes.
const DOUBLET: &str = r#"
import sys
from pathlib import Path
import numpy as np
import tifffile
out = Path(sys.argv[1])
rng = np.random.default_rng(5)
h, w = 400, 600
y = np.arange(h)[:, None].astype(float)
x = np.arange(w)[None, :].astype(float)
centres = [60 + 68 * i for i in range(8)]
def across(c):
    return np.exp(-(((x - c) / 21.0) ** 8))
def peak(row):
    return np.exp(-0.5 * ((y - row) / 4.0) ** 2)
ar = 1000.0 + rng.normal(0, 20, (h, w))
for c, k in zip(centres, [1, 2, 3, 4] * 2):
    ar += k * (3000 * peak(150) + 2000 * peak(168)) * across(c)
total = 1000.0 + rng.normal(0, 20, (h, w))
for c in centres:
    total += 4000 * ((y > 40) & (y < 360)) * across(c)
for name, a in [("blot1_AR.tif", ar), ("blot1_StainFree.tif", total)]:
    tifffile.imwrite(out / name, np.clip(np.round(a), 0, 65535).astype(np.uint16))
"#;

/// Q1141 and Q1155: a doublet clicked as usual is boxed from dip to dip
/// (its upper peak) and Bands says a second peak is joined to it in every
/// lane; with The whole band, every lane's box holds both peaks, the
/// warning gives way to the choice, and the lanes keep their ratios.
#[tokio::test]
async fn a_doublet_is_measured_whole_when_the_person_chooses() {
    let Some(python) = picture_python() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let pictures = root.join("pictures");
    fs::create_dir(&pictures).unwrap();
    let made = common::python_command(&python)
        .args(["-c", DOUBLET])
        .arg(&pictures)
        .output()
        .unwrap();
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
    let (client, _daemon) = daemon(&root).await;
    let project: String = client
        .call(Call::CreateBlots {
            parent: root.to_string_lossy().into(),
            name: "A doublet".into(),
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
    let blots: GuidedBlots = client
        .call(Call::SaveBlots {
            project: project.clone(),
            revision: blots.revision,
            edits: BlotEdits::default(),
            confirm: true,
        })
        .await
        .unwrap();
    let membrane = &blots.membranes[0];
    assert_eq!(membrane.lanes.len(), 8, "{:?}", membrane.lanes);
    let lanes: Vec<BlotLane> = membrane
        .lanes
        .iter()
        .enumerate()
        .map(|(i, lane)| BlotLane {
            sample: format!("{}_{}", if i < 4 { "Veh" } else { "R1881" }, i % 4 + 1),
            ..lane.clone()
        })
        .collect();
    let blots: GuidedBlots = client
        .call(Call::SaveBlotLanes {
            project: project.clone(),
            revision: blots.revision,
            membrane: 1,
            lanes,
            marker_sizes: Vec::new(),
            confirm: true,
        })
        .await
        .unwrap();
    let measure = |revision: u64, whole: bool| {
        let client = &client;
        let project = project.clone();
        async move {
            client
                .call::<GuidedBlots>(Call::MeasureBlotBands {
                    project,
                    revision,
                    asks: vec![BlotAsk {
                        picture: "data/blot1_AR.tif".into(),
                        band: 0,
                        lane: 0,
                        row: 150.0,
                        whole,
                    }],
                    fixes: Vec::new(),
                    background: BlotBackground::UnderProfile,
                    confirm: true,
                })
                .await
                .unwrap()
        }
    };
    let ar = |blots: &GuidedBlots| -> Vec<BlotBand> {
        let mut b: Vec<BlotBand> = blots
            .bands
            .iter()
            .filter(|b| b.picture == "data/blot1_AR.tif")
            .cloned()
            .collect();
        b.sort_by_key(|b| b.lane);
        b
    };
    let said = |blots: &GuidedBlots, outcome: GuidedOutcome, words: &str| {
        blots
            .band_checks
            .iter()
            .any(|c| c.outcome == outcome && c.text.contains(words))
    };

    // As clicked: the upper peak, dip to dip, and the second peak said.
    let peaks = measure(blots.revision, false).await;
    let one = ar(&peaks);
    assert_eq!(one.len(), 8);
    for b in &one {
        assert!((b.peak - 150.0).abs() <= 2.0, "{b:?}");
        assert!(b.bottom < 162.0 && b.top > 136.0, "dip to dip: {b:?}");
        assert!(b.joined_below && !b.joined_above, "{b:?}");
    }
    assert!(
        said(
            &peaks,
            GuidedOutcome::Warning,
            "AR: in every lane a second peak sits just below the box"
        ),
        "{:?}",
        peaks.band_checks
    );

    // The whole band: both peaks in every lane, chosen and said.
    let whole = measure(peaks.revision, true).await;
    assert!(whole.asks.iter().all(|a| a.whole));
    let both = ar(&whole);
    assert_eq!(both.len(), 8);
    for (b, a) in both.iter().zip(&one) {
        assert!(b.top < 145.0 && b.bottom > 172.0, "the whole band: {b:?}");
        assert!(!b.joined_below && !b.joined_above, "{b:?}");
        let gain = b.volume / a.volume;
        assert!((1.45..1.9).contains(&gain), "lane {}: {gain}", b.lane);
    }
    for (b, k) in both.iter().zip([1.0, 2.0, 3.0, 4.0, 1.0, 2.0, 3.0, 4.0]) {
        let ratio = b.volume / both[0].volume;
        assert!((ratio - k).abs() / k < 0.03, "lane {}: {ratio}", b.lane);
    }
    assert!(
        said(
            &whole,
            GuidedOutcome::Pass,
            "AR: the whole band in each of the 8 sample lanes"
        ),
        "{:?}",
        whole.band_checks
    );
    assert!(
        !said(&whole, GuidedOutcome::Warning, "second peak"),
        "{:?}",
        whole.band_checks
    );
}

/// Phase 5's real run: a plan's pictures added later (Add the Pictures…),
/// the marker not on them. Confirming Your blots names each lane from the
/// loading order without the marker, and each sample takes its planned
/// group at once, before Lanes is confirmed (the Lanes table showed "–").
#[tokio::test]
async fn a_plans_pictures_take_the_loading_orders_names_and_groups() {
    let Some(python) = picture_python() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let pictures = root.join("pictures");
    fs::create_dir(&pictures).unwrap();
    let made = common::python_command(&python)
        .args(["-c", MADE_UP])
        .arg(&pictures)
        .output()
        .unwrap();
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
    let (client, _daemon) = daemon(&root).await;
    let project: String = client
        .call(Call::GuidedCreatePlan {
            kind: GuidedKind::WesternBlot,
            parent: root.to_string_lossy().into(),
            name: "Planned blots".into(),
        })
        .await
        .unwrap();
    let first = read(&client, &project)
        .await
        .design
        .unwrap()
        .answers
        .unwrap();
    // Four groups of two: a marker and eight samples, as many as the
    // made-up blot's lanes once the marker is left out.
    let answers = DesignAnswers {
        samples: Some(DesignSamples::Cells),
        organism: Some(DesignOrganism::Human),
        groups: ["Veh", "R1881", "Enza", "Both"]
            .iter()
            .map(|g| DesignGroup::new(g, 2))
            .collect(),
        blot: Some(BlotPlan {
            protein: "PSA".into(),
            imager: Some(BlotImager::Fluorescence),
            control: Some(BlotControl::TotalProtein),
            series: false,
            lanes: Some(10),
            ..first.blot.clone().unwrap()
        }),
        ..first
    };
    let _: DesignAdvice = client
        .call(Call::GuidedDesignSave {
            project: project.clone(),
            answers,
        })
        .await
        .unwrap();
    let _: DesignSheet = client
        .call(Call::GuidedDesignSheet {
            project: project.clone(),
        })
        .await
        .unwrap();
    let order = fs::read_to_string(Path::new(&project).join(LOADING_ORDER)).unwrap();
    let planned: std::collections::BTreeMap<String, String> = order
        .lines()
        .skip(1)
        .map(|l| l.split('\t').collect::<Vec<_>>())
        .filter(|c| c[2] == "sample")
        .map(|c| (c[3].to_string(), c[4].to_string()))
        .collect();
    assert_eq!(planned.len(), 8, "{order}");
    assert!(
        order.lines().nth(1).unwrap().contains("\tmarker\t"),
        "{order}"
    );

    let blots: GuidedBlots = client
        .call(Call::ReadBlots {
            project: project.clone(),
        })
        .await
        .unwrap();
    let blots: GuidedBlots = client
        .call(Call::AddBlotPictures {
            project: project.clone(),
            revision: blots.revision,
            folder: pictures.to_string_lossy().into(),
        })
        .await
        .unwrap();
    assert_eq!(blots.pictures.len(), 3);
    let blots: GuidedBlots = client
        .call(Call::SaveBlots {
            project: project.clone(),
            revision: blots.revision,
            edits: BlotEdits::default(),
            confirm: true,
        })
        .await
        .unwrap();
    let lanes = &blots.membranes[0].lanes;
    assert_eq!(lanes.len(), 8);
    assert!(lanes.iter().all(|l| l.holds == BlotLaneHolds::Sample));
    let named: Vec<&str> = lanes.iter().map(|l| l.sample.as_str()).collect();
    let mut expected: Vec<&str> = order
        .lines()
        .skip(1)
        .map(|l| l.split('\t').nth(3).unwrap())
        .filter(|s| planned.contains_key(*s))
        .collect();
    expected.truncate(8);
    assert_eq!(named, expected);
    assert!(
        blots
            .lane_checks
            .iter()
            .any(|c| c.text.contains("The marker isn’t on this picture")),
        "{:?}",
        blots.lane_checks
    );
    let groups: Vec<(&str, &str)> = blots
        .samples
        .rows
        .iter()
        .map(|r| (r.sample.as_str(), r.factors["group"].as_str()))
        .collect();
    assert_eq!(groups.len(), 8, "{:?}", blots.samples);
    for (sample, group) in groups {
        assert_eq!(planned[sample], group, "{sample}");
    }
}
