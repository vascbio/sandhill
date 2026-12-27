//! The Guide's explanations name only what is measured (Juanjose,
//! 2026-12-27): no vessels where only areas are, no cells where Channels
//! counts none, no nuclei without a nuclei channel.

use serde_json::json;

use sandhill_proto::{
    CellCompartment, GuidedAnalysis, GuidedImaging, GuidedStatus, GuidedStepId, ImageChannelUse,
    ImageCheck, ImageCheckStatus, ImageMarker, ImageMeasureAdjustment, ImageSettingComparison,
    TerminalInfo,
};

use super::super::area_facts::measured;
use super::super::areas::{AreaChoice, AreaPick, Correction, QuPathFile, QuPathIn, QuPathPreview};
use super::super::cells::Measure;
use super::super::{Detail, ImagesGuide, Work, words};
use super::cells::{at_work, compared_ready, open_change, plan, step};
use super::{draw_with, imaging, quality};

/// What Channels' Measure chose, in the order of a row's sentences.
const CHOSEN: [(&str, bool, bool); 4] = [
    ("cells and vessels", true, true),
    ("cells and areas", true, false),
    ("vessels", false, true),
    ("areas", false, false),
];

/// CD31 measured as an area (and its vessels), its cells counted or the
/// cell steps never run, with Image quality checked.
fn record(cells: bool, vessels: bool) -> (GuidedImaging, GuidedAnalysis) {
    let mut i = imaging();
    i.channel_map = [
        ("DAPI", ImageChannelUse::Nuclei),
        ("CD31", ImageChannelUse::Marker),
        ("aSMA", ImageChannelUse::Marker),
    ]
    .map(|(marker, use_as)| ImageMarker {
        marker: marker.into(),
        use_as,
        colour: None,
        source_channels: Default::default(),
    })
    .into();
    let mut q = quality();
    for check in &mut q.checks {
        // The first as an older daemon saved it, the second as today's does.
        match check.id.as_str() {
            "autofluorescence" => check.text = BRIGHT_CELLS.into(),
            "bleed_through" => check.text = CONTROLS.into(),
            _ => {}
        }
    }
    q.checks.push(ImageCheck {
        id: "uneven_light".into(),
        status: ImageCheckStatus::Warning,
        text: "Darker corners in CD31.".into(),
        fields: Vec::new(),
        findings: Vec::new(),
    });
    q.settings_by_group = vec![ImageSettingComparison {
        setting: "detector_gain".into(),
        channel: Some(1),
        values: [
            ("N".to_string(), [("640 V".to_string(), 4)].into()),
            ("T".to_string(), [("700 V".to_string(), 4)].into()),
        ]
        .into(),
        differs_by_group: true,
    }];
    i.quality = Some(q);
    let mut a = compared_ready();
    a.imaging = Some(Box::new(i.clone()));
    let mut counted = json!([{"channel": 1, "compartment": "whole_cell"}]);
    if !cells {
        counted = json!([]);
        for id in [
            GuidedStepId::FindCells,
            GuidedStepId::CheckCells,
            GuidedStepId::PositiveCells,
        ] {
            *step(&mut a, id) = sandhill_proto::GuidedStep::new(id);
        }
    }
    step(&mut a, GuidedStepId::Channels).facts = json!({
        "positive_cells": counted,
        "area_markers": [{"channel": 1, "positive_area": true, "vessels": vessels}],
    });
    (i, a)
}

/// Positive areas' lines saved.
fn lines_saved(a: &mut GuidedAnalysis) {
    let s = step(a, GuidedStepId::PositiveAreas);
    s.status = GuidedStatus::Done;
    s.facts = json!({
        "thresholds": [{"channel": 1, "value": 540.0, "method": "control", "marker": "CD31"}],
        "areas_table": "results/areas/areas.csv",
    });
}

fn as_is(_: &mut GuidedAnalysis) {}

/// Positive cells' line set, before Channels stopped counting them or not.
fn cells_line_set(a: &mut GuidedAnalysis) {
    step(a, GuidedStepId::PositiveCells).facts = json!({"thresholds": [
        {"channel": 1, "value": 412.0, "method": "control", "marker": "CD31"}]});
}

/// The bleed-through measured from the controls, not corrected yet.
fn bleed_measured(a: &mut GuidedAnalysis) {
    step(a, GuidedStepId::ImageQuality).facts = json!({"calibration": {
        "settings": {"flat_field": false, "unmix": false, "single_stains": {"f9": 1}},
        "model": {"pairs": [{"channels": [1, 2], "markers": ["CD31", "aSMA"], "fraction": 0.07}]},
    }});
}

/// The light corrected after the lines of Positive cells were set.
fn corrected_late(a: &mut GuidedAnalysis) {
    step(a, GuidedStepId::ImageQuality).facts =
        json!({"calibration": {"settings": {"flat_field": true, "unmix": false}}});
    step(a, GuidedStepId::PositiveCells).status = GuidedStatus::OutOfDate;
}

/// Compare groups' plan, with an area beside the cells.
fn change_open(g: &mut ImagesGuide) {
    let mut p = plan();
    p.measures.push(
        serde_json::from_value(
            json!({"id": "area_fraction_1", "label": "CD31 area, share of tissue",
            "selected": true}),
        )
        .unwrap(),
    );
    g.cells.plan = Some(Ok(p));
    g.cells.measures = Some(vec!["area_fraction_1".into()]);
}

/// A place in the Guide: its name, its step, the record's state, the
/// Guide's state, and its sentence for each of `CHOSEN` ("" for none).
type Place = (
    &'static str,
    GuidedStepId,
    fn(&mut GuidedAnalysis),
    fn(&mut ImagesGuide),
    [&'static str; 4],
);

const WALLS: &str = "Whether the edge follows the vessel walls in a field of each group, not the background between them. The image view shows it on every field.";
const SIGNAL: &str = "Whether the edge follows the signal in a field of each group, with no background let in and no weak parts lost. The image view shows it on every field.";
const TISSUE_VESSELS: &str = "Tissue: where there are nuclei or any channel in use is above its background, smoothed by 10 µm so that the dim tissue between the cells counts. Dark gaps up to 50 µm wide count too, wider holes such as tears don’t. A vessel’s lumen counts whatever its size: it is added when the vessels are measured.";
const TISSUE: &str = "Tissue: where there are nuclei or any channel in use is above its background, smoothed by 10 µm so that the dim tissue between the cells counts. Dark gaps up to 50 µm wide count too, wider holes such as tears don’t. A wide open lumen is left out as well, as no vessels are measured.";
const BRIGHT_CELLS: &str = "At least 1% of a sample's bright objects shine in every marker channel. Review the examples. Leaving them out takes effect once cells are found.";
const BRIGHT: &str =
    "At least 1% of a sample's bright objects shine in every marker channel. Review the examples.";
const CONTROLS_CELLS: &str = "Choose single-stained controls to measure bleed-through. Check the cells can flag correlated brightness without them.";
const CONTROLS: &str = "Choose single-stained controls to measure bleed-through.";
const RECORDED: &str = "Taken out: 1 excluded region and 0 left-out fields, as Image quality and Check the cells recorded.";
const RECORDED_QUALITY: &str =
    "Taken out: 0 excluded regions and 0 left-out fields, as Image quality recorded.";
const SEAM_VESSEL: &str =
    "Blocks of 2,048 pixels, overlapping by 64 µm, so a vessel across a seam is joined.";
const SEAM: &str =
    "Blocks of 2,048 pixels, overlapping by 64 µm, so a positive piece across a seam is joined.";
const DOTTED: &str = "Dotted: Positive cells’ line, 412. A cell’s brightness is the average over the cell; a pixel’s is its own, so the area keeps a line of its own.";
const NO_CELLS: &str = "Skipped: only areas and vessels are measured. No marker’s Measure menu in Channels counts cells, so no cells are found, and Compare groups and the Report leave cells out.";
const NO_CELLS_AREAS: &str = "Skipped: only areas are measured. No marker’s Measure menu in Channels counts cells, so no cells are found, and Compare groups and the Report leave cells out.";
const NOT_CELLS: &str = "Each sample gives one value per measure: its fields are pooled first, so people count as people, not as cells. The test compares those values.";
const NOT_FIELDS: &str = "Each sample gives one value per measure: its fields are pooled first, so people count as people, not as fields. The test compares those values.";
const SAVE_VESSELS: &str =
    "Save the lines in Positive areas first: the areas and vessels come from them.";
const SAVE_AREAS: &str = "Save the lines in Positive areas first: the areas come from them.";
const OF_CELLS: &str = "Differences: “how much higher”. For shares of cells, as here.";
const OF_TISSUE: &str = "Differences: “how much higher”. For shares of tissue, as here.";
const POOLED_CELLS: &str = "Shares: all positive cells over all cells of the kept fields, so a nearly empty field weighs less. Brightness: the median over the sample’s cells. Areas and vessel density: all positive pixels and vessels over all the tissue of the kept fields. Vessel sizes and coverage: the median over the sample’s vessels.";
const POOLED_CELLS_AREAS: &str = "Shares: all positive cells over all cells of the kept fields, so a nearly empty field weighs less. Brightness: the median over the sample’s cells. Areas: all positive pixels over all the tissue of the kept fields.";
const POOLED_VESSELS: &str = "Areas and vessel density: all positive pixels and vessels over all the tissue of the kept fields. Vessel sizes and coverage: the median over the sample’s vessels.";
const POOLED_AREAS: &str = "Areas: all positive pixels over all the tissue of the kept fields.";
const ONCE_FOUND: &str = "· suggested: above 1% in P01_T · field 2. It acts once cells are found.";
const CELLS_ONLY: &str =
    "· suggested: above 1% in P01_T · field 2. It acts on cells only, and Channels counts none.";
const CELLS_OUT_OF_DATE: &str = "Positive cells and the steps after it go out of date.";
const AREAS_OUT_OF_DATE: &str = "Positive areas and the steps after it go out of date.";
const CELLS_STAY: &str = "Positive cells and the steps after it go out of date; the cells stay.";
const CORRECTED_LATE: &str = "Corrected after the lines were set: Positive cells and the steps after it are out of date. Find the cells and Check the cells stay as they were, with their 2 fixes.";
const UNMIX: &str = "Correct Bleed-Through takes each measured share out of the channel it reaches, in every field, before anything is measured. A share under 5% is left alone. Without single-stained controls, Check the cells still compares the cells, as before.";
const UNMIX_NO_CELLS: &str = "Correct Bleed-Through takes each measured share out of the channel it reaches, in every field, before anything is measured. A share under 5% is left alone.";

fn places() -> Vec<Place> {
    use GuidedStepId::{CompareGroups, FindCells, ImageQuality, PositiveAreas};
    vec![
        (
            "What to look at",
            PositiveAreas,
            lines_saved,
            |_| {},
            [WALLS, SIGNAL, WALLS, SIGNAL],
        ),
        (
            "Positive areas' explanation",
            PositiveAreas,
            as_is,
            |_| {},
            [
                "The share of each field’s tissue above one line per marker, and the vessels: each separate positive piece is one vessel. Fields are pooled per sample, as for cells.",
                "The share of each field’s tissue above one line per marker. Fields are pooled per sample, as for cells.",
                "The share of each field’s tissue above one line per marker, and the vessels: each separate positive piece is one vessel. Fields are pooled per sample.",
                "The share of each field’s tissue above one line per marker. Fields are pooled per sample.",
            ],
        ),
        (
            "how the tissue is found",
            PositiveAreas,
            as_is,
            |_| {},
            [TISSUE_VESSELS, TISSUE, TISSUE_VESSELS, TISSUE],
        ),
        (
            "where what is taken out was recorded",
            PositiveAreas,
            as_is,
            |_| {},
            [RECORDED, RECORDED, RECORDED_QUALITY, RECORDED_QUALITY],
        ),
        (
            "Positive cells' line beside the area's",
            PositiveAreas,
            cells_line_set,
            super::area_lines,
            [DOTTED, DOTTED, "", ""],
        ),
        (
            "the blocks of a large picture",
            PositiveAreas,
            as_is,
            |g| {
                at_work(g, Work::Areas);
                g.areas.progress = Some(json!({"field": "f1", "total": 4, "completed": 1,
                    "blocks": [], "block_pixels": 2048, "overlap_um": 64.0}));
            },
            [SEAM_VESSEL, SEAM, SEAM_VESSEL, SEAM],
        ),
        (
            "the footer before the first field",
            PositiveAreas,
            as_is,
            |g| at_work(g, Work::Areas),
            [
                "Measuring areas and vessels · 0.0s so far",
                "Measuring areas · 0.0s so far",
                "Measuring areas and vessels · 0.0s so far",
                "Measuring areas · 0.0s so far",
            ],
        ),
        (
            "a skipped cell step",
            FindCells,
            as_is,
            |_| {},
            ["", "", NO_CELLS, NO_CELLS_AREAS],
        ),
        (
            "Compare groups before the lines",
            CompareGroups,
            as_is,
            |_| {},
            [SAVE_VESSELS, SAVE_AREAS, SAVE_VESSELS, SAVE_AREAS],
        ),
        (
            "Compare groups' explanation",
            CompareGroups,
            as_is,
            |_| {},
            [NOT_CELLS, NOT_CELLS, NOT_FIELDS, NOT_FIELDS],
        ),
        (
            "the areas' measures",
            CompareGroups,
            lines_saved,
            change_open,
            ["Areas and vessels", "Areas", "Areas and vessels", "Areas"],
        ),
        (
            "Differences",
            CompareGroups,
            lines_saved,
            |g| {
                change_open(g);
                open_change(g, ImageMeasureAdjustment::Holm);
            },
            [OF_CELLS, OF_CELLS, OF_TISSUE, OF_TISSUE],
        ),
        (
            "Pooled",
            CompareGroups,
            lines_saved,
            |g| {
                change_open(g);
                open_change(g, ImageMeasureAdjustment::Holm);
            },
            [
                POOLED_CELLS,
                POOLED_CELLS_AREAS,
                POOLED_VESSELS,
                POOLED_AREAS,
            ],
        ),
        (
            "the settings by group",
            ImageQuality,
            as_is,
            |g| g.detail = Some(Detail::Settings),
            [
                "A difference that follows the groups can’t be told apart from a real change. That marker’s brightness can’t be compared, and the same line is a lower bar at the higher gain: its positive cells, area and vessels carry the warning in Compare groups and the report. A new set of pictures with one setting would settle it.",
                "A difference that follows the groups can’t be told apart from a real change. That marker’s brightness can’t be compared, and the same line is a lower bar at the higher gain: its positive cells and area carry the warning in Compare groups and the report. A new set of pictures with one setting would settle it.",
                "A difference that follows the groups can’t be told apart from a real change. That marker’s brightness can’t be compared, and the same line is a lower bar at the higher gain: its area and vessels carry the warning in Compare groups and the report. A new set of pictures with one setting would settle it.",
                "A difference that follows the groups can’t be told apart from a real change. That marker’s brightness can’t be compared, and the same line is a lower bar at the higher gain: its area carries the warning in Compare groups and the report. A new set of pictures with one setting would settle it.",
            ],
        ),
        (
            "bright objects among the checks",
            ImageQuality,
            as_is,
            |_| {},
            [BRIGHT_CELLS, BRIGHT_CELLS, BRIGHT, BRIGHT],
        ),
        (
            "bleed-through among the checks",
            ImageQuality,
            as_is,
            |_| {},
            [CONTROLS_CELLS, CONTROLS_CELLS, CONTROLS, CONTROLS],
        ),
        (
            "objects bright in every channel",
            ImageQuality,
            as_is,
            |g| g.detail = Some(Detail::Autofluorescence),
            [ONCE_FOUND, ONCE_FOUND, CELLS_ONLY, CELLS_ONLY],
        ),
        (
            "Undo the flat-field correction",
            ImageQuality,
            as_is,
            |g| g.areas.undo_ask = Some(Correction::FlatField),
            [
                CELLS_OUT_OF_DATE,
                CELLS_OUT_OF_DATE,
                AREAS_OUT_OF_DATE,
                AREAS_OUT_OF_DATE,
            ],
        ),
        (
            "Correct Uneven Light",
            ImageQuality,
            as_is,
            |g| g.areas.card = Some(Correction::FlatField),
            [
                "Brightness, positive areas and vessels use the corrected pictures. The cells stay as found, with their fixes. The microscope files are never changed, and the methods say how it was done.",
                "Brightness and positive areas use the corrected pictures. The cells stay as found, with their fixes. The microscope files are never changed, and the methods say how it was done.",
                "Positive areas and vessels use the corrected pictures. The microscope files are never changed, and the methods say how it was done.",
                "Positive areas use the corrected pictures. The microscope files are never changed, and the methods say how it was done.",
            ],
        ),
        (
            "Correct Uneven Light's question",
            ImageQuality,
            as_is,
            |g| g.areas.card = Some(Correction::FlatField),
            [
                "Positive cells, Positive areas, Compare groups and the Report go out of date.",
                "Positive cells, Positive areas, Compare groups and the Report go out of date.",
                "Positive areas, Compare groups and the Report go out of date.",
                "Positive areas, Compare groups and the Report go out of date.",
            ],
        ),
        (
            "Correct Bleed-Through",
            ImageQuality,
            as_is,
            |g| g.areas.card = Some(Correction::Bleed),
            [UNMIX, UNMIX, UNMIX_NO_CELLS, UNMIX_NO_CELLS],
        ),
        (
            "Correct Bleed-Through's question",
            ImageQuality,
            bleed_measured,
            |g| g.areas.card = Some(Correction::Bleed),
            [CELLS_STAY, CELLS_STAY, AREAS_OUT_OF_DATE, AREAS_OUT_OF_DATE],
        ),
        (
            "corrected after the lines",
            ImageQuality,
            corrected_late,
            |_| {},
            [CORRECTED_LATE, CORRECTED_LATE, "", ""],
        ),
        (
            "Bring In from QuPath",
            ImageQuality,
            as_is,
            |g| {
                g.areas.qupath_in = Some(QuPathIn {
                    files: vec![QuPathFile {
                        path: "/Volumes/Imaging/P01_N_field01.geojson".into(),
                        field: Some("f1".into()),
                        preview: Some(Ok(QuPathPreview {
                            field: "f1".into(),
                            regions: 2,
                            ..QuPathPreview::default()
                        })),
                    }],
                    ..QuPathIn::default()
                });
            },
            [
                CELLS_OUT_OF_DATE,
                CELLS_OUT_OF_DATE,
                AREAS_OUT_OF_DATE,
                AREAS_OUT_OF_DATE,
            ],
        ),
    ]
}

/// Each place says its own sentence for what is measured, once and whole,
/// and none of its other ones.
#[test]
fn each_explanation_names_only_what_is_measured() {
    let mut wrong = Vec::new();
    for (place, id, state, edit, sentences) in places() {
        for ((chosen, cells, vessels), want) in CHOSEN.into_iter().zip(sentences) {
            let (i, mut a) = record(cells, vessels);
            state(&mut a);
            let texts = draw_with(i, a, id, edit);
            let times = |s: &str| texts.iter().filter(|t| *t == s).count();
            if !want.is_empty() && times(want) != 1 {
                wrong.push(format!("{place}, {chosen}: {} times: {want}", times(want)));
            }
            for other in sentences.iter().filter(|s| **s != want && !s.is_empty()) {
                if times(other) > 0 {
                    wrong.push(format!("{place}, {chosen}: also says: {other}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The step list's words: Positive areas before it has run, and under the
/// pointer on a skipped cell step.
#[test]
fn the_step_list_names_only_what_is_measured() {
    let purposes = [
        "tissue, positive areas and vessels",
        "tissue and positive areas",
        "tissue, positive areas and vessels",
        "tissue and positive areas",
    ];
    for ((chosen, cells, vessels), purpose) in CHOSEN.into_iter().zip(purposes) {
        let measured = measured(&record(cells, vessels).1);
        assert_eq!(words::areas_purpose(measured), purpose, "{chosen}");
    }
    for (vessels, tip) in [
        (
            true,
            "Only areas and vessels are measured: Channels counts no cells.",
        ),
        (false, "Only areas are measured: Channels counts no cells."),
    ] {
        assert_eq!(words::skipped_tip(measured(&record(false, vessels).1)), tip);
    }
}

/// Before Channels is saved, and where it measures no areas, Positive
/// areas still explains the whole step. Cells alone name no areas or
/// vessels in Image quality.
#[test]
fn a_step_with_nothing_chosen_is_explained_whole() {
    let (_, mut a) = record(true, true);
    let vessels = measured(&a);
    let explained = words::areas_explained(vessels);
    step(&mut a, GuidedStepId::Channels).facts = json!({});
    assert_eq!(measured(&a), vessels);
    step(&mut a, GuidedStepId::Channels).facts = json!({"positive_cells": [{"channel": 1, "compartment": "whole_cell"}], "area_markers": []});
    let cells = measured(&a);
    assert_eq!(words::areas_explained(cells), explained);
    assert_eq!(
        words::corrected_pictures(cells),
        "Brightness uses the corrected pictures. The cells stay as found, with their fixes. The microscope files are never changed, and the methods say how it was done."
    );
    assert!(words::settings_by_group_note(cells).contains("its positive cells carry the warning"));
}

/// The tissue is found on nuclei only where a channel is one, and with the
/// settings in use.
#[test]
fn the_tissue_names_nuclei_only_with_a_nuclei_channel() {
    let (mut i, a) = record(false, false);
    i.channel_map[0].use_as = ImageChannelUse::NotUsed;
    let texts = draw_with(i, a, GuidedStepId::PositiveAreas, |g| {
        g.areas.settings.tissue_smoothing_um = 8.0;
        g.areas.settings.tissue_gap_um = 40.0;
    });
    let want = "Tissue: where any channel in use is above its background, smoothed by 8 µm so that the dim tissue between the cells counts. Dark gaps up to 40 µm wide count too, wider holes such as tears don’t. A wide open lumen is left out as well, as no vessels are measured.";
    assert!(texts.iter().any(|t| t == want), "{texts:?}");
    assert!(!texts.iter().any(|t| t.contains("nuclei")), "{texts:?}");
}

/// Channels asks for a nuclei channel only for cells, as Measure is ticked
/// now; the tissue uses one when there is one.
#[test]
fn channels_ask_for_nuclei_only_to_find_cells() {
    fn ticks(g: &mut ImagesGuide, cells: bool, area: bool) {
        let cells = cells.then_some(CellCompartment::WholeCell);
        g.cells.measure = Some(vec![Measure::Chosen(cells); 3]);
        let area = AreaChoice {
            area,
            ..AreaChoice::default()
        };
        g.areas.picks = Some(vec![AreaPick::Chosen(area); 3]);
    }
    const FOR_CELLS: &str =
        "DAPI is the nuclei channel: Find the cells and the tissue area use it.";
    const FOR_TISSUE: &str = "DAPI is the nuclei channel: the tissue area uses it.";
    const ASKED: &str = "Choose the nuclei channel: Find the cells needs one.";
    const NOT_NEEDED: &str = "No nuclei channel is needed: no cells are counted, and the tissue area comes from the other channels.";
    const BOTH: &str = "Finds the cells and the tissue";
    const TISSUE_ONLY: &str = "Helps find the tissue";
    type Ticks = fn(&mut ImagesGuide);
    let rows: [(&str, bool, Ticks, [&str; 2]); 7] = [
        ("cells", true, |g| ticks(g, true, false), [FOR_CELLS, BOTH]),
        ("both", true, |g| ticks(g, true, true), [FOR_CELLS, BOTH]),
        (
            "areas",
            true,
            |g| ticks(g, false, true),
            [FOR_TISSUE, TISSUE_ONLY],
        ),
        (
            "nothing",
            true,
            |g| ticks(g, false, false),
            [FOR_CELLS, BOTH],
        ),
        (
            "cells, no nuclei",
            false,
            |g| ticks(g, true, false),
            [ASKED, ""],
        ),
        (
            "areas, no nuclei",
            false,
            |g| ticks(g, false, true),
            [NOT_NEEDED, ""],
        ),
        (
            "nothing, no nuclei",
            false,
            |g| ticks(g, false, false),
            [ASKED, ""],
        ),
    ];
    for (row, nuclei, edit, want) in rows {
        let (mut i, a) = record(true, false);
        if !nuclei {
            i.channel_map[0].use_as = ImageChannelUse::NotUsed;
        }
        let texts = draw_with(i, a, GuidedStepId::Channels, edit);
        for said in [FOR_CELLS, FOR_TISSUE, ASKED, NOT_NEEDED, BOTH, TISSUE_ONLY] {
            let times = texts.iter().filter(|t| *t == said).count();
            assert_eq!(times, usize::from(want.contains(&said)), "{row}: {said}");
        }
    }
}

/// The daemon, of any version, knows the areas' job by the title it always
/// had; people read a name that is true without vessels too.
#[test]
fn the_areas_job_keeps_its_title_and_shows_a_name_of_its_own() {
    assert_eq!(Work::Areas.title(), "Measure areas and vessels");
    assert_eq!(
        Work::from_title("Measure areas and vessels"),
        Some(Work::Areas)
    );
    let mut job: TerminalInfo = serde_json::from_value(json!({
        "id": "j1", "kind": "job", "title": "Measure areas and vessels", "cwd": "/",
        "created_ms": 0, "running": true, "end": 0,
    }))
    .unwrap();
    assert_eq!(job.shown_name(), "Measure positive areas");
    job.name = Some("Tumour set".into());
    assert_eq!(job.shown_name(), "Tumour set");
    (job.name, job.title) = (None, "align.sh".into());
    assert_eq!(job.shown_name(), "align.sh");
}
