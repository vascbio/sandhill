//! A Guide figure's options on nsh's headless driver
//! (`docs/design/figure-options-plan.md`): a Bulk RNA-seq analysis whose
//! Find changed genes ran, with made-up human results. Options… under the
//! volcano opens its options in the step, drawn in the project's R; Cancel
//! leaves the figure's file untouched; Keep after a change replaces the
//! picture, records the options and puts the Report out of date; the
//! plot window's Save draws the figure again as a PDF.
//!
//! Against a test-owned sandhilld and a temporary home with IRkernel. R's
//! installed libraries are only read. Skips (with a message) unless
//! sandhilld is built and R has the packages the volcano uses. A file of
//! its own, so its `HOME` is its own process's.

#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::time::Duration;

use nsh_core::color::Rgba;
use sandhill::look;
use sandhill_proto::{
    Call, GuidedAnalysis, GuidedFigure, GuidedKind, GuidedLanguage, GuidedStatus, GuidedStepId,
    Known, QuickCard, QuickCardTable, QuickComparison, QuickCutoffs, QuickDifferentialInfo,
    QuickPlot, QuickRequest, QuickSettings, QuickTableKind, SessionInfo, SessionPlots, SessionRuns,
    SessionStatus,
};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::recovery;

const PACKAGES: &[&str] = &["IRkernel", "jsonlite", "ggplot2", "ggrepel", "PubOmixR"];
const TABLE: &str = "counts_deseq2_trt_vs_ctrl";
const FIGURE: &str = "results/figures/find-changed-genes-volcano-trt-vs-ctrl.png";

/// R's path, when it has every package the test needs.
fn r_with_packages(home: &Path) -> Option<PathBuf> {
    let check = format!(
        "p <- c({}); ok <- vapply(p, function(x) nzchar(system.file(package = x)), TRUE); \
         if (all(ok)) cat(file.path(R.home('bin'), 'R'))",
        PACKAGES
            .iter()
            .map(|p| format!("'{p}'"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let output = support::interpreter_probe("Rscript", &["--vanilla", "-e", &check], home)?;
    let r = PathBuf::from(String::from_utf8(output.stdout).ok()?.trim());
    r.is_absolute().then_some(r)
}

/// Made-up human results: 200 genes, 20 higher and 20 lower.
fn results() -> String {
    let symbols = [
        "KLK3", "FKBP5", "NKX3-1", "KLK2", "TMPRSS2", "STEAP4", "ZBTB16", "MYC", "AR", "SGK1",
    ];
    let mut text = String::from("gene_id,gene_symbol,baseMean,log2FoldChange,padj\n");
    for i in 0..200 {
        let (lfc, padj) = match i {
            0..20 => (2.0 + f64::from(i) / 10.0, 1e-8 / f64::from(i + 1)),
            20..40 => (-1.5 - f64::from(i) / 40.0, 1e-5),
            _ => (0.05 * f64::from((i % 9) - 4), 0.6),
        };
        let symbol = symbols
            .get(i as usize)
            .map_or_else(|| format!("LNC{i:03}"), |s| (*s).to_string());
        text.push_str(&format!(
            "ENSG{:011},{symbol},{},{lfc},{padj}\n",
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

fn volcano() -> QuickRequest {
    QuickRequest::Plot {
        plot: QuickPlot::Volcano,
        table: TABLE.into(),
        settings: Box::new(QuickSettings {
            gene: Some("gene_id".into()),
            label: Some("gene_symbol".into()),
            fc: Some("log2FoldChange".into()),
            padj: Some("padj".into()),
            mean: Some("baseMean".into()),
            comparison: Some(QuickComparison {
                higher: "trt".into(),
                lower: "ctrl".into(),
            }),
            cutoffs: QuickCutoffs::default(),
            ..Default::default()
        }),
        output: None,
    }
}

fn record(project: &Path) -> GuidedAnalysis {
    serde_json::from_str(&std::fs::read_to_string(project.join(".sandhill/analysis.json")).unwrap())
        .unwrap()
}

#[test]
fn options_open_in_the_step_cancel_changes_nothing_and_keep_saves_the_figure() {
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
    let Some(r) = r_with_packages(&home) else {
        eprintln!("skipping: no R with {}", PACKAGES.join(", "));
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
            name: "Prostate".into(),
            inputs: vec![counts.to_string_lossy().into_owned()],
            sheet: None,
        },
    );
    let folder = PathBuf::from(&project);
    // Find changed genes as it saved its results, its card and its volcano.
    let results_file = format!("results/{TABLE}.csv");
    std::fs::write(folder.join(&results_file), results()).unwrap();
    std::fs::create_dir_all(folder.join("results/figures")).unwrap();
    std::fs::write(folder.join(FIGURE), PNG).unwrap();
    // The Report wrote its methods at the top (Q876): never a table.
    std::fs::write(
        folder.join(sandhill_proto::REPORT_METHODS),
        "Methods\n\ntreatment (ctrl: ctrl_1, ctrl_2, ctrl_3; trt: trt_1, trt_2, trt_3)\n\n\
         DESeq2 used ~treatment with a Wald test. Genes with an adjusted p below 0.05, \
         and |log2 fold change| above 1, were counted as changed.\n\n\
         Software: R 4.6.2; DESeq2 1.52.0; PubOmixR 0.3.4.\n",
    )
    .unwrap();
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
        match step.id {
            GuidedStepId::Changed => {
                step.status = GuidedStatus::Done;
                step.requests = vec![volcano()];
                step.outputs = vec![results_file.clone()];
                step.set_figures(vec![GuidedFigure {
                    file: FIGURE.into(),
                    label: "Volcano".into(),
                    plot: Some(QuickPlot::Volcano),
                    table: Some(TABLE.into()),
                }]);
                step.sentence = Some("trt vs ctrl: 20 higher and 20 lower.".into());
            }
            GuidedStepId::Report => step.status = GuidedStatus::Done,
            _ => {}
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
    let changed = analysis_step_index(&record(&folder), GuidedStepId::Changed);
    let rail = format!("id:guided-step-{changed}");
    app.wait_for_within(&rail, wait).unwrap();
    app.press(&rail).unwrap();
    let open = format!("id:figure-options-open-{FIGURE}");
    app.wait_for_within(&open, wait).unwrap();
    assert!(
        !app.screen()
            .matches(&format!("id:figure-own-options-{FIGURE}"))
            .unwrap(),
        "Sandhill's options aren't the user's own"
    );

    // Options… opens its dialog over the page, drawn in R (Juanjose,
    // 2026-12-15: a dialog, not the step's page).
    app.press(&open).unwrap();
    app.wait_for_within("id:figure-options-dialog", wait)
        .unwrap();
    app.wait_for_within("text:Volcano options", wait).unwrap();
    app.wait_for_gone("id:figure-options-picture >> text:Drawing…", wait)
        .unwrap();
    app.wait_for_gone("id:figure-options-status >> text:Drawing…", wait)
        .unwrap();
    assert!(
        folder
            .join(".sandhill/figure-preview/find-changed-genes-volcano-trt-vs-ctrl.png")
            .is_file()
    );
    // Drawn only into its file, in the real kernel: no plot reached the
    // session's plots, and no run the Console shows names the preview.
    let sessions: Vec<SessionInfo> = recovery::call(&socket, Call::ListSessions);
    let session = sessions
        .iter()
        .find(|s| s.status == SessionStatus::Running)
        .expect("the project's R");
    let plots: SessionPlots = recovery::call(
        &socket,
        Call::SessionPlots {
            session: session.id.clone(),
            limit: None,
        },
    );
    assert!(plots.plots.is_empty(), "{} plots", plots.plots.len());
    let runs: SessionRuns = recovery::call(
        &socket,
        Call::SessionRuns {
            session: session.id.clone(),
            limit: Some(100),
        },
    );
    assert!(
        !runs
            .runs
            .iter()
            .any(|r| r.code.contains("figure-preview") || r.code.contains("quiet = TRUE")),
        "a preview showed in the Console"
    );
    // Reopened after the Report, the analysis read its tables without
    // trying its methods as one.
    let shown = format!("{:?}", app.screen().texts());
    assert!(!shown.contains("Could not read the table"), "{shown}");
    // Picking two colours that look alike offers the safe palette.
    app.press("id:figure-options-higher").unwrap();
    app.choose_menu_item("Teal").unwrap();
    app.press("id:figure-options-lower").unwrap();
    app.choose_menu_item("Salmon").unwrap();
    app.wait_for_within("id:figure-options-colour-warning", wait)
        .unwrap();
    app.press("text:Use Colour-Blind Safe").unwrap();
    app.wait_for_gone("id:figure-options-colour-warning", wait)
        .unwrap();
    app.wait_for_within("id:figure-options-scheme >> text:Colour-blind safe", wait)
        .unwrap();
    // Cancel leaves the figure's file and the record as they were.
    let before = record(&folder);
    app.press("id:figure-options-cancel").unwrap();
    app.wait_for_gone("id:figure-options", wait).unwrap();
    assert_eq!(std::fs::read(folder.join(FIGURE)).unwrap(), PNG);
    assert_eq!(record(&folder), before);

    // A change, then Keep: the picture is R's, the options recorded, the
    // Report out of date.
    app.press(&open).unwrap();
    app.wait_for_within("id:figure-options", wait).unwrap();
    app.press("id:figure-options-labelled").unwrap();
    app.choose_menu_item("5 on each side").unwrap();
    app.type_text("id:figure-options-genes", "TMPRSS2, KLK33")
        .unwrap();
    // Typing draws nothing; Preview does.
    app.press("id:figure-options-preview").unwrap();
    app.wait_for_within("text:Not in this table: KLK33", wait)
        .unwrap();
    app.wait_for_gone("id:figure-options-status >> text:Drawing…", wait)
        .unwrap();
    app.press("id:figure-options-keep").unwrap();
    app.wait_for_gone("id:figure-options", wait).unwrap();
    app.wait_for_within(&format!("id:figure-own-options-{FIGURE}"), wait)
        .unwrap();
    let kept = std::fs::read(folder.join(FIGURE)).unwrap();
    assert_ne!(kept, PNG, "Keep replaces the picture");
    assert!(kept.starts_with(b"\x89PNG"));
    // The record is written in order with the app's other saves.
    let start = std::time::Instant::now();
    let saved = loop {
        let saved = record(&folder);
        let kept = saved
            .steps
            .iter()
            .find(|s| s.id == GuidedStepId::Changed)
            .and_then(|s| s.requests.first())
            .is_some_and(
                |r| matches!(r, QuickRequest::Plot { settings, .. } if settings.figure.is_some()),
            );
        if kept || start.elapsed() > wait {
            break saved;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let changed_step = saved
        .steps
        .iter()
        .find(|s| s.id == GuidedStepId::Changed)
        .unwrap();
    let QuickRequest::Plot { settings, .. } = &changed_step.requests[0] else {
        panic!("{:?}", changed_step.requests)
    };
    let figure = settings.figure.as_ref().expect("the options are recorded");
    assert_eq!(figure.labelled, Some(5));
    assert_eq!(figure.label_genes, vec!["TMPRSS2", "KLK33"]);
    assert_eq!(
        changed_step.sentence.as_deref(),
        Some("trt vs ctrl: 20 higher and 20 lower.")
    );
    let report = saved
        .steps
        .iter()
        .find(|s| s.id == GuidedStepId::Report)
        .unwrap();
    assert_eq!(report.status, GuidedStatus::OutOfDate);

    // The plot window's Save draws the Guide figure again, with its options,
    // at the size and in the format picked (phase 4).
    app.press(&format!("id:guide-figure-{FIGURE}")).unwrap();
    app.wait_for_within("id:plot-zoom-card", wait).unwrap();
    app.wait_for_within(
        "text:Drawn again by Find changed genes with this figure's options.",
        wait,
    )
    .unwrap();
    app.press("text:PDF").unwrap();
    let screen = app.screen();
    let button = screen.layout("id:plot-save-file").unwrap().unwrap().bounds;
    let label = screen
        .layout("id:plot-save-file >> text:Save")
        .unwrap()
        .unwrap()
        .bounds;
    let file_name = screen.layout("id:plot-name").unwrap().unwrap().bounds;
    let card = screen.layout("id:plot-zoom-card").unwrap().unwrap().bounds;
    let right = button.origin.x.0 + button.size.width.0;
    let bottom = button.origin.y.0 + button.size.height.0;
    assert!(
        (right - (file_name.origin.x.0 + file_name.size.width.0)).abs() <= 1.0,
        "Save lines up with the right edge of the file name field: {button:?} and {file_name:?}"
    );
    assert!(
        (card.origin.y.0 + card.size.height.0 - bottom - look::PANE_PAD_Y).abs() <= 1.0,
        "Save sits against the bottom padding of the card: {button:?} in {card:?}"
    );
    let extra_width = button.size.width.0 - label.size.width.0;
    assert!(
        (23.0..=27.0).contains(&extra_width),
        "Save takes the width of its label plus the shared button padding: {label:?} in {button:?}"
    );
    let style = screen.view_style("id:plot-save-file").unwrap().unwrap();
    let accent = look::palette().accent;
    assert!(
        [accent.light, accent.dark]
            .map(|color| Some(u32::from(Rgba::from(color))))
            .contains(&style.background_color),
        "Save uses the primary button's fill: {style:?}"
    );
    app.press("id:plot-save-file").unwrap();
    let pdf = folder.join("find-changed-genes-volcano-trt-vs-ctrl.pdf");
    app.wait_until("the PDF saved", wait, |_| pdf.is_file())
        .unwrap();
    let bytes = std::fs::read(&pdf).unwrap();
    assert!(bytes.starts_with(b"%PDF"), "a PDF, drawn again in R");
    // The step's own picture stays as kept.
    assert_eq!(std::fs::read(folder.join(FIGURE)).unwrap(), kept);

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}

/// The rail's number of a step (`guided-step-N`), from 1.
fn analysis_step_index(analysis: &GuidedAnalysis, id: GuidedStepId) -> usize {
    analysis
        .step_order()
        .iter()
        .position(|s| *s == id)
        .expect("the step is in the analysis")
        + 1
}
