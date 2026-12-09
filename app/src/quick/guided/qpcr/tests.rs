//! The RT-qPCR pages without a window: the words they make, Paste a
//! Layout's reading, and each page drawn from a made-up record as the
//! drawings show it (`docs/design/ui/western-qpcr/`).

use nsh_core::prelude::*;
use sandhill_proto::*;

use super::pages::{self, Page, parse_layout, selection_line, why};
use super::{Asking, QpcrGuide};
use crate::quick::guided::images::view::Do;

#[test]
fn a_selection_reads_as_a_run_or_a_list() {
    let w = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    assert_eq!(selection_line(&w(&["D5", "D6", "D7"])), "D5–D7 · 3 wells");
    assert_eq!(selection_line(&w(&["A9", "B9", "C9"])), "A9–C9 · 3 wells");
    assert_eq!(selection_line(&w(&["A1", "B5"])), "A1, B5 · 2 wells");
    assert_eq!(selection_line(&w(&["C9"])), "C9 · 1 well");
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
type Shows = (GuidedQpcr, fn(&mut QpcrGuide), GuidedStepId);
static SHOW: std::sync::Mutex<Option<Shows>> = std::sync::Mutex::new(None);
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[component]
fn Shown() -> impl IntoElement {
    let (qpcr, set, step) = SHOW.lock().unwrap().clone().unwrap();
    let analysis = analysis(&qpcr);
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
    let page = Page {
        analysis: &analysis,
        qpcr: &qpcr,
        g: &g,
        wide: true,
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
        _ => (pages::wells_body(&page, &d), pages::wells_footer(&page, &d)),
    };
    view().child(body).child(footer)
}

fn texts(qpcr: GuidedQpcr, set: fn(&mut QpcrGuide), step: GuidedStepId, wait: &str) -> Vec<String> {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    *SHOW.lock().unwrap() = Some((qpcr, set, step));
    let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Shown>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(1500.), px(1000.));
    let mut app = nsh_testing::Headless::start(config).unwrap();
    app.wait_for_within(wait, std::time::Duration::from_secs(5))
        .unwrap();
    app.screen().texts().iter().map(|t| t.to_string()).collect()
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

#[test]
fn a_table_with_a_column_for_each_replicate_asks_what_they_are() {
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

#[test]
fn replicates_and_blanks_lists_the_far_well_with_leave_out() {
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

#[test]
fn targets_warn_about_one_reference_gene_and_100_percent() {
    let mut qpcr = swapped_record();
    qpcr.targets = vec![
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
    ];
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
