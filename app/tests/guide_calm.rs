//! The calmer step page (Juanjose, 2026-12-14, Q1335–Q1340,
//! `docs/design/guide-calm-plan.md`) on nsh's headless driver: a Bulk
//! RNA-seq analysis whose Find changed genes ran, with made-up human
//! results, a warning and two passed checks.
//!
//! A finished step folds its explanation under About this step; its
//! warning is written whole and the footer names it; the passed checks are
//! one line that opens them; the tables are one line of buttons named for
//! them, with no "Open Table"; Your samples says its groups in one line.
//!
//! Against a test-owned sandhilld and a temporary home with IRkernel. R's
//! installed libraries are only read. Skips (with a message) unless
//! sandhilld is built and R has IRkernel. A file of its own, so its `HOME`
//! is its own process's.

#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sandhill_proto::{
    Call, GuidedAnalysis, GuidedCheck, GuidedFigure, GuidedKind, GuidedLanguage, GuidedOutcome,
    GuidedStatus, GuidedStepId, Known, QuickCard, QuickCardTable, QuickComparison,
    QuickDifferentialInfo, QuickPlot, QuickRequest, QuickSettings, QuickTableKind,
};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::recovery;

const TABLE: &str = "counts_deseq2_trt_vs_ctrl";
const FIGURE: &str = "results/figures/find-changed-genes-volcano-trt-vs-ctrl.png";
const WARNING: &str =
    "trt_3 has a third of the median library, so its counts are less sure than the others'.";
const PASSES: [&str; 2] = ["The counts are whole numbers.", "Each group has 3 samples."];

/// R's path, when it has IRkernel.
fn r_with_irkernel(home: &Path) -> Option<PathBuf> {
    let check = "if (nzchar(system.file(package = 'IRkernel'))) cat(file.path(R.home('bin'), 'R'))";
    let output = support::interpreter_probe("Rscript", &["--vanilla", "-e", check], home)?;
    let r = PathBuf::from(String::from_utf8(output.stdout).ok()?.trim());
    r.is_absolute().then_some(r)
}

/// Made-up human results: 200 genes, 20 higher and 20 lower.
fn results() -> String {
    let mut text = String::from("gene_id,gene_symbol,baseMean,log2FoldChange,padj\n");
    for i in 0..200 {
        let (lfc, padj) = match i {
            0..20 => (2.0 + f64::from(i) / 10.0, 1e-8),
            20..40 => (-1.5, 1e-5),
            _ => (0.0, 0.6),
        };
        text.push_str(&format!(
            "ENSG{:011},GENE{i},{},{lfc},{padj}\n",
            i + 1,
            100 + i * 7
        ));
    }
    text
}

/// A 1 × 1 PNG: the picture Find changed genes saved.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xFF, 0xFF, 0x3F,
    0x00, 0x05, 0xFE, 0x02, 0xFE, 0xA7, 0x35, 0x81, 0x84, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E,
    0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn record(project: &Path) -> GuidedAnalysis {
    serde_json::from_str(&std::fs::read_to_string(project.join(".sandhill/analysis.json")).unwrap())
        .unwrap()
}

/// The rail's number of a step (`guided-step-N`), from 1.
fn step_index(analysis: &GuidedAnalysis, id: GuidedStepId) -> usize {
    analysis
        .step_order()
        .iter()
        .position(|s| *s == id)
        .expect("the step is in the analysis")
        + 1
}

fn check(outcome: GuidedOutcome, text: &str) -> GuidedCheck {
    GuidedCheck {
        outcome,
        text: text.into(),
    }
}

#[test]
fn a_finished_step_folds_what_can_wait_and_says_each_thing_once() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (home, state, lab) = (root.join("home"), root.join("state"), root.join("lab"));
    for folder in [&home, &lab] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let Some(r) = r_with_irkernel(&home) else {
        eprintln!("skipping: no R with IRkernel");
        return;
    };
    let kernel = home.join("jupyter/kernels/ir");
    std::fs::create_dir_all(&kernel).unwrap();
    std::fs::write(
        kernel.join("kernel.json"),
        serde_json::json!({
            "argv": [r, "--slave", "-e", "IRkernel::main()", "--args", "{connection_file}"],
            "display_name": "Test IRkernel",
            "language": "R"
        })
        .to_string(),
    )
    .unwrap();
    let counts = lab.join("counts.csv");
    let mut table = String::from("gene,ctrl_1,ctrl_2,ctrl_3,trt_1,trt_2,trt_3\n");
    for i in 0..200 {
        table.push_str(&format!("ENSG{:011},10,12,11,30,28,31\n", i + 1));
    }
    std::fs::write(&counts, table).unwrap();

    let mut serve = recovery::serve(&exe, &home, &state, None);
    let socket = state.join("sandhilld.sock");
    let project: String = recovery::call(
        &socket,
        Call::GuidedCreate {
            language: GuidedLanguage::R,
            kind: GuidedKind::BulkRnaseq,
            parent: lab.to_string_lossy().into_owned(),
            name: "Fibroblasts".into(),
            inputs: vec![counts.to_string_lossy().into_owned()],
            sheet: None,
        },
    );
    let folder = PathBuf::from(&project);
    let results_file = format!("results/{TABLE}.csv");
    std::fs::write(folder.join(&results_file), results()).unwrap();
    std::fs::create_dir_all(folder.join("results/figures")).unwrap();
    std::fs::write(folder.join(FIGURE), PNG).unwrap();
    let mut card: QuickCard = recovery::call(
        &socket,
        Call::QuickCard {
            project: project.clone(),
        },
    );
    let told = |s: &str| Some(Known::told(s.to_string()));
    card.tables.push(QuickCardTable {
        name: TABLE.into(),
        file: results_file.clone(),
        sheet: None,
        kind: Known::told(QuickTableKind::Results),
        measure: None,
        gene: told("gene_id"),
        gene_ids: None,
        fc: told("log2FoldChange"),
        padj: told("padj"),
        mean: told("baseMean"),
        mean_log: false,
        samples: None,
        values: None,
        term: None,
        count: None,
        ratio: None,
        labels: told("gene_symbol"),
        differential: Some(QuickDifferentialInfo {
            comparison: Some(Known::told(QuickComparison {
                higher: "trt".into(),
                lower: "ctrl".into(),
            })),
            expression_table: None,
            methods: None,
            plot_batch: None,
            batch_note: None,
            omnibus: false,
        }),
        dates: 0,
        question: None,
    });
    let _: serde_json::Value = recovery::call(
        &socket,
        Call::SaveQuickCard {
            project: project.clone(),
            card,
        },
    );
    let mut analysis = record(&folder);
    for step in &mut analysis.steps {
        if step.id == GuidedStepId::Changed {
            step.status = GuidedStatus::Warning;
            step.requests = vec![QuickRequest::Plot {
                plot: QuickPlot::Volcano,
                table: TABLE.into(),
                settings: Box::new(QuickSettings {
                    gene: Some("gene_id".into()),
                    fc: Some("log2FoldChange".into()),
                    padj: Some("padj".into()),
                    comparison: Some(QuickComparison {
                        higher: "trt".into(),
                        lower: "ctrl".into(),
                    }),
                    ..Default::default()
                }),
                output: None,
            }];
            step.outputs = vec![results_file.clone()];
            step.set_figures(vec![GuidedFigure {
                file: FIGURE.into(),
                label: "Volcano".into(),
                plot: Some(QuickPlot::Volcano),
                table: Some(TABLE.into()),
            }]);
            step.checks = vec![
                check(GuidedOutcome::Pass, PASSES[0]),
                check(GuidedOutcome::Warning, WARNING),
                check(GuidedOutcome::Pass, PASSES[1]),
            ];
            step.sentence = Some("trt vs ctrl: 20 higher and 20 lower.".into());
        }
    }
    let _: serde_json::Value = recovery::call(
        &socket,
        Call::GuidedSave {
            project: project.clone(),
            analysis: Box::new(analysis),
        },
    );

    let mut app = recovery::open(&dir.app_daemon(&exe).unwrap(), &home, &state, &project);
    let wait = Duration::from_secs(120);
    app.wait_for_within("id:guide-header", wait).unwrap();
    let changed = step_index(&record(&folder), GuidedStepId::Changed);
    let rail = format!("id:guided-step-{changed}");
    app.wait_for_within(&rail, wait).unwrap();
    app.press(&rail).unwrap();
    app.wait_for_within("id:guide-about", wait).unwrap();

    // What the step is for waits under About this step (Q1336).
    let explained = "Compare the groups";
    let shows = |app: &nsh_testing::Headless, query: &str| app.screen().matches(query).unwrap();
    assert!(
        !shows(
            &app,
            &format!("id:guide-step-middle >> text:/^{explained}/")
        ),
        "the explanation is folded"
    );
    app.press("id:guide-about").unwrap();
    app.wait_for_within(
        &format!("id:guide-step-middle >> text:/^{explained}/"),
        wait,
    )
    .unwrap();

    // The warning first, whole, and the footer says it (Q1337, Q1335).
    app.wait_for_within(&format!("id:guide-warning-0 >> text:{WARNING}"), wait)
        .unwrap();
    app.wait_for_within(
        "id:guided-footer >> text:1 warning · you can still continue",
        wait,
    )
    .unwrap_or_else(|e| panic!("{e}: {:?}", app.screen().texts()));
    assert!(!shows(&app, "id:guided-footer >> text:Ready to continue"));

    // The passed checks are one line that opens them.
    app.wait_for_within("id:guide-passed-checks >> text:2 checks passed", wait)
        .unwrap();
    for pass in PASSES {
        assert!(!shows(&app, &format!("text:{pass}")), "{pass} is folded");
    }
    app.press("id:guide-passed-checks").unwrap();
    for pass in PASSES {
        app.wait_for_within(&format!("text:{pass}"), wait).unwrap();
    }

    // The tables on one line, a button named for each, no "Open Table".
    app.wait_for_within("id:guide-tables >> text:All results", wait)
        .unwrap();
    assert!(shows(&app, "id:guide-tables >> text:Changed genes"));
    assert!(!shows(&app, "text:Open Table"));

    // The figure keeps Options… (and its own test id) at its right.
    assert!(shows(&app, &format!("id:figure-options-open-{FIGURE}")));

    app.press(&format!("id:guide-figure-{FIGURE}")).unwrap();
    app.wait_for_within("id:plot-zoom-card >> id:plot", wait)
        .unwrap();
    let copy = "id:plot-window-copy";
    let tip = "text:Copy plot";
    let button = app.screen().press_target(copy).unwrap().unwrap();
    assert!(!shows(&app, tip));
    app.hover(copy).unwrap();
    app.wait_for_within(tip, Duration::from_secs(3)).unwrap();
    let settled = Instant::now() + Duration::from_secs(1);
    while let Some(remaining) = settled.checked_duration_since(Instant::now()) {
        app.next_change(remaining.min(Duration::from_millis(120)))
            .unwrap();
        assert!(shows(&app, tip), "the tip stays while the pointer rests");
        assert_eq!(app.screen().press_target(copy).unwrap(), Some(button));
    }
    app.hover("id:plot-save-status").unwrap();
    app.wait_for_gone(tip, Duration::from_secs(3)).unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
