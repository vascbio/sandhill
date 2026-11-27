//! A single-cell analysis in Python on nsh's headless driver, with no
//! window, when the only Python on the computer has no OmicVerse: the
//! Guide names the language in its header and has Python's nine steps,
//! starts no kernel, and says what is missing, with Open R and Python on
//! the page and in the footer, on Your samples and on Marker genes.
//!
//! Against a test-owned sandhilld whose environment is cleared (this Mac's
//! shell may point at a person's own OmicVerse), a temporary home, made-up
//! 10x data and a Python found without OmicVerse. Nothing here installs or
//! starts OmicVerse. A file of its own, so its `HOME` is its own process's.
//! Skips (with a message) when sandhilld isn't built or no such Python is
//! found.

#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use nsh_core::geometry::{px, size};
use nsh_core::platform::Os;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use sandhill_proto::{
    Call, GuidedKind, GuidedLanguage, GuidedOmicverseCompatibility, GuidedPythonReadiness,
    KernelspecInfo, SessionInfo, client,
};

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

/// A Python without OmicVerse, standing for a person's own Python.
fn plain_python(home: &Path) -> Option<PathBuf> {
    ["/opt/homebrew/bin/python3", "/usr/local/bin/python3"]
        .into_iter()
        .map(PathBuf::from)
        .filter(|python| python.is_file())
        .find(|python| {
            support::interpreter_probe(
                python,
                &[
                    "-I",
                    "-c",
                    "import importlib.util, sys; sys.exit(importlib.util.find_spec('omicverse') is not None)",
                ],
                home,
            )
            .is_some_and(|output| output.status.success())
        })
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

#[test]
fn a_python_analysis_without_omicverse_says_what_is_missing() {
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
    std::fs::create_dir_all(&home).unwrap();
    let Some(python) = plain_python(&home) else {
        eprintln!("skipping: no Python without OmicVerse in /opt/homebrew/bin or /usr/local/bin");
        return;
    };

    // Made-up 10x data: one sample's filtered matrix, as Cell Ranger
    // writes it (three genes' worth of counts for three cells).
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
    // That Python as a kernel only the test's daemon sees.
    let kernel = home.join("jupyter/kernels/plain-python");
    std::fs::create_dir_all(&kernel).unwrap();
    std::fs::write(
        kernel.join("kernel.json"),
        serde_json::json!({
            "argv": [python, "-m", "ipykernel_launcher", "-f", "{connection_file}"],
            "display_name": "Plain Python",
            "language": "python"
        })
        .to_string(),
    )
    .unwrap();

    // The daemon sees only the test's home: no conda, no shell's Python.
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
        .env("MPLCONFIGDIR", home.join("matplotlib"))
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .env("PYTHONNOUSERSITE", "1")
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
            name: "ctrl1 analysis".into(),
            inputs: vec![lab.join("ctrl1").to_string_lossy().into_owned()],
            sheet: None,
        },
    );
    // The state comes from the probe the Guide makes: the daemon lists the
    // kernel and reads its Python without OmicVerse.
    let kernels: Vec<KernelspecInfo> = call(
        &socket,
        Call::ListProjectKernelspecs {
            path: project.clone(),
        },
    );
    assert!(
        kernels.iter().any(|k| k.name == "plain-python"),
        "{kernels:?}"
    );
    let ready: GuidedPythonReadiness = call(
        &socket,
        Call::GuidedPythonReadiness {
            kernel: Some("plain-python".into()),
            project: Some(project.clone()),
        },
    );
    assert!(ready.pinned.kernel.is_none(), "{ready:?}");
    assert_eq!(
        ready.selected.as_ref().map(|s| s.compatibility),
        Some(GuidedOmicverseCompatibility::Missing),
        "{ready:?}"
    );

    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        std::env::set_var("SANDHILL_DAEMON", &exe);
        std::env::set_var("SANDHILL_SOCKET", &socket);
        std::env::set_var("SANDHILL_STATE_DIR", &state);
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
    app.wait_for_within("text:File → Open Folder… (⌘O) to open a project.", wait)
        .unwrap();
    app.on_pick_paths(vec![PathBuf::from(&project)]).unwrap();
    app.press_key("mod+o").unwrap();

    // Made by Start an Analysis, so trusted: the Guide opens with Python's
    // nine steps and the language in its header.
    app.wait_for_within("id:guide-header", wait).unwrap();
    app.wait_for_within("text:Single-cell RNA-seq · Python · 1 sample", wait)
        .unwrap();
    for step in [
        "1 Your samples",
        "2 Quality check",
        "3 Normalise",
        "4 Clusters",
        "9 Report",
    ] {
        app.wait_for_within(&format!("text:{step}"), wait).unwrap();
    }
    assert!(
        app.screen()
            .shows("which genes vary, and the main differences between cells")
    );

    // No Python with OmicVerse: what is missing, on the page and in the
    // footer, and the way to R and Python.
    let missing = "Missing Python packages: omicverse.";
    app.wait_for_within(&format!("id:guided-footer >> text:{missing}"), wait)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    assert_eq!(app.screen().count(&format!("text:{missing}")).unwrap(), 2);
    app.wait_for_within("id:py-open-ready", wait).unwrap();
    app.wait_for_within("id:guided-open-ready", wait).unwrap();
    assert!(app.screen().enabled("id:guided-open-ready").unwrap());
    assert!(
        app.screen()
            .matches("id:guided-open-ready >> text:Open R and Python")
            .unwrap()
    );
    assert!(!app.screen().enabled("id:guided-continue").unwrap());
    assert!(!app.screen().matches("id:sc-read-samples").unwrap());
    // It brings Welcome up on R and Python for the project's device, This
    // Mac here (Juanjose, 2026-11-27, the device rule).
    app.press("id:guided-open-ready").unwrap();
    app.wait_for_within("id:device-tab-local", wait).unwrap();
    assert!(
        app.screen()
            .accessibility_state("id:device-tab-local")
            .unwrap()
            .selected
    );
    let row = app
        .screen()
        .view_style("id:welcome-sidebar >> id:page-ready")
        .unwrap()
        .unwrap();
    assert_eq!(row.background_color, Some(0xFFFFFFFF), "{row:?}");

    // Marker genes onward say the same, with Run off: every step has its
    // Python screen now.
    app.press("id:guided-step-5").unwrap();
    app.wait_for_within(&format!("id:guided-footer >> text:{missing}"), wait)
        .unwrap();
    assert!(
        app.screen()
            .matches("id:guided-run >> text:Find Marker Genes")
            .unwrap()
    );
    assert!(!app.screen().enabled("id:guided-run").unwrap());
    assert!(
        !app.screen()
            .shows("This step isn't ready in Python yet: it comes with a later Sandhill.")
    );

    // The Guide started no kernel: not R, not that Python.
    let sessions: Vec<SessionInfo> = call(&socket, Call::ListSessions);
    assert!(
        !sessions
            .iter()
            .any(|s| s.project.as_deref() == Some(project.as_str())),
        "{sessions:?}"
    );

    drop(app);
    support::stop_app_daemons(&state);
    let _ = serve.kill();
    let _ = serve.wait();
}
