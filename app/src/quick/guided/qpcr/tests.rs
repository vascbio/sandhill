//! The RT-qPCR pages without a window: the words they make, Paste a
//! Layout's reading, and each page drawn from a made-up record as the
//! drawings show it (`docs/design/ui/western-qpcr/`).

use nsh_core::prelude::*;
use sandhill_daemon::quick::step_kept::control_moved;
use sandhill_proto::*;

use super::answer_pages;
use super::pages::{self, Page, parse_layout, parse_layout_on, selection_line, why};
use super::{Asking, QpcrGuide};
use crate::quick::guided::images::view::Do;
use crate::quick::guided::whole_tables;

#[test]
fn a_selection_reads_as_a_run_or_a_list() {
    let w = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    let full: Vec<String> = (0..8u8)
        .flat_map(|r| (1..=12u32).map(move |c| format!("{}{c}", (b'A' + r) as char)))
        .collect();
    let line = |names: &[&str]| selection_line(&w(names), &full);
    assert_eq!(line(&["D5", "D6", "D7"]), "D5–D7 · 3 wells");
    assert_eq!(line(&["A9", "B9", "C9"]), "A9–C9 · 3 wells");
    assert_eq!(line(&["A1", "B5"]), "A1, B5 · 2 wells");
    assert_eq!(line(&["C9"]), "C9 · 1 well");
    // In plate order, whatever order they were picked in.
    assert_eq!(line(&["D7", "D5", "D6"]), "D5–D7 · 3 wells");
    // A dragged block, a whole column and the whole plate (Q1347).
    assert_eq!(
        line(&["B2", "B3", "C2", "C3", "D2", "D3"]),
        "B2–D3 · 6 wells"
    );
    let all: Vec<&str> = full.iter().map(String::as_str).collect();
    assert_eq!(line(&all), "A1–H12 · 96 wells");
    // An empty well inside a row: still the row, by its ends.
    let gap: Vec<String> = full.iter().filter(|n| *n != "A2").cloned().collect();
    assert_eq!(
        selection_line(&w(&["A1", "A3", "A4"]), &gap),
        "A1–A4 · 3 wells"
    );
}

/// Phase 5: Paste a Layout… takes the plate layout Experiment design
/// wrote, the shown plate's rows only.
#[test]
fn a_pasted_plate_layout_file_names_the_shown_plate() {
    let text = "plate\twell\tholds\tsample\ttarget\tquantity\n1\tA1\tsample\tVeh_1\tKLK3\t\n1\tG1\tntc\t\tKLK3\t\n2\tA1\tsample\tVeh_1\tGAPDH\t\n";
    let one = parse_layout_on(text, 96, 1).unwrap();
    assert_eq!(
        one,
        [
            ("A1".to_string(), "Veh_1".to_string(), QpcrRole::Sample),
            ("G1".to_string(), String::new(), QpcrRole::Ntc),
        ]
    );
    assert_eq!(parse_layout_on(text, 96, 2).unwrap().len(), 1);
    assert!(parse_layout_on(text, 96, 3).is_err());
}

/// Phase 5: plates named from the plan say so, offer the layout again,
/// and list where the export and the plan differ.
#[test]
fn plates_named_from_the_plan_say_so_and_offer_the_layout_again() {
    let mut q = swapped_record();
    for p in &mut q.plates {
        p.swap = None;
    }
    q.waiting.clear();
    q.from_plan = vec![(q.plates[0].id.clone(), 1), (q.plates[1].id.clone(), 2)];
    q.plan_differs = vec![QpcrPlanDiffers {
        plate: q.plates[0].id.clone(),
        well: "C1".into(),
        text: "Plate 1, well C10: the plan leaves it empty, but the machine read a Cq of 31.42."
            .into(),
    }];
    q.plate_checks = vec![GuidedCheck {
        outcome: GuidedOutcome::Warning,
        text: q.plan_differs[0].text.clone(),
    }];
    let texts = texts(q, |_| {}, GuidedStepId::Plates, "id:qpcr-plan-again");
    let has = |s: &str| texts.iter().any(|t| t.contains(s));
    assert!(has("named from the plan"), "{texts:?}");
    assert!(has("Use the Plate Layout Again"));
    assert!(has(
        "the plan leaves it empty, but the machine read a Cq of 31.42"
    ));
}

#[test]
fn a_pasted_layout_names_the_wells_and_the_blanks() {
    let text = "\t1\t2\t3\nA\tVeh_1\tVeh_2\tR1881_1\nB\tVeh_1\tVeh_2\tR1881_1\nC\tNTC\tNo-RT\t\n";
    let cells = parse_layout(text, 96).unwrap();
    assert_eq!(cells.len(), 8);
    assert_eq!(cells[0], ("A1".into(), "Veh_1".into(), QpcrRole::Sample));
    assert_eq!(cells[5], ("B3".into(), "R1881_1".into(), QpcrRole::Sample));
    assert_eq!(cells[6], ("C1".into(), String::new(), QpcrRole::Ntc));
    assert_eq!(cells[7], ("C2".into(), String::new(), QpcrRole::NoRt));
    // A spreadsheet's rows without headings, comma-separated.
    let cells = parse_layout("a,b\nc,d", 96).unwrap();
    assert_eq!(cells[3].0, "B2");
    // Larger than the plate, or nothing named.
    let wide = (0..13)
        .map(|i| format!("s{i}"))
        .collect::<Vec<_>>()
        .join("\t");
    assert!(
        parse_layout(&wide, 96)
            .unwrap_err()
            .contains("larger than the plate")
    );
    assert!(parse_layout(&wide, 384).is_ok());
    assert!(parse_layout("\n\t\n", 96).is_err());
}

fn well(name: &str, sample: &str, target: &str, cq: Option<f64>) -> QpcrWell {
    let mut w = QpcrWell::new(name);
    w.sample = sample.into();
    w.target = target.into();
    w.cq = cq;
    w
}

/// Two CFX plates in Kerwin's pattern, the swap not answered yet.
fn swapped_record() -> GuidedQpcr {
    let plate = |gene: &str| {
        let mut wells = Vec::new();
        for (c, s) in ["Veh_1", "Veh_2", "R1881_1"].iter().enumerate() {
            for r in 0..3u8 {
                wells.push(well(
                    &format!("{}{}", (b'A' + r) as char, c + 1),
                    &format!("Sample {}", r + 1),
                    s,
                    Some(25.0 + f64::from(r) * 0.05),
                ));
            }
        }
        QpcrPlate {
            id: format!("data/{gene} -  Quantification Cq Results.xlsx"),
            file: format!("data/{gene} -  Quantification Cq Results.xlsx"),
            sheet: None,
            layout: QpcrLayout::Cfx,
            size: Some(96),
            machine: Some("Bio-Rad CFX".into()),
            software: None,
            thresholds: Vec::new(),
            melt_file: None,
            wells,
            swap: Some(QpcrSwapSeen {
                names: vec!["Veh_1".into(), "Veh_2".into(), "R1881_1".into()],
                places: vec!["Sample 1".into(), "Sample 2".into(), "Sample 3".into()],
                target_guess: Some(gene.into()),
                groups_agree: true,
            }),
            needs_target: false,
            target_guess: Some(gene.into()),
            table: None,
            notes: Vec::new(),
        }
    };
    GuidedQpcr {
        revision: 3,
        plates: vec![plate("KLK3"), plate("GAPDH")],
        plate_checks: vec![GuidedCheck {
            outcome: GuidedOutcome::Warning,
            text: "Sample and Target look the wrong way round on all 2 plates.".into(),
        }],
        waiting: vec!["Swap Sample and Target, or keep them as read, on all 2 plates.".into()],
        ..GuidedQpcr::default()
    }
}

fn analysis(qpcr: &GuidedQpcr) -> GuidedAnalysis {
    GuidedAnalysis {
        version: 1,
        kind: GuidedKind::Rtqpcr,
        language: GuidedLanguage::R,
        name: "LNCaP R1881 qPCR".into(),
        inputs: Vec::new(),
        reads: None,
        imaging: None,
        qpcr: Some(Box::new(qpcr.clone())),
        blots: None,
        geo_symbol_package: None,
        steps: GuidedKind::Rtqpcr
            .steps()
            .iter()
            .map(|id| GuidedStep::new(*id))
            .collect(),
        report_file: None,
        report_sha256: None,
        design: None,
        figure_colours: None,
    }
}

/// The record a drawing shows: the page is drawn on the engine's own
/// thread, so it is handed over here, one drawing at a time.
type Shows = (
    GuidedQpcr,
    fn(&mut QpcrGuide),
    fn(&mut GuidedAnalysis),
    GuidedStepId,
);
static SHOW: std::sync::Mutex<Option<Shows>> = std::sync::Mutex::new(None);
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// The step's width and the table's words to measure, when a test asks for
/// them; else the step is the whole window.
static ROOM: std::sync::Mutex<Option<(f32, whole_tables::Words)>> = std::sync::Mutex::new(None);

#[component]
fn Shown() -> impl IntoElement {
    let (qpcr, set, edit, step) = SHOW.lock().unwrap().clone().unwrap();
    let mut analysis = analysis(&qpcr);
    edit(&mut analysis);
    let mut g = QpcrGuide {
        qpcr: Some(qpcr.clone()),
        plate_targets: qpcr
            .plates
            .iter()
            .map(|p| {
                (
                    p.id.clone(),
                    signal(p.target_guess.clone().unwrap_or_default()),
                )
            })
            .collect(),
        ..QpcrGuide::default()
    };
    set(&mut g);
    let room = ROOM.lock().unwrap().clone();
    let page = Page {
        analysis: &analysis,
        qpcr: &qpcr,
        g: &g,
        wide: room
            .as_ref()
            .is_none_or(|(room, _)| crate::quick::guided::view::notes_beside(*room)),
    };
    let d = Do(None);
    let (body, footer) = match step {
        GuidedStepId::Plates => (
            pages::plates_body(&page, &d),
            pages::plates_footer(&page, &d),
        ),
        GuidedStepId::Targets => (
            pages::targets_body(&page, &d),
            pages::targets_footer(&page, &d),
        ),
        GuidedStepId::Samples => (
            pages::samples_body(&page, &d),
            pages::samples_footer(&page, &d),
        ),
        GuidedStepId::ReferenceGenes => (
            answer_pages::references_body(&page, &d, None, false),
            answer_pages::references_footer(&page, &d),
        ),
        GuidedStepId::CompareGroups => (
            answer_pages::compare_body(&page, &d, None, None),
            answer_pages::compare_footer(&page, &d),
        ),
        _ => (pages::wells_body(&page, &d), pages::wells_footer(&page, &d)),
    };
    let shown = view().child(body).child(footer);
    match room {
        Some((room, words)) => whole_tables::below(shown.w(px(room)), &words),
        None => shown,
    }
}

fn texts(qpcr: GuidedQpcr, set: fn(&mut QpcrGuide), step: GuidedStepId, wait: &str) -> Vec<String> {
    texts_with(qpcr, set, |_| {}, step, wait)
}

fn texts_with(
    qpcr: GuidedQpcr,
    set: fn(&mut QpcrGuide),
    edit: fn(&mut GuidedAnalysis),
    step: GuidedStepId,
    wait: &str,
) -> Vec<String> {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    *SHOW.lock().unwrap() = Some((qpcr, set, edit, step));
    let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Shown>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(1500.), px(1000.));
    let mut app = crate::quick::guided::fading_tables::start(config);
    app.wait_for_within(wait, std::time::Duration::from_secs(5))
        .unwrap();
    app.screen().texts().iter().map(|t| t.to_string()).collect()
}

/// The step drawn in a headless window, ready for the pointer.
fn shown_app(
    qpcr: GuidedQpcr,
    set: fn(&mut QpcrGuide),
    step: GuidedStepId,
    wait: &str,
) -> (std::sync::MutexGuard<'static, ()>, nsh_testing::Headless) {
    let one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    *SHOW.lock().unwrap() = Some((qpcr, set, |_| {}, step));
    let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Shown>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(1500.), px(1000.));
    let mut app = crate::quick::guided::fading_tables::start(config);
    app.wait_for_within(wait, std::time::Duration::from_secs(5))
        .unwrap();
    (one, app)
}

/// Q1347: a drag across the wells shows the rectangle it spans selected
/// while the mouse is down, in place of the selection, and with ⌘ beside
/// it; empty wells stay out; the row letters, column numbers that hold a
/// well and the corner are buttons.
#[test]
fn a_drag_across_the_plate_selects_the_rectangle_it_spans() {
    let mut qpcr = swapped_record();
    for p in &mut qpcr.plates {
        p.swap = None;
    }
    qpcr.waiting.clear();
    qpcr.plate_checks.clear();
    let (_one, mut app) = shown_app(
        qpcr,
        |g| g.selected = vec!["C3".into()],
        GuidedStepId::Plates,
        "id:qpcr-well-A1",
    );
    let selected = |app: &nsh_testing::Headless, well: &str| {
        app.screen()
            .selected(&format!("id:qpcr-well-{well}"))
            .unwrap()
    };
    // A 96-well plate's wells: 2.35 rows wide and 1.35 high, 2 points apart.
    let across = |n: f32| n * (crate::look::row() * 2.35 + crate::look::GAP_2);
    let down = |n: f32| n * (crate::look::row() * 1.35 + crate::look::GAP_2);
    assert!(selected(&app, "C3"));

    // From A1 to B3, the mouse still down: A1 to B3 show selected, C3 not.
    app.drag_and_hold(
        "id:qpcr-well-A1",
        nsh_core::geometry::point(px(across(2.0)), px(down(1.0))),
        nsh_testing::DragOptions::default(),
    )
    .unwrap();
    for well in ["A1", "A2", "A3", "B1", "B2", "B3"] {
        assert!(selected(&app, well), "{well} is in the rectangle");
    }
    for well in ["C1", "C2", "C3"] {
        assert!(!selected(&app, well), "{well} is outside it");
    }
    // Let go: the selection is the workbench's (none here), so the plate
    // shows it again.
    app.drop_held().unwrap();
    assert!(selected(&app, "C3") && !selected(&app, "A1"));

    // ⌘-drag from A1 to A2: added to C3.
    app.hold_keys("meta", true).unwrap();
    app.drag_and_hold(
        "id:qpcr-well-A1",
        nsh_core::geometry::point(px(across(1.0)), px(0.0)),
        nsh_testing::DragOptions::default(),
    )
    .unwrap();
    assert!(selected(&app, "A1") && selected(&app, "A2") && selected(&app, "C3"));
    assert!(!selected(&app, "B1") && !selected(&app, "A3"));
    app.drop_held().unwrap();
    app.hold_keys("meta", false).unwrap();

    // A drag past the wells that hold something: A4 to A5 stay empty, the
    // rectangle stops at the plate's last row.
    app.drag_and_hold(
        "id:qpcr-well-B2",
        nsh_core::geometry::point(px(across(3.0)), px(down(9.0))),
        nsh_testing::DragOptions::default(),
    )
    .unwrap();
    for well in ["B2", "B3", "C2", "C3"] {
        assert!(selected(&app, well), "{well} is in the rectangle");
    }
    for well in ["B5", "H5", "A1", "B1"] {
        assert!(!selected(&app, well), "{well} is empty or outside");
    }
    app.drop_held().unwrap();

    // The headers that hold a well are buttons; column 4 holds none.
    let screen = app.screen();
    for id in [
        "qpcr-col-1",
        "qpcr-col-3",
        "qpcr-row-A",
        "qpcr-row-C",
        "qpcr-plate-all",
    ] {
        assert!(
            screen.selected(&format!("id:{id}")).is_ok(),
            "{id} is there"
        );
    }
    assert!(screen.selected("id:qpcr-col-4").is_err());
    assert!(screen.selected("id:qpcr-row-D").is_err());
    assert!(screen.selected("label:Select column 3").is_ok());
}

fn calibrated() -> GuidedQpcr {
    let mut q = swapped_record();
    q.calibration = vec![sandhill_proto::QpcrCalibration {
        target: "KLK3".into(),
        plate: q.plates[1].id.clone(),
        against: q.plates[0].id.clone(),
        shared: vec![
            sandhill_proto::QpcrShared {
                sample: "Veh_1".into(),
                against: 28.02,
                plate: 28.41,
            },
            sandhill_proto::QpcrShared {
                sample: "R1881_1".into(),
                against: 23.10,
                plate: 23.44,
            },
        ],
        offset: 0.365,
        spread: 0.05,
    }];
    q
}

/// Q1161: a gene tied between two plates shows under the plate, with On
/// and Off and the shared samples' Cq; switched off, Off is the one on.
#[test]
fn calibrating_between_plates_shows_its_samples_and_switch() {
    let q = calibrated();
    let texts = texts(q, |_| {}, GuidedStepId::Plates, "id:qpcr-calibration");
    let has = |s: &str| texts.iter().any(|t| t.contains(s));
    assert!(has("Calibrating between plates"));
    assert!(has("Calibrate between plates") && has("On") && has("Off"));
    assert!(has(
        "Shared samples, found by name on both plates: Veh_1, R1881_1."
    ));
    assert!(has("28.02") && has("28.41") && has("+0.39"));
    assert!(has("Plate 2 against plate 1: later by") && has("0.37"));
}

#[test]
fn your_plates_asks_about_the_swap_and_continue_waits() {
    let texts = texts(
        swapped_record(),
        |_| {},
        GuidedStepId::Plates,
        "id:qpcr-swap",
    );
    let has = |s: &str| texts.iter().any(|t| t.contains(s));
    assert!(has(
        "Sample and Target look the wrong way round on all 2 plates"
    ));
    assert!(has(
        "The Target column holds 3 names, Veh_1 to R1881_1, and the Sample column only Sample 1, Sample 2, Sample 3."
    ));
    assert!(has("Swap Sample and Target") && has("Keep Them as Read"));
    assert!(has("The Target column holds"));
    assert!(has("3 sample names"));
    // The footer says what Continue waits for (Q1052).
    assert!(has(
        "Swap Sample and Target, or keep them as read, on all 2 plates."
    ));
    assert!(has("2 plates, 18 wells in use, from a Bio-Rad CFX"));
    // Each plate's target, guessed from the file's name, marked Guess.
    assert!(has("Guess"));
}

#[test]
fn selected_wells_offer_another_target_with_the_guess() {
    let mut qpcr = swapped_record();
    for p in &mut qpcr.plates {
        p.swap = None;
    }
    qpcr.waiting.clear();
    qpcr.plate_checks.clear();
    let texts = texts(
        qpcr,
        |g| {
            g.selected = vec!["A3".into(), "B3".into(), "C3".into()];
            g.asking = Some((Asking::AnotherTarget, signal("GAPDH".to_string())));
        },
        GuidedStepId::Plates,
        "id:qpcr-asking",
    );
    let has = |s: &str| texts.iter().any(|t| t.contains(s));
    assert!(has("A3–C3 · 3 wells"));
    assert!(has("These Wells Are Another Target…"));
    assert!(has("Which target do A3–C3 hold?"));
    assert!(has("Change 3 Wells"));
    assert!(has("The plates are read. Continue to the targets."));
}

/// A table of Cq with a column for each experiment, not confirmed yet.
fn by_experiment() -> GuidedQpcr {
    let mut qpcr = swapped_record();
    let guess = QpcrTableAnswer {
        plate: "data/qPCR_by_experiment.csv".into(),
        layout: QpcrTableLayout::PerReplicate,
        columns: ["Group", "Gene", "Exp 1", "Exp 2", "Exp 3"]
            .iter()
            .map(|n| QpcrColumn {
                name: n.to_string(),
                role: match *n {
                    "Group" => QpcrColumnRole::Group,
                    "Gene" => QpcrColumnRole::Target,
                    _ => QpcrColumnRole::Cq,
                },
                target: None,
            })
            .collect(),
        replicates: None,
        confirmed: false,
    };
    qpcr.plates = vec![QpcrPlate {
        id: guess.plate.clone(),
        file: guess.plate.clone(),
        sheet: None,
        layout: QpcrLayout::Table,
        size: None,
        machine: None,
        software: None,
        thresholds: Vec::new(),
        melt_file: None,
        wells: Vec::new(),
        swap: None,
        needs_target: false,
        target_guess: None,
        table: Some(QpcrTable {
            columns: guess
                .columns
                .iter()
                .map(|c| QpcrTableColumn {
                    name: c.name.clone(),
                    first: vec!["Vehicle".into()],
                })
                .collect(),
            lines: 19,
            notes: vec!["comma-separated".into(), "a byte-order mark".into()],
            guess,
        }),
        notes: Vec::new(),
    }];
    qpcr.waiting = vec!["Confirm how qPCR_by_experiment.csv is laid out.".into()];
    qpcr
}

#[test]
fn a_table_with_a_column_for_each_replicate_asks_what_they_are() {
    let qpcr = by_experiment();
    let texts = texts(qpcr, |_| {}, GuidedStepId::Plates, "id:qpcr-replicates-ask");
    let has = |s: &str| texts.iter().any(|t| t.contains(s));
    assert!(has("This file is a table, not a machine’s export."));
    assert!(has("Laid out as") && has("One column per replicate"));
    assert!(has("What are Exp 1, Exp 2 and Exp 3?"));
    assert!(has("Repeat Wells of One Sample") && has("Separate Experiments"));
    assert!(has(
        "No wells read yet: the samples wait for your answers above."
    ));
    assert!(has("Confirm the Columns") && has("Not a Plate"));
    assert!(has("Confirm how qPCR_by_experiment.csv is laid out."));
}

/// A plate with one well far from its two partners.
fn far_well() -> (GuidedQpcr, QpcrFinding) {
    let mut qpcr = swapped_record();
    for p in &mut qpcr.plates {
        p.swap = None;
    }
    let far = QpcrFinding {
        kind: QpcrFindingKind::FarFromAll,
        plate: qpcr.plates[0].id.clone(),
        wells: vec!["C9".into()],
        sample: "Enza_3".into(),
        target: "FKBP5".into(),
        cq: Some(36.41),
        beside: vec![25.2, 26.71],
        value: Some(9.7),
        suggest: true,
        warning: true,
        text: "Plate 1, C9 (Enza_3, FKBP5) is 36.41.".into(),
    };
    qpcr.checks = Some(QpcrChecks {
        sample_wells: 162,
        blanks: 18,
        blanks_with_cq: 1,
        median_spread: Some(0.065),
        findings: vec![far.clone()],
        spreads: vec![QpcrSpread {
            target: "FKBP5".into(),
            sample: "Enza_3".into(),
            sd: 6.08,
            wells: 3,
        }],
        checks: vec![GuidedCheck {
            outcome: GuidedOutcome::Warning,
            text: far.text.clone(),
        }],
    });
    (qpcr, far)
}

#[test]
fn replicates_and_blanks_lists_the_far_well_with_leave_out() {
    let (qpcr, far) = far_well();
    assert_eq!(why(&far), "9.7 cycles or more from both");
    let texts = texts(qpcr, |_| {}, GuidedStepId::WellChecks, "id:qpcr-spread");
    let has = |s: &str| texts.iter().any(|t| t.contains(s));
    assert!(has("162 sample wells and 18 blanks"));
    assert!(has("0.07"), "the median spread rounded half up");
    assert!(has("Wells far from their partners"));
    assert!(has("36.41"));
    assert!(has("its partners: 25.20 and 26.71"));
    assert!(has("Leave out") && has("Suggested"));
    assert!(has("1 warning: look at it, then continue."));
}

fn klk3_and_gapdh() -> Vec<QpcrTarget> {
    vec![
        QpcrTarget {
            target: "KLK3".into(),
            kind: QpcrTargetKind::Interest,
            guessed: true,
            efficiency: QpcrEfficiency::Assumed,
            standards: None,
            wells: 9,
            samples: 3,
        },
        QpcrTarget {
            target: "GAPDH".into(),
            kind: QpcrTargetKind::Reference,
            guessed: true,
            efficiency: QpcrEfficiency::Assumed,
            standards: None,
            wells: 9,
            samples: 3,
        },
    ]
}

#[test]
fn targets_warn_about_one_reference_gene_and_100_percent() {
    let mut qpcr = swapped_record();
    qpcr.targets = klk3_and_gapdh();
    let texts = texts(
        qpcr,
        |g| {
            g.targets = g
                .qpcr
                .as_ref()
                .unwrap()
                .targets
                .iter()
                .map(|t| super::TargetRow {
                    target: t.target.clone(),
                    kind: t.kind,
                    efficiency: super::Efficiency::Assumed,
                    percent: signal(String::new()),
                    source: signal(String::new()),
                })
                .collect();
        },
        GuidedStepId::Targets,
        "text:Save Targets",
    );
    let has = |s: &str| texts.iter().any(|t| t.contains(s));
    assert!(has("KLK3, GAPDH are taken as 100% efficient"));
    assert!(has("Only one reference gene"));
    assert!(has("Gene of interest") && has("Reference gene") && has("Not used"));
    assert!(has("9 wells, 3 samples"));
}

#[test]
fn your_samples_asks_what_one_sample_is() {
    let mut qpcr = swapped_record();
    qpcr.samples = ImageSamples {
        unit: None,
        group_factor: Some("group".into()),
        batch_factor: None,
        rows: ["Veh_1", "Veh_2", "R1881_1"]
            .iter()
            .map(|s| ImageSample {
                sample: s.to_string(),
                fields: 3,
                usable_fields: 3,
                keep: true,
                factors: [(
                    "group".to_string(),
                    s.split('_').next().unwrap().to_string(),
                )]
                .into(),
            })
            .collect(),
        checks: vec!["R1881 has only 1 sample.".into()],
        table: None,
    };
    let texts = texts(
        qpcr,
        |g| {
            let rows = &g.qpcr.as_ref().unwrap().samples;
            g.samples = rows
                .rows
                .iter()
                .map(|r| super::SampleRow {
                    sample: r.sample.clone(),
                    keep: r.keep,
                    group: signal(r.factors["group"].clone()),
                    experiment: signal(String::new()),
                })
                .collect();
        },
        GuidedStepId::Samples,
        "text:Save the Samples",
    );
    let has = |s: &str| texts.iter().any(|t| t.contains(s));
    assert!(has("One sample is"));
    assert!(has("An independent experiment") && has("An animal") && has("A person"));
    assert!(has("3, 3 with a Cq"));
    assert!(has("R1881 has only 1 sample."));
    // Save waits for what one sample is.
    assert!(has("Say what one sample is to continue."));
}

// ---- Phase 2: Reference genes and Compare groups ------------------------

fn gene(name: &str, cq: f64, shifts: &[(&str, f64)], m: Option<f64>) -> QpcrReferenceGene {
    QpcrReferenceGene {
        gene: name.into(),
        mean_cq: Some(cq),
        samples: 9,
        shifts: shifts.iter().map(|(g, s)| (g.to_string(), *s)).collect(),
        m,
        used: true,
        moves: shifts.iter().any(|(_, s)| s.abs() > 0.5),
    }
}

/// The drawing's three steady reference genes, Vehicle the reference.
fn referenced() -> GuidedQpcr {
    let mut qpcr = swapped_record();
    qpcr.references = Some(QpcrReferences {
        genes: vec![
            gene("GAPDH", 18.32, &[("R1881", 0.0), ("Enza", 0.02)], Some(0.31)),
            gene("HPRT1", 24.87, &[("R1881", -0.02), ("Enza", -0.13)], Some(0.27)),
            gene("TBP", 26.07, &[("R1881", 0.02), ("Enza", 0.11)], Some(0.21)),
        ],
        reference_group: Some("Vehicle".into()),
        variation: vec![(2, 0.11)],
        chosen: None,
        checks: vec![GuidedCheck {
            outcome: GuidedOutcome::Pass,
            text: "No reference gene moves against the other two by more than 0.5 cycles between the groups (the largest shift is 0.13).".into(),
        }],
    });
    qpcr
}

#[test]
fn shown_numbers_read_as_the_drawings_print_them() {
    use answer_pages::{fold, p_value, signed};
    assert_eq!(signed(0.0), "+0.00");
    assert_eq!(signed(-0.13), "−0.13");
    assert_eq!(signed(5.005), "+5.01");
    assert_eq!(fold(32.2), "32");
    assert_eq!(fold(4.44), "4.4");
    assert_eq!(fold(0.298), "0.30");
    assert_eq!(fold(1.0), "1.0");
    assert_eq!(p_value(0.00004), "< 0.0001");
    assert_eq!(p_value(0.00093), "0.0009");
    assert_eq!(p_value(0.0412), "0.041");
    assert_eq!(p_value(0.5), "0.50");
}

#[test]
fn reference_genes_says_how_steady_they_are() {
    let r = referenced().references.unwrap();
    assert_eq!(
        answer_pages::references_sentence(&r),
        "Between the groups, none of GAPDH, HPRT1 and TBP moves against the other two by more than 0.13 cycles. All three are used, as their average."
    );
    let mut moving = r.clone();
    moving.genes[1] = gene("HPRT1", 24.87, &[("R1881", 0.62)], Some(0.4));
    assert!(
        answer_pages::references_sentence(&moving).starts_with(
            "HPRT1 moves by +0.62 cycles with R1881 against the other reference genes"
        )
    );
    let mut one = r;
    one.genes.truncate(1);
    assert_eq!(
        answer_pages::references_sentence(&one),
        "GAPDH is the only reference gene: nothing can check it against another."
    );
}

#[test]
fn compare_groups_starts_from_the_samples_table_with_the_reference_first() {
    let mut qpcr = referenced();
    qpcr.samples.group_factor = Some("group".into());
    qpcr.samples.rows = ["R1881_1", "Veh_1", "Enza_1"]
        .iter()
        .map(|s| ImageSample {
            sample: s.to_string(),
            fields: 3,
            usable_fields: 3,
            keep: true,
            factors: [(
                "group".to_string(),
                s.split('_').next().unwrap().replace("Veh", "Vehicle"),
            )]
            .into(),
        })
        .collect();
    let a = analysis(&qpcr);
    let requests = super::answer::compare_requests(&a, super::answer::comparison(&a));
    assert!(matches!(&requests[0], QuickRequest::Load { file, .. } if file == QPCR_SAMPLES));
    let QuickRequest::QpcrCompare { settings, .. } = &requests[1] else {
        panic!("the tests second");
    };
    assert_eq!(settings.comparison.reference.as_deref(), Some("Vehicle"));
    assert_eq!(settings.group_levels, ["Vehicle", "R1881", "Enza"]);
    let QuickRequest::Plot { plot, settings, .. } = &requests[2] else {
        panic!("a figure");
    };
    assert_eq!(*plot, QuickPlot::QpcrByGroup);
    assert_eq!(settings.groups.len(), 3);
    assert_eq!(
        settings.qpcr.as_ref().and_then(|q| q.tests.as_deref()),
        Some(super::answer::FOLD_CHANGES)
    );
    // The warnings that stay come first, then R's, then the wells left out.
    let checks = sandhill_daemon::quick::step_kept::compare_checks(
        &a,
        vec![GuidedCheck {
            outcome: GuidedOutcome::Pass,
            text: "3 samples in each group.".into(),
        }],
    );
    assert!(checks[0].text.starts_with("Efficiency is taken as 100%") || qpcr.targets.is_empty());
    assert_eq!(checks.last().unwrap().text, "3 samples in each group.");
}

/// The record with these samples, each in one well and in its group, which
/// is what its name starts with unless it is written behind a colon. One in
/// brackets is left out.
fn in_groups(samples: [&str; 6]) -> GuidedQpcr {
    let mut qpcr = referenced();
    qpcr.samples.group_factor = Some("group".into());
    qpcr.plates.truncate(1);
    qpcr.plates[0].wells.clear();
    qpcr.samples.rows.clear();
    for (i, said) in samples.iter().enumerate() {
        let said = said.trim_matches(['(', ')']);
        let (name, group) = said.split_once(':').unwrap_or_else(|| {
            let group = said.split_once('_').unwrap().0;
            (said, group)
        });
        let at = format!("A{}", i + 1);
        qpcr.plates[0]
            .wells
            .push(well(&at, name, "KLK3", Some(25.0)));
        qpcr.samples.rows.push(ImageSample {
            sample: name.into(),
            fields: 1,
            usable_fields: 1,
            keep: !samples[i].starts_with('('),
            factors: [("group".to_string(), group.to_string())].into(),
        });
    }
    qpcr
}

const PICKED: [&str; 6] = [
    "Vehicle_1",
    "Vehicle_2",
    "R1881_1",
    "R1881_2",
    "Enza_1",
    "Enza_2",
];

/// Enza picked in Change…, with a pair against it and one without it, and
/// compared; then the samples are called `now`.
fn picked_then(now: [&str; 6]) -> GuidedAnalysis {
    let before = in_groups(PICKED);
    let picked = ImageComparison {
        reference: Some("Enza".into()),
        pairs: vec![
            ["Enza".into(), "R1881".into()],
            ["R1881".into(), "Vehicle".into()],
        ],
        ..ImageComparison::default()
    };
    let ran = super::answer::compare_requests(&analysis(&before), picked);
    let mut qpcr = in_groups(now);
    qpcr.compared = before.bench_samples();
    let mut a = analysis(&qpcr);
    let step = a.steps.iter_mut();
    let step = step.filter(|step| step.id == GuidedStepId::CompareGroups);
    step.for_each(|step| {
        step.requests = ran.clone();
        step.status = GuidedStatus::OutOfDate;
    });
    a
}

/// What Compare groups asks next, and what its page says of its control.
fn next_against(a: &GuidedAnalysis) -> (Vec<String>, Vec<[String; 2]>, Option<String>) {
    let next = super::answer::compare_requests(a, super::answer::comparison(a));
    let QuickRequest::QpcrCompare { settings, .. } = &next[1] else {
        panic!("the tests second");
    };
    let control = settings.comparison.reference.clone().unwrap();
    assert_eq!(settings.group_levels.first(), Some(&control));
    let qpcr = a.qpcr.as_deref().unwrap();
    let samples = qpcr.bench_samples();
    let said = control_moved(&qpcr.compared, &samples, "Enza", &control);
    (
        settings.group_levels.clone(),
        settings.comparison.pairs.clone(),
        said,
    )
}

/// The reference group picked in Change… and the pairs picked follow
/// another name of their group, whether the group was typed or the samples
/// were (Juanjose, 2026-12-26).
#[test]
fn a_reference_group_picked_follows_its_new_name_with_its_pairs() {
    let typed = [
        "Vehicle_1",
        "Vehicle_2",
        "R1881_1",
        "R1881_2",
        "Enza_1:MDV3100",
        "Enza_2:MDV3100",
    ];
    let named = [
        "Vehicle_1",
        "Vehicle_2",
        "R1881_1",
        "R1881_2",
        "MDV3100_1",
        "MDV3100_2",
    ];
    for now in [typed, named] {
        let (levels, pairs, said) = next_against(&picked_then(now));
        assert_eq!(levels, ["MDV3100", "Vehicle", "R1881"]);
        assert_eq!(pairs, [["MDV3100", "R1881"], ["R1881", "Vehicle"]]);
        let words = "Enza, the control group, is called MDV3100 now.";
        assert_eq!(said.as_deref(), Some(words));
    }
    let (levels, pairs, said) = next_against(&picked_then(PICKED));
    assert_eq!((levels[0].as_str(), pairs.len(), said), ("Enza", 2, None));
}

/// Only a reference group that is really gone gives way to Reference genes'
/// guess, and the page says so. One whose name other samples have now stays
/// by its name, and the page says that too (Juanjose, 2026-12-26).
#[test]
fn a_reference_group_that_is_gone_gives_way_to_the_guess_in_words() {
    let left_out = [
        "Vehicle_1",
        "Vehicle_2",
        "R1881_1",
        "R1881_2",
        "(Enza_1)",
        "(Enza_2)",
    ];
    let split = [
        "Vehicle_1",
        "Vehicle_2",
        "R1881_1",
        "R1881_2",
        "Enza_1:Low",
        "Enza_2:High",
    ];
    let joined = [
        "Vehicle_1",
        "Vehicle_2",
        "R1881_1",
        "R1881_2",
        "Enza_1:R1881",
        "Enza_2:R1881",
    ];
    for now in [left_out, split, joined] {
        let (levels, _, said) = next_against(&picked_then(now));
        assert_eq!(levels[0], "Vehicle");
        assert_eq!(
            said.as_deref(),
            Some(
                "Enza, the control group before, is not a group any more: the groups are compared with Vehicle."
            )
        );
    }
    let swapped = [
        "Vehicle_1",
        "Vehicle_2",
        "R1881_1:Enza",
        "R1881_2:Enza",
        "Enza_1:R1881",
        "Enza_2:R1881",
    ];
    let (levels, _, said) = next_against(&picked_then(swapped));
    assert_eq!(levels[0], "Enza");
    let said = said.unwrap();
    assert!(
        said.contains("still Enza") && said.contains("in R1881"),
        "{said}"
    );

    // An analysis made before knew no wells of its groups: the guess.
    let named = [
        "Vehicle_1",
        "Vehicle_2",
        "R1881_1",
        "R1881_2",
        "MDV3100_1",
        "MDV3100_2",
    ];
    let mut older = picked_then(named);
    older.qpcr.as_mut().unwrap().compared.clear();
    let (levels, _, said) = next_against(&older);
    assert_eq!(levels, ["Vehicle", "R1881", "MDV3100"]);
    assert!(said.unwrap().contains("compared with Vehicle"));
}

/// Compare groups before it is run again: against which group it will be,
/// not which one it was.
#[test]
fn compare_groups_says_its_controls_new_name_before_it_runs_again() {
    let named = [
        "Vehicle_1",
        "Vehicle_2",
        "R1881_1",
        "R1881_2",
        "MDV3100_1",
        "MDV3100_2",
    ];
    let qpcr = *picked_then(named).qpcr.unwrap();
    let texts = texts_with(
        qpcr,
        |_| {},
        |a| {
            let step = a.steps.iter_mut();
            let mut step = step.filter(|s| s.id == GuidedStepId::CompareGroups);
            let step = step.next().unwrap();
            let named = [
                "Vehicle_1",
                "Vehicle_2",
                "R1881_1",
                "R1881_2",
                "MDV3100_1",
                "MDV3100_2",
            ];
            let kept = picked_then(named).steps;
            let mut kept = kept.into_iter().filter(|s| s.id == step.id);
            *step = kept.next().unwrap();
            step.facts = serde_json::json!({"reference": "Enza", "rows": []});
        },
        GuidedStepId::CompareGroups,
        "text:Enza, the control group, is called MDV3100 now.",
    );
    let has = |s: &str| texts.iter().any(|t| t.contains(s));
    assert!(!has("against Enza") && !has("than Enza"), "{texts:?}");
    assert!(has("MDV3100"));
}

#[test]
fn reference_genes_page_shows_each_gene_with_its_tick() {
    let texts = texts(
        referenced(),
        |_| {},
        GuidedStepId::ReferenceGenes,
        "id:qpcr-reference-2",
    );
    let has = |s: &str| texts.iter().any(|t| t.contains(s));
    assert!(has("Reference genes"));
    assert!(has("Shift with R1881") && has("Shift with Enza"));
    assert!(has("Stability (M)") && has("0.31") && has("−0.13"));
    assert!(has("3 reference genes in use."));
    assert!(has("What this guards against"));
    assert!(has("With only one reference gene"));
    assert!(has("Draw the Figures"));
}

/// geNorm's stability compares three genes or more: with one or two its
/// figure isn't asked for, which would fail the run and lose the other
/// figure, and the page says why (Juanjose, 2026-12-22).
#[test]
fn reference_genes_asks_only_for_the_figures_it_can_draw() {
    let figures = |qpcr: &GuidedQpcr| -> Vec<QuickPlot> {
        super::answer::reference_requests(&analysis(qpcr))
            .iter()
            .filter_map(|request| match request {
                QuickRequest::Plot { plot, .. } => Some(*plot),
                _ => None,
            })
            .collect()
    };
    let three = referenced();
    let both = [QuickPlot::QpcrReferenceCq, QuickPlot::QpcrStability];
    assert_eq!(figures(&three), both);
    for (genes, m, here, look) in [
        (1, None, "there is one here.", "One gene alone can’t tell"),
        // With two, M is the spread of their difference.
        (
            2,
            Some(0.31),
            "there are two here.",
            "In the figure, a group",
        ),
    ] {
        let mut qpcr = three.clone();
        let references = &mut qpcr.references.as_mut().unwrap().genes;
        references.truncate(genes);
        references.iter_mut().for_each(|gene| gene.m = m);
        assert_eq!(figures(&qpcr), [QuickPlot::QpcrReferenceCq], "{genes}");
        let page = |edit: fn(&mut GuidedAnalysis)| {
            texts_with(
                qpcr.clone(),
                |_| {},
                edit,
                GuidedStepId::ReferenceGenes,
                "id:qpcr-reference-0",
            )
        };
        let shown = page(|_| {});
        let has = |s: &str| shown.iter().any(|t| t.contains(s));
        assert!(has(here), "{shown:?}");
        assert!(has("Draw the Figure") && !has("Draw the Figures"));
        assert!(has(look) && !has("the left figure"), "{shown:?}");
        // Drawn while there were three, and still on the page.
        let earlier = page(|analysis| {
            analysis
                .steps
                .iter_mut()
                .find(|step| step.id == GuidedStepId::ReferenceGenes)
                .unwrap()
                .figures = vec![GuidedFigure {
                file: "results/figures/reference-genes-stability.png".into(),
                label: "Stability".into(),
                plot: Some(QuickPlot::QpcrStability),
                table: None,
            }];
        });
        assert!(!earlier.iter().any(|t| t.contains("skipped because")));
    }
}

#[test]
fn compare_groups_shows_the_table_and_its_warning() {
    let mut qpcr = referenced();
    qpcr.targets = ["KLK3", "GAPDH"]
        .iter()
        .map(|t| QpcrTarget {
            target: t.to_string(),
            kind: if *t == "GAPDH" {
                QpcrTargetKind::Reference
            } else {
                QpcrTargetKind::Interest
            },
            guessed: false,
            efficiency: QpcrEfficiency::Assumed,
            standards: None,
            wells: 9,
            samples: 3,
        })
        .collect();
    let texts = texts_with(
        qpcr,
        |_| {},
        |a| {
            let step = a
                .steps
                .iter_mut()
                .find(|s| s.id == GuidedStepId::CompareGroups)
                .unwrap();
            step.status = GuidedStatus::Warning;
            step.requests = vec![QuickRequest::Load {
                file: QPCR_SAMPLES.into(),
                sheet: None,
                name: "qpcr_samples".into(),
            }];
            step.sentence =
                Some("KLK3 is 32 times Vehicle with R1881 (95% interval 25 to 42).".into());
            step.checks = vec![GuidedCheck {
                outcome: GuidedOutcome::Warning,
                text: "Efficiency is taken as 100% for every target: each cycle doubles the DNA."
                    .into(),
            }];
            step.facts = serde_json::json!({
                "reference": "Vehicle",
                "levels": ["Vehicle", "R1881", "Enza"],
                "rows": [
                    {"target": "KLK3", "comparison": "R1881 against Vehicle", "doublings": 5.01, "test": "ANOVA, Dunnett",
                     "fold_change": 32.2, "fold_low": 25.1, "fold_high": 41.6, "p": 0.00001, "p_adjusted": 0.00004},
                    {"target": "KLK3", "comparison": "Enza against Vehicle", "doublings": 2.15, "test": "ANOVA, Dunnett",
                     "fold_change": 4.44, "fold_low": 3.4, "fold_high": 5.7, "p": 0.00093, "p_adjusted": 0.00093}
                ],
                "explore_file": "relative-expression.tsv"
            });
        },
        GuidedStepId::CompareGroups,
        "id:qpcr-fold-1",
    );
    let has = |s: &str| texts.iter().any(|t| t.contains(s));
    assert!(has("KLK3 is 32 times Vehicle with R1881"));
    assert!(has("R1881 against Vehicle") && has("+5.01") && has("25 to 42"));
    assert!(has("< 0.0001") && has("0.0009"));
    assert!(has("100% for every target") && has("From my standards") && has("Typed in"));
    assert!(has("No dilution series was on these plates."));
    // The engine's column names and Explore This Table (`p2-qpcr-compare`).
    assert!(has("p (Dunnett’s)") && has("p, 2 comparisons (Holm’s)"));
    assert!(has("Explore This Table"));
    assert!(has(
        "1 target compared across 3 groups. 1 warning: the efficiency is assumed."
    ));
    assert!(has("Change…"));
}

/// Holm's stands over the last column only where it adjusted something: more
/// than one p-value, and what it counted (Juanjose, 2026-12-27).
#[test]
fn holms_is_named_only_where_it_was_used() {
    let row = |target: &str, p: Option<f64>, adjusted: Option<f64>| serde_json::json!({"target": target, "test": "Welch's t-test", "p": p, "p_adjusted": adjusted});
    let (a, b) = (Some(0.01), Some(0.02));
    for (rows, want) in [
        (vec![row("KLK3", a, a)], "p, 1 target"),
        (
            vec![row("KLK3", a, b), row("KLK3", a, b)],
            "p, 2 comparisons (Holm’s)",
        ),
        (
            vec![row("KLK3", a, b), row("TMPRSS2", a, b)],
            "p, 2 targets (Holm’s)",
        ),
        // One of the two has no test; or no adjustment was asked for.
        (
            vec![row("KLK3", a, a), row("TMPRSS2", None, None)],
            "p, 2 targets",
        ),
        (
            vec![row("KLK3", a, None), row("TMPRSS2", a, None)],
            "p, 2 targets",
        ),
    ] {
        let facts = serde_json::json!({ "rows": rows });
        let heads = super::answer_pages::p_heads(Some(&facts), ("target", "targets"));
        assert_eq!(heads, ("p".to_string(), want.to_string()));
    }
}

/// Every column of Compare groups' table can be scrolled to, and every
/// target, comparison and heading is whole on one line (Juanjose,
/// 2026-12-23): long comparisons ended in "…", and beside the AI the last
/// columns were cut off.
#[test]
fn compare_groups_table_shows_every_column_and_every_name_whole() {
    fn compared(a: &mut GuidedAnalysis, target: &str, first: &str, second: &str) {
        let mut steps = a.steps.iter_mut();
        let step = steps.find(|s| s.id == GuidedStepId::CompareGroups).unwrap();
        step.status = GuidedStatus::Done;
        step.requests = vec![QuickRequest::Load {
            file: QPCR_SAMPLES.into(),
            sheet: None,
            name: "qpcr_samples".into(),
        }];
        step.facts = serde_json::json!({
            "reference": "Vehicle",
            "rows": [
                {"target": target, "comparison": first, "doublings": 5.01, "test": "ANOVA, Dunnett",
                 "fold_change": 32.2, "fold_low": 25.1, "fold_high": 41.6, "p": 0.002, "p_adjusted": 0.004},
                {"target": target, "comparison": second, "doublings": 2.15, "test": "ANOVA, Dunnett",
                 "fold_change": 4.44, "fold_low": 3.4, "fold_high": 5.7, "p": 0.0301, "p_adjusted": 0.0602}
            ],
        });
    }
    type Edit = fn(&mut GuidedAnalysis);
    let headings = "Target | Comparison | Doublings | Fold change | 95% interval | p (Dunnett’s) | p, 2 comparisons (Holm’s)";
    let drawn: Edit = |a| compared(a, "KLK3", "R1881 against Vehicle", "Enza against Vehicle");
    let long: Edit = |a| {
        compared(
            a,
            "TMPRSS2-ERG fusion, exon 1 to 4",
            "R1881 1 nM + enzalutamide 10 µM against Vehicle (0.1% ethanol)",
            "R1881 1 nM against Vehicle (0.1% ethanol)",
        );
    };
    for (edit, lines) in [
        (
            drawn,
            [
                headings,
                "KLK3 | R1881 against Vehicle | +5.01 | 32 | 25 to 42 | 0.0020 | 0.0040",
                "KLK3 | Enza against Vehicle | +2.15 | 4.4 | 3.4 to 5.7 | 0.030 | 0.060",
            ],
        ),
        (
            long,
            [
                headings,
                "TMPRSS2-ERG fusion, exon 1 to 4 | R1881 1 nM + enzalutamide 10 µM against Vehicle (0.1% ethanol) | +5.01 | 32 | 25 to 42 | 0.0020 | 0.0040",
                "TMPRSS2-ERG fusion, exon 1 to 4 | R1881 1 nM against Vehicle (0.1% ethanol) | +2.15 | 4.4 | 3.4 to 5.7 | 0.030 | 0.060",
            ],
        ),
    ] {
        let words = whole_tables::of_comparisons("qpcr-fold", &lines);
        for room in [crate::quick::guided::view::step_beside_ai(1650.0), 760.0] {
            let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
            *SHOW.lock().unwrap() = Some((referenced(), |_| {}, edit, GuidedStepId::CompareGroups));
            *ROOM.lock().unwrap() = Some((room, words.clone()));
            let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Shown>());
            config.environment.os = nsh_core::platform::Os::MacOs;
            config.viewport = nsh_core::geometry::size(px(1650.), px(1400.));
            let mut app = crate::quick::guided::fading_tables::start(config);
            let ready = app.wait_for_within("id:qpcr-fold", std::time::Duration::from_secs(5));
            *ROOM.lock().unwrap() = None;
            ready.unwrap();
            whole_tables::check(&mut app, &words);
        }
    }
}

/// The step drawn, then the table around `inside` copied whole.
fn copied_table(
    qpcr: GuidedQpcr,
    set: fn(&mut QpcrGuide),
    step: GuidedStepId,
    inside: &str,
) -> Vec<String> {
    let (_one, mut app) = shown_app(qpcr, set, step, inside);
    crate::quick::guided::copying::whole_table(&mut app, inside)
}

/// Juanjose, 2026-12-16: a step's table copies with its column names and a
/// cell under each, also where a cell shows a tick, a field or buttons.
#[test]
fn the_tables_copy_a_cell_under_each_column_name() {
    assert_eq!(
        copied_table(
            swapped_record(),
            |_| {},
            GuidedStepId::Plates,
            "text:Read as"
        ),
        [
            "File | Read as | Wells | The Target column holds | Target on this plate",
            "KLK3 -  Quantification Cq Results.xlsx | CFX, Cq Results | 9 | 3 sample names | KLK3",
            "GAPDH -  Quantification Cq Results.xlsx | CFX, Cq Results | 9 | 3 sample names | GAPDH",
        ]
    );
    // The page's "−0.13" copies as the number Excel and Prism read.
    let references = copied_table(
        referenced(),
        |_| {},
        GuidedStepId::ReferenceGenes,
        "id:qpcr-reference-0",
    );
    assert_eq!(
        references[..3],
        [
            "Reference gene | Mean Cq | Shift with R1881 | Shift with Enza | Stability (M) | Use",
            "GAPDH | 18.32 | +0.00 | +0.02 | 0.31 | Yes",
            "HPRT1 | 24.87 | -0.02 | -0.13 | 0.27 | Yes",
        ]
    );
    let samples = |g: &mut QpcrGuide| {
        g.samples = [
            ("Veh_1", true, "Veh", ""),
            ("R1881_1", false, "R1881", "day 2"),
        ]
        .into_iter()
        .map(|(sample, keep, group, experiment)| super::SampleRow {
            sample: sample.into(),
            keep,
            group: signal(group.into()),
            experiment: signal(experiment.into()),
        })
        .collect();
    };
    assert_eq!(
        copied_table(
            swapped_record(),
            samples,
            GuidedStepId::Samples,
            "text:Veh_1"
        ),
        [
            "Keep | Sample | Wells | Group | Experiment",
            "Yes | Veh_1 |  | Veh | ",
            "No | R1881_1 |  | R1881 | day 2",
        ]
    );
    let targets = |g: &mut QpcrGuide| {
        g.targets = [
            ("KLK3", QpcrTargetKind::Interest, super::Efficiency::Assumed),
            ("GAPDH", QpcrTargetKind::Reference, super::Efficiency::Typed),
        ]
        .into_iter()
        .map(|(target, kind, efficiency)| super::TargetRow {
            target: target.into(),
            kind,
            efficiency,
            percent: signal("95".into()),
            source: signal(String::new()),
        })
        .collect();
    };
    assert_eq!(
        copied_table(
            swapped_record(),
            targets,
            GuidedStepId::Targets,
            "text:Measured in"
        ),
        [
            "Target | It is | Measured in | Efficiency",
            "KLK3 | Gene of interest |  | 100%",
            "GAPDH | Reference gene |  | 95%",
        ]
    );
}

/// At the window's first size every step's table is wider than its page,
/// and scrolls to its last column (Juanjose, 2026-12-23): what a target's
/// efficiency is, a sample's experiment, Leave out and Use were past the
/// edge, with no way there.
#[test]
fn every_steps_table_scrolls_to_its_last_column() {
    use GuidedStepId as Id;
    for (qpcr, step, table) in [
        (swapped_record(), Id::Plates, "id:qpcr-files"),
        (calibrated(), Id::Plates, "id:qpcr-calibrated"),
        (swapped_record(), Id::Targets, "id:qpcr-targets"),
        (swapped_record(), Id::Samples, "id:qpcr-samples"),
        (far_well().0, Id::WellChecks, "id:qpcr-findings"),
        (referenced(), Id::ReferenceGenes, "id:qpcr-references"),
    ] {
        at_the_last_column(qpcr, |_| {}, step, table);
    }
}

/// `table` in a window of the first size, scrolled to its last column.
fn at_the_last_column(
    qpcr: GuidedQpcr,
    set: fn(&mut QpcrGuide),
    step: GuidedStepId,
    table: &str,
) -> nsh_testing::Headless {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    *SHOW.lock().unwrap() = Some((qpcr, set, |_| {}, step));
    let room =
        crate::quick::guided::view::step_beside_ai(crate::quick::guided::view::NOTES_BESIDE_AI);
    *ROOM.lock().unwrap() = Some((room, Vec::new()));
    let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Shown>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(1470.), px(2000.));
    let mut app = crate::quick::guided::fading_tables::start(config);
    let ready = app.wait_for_within(table, std::time::Duration::from_secs(5));
    *ROOM.lock().unwrap() = None;
    ready.unwrap();
    crate::quick::guided::fading_tables::goes_on(&mut app, table);
    app
}

/// Leave out is pressed with the table scrolled to its last column: the
/// question and its reason are in sight there, beside the buttons.
#[test]
fn leaving_a_well_out_is_asked_where_the_last_column_shows() {
    let app = at_the_last_column(
        far_well().0,
        |g| {
            let plate = g.qpcr.as_ref().unwrap().plates[0].id.clone();
            g.leave_out = Some((plate, "C9".into(), signal("A pipetting slip".into())));
        },
        GuidedStepId::WellChecks,
        "id:qpcr-findings",
    );
    let screen = app.screen();
    let of = |view: &str| screen.layout(view).unwrap().unwrap().bounds;
    let confirm = of("id:qpcr-leave-out-confirm");
    let end = confirm.origin.x + confirm.size.width;
    let room = px(crate::quick::guided::view::step_beside_ai(
        crate::quick::guided::view::NOTES_BESIDE_AI,
    ));
    assert!(end <= room, "Leave Out ends at {end:?} of {room:?}");
    for view in ["id:qpcr-leave-out-question", "id:qpcr-leave-out-reason"] {
        let start = of(view).origin.x;
        assert!(start >= px(0.0), "{view} starts at {start:?}");
    }
}

/// Targets in the Guide itself, in a narrow window: what a press
/// redraws is what it redraws in the app.
#[component]
fn AtTargets() -> impl IntoElement {
    let mut qpcr = swapped_record();
    qpcr.targets = klk3_and_gapdh();
    let mut analysis = analysis(&qpcr);
    for step in &mut analysis.steps {
        if step.id == GuidedStepId::Plates {
            step.status = GuidedStatus::Done;
        }
    }
    let wb = crate::workbench::Workbench::new("local".into());
    wb.layout.window.set((800.0, 900.0));
    wb.guide.qpcr.set(QpcrGuide {
        targets: super::run::target_rows(&qpcr),
        qpcr: Some(qpcr),
        ..QpcrGuide::default()
    });
    wb.quick.set(Some(crate::quick::Quick {
        analysis: Some(analysis),
        step_open: Some(GuidedStepId::Targets),
        inputs: Some(crate::quick::Inputs::new()),
        ..crate::quick::Quick::default()
    }));
    // The Guide drawn a second time in the turn of a change, as when the
    // record is read again after a save.
    let again = wb.clone();
    effect(move || {
        again.guide.qpcr.with(|_| ());
        untracked(|| again.guide.links.update(|_| {}));
    });
    view()
        .size_full()
        .child(crate::quick::guided::view::guided(&wb))
}

/// The efficiency is the last column: a press there draws the page again,
/// and the table stays where it was scrolled, with the field that the press
/// opened.
#[test]
fn a_table_scrolled_to_its_last_column_stays_there_when_pressed() {
    let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<AtTargets>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(800.), px(900.));
    let mut app = crate::quick::guided::fading_tables::start(config);
    let table = "id:qpcr-targets";
    crate::quick::guided::fading_tables::goes_on(&mut app, table);
    app.press("id:qpcr-targets >> text:Typed in >> nth=0")
        .unwrap();
    app.wait_for("id:qpcr-percent-0").unwrap();
    assert_eq!(
        crate::quick::guided::fading_tables::edges(&app, table),
        (1.0, 0.0)
    );
}

/// Every step's table, whole at every Interface size with long names
/// (Juanjose, 2026-12-26).
#[test]
fn every_steps_table_cuts_nothing_at_any_size() {
    use GuidedStepId as Id;
    const TARGET: &str = "KLK3 exon 2–3";
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let whole =
        |qpcr: &dyn Fn() -> GuidedQpcr, set: fn(&mut QpcrGuide), step: Id, tables: &[&str]| {
            whole_tables::nothing_cut(tables, || {
                *SHOW.lock().unwrap() = Some((qpcr(), set, |_| {}, step));
                let mut config =
                    nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Shown>());
                config.environment.os = nsh_core::platform::Os::MacOs;
                config.viewport = nsh_core::geometry::size(px(1200.), px(2000.));
                config
            });
        };
    let plates = || {
        let mut q = calibrated();
        q.calibration[0].target = TARGET.into();
        for (shared, sample) in q.calibration[0].shared.iter_mut().zip(whole_tables::LONG) {
            shared.sample = sample.into();
        }
        for plate in &mut q.plates {
            plate.target_guess = Some(TARGET.into());
        }
        q
    };
    let nothing: fn(&mut QpcrGuide) = |_| {};
    whole(
        &plates,
        nothing,
        Id::Plates,
        &["id:qpcr-files", "id:qpcr-calibrated"],
    );
    let table = || {
        let mut q = by_experiment();
        let plate = &mut q.plates[0];
        let table = plate.table.as_mut().unwrap();
        table.guess.columns[0].name = "Treatment and time point".into();
        table.columns[0].name = "Treatment and time point".into();
        plate.wells = (whole_tables::LONG.iter())
            .map(|sample| well("row 118, Exp 3", sample, TARGET, Some(36.41)))
            .collect();
        q
    };
    let read = ["id:qpcr-table-columns", "id:qpcr-first-wells"];
    whole(&table, nothing, Id::Plates, &read);
    let targets = || {
        let mut q = swapped_record();
        q.targets = klk3_and_gapdh();
        q.targets[0].target = TARGET.into();
        (q.targets[0].wells, q.targets[0].samples) = (384, 128);
        q.targets[0].standards = Some(sandhill_proto::QpcrStandardFit {
            slope: -3.36,
            intercept: 38.1,
            efficiency: 98.4,
            low: Some(95.1),
            high: Some(101.9),
            r2: 0.998,
            steps: 5,
            logs: 4.0,
            wells: 15,
        });
        q
    };
    let rows: fn(&mut QpcrGuide) = |g| {
        g.targets = super::run::target_rows(g.qpcr.as_ref().unwrap());
        g.targets[0].efficiency = super::Efficiency::Typed;
        g.targets[0].percent = signal("98.4".into());
        g.targets[0].source = signal("a dilution series of 2026-11-02, plate 4".into());
    };
    whole(&targets, rows, Id::Targets, &["id:qpcr-targets"]);
    let samples: fn(&mut QpcrGuide) = |g| {
        g.samples = (whole_tables::LONG.iter())
            .map(|sample| super::SampleRow {
                sample: sample.to_string(),
                keep: true,
                group: signal("R1881 1 nM + enzalutamide 10 µM".into()),
                experiment: signal("2026-11-20, passage 14".into()),
            })
            .collect();
    };
    whole(&swapped_record, samples, Id::Samples, &["id:qpcr-samples"]);
    let wells = || {
        let mut q = far_well().0;
        let plate = q.plates[0].id.clone();
        let findings = &mut q.checks.as_mut().unwrap().findings;
        for finding in findings.iter_mut() {
            finding.sample = whole_tables::LONG[0].into();
            finding.target = TARGET.into();
        }
        let mut left = findings[0].clone();
        left.wells = vec!["C10".into()];
        findings.push(left);
        q.left_out = vec![sandhill_proto::QpcrLeftOut {
            plate,
            well: "C10".into(),
            reason: "a pipetting slip, seen at the bench".into(),
        }];
        q
    };
    whole(&wells, nothing, Id::WellChecks, &["id:qpcr-findings"]);
    let references = || {
        let mut q = referenced();
        for gene in &mut q.references.as_mut().unwrap().genes {
            gene.shifts[1].0 = "R1881 1 nM + enzalutamide 10 µM".into();
        }
        q
    };
    whole(
        &references,
        nothing,
        Id::ReferenceGenes,
        &["id:qpcr-references"],
    );
}

#[test]
fn failed_standards_need_a_choice_in_targets() {
    let mut qpcr = swapped_record();
    qpcr.targets = klk3_and_gapdh();
    qpcr.targets[0].efficiency = QpcrEfficiency::Standards;
    qpcr.targets[0].standards = Some(sandhill_proto::QpcrStandardFit {
        slope: -0.1,
        intercept: 23.,
        efficiency: 1e6,
        r2: 1.,
        low: None,
        high: None,
        logs: 2.,
        steps: 3,
        wells: 3,
    });
    let words = texts(
        qpcr,
        |g| g.targets = super::run::target_rows(g.qpcr.as_ref().unwrap()),
        GuidedStepId::Targets,
        "text:Save Targets",
    );
    for phrase in [
        "no usable efficiency",
        "Choose an efficiency",
        "repeat the dilution series",
    ] {
        assert!(
            words.iter().any(|t| t.contains(phrase)),
            "{phrase}: {words:?}"
        );
    }
    assert!(!words.iter().any(|t| t == "From the standards"));
}
