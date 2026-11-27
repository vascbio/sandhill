//! A single-cell analysis in Python on the local PBMC3k copy, on nsh's
//! headless driver with no window: the Guide finds the pinned
//! sandhill-omicverse, reads Your samples in its kernel and shows its
//! checks word for word, then runs the Quality check, following what it
//! prints in the footer, and shows the tiles, each sample's table and the
//! checks as the analysis recorded them; then Normalise, Clusters, Marker
//! genes (its table opened from the file in the data explorer) and, with a
//! local copy of SCSA's database (`SANDHILL_SCSA_DB`), Name the clusters:
//! Suggest Names with SCSA opens the database's review, Cancel changes
//! nothing, and once the database is in the analysis SCSA suggests the
//! names, one used.
//!
//! Skips (with a message) unless `SANDHILL_TEST_OMICVERSE_ENV` names a
//! conda environment called sandhill-omicverse (it is listed in the test
//! home's `~/.conda/environments.txt`, so the daemon finds it as the pin;
//! nothing is installed into it or changed) and the PBMC3k matrix is at
//! `SANDHILL_PBMC3K_MATRIX` or `~/Documents/projects/sandhill-sample-real/
//! data/pbmc3k/filtered_gene_bc_matrices/hg19`. OmicVerse starts only in the
//! daemon's own kernel, which carries Sandhill's privacy block; before the
//! Guide uses it, an audit hook makes that kernel refuse any socket or
//! program, and the test fails if anything tried. The daemon's environment
//! is cleared, so this Mac's own environments aren't seen. A file of its
//! own, so its `HOME` is its own process's.

#![cfg(target_os = "macos")]

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use nsh_core::geometry::{px, size};
use nsh_core::platform::Os;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use sandhill_proto::{
    Call, EVENT_RUN_FINISHED, GuidedAnalysis, GuidedKind, GuidedLanguage, GuidedOutcome,
    GuidedPythonReadiness, GuidedStatus, GuidedStep, GuidedStepId, QuickRequest, SessionInfo,
    client,
};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

const PIN: &str = "sandhill-omicverse";

/// Record and stop outgoing requests even if a package catches the
/// exception (`crates/daemon/tests/guided_python.rs`). Run in the kernel
/// before the Guide's first step.
const OFFLINE: &str = r#"
import sys
network_attempts = []
def no_network(event, args):
    if event.startswith("socket.") and event not in ("socket.__new__", "socket.bind"):
        network_attempts.append((event, repr(args)[:200]))
        raise RuntimeError("Guide tried to use the network")
    if event in ("os.system", "os.exec", "os.posix_spawn", "subprocess.Popen"):
        # A downloader started outside Python would bypass its socket events.
        # Font and CPU discovery can query local system tools.
        executable = str(args[0]).rsplit("/", 1)[-1]
        cpu_query = (event == "subprocess.Popen" and executable == "sysctl"
                     and tuple(args[1]) == ("sysctl", "-n", "hw.physicalcpu"))
        if not cpu_query and executable not in ("fc-list", "fc-match", "system_profiler"):
            network_attempts.append((event, repr(args)[:200]))
            raise RuntimeError("Guide tried to run an unexpected program")
sys.addaudithook(no_network)
"#;

fn sandhilld() -> Option<PathBuf> {
    let path = std::env::var_os("SANDHILL_DAEMON")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/debug/sandhilld")
        });
    path.exists().then_some(path)
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}

/// One call to the test's daemon, on a connection of its own.
fn try_call<T: serde::de::DeserializeOwned>(socket: &Path, request: Call) -> client::Result<T> {
    runtime().block_on(async {
        tokio::time::timeout(Duration::from_secs(120), async {
            let client = client::Client::connect_unix(socket).await?;
            client.call::<T>(request).await
        })
        .await
        .expect("the test daemon didn't answer within two minutes")
    })
}

fn call<T: serde::de::DeserializeOwned>(socket: &Path, request: Call) -> T {
    try_call(socket, request).unwrap()
}

/// Runs `code` in `session` and waits (two minutes at most) for it to end
/// without an error.
fn execute(socket: &Path, session: &str, code: &str) {
    runtime().block_on(async {
        tokio::time::timeout(Duration::from_secs(120), async {
            let mut client = client::Client::connect_unix(socket).await.unwrap();
            client.subscribe(session, None).await.unwrap();
            let run = client.execute(session, code, None).await.unwrap();
            let mut errors = String::new();
            loop {
                let event = client
                    .next_event()
                    .await
                    .expect("the daemon closed the connection");
                if event.run.as_deref() != Some(run.run.as_str()) {
                    continue;
                }
                if event.msg_type == "error" {
                    errors.push_str(&event.content.to_string());
                }
                if event.msg_type == EVENT_RUN_FINISHED {
                    assert_eq!(event.content["status"], "ok", "{errors}");
                    break;
                }
            }
        })
        .await
        .expect("the Python kernel didn't finish within two minutes")
    });
}

fn count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (ix, c) in digits.chars().enumerate() {
        if ix > 0 && (digits.len() - ix).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[test]
fn a_python_analysis_reads_pbmc3k_and_checks_its_cells_with_omicverse() {
    let Some(exe) = sandhilld() else {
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
    let Some(matrix) = std::env::var_os("SANDHILL_PBMC3K_MATRIX")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| {
                PathBuf::from(home).join(
                    "Documents/projects/sandhill-sample-real/data/pbmc3k/filtered_gene_bc_matrices/hg19",
                )
            })
        })
        .filter(|path| path.is_dir())
    else {
        eprintln!("skipping: no local PBMC3k 10x matrix (SANDHILL_PBMC3K_MATRIX)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let home = root.join("home");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let lab = root.join("lab");
    for folder in [&home.join(".conda"), &lab] {
        std::fs::create_dir_all(folder).unwrap();
    }
    // The pinned environment, found by name as the daemon's tests find it.
    std::fs::write(
        home.join(".conda/environments.txt"),
        format!("{}\n", prefix.display()),
    )
    .unwrap();

    // The daemon sees only the test's home: its kernels keep their caches
    // there and write no bytecode into the environment.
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
        .env("NUMBA_CACHE_DIR", home.join("numba"))
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .env("PYTHONNOUSERSITE", "1")
        .stdin(Stdio::null())
        .stderr(log)
        .spawn()
        .unwrap();
    support::wait_for_daemon(&socket, &mut serve);

    let ready: GuidedPythonReadiness = call(
        &socket,
        Call::GuidedPythonReadiness {
            kernel: None,
            project: None,
        },
    );
    let (Some(kernel), Some(selected)) = (ready.pinned.kernel.clone(), ready.selected.clone())
    else {
        eprintln!("skipping: {PIN} has no ipykernel the daemon can start");
        let _ = serve.kill();
        let _ = serve.wait();
        return;
    };
    if !selected.missing_packages.is_empty() {
        eprintln!(
            "skipping: {PIN} is missing {}",
            selected.missing_packages.join(", ")
        );
        let _ = serve.kill();
        let _ = serve.wait();
        return;
    }
    let version = selected
        .omicverse_version
        .clone()
        .expect("OmicVerse's version");

    let sheet = lab.join("conditions.csv");
    std::fs::write(&sheet, "sample,condition\npbmc3k,control\n").unwrap();
    let project: String = call(
        &socket,
        Call::GuidedCreate {
            language: GuidedLanguage::Python,
            kind: GuidedKind::SingleCell,
            parent: lab.to_string_lossy().into_owned(),
            name: "PBMC3k".into(),
            inputs: vec![matrix.to_string_lossy().into_owned()],
            sheet: Some(sheet.to_string_lossy().into_owned()),
        },
    );
    // The pin's kernel for the project, refusing the network before the
    // Guide's first step: the Guide finds this session and uses it.
    let session: SessionInfo = call(
        &socket,
        Call::StartSession {
            kernel: kernel.clone(),
            cwd: Some(project.clone()),
            project: Some(project.clone()),
        },
    );
    execute(&socket, &session.id, OFFLINE);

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
    let wait = Duration::from_secs(120);
    app.wait_for_within("text:File → Open Folder… (⌘O) to open a project.", wait)
        .unwrap();
    app.on_pick_paths(vec![PathBuf::from(&project)]).unwrap();
    app.press_key("mod+o").unwrap();

    // Your samples, read in the pin's kernel: the header names Python and
    // OmicVerse; the checks are the app's and the background program's.
    let texts = |app: &Headless| format!("{:?}", app.screen().texts());
    app.wait_for_within(
        &format!("text:OmicVerse {version} in {PIN}, the version Sandhill tested."),
        Duration::from_secs(300),
    )
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    for words in [
        format!("Single-cell RNA-seq · Python, OmicVerse {version} · human · 1 sample"),
        "Every sample has raw counts.".into(),
        "Human, from MT- gene names".into(),
        "pbmc3k: 2,700 cells, 32,738 genes. Gene names suggest human.".into(),
        "Check the cells and genes in each Cell Ranger sample. A sample sheet can fill in the conditions.".into(),
    ] {
        assert!(app.screen().shows(&words), "{words}\n{}", texts(&app));
    }

    // Continue: the Quality check, with OmicVerse's rules as it applies
    // them.
    app.press("id:guided-continue").unwrap();
    app.wait_for_within(
        "text:OmicVerse keeps cells with more than 500 counts, more than 250 genes and below 20% mitochondrial; genes in at least 3 cells are kept; doublets found with OmicVerse's scDblFinder, after the other filters.",
        wait,
    )
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    let samples = recorded(&project, GuidedStepId::Samples);
    let [QuickRequest::ScRead { samples }] = samples.requests.as_slice() else {
        panic!("Your samples did not save the read request");
    };
    assert_eq!(samples[0].condition.as_deref(), Some("control"));
    assert!(app.screen().shows(
        "OmicVerse removes cells with few counts or genes, cells with a high share of mitochondrial reads, and doublets: two cells caught in one droplet."
    ));
    assert!(app.screen().shows("Cell quality metrics"));
    assert!(app.screen().shows("Quality check outcomes"));
    assert!(
        app.screen()
            .matches("id:guided-run >> text:Run the Quality Check")
            .unwrap()
    );
    app.press("id:guided-run").unwrap();

    // While it runs, the footer follows what OmicVerse is doing.
    finish(&mut app, "Checking cell quality… ", 900);

    // What the analysis recorded is what the page shows.
    let quality = recorded(&project, GuidedStepId::Quality);
    let facts = &quality.facts;
    let n = |key: &str| facts[key].as_u64().unwrap();
    assert_eq!(n("cells"), 2700);
    assert_eq!(n("kept") + n("removed"), 2700);
    assert_eq!(facts["doublet_method_label"], "scDblFinder (Python)");
    let row = &facts["samples"][0];
    let m = |key: &str| row[key].as_u64().unwrap();
    for (label, value) in [
        ("Cells read", "2,700".to_string()),
        ("Cells kept", count(n("kept"))),
        ("Cells removed", count(n("removed"))),
    ] {
        assert!(app.screen().shows(label), "{label}");
        assert!(app.screen().shows(&value), "{label} {value}");
    }
    // The sample's table, as drawn.
    let table = "id:py-quality-tables";
    for words in [
        format!("pbmc3k · {} of 2,700 cells kept", count(m("kept"))),
        "Reason".into(),
        "Removed".into(),
        "Cutoff".into(),
        "Few counts".into(),
        count(m("low_counts")),
        "500".into(),
        "Few genes".into(),
        count(m("low_genes")),
        "250".into(),
        "High % mito.".into(),
        count(m("high_mito")),
        "20%".into(),
        "Doublets".into(),
        count(m("doublets")),
        "scDblFinder (Python)".into(),
        "Read share".into(),
        "Median".into(),
        "Cells above 5%".into(),
        "% hemoglobin".into(),
        "% ribosomal".into(),
        "Not filtered".into(),
    ] {
        assert!(
            app.screen()
                .matches(&format!("{table} >> text:{words}"))
                .unwrap(),
            "{words} in the table\n{}",
            texts(&app)
        );
    }
    assert!(
        !app.screen()
            .matches(&format!("{table} >> text:Too many counts"))
            .unwrap()
    );
    assert!(
        app.screen()
            .shows("A cell can be counted under more than one reason.")
    );
    // The checks, word for word, and what to look at.
    for check in &quality.checks {
        assert!(app.screen().shows(&check.text), "{}", check.text);
    }
    assert!(
        quality
            .checks
            .iter()
            .any(|c| c.outcome == GuidedOutcome::Pass
                && c.text == "Doublets found with scDblFinder (Python), the method asked for.")
    );
    assert!(app.screen().shows("What to look at"));
    assert!(app.screen().shows(
        "where the cutoff lines fall on each violin plot, and whether one sample loses many more cells than the others."
    ));
    // The rail says what it kept; the footer offers Change..., Run Again
    // and Continue.
    assert!(
        app.screen()
            .shows(&format!("{} cells kept", count(n("kept"))))
    );
    for button in ["Change...", "Run Again", "Continue"] {
        assert!(
            app.screen()
                .matches(&format!("id:guided-footer >> text:{button}"))
                .unwrap(),
            "{button}"
        );
    }

    // Normalise, at its defaults (one sample: nothing to correct between
    // samples).
    continue_on(&mut app);
    app.wait_for_within("id:guided-run >> text:Normalise Cells", wait)
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    assert!(app.screen().shows(
        "OmicVerse makes cells comparable (each scaled to 500,000 counts, then log), finds the genes that vary most and the main directions in which cells differ. A new step in Python: Clusters can then be tried again without redoing it."
    ));
    assert_eq!(
        app.screen().input_text("id:py-variable-genes").unwrap(),
        Some("2000")
    );
    assert_eq!(app.screen().input_text("id:py-dims").unwrap(), Some("50"));
    assert!(!app.screen().matches("id:py-integrate").unwrap());
    app.press("id:guided-run").unwrap();
    finish(&mut app, "Normalising cells… ", 300);
    let normalise = recorded(&project, GuidedStepId::Normalise);
    let n = |key: &str| normalise.facts[key].as_u64().unwrap();
    assert_eq!((n("variable_genes"), n("dims")), (2000, 50));
    shows_result(
        &app,
        &normalise,
        &[
            ("Variable genes", count(n("variable_genes"))),
            ("Dimensions", count(n("dims"))),
            ("Genes kept", count(n("genes"))),
        ],
        &["Variable genes", "PCA elbow plot"],
    );
    assert!(normalise.checks.iter().any(|c| c.text
        == format!(
            "Raw counts kept for all {} genes in layers['counts']. Compare conditions reads them.",
            count(n("genes"))
        )));
    assert!(
        app.screen()
            .shows("where the PCA line flattens: dimensions past it add little.")
    );
    assert!(app.screen().shows("2,000 variable genes · 50 dimensions"));

    // Clusters, with Set It at 1.0 (the stability curve takes longer).
    continue_on(&mut app);
    app.wait_for_within("id:guided-run >> text:Find Clusters", wait)
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    assert!(app.screen().shows(
        "OmicVerse groups cells with similar gene expression (Leiden) and draws a map of the groups. It marks each cell's cell-cycle phase on the map; no cells are removed for it."
    ));
    assert!(app.screen().shows("Resolution stability"));
    app.press("id:py-resolution-set").unwrap();
    app.wait_for_within("id:py-resolution", wait).unwrap();
    assert_eq!(
        app.screen().input_text("id:py-resolution").unwrap(),
        Some("1.0")
    );
    assert!(!app.screen().shows("Resolution stability"));
    app.press("id:guided-run").unwrap();
    finish(&mut app, "Finding clusters… ", 300);
    let clusters = recorded(&project, GuidedStepId::Clusters);
    let facts = &clusters.facts;
    assert_eq!(facts["resolution_mode"], "fixed");
    assert_eq!(facts["resolution"], 1.0);
    let n = |key: &str| facts[key].as_u64().unwrap();
    assert_eq!(n("cells"), quality.facts["kept"].as_u64().unwrap());
    shows_result(
        &app,
        &clusters,
        &[
            ("Clusters", count(n("cluster_count"))),
            ("Cells", count(n("cells"))),
            ("Resolution", "1.0".into()),
        ],
        &["UMAP by cluster", "UMAP by cell-cycle phase"],
    );
    assert!(!app.screen().shows("Resolution, chosen"));
    assert!(
        app.screen()
            .shows("whether the same clusters mix samples on the map.")
    );
    assert!(
        app.screen()
            .shows(&format!("{} clusters", count(n("cluster_count"))))
    );

    // Marker genes: Wilcoxon, nothing to choose; the caution, the tile, the
    // dot plot and the table, which opens from its file in this session.
    continue_on(&mut app);
    app.wait_for_within("id:guided-run >> text:Find Marker Genes", wait)
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    let caution =
        "Markers describe clusters. They aren't evidence that a condition changed a gene.";
    assert!(app.screen().shows(caution));
    app.press("id:guided-run").unwrap();
    finish(&mut app, "Finding marker genes…", 300);
    let markers = recorded(&project, GuidedStepId::Markers);
    let rows = markers.facts["rows"].as_u64().unwrap();
    assert!(rows > 0);
    shows_result(
        &app,
        &markers,
        &[("Marker rows", count(rows))],
        &["Top cluster marker genes"],
    );
    assert!(app.screen().shows(caution));
    assert!(app.screen().shows(
        "larger dots mean more cells express the gene; warmer colours show higher average expression, scaled for each gene."
    ));
    app.press("id:py-open-table-sc_markers").unwrap();
    app.wait_until(
        "the markers table in the data explorer",
        Duration::from_secs(60),
        |screen| {
            screen
                .texts()
                .iter()
                .any(|t| t.ends_with(" rows · 7 columns"))
        },
    )
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    // Back to the Guide, which the table took the place of.
    app.press("id:guide-tab").unwrap();
    app.wait_for_within("id:guided-continue", wait).unwrap();

    // Name the clusters: with SCSA's checked database in the analysis (a
    // local copy; nothing downloads), its suggestions wait beside each
    // cluster, marked as SCSA's, until Use.
    let scsa = std::env::var_os("SANDHILL_SCSA_DB")
        .map(PathBuf::from)
        .filter(|file| file.is_file());
    match scsa {
        Some(file) => {
            continue_on(&mut app);
            app.wait_for_within("id:guided-run >> text:Save Names", wait)
                .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
            // Before the database is in the analysis, Suggest Names with
            // SCSA opens its download's review (Juanjose, 2026-11-27).
            app.wait_for_within(
                "text:SCSA needs its marker database once: about 14.8 MB, kept in results/genesets/scsa so it works offline afterwards.",
                wait,
            )
            .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
            assert!(!app.screen().matches("id:py-get-database").unwrap());
            app.press("id:py-suggest-scsa").unwrap();
            app.wait_for_within("id:py-database-review", wait)
                .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
            // Cancel: nothing downloads, nothing is suggested.
            app.press("id:py-database-review-cancel").unwrap();
            app.wait_for_gone("id:py-database-review", wait).unwrap();
            let database = Path::new(&project).join("results/genesets/scsa/pySCSA_2023_v2_plus.db");
            assert!(!database.exists());
            assert!(!app.screen().matches("id:py-use-scsa-1").unwrap());
            // Asked again and approved: the checked copy stands in for the
            // download's bytes (the background program's job finds it
            // checked and finishes; nothing reaches the network), then
            // SCSA suggests the names without another press.
            app.press("id:py-suggest-scsa").unwrap();
            app.wait_for_within("id:py-database-review-run", wait)
                .unwrap();
            std::fs::create_dir_all(database.parent().unwrap()).unwrap();
            std::fs::copy(&file, &database).unwrap();
            app.press("id:py-database-review-run").unwrap();
            app.wait_for_within("id:py-use-scsa-1", Duration::from_secs(300))
                .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
            assert!(!app.screen().matches("id:py-database-review").unwrap());
            assert!(!app.screen().matches("id:py-database-line").unwrap());
            let suggested = app
                .screen()
                .texts()
                .into_iter()
                .filter(|t| t.starts_with("SCSA suggests "))
                .collect::<Vec<_>>();
            assert_eq!(
                suggested.len() as u64,
                clusters.facts["cluster_count"].as_u64().unwrap(),
                "{suggested:?}"
            );
            assert!(
                app.screen().shows("SCSA"),
                "the mark of where it comes from"
            );
            // Nothing is named until Use.
            assert_eq!(app.screen().input_text("id:sc-name-1").unwrap(), Some(""));
            let name = suggested
                .iter()
                .find_map(|t| {
                    t.strip_prefix("SCSA suggests ")
                        .and_then(|rest| rest.split(" (score ").next())
                })
                .unwrap()
                .to_owned();
            app.press("id:py-use-scsa-1").unwrap();
            app.wait_until("the name used", wait, |screen| {
                screen.input_text("id:sc-name-1") == Ok(Some(name.as_str()))
            })
            .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
            app.press("id:guided-run").unwrap();
            finish(&mut app, "Saving cluster names…", 300);
            let names = recorded(&project, GuidedStepId::Names);
            let saved = &names.requests[0];
            let sandhill_proto::QuickRequest::ScNamesPython { names: saved, .. } = saved else {
                panic!("{saved:?}")
            };
            assert_eq!(saved[0].name, name);
            assert!(!saved[0].markers.is_empty(), "SCSA's supporting genes");
            assert!(saved[1..].iter().all(|n| n.name == "Unknown"));
            assert!(
                app.screen()
                    .matches("id:py-open-table-sc_cluster_names")
                    .unwrap()
            );
        }
        None => eprintln!(
            "skipping Name the clusters: no local SANDHILL_SCSA_DB (pySCSA_2023_v2_plus.db)"
        ),
    }

    // One kernel for the project, and nothing reached for the network.
    let sessions: Vec<SessionInfo> = call(&socket, Call::ListSessions);
    let ours: Vec<_> = sessions
        .iter()
        .filter(|s| {
            s.project.as_deref() == Some(project.as_str())
                && s.status == sandhill_proto::SessionStatus::Running
        })
        .collect();
    assert_eq!(ours.len(), 1, "{sessions:?}");
    assert_eq!(ours[0].id, session.id);
    execute(
        &socket,
        &session.id,
        "assert not network_attempts, network_attempts",
    );

    drop(app);
    support::stop_app_daemons(&state);
    let _ = try_call::<serde_json::Value>(
        &socket,
        Call::Shutdown {
            session: session.id.clone(),
        },
    );
    let _ = serve.kill();
    let _ = serve.wait();
}

/// Continue, once the "… finished in N s" notices over the footer have
/// gone (five seconds each).
fn continue_on(app: &mut Headless) {
    app.wait_for_gone("id:notice-card", Duration::from_secs(30))
        .unwrap();
    app.press("id:guided-continue").unwrap();
}

/// Waits (up to `seconds`) for the open step's run to end, and checks the
/// footer showed a line the step printed (`printed`, then more).
fn finish(app: &mut Headless, printed: &str, seconds: u64) {
    let followed = Cell::new(false);
    app.wait_until(
        &format!("the run printing {printed:?} to finish"),
        Duration::from_secs(seconds),
        |screen| {
            if screen.texts().iter().any(|t| t.starts_with(printed)) {
                followed.set(true);
            }
            screen.matches("text:Ready to continue") == Ok(true)
                || screen.matches("id:py-open-ready") == Ok(true)
        },
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    assert!(
        followed.get(),
        "the footer never showed a line starting {printed:?}: {:?}",
        app.screen().texts()
    );
}

/// A step as the analysis recorded it once it finished: the record is
/// saved just after the page shows it, so it is read again until then (half
/// a minute at most).
fn recorded(project: &str, id: GuidedStepId) -> GuidedStep {
    let file = Path::new(project).join(".sandhill/analysis.json");
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let step = std::fs::read_to_string(&file)
            .ok()
            .and_then(|text| serde_json::from_str::<GuidedAnalysis>(&text).ok())
            .and_then(|analysis| analysis.steps.into_iter().find(|s| s.id == id))
            .filter(|s| matches!(s.status, GuidedStatus::Done | GuidedStatus::Warning));
        if let Some(step) = step {
            return step;
        }
        assert!(
            Instant::now() < deadline,
            "{id:?} was never recorded as finished"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The page shows what the step recorded: its tiles, its sentence, its
/// figures in order (each thumbnail and label) and its checks word for
/// word.
fn shows_result(app: &Headless, step: &GuidedStep, tiles: &[(&str, String)], figures: &[&str]) {
    let texts = || format!("{:?}", app.screen().texts());
    for (label, value) in tiles {
        assert!(app.screen().shows(label), "{label}\n{}", texts());
        assert!(app.screen().shows(value), "{label} {value}\n{}", texts());
    }
    let sentence = step.sentence.as_deref().expect("the step's sentence");
    assert!(app.screen().shows(sentence), "{sentence}\n{}", texts());
    let labels: Vec<&str> = step.figures.iter().map(|f| f.label.as_str()).collect();
    assert_eq!(labels, figures);
    for figure in &step.figures {
        assert!(
            app.screen()
                .matches(&format!("id:guide-figure-{}", figure.file))
                .unwrap(),
            "{}",
            figure.file
        );
        assert!(app.screen().shows(&figure.label), "{}", figure.label);
    }
    for check in &step.checks {
        assert!(
            app.screen().shows(&check.text),
            "{}\n{}",
            check.text,
            texts()
        );
    }
}
