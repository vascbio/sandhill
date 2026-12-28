//! Phase 2's pages without a window: each state of Find the cells, Check
//! the cells, Positive cells, Compare groups and the Report, drawn from a
//! record and the Guide's state.

use std::collections::BTreeMap;

use serde_json::json;

use sandhill_proto::{
    CellFinder, GuidedAnalysis, GuidedImaging, GuidedStatus, GuidedStepId, ImageModelReview,
    ImagingCellToolsReview, PlannedPackage,
};

use super::super::ImagesGuide;
use super::super::facts::{CellProgress, Failure, ProgressField};
use super::{analysis, draw, draw_on, draw_with, imaging, look_at_words, look_in};
use crate::quick::guided::whole_tables;

/// The first four steps done.
fn ready(a: &mut GuidedAnalysis) {
    for s in a.steps.iter_mut().take(4) {
        s.status = GuidedStatus::Done;
    }
}

pub(super) fn step(a: &mut GuidedAnalysis, id: GuidedStepId) -> &mut sandhill_proto::GuidedStep {
    a.steps.iter_mut().find(|s| s.id == id).unwrap()
}

/// InstanSeg's review, not yet added.
fn instanseg_review() -> ImagingCellToolsReview {
    let mut imaging = super::super::review::tests::review(true);
    for (name, version) in [
        ("pytorch", "2.14.1"),
        ("instanseg-torch", "0.1.2"),
        ("fastremap", "1.20.0"),
        ("scikit-image", "0.26.0"),
        ("shapely", "2.2.0"),
    ] {
        imaging.tools.plan.packages.push(PlannedPackage {
            name: name.into(),
            spec: format!("{name}={version}"),
            source: "conda-forge".into(),
            version: Some(version.into()),
        });
    }
    ImagingCellToolsReview {
        imaging,
        bundle_target: None,
        models: vec![ImageModelReview {
            name: "fluorescence_nuclei_and_cells".into(),
            version: "0.1.1".into(),
            licence: "Apache-2.0 (CPDMI training data: CC BY 4.0)".into(),
            url: "https://example.org/model.zip".into(),
            bytes: 19_173_946,
            sha256: "0".repeat(64),
            weights_sha256: "0".repeat(64),
        }],
    }
}

fn found_fields(cells: &[u32]) -> serde_json::Value {
    json!(
        cells
            .iter()
            .enumerate()
            .map(|(i, n)| json!({"field": format!("f{}", i + 1), "folder": format!("results/cells/field-{}", i + 1), "cells": n, "autofluorescence": 0, "diameter_um": 7.9}))
            .collect::<Vec<_>>()
    )
}

fn run(cells: &[u32]) -> serde_json::Value {
    json!({
        "settings": {"finder": "instanseg"},
        "device": "mps",
        "model": {"name": "fluorescence_nuclei_and_cells", "version": "0.1.1", "sha256": "0"},
        "version": "0.1.2",
        "runtime_version": "2.14.1",
        "fields": found_fields(cells),
    })
}

#[test]
fn find_the_cells_reviews_the_add_on_first() {
    let i = imaging();
    let mut a = analysis(&i, true);
    ready(&mut a);
    let texts = draw_with(i, a, GuidedStepId::FindCells, |g: &mut ImagesGuide| {
        g.cells.review = Some((CellFinder::InstanSeg, Ok(instanseg_review())));
    });
    for want in [
        "Find the cells",
        "What it adds",
        "instanseg-torch 0.1.2",
        "Graphics chip",
        "What this step makes",
        "Cells per field",
        "Change…",
        "Try on a Few Fields",
        "Add and Find the Cells",
        "Both add cell finding to sandhill-imaging first.",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
}

#[test]
fn a_trial_that_agrees_suggests_the_classical_way() {
    let i = imaging();
    let mut a = analysis(&i, true);
    ready(&mut a);
    step(&mut a, GuidedStepId::FindCells).facts = json!({
        "trial": run(&[120, 90, 140]),
        "classical_trial": {"settings": {"finder": "classical"}, "fields": found_fields(&[118, 88, 139])},
        "trial_agreement": {"matched": 340, "reference": 350, "share": 0.97, "suggest_classical": true},
        "can_try_other_fields": true,
    });
    let texts = draw(i, a, GuidedStepId::FindCells);
    for want in [
        "Tried on 3 fields from 2 samples",
        "With InstanSeg, and the classical way beside it.",
        "The classical way found 97% of the same nuclei as InstanSeg on these 3 fields (outlines overlapping by half or more). It is simpler to explain and needs no PyTorch.",
        "Use the Classical Way",
        "Keep InstanSeg",
        "Try Other Fields",
        "Show the Classical Way’s Outlines",
        "Tried on 3 fields: InstanSeg and the classical way.",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
}

#[test]
fn found_cells_show_their_numbers_and_a_low_field() {
    let i = imaging();
    let mut a = analysis(&i, true);
    ready(&mut a);
    step(&mut a, GuidedStepId::FindCells).facts = json!({
        "full": run(&[600, 620, 640, 30, 610, 600, 590, 605, 200]),
    });
    let texts = draw(i, a, GuidedStepId::FindCells);
    for want in [
        "cells",
        "a field (median)",
        "7.9 µm",
        "Cells per field",
        "The model matched its SHA-256; the device and every setting are in the record.",
        "Ready to check the cells",
        "Run Again",
        "Continue",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
    assert!(
        texts
            .iter()
            .any(|t| t.contains("under a tenth of its sample’s median")),
        "{texts:?}"
    );
}

/// Two fields' nucleus sizes with their own edges: 0 to 40 and 0 to 80
/// µm², 4 bins each.
fn found_cells() -> sandhill_proto::ImageFoundCells {
    serde_json::from_value(json!({
        "cells_table": "results/tables/image-cells-1/cells.csv",
        "min_nucleus_um2": 15.0,
        "nucleus_sizes": [
            {"field": "f1", "edges_um2": [0.0, 10.0, 20.0, 30.0, 40.0], "counts": [1, 2, 3, 4]},
            {"field": "f2", "edges_um2": [0.0, 20.0, 40.0, 60.0, 80.0], "counts": [5, 6, 7, 8]},
        ],
    }))
    .unwrap()
}

#[test]
fn found_cells_show_the_nucleus_sizes_and_the_cells_table() {
    use super::super::view::find::pooled_sizes;
    let i = imaging();
    let mut a = analysis(&i, true);
    ready(&mut a);
    step(&mut a, GuidedStepId::FindCells).facts = json!({
        "full": run(&[600, 620, 640, 610, 600, 590, 605, 600, 610]),
    });
    let found = found_cells();
    let (edges, counts) = pooled_sizes(&found.nucleus_sizes, 4);
    assert_eq!(edges, vec![0.0, 20.0, 40.0, 60.0, 80.0]);
    // f1's middles 5, 15 → bin 0; 25, 35 → bin 1; f2's go bin for bin.
    assert_eq!(counts, vec![1 + 2 + 5, 3 + 4 + 6, 7, 8]);
    assert_eq!(pooled_sizes(&[], 56), (Vec::new(), Vec::new()));
    let texts = draw_with(i, a, GuidedStepId::FindCells, |g: &mut ImagesGuide| {
        g.cells.found = Some(Ok(found_cells()));
    });
    for want in [
        "Nucleus sizes",
        "smallest kept 15 µm²",
        "Nucleus area (µm²)",
        "Cells",
        "Open Table",
        "The outlines, next, in Check the cells: patches from every sample, before anything is measured. In Nucleus sizes the dashed line is the smallest nucleus kept; real nuclei should sit to its right.",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
}

#[test]
fn run_again_with_fixes_asks_in_the_row() {
    let i = imaging();
    let mut a = analysis(&i, true);
    ready(&mut a);
    step(&mut a, GuidedStepId::FindCells).facts = json!({"full": run(&[600, 620, 640, 610])});
    step(&mut a, GuidedStepId::CheckCells).facts = json!({
        "corrections": {"f1": [{"kind": "remove", "cell": 4, "at_ms": 1}, {"kind": "remove", "cell": 9, "at_ms": 2}]},
    });
    let texts = draw_with(i, a, GuidedStepId::FindCells, |g: &mut ImagesGuide| {
        g.cells.find_again = true;
    });
    for want in [
        "Find the cells again? The 2 cell fixes are dropped.",
        "Cancel",
        "Find Again",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
}

/// A state set on the Guide, and the lines it shows.
type Case = (fn(&mut ImagesGuide), &'static [&'static str]);

fn failed(kind: &str) -> CellProgress {
    CellProgress {
        state: "failed".into(),
        device: "mps".into(),
        revision: 1,
        trial: false,
        elapsed_seconds: 200,
        fields: (1..=4)
            .map(|n| ProgressField {
                field: format!("f{n}"),
                sample: if n <= 2 { "P01_N" } else { "P01_T" }.into(),
                role: sandhill_proto::ImageRole::Sample,
                state: if n <= 2 { "done" } else { "waiting" }.into(),
                cells: (n <= 2).then_some(600),
            })
            .collect(),
        failure: Some(Failure {
            kind: kind.into(),
            message: "It stopped.".into(),
            devices: vec!["cpu".into(), "default".into()],
        }),
        warning: None,
    }
}

/// The add-on stopped on a server that couldn't reach GitHub.
fn no_network(g: &mut ImagesGuide) {
    g.cells.tools = Some(super::super::facts::ToolsProgress {
        layer: "instanseg".into(),
        state: "failed".into(),
        failure: Some(Failure {
            kind: "no_network".into(),
            message: "lab-server couldn’t reach GitHub to fetch InstanSeg’s model.".into(),
            devices: Vec::new(),
        }),
    });
    g.failed = Some((super::super::Work::Tools, String::new()));
}

#[test]
fn a_server_without_the_internet_gets_the_add_on_from_this_mac() {
    use super::super::bundle_send::BundleSend;
    let i = imaging();
    let mut a = analysis(&i, true);
    ready(&mut a);
    let texts = draw_on(
        i.clone(),
        a.clone(),
        GuidedStepId::FindCells,
        no_network,
        true,
    );
    for want in [
        "Adding cell finding stopped.",
        "Download it on This Mac and send it to lab-server; it is checked by its SHA-256 there.",
        "Download on This Mac and Send",
        "Try Again",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
    // On This Mac there is nothing to send.
    let texts = draw_on(
        i.clone(),
        a.clone(),
        GuidedStepId::FindCells,
        no_network,
        false,
    );
    assert!(
        !texts.iter().any(|t| t == "Download on This Mac and Send"),
        "{texts:?}"
    );
    let texts = draw_on(
        i.clone(),
        a.clone(),
        GuidedStepId::FindCells,
        |g| {
            no_network(g);
            g.cells.send = Some(BundleSend::Sending {
                received: 400_000_000,
                size: 1_000_000_000,
                stopping: false,
            });
        },
        true,
    );
    for want in ["Sending to lab-server · 400 MB of 1.0 GB", "Stop Sending"] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
    let texts = draw_on(
        i,
        a,
        GuidedStepId::FindCells,
        |g| {
            no_network(g);
            g.cells.send = Some(BundleSend::Stopped(
                "Sending stopped. Sending again picks up from the last part the server received.",
            ));
        },
        true,
    );
    for want in [
        "Sending stopped. Sending again picks up from the last part the server received.",
        "Send Again",
        "Try Again",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
}

#[test]
fn each_failure_has_its_way_forward() {
    let i = imaging();
    let mut a = analysis(&i, true);
    ready(&mut a);
    let cases: [Case; 4] = [
        (
            |g| g.cells.progress = Some(failed("graphics_chip")),
            &[
                "Finding cells stopped: 1 of 2 samples are done.",
                "Find All Again on the Processor",
                "Try the Graphics Chip Again",
                "Finding cells stopped on the graphics chip.",
            ],
        ),
        (
            |g| g.cells.progress = Some(failed("environment")),
            &[
                "Check and Repair",
                "sandhill-imaging doesn’t match the tested list.",
            ],
        ),
        (
            |g| g.cells.progress = Some(failed("interrupted")),
            &[
                "Finding cells stopped before the end: 1 of 2 samples were done.",
                "Find the Cells Again",
            ],
        ),
        (
            |g| {
                g.cells.progress = Some(failed("checksum"));
            },
            &[
                "Try Again",
                "The model download was damaged and thrown away.",
            ],
        ),
    ];
    for (edit, wants) in cases {
        let texts = draw_with(i.clone(), a.clone(), GuidedStepId::FindCells, edit);
        for want in wants {
            assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
        }
    }
}

#[test]
fn a_stop_after_the_last_sample_says_so() {
    let mut progress = failed("graphics_chip");
    for row in &mut progress.fields {
        row.state = "done".into();
    }
    let failure = progress.failure.clone().unwrap();
    assert_eq!(
        super::super::cells_words::failure_head(&failure, Some(&progress)),
        "Finding cells stopped after both samples were done."
    );
    progress.fields.truncate(2);
    assert_eq!(
        super::super::cells_words::failure_head(&failure, Some(&progress)),
        "Finding cells stopped after its sample was done."
    );
}

#[test]
fn change_offers_the_three_finders_and_the_sizes_in_microns() {
    let i = imaging();
    let mut a = analysis(&i, true);
    ready(&mut a);
    let texts = draw_with(i, a, GuidedStepId::FindCells, |g: &mut ImagesGuide| {
        g.cells.change = Some(super::super::cells::FindDraft::from(
            &Default::default(),
            nsh_core::prelude::signal,
        ));
    });
    for want in [
        "Find nuclei with",
        "InstanSeg",
        "Classical",
        "Cellpose, on request…",
        "Nucleus diameter",
        "Smallest nucleus",
        "Grow each nucleus by",
        "Use the Processor Only",
        "Apply",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
}

#[test]
fn channels_say_what_each_marker_is_measured_as() {
    let i = imaging();
    let texts = draw(i.clone(), analysis(&i, true), GuidedStepId::Channels);
    for want in ["Measure", "Finds the cells and the tissue"] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with("Whole cell: the nucleus grown by 5 µm.")),
        "{texts:?}"
    );
}

/// Cells found in every sample field, with fixes, a region and a pair
/// rising together.
pub(super) fn checked() -> GuidedAnalysis {
    let i = imaging();
    let mut a = analysis(&i, true);
    ready(&mut a);
    step(&mut a, GuidedStepId::FindCells).facts =
        json!({"full": run(&[600, 620, 640, 30, 610, 600, 590, 605, 200])});
    step(&mut a, GuidedStepId::CheckCells).facts = json!({
        "patches": [{"field": "f1", "x": 10, "y": 10, "width": 320, "height": 320},
                    {"field": "f3", "x": 10, "y": 10, "width": 320, "height": 320}],
        "manual_patches": [{"field": "f2", "x": 10, "y": 10, "width": 320, "height": 320},
                           {"field": "f5", "x": 10, "y": 10, "width": 320, "height": 320}],
        "corrections": {"f1": [{"kind": "remove", "cell": 4, "at_ms": 1}, {"kind": "merge", "cells": [5, 6], "at_ms": 2}]},
        "excluded_regions": {"f3": [{"outline": [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]], "at_ms": 3}]},
        "bleed_through": [{"channels": [0, 1], "markers": ["DAPI", "CD31"], "correlation": 0.87,
                           "by_sample": {"P01_N": 0.84, "P01_T": 0.91}, "fields": [], "note": ""}],
        "autofluorescence": {"exclude": true, "excluded_cells": 312, "candidates": 312},
    });
    a
}

#[test]
fn check_the_cells_lists_each_check_and_the_sheet() {
    let i = imaging();
    let texts = draw(i, checked(), GuidedStepId::CheckCells);
    for want in [
        "Check the cells",
        "Cells found",
        "Few cells in a field",
        "Bright in every channel",
        "Bleed-through",
        "DAPI and CD31 rise and fall together in every sample (0.84 to 0.91 across cells): DAPI’s light may reach the CD31 channel.",
        "Count a Few by Hand…",
        "1 cell removed, 1 merged; 1 region excluded in P01_T · field 1.",
        "Undo",
        "Show the List",
        "Check sheet",
        "New Patches",
        "2 warnings: look at each, then continue.",
        "Find Again…",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
}

#[test]
fn undo_in_the_list_says_which_later_fixes_go_too() {
    use super::super::cells::CheckDetail;
    use super::super::view::check::dependents;
    // Remove 4; split 7 into 7 and 9; remove 9 (needs the split); merge 5
    // and 6 (independent); remove 7 (needs the split too).
    let fixes: Vec<serde_json::Value> = serde_json::from_value(json!([
        {"kind": "remove", "cell": 4, "result_cells": []},
        {"kind": "split", "cell": 7, "result_cells": [7, 9]},
        {"kind": "remove", "cell": 9, "result_cells": []},
        {"kind": "merge", "cells": [5, 6], "result_cells": [5]},
        {"kind": "remove", "cell": 7, "result_cells": []},
    ]))
    .unwrap();
    assert_eq!(dependents(&fixes, 0), 0);
    assert_eq!(dependents(&fixes, 1), 2);
    assert_eq!(dependents(&fixes, 3), 0);
    assert_eq!(dependents(&fixes, 9), 0);
    let mut a = checked();
    let s = step(&mut a, GuidedStepId::CheckCells);
    s.facts["corrections"]["f1"] = json!(fixes);
    s.facts["undone_fixes"] = json!([{"field": "f1", "fix": {"kind": "draw"}, "at_ms": 9, "revision": 30, "reason": "depends_on_undone_fix"}]);
    let texts = draw_with(
        imaging(),
        a.clone(),
        GuidedStepId::CheckCells,
        |g: &mut ImagesGuide| {
            g.cells.check_detail = Some(CheckDetail::Fixes);
            g.cells.undo_asked = Some(("f1".into(), 1));
        },
    );
    for want in [
        "Undo P01_N · field 1 · cell 7 split in two?",
        "Also undoes the 2 later fixes in this field that use its cells; the field is measured again.",
        "Cancel",
        "Undo…",
        "Undone",
        "P01_N · field 1 · a missed cell drawn, with the fix whose cells it used",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
    let texts = draw_with(
        imaging(),
        a,
        GuidedStepId::CheckCells,
        |g: &mut ImagesGuide| {
            g.cells.check_detail = Some(CheckDetail::Fixes);
            g.cells.undo_asked = Some(("f1".into(), 0));
        },
    );
    assert!(
        texts
            .iter()
            .any(|t| t == "The field is measured again; no later fix uses its cells."),
        "{texts:?}"
    );
}

#[test]
fn a_field_whose_last_fix_was_undone_still_reads() {
    // The daemon leaves the field's fixes as null once its last fix is
    // undone; the step's patches and undone fixes must still read.
    let mut a = checked();
    let s = step(&mut a, GuidedStepId::CheckCells);
    s.facts["corrections"] = json!({"f1": null});
    s.facts["excluded_regions"] = json!({"f1": null});
    s.facts["undone_fixes"] = json!([{"field": "f1", "fix": {"kind": "remove", "cell": 4}, "at_ms": 9, "revision": 30, "reason": "selected"}]);
    let check = super::super::facts::check(&a);
    assert_eq!(check.fixes(), 0);
    assert!(!check.patches.is_empty());
    assert_eq!(check.undone_fixes.len(), 1);
    let texts = draw_with(
        imaging(),
        a,
        GuidedStepId::CheckCells,
        |g: &mut ImagesGuide| {
            g.cells.check_detail = Some(super::super::cells::CheckDetail::Fixes);
        },
    );
    for want in [
        "None now; 1 fix undone. Open a field in the image view to remove, merge, split or draw cells, or exclude a region.",
        "Hide the List",
        "Undone",
        "Check sheet",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
}

#[test]
fn counting_by_hand_hides_the_outlines_and_counts_the_clicks() {
    let i = imaging();
    let texts = draw_with(
        i,
        checked(),
        GuidedStepId::CheckCells,
        |g: &mut ImagesGuide| {
            g.cells.hand = Some(super::super::cells::HandCount {
                patch: 1,
                marks: vec![vec![[20.0, 20.0]; 52], vec![[40.0, 40.0]; 3]],
            });
        },
    );
    for want in [
        "Count a Few by Hand · patch 2 of 2",
        "3 nuclei marked on this patch",
        "Patch 1: 52 marked.",
        "Finish",
        "Stop Counting",
        "Counting by hand: patch 2 of 2",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
}

fn histogram(peak: usize) -> super::super::facts::Histogram {
    let edges: Vec<f64> = (0..=20).map(|i| 2.0 + i as f64 * 0.4).collect();
    let counts: Vec<u64> = (0..20)
        .map(|i| {
            if i == peak {
                400
            } else if i == 15 {
                60
            } else {
                10
            }
        })
        .collect();
    super::super::facts::Histogram {
        cells: counts.iter().sum(),
        positive: 70,
        edges,
        counts,
    }
}

pub(super) fn marker_line(
    channel: u32,
    label: &str,
    method: &str,
    weak: bool,
) -> super::super::facts::MarkerLine {
    serde_json::from_value(json!({
        "channel": channel,
        "label": label,
        "suggestion": 412.0,
        "method": method,
        "weak": weak,
        "control_cells": 1212,
        "control_histogram": histogram_json(5),
        "histogram": histogram_json(6),
        "examples": [
            {"field": "f1", "sample": "Sample A", "cell": 3, "x": 100.0, "y": 120.0, "above": false, "value": 390.0},
            {"field": "f3", "sample": "Sample C", "cell": 8, "x": 200.0, "y": 80.0, "above": true, "value": 455.0},
        ],
    }))
    .unwrap()
}

fn histogram_json(peak: usize) -> serde_json::Value {
    let h = histogram(peak);
    json!({"edges": h.edges, "counts": h.counts, "positive": h.positive, "cells": h.cells})
}

/// Cells checked, so Positive cells opens.
pub(super) fn lines_ready() -> GuidedAnalysis {
    let mut a = checked();
    step(&mut a, GuidedStepId::CheckCells).status = GuidedStatus::Done;
    a
}

#[test]
fn a_line_is_set_from_the_control_and_a_weak_one_by_eye() {
    let page = |edit: fn(&mut ImagesGuide), wants: &[&str]| {
        let step = GuidedStepId::PositiveCells;
        let texts = draw_with(imaging(), lines_ready(), step, edit);
        for want in wants {
            assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
        }
        texts
    };
    let texts = page(
        two_lines,
        &[
            "Positive cells",
            "CD31",
            "αSMA",
            "Set from",
            "The control",
            "All cells",
            "By eye",
            "Group names hidden",
            "Just below the line",
            "Just above the line",
            "Sample A",
            "Next Marker",
            "Save the Lines",
            "CD31: 412, from the control. αSMA is next.",
        ],
    );
    let below = "Line 412 · 99% of the control’s 1,212 cells are below it";
    assert!(texts.iter().any(|t| t.starts_with(below)), "{texts:?}");
    page(
        |g| {
            two_lines(g);
            g.cells.shown = 1;
        },
        &[
            "No clear dim and bright groups: 412 is a weak suggestion. Set the line by eye, with the examples.",
            "Set αSMA’s line: drag it on the histogram or type a value.",
        ],
    );
}

/// CD31 from the control, then a weak αSMA from all cells.
fn two_lines(g: &mut ImagesGuide) {
    g.cells.lines = Some(Ok(vec![
        marker_line(1, "CD31", "control", false),
        marker_line(2, "αSMA", "otsu", true),
    ]));
}

/// Positive cells' marker pills, Set from, the group names switch and
/// every footer: what each says, and which buttons are there, take a
/// click and are picked (before the image steps share their controls,
/// `docs/design/less-code-plan.md`, phase 3).
#[test]
fn positive_cells_controls_and_footers_as_drawn() {
    use super::super::cells::LineDraft;
    use sandhill_proto::CellThresholdMethod;
    let ids = [
        "positive-marker-0",
        "positive-marker-1",
        "positive-from-control",
        "positive-from-all",
        "positive-by-eye",
        "positive-hide-groups",
        "positive-change",
        "positive-cancel",
        "positive-next",
        "positive-save",
        "guided-continue",
    ];
    let done = || {
        let mut a = lines_ready();
        let s = step(&mut a, GuidedStepId::PositiveCells);
        s.status = GuidedStatus::Done;
        s.facts = json!({"thresholds": [
            {"channel": 1, "value": 412.0, "method": "control", "marker": "CD31"},
            {"channel": 2, "value": 268.0, "method": "manual", "marker": "αSMA"},
        ]});
        a
    };
    /// A case: its name, the record, the Guide's state, what the footer
    /// says, and what each id is.
    type Case = (
        &'static str,
        GuidedAnalysis,
        fn(&mut ImagesGuide),
        &'static str,
        [&'static str; 11],
    );
    let cases: Vec<Case> = vec![
        (
            "cells not checked",
            checked(),
            two_lines,
            "Check the cells first.",
            [
                "positive-marker-0: absent",
                "positive-marker-1: absent",
                "positive-from-control: absent",
                "positive-from-all: absent",
                "positive-by-eye: absent",
                "positive-hide-groups: absent",
                "positive-change: absent",
                "positive-cancel: absent",
                "positive-next: absent",
                "positive-save: absent",
                "guided-continue: off picked",
            ],
        ),
        (
            "lines being read",
            lines_ready(),
            |_| {},
            "Reading each marker’s cells",
            [
                "positive-marker-0: absent",
                "positive-marker-1: absent",
                "positive-from-control: absent",
                "positive-from-all: absent",
                "positive-by-eye: absent",
                "positive-hide-groups: absent",
                "positive-change: absent",
                "positive-cancel: absent",
                "positive-next: absent",
                "positive-save: off picked",
                "guided-continue: absent",
            ],
        ),
        (
            "no marker",
            lines_ready(),
            |g| g.cells.lines = Some(Ok(Vec::new())),
            "No marker is measured.",
            [
                "positive-marker-0: absent",
                "positive-marker-1: absent",
                "positive-from-control: absent",
                "positive-from-all: absent",
                "positive-by-eye: absent",
                "positive-hide-groups: absent",
                "positive-change: absent",
                "positive-cancel: absent",
                "positive-next: absent",
                "positive-save: absent",
                "guided-continue: on picked",
            ],
        ),
        (
            "the first line, from the control",
            lines_ready(),
            two_lines,
            "CD31: 412, from the control. αSMA is next.",
            [
                "positive-marker-0: on picked",
                "positive-marker-1: on",
                "positive-from-control: on picked",
                "positive-from-all: on",
                "positive-by-eye: on",
                "positive-hide-groups: on picked",
                "positive-change: absent",
                "positive-cancel: absent",
                "positive-next: on picked",
                "positive-save: off picked",
                "guided-continue: absent",
            ],
        ),
        (
            "the weak line, to set by eye",
            lines_ready(),
            |g| {
                two_lines(g);
                g.cells.shown = 1;
                g.cells.groups_hidden = true;
            },
            "Set αSMA’s line: drag it on the histogram or type a value.",
            [
                "positive-marker-0: on",
                "positive-marker-1: on picked",
                "positive-from-control: on",
                "positive-from-all: on picked",
                "positive-by-eye: on",
                "positive-hide-groups: on picked",
                "positive-change: absent",
                "positive-cancel: absent",
                "positive-next: absent",
                "positive-save: off picked",
                "guided-continue: absent",
            ],
        ),
        (
            "set by eye",
            lines_ready(),
            |g| {
                two_lines(g);
                g.cells.shown = 1;
                g.cells.drafts.insert(
                    2,
                    LineDraft {
                        value: 268.0,
                        method: CellThresholdMethod::Manual,
                    },
                );
            },
            "αSMA: 268, set by eye.",
            [
                "positive-marker-0: on",
                "positive-marker-1: on picked",
                "positive-from-control: on",
                "positive-from-all: on",
                "positive-by-eye: on picked",
                "positive-hide-groups: on picked",
                "positive-change: absent",
                "positive-cancel: absent",
                "positive-next: absent",
                "positive-save: on picked",
                "guided-continue: absent",
            ],
        ),
        (
            "lines saved",
            done(),
            two_lines,
            "Both lines saved",
            [
                "positive-marker-0: absent",
                "positive-marker-1: absent",
                "positive-from-control: absent",
                "positive-from-all: absent",
                "positive-by-eye: absent",
                "positive-hide-groups: absent",
                "positive-change: on picked",
                "positive-cancel: absent",
                "positive-next: absent",
                "positive-save: absent",
                "guided-continue: on picked",
            ],
        ),
        (
            "saved lines changed",
            done(),
            |g| {
                two_lines(g);
                g.cells.editing_lines = true;
            },
            "CD31: 412, from the control. αSMA is next.",
            [
                "positive-marker-0: on picked",
                "positive-marker-1: on",
                "positive-from-control: on picked",
                "positive-from-all: on",
                "positive-by-eye: on",
                "positive-hide-groups: on picked",
                "positive-change: absent",
                "positive-cancel: on picked",
                "positive-next: on picked",
                "positive-save: off picked",
                "guided-continue: absent",
            ],
        ),
    ];
    for (case, a, edit, said, want) in cases {
        let (texts, states) = super::line_page(a, GuidedStepId::PositiveCells, edit, &ids);
        assert!(texts.iter().any(|t| t == said), "{case}: {said}: {texts:?}");
        assert_eq!(states, want, "{case}");
    }
    // The controls' words, and the note beside the switch.
    let (texts, _) = super::line_page(lines_ready(), GuidedStepId::PositiveCells, two_lines, &[]);
    for want in [
        "Marker",
        "Set from",
        "The control",
        "All cells",
        "By eye",
        "Group names hidden",
        "Samples show as letters while a line is set, so it can’t lean towards the expected answer.",
        "Next Marker",
        "Save the Lines",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
}

#[test]
fn saved_lines_show_the_shares_and_the_double_positive() {
    let i = imaging();
    let mut a = lines_ready();
    let s = step(&mut a, GuidedStepId::PositiveCells);
    s.status = GuidedStatus::Done;
    s.facts = json!({
        "thresholds": [
            {"channel": 1, "value": 412.0, "method": "control", "marker": "CD31", "control_cells": 1212, "groups_hidden": true},
            {"channel": 2, "value": 268.0, "method": "manual", "marker": "αSMA", "groups_hidden": true},
        ],
        "groups_hidden": true,
        "double_positive": {"channels": [1, 2], "denominator": "first"},
        "quadrants": [800, 100, 50, 18],
        "double_shares": {"all": 0.018, "first": 0.15, "second": 0.26},
        "fields_table": "results/tables/image-cells-1/fields.csv",
        "scatter": [[5.0, 4.0], [6.5, 6.1]],
        "sample_shares": [
            {"sample": "P01_N", "measure": "positive_1", "numerator": 309, "denominator": 3912, "share": 0.079},
            {"sample": "P01_N", "measure": "positive_2", "numerator": 227, "denominator": 3912, "share": 0.058},
            {"sample": "P01_N", "measure": "double_positive", "numerator": 28, "denominator": 309, "share": 0.0906},
            {"sample": "P01_T", "measure": "positive_1", "numerator": 0, "denominator": 0, "share": null},
        ],
    });
    let texts = draw_with(i, a, GuidedStepId::PositiveCells, |g: &mut ImagesGuide| {
        g.cells.lines = Some(Ok(vec![
            marker_line(1, "CD31", "control", false),
            marker_line(2, "αSMA", "otsu", false),
        ]));
    });
    for want in [
        "CD31+ cells",
        "αSMA+ cells",
        "both",
        "Share out of",
        "15.0% of CD31+ cells are αSMA+.",
        "That is 1.8% of all cells.",
        "CD31 against αSMA",
        // Each sample's shares, the double-positive out of CD31+ cells.
        "Each sample",
        "Sample",
        "Cells",
        "CD31+",
        "αSMA+ of CD31+",
        "P01_N",
        "3,912",
        "7.9%",
        "9.1%",
        "P01_T",
        "—",
        "Positive cells by field",
        "Both lines saved",
        "Change…",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
}

/// Lines saved, so Compare groups opens.
pub(super) fn compared_ready() -> GuidedAnalysis {
    let mut a = lines_ready();
    let s = step(&mut a, GuidedStepId::PositiveCells);
    s.status = GuidedStatus::Done;
    s.facts = json!({"thresholds": [{"channel": 1, "value": 412.0, "method": "control", "marker": "CD31"}]});
    a
}

pub(super) fn plan() -> super::super::facts::ComparisonPlan {
    serde_json::from_value(json!({
        "measures": [
            {"id": "positive_1", "label": "CD31+ cells, share of cells", "selected": true, "requires_confirmation": false},
            {"id": "brightness_1", "label": "CD31 brightness of CD31+ cells", "selected": false, "requires_confirmation": true,
             "reason": "CD31’s detector gain followed the groups (640 V in N, 700 V in T), so its brightness can’t be compared."},
        ],
        "r_packages": ["ggplot2", "PubOmixR"],
        "mixed_model_packages": ["nlme"],
    }))
    .unwrap()
}

#[test]
fn compare_groups_unticks_brightness_and_asks_to_test_anyway() {
    let i = imaging();
    let texts = draw_with(
        i.clone(),
        compared_ready(),
        GuidedStepId::CompareGroups,
        |g: &mut ImagesGuide| {
            g.cells.plan = Some(Ok(plan()));
            g.cells.measures = Some(vec!["positive_1".into()]);
        },
    );
    for want in [
        "Compare groups",
        "Measures",
        "CD31+ cells, share of cells",
        "CD31 brightness of CD31+ cells",
        "Test Anyway…",
        "Runs in this analysis’s R with ggplot2 and PubOmixR.",
        "What this step makes",
        "Compares 1 measure in 0 samples.",
        "Compare Groups",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
    let texts = draw_with(
        i,
        compared_ready(),
        GuidedStepId::CompareGroups,
        |g: &mut ImagesGuide| {
            g.cells.plan = Some(Ok(plan()));
            g.cells.anyway_asked = Some("brightness_1".into());
        },
    );
    for want in [
        "Test CD31 brightness of CD31+ cells anyway?",
        "Test Anyway",
        "Cancel",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
}

/// Change… open, as `p2-image-choose` draws it: its draft, the fields and
/// cells a sample needs.
pub(super) fn open_change(g: &mut ImagesGuide, adjustment: sandhill_proto::ImageMeasureAdjustment) {
    g.cells.compare_change = true;
    g.cells.draft = Some(super::super::cells::ImageDraft {
        adjustment,
        ..Default::default()
    });
    g.cells.floors = Some((
        nsh_core::prelude::signal("2".to_string()),
        nsh_core::prelude::signal("100".to_string()),
    ));
}

#[test]
fn change_sets_the_adjustment_and_says_so() {
    let texts = draw_with(
        imaging(),
        compared_ready(),
        GuidedStepId::CompareGroups,
        |g: &mut ImagesGuide| {
            g.cells.plan = Some(Ok(plan()));
            g.cells.measures = Some(vec!["positive_1".into()]);
            open_change(g, sandhill_proto::ImageMeasureAdjustment::None);
        },
    );
    for want in [
        "Compare groups: the test",
        "For images",
        "Fields",
        "Cells",
        "Measures",
        "Holm’s adjustment",
        "No adjustment",
        "across the 1 measure",
        "Pooled",
        "Nothing changes until you choose.",
        "Cancel",
        "Use This Test",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
    // Closed, the page says what Change… holds.
    let texts = draw_with(
        imaging(),
        compared_ready(),
        GuidedStepId::CompareGroups,
        |g: &mut ImagesGuide| {
            g.cells.plan = Some(Ok(plan()));
            g.cells.measures = Some(vec!["positive_1".into()]);
            g.cells.adjustment = sandhill_proto::ImageMeasureAdjustment::None;
        },
    );
    assert!(
        texts.iter().any(|t| t
            == "No adjustment across the 1 measure ticked. Every measure is also in the tables, ticked or not. The rank tests and every field with the sample as a group are in Change…."),
        "{texts:?}"
    );
    // The plan's defaults read from the daemon's answer.
    let read: super::super::facts::ComparisonPlan = serde_json::from_value(
        json!({"defaults": {"adjustment": "none", "min_fields": 3, "min_cells": 50}}),
    )
    .unwrap();
    assert_eq!(
        read.defaults.adjustment,
        sandhill_proto::ImageMeasureAdjustment::None
    );
    assert_eq!((read.defaults.min_fields, read.defaults.min_cells), (3, 50));
    assert_eq!(plan().defaults.min_cells, 100);
}

fn three_groups() -> GuidedImaging {
    let mut i = imaging();
    i.samples = sandhill_proto::ImageSamples {
        unit: Some(sandhill_proto::ImageSampleUnit::Person),
        group_factor: Some("treatment".into()),
        batch_factor: None,
        rows: [
            ("P01", "Vehicle"),
            ("P02", "R1881"),
            ("P03", "Enzalutamide"),
            ("P04", "Vehicle"),
        ]
        .iter()
        .map(|(s, g)| sandhill_proto::ImageSample {
            sample: s.to_string(),
            fields: 2,
            usable_fields: 2,
            keep: true,
            factors: std::collections::BTreeMap::from([("treatment".to_string(), g.to_string())]),
        })
        .collect(),
        checks: Vec::new(),
        table: None,
    };
    i
}

/// Three groups on the engine (phase 2, question 1078): Dunnett's against
/// the first group in the samples' order, or every pair as Tukey's; the
/// rank test is Kruskal–Wallis then Dunn's; the mixed model is nlme's.
#[test]
fn three_groups_say_dunnett_and_offer_kruskal_and_every_pair() {
    let i = three_groups();
    let texts = draw_with(
        i.clone(),
        compared_ready(),
        GuidedStepId::CompareGroups,
        |g: &mut ImagesGuide| {
            g.cells.plan = Some(Ok(plan()));
            g.cells.measures = Some(vec!["positive_1".into()]);
        },
    );
    assert!(
        texts.iter().any(|t| t
            == "Compares 3 groups (Vehicle, R1881, Enzalutamide) in 4 samples. A one-way ANOVA runs, then Dunnett’s test of each group against Vehicle, the first in Your samples."),
        "{texts:?}"
    );
    // Change… as drawn (`p2-image-choose`): Explore's tests, every field
    // with nlme, and the ones that do not fit.
    let change = |g: &mut ImagesGuide| {
        g.cells.plan = Some(Ok(plan()));
        g.cells.measures = Some(vec!["positive_1".into()]);
        open_change(g, sandhill_proto::ImageMeasureAdjustment::Holm);
    };
    let texts = draw_with(
        i.clone(),
        compared_ready(),
        GuidedStepId::CompareGroups,
        change,
    );
    // The suggested name and tag share a row. The other names each
    // share theirs with a radio button, including the disabled tests.
    let tag = texts.iter().position(|t| t == "Suggested").unwrap();
    let offers = crate::quick::measure::words::choices(
        3,
        sandhill_proto::OneRowIs::Sample,
        sandhill_proto::CompareWith::Control,
        0,
        sandhill_proto::CompareAs::Differences,
        "Vehicle",
        4,
        2,
        (2, 1),
        false,
    );
    let mut names = vec![
        texts[tag - 1].as_str(),
        "Suggested",
        "Every field, with the person as a grouping (a mixed model)",
    ];
    names.extend(
        offers
            .fit
            .iter()
            .chain(&offers.misfit)
            .map(|o| o.title.as_str()),
    );
    use nsh_core::TextEngine;
    let engine = nsh_platform_macos::CoreTextEngine::default();
    for width in [336., 420., 560., 700., 1000.] {
        look_in(
            width,
            i.clone(),
            compared_ready(),
            GuidedStepId::CompareGroups,
            change,
            false,
            |app| {
                let page = app
                    .screen()
                    .layout("id:compare-change")
                    .unwrap()
                    .unwrap()
                    .bounds;
                let right = page.origin.x.0 + page.size.width.0;
                let nodes = app.screen().layout_nodes();
                for name in &names {
                    let node = nodes
                        .iter()
                        .find(|n| {
                            n.text
                                .as_ref()
                                .is_some_and(|t| t.text.text.as_str() == *name)
                        })
                        .expect(name);
                    let at = node.bounds;
                    let drawn = engine.prepare(&node.text.as_ref().unwrap().text);
                    // The tag never shrinks. Count the lines the name
                    // actually got, allowing for rounding to pixels.
                    let whole = engine.measure(&drawn, None);
                    let lines = (at.size.height.0 / whole.height.0).round().max(1.);

                    assert!(
                        at.origin.x.0 + at.size.width.0 <= right + 0.5
                            && (*name == "Suggested"
                                || whole.width.0 <= (at.size.width.0 + 1.) * lines),
                        "{width}: {name} needs {whole:?} in {at:?}, page ends at {right}"
                    );
                }
            },
        );
    }
    for want in [
        "Compare groups: the test",
        "Each group with Vehicle",
        "Every pair",
        "Chosen pairs…",
        "Differences, as measured",
        "Ratios",
        "Suggested",
        "Other tests that fit",
        "Every field, with the person as a grouping (a mixed model)",
        "Tests that do not fit, and why",
        "How Sandhill chose",
        "The Statistics kit",
        "Get the Statistics Kit…",
        "What changed",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
    assert!(
        texts.iter().any(|t| t.contains("Kruskal–Wallis")),
        "{texts:?}"
    );
    assert!(
        texts
            .iter()
            .any(|t| t == "Each person is the pool of its fields, so the test uses 2 values a group, not 4 fields."),
        "{texts:?}"
    );
    assert!(!texts.iter().any(|t| t.contains("lme4")), "{texts:?}");
    // The analysis's R has nlme: no "Needs the Statistics kit".
    assert!(
        !texts
            .iter()
            .any(|t| t.starts_with("Needs the Statistics kit")),
        "{texts:?}"
    );
    // Without it (phase 5), the mixed model says so.
    let texts = draw_with(
        i.clone(),
        compared_ready(),
        GuidedStepId::CompareGroups,
        |g: &mut ImagesGuide| {
            let mut missing = plan();
            missing.mixed_model_missing = Some(vec!["nlme".into()]);
            g.cells.plan = Some(Ok(missing));
            g.cells.measures = Some(vec!["positive_1".into()]);
            open_change(g, sandhill_proto::ImageMeasureAdjustment::Holm);
        },
    );
    assert!(
        texts.iter().any(|t| t.starts_with(
            "Needs the Statistics kit: Get the Statistics Kit…, beside. Keeps every field"
        )),
        "{texts:?}"
    );
    // Every pair chosen: the words say Tukey's.
    let texts = draw_with(
        i.clone(),
        compared_ready(),
        GuidedStepId::CompareGroups,
        |g: &mut ImagesGuide| {
            g.cells.plan = Some(Ok(plan()));
            g.cells.measures = Some(vec!["positive_1".into()]);
            g.cells.engine.compare = sandhill_proto::CompareWith::EveryPair;
        },
    );
    assert!(
        texts
            .iter()
            .any(|t| t.contains("then Tukey’s test of every pair")),
        "{texts:?}"
    );
    // Welch's ANOVA picked in Change…: the sentence says so.
    let texts = draw_with(
        i.clone(),
        compared_ready(),
        GuidedStepId::CompareGroups,
        |g: &mut ImagesGuide| {
            g.cells.plan = Some(Ok(plan()));
            g.cells.measures = Some(vec!["positive_1".into()]);
            g.cells.engine.test = Some(sandhill_proto::GroupTest::WelchAnova);
        },
    );
    assert!(
        texts
            .iter()
            .any(|t| t
                .contains("Welch’s ANOVA runs, then each group against Vehicle by Dunnett’s T3.")),
        "{texts:?}"
    );
    // The rank test with three groups: Kruskal–Wallis, then Dunn's.
    let texts = draw_with(
        i,
        compared_ready(),
        GuidedStepId::CompareGroups,
        |g: &mut ImagesGuide| {
            g.cells.plan = Some(Ok(plan()));
            g.cells.measures = Some(vec!["positive_1".into()]);
            g.cells.test = sandhill_proto::ImageGroupTest::RankSum;
        },
    );
    assert!(
        texts.iter().any(|t| t.contains(
            "The Kruskal–Wallis test runs, then each group against Vehicle by Dunn’s test with Holm’s adjustment."
        )),
        "{texts:?}"
    );
}

/// What was picked goes with a group to its new name; what can't be compared
/// any more, and another control, are said on the page (Juanjose, 2026-12-26).
#[test]
fn the_pairs_picked_follow_their_groups_and_a_lost_one_is_said() {
    let then = three_groups();
    let mut now = then.clone();
    for row in &mut now.samples.rows {
        let group = row.factors.get_mut("treatment").unwrap();
        *group = group.replace("Vehicle", "Ethanol");
    }
    fn picked(g: &mut ImagesGuide, control: &str) {
        let pairs = [[control, "R1881"], ["R1881", "Enzalutamide"]];
        g.cells.plan = Some(Ok(plan()));
        g.cells.engine.compare = sandhill_proto::CompareWith::Pairs;
        g.cells.engine.pairs = pairs.map(|pair| pair.map(Into::into)).to_vec();
        g.cells.engine.correction = Some("none".into());
    }
    let mut g = ImagesGuide::default();
    picked(&mut g, "Vehicle");
    g.cells.figure = Some(sandhill_proto::GroupFigureOptions {
        colours: BTreeMap::from([("Vehicle".into(), "#777777".into())]),
        ..Default::default()
    });
    g.cells.follow_groups(&then.bench_samples(), &now);
    let engine = g.cells.engine.clone();
    assert_eq!(engine.pairs[0], ["Ethanol", "R1881"]);
    assert_eq!(engine.as_run(&now), engine);
    let colours = &g.cells.figure.as_ref().unwrap().colours;
    assert_eq!(colours.keys().collect::<Vec<_>>(), ["Ethanol"]);

    let drawn = |imaging: &GuidedImaging| {
        let mut analysis = compared_ready();
        // The last comparison, of the samples as they were.
        step(&mut analysis, GuidedStepId::CompareGroups).status = GuidedStatus::OutOfDate;
        step(&mut analysis, GuidedStepId::CompareGroups).facts = json!({"control": "Vehicle"});
        let mut imaging = imaging.clone();
        imaging.compared = then.bench_samples();
        let texts = draw_with(imaging, analysis, GuidedStepId::CompareGroups, |g| {
            picked(g, "Ethanol");
        });
        let said = |start: &str| texts.iter().any(|t| t.contains(start));
        (
            said("The control group is "),
            said("picked in Change…"),
            texts,
        )
    };
    let (control, gone, texts) = drawn(&now);
    assert!(!control && !gone, "the same group: {texts:?}");

    // Both of its samples left out: the next group is the control.
    for row in &mut now.samples.rows {
        row.keep = row.factors["treatment"] != "Ethanol";
    }
    assert_eq!(engine.as_run(&now).pairs, engine.pairs[1..]);
    let texts = drawn(&now).2;
    for want in [
        "The control group is R1881 now, the first in Your samples. The last comparison was with Vehicle.",
        "R1881 with Ethanol, picked in Change…, can’t be compared: no sample is in Ethanol now.",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }

    // No pair is left: each group with the control, without the pairs' own
    // adjustment.
    now.samples.rows[2].factors = BTreeMap::from([("treatment".into(), "Bicalutamide".into())]);
    let runs = engine.as_run(&now);
    assert_eq!((runs.compare, runs.correction), Default::default());
    let texts = drawn(&now).2;
    let want = "R1881 with Ethanol and Enzalutamide with R1881, picked in Change…, can’t be compared: no sample is in Enzalutamide or Ethanol now. Each group is compared with R1881.";
    assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
}

/// Save for QuPath starts with cells ticked only once cells were found, and
/// vessels once they were measured (4eb71875: cells were offered without
/// any).
#[test]
fn qupath_offers_cells_only_once_found() {
    use super::super::area_facts::qupath_export_defaults;
    let mut a = analysis(&imaging(), true);
    ready(&mut a);
    step(&mut a, GuidedStepId::Channels).facts = json!({
        "positive_cells": [{"channel": 1, "compartment": "whole_cell"}],
        "area_markers": [{"channel": 2, "positive_area": true, "vessels": false}],
    });
    for status in [GuidedStatus::NotRun, GuidedStatus::OutOfDate] {
        step(&mut a, GuidedStepId::FindCells).status = status;
        let ticks = qupath_export_defaults(&a);
        assert!(!ticks.cells && !ticks.vessels, "{status:?}");
    }
    step(&mut a, GuidedStepId::FindCells).status = GuidedStatus::Done;
    assert!(qupath_export_defaults(&a).cells);
    step(&mut a, GuidedStepId::Channels).facts["area_markers"][0]["vessels"] = json!(true);
    assert!(qupath_export_defaults(&a).vessels);
}

/// Whatever one sample is, its word stands after its own article, in the
/// results' sentence and in Change: "An experiment's 4 fields" (Juanjose,
/// 2026-12-23).
#[test]
fn compare_groups_writes_each_samples_word_after_its_own_article() {
    let units = super::super::words::UNITS.map(Some);
    let words = [
        ("an animal", "animals"),
        ("a person", "people"),
        ("an experiment", "experiments"),
        ("a sample", "samples"),
    ];
    for (unit, (one, many)) in units.into_iter().chain([None]).zip(words) {
        for uneven in [false, true] {
            let mut i = imaging();
            i.samples.unit = unit;
            i.samples.group_factor = Some("tissue".into());
            i.samples.rows = ["P01_N", "P01_T", "P02_N", "P02_T"]
                .iter()
                .enumerate()
                .map(|(at, sample)| sandhill_proto::ImageSample {
                    sample: sample.to_string(),
                    fields: 4,
                    usable_fields: 4 - u32::from(uneven && at == 0),
                    keep: true,
                    factors: BTreeMap::from([("tissue".to_string(), sample[4..].to_string())]),
                })
                .collect();
            let mut a = compared_ready();
            let change: fn(&mut ImagesGuide) = |g| {
                g.cells.plan = Some(Ok(plan()));
                g.cells.measures = Some(vec!["positive_1".into()]);
                open_change(g, sandhill_proto::ImageMeasureAdjustment::Holm);
            };
            let page = GuidedStepId::CompareGroups;
            let mut texts = draw_with(i.clone(), a.clone(), page, change);
            let s = step(&mut a, page);
            s.status = GuidedStatus::Done;
            s.facts = json!({
                "tests": [{"label": "CD31+ cells", "test": "paired", "comparison": "T vs N",
                           "p_value": 0.01, "p_holm": 0.01, "sentence": "CD31+ cells: more.",
                           "measure": "positive_1"}],
                "selected_measures": ["positive_1"],
            });
            texts.extend(draw(i, a, page));
            let fields = if uneven { "" } else { " 4" };
            let start = one.replacen('a', "A", 1);
            for want in [
                format!("{one} needs at least"),
                format!("{one} needs at least; fewer gives a warning, never a silent drop"),
                format!(
                    "Each group with N, for each of the 1 measure. {start}’s{fields} fields are pooled first, so a group of 2 {many} is 2 values."
                ),
            ] {
                assert!(texts.contains(&want), "{want}: {texts:?}");
            }
        }
    }
}

/// Without cells (vessels only), Change asks only for the fields a sample
/// needs and pools areas and vessels, never cells (1a0d19fb).
#[test]
fn change_without_cells_asks_for_fields_alone() {
    let mut a = compared_ready();
    step(&mut a, GuidedStepId::Channels).facts = json!({
        "positive_cells": [],
        "area_markers": [{"channel": 1, "positive_area": true, "vessels": true}],
    });
    step(&mut a, GuidedStepId::PositiveAreas).status = GuidedStatus::Done;
    let texts = draw_with(
        imaging(),
        a,
        GuidedStepId::CompareGroups,
        |g: &mut ImagesGuide| {
            g.cells.plan = Some(Ok(plan()));
            g.cells.measures = Some(vec!["positive_1".into()]);
            open_change(g, sandhill_proto::ImageMeasureAdjustment::Holm);
        },
    );
    assert!(texts.iter().any(|t| t == "Fields"), "{texts:?}");
    for never in ["Cells", "a person needs at least"] {
        assert!(!texts.iter().any(|t| t == never), "{never}: {texts:?}");
    }
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with("Areas and vessel density")),
        "{texts:?}"
    );
    assert!(
        !texts
            .iter()
            .any(|t| t.starts_with("Shares: all positive cells")),
        "{texts:?}"
    );
}

#[test]
fn missing_r_packages_say_which_and_where_to_install_them() {
    let i = imaging();
    let texts = draw_with(
        i,
        compared_ready(),
        GuidedStepId::CompareGroups,
        |g: &mut ImagesGuide| {
            g.cells.plan = Some(Ok(plan()));
            g.cells.measures = Some(vec!["positive_1".into()]);
            g.failed = Some((
                super::super::Work::Compare,
                "Error: Missing R packages: emmeans, multcomp.".into(),
            ));
        },
    );
    for want in [
        "Comparing stopped.",
        "Missing R packages: emmeans, multcomp.",
        "Open R and Python",
        "Show Log",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
}

#[test]
fn compared_groups_show_each_result_with_its_bleed_through() {
    let i = imaging();
    let mut a = compared_ready();
    let s = step(&mut a, GuidedStepId::CompareGroups);
    s.status = GuidedStatus::Done;
    s.facts = json!({
        "tests": [{"label": "CD31+ cells", "test": "paired", "comparison": "T vs N", "p_value": 0.0001, "p_holm": 0.0001,
                   "sentence": "CD31+ cells: 14.9% of cells in T against 8.4% in N; paired t-test p < 0.0001.",
                   "measure": "positive_1",
                   "bleed_through": [{"channels": [0, 1], "markers": ["DAPI", "CD31"], "correlation": 0.87, "by_sample": {"P01_N": 0.84, "P01_T": 0.91}}]}],
        "samples_table": "results/tables/image-compare-1/samples.csv",
        "selected_measures": ["positive_1"],
        "comparison": {"test": "paired", "adjustment": "holm", "min_fields": 2, "min_cells": 100},
    });
    // The record's figures carry Positive cells' too: only the SuperPlots
    // show.
    s.figures = serde_json::from_value(json!([
        {"file": "results/figures/image-1-positive_1.png", "label": "CD31+ cells"},
        {"file": "results/figures/image-1-threshold-1.png", "label": "CD31 threshold"},
    ]))
    .unwrap();
    let done = super::super::facts::compare(&a);
    use super::super::view::compare::{floor_line, is_superplot};
    assert!(is_superplot(
        &done,
        "results/figures/image-1-positive_1.png"
    ));
    assert!(!is_superplot(
        &done,
        "results/figures/image-1-threshold-1.png"
    ));
    assert!(!is_superplot(
        &done,
        "results/figures/image-1-quadrants.png"
    ));
    // A sample below either floor is warned about instead.
    let mut warned = a.clone();
    step(&mut warned, GuidedStepId::CompareGroups).checks = vec![sandhill_proto::GuidedCheck {
        outcome: sandhill_proto::GuidedOutcome::Warning,
        text: "P01_N has fewer than 100 cells for CD31+ cells.".into(),
    }];
    assert_eq!(
        floor_line(
            &done,
            warned
                .steps
                .iter()
                .find(|s| s.id == GuidedStepId::CompareGroups),
            true
        ),
        None
    );
    // Vessels only: no cells were found, so the floor is the fields alone.
    assert_eq!(
        floor_line(&done, None, false).as_deref(),
        Some("Every sample has at least 2 fields.")
    );
    let texts = draw(i, a, GuidedStepId::CompareGroups);
    for want in [
        "CD31+ cells:",
        // The sentence's own "CD31+ cells:" is left out: it is in bold.
        "14.9% of cells in T against 8.4% in N; paired t-test p < 0.0001.",
        "Every sample has at least 2 fields and 100 cells.",
        "Bleed-through: DAPI and CD31 rise and fall together in every sample (0.84 to 0.91 across cells): DAPI’s light may reach the CD31 channel.",
        "Show in Finder",
        "Ready to write the report",
        "Run Again",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
}

/// The lines beside Explore This Table (Juanjose, 2026-12-22) and Show in
/// Finder (2026-12-23) wrap inside their column, as in RT-qPCR and Western
/// blot, in a window 1650 wide with the AI beside too.
#[test]
fn the_lines_beside_the_tables_buttons_stay_in_their_column() {
    let mut a = compared_ready();
    let s = step(&mut a, GuidedStepId::CompareGroups);
    s.status = GuidedStatus::Done;
    s.facts = json!({
        "tests": [{"label": "CD31+ cells", "test": "paired", "comparison": "T vs N", "p_value": 0.0001, "p_holm": 0.0001,
                   "sentence": "CD31+ cells: 14.9% of cells in T against 8.4% in N.", "measure": "positive_1"}],
        "selected_measures": ["positive_1"],
        "explore_table": "results/tables/image-compare-1/explore.csv",
        "comparisons_table": "results/tables/image-compare-1/comparisons.csv",
    });
    let step = GuidedStepId::CompareGroups;
    // 760: the narrowest with its notes beside.
    for width in [
        1100.0,
        crate::quick::guided::view::step_beside_ai(1650.0),
        760.0,
    ] {
        look_in(
            width,
            imaging(),
            a.clone(),
            step,
            |_| {},
            false,
            |app| {
                let place = |selector: &str| {
                    let bounds = app.screen().layout(selector).unwrap().unwrap().bounds;
                    (bounds.origin.x.0, bounds.origin.x.0 + bounds.size.width.0)
                };
                let (_, column) = place("id:guide-step-middle");
                for (button, line) in [
                    (
                        "id:compare-explore",
                        "text:/^Opens these .* in Explore a Table/",
                    ),
                    (
                        "id:compare-show-in-finder",
                        "text:/^samples.csv, comparisons.csv, and each/",
                    ),
                ] {
                    let (_, button) = place(button);
                    let (left, right) = place(line);
                    assert!(
                        left >= button && right <= column + 0.5,
                        "{line} in {width}: {right} past {column}"
                    );
                }
            },
        );
    }
}

/// Every column of the comparisons' table can be scrolled to, and every
/// measure, comparison and heading is whole on one line; the line naming the
/// test wraps between Test and Change… (Juanjose, 2026-12-23).
#[test]
fn compare_groups_table_and_its_test_line_are_whole() {
    let mut a = compared_ready();
    let s = step(&mut a, GuidedStepId::CompareGroups);
    s.status = GuidedStatus::Done;
    let row = |label: &str, comparison: &str, p: f64, holm: f64| {
        json!({"label": label, "test": "Dunnett", "comparison": comparison, "p_value": p, "p_holm": holm,
               "difference": 0.062, "ci_low": 0.021, "ci_high": 0.103,
               "sentence": format!("{label}: higher."), "measure": "positive_1"})
    };
    s.facts = json!({
        "tests": [
            {"label": "CD31+ cells", "test": "One-way ANOVA", "comparison": "", "p_value": 0.002,
             "overall": "F(2, 9) = 11.2, p = 0.002", "sentence": "The groups differ.", "measure": "positive_1"},
            row("CD31+ cells", "Tumour, treated 24 h - Normal, adjacent tissue", 0.013, 0.026),
            row("Vessels per mm², in the tumour region", "Tumour - Normal", 0.031, 0.062),
        ],
        "selected_measures": ["positive_1"],
    });
    let words = whole_tables::of_comparisons(
        "compare-comparisons",
        &[
            "Measure | Comparison | Difference | 95% interval | p (Dunnett’s) | p, 2 measures (Holm’s)",
            "CD31+ cells | Tumour, treated 24 h with Normal, adjacent tissue | +6.2 points | 2.1 to 10.3 | 0.01 | 0.03",
            "Vessels per mm², in the tumour region | Tumour with Normal | +6.2 points | 2.1 to 10.3 | 0.03 | 0.06",
        ],
    );
    for width in [crate::quick::guided::view::step_beside_ai(1650.0), 760.0] {
        look_at_words(width, a.clone(), words.clone(), |app| {
            whole_tables::check(app, &words);
            let place = |selector: &str| {
                let bounds = app.screen().layout(selector).unwrap().unwrap().bounds;
                (bounds.origin.x.0, bounds.origin.x.0 + bounds.size.width.0)
            };
            let (_, column) = place("id:guide-step-middle");
            let (_, words) = place("id:compare-test-words");
            let (change, right) = place("id:compare-test-change");
            assert!(
                words <= change && right <= column + 0.5,
                "in {width}: the words to {words}, Change… {change} to {right}, past {column}"
            );
            let whole = "text:For each measure, one-way ANOVA, then Dunnett’s test; Holm’s across the measures";
            assert!(app.screen().matches(whole).unwrap());
        });
    }
}

/// Phase 2 on the engine: each measure's comparisons read as one line
/// (the overall test stays in Comparisons), no note about the bracket's p,
/// and Explore This Table once the samples' table was written (Q1150).
#[test]
fn compared_three_groups_read_one_line_a_measure_and_explore() {
    let i = imaging();
    let mut a = compared_ready();
    let s = step(&mut a, GuidedStepId::CompareGroups);
    s.status = GuidedStatus::Done;
    s.facts = json!({
        "tests": [
            {"label": "CD31+ cells", "test": "One-way ANOVA", "comparison": "", "p_value": 0.002,
             "overall": "F(2, 9) = 11.2, p = 0.002",
             "sentence": "CD31+ cells: the groups differ (one-way ANOVA p = 0.002).", "measure": "positive_1"},
            {"label": "CD31+ cells", "test": "Dunnett", "comparison": "B - A", "p_value": 0.01, "p_holm": 0.02,
             "difference": 0.06, "ci_low": 0.02, "ci_high": 0.1,
             "sentence": "CD31+ cells: B is 6 percentage points above A (95% interval 2 to 10; p = 0.02).", "measure": "positive_1"},
            {"label": "CD31+ cells", "test": "Dunnett", "comparison": "C - A", "p_value": 0.4, "p_holm": 0.4,
             "difference": 0.01, "ci_low": -0.03, "ci_high": 0.05,
             "sentence": "CD31+ cells: C is 1 percentage point above A (95% interval -3 to 5; p = 0.4).", "measure": "positive_1"},
        ],
        "samples_table": "results/tables/image-compare-1/samples.csv",
        "explore_table": "results/tables/image-compare-1/measures-per-sample.tsv",
        "selected_measures": ["positive_1"],
        "comparison": {"test": "automatic", "adjustment": "holm", "min_fields": 2, "min_cells": 100},
    });
    let texts = draw(i, a, GuidedStepId::CompareGroups);
    assert!(
        texts.iter().any(|t| t
            == "B is 6 percentage points above A (95% interval 2 to 10; p = 0.02). C is 1 percentage point above A (95% interval -3 to 5; p = 0.4)."),
        "{texts:?}"
    );
    assert_eq!(
        texts.iter().filter(|t| *t == "CD31+ cells:").count(),
        1,
        "{texts:?}"
    );
    assert!(
        !texts.iter().any(|t| t.contains("the groups differ")),
        "{texts:?}"
    );
    assert!(
        !texts.iter().any(|t| t.contains("over its bracket")),
        "{texts:?}"
    );
    assert!(texts.iter().any(|t| t == "Explore This Table"), "{texts:?}");
    for want in [
        "For each measure, one-way ANOVA, then Dunnett’s test",
        "Among the three groups: CD31+ cells F(2, 9) = 11.2, p = 0.002.",
        "+1 point",
        "p (Dunnett’s)",
        "B with A",
        "+6 points",
        "2 to 10",
        "−3 to 5",
        "Show in Finder",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
}

/// The SuperPlots' Options… (phase 2): under each figure, and a panel of
/// what the engine's figure can change, kept until Draw Again.
#[test]
fn the_superplots_options_open_under_each_figure() {
    let i = imaging();
    let mut a = compared_ready();
    let s = step(&mut a, GuidedStepId::CompareGroups);
    s.status = GuidedStatus::Done;
    s.facts = json!({
        "tests": [{"label": "CD31+ cells", "test": "paired", "comparison": "T - N", "p_value": 0.0001,
                   "sentence": "CD31+ cells: higher in T.", "measure": "positive_1"}],
        "selected_measures": ["positive_1"],
    });
    s.figures = serde_json::from_value(json!([
        {"file": "results/figures/image-1-positive_1.png", "label": "CD31+ cells"},
    ]))
    .unwrap();
    let texts = draw(i.clone(), a.clone(), GuidedStepId::CompareGroups);
    for want in ["CD31+ cells by group", "Options…"] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
}

/// "Undo cell 7 split in two?" asked of the second fix in a field, with the
/// record read again: as it was, then changed.
#[nsh_core::prelude::component]
fn FixesReadAgain() -> impl nsh_core::prelude::IntoElement {
    let wb = crate::workbench::Workbench::new("local".into());
    let asked = || {
        wb.guide
            .images
            .with_untracked(|g| g.cells.undo_asked.is_some())
    };
    wb.guide
        .images
        .update(|g| g.cells.undo_asked = Some(("f1".into(), 1)));
    wb.images_cells_take(&checked(), false);
    let same = asked();
    wb.images_cells_take(&checked(), true);
    nsh_core::prelude::text(format!("{same}, then {}", asked()))
}

/// A fix is asked about by its place in the list: once the list has
/// changed, another fix may have that place.
#[test]
fn a_change_takes_the_question_about_a_fix_away() {
    let config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<FixesReadAgain>());
    let mut app = nsh_testing::Headless::start(config).unwrap();
    app.settle();
    assert_eq!(app.screen().texts(), ["true, then false"]);
}

// ---- The SuperPlots' Options… dialog (Q1378) --------------------------------

static WRITES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The dialog as Options… under the CD31+ cells SuperPlot opens it, with
/// a count of the changes the image Guide's page state sees.
#[nsh_core::prelude::component]
fn SuperPlotDialog() -> impl nsh_core::prelude::IntoElement {
    use super::super::cells::{FigureWords, ImageOptions};
    use nsh_core::prelude::*;
    let wb = crate::workbench::Workbench::new("local".into());
    let words = FigureWords {
        title: signal(String::new()),
        axis: signal(String::new()),
        names: vec![
            ("N".to_string(), signal(String::new())),
            ("T".to_string(), signal(String::new())),
        ],
    };
    wb.guide.image_options.set(Some(ImageOptions {
        opened: 1,
        draft: Default::default(),
        drawn: Default::default(),
        words,
        label: "CD31+ cells".into(),
        file: "results/figures/image-1-positive_1.png".into(),
        superplots: 1,
        preview: None,
        drawing: false,
        note: None,
    }));
    WRITES.store(0, std::sync::atomic::Ordering::SeqCst);
    let page = wb.guide.images;
    effect(move || {
        page.with(|_| ());
        WRITES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    });
    view()
        .size_full()
        .child(super::super::view::compare::dialog(&wb))
}

#[test]
fn the_superplots_options_is_a_dialog_that_draws_nothing_until_preview() {
    use nsh_core::prelude::px;
    let _turn = super::TURN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let wait = std::time::Duration::from_secs(5);
    let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<SuperPlotDialog>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(1200.), px(800.));
    let mut app = nsh_testing::Headless::start(config).unwrap();
    app.wait_for_within("id:compare-figure-dialog", wait)
        .unwrap();
    let texts: Vec<String> = app
        .screen()
        .texts()
        .into_iter()
        .map(str::to_string)
        .collect();
    for want in [
        "SuperPlot options",
        "· CD31+ cells by group",
        "Every SuperPlot",
        "Bar",
        "95% interval",
        "SD",
        "Marks",
        "Only below 0.05",
        "Colour-blind safe",
        "Groups",
        "Title",
        "Axis",
        "Preview",
        "Cancel",
        "Keep",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
    // A choice draws nothing: the head says what Preview does.
    app.press("text:SD").unwrap();
    app.wait_for_within(
        &format!("text:{}", crate::quick::view::options_dialog::CHANGED),
        wait,
    )
    .unwrap();
    // A group's name and the title, typed with pauses: every key reaches
    // its box, which keeps the keyboard.
    for (field, first, rest, whole) in [
        ("id:compare-figure-name-1", "Tum", ["o", "u", "r"], "Tumour"),
        (
            "id:compare-figure-title",
            "CD31",
            ["shift+0", "-", "-"],
            "CD31)--",
        ),
    ] {
        let node = app.screen().id(field).unwrap();
        app.type_text(field, first).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(700));
        app.press_keys(&rest).unwrap();
        assert_eq!(app.screen().input_text(field).unwrap(), Some(whole));
        assert_eq!(app.screen().id(field).unwrap(), node, "{field} was kept");
    }
    assert!(!app.screen().shows("Drawing…"));
    // The page under the dialog was never told of any of it.
    assert_eq!(WRITES.load(std::sync::atomic::Ordering::SeqCst), 1);
    app.press("id:compare-figure-cancel").unwrap();
    app.wait_for_gone("id:compare-figure-dialog", wait).unwrap();
}

#[test]
fn the_report_names_its_pictures_and_their_ranges() {
    let i = imaging();
    let mut a = compared_ready();
    step(&mut a, GuidedStepId::CompareGroups).status = GuidedStatus::Done;
    step(&mut a, GuidedStepId::CompareGroups).facts = json!({"tests": [
        {"label": "CD31+ cells", "sentence": "Higher in T.", "measure": "positive_1"}
    ]});
    a.report_file = Some("report.qmd".into());
    step(&mut a, GuidedStepId::Report).facts = json!({
        "panels": [
            {"field": "f1", "name": "N", "channels": [
                {"marker": "DAPI", "source": 0, "range": {"low": 96.0, "high": 3210.0}},
                {"marker": "CD31", "source": 1, "range": {"low": 140.0, "high": 3870.0}},
            ]},
            {"field": "f3", "name": "T", "channels": [
                {"marker": "DAPI", "source": 0, "range": {"low": 96.0, "high": 3210.0}},
                {"marker": "CD31", "source": 1, "range": {"low": 140.0, "high": 3870.0}},
            ]},
        ],
        "selection": "group_median",
        "representative_measure": "positive_1",
        "methods_file": "results/methods.md",
    });
    let texts = draw(i.clone(), a.clone(), GuidedStepId::Report);
    for want in [
        "Report",
        "Wrote report.qmd.",
        "Open report.qmd",
        "Open the Methods",
        "Pictures for the paper",
        "Choose Other Fields…",
        "The field closest to each group’s median (CD31+ cells).",
        "96 to 3,210",
        "Written",
        "Write Again",
        // The grid's heads (Q522): each channel in grey, then the merge.
        "CD31",
        "Merge",
        "N",
        "T",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
    // The scale bar's length is the saved pictures' own.
    let bars = |lengths: [Option<f64>; 2]| {
        let mut a = a.clone();
        for (at, um) in lengths.into_iter().enumerate() {
            step(&mut a, GuidedStepId::Report).facts["panels"][at]["scale_um"] = json!(um);
        }
        let texts = draw(i.clone(), a, GuidedStepId::Report);
        let line = texts
            .into_iter()
            .find(|t| t.starts_with("Each channel in grey"));
        let line = line.unwrap();
        let (_, bars) = line.split_once("Saved with ").unwrap();
        bars.split_once(" as TIFF").unwrap().0.to_string()
    };
    assert_eq!(bars([None, None]), "a scale bar");
    assert_eq!(bars([Some(20.0), Some(20.0)]), "a 20 µm scale bar");
    assert_eq!(bars([Some(50.0), Some(0.5)]), "scale bars of 0.5 and 50 µm");
    // Out of date (a figure was added since): what it wrote stays, and the
    // footer points to Write Again.
    step(&mut a, GuidedStepId::Report).status = GuidedStatus::OutOfDate;
    let texts = draw(i, a, GuidedStepId::Report);
    for want in [
        "Wrote report.qmd.",
        "Write the report again to finish.",
        "Write Again",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
    assert!(!texts.iter().any(|t| t == "Written"), "{texts:?}");
}

#[test]
fn the_report_offers_vessel_outlines_and_the_html() {
    let i = imaging();
    let mut a = compared_ready();
    step(&mut a, GuidedStepId::CompareGroups).status = GuidedStatus::Done;
    step(&mut a, GuidedStepId::CompareGroups).facts = json!({"tests": [
        {"label": "Vessels per mm²", "sentence": "Higher in T.", "measure": "vessels_1"}
    ]});
    step(&mut a, GuidedStepId::Channels).facts =
        json!({"area_markers": [{"channel": 1, "positive_area": true, "vessels": true}]});
    let areas = step(&mut a, GuidedStepId::PositiveAreas);
    areas.status = GuidedStatus::Done;
    areas.facts = json!({
        "thresholds": [{"channel": 1, "value": 540.0, "method": "control", "marker": "CD31"}],
        "areas_table": "results/areas/areas.csv",
        "vessels_table": "results/areas/vessels.csv",
    });
    a.report_file = Some("report.qmd".into());
    step(&mut a, GuidedStepId::Report).facts = json!({
        "panels": [
            {"field": "f1", "name": "N", "vessel_channel": 1, "channels": [
                {"marker": "CD31", "source": 1, "range": {"low": 140.0, "high": 3870.0}},
            ]},
        ],
        "selection": "group_median",
    });
    let texts = draw(i.clone(), a.clone(), GuidedStepId::Report);
    for want in [
        "CD31’s vessel outlines on the pictures",
        "HTML report",
        "TIFF, PNG and PDF at full resolution, with vessel outlines as a choice.",
        "Make the HTML",
        "Write Again",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
    assert!(
        !texts
            .iter()
            .any(|t| t == "Write Again to draw the pictures this way."),
        "{texts:?}"
    );
    // Unticked: written again without them.
    let texts = draw_with(i, a, GuidedStepId::Report, |g| {
        g.areas.report_vessels = Some(None)
    });
    assert!(
        texts
            .iter()
            .any(|t| t == "Write Again to draw the pictures this way."),
        "{texts:?}"
    );
}

/// Measured vessels on a field 2,000 pixels (620 µm) across, with five
/// squares placed on it.
pub(super) fn squares_ready(counted: bool) -> (GuidedImaging, GuidedAnalysis) {
    let mut i = imaging();
    i.quality = Some(super::quality());
    i.fields[0].width = 2000;
    i.fields[0].height = 2000;
    let mut a = compared_ready();
    a.imaging = Some(Box::new(i.clone()));
    step(&mut a, GuidedStepId::ImageQuality).status = GuidedStatus::Done;
    step(&mut a, GuidedStepId::Channels).facts =
        json!({"area_markers": [{"channel": 1, "positive_area": true, "vessels": true}]});
    let squares: Vec<serde_json::Value> = (0..5)
        .map(|n| {
            let x = 400.0 + 200.0 * f64::from(n);
            json!({"id": format!("s{n}"), "field": "f1", "region": null, "centre": [x, 1000.0],
                "bounds": [x - 806.4, 193.5, x + 806.4, 1806.5], "pixels": [0, 194, 1206, 1807]})
        })
        .collect();
    let rows: Vec<serde_json::Value> = [(52, 48), (49, 51), (47, 45), (84, 66), (80, 86)]
        .iter()
        .enumerate()
        .map(|(n, (sandhill, hand))| {
            let d = f64::from(*sandhill) - f64::from(*hand);
            json!({"square": format!("s{n}"), "field_name": "P01_N · 1", "region_name": null,
                "marks": [], "sandhill": sandhill, "by_hand": hand, "edge_excluded": 2,
                "excluded_vessel_ids": [], "difference": d,
                "difference_fraction": d / f64::from(*hand),
                "within_15_percent": (d / f64::from(*hand)).abs() <= 0.15})
        })
        .collect();
    let s = step(&mut a, GuidedStepId::PositiveAreas);
    s.status = GuidedStatus::Done;
    s.facts = json!({
        "thresholds": [{"channel": 1, "value": 540.0, "method": "control", "marker": "CD31"}],
        "areas_table": "results/areas/areas.csv",
        "vessels_table": "results/areas/vessels.csv",
        "vessel_squares": {"1": squares},
    });
    if counted {
        s.facts["vessel_hand_counts"] =
            json!({"1": {"channel": 1, "marker": "CD31", "side_um": 500.0, "squares": rows}});
    }
    (i, a)
}

#[test]
fn five_squares_show_sandhill_beside_the_hand_count() {
    let (i, a) = squares_ready(false);
    let texts = draw(i, a, GuidedStepId::PositiveAreas);
    for want in [
        "Squares, 0.5 × 0.5 mm",
        "Move Squares…",
        "Count by Hand…",
        "Whole tissue",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
    let (i, a) = squares_ready(true);
    let texts = draw(i, a, GuidedStepId::PositiveAreas);
    for want in [
        "Count Again…",
        "Sandhill",
        "By hand",
        "+8%",
        "−4%",
        "+27%",
        "Square 4 is more than 15% from your count: look at it in the image view.",
        "10 vessels touching a square’s bottom or right edge left out of Sandhill’s count, as in yours.",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
}

#[test]
fn counting_vessels_by_hand_shows_one_square_at_a_time() {
    let (i, a) = squares_ready(false);
    let texts = draw_with(i, a, GuidedStepId::PositiveAreas, |g: &mut ImagesGuide| {
        g.areas.vessel_hand = Some(super::super::areas::VesselHand {
            channel: 1,
            square: 1,
            marks: vec![
                vec![[500.0, 900.0], [520.0, 950.0]],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
        });
    });
    for want in [
        "Count by Hand · square 2 of 5",
        "0 vessels marked in this square",
        "Square 1: 2 marked.",
        "Next Square",
        "Stop Counting",
        "Counting vessels by hand: square 2 of 5",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
    // Sandhill's comparison stays hidden while counting.
    assert!(!texts.iter().any(|t| t == "By hand"), "{texts:?}");
}

/// The Guide at `work`, as while its job runs.
pub(super) fn at_work(g: &mut ImagesGuide, work: super::super::Work) {
    g.running = Some(super::super::Running {
        work,
        job: crate::welcome::install_job::Job::new(
            serde_json::from_value(json!({
                "id": "j1", "kind": "job", "title": "Add cell finding", "cwd": "/",
                "created_ms": 0, "running": true, "end": 0,
            }))
            .unwrap(),
            None,
            "Add cell finding".into(),
        ),
        started_ms: 0,
        stop_asked: false,
        stopped: false,
    });
}

#[test]
fn the_rail_says_cell_finding_is_being_added() {
    use super::super::view::{self as pages, Page};
    let i = imaging();
    let mut a = analysis(&i, true);
    ready(&mut a);
    let mut g = ImagesGuide {
        imaging: Some(i.clone()),
        ..ImagesGuide::default()
    };
    at_work(&mut g, super::super::Work::Tools);
    g.cells.after_tools = Some(super::super::cells::AfterTools::Find);
    let page = Page {
        analysis: &a,
        imaging: &i,
        g: &g,
        device: "This Mac",
        server: false,
        now_ms: 0,
        wide: true,
        html: Default::default(),
    };
    assert_eq!(
        pages::find_rail(&page).as_deref(),
        Some("Adding cell finding…")
    );
    assert_ne!(pages::images_rail(&page), "Making sandhill-imaging…");
    // Making sandhill-imaging itself still says so.
    let mut making = g.clone();
    making.cells.after_tools = None;
    let page = Page { g: &making, ..page };
    assert_eq!(pages::images_rail(&page), "Making sandhill-imaging…");
}

#[test]
fn vessels_only_opens_the_next_step_that_can_run_after_quality() {
    let mut a = analysis(&imaging(), true);
    ready(&mut a);
    step(&mut a, GuidedStepId::Channels).facts = json!({
        "positive_cells": [],
        "area_markers": [{"channel": 1, "positive_area": true, "vessels": true}],
    });
    step(&mut a, GuidedStepId::ImageQuality).status = GuidedStatus::Done;
    assert_eq!(
        crate::quick::guided::open_step(&a, None),
        Some(GuidedStepId::PositiveAreas)
    );
    assert_eq!(
        crate::quick::guided::next_step(&a, GuidedStepId::ImageQuality),
        Some(GuidedStepId::PositiveAreas)
    );
}

#[test]
fn a_vessels_only_analysis_shows_the_cell_steps_skipped() {
    use super::super::{area_facts, skipped, words};
    let i = imaging();
    let mut a = analysis(&i, true);
    ready(&mut a);
    // Measure counts no cells; CD31 is measured as areas and vessels. The
    // cells were found before Measure changed: still skipped.
    step(&mut a, GuidedStepId::Channels).facts = json!({
        "positive_cells": [],
        "area_markers": [{"channel": 1, "positive_area": true, "vessels": true}],
    });
    step(&mut a, GuidedStepId::FindCells).status = GuidedStatus::Done;
    step(&mut a, GuidedStepId::FindCells).facts = json!({
        "full": run(&[600, 620, 640, 610, 600, 590, 605, 600, 610]),
    });
    assert_eq!(
        skipped(&a, GuidedStepId::FindCells),
        Some("Skipped: vessels only")
    );
    // Areas alone, and both, say so.
    for (vessels, line) in [
        (&[false][..], "Skipped: areas only"),
        (&[false, false], "Skipped: areas only"),
        (&[true, false], "Skipped: no cells"),
    ] {
        let mut a = a.clone();
        let markers = vessels.iter().enumerate();
        let markers: Vec<_> = markers
            .map(|(at, vessels)| json!({"channel": at + 1, "positive_area": true, "vessels": vessels}))
            .collect();
        step(&mut a, GuidedStepId::Channels).facts["area_markers"] = json!(markers);
        assert_eq!(
            skipped(&a, GuidedStepId::FindCells),
            Some(line),
            "{vessels:?}"
        );
        assert_eq!(skipped(&a, GuidedStepId::CheckCells), Some("Skipped"));
    }
    assert!(!area_facts::qupath_export_defaults(&a).cells);
    for id in [
        GuidedStepId::FindCells,
        GuidedStepId::CheckCells,
        GuidedStepId::PositiveCells,
    ] {
        let texts = draw(i.clone(), a.clone(), id);
        for want in [
            id.label(),
            &words::skipped_why(area_facts::measured(&a)),
            words::SKIPPED_HOW,
            words::SKIPPED_FOOTER,
            "Open Channels",
            "Continue",
        ] {
            assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
        }
        for never in [
            "Add and Find the Cells",
            "Try on a Few Fields",
            "Find Again…",
        ] {
            assert!(!texts.iter().any(|t| t == never), "{never}: {texts:?}");
        }
    }
    // Measure counting cells again: Find the cells is its own page.
    step(&mut a, GuidedStepId::Channels).facts = json!({
        "positive_cells": [{"channel": 1, "compartment": "whole_cell"}],
        "area_markers": [{"channel": 1, "positive_area": true, "vessels": true}],
    });
    assert_eq!(skipped(&a, GuidedStepId::FindCells), None);
    let texts = draw(i, a, GuidedStepId::FindCells);
    assert!(
        !texts.iter().any(|t| t.starts_with("Skipped: ")),
        "{texts:?}"
    );
}

mod vessels_only {
    use super::super::super::{area_facts, skipped};
    use super::*;
    use proptest::prelude::*;

    const CELL_STEPS: [GuidedStepId; 3] = [
        GuidedStepId::FindCells,
        GuidedStepId::CheckCells,
        GuidedStepId::PositiveCells,
    ];

    fn status() -> impl Strategy<Value = GuidedStatus> {
        prop::sample::select(vec![
            GuidedStatus::NotRun,
            GuidedStatus::Done,
            GuidedStatus::Warning,
            GuidedStatus::OutOfDate,
        ])
    }

    proptest! {
        /// In an analysis without cells (Measure counts none; areas or
        /// vessels are measured), every cell step shows as skipped,
        /// whatever else is recorded (939909de): its status, cells found
        /// before Measure changed, QuPath's ticks; and the Guide never opens
        /// one or moves on to one.
        #[test]
        fn every_cell_step_is_skipped_without_cells(
            statuses in prop::collection::vec(status(), 16),
            found_before in any::<bool>(),
            markers in prop::collection::vec((1..4u32, any::<bool>()), 1..3),
            asked in prop::option::of(prop::sample::select(CELL_STEPS.to_vec())),
        ) {
            let mut a = analysis(&imaging(), true);
            ready(&mut a);
            for (s, status) in a.steps.iter_mut().zip(&statuses) {
                s.status = *status;
            }
            let markers: Vec<_> = markers
                .iter()
                .map(|(channel, vessels)| json!({"channel": channel, "positive_area": true, "vessels": vessels}))
                .collect();
            step(&mut a, GuidedStepId::Channels).facts =
                json!({"positive_cells": [], "area_markers": markers});
            if found_before {
                step(&mut a, GuidedStepId::FindCells).facts =
                    json!({"full": run(&[600, 620, 640, 610, 600, 590, 605, 600, 610])});
            }
            for id in CELL_STEPS {
                prop_assert!(skipped(&a, id).is_some(), "{id:?} not skipped");
            }
            prop_assert!(!area_facts::qupath_export_defaults(&a).cells);
            let opened = crate::quick::guided::open_step(&a, asked);
            prop_assert!(opened.is_none_or(|id| !CELL_STEPS.contains(&id)), "opened {opened:?}");
            for s in &a.steps {
                let next = crate::quick::guided::next_step(&a, s.id);
                prop_assert!(next.is_none_or(|id| !CELL_STEPS.contains(&id)), "{:?} goes to {next:?}", s.id);
            }
        }
    }
}

/// Each step's notes list their warnings before what passed, as in every
/// Guide (Juanjose, 2026-12-07, with Q919's 30% notes column).
#[test]
fn every_step_lists_its_warnings_first() {
    fn at(texts: &[String], want: &str) -> usize {
        texts
            .iter()
            .position(|t| t.contains(want))
            .unwrap_or_else(|| panic!("{want}: {texts:?}"))
    }
    let first = |texts: &[String], warning: &str, passed: &[&str]| {
        for line in passed {
            assert!(
                at(texts, warning) < at(texts, line),
                "{warning} before {line}: {texts:?}"
            );
        }
    };
    // Find the cells: a field with few cells.
    let i = imaging();
    let mut a = analysis(&i, true);
    ready(&mut a);
    step(&mut a, GuidedStepId::FindCells).facts = json!({
        "full": run(&[600, 620, 640, 30, 610, 600, 590, 605, 200]),
    });
    let texts = draw(i, a, GuidedStepId::FindCells);
    first(
        &texts,
        "under a tenth of its sample’s median",
        &["Every field has nuclei", "The model matched its SHA-256"],
    );
    // Positive cells: bleed-through.
    let i = imaging();
    let mut a = lines_ready();
    let s = step(&mut a, GuidedStepId::PositiveCells);
    s.status = GuidedStatus::Done;
    s.facts = json!({
        "thresholds": [{"channel": 1, "value": 412.0, "method": "control", "marker": "CD31", "control_cells": 1212}],
        "bleed_through": [{"channels": [0, 1], "markers": ["DAPI", "CD31"], "correlation": 0.87,
                           "by_sample": {"P01_N": 0.84, "P01_T": 0.91}}],
    });
    let texts = draw_with(i, a, GuidedStepId::PositiveCells, |g: &mut ImagesGuide| {
        g.cells.lines = Some(Ok(vec![marker_line(1, "CD31", "control", false)]));
    });
    first(
        &texts,
        "rise and fall together",
        &[
            "One line per marker for the whole experiment",
            "The control has 1,212 cells",
        ],
    );
    // Positive areas: the step's check.
    let (i, mut a) = squares_ready(false);
    step(&mut a, GuidedStepId::PositiveAreas).checks = vec![sandhill_proto::GuidedCheck {
        outcome: sandhill_proto::GuidedOutcome::Warning,
        text: "P02_T has little tissue in 2 fields.".into(),
    }];
    let texts = draw(i, a, GuidedStepId::PositiveAreas);
    first(
        &texts,
        "P02_T has little tissue in 2 fields.",
        &["One line per marker on pixels"],
    );
    // Compare groups: a warning, the floor, then a passed check.
    let i = imaging();
    let mut a = compared_ready();
    let s = step(&mut a, GuidedStepId::CompareGroups);
    s.status = GuidedStatus::Warning;
    s.facts = json!({
        "tests": [{"label": "CD31+ cells", "sentence": "Higher in T.", "measure": "positive_1"}],
        "comparison": {"test": "paired", "adjustment": "holm", "min_fields": 2, "min_cells": 100},
    });
    s.checks = vec![
        sandhill_proto::GuidedCheck {
            outcome: sandhill_proto::GuidedOutcome::Pass,
            text: "Each pair has both groups.".into(),
        },
        sandhill_proto::GuidedCheck {
            outcome: sandhill_proto::GuidedOutcome::Warning,
            text: "CD31’s detector gain followed the groups.".into(),
        },
    ];
    let texts = draw(i, a, GuidedStepId::CompareGroups);
    first(
        &texts,
        "CD31’s detector gain followed the groups.",
        &[
            "Every sample has at least 2 fields and 100 cells.",
            "Each pair has both groups.",
        ],
    );
}

/// The same for the cell steps' tables (`tests.rs`).
#[test]
fn the_cell_steps_tables_copy_a_cell_under_each_column_name() {
    let copied = |imaging: GuidedImaging, analysis, step, inside: &str| {
        super::look_on(
            imaging,
            analysis,
            step,
            |_| {},
            false,
            |app| super::super::super::copying::whole_table(app, inside),
        )
    };
    let mut a = lines_ready();
    let s = step(&mut a, GuidedStepId::PositiveCells);
    s.status = GuidedStatus::Done;
    s.facts = json!({
        "thresholds": [{"channel": 1, "value": 412.0, "method": "control", "marker": "CD31", "control_cells": 1212, "groups_hidden": true}],
        "groups_hidden": true,
        "sample_shares": [
            {"sample": "P01_N", "measure": "positive_1", "numerator": 309, "denominator": 3912, "share": 0.079},
            {"sample": "P01_T", "measure": "positive_1", "numerator": 0, "denominator": 0, "share": null},
        ],
    });
    assert_eq!(
        copied(
            imaging(),
            a,
            GuidedStepId::PositiveCells,
            "id:positive-shares"
        ),
        [
            "Sample | Cells | CD31+",
            "P01_N | 3,912 | 7.9%",
            "P01_T | 0 | "
        ]
    );
    let mut a = compared_ready();
    let s = step(&mut a, GuidedStepId::CompareGroups);
    s.status = GuidedStatus::Done;
    s.facts = json!({
        "tests": [
            {"label": "CD31+ cells", "test": "Dunnett", "comparison": "B - A", "p_value": 0.01, "p_holm": 0.02,
             "difference": 0.06, "ci_low": 0.02, "ci_high": 0.1, "sentence": "B is above A.", "measure": "positive_1"},
            {"label": "CD31+ cells", "test": "Dunnett", "comparison": "C - A", "p_value": 0.4, "p_holm": 0.4,
             "difference": -0.01, "ci_low": -0.03, "ci_high": 0.05, "sentence": "C is below A.", "measure": "positive_1"},
        ],
        "samples_table": "results/tables/image-compare-1/samples.csv",
        "selected_measures": ["positive_1"],
        "comparison": {"test": "unpaired", "adjustment": "holm", "min_fields": 2, "min_cells": 100},
    });
    assert_eq!(
        copied(
            imaging(),
            a,
            GuidedStepId::CompareGroups,
            "id:compare-comparisons"
        ),
        [
            "Measure | Comparison | Difference | 95% interval | p (Dunnett’s)",
            "CD31+ cells | B with A | +6 points | 2 to 10 | 0.01",
            " | C with A | -1 point | -3 to 5 | 0.40"
        ]
    );
    let (i, a) = squares_ready(true);
    let squares = copied(i, a, GuidedStepId::PositiveAreas, "id:areas-squares-table");
    assert_eq!(
        squares[0],
        "Square | Region | Sandhill | By hand | Difference"
    );
    assert_eq!(squares[2], "2 | Whole tissue | 49 | 51 | -4%");
}
