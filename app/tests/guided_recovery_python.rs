//! The Guide's Python stopping while the Quality check runs
//! (`support/recovery.rs`): the step says Python stopped, and its Run
//! starts the pinned sandhill-omicverse again in the project and finishes
//! the step.
//!
//! Skips (with a message) unless sandhilld is built,
//! `SANDHILL_TEST_OMICVERSE_ENV` names a conda environment called
//! sandhill-omicverse (read only: listed in the test home's
//! `~/.conda/environments.txt`, as `guided_python_pbmc3k.rs` does) and the
//! PBMC3k matrix is local. OmicVerse starts only in Sandhill's kernels,
//! with Sandhill's block. A file of its own, so its `HOME` is its own
//! process's.

#![cfg(target_os = "macos")]

use std::path::PathBuf;

use sandhill_proto::{Call, GuidedKind, GuidedLanguage, GuidedPythonReadiness};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::recovery;

const PIN: &str = "sandhill-omicverse";

#[test]
fn the_guide_starts_python_again_after_it_stops_mid_step() {
    let Some(exe) = recovery::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let Some(prefix) = std::env::var_os("SANDHILL_TEST_OMICVERSE_ENV")
        .map(PathBuf::from)
        .filter(|prefix| prefix.file_name().is_some_and(|name| name == PIN))
        .filter(|prefix| prefix.join("bin/python").is_file())
    else {
        eprintln!(
            "skipping: SANDHILL_TEST_OMICVERSE_ENV doesn't name a conda environment called {PIN}"
        );
        return;
    };
    let Some(matrix) = recovery::pbmc3k() else {
        eprintln!("skipping: no local PBMC3k 10x matrix (SANDHILL_PBMC3K_MATRIX)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (home, state, lab) = (root.join("home"), root.join("state"), root.join("lab"));
    for folder in [&home.join(".conda"), &lab] {
        std::fs::create_dir_all(folder).unwrap();
    }
    std::fs::write(
        home.join(".conda/environments.txt"),
        format!("{}\n", prefix.display()),
    )
    .unwrap();
    // One thread each, as in guided_python_pbmc3k.rs, until the pinned
    // environment loads a single OpenMP.
    let mut serve = recovery::serve(
        &exe,
        &home,
        &state,
        &[
            ("OPENBLAS_NUM_THREADS", "1"),
            ("OMP_NUM_THREADS", "1"),
            ("NUMBA_NUM_THREADS", "1"),
        ],
    );
    let socket = state.join("sandhilld.sock");
    let ready: GuidedPythonReadiness = recovery::call(
        &socket,
        Call::GuidedPythonReadiness {
            kernel: None,
            project: None,
        },
    );
    let missing = ready
        .selected
        .as_ref()
        .map(|selected| selected.missing_packages.clone());
    if ready.pinned.kernel.is_none() || missing.as_ref().is_none_or(|m| !m.is_empty()) {
        eprintln!("skipping: {PIN} can't run the steps here ({missing:?})");
        let _ = serve.kill();
        let _ = serve.wait();
        return;
    }
    let project: String = recovery::call(
        &socket,
        Call::GuidedCreate {
            language: GuidedLanguage::Python,
            kind: GuidedKind::SingleCell,
            parent: lab.to_string_lossy().into_owned(),
            name: "PBMC3k".into(),
            inputs: vec![matrix.to_string_lossy().into_owned()],
            sheet: None,
        },
    );

    let mut app = recovery::open(&exe, &home, &state, &project);
    recovery::stop_and_run_again(&mut app, &socket, &project, "Python");

    drop(app);
    support::stop_app_daemons(&state);
    let _ = serve.kill();
    let _ = serve.wait();
}
