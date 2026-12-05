//! A single-cell analysis in Python on nsh's headless driver, with no
//! window and no kernel: its later steps as the analysis recorded them
//! (Marker genes, Name the clusters, Compare conditions with scCODA's
//! shares, Pathways) show as drawn in `docs/design/ui/single-cell-python/
//! screens-page.html`; SCSA's database (from Suggest Names with SCSA) and a
//! gene set library are each reviewed (the review asks the background
//! program, which downloads nothing; Download is never pressed, and Cancel
//! leaves everything as it was); the Report is written from the
//! record with its methods, and a report the person changed is never
//! written over.
//!
//! Against a test-owned sandhilld whose environment is cleared, a
//! temporary home without any Python kernel, and made-up 10x data. Nothing
//! installs or starts. A file of its own, so its `HOME` is its own
//! process's. Skips (with a message) when sandhilld isn't built.

#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use nsh_core::geometry::{px, size};
use nsh_core::platform::Os;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use sandhill_proto::{
    Call, GuidedAnalysis, GuidedKind, GuidedLanguage, GuidedStatus, GuidedStepId, client,
};
use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

fn sandhilld() -> Option<PathBuf> {
    let path = std::env::var_os("SANDHILL_DAEMON")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/debug/sandhilld")
        });
    path.exists().then_some(path)
}

/// One call to the test's daemon, on a connection of its own.
fn call<T: serde::de::DeserializeOwned>(socket: &Path, request: Call) -> T {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime
        .block_on(async {
            tokio::time::timeout(Duration::from_secs(60), async {
                let client = client::Client::connect_unix(socket).await?;
                client.call::<T>(request).await
            })
            .await
            .expect("the test daemon didn't answer within a minute")
        })
        .unwrap()
}

/// A Cell Ranger sample's filtered matrix (three cells, two genes).
fn tenx(sample: &Path) {
    let matrix = sample.join("outs/filtered_feature_bc_matrix");
    std::fs::create_dir_all(&matrix).unwrap();
    std::fs::write(matrix.join("barcodes.tsv"), "AAAC-1\nAAAG-1\nAACT-1\n").unwrap();
    std::fs::write(
        matrix.join("features.tsv"),
        "ENSG1\tMT-CO1\tGene Expression\nENSG2\tLYZ\tGene Expression\n",
    )
    .unwrap();
    std::fs::write(
        matrix.join("matrix.mtx"),
        "%%MatrixMarket matrix coordinate integer general\n%\n2 3 4\n1 1 1\n2 1 5\n2 2 4\n2 3 3\n",
    )
    .unwrap();
}

const SAMPLES: [(&str, &str); 4] = [
    ("ctrl1", "control"),
    ("ctrl2", "control"),
    ("stim1", "stimulated"),
    ("stim2", "stimulated"),
];

const MARKERS_SENTENCE: &str = "1,757 exploratory markers from sc_clustered.h5ad, by OmicVerse’s Wilcoxon test on all kept genes. Cluster 1: LYZ; Cluster 2: MS4A1. Markers describe clusters. They aren’t evidence that a condition changed a gene.";
const SCCODA_NOTE: &str = "scCODA estimates which cell types’ shares changed between conditions, with the samples as replicates, against a reference cell type it chooses. It reports credible changes.";

/// The analysis as if every step but the Report had run in Python, in the
/// shapes the background program records (`python_*.py`).
fn record_steps(record: &mut serde_json::Value) {
    let inputs = record["inputs"].as_array().unwrap().clone();
    let samples: Vec<serde_json::Value> = SAMPLES
        .iter()
        .map(|(name, condition)| {
            let input = inputs
                .iter()
                .find(|i| i["sample"] == *name)
                .expect("each sample is an input");
            json!({"name": name, "path": input["file"], "condition": condition})
        })
        .collect();
    let python = json!({"environment": "sandhill-omicverse", "pinned": true, "python_version": "3.12.16",
        "omicverse_version": "2.4.3", "compatibility": "tested", "omicverse_privacy": "protection_not_confirmed", "mode": "cpu"});
    let steps = record["steps"].as_array_mut().unwrap();
    for step in steps.iter_mut() {
        let id = step["id"].as_str().unwrap().to_owned();
        let done = |step: &mut serde_json::Value, status: &str, facts: serde_json::Value| {
            step["status"] = json!(status);
            step["facts"] = facts;
        };
        match id.as_str() {
            "samples" => {
                done(
                    step,
                    "done",
                    json!({"organism": "human", "condition_levels": ["control", "stimulated"],
                    "samples": SAMPLES.iter().map(|(s, _)| json!({"sample": s, "cells": 3, "genes": 2, "raw": true, "mito_genes": 1})).collect::<Vec<_>>(),
                    "python": python}),
                );
                step["requests"] = json!([{"action": "sc_read", "samples": samples}]);
            }
            "quality" | "normalise" => done(step, "done", json!({"python": python})),
            "clusters" => done(
                step,
                "done",
                json!({"clusters": [
                {"cluster": "1", "cells": 580, "samples": {}}, {"cluster": "2", "cells": 335, "samples": {}}],
                "cluster_count": 2, "cells": 915, "resolution": 1.0, "resolution_mode": "fixed", "python": python}),
            ),
            "markers" => {
                done(
                    step,
                    "done",
                    json!({"rows": 1757, "genes_tested": 13714, "method": "wilcoxon", "exploratory": true,
                    "top": [{"cluster": "1", "genes": ["LYZ", "S100A9"]}, {"cluster": "2", "genes": ["MS4A1", "CD79A"]}],
                    "outputs": ["results/sc_markers.csv"], "python": python,
                    "methods": "OmicVerse’s Wilcoxon rank-sum test compared each testable cluster with the other cells."}),
                );
                step["requests"] =
                    json!([{"action": "sc_markers_python", "input": "results/sc_clustered.h5ad"}]);
                step["outputs"] = json!(["results/sc_markers.csv"]);
                step["sentence"] = json!(MARKERS_SENTENCE);
                step["checks"] = json!([{"outcome": "pass", "text": "Marker detection fractions and adjusted p-values were checked against all 13,714 kept genes."}]);
            }
            "names" => {
                done(
                    step,
                    "done",
                    json!({"names": [
                    {"cluster": "1", "name": "Monocyte", "cells": 580, "markers": ["LYZ", "S100A9"]},
                    {"cluster": "2", "name": "B cell", "cells": 335, "markers": ["MS4A1", "CD79A"]}],
                    "named": 2, "unknown": 0, "python": python,
                    "outputs": ["results/sc_named.h5ad", "results/sc_cluster_names.csv"]}),
                );
                step["requests"] = json!([{"action": "sc_names_python", "input": "results/sc_clustered.h5ad",
                    "names": [{"cluster": "1", "name": "Monocyte", "markers": ["LYZ", "S100A9"]},
                              {"cluster": "2", "name": "B cell", "markers": ["MS4A1", "CD79A"]}],
                    "output": "results/sc_named.h5ad"}]);
                step["outputs"] = json!(["results/sc_named.h5ad", "results/sc_cluster_names.csv"]);
                step["sentence"] = json!(
                    "Named 2 of 2 clusters from sc_clustered.h5ad. Saved sc_named.h5ad and sc_cluster_names.csv."
                );
            }
            "compare" => {
                done(
                    step,
                    "warning",
                    json!({
                    "status": "compared", "reason": null, "method": "pydeseq2", "design": "~ condition",
                    "min_cells": 10, "min_samples": 2, "cutoffs": {"padj": 0.05, "lfc": 1.0},
                    "cell_types": [
                        {"cell_type": "CD14 Mono", "folder": "CD14_Mono", "compared": true, "reason": null, "cells": 540,
                         "samples": {"control": 2, "stimulated": 2}, "left_out": [],
                         "comparisons": [{"higher": "stimulated", "lower": "control", "table": "pb_CD14_Mono_stimulated_vs_control",
                                          "file": "results/pseudobulk/CD14_Mono/changed_stimulated_vs_control.csv",
                                          "tested": 9970, "up": 1188, "down": 1012}]},
                        {"cell_type": "pDC", "folder": "pDC", "compared": false,
                         "reason": "Only 1 stimulated sample has 10 or more of them.", "cells": 30,
                         "samples": {"control": 2, "stimulated": 1}, "left_out": ["stim2"], "comparisons": []}],
                    "shares": [], "shares_tested": true, "shares_note": SCCODA_NOTE,
                    "sccoda": {"status": "tested", "seed": 42, "file": "results/pseudobulk/shares.csv", "skipped": [], "rows": [
                        {"cell_type": "CD14 Mono", "higher": "stimulated", "lower": "control", "reference": "B cell", "outcome": "credible_change", "log2_fold_change": 0.8412},
                        {"cell_type": "B cell", "higher": "stimulated", "lower": "control", "reference": "B cell", "outcome": "reference", "log2_fold_change": null},
                        {"cell_type": "pDC", "higher": "stimulated", "lower": "control", "reference": "B cell", "outcome": "no_credible_change", "log2_fold_change": null}]},
                    "outputs": ["results/pseudobulk/summary.csv", "results/pseudobulk/shares.csv"], "python": python}),
                );
                step["requests"] = json!([{"action": "sc_compare_python", "input": "results/sc_named.h5ad",
                    "samples": samples, "conditions": ["control", "stimulated"],
                    "settings": {"min_cells": 10, "cutoffs": {"padj": 0.05, "lfc": 1.0}},
                    "directory": "results/pseudobulk"}]);
                step["outputs"] = json!([
                    "results/pseudobulk/summary.csv",
                    "results/pseudobulk/shares.csv"
                ]);
                step["sentence"] = json!(
                    "In 1 of 2 cell types: most changed in CD14 Mono for stimulated vs control (1,188 genes higher, 1,012 lower)."
                );
                step["checks"] = json!([
                    {"outcome": "warning", "text": "Could not compare pDC. Only 1 stimulated sample has 10 or more of them."},
                    {"outcome": "pass", "text": "Raw counts added up from layers['counts']. At least 2 samples in each condition for every compared cell type."}]);
            }
            "pathways" => {
                done(
                    step,
                    "done",
                    json!({"status": "tested", "library": "GO biological process 2021", "organism": "human",
                    "gene_set_origin": "native_human", "mouse_note": null,
                    "settings": {"library": "go_bp_2021", "method": "ora", "term_padj": 0.05, "min_size": 10, "max_size": 500},
                    "pathways": [{"cell_type": "CD14 Mono", "folder": "CD14_Mono", "higher": "stimulated", "lower": "control",
                        "up": 169, "down": 22, "tested_genes": 9968, "tables": [
                        {"direction": "up", "table": "pw_CD14_Mono_stimulated_vs_control_up", "file": "results/pathways/CD14_Mono/stimulated_vs_control_up.csv"},
                        {"direction": "down", "table": "pw_CD14_Mono_stimulated_vs_control_down", "file": "results/pathways/CD14_Mono/stimulated_vs_control_down.csv"}]}],
                    "genesets": [], "outputs": [], "python": python}),
                );
                step["requests"] = json!([{"action": "sc_pathways_python", "organism": "human",
                    "settings": {"library": "go_bp_2021", "method": "ora", "term_padj": 0.05, "min_size": 10, "max_size": 500},
                    "directory": "results/pathways"}]);
                step["sentence"] = json!("191 terms passed the adjusted p-value cutoff.");
            }
            _ => {}
        }
    }
}

#[test]
fn a_python_analysis_shows_its_later_steps_and_writes_its_report() {
    let Some(exe) = sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let home = root.join("home");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let lab = root.join("lab");
    let checks = root.join("checks");
    for folder in [&home, &lab, &checks] {
        std::fs::create_dir_all(folder).unwrap();
    }
    for (sample, _) in SAMPLES {
        tenx(&lab.join(sample));
    }

    // The daemon sees only the test's home: no conda, no Python kernel.
    let log = std::fs::File::create(root.join("daemon.log")).unwrap();
    let mut serve = std::process::Command::new(&exe)
        .arg("--state-dir")
        .arg(&state)
        .arg("serve")
        .env_clear()
        .env("HOME", &home)
        .env("PATH", "/usr/bin:/bin")
        .env("JUPYTER_DATA_DIR", home.join("jupyter"))
        .env("IPYTHONDIR", home.join("ipython"))
        .envs(common::daemon_env(dir.path(), false))
        .stdin(Stdio::null())
        .stderr(log)
        .spawn()
        .unwrap();
    support::wait_for_daemon(&socket, &mut serve);

    let project: String = call(
        &socket,
        Call::GuidedCreate {
            language: GuidedLanguage::Python,
            kind: GuidedKind::SingleCell,
            parent: lab.to_string_lossy().into_owned(),
            name: "kang subset".into(),
            inputs: SAMPLES
                .iter()
                .map(|(s, _)| lab.join(s).to_string_lossy().into_owned())
                .collect(),
            sheet: None,
        },
    );
    let record_file = Path::new(&project).join(".sandhill/analysis.json");
    let mut record: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&record_file).unwrap()).unwrap();
    record_steps(&mut record);
    std::fs::write(&record_file, serde_json::to_string_pretty(&record).unwrap()).unwrap();

    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&dir, &exe, false);
        std::env::set_var("SANDHILL_SOCKET", &socket);
        std::env::set_var("SANDHILL_STATE_DIR", &state);
        std::env::set_var("SANDHILL_CHECKS", &checks);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
        for name in [
            "CONDA_PREFIX",
            "CONDA_EXE",
            "CONDA_DEFAULT_ENV",
            "CONDA_SHLVL",
            "MAMBA_EXE",
            "MAMBA_ROOT_PREFIX",
        ] {
            std::env::remove_var(name);
        }
    }
    support::settings_already_asked(&home, Path::new(&project));
    sandhill::init().unwrap();

    let mut config = EngineConfig::new(nsh_core::element::Root::of::<sandhill::App>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(1650.0), px(962.0));
    let mut app = Headless::start(config).unwrap();
    let wait = Duration::from_secs(60);
    app.wait_for_within("id:start-page", wait).unwrap();
    app.on_pick_paths(vec![PathBuf::from(&project)]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:guide-header", wait).unwrap();
    let texts = |app: &Headless| format!("{:?}", app.screen().texts());
    // The check aid's commands, each run once, in order; each is followed
    // by `guide state`, whose line in the log says it ran.
    let mut sent = String::new();
    let mut ran = 0;
    let mut guide = |app: &mut Headless, command: &str| {
        sent.push_str(&format!("guide {command}\nguide state\n"));
        std::fs::write(checks.join("commands"), &sent).unwrap();
        ran += 1;
        let log = || std::fs::read_to_string(checks.join("log")).unwrap_or_default();
        // A wait ends early only when the screen changes, so short ones.
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while log()
            .lines()
            .filter(|l| l.starts_with("guide: tab"))
            .count()
            < ran
        {
            assert!(
                std::time::Instant::now() < deadline,
                "the check aid didn't run {command:?}\nlog:\n{}",
                log()
            );
            let _ = app.wait_until("a moment", Duration::from_millis(250), |_| false);
        }
        let failed: Vec<String> = log()
            .lines()
            .filter(|l| l.starts_with("guide: ") && !l.starts_with("guide: tab"))
            .map(str::to_owned)
            .collect();
        assert!(failed.is_empty(), "{failed:?}");
    };

    // The rail says what each recorded step found.
    for line in ["2 clusters with markers", "2 of 2 named", "191 terms found"] {
        app.wait_for_within(&format!("id:guide-step-rail >> text:{line}"), wait)
            .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    }

    // Marker genes: the caution, the tile, the sentence, the table, the
    // checks and what to look at.
    // Wait for the Guide to acknowledge the first selection while the
    // project opens. The later presses exercise the rail on the open Guide.
    guide(&mut app, "step 5");
    app.wait_for_within("text:Marker rows", wait)
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    for words in [
        "Markers describe clusters. They aren't evidence that a condition changed a gene.",
        "1,757",
        MARKERS_SENTENCE,
        "Marker genes",
        "Marker detection fractions and adjusted p-values were checked against all 13,714 kept genes.",
        "What to look at",
        "larger dots mean more cells express the gene; warmer colours show higher average expression, scaled for each gene.",
    ] {
        assert!(app.screen().shows(words), "{words}\n{}", texts(&app));
    }
    assert!(app.screen().matches("id:py-open-table-sc_markers").unwrap());
    // No kernel here: the footer says what is missing, never "not ready".
    assert!(
        !app.screen()
            .shows("This step isn't ready in Python yet: it comes with a later Sandhill.")
    );

    // Name the clusters: what it saved; Change… shows the names as saved
    // and SCSA's database, which isn't in the analysis yet.
    app.press("id:guided-step-6").unwrap();
    app.wait_for_within("text:Cluster names", wait).unwrap();
    assert!(app.screen().shows(
        "Named 2 of 2 clusters from sc_clustered.h5ad. Saved sc_named.h5ad and sc_cluster_names.csv."
    ));
    assert!(
        app.screen()
            .matches("id:py-open-table-sc_cluster_names")
            .unwrap()
    );
    guide(&mut app, "change");
    app.wait_for_within("id:sc-name-1", wait).unwrap();
    assert_eq!(
        app.screen().input_text("id:sc-name-1").unwrap(),
        Some("Monocyte")
    );
    assert!(app.screen().shows("Cluster 1 · 580 cells · LYZ, S100A9"));
    let line = "SCSA needs its marker database once: about 14.8 MB, kept in results/genesets/scsa so it works offline afterwards.";
    app.wait_for_within(&format!("text:{line}"), wait)
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    // No Get the Database of its own (Juanjose, 2026-11-27): Suggest Names
    // with SCSA opens the download's review, before anything downloads.
    assert!(!app.screen().matches("id:py-get-database").unwrap());
    assert!(!app.screen().shows("Get the Database"));
    assert!(
        app.screen()
            .matches("id:py-suggest-scsa >> text:Suggest Names with SCSA")
            .unwrap()
    );
    guide(&mut app, "py-suggest-scsa");
    app.wait_for_within("id:py-database-review", wait).unwrap();
    for words in [
        "Download the SCSA marker database for human and mouse into results/genesets/scsa.",
        "SCSA needs its marker database once. It works offline afterwards.",
        "From https://stacks.stanford.edu/file/cv694yk7414/pySCSA_2023_v2_plus.db",
    ] {
        assert!(app.screen().shows(words), "{words}\n{}", texts(&app));
    }
    assert!(
        app.screen()
            .texts()
            .iter()
            .any(|t| t.starts_with("14.8 MB to download · ") && t.ends_with(" free")),
        "{}",
        texts(&app)
    );
    assert!(
        app.screen()
            .matches("id:py-database-review-run >> text:Download")
            .unwrap()
    );
    // Cancel leaves everything as it was: no file, no suggestion, the
    // names and the line as before.
    guide(&mut app, "py-database-cancel");
    app.wait_for_gone("id:py-database-review", wait).unwrap();
    assert!(
        !Path::new(&project)
            .join("results/genesets/scsa/pySCSA_2023_v2_plus.db")
            .exists()
    );
    assert!(
        !app.screen()
            .texts()
            .iter()
            .any(|t| t.starts_with("SCSA suggests "))
    );
    assert!(!app.screen().matches("id:py-download-job").unwrap());
    assert_eq!(
        app.screen().input_text("id:sc-name-1").unwrap(),
        Some("Monocyte")
    );
    assert!(app.screen().shows(line));
    // A damaged copy says so when the step is opened again.
    let scsa = Path::new(&project).join("results/genesets/scsa");
    std::fs::create_dir_all(&scsa).unwrap();
    std::fs::write(scsa.join("pySCSA_2023_v2_plus.db"), b"not the database").unwrap();
    // The Python recheck can redraw the rail between two headless presses.
    // Use the check aid to confirm each selection before opening its choices.
    guide(&mut app, "step 5");
    app.wait_for_within("text:Marker rows", wait).unwrap();
    guide(&mut app, "step 6");
    app.wait_for_within("text:Cluster names", wait).unwrap();
    guide(&mut app, "change");
    app.wait_for_within(
        "text:The local SCSA database is incomplete or different from Sandhill’s copy. Download the checked copy to use SCSA offline.",
        wait,
    )
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));

    // Compare conditions: each cell type, the 10-cell rule, and scCODA's
    // credible changes in its own words.
    app.press("id:guided-step-7").unwrap();
    app.wait_for_within("text:Comparison summary", wait)
        .unwrap();
    for words in [
        "In 1 of 2 cell types: most changed in CD14 Mono for stimulated vs control (1,188 genes higher, 1,012 lower).",
        "CD14 Mono",
        "stimulated vs control",
        "Higher",
        "1,188",
        "Lower",
        "1,012",
        "Changed genes",
        "Only 1 stimulated sample has 10 or more of them.",
        "Changes in cell type shares",
        SCCODA_NOTE,
        "CD14 Mono: stimulated vs control",
        "Credible change · log2 fold change +0.84",
        "Reference cell type",
        "No credible change",
        "Could not compare pDC. Only 1 stimulated sample has 10 or more of them.",
        "compare genes higher and lower in each cell type. The test is PyDESeq2's; R's DESeq2 on the same counts gives close but not identical numbers.",
    ] {
        assert!(app.screen().shows(words), "{words}\n{}", texts(&app));
    }
    assert!(app.screen().matches("id:py-open-table-pb_summary").unwrap());
    assert!(app.screen().matches("id:py-open-table-pb_shares").unwrap());
    assert!(
        !app.screen()
            .texts()
            .iter()
            .any(|t| t.contains("Adjusted p "))
    );
    // Change… has no method to choose.
    guide(&mut app, "change");
    app.wait_for_within("text:Method: PyDESeq2, the only one in Python.", wait)
        .unwrap();
    assert_eq!(
        app.screen().input_text("id:py-compare-padj").unwrap(),
        Some("0.05")
    );
    assert_eq!(
        app.screen().input_text("id:py-compare-min-cells").unwrap(),
        Some("10")
    );
    assert!(app.screen().shows(
        "Changed: adjusted p below 0.05 and more than 2-fold (|log2 fold change| above 1)."
    ));
    guide(&mut app, "change");
    app.wait_for_gone("text:Method: PyDESeq2, the only one in Python.", wait)
        .unwrap();

    // Pathways: its terms; the library isn't in the analysis, so the
    // download is said before Run, and Run opens its review.
    app.press("id:guided-step-8").unwrap();
    app.wait_for_within("text:Higher terms", wait).unwrap();
    for words in [
        "191 terms passed the adjusted p-value cutoff.",
        "Lower terms",
        "Term hits",
        "169",
        "22",
    ] {
        assert!(app.screen().shows(words), "{words}\n{}", texts(&app));
    }
    let download = "GO biological process 2021 isn't in this analysis yet. Running downloads it once (about 1.5 MB, from Stanford's data repository) into results/genesets/, so the report can run again offline.";
    app.wait_for_within(&format!("text:{download}"), wait)
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    assert!(
        app.screen()
            .matches("id:guided-run >> text:Download and Find Pathways")
            .unwrap()
    );
    guide(&mut app, "run");
    app.wait_for_within("id:py-genesets-review", wait).unwrap();
    for words in [
        "Download GO biological process 2021 into results/genesets.",
        "Pathways needs this gene set library once. The analysis can use it offline afterwards.",
        "From Stanford Digital Repository, or figshare if it can't be reached.",
    ] {
        assert!(app.screen().shows(words), "{words}\n{}", texts(&app));
    }
    assert!(
        app.screen()
            .texts()
            .iter()
            .any(|t| t.starts_with("1.5 MB to download"))
    );
    assert!(
        app.screen()
            .matches("id:py-genesets-review-run >> text:Download and Find Pathways")
            .unwrap()
    );
    guide(&mut app, "py-genesets-cancel");
    app.wait_for_gone("id:py-genesets-review", wait).unwrap();
    // Change…: the method and the libraries by name and year.
    guide(&mut app, "change");
    app.wait_for_within("id:py-library-reactome_2022", wait)
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    for words in [
        "Over-representation",
        "GSEA",
        "GO biological process 2021",
        "GO cellular component 2021",
        "Reactome 2022",
        "WikiPathways 2021 human",
        "KEGG 2021 human, from Enrichr",
        "Looks for gene sets among the changed genes, higher and lower apart, with the genes tested as the background.",
    ] {
        assert!(app.screen().shows(words), "{words}\n{}", texts(&app));
    }
    assert!(!app.screen().shows("WikiPathways 2019 mouse"));

    // Report: written from the record, with its methods; a changed report
    // is kept and the next is report-2.qmd.
    app.press("id:guided-step-9").unwrap();
    app.wait_for_within(
        "text:One document with every step's figures, explanations and methods, to share or keep with the results. Its code is Python and folded away: a click shows it.",
        wait,
    )
    .unwrap();
    assert!(
        app.screen()
            .matches("id:guided-run >> text:Write the Report")
            .unwrap()
    );
    assert!(
        app.screen()
            .matches("id:guided-report-render >> text:Make the HTML")
            .unwrap()
    );
    guide(&mut app, "run");
    app.wait_for_within("text:Wrote report.qmd.", wait)
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    assert!(app.screen().shows("Open report.qmd"));
    app.wait_for_within("id:py-report-methods", wait).unwrap();
    for words in [
        "Methods, as the report writes them",
        "OmicVerse’s Wilcoxon rank-sum test compared each testable cluster with the other cells.",
        "Protection not confirmed for this kernel during the recorded run.",
    ] {
        assert!(app.screen().shows(words), "{words}\n{}", texts(&app));
    }
    // Without a kernel the footer waits for Python, as R's waits for R;
    // the rail says the report is written.
    app.wait_for_within("id:guide-step-rail >> text:Report written", wait)
        .unwrap();
    assert!(
        app.screen()
            .matches("id:guided-run >> text:Write Again")
            .unwrap()
    );
    let report = Path::new(&project).join("report.qmd");
    let mut changed = std::fs::read_to_string(&report).unwrap();
    changed.push_str("\nMy own note.\n");
    std::fs::write(&report, &changed).unwrap();
    guide(&mut app, "run");
    app.wait_for_within("text:Wrote report-2.qmd.", wait)
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    let saved: GuidedAnalysis = call(
        &socket,
        Call::GuidedRead {
            project: project.clone(),
        },
    );
    assert_eq!(saved.report_file.as_deref(), Some("report-2.qmd"));
    let report_step = saved
        .steps
        .iter()
        .find(|s| s.id == GuidedStepId::Report)
        .unwrap();
    assert_eq!(report_step.status, GuidedStatus::Done);
    assert_eq!(report_step.outputs, ["report-2.qmd"]);
    assert_eq!(std::fs::read_to_string(&report).unwrap(), changed);
    assert!(Path::new(&project).join("report-2.qmd").is_file());

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
