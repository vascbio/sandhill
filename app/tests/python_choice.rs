//! Choosing Python for a guided single-cell analysis, and getting it
//! ready, on nsh's headless driver with no window (drawn in
//! `docs/design/ui/single-cell-python/screens-page.html`): R and Python
//! offers sandhill-omicverse with Make… and shows its review (both
//! commands, the size measured for this computer, the privacy line) without
//! installing anything (in Settings); the main window's Start an Analysis
//! asks "Work in R or Python?" after
//! Single-cell RNA-seq, says what Python needs, opens "How the two differ",
//! and makes a Python analysis whose record reads back as Python.
//!
//! Against a test-owned sandhilld whose environment is cleared (this Mac's
//! shell may point at a person's own OmicVerse), a temporary home with a
//! stand-in mamba that refuses to run, and made-up 10x data. Nothing here
//! installs or starts Python. A file of its own, so its `HOME` is its own
//! process's. Skips (with a message) when sandhilld isn't built or this
//! computer has no pin list.

#![cfg(target_os = "macos")]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use nsh_core::geometry::{px, size};
use nsh_core::platform::Os;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use sandhill_proto::{
    Call, GuidedAnalysis, GuidedKind, GuidedLanguage, GuidedPythonPinState, GuidedPythonReadiness,
    GuidedStepId, client,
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

/// Made-up 10x data: one sample's filtered matrix, as Cell Ranger writes
/// it (two genes' worth of counts for three cells).
fn sample(lab: &Path, name: &str) -> PathBuf {
    let matrix = lab.join(name).join("outs/filtered_feature_bc_matrix");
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
    lab.join(name)
}

#[test]
fn python_is_chosen_and_sandhill_omicverse_reviewed_without_installing() {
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
    let ctrl1 = sample(&lab, "ctrl1");
    // A stand-in mamba that refuses to run: the review can name it, and
    // nothing could install even if Make were pressed (it isn't).
    let forge = home.join("miniforge3");
    std::fs::create_dir_all(forge.join("conda-meta")).unwrap();
    std::fs::create_dir_all(forge.join("bin")).unwrap();
    let mamba = forge.join("bin/mamba");
    std::fs::write(&mamba, "#!/bin/sh\nexit 1\n").unwrap();
    std::fs::set_permissions(&mamba, std::fs::Permissions::from_mode(0o755)).unwrap();
    // The first-run R and Python set-up was put off.
    std::fs::create_dir_all(home.join(".sandhill/app")).unwrap();
    std::fs::write(
        home.join(".sandhill/app/gpui.json"),
        r#"{"environmentSetupDeferred":true}"#,
    )
    .unwrap();

    // The daemon sees only the test's home: no shell's conda or Python.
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
        .envs(common::daemon_env(dir.path(), false))
        .stdin(Stdio::null())
        .stderr(log)
        .spawn()
        .unwrap();
    support::wait_for_daemon(&socket, &mut serve);
    let stop = |serve: &mut std::process::Child| {
        let _ = serve.kill();
        let _ = serve.wait();
    };

    let pin: GuidedPythonReadiness = call(
        &socket,
        Call::GuidedPythonReadiness {
            kernel: None,
            project: None,
        },
    );
    if pin.pinned.state == GuidedPythonPinState::UnsupportedPlatform {
        eprintln!("skipping: this computer has no sandhill-omicverse list");
        stop(&mut serve);
        return;
    }
    assert_eq!(pin.pinned.state, GuidedPythonPinState::NotMade, "{pin:?}");
    let folder = forge.join("envs/sandhill-omicverse");
    assert_eq!(pin.pinned.folder.as_deref(), Some(folder.to_str().unwrap()));
    // The size the language step gives: on disk when measured, else the
    // download.
    let measured = pin.pinned.measurements.unwrap();
    let about =
        sandhill::units::file_size(measured.installed_bytes.unwrap_or(measured.download_bytes));
    let download = sandhill::units::file_size(measured.download_bytes);

    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&dir, &exe, false);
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
    sandhill::init().unwrap();

    let mut config = EngineConfig::new(nsh_core::element::Root::of::<sandhill::App>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(1400.0), px(1100.0));
    let mut app = Headless::start(config).unwrap();
    let wait = Duration::from_secs(60);
    // The main window's Start page, on Start an Analysis.
    app.wait_for_within("id:start-page", wait).unwrap();
    app.wait_for_within("text:What do you have?", wait).unwrap();

    // Settings → R and Python: sandhill-omicverse offered as its own row,
    // with what it is for and that the person's own Python stays as it is.
    app.press("id:main-menu").unwrap();
    app.wait_for_within("id:mm-welcome", wait).unwrap();
    app.press("id:mm-welcome").unwrap();
    app.wait_for_within("id:page-ready", wait).unwrap();
    app.press("id:page-ready").unwrap();
    app.wait_for_within("id:omicverse-offer >> text:sandhill-omicverse", wait)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.wait_for_within(
        "id:omicverse-offer >> text:For single-cell analyses in Python: OmicVerse 2.4.3 and what it needs, at the versions Sandhill tested. Your own Python stays as it is.",
        wait,
    )
    .unwrap();

    // Make… shows the review: what and where, why, the measured download
    // and free space, the tool, both commands, the privacy line, Cancel
    // and Make.
    app.press("id:omicverse-make").unwrap();
    app.wait_for_within("id:omicverse-review", wait).unwrap();
    let review = |words: &str| format!("id:omicverse-review >> text:{words}");
    app.wait_for_within(
        &review(&format!(
            "Make sandhill-omicverse with Python 3.12, OmicVerse 2.4.3 and the packages on Sandhill's tested list in {}.",
            folder.display()
        )),
        wait,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    for words in [
        "Why: the guided single-cell analysis in Python. Sandhill then links anndataoom-fast to the OpenMP library from conda-forge’s llvm-openmp in this environment.".to_owned(),
        "Tool: mamba for what conda-forge has at these versions, then pip for OmicVerse and the few packages it doesn't.".to_owned(),
        format!("/^About {download} to download · .+ free/"),
        "/^Sandhill sets up a block for OmicVerse’s known location lookup and usage report/"
            .to_owned(),
        "omicverse 2.4.3".to_owned(),
        "/mamba' 'create'/".to_owned(),
        "/'-m' 'pip'/".to_owned(),
    ] {
        assert!(
            app.screen().matches(&review(&words)).unwrap(),
            "{words}\n{:?}",
            app.screen().texts()
        );
    }
    assert!(
        app.screen()
            .matches("id:omicverse-review >> id:install-run >> text:Make")
            .unwrap()
    );
    // Cancel: nothing was made.
    app.press("id:omicverse-review >> label:Cancel").unwrap();
    app.wait_for_gone("id:omicverse-review", wait).unwrap();
    assert!(!folder.exists(), "the review made {}", folder.display());

    // Single-cell FASTQ reaches the language, reads and place in order, on
    // the main window's Start page.
    app.wait_for_within("text:What do you have?", wait).unwrap();
    app.press("id:analysis-own-data").unwrap();
    app.press("id:analysis-single-cell").unwrap();
    app.wait_for_within("text:What do you start from?", wait)
        .unwrap();
    app.press("id:analysis-from-fastq").unwrap();
    app.wait_for_within("id:analysis-language-python >> text:Count the reads, then use OmicVerse. Twelve steps, saving .h5ad files.", wait).unwrap();
    app.press("id:analysis-language-python").unwrap();
    app.wait_for_within("text:Your reads", wait).unwrap();
    let fastqs = lab.join("fastqs");
    std::fs::create_dir_all(&fastqs).unwrap();
    for mate in [1, 2] {
        std::fs::write(
            fastqs.join(format!("Sample_R{mate}.fq")),
            format!("@read/{mate}\nACGT\n+\nIIII\n"),
        )
        .unwrap();
    }
    app.on_pick_paths(vec![fastqs]).unwrap();
    app.press("id:analysis-choose-reads").unwrap();
    app.wait_for_within("text:/^1 library, paired reads/", wait)
        .unwrap();
    app.press("id:analysis-reads-continue").unwrap();
    app.wait_for_within("text:Name and place", wait).unwrap();
    for heading in [
        "Your reads",
        "Work in R or Python?",
        "What do you start from?",
    ] {
        app.press("id:analysis-back").unwrap();
        app.wait_for_within(&format!("text:{heading}"), wait)
            .unwrap();
    }

    // A prepared matrix still follows the original Python Guide.
    app.press("id:analysis-from-table").unwrap();
    app.wait_for_within("text:Work in R or Python?", wait)
        .unwrap();
    app.wait_for_within(
        "id:analysis-language-r >> text:/^Seurat and scop: eight steps, saving .rds files./",
        wait,
    )
    .unwrap();
    app.wait_for_within(
        "id:analysis-language-python >> text:OmicVerse, in its own order and defaults: nine steps, saving .h5ad files.",
        wait,
    )
    .unwrap();
    // Python's line: sandhill-omicverse isn't made yet, with its size.
    app.wait_for_within(
        &format!(
            "id:analysis-language-python >> text:Needs its own environment, sandhill-omicverse: about {about}, made once on R and Python before the first step."
        ),
        wait,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    // How the two differ opens the comparison in place, and closes it.
    app.press("id:analysis-compare").unwrap();
    app.wait_for_within(
        "id:analysis-compare-table >> text:Leiden, resolution chosen automatically",
        wait,
    )
    .unwrap();
    assert!(
        app.screen()
            .matches("id:analysis-compare-table >> text:Per sample: 2.5 deviations below or 5 above the median")
            .unwrap()
    );
    app.press("id:analysis-compare").unwrap();
    app.wait_for_gone("id:analysis-compare-table", wait)
        .unwrap();
    // Back goes through the input choice to the kinds.
    app.press("id:analysis-back").unwrap();
    app.wait_for_within("text:What do you start from?", wait)
        .unwrap();
    app.press("id:analysis-back").unwrap();
    app.wait_for_within("text:What did you sequence?", wait)
        .unwrap();
    app.press("id:analysis-single-cell").unwrap();
    app.wait_for_within("text:What do you start from?", wait)
        .unwrap();
    app.press("id:analysis-from-table").unwrap();
    app.wait_for_within("text:Work in R or Python?", wait)
        .unwrap();

    // Python, though it isn't ready: on to the files; Back comes back to
    // the language.
    app.press("id:analysis-language-python").unwrap();
    app.wait_for_within("text:Your files", wait).unwrap();
    app.press("id:analysis-back").unwrap();
    app.wait_for_within("text:Work in R or Python?", wait)
        .unwrap();
    app.press("id:analysis-language-python").unwrap();
    app.wait_for_within("text:Your files", wait).unwrap();
    app.on_pick_paths(vec![ctrl1.clone()]).unwrap();
    app.press("id:analysis-choose-input").unwrap();
    app.wait_for_within("id:analysis-remove-sample-0", wait)
        .unwrap();
    app.press("id:analysis-files-continue").unwrap();
    app.wait_for_within("text:Name and place", wait).unwrap();
    app.press("id:analysis-create").unwrap();

    // The record reads back as a Python analysis, with Python's nine steps.
    let made = lab.join("ctrl1 analysis");
    for _ in 0..600 {
        if made.join(".sandhill/analysis.json").exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let analysis: GuidedAnalysis = call(
        &socket,
        Call::GuidedRead {
            project: made.to_string_lossy().into_owned(),
        },
    );
    assert_eq!(analysis.kind, GuidedKind::SingleCell);
    assert_eq!(analysis.language, GuidedLanguage::Python);
    assert_eq!(analysis.steps.len(), 9);
    assert!(
        analysis
            .steps
            .iter()
            .any(|step| step.id == GuidedStepId::Normalise)
    );

    drop(app);
    stop(&mut serve);
}
