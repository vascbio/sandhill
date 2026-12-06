//! Start Again in the other language, on nsh's headless driver with no
//! window (drawn as `startAgain` in
//! `docs/design/ui/single-cell-python/screens-page.html`): an R single-cell
//! analysis's ☰ menu has Start Again in Python…, set apart; its card says
//! what the new analysis is and that this one stays as it is; Escape is
//! Cancel; Start Again in Python makes the new analysis beside the first,
//! with the same sample and no results, and opens it. A bulk analysis has
//! no such row. The Guide's other ways to start again open Welcome (stage
//! 4 of `docs/design/done/welcome-back-plan.md`, as before 2026-12-01): Start an
//! Analysis… on Start an Analysis, on the analysis's device; Use a Server…
//! with the Connect to Server card.
//!
//! Against a test-owned sandhilld whose environment is cleared, a temporary
//! home and made-up 10x data. Nothing here starts R or Python. A file of
//! its own, so its `HOME` is its own process's. Skips (with a message) when
//! sandhilld isn't built.

#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use nsh_testing::Headless;
use sandhill_proto::{Call, GuidedAnalysis, GuidedKind, GuidedLanguage, GuidedStatus, client};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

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

#[test]
fn an_r_analysis_starts_again_in_python_beside_itself() {
    let Some(exe) = support::sandhilld() else {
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
    std::fs::create_dir_all(&checks).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    // Made-up 10x data: one sample's filtered matrix, as Cell Ranger
    // writes it.
    let matrix = lab.join("ctrl1/outs/filtered_feature_bc_matrix");
    std::fs::create_dir_all(&matrix).unwrap();
    std::fs::write(matrix.join("barcodes.tsv"), "AAAC-1\nAAAG-1\nAACT-1\n").unwrap();
    std::fs::write(
        matrix.join("features.tsv"),
        "ENSG1\tMT-CO1\tGene Expression\nENSG2\tACTB\tGene Expression\n",
    )
    .unwrap();
    std::fs::write(
        matrix.join("matrix.mtx"),
        "%%MatrixMarket matrix coordinate integer general\n%\n2 3 4\n1 1 1\n2 1 5\n2 2 4\n2 3 3\n",
    )
    .unwrap();
    let counts = lab.join("counts.csv");
    std::fs::write(
        &counts,
        "gene,ctrl_1,ctrl_2,trt_1,trt_2\nENSG00000141510,120,98,300,280\n",
    )
    .unwrap();

    // The daemon sees only the test's home: no R, no shell's Python.
    let log = std::fs::File::create(root.join("daemon.log")).unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env_clear()
            .env("HOME", &home)
            .env("PATH", "/usr/bin:/bin")
            .env("JUPYTER_DATA_DIR", home.join("jupyter"))
            .env("IPYTHONDIR", home.join("ipython"))
            .env("MPLCONFIGDIR", home.join("matplotlib"))
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .env("PYTHONNOUSERSITE", "1")
            .envs(common::daemon_env(dir.path(), false))
            .stdin(Stdio::null())
            .stderr(log),
        &socket,
    );

    let project: String = call(
        &socket,
        Call::GuidedCreate {
            language: GuidedLanguage::R,
            kind: GuidedKind::SingleCell,
            parent: lab.to_string_lossy().into_owned(),
            name: "kang-pbmc".into(),
            inputs: vec![lab.join("ctrl1").to_string_lossy().into_owned()],
            sheet: None,
        },
    );
    let bulk: String = call(
        &socket,
        Call::GuidedCreate {
            language: GuidedLanguage::R,
            kind: GuidedKind::BulkRnaseq,
            parent: lab.to_string_lossy().into_owned(),
            name: "counts analysis".into(),
            inputs: vec![counts.to_string_lossy().into_owned()],
            sheet: None,
        },
    );

    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        std::env::set_var("SANDHILL_CHECKS", &checks);
        support::set_daemon(&dir, &exe, &state, false);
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
    let sibling = lab.join("kang-pbmc (Python)");
    support::settings_already_asked(&home, Path::new(&project));
    support::settings_already_asked(&home, &sibling);
    support::settings_already_asked(&home, Path::new(&bulk));
    sandhill::init().unwrap();

    let config = support::app_config(1650.0, 962.0);
    let mut app = Headless::start(config).unwrap();
    let wait = Duration::from_secs(60);
    app.wait_for_within("id:welcome-sidebar", wait).unwrap();

    // A bulk analysis's menu has no Start Again.
    app.on_pick_paths(vec![PathBuf::from(&bulk)]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:guide-header >> text:/^Bulk RNA-seq/", wait)
        .unwrap();
    app.press("id:main-menu").unwrap();
    app.wait_for_within("id:mm-guided-layout", wait).unwrap();
    assert!(!app.screen().matches("id:mm-start-again").unwrap());
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:main-menu-list", wait).unwrap();

    // The R single-cell analysis: its menu offers Python.
    app.on_pick_paths(vec![PathBuf::from(&project)]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within(
        "id:guide-header >> text:/^Single-cell RNA-seq · 1 sample/",
        wait,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.press("id:main-menu").unwrap();
    app.wait_for_within("id:mm-start-again >> text:Start Again in Python…", wait)
        .unwrap();
    // Set apart from the Guide's rows above and the project's below.
    let y = |app: &Headless, selector: &str| {
        app.screen()
            .layout(selector)
            .unwrap()
            .unwrap_or_else(|| panic!("{selector}"))
            .bounds
            .origin
            .y
            .0
    };
    let (close_guide, again, settings) = (
        y(&app, "id:mm-guide"),
        y(&app, "id:mm-start-again"),
        y(&app, "id:mm-settings"),
    );
    assert!(close_guide < again && again < settings);
    app.press("id:mm-start-again").unwrap();

    // The card says what the new analysis is; Escape is Cancel.
    app.wait_for_within("id:start-again-card >> text:Start again in Python?", wait)
        .unwrap();
    for words in [
        "Sandhill makes a new analysis, kang-pbmc (Python), with the same data and samples and no results. It works through Python's nine steps with OmicVerse, saving .h5ad files.",
        "This analysis stays as it is. Tables can be opened by either; .rds files can't be read in Python.",
    ] {
        assert!(
            app.screen()
                .matches(&format!("id:start-again-card >> text:{words}"))
                .unwrap(),
            "{words}\n{:?}",
            app.screen().texts()
        );
    }
    assert!(
        app.screen()
            .matches("id:start-again-go >> text:Start Again in Python")
            .unwrap()
    );
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:start-again-card", wait).unwrap();
    assert!(!sibling.exists(), "Cancel made {}", sibling.display());

    // Start Again in Python: the new analysis, beside the first, opens.
    app.press("id:main-menu").unwrap();
    app.press("id:mm-start-again").unwrap();
    app.wait_for_within("id:start-again-go", wait).unwrap();
    app.press("id:start-again-go").unwrap();
    app.wait_for_gone("id:start-again-card", wait)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.wait_for_within(
        "id:guide-header >> text:/^Single-cell RNA-seq · Python/",
        wait,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    let made: GuidedAnalysis = call(
        &socket,
        Call::GuidedRead {
            project: sibling.to_string_lossy().into_owned(),
        },
    );
    assert_eq!(made.kind, GuidedKind::SingleCell);
    assert_eq!(made.language, GuidedLanguage::Python);
    assert_eq!(made.name, "kang-pbmc (Python)");
    assert_eq!(made.steps.len(), 9);
    assert!(
        made.steps
            .iter()
            .all(|step| step.status == GuidedStatus::NotRun),
        "{:?}",
        made.steps
    );
    let first: GuidedAnalysis = call(&socket, Call::GuidedRead { project });
    assert_eq!(first.language, GuidedLanguage::R);
    assert_eq!(made.inputs.len(), first.inputs.len());
    assert_eq!(made.inputs[0].file, first.inputs[0].file);

    // The Guide's Start an Analysis… (a single-sample ATAC result's, and
    // the Guide's Start Again): Welcome, shown, on Start an Analysis; the
    // Guide's Use a Server…: Welcome with the Connect to Server card.
    let welcome_shows = |app: &mut Headless| {
        for _ in 0..100 {
            if app
                .window_state("welcome")
                .unwrap()
                .is_some_and(|w| w.visible)
            {
                return;
            }
            app.wait(Duration::from_millis(100)).unwrap();
        }
        panic!("Welcome never showed: {:?}", app.window_state("welcome"));
    };
    std::fs::write(checks.join("commands"), "guide start-an-analysis\n").unwrap();
    welcome_shows(&mut app);
    app.wait_for_within("id:welcome-page >> text:What do you have?", wait)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    assert!(!app.screen().matches("id:start-capsule").unwrap());
    app.press_window_close("welcome").unwrap();
    // The check aid runs the lines added since.
    std::fs::write(
        checks.join("commands"),
        "guide start-an-analysis\nguide use-server\n",
    )
    .unwrap();
    welcome_shows(&mut app);
    app.wait_for_within("id:server-field", wait).unwrap();
    app.press("text:Cancel").unwrap();
    app.wait_for_gone("id:server-field", wait).unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
