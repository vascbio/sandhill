//! ChIP-seq's, CUT&RUN's and CUT&Tag's Experiment design in the Guide
//! (phase 5 of `docs/design/chip-cut-plan.md`, as drawn in
//! `docs/design/ui/chip-cut/p5-*`): the method and antibody first, the
//! controls row, the checks beside, the three side by side while the
//! method isn't decided, and the sheet once written. Drawn without a
//! window from the drawings' made-up human studies; the suggestions the
//! daemon works out are given here by hand.

use std::sync::Mutex;
use std::time::Duration;

use nsh_core::prelude::*;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use sandhill_proto::{
    ChipAcross, ChipCells, ChipCompare, ChipCompareCell, ChipCompareMark, ChipCompareRow,
    ChipMethod, ChipPlan, ChipPlanMethod, DesignAdvice, DesignAnswers, DesignCollected,
    DesignGroup, DesignKept, DesignOrganism, DesignSamples, DesignSheet, DesignStart,
    DesignSuggestion, GuidedAnalysis, GuidedDesign, GuidedKind, GuidedLanguage, GuidedStatus,
    GuidedStepId,
};

use super::DesignGuide;
use crate::quick::Quick;
use crate::quick::guided::view::Shown;
use crate::workbench::Workbench;

const LIMIT: Duration = Duration::from_secs(10);

fn plan(answers: DesignAnswers) -> GuidedAnalysis {
    let mut analysis = GuidedAnalysis {
        figure_colours: None,
        version: 1,
        kind: GuidedKind::ChipCut,
        language: GuidedLanguage::R,
        name: "LNCaP AR CUT&RUN".into(),
        inputs: Vec::new(),
        reads: None,
        imaging: None,
        qpcr: None,
        blots: None,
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

fn answers(method: ChipPlanMethod, antibody: &str, groups: &[(&str, u32)]) -> DesignAnswers {
    DesignAnswers {
        samples: Some(DesignSamples::Cells),
        kept: Some(DesignKept::Fresh),
        organism: Some(DesignOrganism::Human),
        groups: groups
            .iter()
            .map(|(name, n)| DesignGroup::new(name, *n))
            .collect(),
        collected: Some(DesignCollected::AtOnce),
        chip: Some(ChipPlan {
            method: Some(method),
            antibody: antibody.into(),
            cells: Some(ChipCells::From100000),
            across: Some(ChipAcross::Yes),
            ..ChipPlan::default()
        }),
        ..DesignAnswers::first_for(GuidedKind::ChipCut)
    }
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
        rule_of_thumb: false,
        checked: "2026-12-11".into(),
        min_reads: None,
        paired: None,
        length_from: None,
    }
}

fn advice(summary: &str, suggestions: Vec<DesignSuggestion>) -> DesignAdvice {
    DesignAdvice {
        complete: true,
        summary: summary.into(),
        rail: String::new(),
        suggestions,
        work_it_out: Vec::new(),
        work_it_out_sources: Vec::new(),
        rules_version: 1,
        rules_checked: "2026-12-11".into(),
        layout: None,
        compare: None,
    }
}

type Case = (GuidedAnalysis, DesignGuide);
static CASE: Mutex<Option<fn() -> Case>> = Mutex::new(None);
static SERIAL: Mutex<()> = Mutex::new(());

#[component]
fn Page() -> impl IntoElement {
    let wb = Workbench::new("local".into());
    let make = CASE.lock().unwrap().take().expect("a case");
    let (analysis, design) = make();
    wb.guide.design.set(design);
    let step = analysis
        .steps
        .iter()
        .find(|s| s.id == GuidedStepId::Design)
        .unwrap()
        .clone();
    let shown = Shown {
        wb: wb.clone(),
        q: Quick {
            analysis: Some(analysis.clone()),
            step_open: Some(GuidedStepId::Design),
            ..Quick::default()
        },
        analysis,
        links: Default::default(),
        sc: Default::default(),
        editor: 1400.0,
    };
    view()
        .size_full()
        .child(super::view::body(&shown, &step))
        .child(super::view::footer(&shown, &step))
}

fn draw(make: fn() -> Case, wait: &str) -> String {
    let (app, _turn) = shown(make, wait);
    app.screen().texts().join("|")
}

/// The page of one case, for one start; `SERIAL` is held.
fn config(make: fn() -> Case) -> EngineConfig {
    *CASE.lock().unwrap() = Some(make);
    let mut config = EngineConfig::new(nsh_testing::windowed_root::<Page>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(1600.0), px(1600.0));
    config
}

fn shown(make: fn() -> Case, wait: &str) -> (Headless, std::sync::MutexGuard<'static, ()>) {
    let turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = crate::quick::guided::fading_tables::start(config(make));
    app.wait_for_within(wait, LIMIT).unwrap();
    (app, turn)
}

/// `design-cutrun`: the method and the antibody first, AR guessed a
/// factor, IgG chosen, the controls' row, the checks and the summary.
#[test]
fn a_cut_and_run_plan_asks_the_method_and_antibody_first_and_lists_its_iggs() {
    let all = draw(
        || {
            let a = answers(
                ChipPlanMethod::CutRun,
                "AR",
                &[("Vehicle", 3), ("R1881", 3)],
            );
            let design = DesignGuide {
                answers: Some(a.clone()),
                advice: Some(advice(
                    "CUT&RUN · 500,000 cells a tube · an IgG for each group · E. coli DNA, about 1% of the reads · 3 to 8 million reads a library · paired-end · 3 per group",
                    vec![suggestion(
                        "spike-in",
                        "Spike-in",
                        "E. coli DNA in every tube, about 1% of the reads",
                    )],
                )),
                ..DesignGuide::default()
            };
            (plan(a), design)
        },
        "id:design-make-sheet",
    );
    for said in [
        "The method and the antibody",
        "Not decided yet",
        "Antibody against",
        "Guessed from “AR”: the Motifs step applies.",
        "SEACR finds each sample’s peaks against its IgG.",
        "Cells per sample",
        "100,000 to 1 million",
        "Across the genome",
        "Could the treatment change how much AR binds everywhere at once?",
        "Vehicle_IgG, R1881_IgG: one for each group",
        "No warnings",
        "Each group has its IgG, and every sample a control: nf-core/cutandrun compares each with it.",
        "Paired-end and one antibody: what nf-core/cutandrun and this Guide take.",
        "Advice, not orders",
        "The spike-in line: it is the one thing that can’t be added after sequencing.",
        "CUT&RUN · 500,000 cells a tube · an IgG for each group",
        "Make the sheet to send to your sequencing facility.",
    ] {
        assert!(all.contains(said), "{said} in {all}");
    }
    // Work It Out is RNA-seq's and ATAC-seq's; Paired isn't asked.
    assert!(
        !all.contains("Work It Out") && !all.contains("Paired:"),
        "{all}"
    );
}

/// `design-chip-broad`: ChIP-seq's Input DNA the only control, an Input
/// for each group in each batch, and the Motifs note beside.
#[test]
fn a_chip_seq_plan_of_a_wide_mark_has_its_inputs_by_batch_and_no_motifs() {
    let all = draw(
        || {
            let mut a = answers(
                ChipPlanMethod::ChipSeq,
                "H3K27me3",
                &[("Normal", 3), ("Tumour", 3)],
            );
            a.samples = Some(DesignSamples::Tissue);
            a.kept = Some(DesignKept::Frozen);
            a.collected = Some(DesignCollected::InBatches);
            a.batches = Some(2);
            a.chip.as_mut().unwrap().across = Some(ChipAcross::No);
            let design = DesignGuide {
                answers: Some(a.clone()),
                advice: Some(advice(
                    "ChIP-seq · an Input DNA for each group in each batch",
                    Vec::new(),
                )),
                ..DesignGuide::default()
            };
            (plan(a), design)
        },
        "id:design-make-sheet",
    );
    for said in [
        "Guessed from “H3K27me3”: no Motifs step.",
        "ChIP-seq’s control: Sandhill needs one for every sample.",
        "Normal_Input_b1, Normal_Input_b2, Tumour_Input_b1, Tumour_Input_b2: one for each group in each batch",
        "Every sample has an Input DNA from its own group and batch.",
        "Every group is in each batch.",
        "Motifs isn’t a step for a histone mark: Sandhill finds motifs only for a transcription factor.",
    ] {
        assert!(all.contains(said), "{said} in {all}");
    }
    // IgG isn't offered for ChIP-seq (Q984).
    assert!(!all.contains("SEACR finds"), "{all}");
}

/// `design-undecided`: the three side by side, the best fit named, its
/// reason, and the sheet waiting for a method (Q1249).
#[test]
fn not_decided_yet_shows_the_three_and_the_sheet_waits() {
    let (mut app, _turn) = shown(
        || {
            let mut a = answers(
                ChipPlanMethod::NotDecided,
                "AR",
                &[("Before", 3), ("On drug", 3)],
            );
            a.chip.as_mut().unwrap().cells = Some(ChipCells::From5000);
            let mut why = suggestion(
                "method",
                "Method",
                "Few cells, and a factor that high salt can strip",
            );
            why.why = "ChIP-seq needs about 1 to 10 million cells.".into();
            let mut given = advice("", vec![why]);
            let cell = |text: &str, mark| ChipCompareCell {
                text: text.into(),
                mark,
            };
            given.compare = Some(ChipCompare {
                best: vec![ChipMethod::CutRun],
                heading: "CUT&RUN fits these answers best: 5,000 to 100,000 cells, and a transcription factor.".into(),
                rows: vec![ChipCompareRow {
                    label: "Cells".into(),
                    cells: vec![
                        cell("About 1 to 10 million a sample: more than these samples hold", Some(ChipCompareMark::Warn)),
                        cell("500,000 recommended; it works down to 5,000", Some(ChipCompareMark::Ok)),
                        cell("100,000 nuclei; H3K27me3 was shown down to 60 cells", Some(ChipCompareMark::Ok)),
                    ],
                }],
            });
            let design = DesignGuide {
                answers: Some(a.clone()),
                advice: Some(given),
                ..DesignGuide::default()
            };
            (plan(a), design)
        },
        "id:design-compare-table",
    );
    let all = app.screen().texts().join("|");
    for said in [
        "The three methods, for these answers",
        "CUT&RUN fits these answers best: 5,000 to 100,000 cells, and a transcription factor.",
        "CUT&RUN · suggested",
        "About 1 to 10 million a sample: more than these samples hold",
        "Why CUT&RUN",
        "Few cells, and a factor that high salt can strip",
        "Pick a method above for its full suggestions and the sheet. The rest of your answers stay.",
        "The sheet waits for a method: each asks the facility for different reads.",
        "Choose a method to make the sheet.",
    ] {
        assert!(all.contains(said), "{said} in {all}");
    }
    // No control is asked until the method is.
    assert!(
        !all.contains("SEACR finds") && !all.contains("Before_IgG"),
        "{all}"
    );
    // Each fact copies under its method's name.
    let copied = crate::quick::guided::copying::whole_table(&mut app, "id:design-compare-table");
    assert_eq!(copied[0], "Fact | ChIP-seq | CUT&RUN · suggested | CUT&Tag");
    assert!(
        copied[1].starts_with("Cells | About 1 to 10 million"),
        "{copied:?}"
    );
}

/// `design-sheet`: once written, its files, the samples list as Your
/// reads reads it, and the footer's next step.
#[test]
fn the_written_sheet_lists_its_files_and_every_library() {
    let all = draw(
        || {
            let a = answers(
                ChipPlanMethod::CutRun,
                "AR",
                &[("Vehicle", 3), ("R1881", 3)],
            );
            let mut analysis = plan(a.clone());
            if let Some(step) = analysis
                .steps
                .iter_mut()
                .find(|s| s.id == GuidedStepId::Design)
            {
                step.status = GuidedStatus::Done;
            }
            let design = DesignGuide {
                answers: Some(a),
                advice: Some(advice("CUT&RUN · 500,000 cells a tube", Vec::new())),
                made: Some(DesignSheet {
                    files: vec![sandhill_proto::DESIGN_SHEET_TEXT.into()],
                    pdf: Some(sandhill_proto::DESIGN_SHEET_PDF.into()),
                    note: None,
                    date: "2026-12-11".into(),
                }),
                request: Some("Sequencing request\nLNCaP AR CUT&RUN · 11 December 2026\n".into()),
                ..DesignGuide::default()
            };
            (analysis, design)
        },
        "id:design-samples-table",
    );
    for said in [
        "The sheet",
        "written",
        "design/sequencing-request.pdf",
        "design/samples.csv",
        "Sequencing request",
        "Vehicle_IgG",
        "R1881_IgG",
        "An IgG’s row names IgG as its antibody, as Your reads’ own sheet does; the method and what AR is against are kept in the analysis, not in the list.",
        "The sheet is written; change an answer and Make the Sheet Again.",
        "When the reads come",
        "The sheet is written. Send it with the samples; Your reads asks for the reads when they come.",
        "Continue",
    ] {
        assert!(all.contains(said), "{said} in {all}");
    }
}

/// The plan's header line, as drawn: the method once picked and the
/// controls apart.
#[test]
fn a_chip_plans_header_names_its_method_and_controls() {
    let a = answers(
        ChipPlanMethod::CutRun,
        "AR",
        &[("Vehicle", 3), ("R1881", 3)],
    );
    let analysis = plan(a);
    assert_eq!(
        crate::quick::guided::view::header_facts(&Quick::default(), &analysis),
        "CUT&RUN · human · 6 samples and 2 controls planned"
    );
    let undecided = plan(answers(
        ChipPlanMethod::NotDecided,
        "AR",
        &[("Before", 3), ("On drug", 3)],
    ));
    assert_eq!(
        crate::quick::guided::view::header_facts(&Quick::default(), &undecided),
        "ChIP-seq, CUT&RUN or CUT&Tag · human · 6 samples planned"
    );
    // A histone mark's plan has no Motifs step, so ten steps.
    let mark = plan(answers(
        ChipPlanMethod::ChipSeq,
        "H3K27me3",
        &[("N", 3), ("T", 3)],
    ));
    assert_eq!(mark.step_order().len(), 10);
}

/// Your samples' rail line before the peaks: the samples alone, as after
/// them (the plan's reads drawn in phase 5 counted the IgGs too).
#[test]
fn your_samples_counts_the_samples_alone() {
    let mut analysis = plan(answers(ChipPlanMethod::CutRun, "AR", &[("Vehicle", 1)]));
    let row = |name: &str, control: bool| sandhill_proto::AtacAssignment {
        sample: name.into(),
        control_kind: control.then_some(sandhill_proto::ChipControlKind::Igg),
        ..Default::default()
    };
    analysis.reads = Some(sandhill_proto::GuidedReads {
        selection: sandhill_proto::ReadsSelection {
            organism: sandhill_proto::ReadsOrganism::Human,
            samples: Vec::new(),
            sample_sheet: None,
            reference: None,
        },
        reference: None,
        tools: Vec::new(),
        counts: None,
        pipeline: None,
        compare_in_report: false,
        fastq_checksum_issues: Default::default(),
        atac: Some(Box::new(sandhill_proto::AtacReadGroups {
            assignments: vec![row("Vehicle_1", false), row("Vehicle_IgG", true)],
            needs_confirmation: false,
            chip: None,
        })),
        counted_in: None,
        made: Vec::new(),
    });
    assert_eq!(
        crate::quick::guided::view::without_controls(
            &analysis,
            vec!["Vehicle_1".into(), "Vehicle_IgG".into()]
        ),
        ["Vehicle_1"]
    );
}

#[test]
fn the_groups_table_copies_a_cell_under_each_column_name() {
    let (mut app, _turn) = shown(
        || {
            let a = answers(
                ChipPlanMethod::CutRun,
                "AR",
                &[("Vehicle", 3), ("R1881", 3)],
            );
            let design = DesignGuide {
                answers: Some(a.clone()),
                ..DesignGuide::default()
            };
            (plan(a), design)
        },
        "id:design-groups",
    );
    assert_eq!(
        crate::quick::guided::copying::whole_table(&mut app, "id:design-group-name-1"),
        [
            "Group | Samples | Names for the tubes",
            "Vehicle | 3 | Vehicle_1 to Vehicle_3",
            "R1881 | 3 | R1881_1 to R1881_3",
            "IgG | 2 | Vehicle_IgG, R1881_IgG: one for each group"
        ]
    );
}

#[test]
fn the_groups_table_cuts_nothing_at_any_size() {
    let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let case = || {
        let a = answers(
            ChipPlanMethod::CutRun,
            "AR",
            &[("LNCaP shTP53 R1881 24h", 12), ("Vehicle", 3)],
        );
        let design = DesignGuide {
            answers: Some(a.clone()),
            ..DesignGuide::default()
        };
        (plan(a), design)
    };
    crate::quick::guided::whole_tables::nothing_cut(&["id:design-groups"], || config(case));
}
