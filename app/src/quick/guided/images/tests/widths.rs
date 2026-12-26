//! Every table of the Guide, whole at every Interface size (Juanjose,
//! 2026-12-26), with samples as they are named.

use serde_json::json;

use sandhill_proto::{
    GuidedAnalysis, GuidedImaging, GuidedStatus, GuidedStepId, ImageChannelUse, ImageMarker,
    ImageRole, ImageSample, ImageSamples, ImageSettingComparison,
};

use super::super::area_facts::AreaTables;
use super::super::areas::{
    Correction, FlatPictures, QuPathFile, QuPathIn, QuPathPreview, class_default,
};
use super::super::cells::CheckDetail;
use super::super::facts::{CellProgress, ProgressField};
use super::super::{Detail, ImagesGuide, Work};
use super::cells::{
    at_work, checked, compared_ready, lines_ready, marker_line, squares_ready, step,
};
use super::{Drawn, STATE, TURN, analysis, imagexpress, imaging, imaging_quality};
use crate::quick::guided::whole_tables::{LONG, nothing_cut};

const CONTROL: &str = "LNCaP_shTP53_single_stained_CD31";

/// The record with its samples named as people name them, and a control of
/// one dye.
fn long(mut i: GuidedImaging) -> GuidedImaging {
    for f in &mut i.fields {
        let named = match f.sample.as_str() {
            "NoPrimary_T" => CONTROL.to_string(),
            "P01_N" => LONG[0].to_string(),
            "P01_T" => LONG[1].to_string(),
            other => format!("{}_{other}", LONG[0]),
        };
        if f.role == ImageRole::NoPrimary {
            f.role = ImageRole::SingleStained;
        }
        f.name = f.name.replace(&f.sample, &named);
        for p in &mut f.planes {
            p.file = p.file.replace(&f.sample, &named);
        }
        f.sample = named;
        (f.width, f.height) = (2048, 2048);
    }
    let marker = |marker: &str, use_as| ImageMarker {
        marker: marker.into(),
        use_as,
        colour: None,
        source_channels: Default::default(),
    };
    i.channel_map = vec![
        marker("DAPI", ImageChannelUse::Nuclei),
        marker("phospho-histone H3", ImageChannelUse::Marker),
        marker("αSMA", ImageChannelUse::Marker),
    ];
    i
}

fn whole(drawn: impl Fn() -> Drawn, tables: &[&str]) {
    let _turn = TURN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    nothing_cut(tables, || {
        *STATE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(drawn());
        super::config_of((1100.0, 1000.0))
    });
}

/// `a` with `imaging` as its record.
fn with(mut a: GuidedAnalysis, imaging: &GuidedImaging) -> GuidedAnalysis {
    a.imaging = Some(Box::new(imaging.clone()));
    a
}

#[test]
fn your_images_and_channels_cut_nothing_at_any_size() {
    let i = long(imaging());
    whole(
        || (i.clone(), analysis(&i, false), GuidedStepId::Images, |_| {}),
        &["id:images-by-sample-table"],
    );
    whole(
        || {
            let each: fn(&mut ImagesGuide) = |g| g.draft.as_mut().unwrap().each_field = true;
            (i.clone(), analysis(&i, false), GuidedStepId::Images, each)
        },
        &["id:images-each-field-table"],
    );
    let joined = imagexpress();
    whole(
        || {
            let a = analysis(&joined, false);
            (joined.clone(), a, GuidedStepId::Images, |_| {})
        },
        &["id:images-joined-table", "id:images-by-sample-table"],
    );
    whole(
        || {
            (
                i.clone(),
                analysis(&i, true),
                GuidedStepId::Channels,
                |_| {},
            )
        },
        &["id:channels-table", "id:channels-settings"],
    );
}

#[test]
fn the_samples_and_image_quality_cut_nothing_at_any_size() {
    let mut i = long(imaging_quality());
    i.samples = ImageSamples {
        unit: Some(sandhill_proto::ImageSampleUnit::Person),
        group_factor: Some("treatment".into()),
        batch_factor: None,
        rows: (LONG.iter().zip(["R1881 10 nM for 24 h", "vehicle"]))
            .map(|(sample, treatment)| ImageSample {
                sample: sample.to_string(),
                fields: 2,
                usable_fields: 2,
                keep: true,
                factors: [("treatment".to_string(), treatment.to_string())].into(),
            })
            .collect(),
        checks: Vec::new(),
        table: None,
    };
    whole(
        || (i.clone(), analysis(&i, true), GuidedStepId::Samples, |_| {}),
        &["id:samples-table"],
    );
    let values = |gain: &str| [(gain.to_string(), 4)].into();
    i.quality.as_mut().unwrap().settings_by_group = vec![ImageSettingComparison {
        setting: "exposure_time".into(),
        channel: Some(1),
        values: [
            ("R1881 10 nM for 24 h".to_string(), values("640 V")),
            ("vehicle".to_string(), values("700 V")),
        ]
        .into(),
        differs_by_group: true,
    }];
    let quality = || {
        let mut a = analysis(&i, true);
        for s in a.steps.iter_mut().take(4) {
            s.status = GuidedStatus::Done;
        }
        step(&mut a, GuidedStepId::ImageQuality).facts = json!({
            "regions": [{"id": "r1", "field": "f1", "name": "Tumour, invasive margin", "exclude": false,
                "polygons": [{"rings": [[[0.0, 0.0], [500.0, 0.0], [500.0, 400.0]]]}]}],
            "qupath_region_fixes": [{"id": "q1", "before": null,
                "after": {"id": "r1", "field": "f1", "name": "Tumour, invasive margin"}}],
        });
        a
    };
    whole(
        || {
            let flat: fn(&mut ImagesGuide) = |g| {
                g.detail = Some(Detail::Settings);
                g.areas.card = Some(Correction::FlatField);
                g.areas.own_flat = true;
                let pictures = FlatPictures {
                    bright: Some("/Volumes/Imaging/bright_slide_2026-11-02.czi".into()),
                    dark: None,
                };
                g.areas.flat_refs = [(1, pictures)].into();
            };
            (i.clone(), quality(), GuidedStepId::ImageQuality, flat)
        },
        &[
            "id:quality-settings",
            "id:quality-flat-table",
            "id:quality-regions",
            "id:qupath-fixes",
        ],
    );
    whole(
        || {
            let bleed: fn(&mut ImagesGuide) = |g| {
                g.areas.card = Some(Correction::Bleed);
                g.areas.stains = [("f9".to_string(), 1)].into();
                let preview = QuPathPreview {
                    field: "f1".into(),
                    regions: 12,
                    cells: 128_412,
                    joined: 128_412,
                    classes: [
                        ("Tumor".to_string(), (12, 0)),
                        ("Immune cells, CD8 positive".to_string(), (3, 128_412)),
                    ]
                    .into(),
                };
                assert_eq!(class_default("Tumor"), "Tumour");
                g.areas.qupath_in = Some(QuPathIn {
                    files: vec![QuPathFile {
                        path: format!("/Volumes/Imaging/{}_field01.geojson", LONG[0]),
                        field: Some("f1".into()),
                        preview: Some(Ok(preview)),
                    }],
                    ..QuPathIn::default()
                });
            };
            (i.clone(), quality(), GuidedStepId::ImageQuality, bleed)
        },
        &["id:quality-stains", "id:qupath-files", "id:qupath-classes"],
    );
}

#[test]
fn the_cells_tables_cut_nothing_at_any_size() {
    let i = long(imaging());
    whole(
        || {
            let finding: fn(&mut ImagesGuide) = |g| {
                at_work(g, Work::Find);
                g.cells.progress = Some(CellProgress {
                    state: "running".into(),
                    fields: (LONG.iter().chain([&CONTROL]).enumerate())
                        .map(|(n, sample)| ProgressField {
                            field: format!("f{n}"),
                            sample: sample.to_string(),
                            role: match n {
                                2 => ImageRole::SingleStained,
                                _ => ImageRole::Sample,
                            },
                            state: ["done", "running", "waiting"][n].into(),
                            cells: (n == 0).then_some(1_284_120),
                        })
                        .collect(),
                    ..CellProgress::default()
                });
            };
            let mut a = analysis(&i, true);
            for s in a.steps.iter_mut().take(4) {
                s.status = GuidedStatus::Done;
            }
            (i.clone(), a, GuidedStepId::FindCells, finding)
        },
        &["id:find-rows"],
    );
    whole(
        || {
            let mut a = with(checked(), &i);
            step(&mut a, GuidedStepId::CheckCells).facts["bleed_through"] = json!([
                {"channels": [1, 2], "markers": ["phospho-histone H3", "αSMA"], "correlation": 0.87,
                 "by_sample": {LONG[0]: 0.84, LONG[1]: 0.91}, "fields": [], "note": ""}]);
            let open: fn(&mut ImagesGuide) = |g| g.cells.check_detail = Some(CheckDetail::Bleed);
            (i.clone(), a, GuidedStepId::CheckCells, open)
        },
        &["id:check-bleed-table"],
    );
    whole(
        || {
            let mut a = with(lines_ready(), &i);
            let s = step(&mut a, GuidedStepId::PositiveCells);
            s.status = GuidedStatus::Done;
            let share = |sample: &str| {
                json!({"sample": sample, "measure": "positive_1", "numerator": 309_214,
                       "denominator": 1_284_120, "share": 0.241})
            };
            s.facts = json!({
                "thresholds": [{"channel": 1, "value": 412.0, "method": "control",
                                "marker": "phospho-histone H3", "control_cells": 1212}],
                "sample_shares": LONG.map(share),
            });
            let lines: fn(&mut ImagesGuide) = |g| {
                let line = marker_line(1, "phospho-histone H3", "control", false);
                g.cells.lines = Some(Ok(vec![line]));
            };
            (i.clone(), a, GuidedStepId::PositiveCells, lines)
        },
        &["id:positive-shares"],
    );
}

#[test]
fn the_areas_and_the_reports_tables_cut_nothing_at_any_size() {
    let (squares, counted) = squares_ready(true);
    let i = long(squares);
    whole(
        || {
            let mut a = with(counted.clone(), &i);
            step(&mut a, GuidedStepId::Channels).facts = json!({"area_markers": [
                {"channel": 1, "positive_area": true, "vessels": true, "coverage": 2}]});
            let tables: fn(&mut ImagesGuide) = |g| {
                let rows: String = (LONG.iter())
                    .map(|s| format!("f1,{s},,,,1000000,,\r\nf1,{s},,,1,1000000,50000,0.05\r\n"))
                    .collect();
                let areas = "field,sample,region,region_name,channel,tissue_um2,positive_um2,positive_fraction\r\n";
                let vessels = "field,sample,region,region_name,channel,coverage_channel,vessel,area_um2,diameter_um,longest_um,lumen_um2,ring_um2,ring_positive_um2,ring_fraction,covered\r\n";
                let vessel = format!("f1,{},,,1,2,1,100,11,14,20,50,20,0.4,True\r\n", LONG[0]);
                let read =
                    AreaTables::read(&format!("{areas}{rows}"), &format!("{vessels}{vessel}"));
                g.areas.tables = Some((3, Ok(read)));
            };
            (i.clone(), a, GuidedStepId::PositiveAreas, tables)
        },
        &["id:areas-by-sample", "id:areas-squares-table"],
    );
    whole(
        || {
            let mut a = with(compared_ready(), &i);
            let s = step(&mut a, GuidedStepId::CompareGroups);
            s.status = GuidedStatus::Done;
            s.facts = json!({"tests": [
                {"label": "CD31+ cells", "sentence": "Higher in T.", "measure": "positive_1"}]});
            a.report_file = Some("report.qmd".into());
            step(&mut a, GuidedStepId::Report).facts = json!({
                "panels": [{"field": "f1", "name": "R1881 10 nM for 24 h", "channels": [
                    {"marker": "phospho-histone H3", "source": 1,
                     "range": {"low": 1096.0, "high": 63210.0}}]}],
                "selection": "group_median",
            });
            (i.clone(), a, GuidedStepId::Report, |_| {})
        },
        &["id:report-ranges"],
    );
}
