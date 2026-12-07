//! A notebook run in a guided analysis leaves the Guide's R where it is
//! (`quick_session_changed` in `src/quick/session.rs`): the Guide reads
//! the count table into its own R, then a notebook's cell runs a while in
//! the notebook's own R, which the Console turns to. The Guide stays with
//! its table: no table tab opens on the notebook's R, where the table
//! isn't, and the table isn't read there. Before, the Guide moved to the
//! notebook's R and read the table there while the cell ran, which the
//! daemon refused as busy, leaving a tab that said "no variable named".
//!
//! Skips (with a message) unless sandhilld is built and R has IRkernel
//! and jsonlite. R's installed libraries are only read. A file of its
//! own, so its `HOME` is its own process's.

#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use nsh_testing::Headless;
use sandhill_proto::{Call, GuidedKind, GuidedLanguage, SessionInfo, SessionStatus, Variables};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::recovery;

/// What the Guide and the notebook load in R.
const PACKAGES: &[&str] = &["IRkernel", "jsonlite"];

/// The count table's variable in R, named after its file.
const TABLE: &str = "hasmc_counts";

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
    let r = String::from_utf8(output.stdout).ok()?;
    let r = PathBuf::from(r.trim());
    r.is_absolute().then_some(r)
}

/// The project's running sessions, oldest first.
fn sessions(socket: &Path, project: &str) -> Vec<SessionInfo> {
    let mut found: Vec<SessionInfo> =
        recovery::call::<Vec<SessionInfo>>(socket, Call::ListSessions)
            .into_iter()
            .filter(|s| s.status == SessionStatus::Running && s.project.as_deref() == Some(project))
            .collect();
    found.sort_by_key(|s| s.created_ms);
    found
}

/// The names of `session`'s variables; none while it is busy.
fn variables(socket: &Path, session: &str) -> Vec<String> {
    let listed = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let client = sandhill_proto::client::Client::connect_unix(socket).await?;
            client
                .call::<Variables>(Call::ListVariables {
                    session: session.into(),
                    path: Vec::new(),
                })
                .await
        });
    listed
        .map(|v| v.variables.into_iter().map(|v| v.name).collect())
        .unwrap_or_default()
}

/// Polls every 50 ms, for up to `limit`, until `ready` gives a value.
fn wait<T>(
    app: &mut Headless,
    limit: Duration,
    what: &str,
    mut ready: impl FnMut() -> Option<T>,
) -> T {
    let start = Instant::now();
    loop {
        if let Some(found) = ready() {
            return found;
        }
        assert!(
            start.elapsed() < limit,
            "{what} didn't happen within {limit:?}\n{:?}",
            app.screen().texts()
        );
        app.next_change(Duration::from_millis(50)).unwrap();
    }
}

/// What the screen says when a table tab can't find its table, or the
/// Guide couldn't read it.
fn broken(app: &Headless) -> Vec<String> {
    app.screen()
        .texts()
        .into_iter()
        .filter(|t| {
            t.contains("Could not read the table")
                || t.contains("no variable named")
                || t.contains("the session is busy")
        })
        .map(str::to_owned)
        .collect()
}

#[test]
fn a_notebook_run_leaves_the_guide_and_its_table_in_its_own_r() {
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
    // The Guide's R and the notebook's: IRkernel, registered in the test's
    // home.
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
    // Human counts: Ensembl genes in human aortic smooth muscle cells.
    let counts = lab.join(format!("{TABLE}.csv"));
    std::fs::write(
        &counts,
        "gene,HASMC_Con_1,HASMC_Con_2,HASMC_Exp_1,HASMC_Exp_2\n\
         ENSG00000141510,120,98,300,280\n\
         ENSG00000012048,40,52,15,18\n\
         ENSG00000139618,8,9,9,8\n\
         ENSG00000133392,900,870,1500,1430\n",
    )
    .unwrap();
    let mut serve = recovery::serve(&exe, &home, &state, None);
    let socket = state.join("sandhilld.sock");
    let project: String = recovery::call(
        &socket,
        Call::GuidedCreate {
            language: GuidedLanguage::R,
            kind: GuidedKind::BulkRnaseq,
            parent: lab.to_string_lossy().into_owned(),
            name: "HASMC counts".into(),
            inputs: vec![counts.to_string_lossy().into_owned()],
            sheet: None,
        },
    );
    // A notebook of the analysis whose cell takes a while, in its own R.
    std::fs::write(
        Path::new(&project).join("look.ipynb"),
        serde_json::json!({
            "cells": [
                {"cell_type": "markdown", "id": "intro", "metadata": {},
                 "source": "# A slow cell"},
                {"cell_type": "code", "id": "slow", "metadata": {}, "outputs": [],
                 "execution_count": null,
                 "source": "Sys.sleep(12)\ncat('slept\\n')"}
            ],
            "metadata": {"kernelspec": {"name": "ir", "language": "R",
                                        "display_name": "Test IRkernel"}},
            "nbformat": 4,
            "nbformat_minor": 5
        })
        .to_string(),
    )
    .unwrap();

    let mut app = recovery::open(&dir.app_daemon(&exe).unwrap(), &home, &state, &project);
    let long = Duration::from_secs(120);

    // The Guide reads the count table into its own R, which then is idle.
    let guide = wait(&mut app, long, "the Guide's R reading the table", || {
        let found = sessions(&socket, &project);
        let [only] = found.as_slice() else {
            return None;
        };
        (only.pending_runs == 0 && variables(&socket, &only.id).iter().any(|v| v == TABLE))
            .then(|| only.id.clone())
    });
    assert!(
        !app.screen().matches("id:data-tabs").unwrap(),
        "no table tab at the start: the Guide is in front"
    );

    // The notebook, from Files in the full layout, and its slow cell run.
    app.press("id:main-menu").unwrap();
    app.press("id:mm-guided-layout").unwrap();
    app.wait_for_within("id:tab-files", long).unwrap();
    app.press("id:tab-files").unwrap();
    app.wait_for_within("text:look.ipynb", long).unwrap();
    app.press("text:look.ipynb").unwrap();
    app.wait_for_within("id:run-1", long).unwrap();
    app.press("id:run-1").unwrap();

    // The notebook's own R starts and runs the cell, then is idle again.
    let notebook = wait(&mut app, long, "the notebook's R running the cell", || {
        sessions(&socket, &project)
            .into_iter()
            .find(|s| s.id != guide && s.pending_runs > 0)
            .map(|s| s.id)
    });
    wait(&mut app, long, "the notebook's cell finishing", || {
        sessions(&socket, &project)
            .iter()
            .any(|s| s.id == notebook && s.pending_runs == 0)
            .then_some(())
    });
    // A moment for anything the switch set going to show.
    let settle = Instant::now();
    while settle.elapsed() < Duration::from_secs(3) {
        let _ = app.next_change(Duration::from_millis(100));
    }

    // No table tab opened on the notebook's R, nothing says the table
    // can't be read, and the table stays in the Guide's R only.
    let shown = broken(&app);
    assert!(shown.is_empty(), "the screen says {shown:?}");
    assert!(
        !app.screen().matches("id:data-tabs").unwrap(),
        "a table tab opened: {:?}",
        app.screen().texts()
    );
    assert!(
        variables(&socket, &guide).iter().any(|v| v == TABLE),
        "the Guide's R keeps the table"
    );
    let theirs = variables(&socket, &notebook);
    assert!(
        !theirs.iter().any(|v| v == TABLE),
        "the table was read into the notebook's R: {theirs:?}"
    );
    // The notebook stays in front, its cell's output shown.
    app.wait_for_within("text:slept", long).unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
