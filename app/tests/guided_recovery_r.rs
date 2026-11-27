//! The Guide's R stopping while the Quality check runs
//! (`support/recovery.rs`): the step says R stopped, and its Run starts R
//! again in the project and finishes the step.
//!
//! Skips (with a message) unless sandhilld is built, R has IRkernel and the
//! single-cell packages the Quality check uses, and the PBMC3k matrix is
//! local. R's installed libraries are only read. A file of its own, so its
//! `HOME` is its own process's.

#![cfg(target_os = "macos")]

use std::path::PathBuf;

use sandhill_proto::{Call, GuidedKind, GuidedLanguage};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::recovery;

/// What the single-cell Quality check loads in R.
const PACKAGES: &[&str] = &[
    "IRkernel",
    "jsonlite",
    "Matrix",
    "Seurat",
    "SeuratObject",
    "scDblFinder",
    "ggplot2",
    "patchwork",
];

/// R's path, when it has every package the test needs.
fn r_with_packages(home: &std::path::Path) -> Option<PathBuf> {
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
    let r = String::from_utf8(output.stdout).ok()?;
    let r = PathBuf::from(r.trim());
    r.is_absolute().then_some(r)
}

#[test]
fn the_guide_starts_r_again_after_it_stops_mid_step() {
    let Some(exe) = recovery::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let Some(matrix) = recovery::pbmc3k() else {
        eprintln!("skipping: no local PBMC3k 10x matrix (SANDHILL_PBMC3K_MATRIX)");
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
    // The Guide's R: IRkernel, registered in the test's home.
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
    let mut serve = recovery::serve(&exe, &home, &state, &[]);
    let socket = state.join("sandhilld.sock");
    let project: String = recovery::call(
        &socket,
        Call::GuidedCreate {
            language: GuidedLanguage::R,
            kind: GuidedKind::SingleCell,
            parent: lab.to_string_lossy().into_owned(),
            name: "PBMC3k".into(),
            inputs: vec![matrix.to_string_lossy().into_owned()],
            sheet: None,
        },
    );

    let mut app = recovery::open(&exe, &home, &state, &project);
    recovery::stop_and_run_again(&mut app, &socket, &project, "R");

    drop(app);
    support::stop_app_daemons(&state);
    let _ = serve.kill();
    let _ = serve.wait();
}
