//! Lanes and groups named again after Your samples was saved: a tick, a
//! group and the control stay with their own lanes, and Your samples is
//! never settled again without a word (Juanjose, 2026-12-26).

use std::path::PathBuf;

use sandhill_proto::*;
use serde_json::json;

use super::normalise::save_normalise;
use super::record::{read_analysis, save_lanes, save_samples};
use crate::quick::guided;

const SAMPLES: [&str; 6] = ["Veh_1", "R1881_1", "Enza_1", "Veh_2", "R1881_2", "Enza_2"];

/// Two membranes of three lanes, PSA and a stain-free total on each.
pub(super) struct Bench {
    _dir: tempfile::TempDir,
    pub(super) project: PathBuf,
}

impl Bench {
    pub(super) fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("blots");
        let (mut pictures, mut membranes) = (Vec::new(), Vec::new());
        let (mut bands, mut totals) = (Vec::new(), Vec::new());
        for (i, samples) in SAMPLES.chunks(3).enumerate() {
            let membrane = i + 1;
            let file = |shows: &str| format!("data/blot{membrane}_{shows}.tif");
            for (shows, role) in [("PSA", "interest"), ("StainFree", "loading-total")] {
                pictures.push(json!({
                    "id": file(shows), "file": file(shows), "sha256": "0".repeat(64),
                    "width": 600, "height": 400, "stored_bits": 16, "colour": "grey",
                    "compression": "none", "brightest": 41260.0, "saturated": 0, "role": role,
                    "membrane": membrane, "protein": (role == "interest").then_some("PSA")
                }));
            }
            let mut lanes = Vec::new();
            for (lane, sample) in samples.iter().enumerate() {
                let left = 60.0 + 160.0 * lane as f64;
                lanes.push(json!({
                    "left": left, "right": left + 120.0, "holds": "sample", "sample": sample
                }));
                let volume = 1e6 * (1 + lane + 3 * i) as f64;
                bands.push(json!({
                    "picture": file("PSA"), "band": 0, "lane": lane, "top": 180.0,
                    "bottom": 210.0, "peak": 195.0, "volume": volume, "raw": volume,
                    "background": 0.0, "pixels": 3600, "saturated": 0, "faint": false
                }));
                totals.push(json!({"picture": file("StainFree"), "lane": lane, "volume": 1e6}));
            }
            membranes.push(json!({
                "membrane": membrane, "found_on": [file("StainFree")], "lanes": lanes,
                "found": 3, "confirmed": i == 0
            }));
        }
        let record = json!({
            "version": 1, "kind": "western-blot", "language": "r", "name": "PSA blots",
            "inputs": [],
            "blots": {
                "revision": 1, "sources": [], "pictures": pictures, "membranes": membranes,
                "bands": bands, "totals": totals
            },
            "steps": [{"id": "blots", "status": "done"}]
        });
        let mut analysis: GuidedAnalysis = serde_json::from_value(record).unwrap();
        analysis.add_missing_steps();
        let file = project.join(GUIDED_RECORD);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, serde_json::to_vec(&analysis).unwrap()).unwrap();
        let bench = Self { _dir: dir, project };
        // "Confirm the Lanes and Samples" fills Your samples in the first time.
        bench.lanes(2, true, |_| {});
        assert_eq!(bench.status(GuidedStepId::Samples), GuidedStatus::Done);
        bench
    }

    pub(super) fn analysis(&self) -> GuidedAnalysis {
        read_analysis(&self.project).unwrap()
    }

    pub(super) fn blots(&self) -> GuidedBlots {
        *self.analysis().blots.unwrap()
    }

    /// The record changed by itself, as another step or Sandhill left it.
    pub(super) fn change(&self, change: impl FnOnce(&mut GuidedAnalysis)) {
        let mut analysis = self.analysis();
        change(&mut analysis);
        let _guard = guided::record_lock(&self.project).unwrap();
        guided::save_record(&self.project, &analysis).unwrap();
    }

    fn status(&self, id: GuidedStepId) -> GuidedStatus {
        let steps = self.analysis().steps;
        steps.iter().find(|s| s.id == id).unwrap().status
    }

    fn lanes(&self, membrane: u32, confirm: bool, change: impl Fn(&mut Vec<BlotLane>)) {
        let blots = self.blots();
        let on = blots.membranes.iter().find(|m| m.membrane == membrane);
        let mut lanes = on.unwrap().lanes.clone();
        change(&mut lanes);
        let revision = blots.revision;
        save_lanes(
            &self.project,
            revision,
            membrane,
            lanes,
            Vec::new(),
            confirm,
        )
        .unwrap();
    }

    pub(super) fn samples(&self, answer: impl Fn(&mut ImageSample)) {
        let blots = self.blots();
        let mut samples = blots.samples;
        samples.rows.iter_mut().for_each(answer);
        save_samples(&self.project, blots.revision, samples).unwrap();
    }

    /// Normalise worked out, with this control when one is chosen.
    fn normalise(&self, control: Option<&str>) -> BlotNormalise {
        // The bands stand as measured.
        let mut analysis = self.analysis();
        for step in &mut analysis.steps {
            if step.id == GuidedStepId::Bands {
                step.status = GuidedStatus::Done;
            }
        }
        let file = self.project.join(GUIDED_RECORD);
        std::fs::write(file, serde_json::to_vec(&analysis).unwrap()).unwrap();
        let revision = self.blots().revision;
        let control = control.map(Into::into);
        let blots = save_normalise(&self.project, revision, None, None, control, false);
        blots.unwrap().normalise.unwrap()
    }

    /// Every sample with its group, those left out in brackets.
    fn rows(&self) -> Vec<String> {
        let rows = self.blots().samples.rows.into_iter().map(|r| {
            let said = format!("{} {}", r.sample, r.factors["group"]);
            if r.keep { said } else { format!("({said})") }
        });
        rows.collect()
    }

    fn said(&self) -> String {
        self.blots().samples.checks.join("\n")
    }
}

type Change<'a> = &'a dyn Fn(&mut Vec<BlotLane>);

fn named(lane: usize, name: &'static str) -> impl Fn(&mut Vec<BlotLane>) {
    move |lanes| lanes[lane].sample = name.into()
}

fn regrouped(from: &'static str, to: &'static str) -> impl Fn(&mut ImageSample) {
    move |row| {
        let group = row.factors.get_mut("group").unwrap();
        if group == from {
            *group = to.into();
        }
    }
}

#[test]
fn a_lane_left_out_stays_out_and_its_new_name_waits_for_the_person() {
    let bench = Bench::new();
    bench.samples(|row| row.keep &= row.sample != "Enza_2");
    let before = bench.rows();
    let methods = super::report::methods(&bench.analysis()).unwrap();
    let want = " Enza_2 (Enza) was left out of the comparison. One sample was ";
    assert!(methods.contains(want), "{methods}");
    // Confirmed again as it is, Your samples stands.
    bench.lanes(2, true, |_| {});
    assert_eq!(bench.status(GuidedStepId::Samples), GuidedStatus::Done);
    assert_eq!(bench.rows(), before);

    // A new name that tells no group or experiment leaves those known.
    bench.lanes(2, true, named(2, "Enza_2b"));
    let last = bench.blots().samples.rows.pop().unwrap();
    assert_eq!(last.factors["experiment"], "2");
    assert_eq!(bench.rows()[5], "(Enza_2b Enza)");

    bench.lanes(2, true, named(2, "Enza_3"));
    let now = [
        "Veh_1 Veh",
        "R1881_1 R1881",
        "Enza_1 Enza",
        "Veh_2 Veh",
        "R1881_2 R1881",
    ];
    assert_eq!(bench.rows()[..5], now);
    assert_eq!(bench.rows()[5], "(Enza_3 Enza)");
    assert!(bench.said().contains("Enza_3 (Enza_2)"), "{}", bench.said());
    assert_eq!(bench.status(GuidedStepId::Samples), GuidedStatus::OutOfDate);
    bench.samples(|_| {});
    assert_eq!(bench.status(GuidedStepId::Samples), GuidedStatus::Done);
    assert_eq!(
        (bench.rows()[5].as_str(), bench.said().as_str()),
        ("(Enza_3 Enza)", "")
    );
}

#[test]
fn a_lane_emptied_doubled_moved_or_not_used_for_a_moment_loses_nothing() {
    let bench = Bench::new();
    bench.samples(|row| {
        row.keep &= row.sample != "Enza_2";
        regrouped("Veh", "Vehicle")(row);
    });
    let before = bench.rows();
    let on_the_way: [Change; 4] = [
        &named(2, ""),
        &named(2, "Veh_2"),
        &|lanes| lanes[2].holds = BlotLaneHolds::NotUsed,
        &|lanes| {
            // A lane missed at the left, and an edge drawn into the next lane.
            lanes.insert(
                0,
                BlotLane {
                    left: 0.0,
                    right: 50.0,
                    sample: "New_1".into(),
                    ..BlotLane::default()
                },
            );
            lanes[3].left -= 50.0;
        },
    ];
    for change in on_the_way {
        let lanes = bench.blots().membranes[1].lanes.clone();
        bench.lanes(2, false, change);
        assert_ne!(bench.rows(), before);
        bench.lanes(2, false, |now| *now = lanes.clone());
        assert_eq!(bench.rows(), before);
    }
    // The lanes found again have no names, and are typed one after another.
    bench.lanes(2, false, |lanes| {
        lanes.iter_mut().for_each(|l| l.sample.clear())
    });
    for (lane, name) in SAMPLES[3..].iter().enumerate() {
        bench.lanes(2, false, named(lane, name));
    }
    assert_eq!(bench.rows(), before);
}

#[test]
fn normalises_control_follows_its_group_and_says_when_it_is_gone() {
    let bench = Bench::new();
    bench.samples(|_| {});
    assert_eq!(bench.normalise(None).reference.as_deref(), Some("Veh"));
    assert_eq!(
        bench.normalise(Some("Enza")).reference.as_deref(),
        Some("Enza")
    );
    let mut analysis = bench.analysis();
    let mut colours = QuickColours::sandhill();
    colours.groups = vec![("Enza".into(), "#222222".into())];
    analysis.figure_colours = Some(colours);
    let guard = guided::record_lock(&bench.project).unwrap();
    guided::save_record(&bench.project, &analysis).unwrap();
    drop(guard);
    let coloured = || bench.analysis().figure_colours.unwrap().groups[0].0.clone();
    // Typed anew in Your samples, for one sample first.
    bench.samples(|row| {
        if row.sample == "Enza_1" {
            row.factors.insert("group".into(), "Enzalutamide".into());
        }
    });
    bench.samples(regrouped("Enza", "Enzalutamide"));
    assert_eq!(
        bench.normalise(None).reference.as_deref(),
        Some("Enzalutamide")
    );
    assert_eq!(coloured(), "Enzalutamide", "the colour picked for it");
    bench.samples(regrouped("Enzalutamide", "Enza"));
    assert_eq!(bench.normalise(None).reference.as_deref(), Some("Enza"));
    // By the samples' own names, one membrane after the other.
    bench.lanes(1, true, named(2, "MDV3100_1"));
    bench.lanes(2, true, named(2, "MDV3100_2"));
    bench.samples(|_| {});
    let now = bench.normalise(None);
    assert_eq!(now.reference.as_deref(), Some("MDV3100"));
    assert_eq!(coloured(), "MDV3100");
    assert!(!now.checks.iter().any(|c| c.text.contains("control group")));

    // Its samples left out: no group of theirs is there.
    bench.samples(|row| row.keep &= !row.sample.starts_with("MDV3100"));
    let now = bench.normalise(None);
    assert_eq!(now.reference.as_deref(), Some("Veh"));
    let said = now.checks.iter().find(|c| c.text.contains("control group"));
    assert_eq!(
        said.unwrap().text,
        "MDV3100, the control group before, is not a group any more: the folds are of Veh."
    );
}
