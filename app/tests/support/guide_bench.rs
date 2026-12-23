//! The analyses for the AI in the RT-qPCR, Western blot and
//! Immunofluorescence Guides (`docs/design/ai-guide-plan.md`), each
//! confirmed as far as the first step an agent may ask for. The numbers
//! are made up, of human genes and proteins; no picture is opened.

use std::ffi::OsString;
use std::os::unix::fs::MetadataExt as _;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use sandhill_proto::{
    BLOTS_LOADING, BLOTS_NORMALISED, BLOTS_SAMPLES, Call, GUIDED_RECORD, GuidedAnalysis,
    GuidedBlots, GuidedQpcr, ImageField, QpcrEdits, QpcrEfficiency, QpcrPlateAnswer,
    QpcrTargetChoice,
};
use serde_json::{Value, json};

use super::guide_world::{SAMPLES, Study, World, record, world_with};
use super::recovery;

/// One test at a time, held from its first line to its last: each test puts
/// its own home folder, daemon and agents in this process's environment.
/// Two tests of one file otherwise run side by side in it, and the one after
/// would find the first one's deleted folders there and skip itself.
pub struct Alone {
    before: Vec<(OsString, OsString)>,
    _turn: MutexGuard<'static, ()>,
}

pub fn alone() -> Alone {
    static ONE: Mutex<()> = Mutex::new(());
    let turn = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    Alone {
        before: std::env::vars_os().collect(),
        _turn: turn,
    }
}

impl Drop for Alone {
    fn drop(&mut self) {
        // SAFETY: the file's other test is still waiting for its turn.
        unsafe {
            for (name, _) in std::env::vars_os() {
                std::env::remove_var(name);
            }
            for (name, value) in &self.before {
                std::env::set_var(name, value);
            }
        }
    }
}

/// RT-qPCR: two plates, three samples a group, confirmed through Reference
/// genes, so its groups can be compared.
pub fn qpcr_world(agent: &str) -> Option<World> {
    let one: fn(&Path, &Path) -> String = |socket, lab| qpcr(socket, lab, &["GAPDH"]);
    world_with(agent, true, &Study::Bench(one))
}

/// The same with a second reference gene, ACTB.
pub fn qpcr_two_references_world(agent: &str) -> Option<World> {
    let two: fn(&Path, &Path) -> String = |socket, lab| qpcr(socket, lab, &["GAPDH", "ACTB"]);
    world_with(agent, true, &Study::Bench(two))
}

/// Western blot: three blots with three groups, normalised to total protein.
pub fn blots_world(agent: &str) -> Option<World> {
    world_with(agent, true, &Study::Bench(blots))
}

/// The same blots with their bands measured and a blot for a figure cut,
/// normalised by the daemon and continued: its loading figure can be drawn.
pub fn blots_measured_world(agent: &str) -> Option<World> {
    let normalised: fn(&Path, &Path) -> String = |socket, lab| blots_measured(socket, lab, true);
    world_with(agent, true, &Study::Bench(normalised))
}

/// The same with Normalise opened for the first time, not yet continued.
pub fn blots_to_normalise_world(agent: &str) -> Option<World> {
    let open: fn(&Path, &Path) -> String = |socket, lab| blots_measured(socket, lab, false);
    world_with(agent, true, &Study::Bench(open))
}

/// Immunofluorescence: twelve fields of six samples, confirmed through Your
/// samples, its cells tried on a few fields.
pub fn cells_world(agent: &str) -> Option<World> {
    world_with(
        agent,
        true,
        &Study::Bench(|socket, lab| images(socket, lab, false)),
    )
}

/// The same fields with only the stained area measured, its lines saved.
pub fn areas_world(agent: &str) -> Option<World> {
    world_with(
        agent,
        true,
        &Study::Bench(|socket, lab| images(socket, lab, true)),
    )
}

/// One CFX plate of one gene: three wells of each sample, then a blank.
fn plate(folder: &Path, gene: &str, cq: impl Fn(usize) -> f64) {
    let mut table = String::from(
        ",Well,Fluor,Target,Content,Sample,Biological Set Name,Cq,Cq Mean,Cq Std. Dev,Starting Quantity (SQ)\n",
    );
    for (column, sample) in SAMPLES.iter().enumerate() {
        for (row, letter) in ["A", "B", "C"].iter().enumerate() {
            let value = cq(column) + 0.04 * row as f64;
            table.push_str(&format!(
                ",{letter}{:02},SYBR,{gene},Unkn-{},{sample},,{value:.2},,,\n",
                column + 1,
                column + 1
            ));
        }
    }
    table.push_str(&format!(",D01,SYBR,{gene},NTC,,,NaN,,,\n"));
    let file = format!("{gene} -  Quantification Cq Results.csv");
    std::fs::write(folder.join(file), table).unwrap();
}

fn qpcr(socket: &Path, lab: &Path, references: &[&str]) -> String {
    let exports = lab.join("exports");
    std::fs::create_dir_all(&exports).unwrap();
    // KLK3 comes five cycles sooner with R1881; the reference genes stay.
    let wobble = [0.0, 0.21, 0.1, 0.05, 0.26, 0.12];
    let klk3 = [25.0, 25.0, 25.0, 20.0, 20.0, 20.0];
    plate(&exports, "KLK3", |i| klk3[i] + wobble[i]);
    for (n, gene) in references.iter().enumerate() {
        plate(&exports, gene, |i| {
            18.2 - 2.0 * n as f64 + wobble[(5 + n - i) % 6] / 2.0
        });
    }
    let project: String = recovery::call(
        socket,
        Call::CreateQpcr {
            parent: lab.to_string_lossy().into_owned(),
            name: "LNCaP R1881 qPCR".into(),
            folder: exports.to_string_lossy().into_owned(),
        },
    );
    let send = |call: Call| -> GuidedQpcr { recovery::call(socket, call) };
    let read = record(&project).qpcr.unwrap();
    let plates = read
        .plates
        .iter()
        .map(|plate| QpcrPlateAnswer {
            plate: plate.id.clone(),
            swap: plate.swap.is_some().then_some(false),
            target: plate.target_guess.clone(),
        })
        .collect();
    let read = send(Call::SaveQpcrPlates {
        project: project.clone(),
        revision: read.revision,
        edits: QpcrEdits {
            plates,
            ..QpcrEdits::default()
        },
        confirm: true,
    });
    let read = send(Call::SaveQpcrTargets {
        project: project.clone(),
        revision: read.revision,
        targets: read
            .targets
            .iter()
            .map(|target| QpcrTargetChoice {
                target: target.target.clone(),
                kind: target.kind,
                efficiency: QpcrEfficiency::Assumed,
            })
            .collect(),
    });
    let mut samples = read.samples.clone();
    samples.unit = Some(sandhill_proto::ImageSampleUnit::IndependentExperiment);
    let read = send(Call::SaveQpcrSamples {
        project: project.clone(),
        revision: read.revision,
        samples,
    });
    let read = send(Call::SaveQpcrWells {
        project: project.clone(),
        revision: read.revision,
        left_out: Vec::new(),
        confirm: true,
    });
    send(Call::SaveQpcrReferences {
        project: project.clone(),
        revision: read.revision,
        used: None,
        confirm: true,
    });
    project
}

/// Writes `analysis` as the folder's record, with the steps it leaves out,
/// which the image steps find by their place.
fn write_record(folder: &Path, analysis: &Value) -> String {
    let mut analysis: GuidedAnalysis = serde_json::from_value(analysis.clone()).unwrap();
    analysis.add_missing_steps();
    let analysis = serde_json::to_string(&analysis).unwrap();
    let file = folder.join(GUIDED_RECORD);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, analysis).unwrap();
    folder.to_string_lossy().into_owned()
}

fn trust(socket: &Path, project: &str) {
    let _: Value = recovery::call(
        socket,
        Call::TrustFolder {
            path: project.into(),
        },
    );
}

/// PSA's doublings against total protein on three blots, each with its own
/// level and every group.
const BLOTS: [(&str, &str, u32, f64); 9] = [
    ("Vehicle_1", "Vehicle", 1, -5.0),
    ("R1881_1", "R1881", 1, -2.1),
    ("Enza_1", "Enza", 1, -4.0),
    ("Vehicle_2", "Vehicle", 2, -2.0),
    ("R1881_2", "R1881", 2, 1.0),
    ("Enza_2", "Enza", 2, -0.9),
    ("Vehicle_3", "Vehicle", 3, -7.1),
    ("R1881_3", "R1881", 3, -4.0),
    ("Enza_3", "Enza", 3, -6.0),
];

fn sample_rows<'a>(rows: impl Iterator<Item = (&'a str, &'a str, u32, u32)>) -> Value {
    json!({
        "unit": "independent_experiment", "group_factor": "group", "batch_factor": "experiment",
        "checks": [], "table": null,
        "rows": rows.map(|(sample, group, experiment, fields)| json!({
            "sample": sample, "fields": fields, "usable_fields": fields, "keep": true,
            "factors": {"group": group, "experiment": experiment.to_string()}
        })).collect::<Vec<_>>()
    })
}

fn blots(socket: &Path, lab: &Path) -> String {
    let folder = lab.join("LNCaP PSA blots");
    std::fs::create_dir_all(folder.join("results/blots")).unwrap();
    let mut samples =
        String::from("sample\tgroup\tblock\tblot\ttarget\trelative_log2\tlanes\tdivided_by\n");
    let mut rows = Vec::new();
    for (i, (sample, group, blot, doublings)) in BLOTS.iter().enumerate() {
        samples.push_str(&format!(
            "{sample}\t{group}\t{blot}\tblot {blot}\tPSA\t{doublings}\t1\ttotal protein\n"
        ));
        let ratio = 2f64.powf(*doublings);
        rows.push(json!({
            "membrane": blot, "lane": i % 3, "sample": sample, "group": group, "protein": "PSA",
            "picture": format!("data/blot{blot}_PSA.tif"), "band": 0, "volume": ratio * 1e6,
            "divided_by": "total protein", "loading": 1e6, "ratio": ratio, "fold": ratio / 0.04,
            "saturated": false, "faint": false
        }));
    }
    std::fs::write(folder.join(BLOTS_SAMPLES), samples).unwrap();
    for table in [BLOTS_NORMALISED, BLOTS_LOADING] {
        std::fs::write(folder.join(table), "membrane\tlane\n1\t1\n").unwrap();
    }
    let analysis = json!({
        "version": 1, "kind": "western-blot", "language": "r", "name": "LNCaP PSA blots",
        "inputs": [],
        "blots": {
            "revision": 7, "sources": [], "pictures": [],
            "samples": sample_rows(BLOTS.iter().map(|(sample, group, blot, _)| (*sample, *group, *blot, 1))),
            "normalise": {
                "divide": "total", "suggested": "total", "why": "", "reference": "Vehicle",
                "proteins": ["PSA"], "rows": rows, "lanes": [], "blocks": "experiment",
                "several": true, "checks": []
            }
        },
        "steps": [
            {"id": "blots", "status": "done"}, {"id": "lanes", "status": "done"},
            {"id": "samples", "status": "done"}, {"id": "bands", "status": "done"},
            {"id": "normalise", "status": "done",
             "outputs": [BLOTS_NORMALISED, BLOTS_LOADING, BLOTS_SAMPLES]}
        ]
    });
    let project = write_record(&folder, &analysis);
    trust(socket, &project);
    project
}

/// The blots with each membrane's lanes, bands and total protein, which
/// Normalise is worked out from, and a blot for a figure cut before.
fn blots_measured(socket: &Path, lab: &Path, confirm: bool) -> String {
    let project = blots(socket, lab);
    let mut analysis = serde_json::to_value(record(&project)).unwrap();
    let (mut pictures, mut membranes) = (Vec::new(), Vec::new());
    let (mut bands, mut totals) = (Vec::new(), Vec::new());
    for blot in 1..=3u32 {
        let file = |shows: &str| format!("data/blot{blot}_{shows}.tif");
        for (shows, role) in [("PSA", "interest"), ("StainFree", "loading-total")] {
            pictures.push(json!({
                "id": file(shows), "file": file(shows), "sha256": "0".repeat(64), "width": 600,
                "height": 400, "stored_bits": 16, "colour": "grey", "compression": "none",
                "brightest": 41260.0, "saturated": 0, "role": role, "membrane": blot,
                "protein": (role == "interest").then_some("PSA")
            }));
        }
        let on = BLOTS.iter().filter(|(_, _, on, _)| *on == blot);
        let mut lanes = Vec::new();
        for (lane, (sample, _, _, doublings)) in on.enumerate() {
            let left = 60.0 + 160.0 * lane as f64;
            lanes.push(
                json!({"left": left, "right": left + 120.0, "holds": "sample",
                              "sample": sample}),
            );
            // A little more loaded in each lane than in the one before.
            let loaded = 1e6 * (1.0 + 0.05 * lane as f64);
            let volume = loaded * 2f64.powf(*doublings);
            bands.push(json!({
                "picture": file("PSA"), "band": 0, "lane": lane, "top": 180.0, "bottom": 210.0,
                "peak": 195.0, "volume": volume, "raw": volume, "background": 0.0,
                "pixels": 3600, "saturated": 0, "faint": false
            }));
            totals.push(json!({"picture": file("StainFree"), "lane": lane, "volume": loaded}));
        }
        membranes.push(
            json!({"membrane": blot, "found_on": [file("StainFree")], "lanes": lanes,
                              "found": 3, "confirmed": true}),
        );
    }
    let blots = analysis["blots"].as_object_mut().unwrap();
    blots.remove("normalise");
    let cut = |ending: &str| format!("results/figures/blot/blot-figure.{ending}");
    for (part, value) in [
        ("pictures", json!(pictures)),
        ("membranes", json!(membranes)),
        ("bands", json!(bands)),
        ("totals", json!(totals)),
        (
            "figure",
            json!({"membrane": 1, "png": cut("png"), "pdf": cut("pdf"), "tiff": cut("tif"),
                   "strips": [], "uncropped": "results/figures/blot/uncropped.pdf",
                   "originals": "results/figures/blot/originals.tsv"}),
        ),
    ] {
        blots.insert(part.into(), value);
    }
    for step in analysis["steps"].as_array_mut().unwrap() {
        if step["id"] == "normalise" {
            *step = json!({"id": "normalise", "status": "not-run"});
        }
    }
    write_record(Path::new(&project), &analysis);
    let read = record(&project).blots.unwrap();
    let _: GuidedBlots = recovery::call(
        socket,
        Call::SaveBlotNormalise {
            project: project.clone(),
            revision: read.revision,
            divide: None,
            show: None,
            reference: None,
            confirm,
        },
    );
    project
}

/// Field `n` (from 0) of the images, two for each sample.
fn field(folder: &Path, n: usize) -> (ImageField, Value) {
    let sample = SAMPLES[n / 2];
    let file = format!("data/{sample}_field{:02}.tif", n % 2 + 1);
    let bytes = format!("a stand-in for {file}");
    // Linked from the microscope's folder, as the Guide keeps its images.
    let original = folder.parent().unwrap().join(file.replace('/', " of "));
    std::fs::write(&original, &bytes).unwrap();
    std::os::unix::fs::symlink(&original, folder.join(&file)).unwrap();
    let at = original.metadata().unwrap();
    // Compared only when the file's size or time changed.
    let sha256 = "0".repeat(64);
    let channel = |name: &str, emission: f64| {
        json!({"name": name, "dye": null, "excitation_nm": emission - 60.0,
               "emission_nm": emission, "colour": null, "bit_depth": 12, "stored_bits": 16,
               "settings": {"gain": "640 V"}})
    };
    let plane = |channel: u32| {
        json!({"file": file, "series": 0, "channel": channel, "reader_version": "stand-in",
               "sha256": sha256, "modified": [at.mtime(), at.mtime_nsec()]})
    };
    let field = json!({
        "id": format!("f{}", n + 1), "name": format!("{sample}_field{:02}", n % 2 + 1),
        "sample": sample, "role": "sample", "format": "tif", "bytes": bytes.len(),
        "width": 1024, "height": 1024, "slices": 1, "time_points": 1,
        "pixel_x_um": 0.31, "pixel_y_um": 0.31, "z_step_um": null,
        "stage_x_um": null, "stage_y_um": null,
        "channels": [channel("DAPI", 461.0), channel("AF488", 520.0)],
        "planes": [plane(0), plane(1)], "serial_settings": {}, "display_only": false,
        "thumbnail": false, "warnings": [], "exclusion": null, "sharpest": 0,
        "sum_first": 0, "sum_count": 1,
        "ranges": [{"low": 0.0, "high": 4095.0}, {"low": 0.0, "high": 4095.0}]
    });
    let input = json!({"role": "microscope-image", "file": file, "sha256": sha256,
                       "source": original, "bytes": bytes.len()});
    (serde_json::from_value(field).unwrap(), input)
}

/// `areas`: the stained area of PSMA was measured and its line saved.
/// Otherwise its positive cells are counted, and none were found yet.
fn images(socket: &Path, lab: &Path, areas: bool) -> String {
    let folder = lab.join("LNCaP PSMA images");
    for inside in ["data", "results/images", "results/tables/image-areas-1"] {
        std::fs::create_dir_all(folder.join(inside)).unwrap();
    }
    let (fields, inputs): (Vec<_>, Vec<_>) =
        (0..2 * SAMPLES.len()).map(|n| field(&folder, n)).unzip();
    let kept = SAMPLES.iter().enumerate().map(|(i, sample)| {
        (
            *sample,
            sample.split('_').next().unwrap(),
            i as u32 % 3 + 1,
            2,
        )
    });
    for table in [sandhill_proto::IMAGE_FIELDS, sandhill_proto::IMAGE_SAMPLES] {
        std::fs::write(folder.join(table), "sample\n").unwrap();
    }
    let channels = if areas {
        json!({"positive_cells": [], "area_markers": [{"channel": 1}]})
    } else {
        json!({"positive_cells": [{"channel": 1, "compartment": "whole_cell"}], "area_markers": []})
    };
    let mut steps = vec![
        json!({"id": "images", "status": "done"}),
        json!({"id": "channels", "status": "done", "facts": channels}),
        json!({"id": "samples", "status": "done"}),
    ];
    if areas {
        let table = "results/tables/image-areas-1/comparison_fields.csv";
        let mut rows = String::from(
            "field,sample,region,region_name,measure,value,numerator,denominator,cells\n",
        );
        for (n, field) in fields.iter().enumerate() {
            let least = if n < 6 { 0.10 } else { 0.34 };
            let share = least + 0.01 * (n * 5 % 7) as f64;
            let area = 1024.0 * 1024.0 * 0.31 * 0.31;
            rows.push_str(&format!(
                "{},{},,,area_fraction_1,{share},{},{area},0\n",
                field.id,
                field.sample,
                share * area
            ));
        }
        std::fs::write(folder.join(table), rows).unwrap();
        steps.push(json!({"id": "image-quality", "status": "done"}));
        steps.push(json!({
            "id": "positive-areas", "status": "done", "outputs": [table],
            "facts": {
                "thresholds": [{"channel": 1, "value": 200.0, "method": "manual", "marker": "PSMA"}],
                "measures": [{"id": "area_fraction_1", "label": "PSMA-positive area share",
                              "selected": true, "pooling": "ratio", "vessel_column": null,
                              "channel": 1}],
                "histograms": [], "comparison_fields_table": table
            }
        }));
    } else {
        // The finder the analyst tried: the one that needs no add-on.
        steps.push(
            json!({"id": "find-cells", "status": "not-run", "facts": {"trial": {
                "settings": {"finder": "classical", "preparation": "culture"},
                "device": "cpu", "model": null, "version": "", "runtime_version": "", "fields": []
            }}}),
        );
    }
    let marker =
        |name: &str, use_as: &str| json!({"marker": name, "use_as": use_as, "colour": null});
    let analysis = json!({
        "version": 1, "kind": "immunofluorescence", "language": "r", "name": "LNCaP PSMA images",
        "inputs": inputs,
        "imaging": {
            "revision": 3, "sources": [], "fields": fields, "aside": [],
            "channel_map": [marker("DAPI", "nuclei"), marker("PSMA", "marker")],
            "samples": sample_rows(kept),
            "settings": sandhill_proto::ImageSettings::default(), "ranges": [],
            "table": null, "quality": null
        },
        "steps": steps
    });
    let project = write_record(&folder, &analysis);
    trust(socket, &project);
    project
}
