//! Western blot's and RT-qPCR's Experiment design in the Guide (phase 5
//! of `docs/design/western-qpcr-plan.md`): the bench questions, the
//! suggestions and their checks, the plate layout once made with Add the
//! Export…, and a plan's next step waiting for its data. Drawn without a
//! window, from the drawings' made-up human LNCaP study; the layout the
//! daemon works out is given here by hand.

use std::sync::Mutex;
use std::time::Duration;

use nsh_core::prelude::*;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use sandhill_proto::{
    BenchLayout, BlotControl, BlotImager, BlotPlan, DesignAdvice, DesignAnswers, DesignGroup,
    DesignOrganism, DesignSamples, DesignSheet, DesignStart, DesignSuggestion, GuidedAnalysis,
    GuidedCheck, GuidedDesign, GuidedKind, GuidedLanguage, GuidedOutcome, GuidedStatus,
    GuidedStepId, PlannedPlate, PlannedWell, QpcrChemistry, QpcrPlan, QpcrPlanEfficiency, QpcrRole,
};

use super::DesignGuide;
use crate::quick::Quick;
use crate::quick::guided::view::Shown;
use crate::workbench::Workbench;

const LIMIT: Duration = Duration::from_secs(10);

fn groups() -> Vec<DesignGroup> {
    vec![
        DesignGroup::new("Veh", 3),
        DesignGroup::new("R1881", 3),
        DesignGroup::new("Enza", 3),
    ]
}

fn plan(kind: GuidedKind, answers: DesignAnswers) -> GuidedAnalysis {
    let mut analysis = GuidedAnalysis {
        figure_colours: None,
        version: 1,
        kind,
        language: GuidedLanguage::R,
        name: "LNCaP R1881".into(),
        inputs: Vec::new(),
        reads: None,
        imaging: None,
        qpcr: (kind == GuidedKind::Rtqpcr).then(Default::default),
        blots: (kind == GuidedKind::WesternBlot).then(Default::default),
        geo_symbol_package: None,
        steps: Vec::new(),
        report_file: None,
        report_sha256: None,
        design: Some(Box::new(GuidedDesign {
            answers: Some(answers),
            ..GuidedDesign::new(DesignStart::Planned)
        })),
    };
    analysis.add_missing_steps();
    analysis
}

fn suggestion(setting: &str, label: &str, suggest: &str) -> DesignSuggestion {
    DesignSuggestion {
        rule: setting.into(),
        setting: setting.into(),
        label: label.into(),
        group: "suggest".into(),
        suggest: suggest.into(),
        why: String::new(),
        sources: Vec::new(),
        rule_of_thumb: true,
        checked: "2026-12-09".into(),
        min_reads: None,
        paired: None,
        length_from: None,
    }
}

fn blot_answers() -> DesignAnswers {
    DesignAnswers {
        samples: Some(DesignSamples::Cells),
        organism: Some(DesignOrganism::Human),
        groups: groups(),
        blot: Some(BlotPlan {
            protein: "PSA".into(),
            imager: Some(BlotImager::Fluorescence),
            control: Some(BlotControl::TotalProtein),
            lanes: Some(15),
            ..BlotPlan::default()
        }),
        ..DesignAnswers::first_for(GuidedKind::WesternBlot)
    }
}

fn qpcr_answers() -> DesignAnswers {
    DesignAnswers {
        organism: Some(DesignOrganism::Human),
        groups: groups(),
        qpcr: Some(QpcrPlan {
            genes: vec!["KLK3".into(), "TMPRSS2".into()],
            references: vec!["GAPDH".into(), "TBP".into()],
            plate: Some(96),
            chemistry: Some(QpcrChemistry::Dye),
            efficiency: Some(QpcrPlanEfficiency::NotMeasured),
        }),
        ..DesignAnswers::first_for(GuidedKind::Rtqpcr)
    }
}

/// One case: the analysis, the step open, and the page's state.
type Case = (GuidedAnalysis, GuidedStepId, DesignGuide);
static CASE: Mutex<Option<fn() -> Case>> = Mutex::new(None);
static SERIAL: Mutex<()> = Mutex::new(());

#[component]
fn Page() -> impl IntoElement {
    let wb = Workbench::new("local".into());
    let make = CASE.lock().unwrap().take().expect("a case");
    let (analysis, open, design) = make();
    wb.guide.design.set(design);
    let step = analysis
        .steps
        .iter()
        .find(|s| s.id == open)
        .unwrap()
        .clone();
    let shown = Shown {
        wb: wb.clone(),
        q: Quick {
            analysis: Some(analysis.clone()),
            step_open: Some(open),
            ..Quick::default()
        },
        analysis,
        links: Default::default(),
        sc: Default::default(),
        editor: 1400.0,
    };
    if open == GuidedStepId::Report {
        return view()
            .size_full()
            .children(crate::quick::guided::qpcr::guide::raw_curves(&shown));
    }
    let (body, footer) = if open == GuidedStepId::Design {
        (
            super::view::body(&shown, &step),
            super::view::footer(&shown, &step),
        )
    } else {
        (
            super::bench::waiting_body(&shown, &step),
            super::bench::waiting_footer(&shown),
        )
    };
    view().size_full().child(body).child(footer)
}

fn draw(make: fn() -> Case, wait: &str) -> String {
    let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    *CASE.lock().unwrap() = Some(make);
    let mut config = EngineConfig::new(nsh_testing::windowed_root::<Page>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(1400.0), px(1400.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_for_within(wait, LIMIT).unwrap();
    app.screen().texts().join("|")
}

/// The Western blot plan before its loading order: the bench questions,
/// the series ticked, the summary, the checks and Make the Loading Order.
#[test]
fn a_blot_plan_asks_the_bench_questions_and_makes_the_loading_order() {
    let all = draw(
        || {
            let answers = blot_answers();
            let advice = DesignAdvice {
                complete: true,
                summary: "Total-protein stain · a dilution series, 40 to 2.5 µg · 20 µg a lane"
                    .into(),
                rail: String::new(),
                suggestions: vec![suggestion(
                    "series",
                    "Dilution series",
                    "One pooled lysate at 40, 20, 10, 5 and 2.5 µg, in lanes 11 to 15",
                )],
                work_it_out: Vec::new(),
                work_it_out_sources: Vec::new(),
                rules_version: 1,
                rules_checked: "2026-12-09".into(),
                compare: None,
                layout: Some(BenchLayout {
                    checks: vec![GuidedCheck {
                        outcome: GuidedOutcome::Pass,
                        text: "The plan fits one gel of 15 lanes: a marker, 9 samples and 5 steps of the series.".into(),
                    }],
                    fits: true,
                    ..BenchLayout::default()
                }),
            };
            let design = DesignGuide {
                answers: Some(answers.clone()),
                advice: Some(advice),
                ..DesignGuide::default()
            };
            (
                plan(GuidedKind::WesternBlot, answers),
                GuidedStepId::Design,
                design,
            )
        },
        "id:design-make-sheet",
    );
    for said in [
        "Experiment design",
        "Before the gel: say what you will measure",
        "The protein and the blot",
        "A modified form (phospho…)",
        "A LI-COR Odyssey or a Typhoon: two colours at once.",
        "Lanes on a gel",
        "A dilution series on the gel",
        "Each sample from its own experiment: cells grown and treated on another day",
        "Total-protein stain · a dilution series, 40 to 2.5 µg · 20 µg a lane",
        "One pooled lysate at 40, 20, 10, 5 and 2.5 µg, in lanes 11 to 15",
        "The plan fits one gel of 15 lanes: a marker, 9 samples and 5 steps of the series.",
        "Advice, not orders",
        "Your lab’s own way comes first.",
        "Make the loading order to print and load the gel from.",
        "Make the Loading Order",
    ] {
        assert!(all.contains(said), "{said} in {all}");
    }
    // The sequencing questions aren't asked.
    assert!(
        !all.contains("RNA per sample") && !all.contains("Paired"),
        "{all}"
    );
}

/// The RT-qPCR plan once its layout is made: the plate shown with its
/// wells, the files, Add the Export…, Again and Continue.
#[test]
fn a_made_plate_layout_shows_its_plate_and_waits_for_the_export() {
    let all = draw(
        || {
            let answers = qpcr_answers();
            let well = |well: &str, holds, sample: &str, target: &str| PlannedWell {
                plate: 1,
                well: well.into(),
                holds,
                sample: sample.into(),
                target: target.into(),
                quantity: None,
            };
            let advice = DesignAdvice {
                complete: true,
                summary: "3 wells per sample and gene · NTC and No-RT for every gene".into(),
                rail: String::new(),
                suggestions: Vec::new(),
                work_it_out: Vec::new(),
                work_it_out_sources: Vec::new(),
                rules_version: 1,
                rules_checked: "2026-12-09".into(),
                compare: None,
                layout: Some(BenchLayout {
                    plates: vec![
                        PlannedPlate {
                            plate: 1,
                            size: 96,
                            targets: vec!["KLK3".into(), "TMPRSS2".into()],
                            efficiency: false,
                        },
                        PlannedPlate {
                            plate: 2,
                            size: 96,
                            targets: vec!["GAPDH".into(), "TBP".into()],
                            efficiency: false,
                        },
                    ],
                    wells: vec![
                        well("A1", QpcrRole::Sample, "Veh_1", "KLK3"),
                        well("D1", QpcrRole::Sample, "Veh_1", "TMPRSS2"),
                        well("G1", QpcrRole::Ntc, "", "KLK3"),
                        well("H1", QpcrRole::NoRt, "", "KLK3"),
                    ],
                    checks: vec![GuidedCheck {
                        outcome: GuidedOutcome::Pass,
                        text: "4 genes on 2 plates of 96: 54 sample wells and 12 blanks each."
                            .into(),
                    }],
                    fits: true,
                    ..BenchLayout::default()
                }),
            };
            let mut analysis = plan(GuidedKind::Rtqpcr, answers.clone());
            analysis.steps[0].status = GuidedStatus::Done;
            let design = DesignGuide {
                answers: Some(answers),
                advice: Some(advice),
                made: Some(DesignSheet {
                    files: vec!["design/plate-layout.tsv".into()],
                    pdf: Some("design/plate-layout.pdf".into()),
                    note: None,
                    date: "2026-12-09".into(),
                }),
                ..DesignGuide::default()
            };
            (analysis, GuidedStepId::Design, design)
        },
        "id:design-plate",
    );
    for said in [
        "The genes and the plates",
        "Genes of interest",
        "Two or three; Reference genes checks them on these samples.",
        "A dye (SYBR Green)",
        "The plate layout",
        "written",
        "Plate 1 · KLK3, TMPRSS2",
        "Plate 2 · GAPDH, TBP",
        "Veh_1",
        "NTC",
        "No-RT",
        "design/plate-layout.pdf",
        "design/plate-layout.tsv",
        "The plate layout is written; change an answer and Make the Plate Layout Again.",
        "When the export comes",
        "Add the Export…",
        "The plate layout is written. Add the export when the plates have run.",
        "Make the Plate Layout Again",
        "Continue",
    ] {
        assert!(all.contains(said), "{said} in {all}");
    }
}

/// A plan's Your plates before the export: what it waits for, and Add.
#[test]
fn a_plan_waits_for_its_export_on_your_plates() {
    let all = draw(
        || {
            let analysis = plan(GuidedKind::Rtqpcr, qpcr_answers());
            assert!(analysis.waits_for_bench_data());
            (analysis, GuidedStepId::Plates, DesignGuide::default())
        },
        "id:design-waiting",
    );
    assert!(
        all.contains("Add the PCR machine’s exports when the plates have run"),
        "{all}"
    );
    assert!(
        all.contains("Add the Export…") && all.contains("Waiting for the export."),
        "{all}"
    );
}

/// Phase 5 (Q1163): the Report's raw curves, a plate's RDES table with
/// Open, and how to export them for a plate whose export had none.
#[test]
fn the_report_lists_the_raw_curves_and_how_to_get_missing_ones() {
    let all = draw(
        || {
            let mut analysis = plan(GuidedKind::Rtqpcr, qpcr_answers());
            let plate = |id: &str| sandhill_proto::QpcrPlate {
                id: id.into(),
                file: id.into(),
                sheet: None,
                layout: sandhill_proto::QpcrLayout::Cfx,
                size: Some(96),
                machine: None,
                software: None,
                thresholds: Vec::new(),
                melt_file: None,
                wells: Vec::new(),
                swap: None,
                needs_target: false,
                target_guess: None,
                table: None,
                notes: Vec::new(),
            };
            let q = analysis.qpcr.as_mut().unwrap();
            q.plates = vec![plate("data/p1.csv"), plate("data/p2.csv")];
            q.raw_curves = vec![
                sandhill_proto::QpcrRawCurves {
                    plate: "data/p1.csv".into(),
                    file: Some("results/qpcr/raw-curves-plate-1.rdes.tsv".into()),
                    wells: 66,
                    cycles: 40,
                    values: String::new(),
                },
                sandhill_proto::QpcrRawCurves {
                    plate: "data/p2.csv".into(),
                    file: None,
                    wells: 0,
                    cycles: 0,
                    values: String::new(),
                },
            ];
            (analysis, GuidedStepId::Report, DesignGuide::default())
        },
        "id:qpcr-raw-curves",
    );
    for said in [
        "The raw curves",
        "results/qpcr/raw-curves-plate-1.rdes.tsv",
        "plate 1: 66 wells, 40 cycles",
        "Open",
        "When an export has no curves",
        "plate 2 has no curves in its export.",
    ] {
        assert!(all.contains(said), "{said} in {all}");
    }
}
