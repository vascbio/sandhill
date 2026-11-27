//! The Python Guide, through a separate daemon and real ipykernel.

#[path = "guided_python/background_fixes.rs"]
mod background_fixes;
mod common;
#[path = "guided_python/phase_five.rs"]
mod phase_five;
#[path = "guided_python/phase_four.rs"]
mod phase_four;
#[path = "guided_python/phase_three.rs"]
mod phase_three;
#[path = "guided_python/phase_two.rs"]
mod phase_two;
#[path = "guided_python/sccoda.rs"]
mod sccoda;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use sandhill_daemon::kernelspecs::{Search, conda_envs};
use sandhill_proto::client::{Client, ClientError};
use sandhill_proto::{
    Call, EVENT_RUN_FINISHED, GUIDED_RECORD, GuidedAnalysis, GuidedKind, GuidedLanguage,
    GuidedOmicverseCompatibility, GuidedPythonPinState, GuidedPythonReadiness, GuidedScCodaState,
    GuidedStatus, GuidedStepId, NewRuntime, OmicversePrivacy, QuickInstalling, QuickRequest,
    QuickResult, RuntimePlan, SC_PYTHON_FILTERED, ScPythonCutoffs, ScPythonQualityMode, ScSample,
    SessionInfo, TerminalInfo,
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::process::{Child, Command};
use tokio::time::{sleep, timeout};

const DAEMON: &str = env!("CARGO_BIN_EXE_sandhilld");
const PIN: &str = "sandhill-omicverse";
const WAIT: Duration = Duration::from_secs(90);

/// Record and stop outgoing requests even if a package catches the exception.
/// Installed before the first Guide call, while the live kernel is still idle.
const OFFLINE: &str = include_str!("fixtures/guided_python_offline.py");

fn pinned_python() -> Option<PathBuf> {
    let selected = conda_envs(&Search::from_env())
        .into_iter()
        .find(|env| env.file_name().is_some_and(|name| name == PIN));
    let Some(prefix) = selected else {
        eprintln!("skipping Python Guide: no conda environment named {PIN}");
        return None;
    };
    let python = prefix.join("bin/python");
    if !python.is_file() {
        eprintln!("skipping Python Guide: {PIN} has no Python");
        return None;
    }
    Some(python)
}

struct TestDaemon {
    client: Client,
    home: PathBuf,
    _child: Child,
}

impl TestDaemon {
    async fn open(root: &Path, python: Option<&Path>) -> Self {
        let home = root.join("home");
        fs::create_dir_all(home.join(".conda")).unwrap();
        if let Some(python) = python {
            let prefix = python.parent().unwrap().parent().unwrap();
            fs::write(
                home.join(".conda/environments.txt"),
                format!("{}\n", prefix.display()),
            )
            .unwrap();
        } else {
            let forge = home.join("miniforge3");
            fs::create_dir_all(forge.join("conda-meta")).unwrap();
            fs::create_dir_all(forge.join("bin")).unwrap();
            let tool = forge.join("bin/mamba");
            fs::write(&tool, "#!/bin/sh\nexit 1\n").unwrap();
            fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let state = root.join("state");
        fs::create_dir(&state).unwrap();
        let log = fs::File::create(root.join("daemon.log")).unwrap();
        let child = Command::new(DAEMON)
            .args(["--state-dir", state.to_str().unwrap(), "serve"])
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
            .stderr(Stdio::from(log))
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let socket = state.join("sandhilld.sock");
        let client = timeout(Duration::from_secs(10), async {
            loop {
                if let Ok(client) = Client::connect_unix(&socket).await {
                    break client;
                }
                sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .expect("test daemon didn't start");
        Self {
            client,
            home,
            _child: child,
        }
    }

    async fn call<T: DeserializeOwned>(&self, call: Call) -> Result<T, ClientError> {
        timeout(WAIT, self.client.call(call))
            .await
            .expect("daemon request timed out")
    }

    async fn start(&self, kernel: String, project: &str) -> SessionInfo {
        self.call(Call::StartSession {
            kernel,
            cwd: Some(project.into()),
            project: Some(project.into()),
        })
        .await
        .unwrap()
    }

    async fn ready(&self, kernel: Option<String>) -> GuidedPythonReadiness {
        self.call(Call::GuidedPythonReadiness {
            kernel,
            project: None,
        })
        .await
        .unwrap()
    }

    async fn pinned_kernel(&self) -> Option<String> {
        let ready = self.ready(None).await;
        let Some(selected) = ready.selected else {
            eprintln!("skipping Python Guide: no ipykernel in {PIN}");
            return None;
        };
        if !selected.missing_packages.is_empty() {
            eprintln!(
                "skipping Python Guide: {PIN} is missing {}",
                selected.missing_packages.join(", ")
            );
            return None;
        }
        assert_eq!(
            ready.pinned.state,
            GuidedPythonPinState::Ready,
            "{selected:?}"
        );
        assert!(selected.pinned);
        assert_eq!(selected.environment.as_deref(), Some(PIN));
        assert_eq!(selected.omicverse_privacy, OmicversePrivacy::Reviewed);
        assert_eq!(selected.compatibility, GuidedOmicverseCompatibility::Tested);
        assert_eq!(selected.package_versions["pyscdblfinder"], "0.3.2");
        assert_eq!(selected.package_versions["pydeseq2"], "0.7.0");
        Some(selected.kernel)
    }

    fn add_kernel(&self, name: &str, argv: Vec<String>, env: Value) {
        let folder = self.home.join("jupyter/kernels").join(name);
        fs::create_dir_all(&folder).unwrap();
        let spec = json!({ "argv": argv, "display_name": name, "language": "python", "env": env });
        fs::write(folder.join("kernel.json"), spec.to_string()).unwrap();
    }

    async fn create(
        &self,
        parent: &Path,
        name: &str,
        language: GuidedLanguage,
        inputs: &[PathBuf],
    ) -> Result<String, ClientError> {
        self.call(Call::GuidedCreate {
            kind: GuidedKind::SingleCell,
            language,
            parent: parent.to_string_lossy().into_owned(),
            name: name.into(),
            inputs: inputs
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect(),
            sheet: None,
        })
        .await
    }

    async fn analysis(&self, project: &str) -> GuidedAnalysis {
        self.call(Call::GuidedRead {
            project: project.into(),
        })
        .await
        .unwrap()
    }

    async fn read(&self, project: &str, session: &SessionInfo) -> QuickResult {
        self.call(Call::QuickRun {
            session: session.id.clone(),
            project: project.into(),
            guided_step: Some(GuidedStepId::Samples),
            request: QuickRequest::ScRead {
                samples: self.samples(project).await,
            },
        })
        .await
        .unwrap()
    }

    async fn samples(&self, project: &str) -> Vec<ScSample> {
        self.analysis(project)
            .await
            .inputs
            .into_iter()
            .filter_map(|input| {
                Some(ScSample {
                    path: input.file,
                    name: input.sample?,
                    condition: None,
                })
            })
            .collect()
    }

    async fn quality(
        &self,
        project: &str,
        session: &SessionInfo,
        cutoffs: ScPythonCutoffs,
    ) -> QuickResult {
        self.call(Call::QuickRun {
            session: session.id.clone(),
            project: project.into(),
            guided_step: Some(GuidedStepId::Quality),
            request: QuickRequest::ScQualityPython {
                samples: self.samples(project).await,
                cutoffs,
                output: SC_PYTHON_FILTERED.into(),
            },
        })
        .await
        .unwrap()
    }

    async fn execute(&mut self, session: &SessionInfo, code: &str) {
        timeout(WAIT, async {
            self.client.subscribe(&session.id, None).await.unwrap();
            let run = self.client.execute(&session.id, code, None).await.unwrap();
            let mut output = String::new();
            loop {
                let event = self.client.next_event().await.unwrap();
                if event.run.as_deref() != Some(&run.run) {
                    continue;
                }
                if event.msg_type == "error" {
                    output.push_str(&event.content.to_string());
                }
                if event.msg_type == EVENT_RUN_FINISHED {
                    assert_eq!(event.content["status"], "ok", "{output}");
                    break;
                }
            }
        })
        .await
        .expect("Python kernel didn't finish");
    }
}

async fn fixtures(python: &Path, dir: &TestDaemon, root: &Path) {
    write_fixtures(
        python,
        dir,
        root,
        include_str!("fixtures/guided_python_10x.py"),
    )
    .await;
}

async fn write_fixtures(python: &Path, dir: &TestDaemon, root: &Path, code: &str) {
    let output = timeout(
        WAIT,
        Command::new(python)
            .env_clear()
            .env("HOME", &dir.home)
            .env("OPENBLAS_NUM_THREADS", "1")
            .args(["-I", "-B", "-c", code])
            .arg(root)
            .kill_on_drop(true)
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

async fn quality_project(python: &Path, dir: &TestDaemon, root: &Path) -> String {
    write_fixtures(
        python,
        dir,
        root,
        include_str!("fixtures/guided_python_quality.py"),
    )
    .await;
    dir.create(
        root,
        "Quality check",
        GuidedLanguage::Python,
        &[root.join("ctrl1"), root.join("stim1")],
    )
    .await
    .unwrap()
}

fn quality_figures(project: &str, result: &QuickResult) {
    assert!(result.plot_run.is_some());
    assert_eq!(result.figures.len(), 2);
    for (figure, (suffix, label)) in result.figures.iter().zip([
        ("cell-quality-metrics", "Cell quality metrics"),
        ("filter-outcomes", "Quality check outcomes"),
    ]) {
        assert_eq!(
            figure.file,
            format!("results/figures/quality-check-{suffix}.png")
        );
        assert_eq!(figure.label, label);
        assert!(
            fs::read(Path::new(project).join(&figure.file))
                .unwrap()
                .starts_with(b"\x89PNG\r\n\x1a\n")
        );
    }
}

#[tokio::test]
async fn python_quality_filters_planted_cells_and_runs_doublets_per_sample() {
    let Some(python) = pinned_python() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let mut daemon = TestDaemon::open(dir.path(), Some(&python)).await;
    let Some(kernel) = daemon.pinned_kernel().await else {
        return;
    };
    let project = quality_project(&python, &daemon, dir.path()).await;
    let session = daemon.start(kernel, &project).await;
    daemon.execute(&session, OFFLINE).await;
    daemon
        .execute(
            &session,
            r#"
import warnings
import matplotlib as mpl
import omicverse as ov
import anndata as ad
from matplotlib_inline.backend_inline import InlineBackend
mpl.rcParams["font.size"] = 11
inline_formats = set(InlineBackend.instance().figure_formats)
ov.settings.mode = "cpu-gpu-mixed"
warn_filters = list(warnings.filters)
"#,
        )
        .await;
    let off = daemon
        .quality(
            &project,
            &session,
            ScPythonCutoffs {
                doublets: false,
                ..Default::default()
            },
        )
        .await;
    assert!(off.problem.is_none(), "{:?}", off.problem);
    assert_eq!(off.facts["doublet_method"], "off");
    assert!(off.facts["doublets"].is_null());
    for row in off.facts["samples"].as_array().unwrap() {
        assert_eq!(row["removed"], 5);
        assert_eq!(row["high_hb"], 1);
        assert_eq!(row["high_hb_kept"], 1);
        assert_eq!(row["max_hb"], 5);
        assert!(row["median_ribo"].as_f64().unwrap() > 0.);
    }
    daemon.execute(&session, r#"
from pathlib import Path
quality_file = Path("results/sc_filtered.h5ad")
fixed_off = ad.read_h5ad(quality_file)
for sample in ["ctrl1", "stim1"]:
    for barcode in ["few-counts-1", "few-genes-1", "high-mito-1", "exactly-500-1", "exactly-20-percent-1"]:
        assert f"{sample}_{barcode}" not in fixed_off.obs_names, (sample, barcode)
    for barcode in ["high-hemoglobin-1", "high-ribosomal-1", "high-count-outlier-1", "pair-1-1"]:
        assert f"{sample}_{barcode}" in fixed_off.obs_names, (sample, barcode)
assert "doublet_score" not in fixed_off.obs
assert warnings.filters == warn_filters, (warnings.filters, warn_filters)
assert mpl.rcParams["font.size"] == 11
assert set(InlineBackend.instance().figure_formats) == inline_formats
assert ov.settings.mode == "cpu-gpu-mixed"
assert not network_attempts, network_attempts
"#).await;

    let on = daemon
        .quality(&project, &session, ScPythonCutoffs::default())
        .await;
    assert!(on.problem.is_none(), "{:?}", on.problem);
    assert_eq!(on.facts["doublet_method"], "scdblfinder");
    assert_eq!(on.facts["doublet_method_label"], "scDblFinder (Python)");
    assert_eq!(on.facts["doublets_per_sample"], true);
    assert_eq!(on.facts["outputs"], json!([SC_PYTHON_FILTERED]));
    assert_eq!(on.facts["cells"], 866);
    let rows = on.facts["samples"].as_array().unwrap();
    for row in rows {
        assert_eq!(row["low_genes"], 1);
        assert_eq!(row["low_counts"], 2);
        // One of the low-count cells also fails the mitochondrial cutoff.
        assert_eq!(row["high_mito"], 3);
        assert_eq!(row["cells_scored"], 428);
        assert!(row["doublets"].as_u64().unwrap() > 0, "{row:?}");
        assert!(row["high_hb"].as_u64().unwrap() > 0);
    }
    assert_eq!(
        off.facts["kept"].as_u64().unwrap() - on.facts["kept"].as_u64().unwrap(),
        on.facts["doublets"].as_u64().unwrap()
    );
    quality_figures(&project, &on);
    timeout(WAIT, async {
        let mut saw = [false; 2];
        while !saw.iter().all(|item| *item) {
            let event = daemon.client.next_event().await.unwrap();
            if let Some(text) = event.content["text"].as_str() {
                for (index, name) in ["ctrl1", "stim1"].iter().enumerate() {
                    saw[index] |= text.contains(&format!(
                        "Checking cell quality… finding doublets in {name}"
                    ));
                }
            }
        }
    })
    .await
    .expect("no per-sample progress");
    daemon.execute(&session, r#"
import numpy as np
filtered = ad.read_h5ad(quality_file)
assert (filtered.X != filtered.layers["counts"]).nnz == 0
assert (filtered.X != fixed_off[filtered.obs_names, filtered.var_names].X).nnz == 0
assert np.isfinite(filtered.obs["doublet_score"]).all()
assert not filtered.obs["predicted_doublet"].any()
assert filtered.obs["sample"].value_counts().size == 2
for sample in ["ctrl1", "stim1"]:
    assert all(f"{sample}_pair-{i}-1" not in filtered.obs_names for i in range(1, 6)), filtered.obs_names
assert warnings.filters == warn_filters, (warnings.filters, warn_filters)
assert not network_attempts, network_attempts
"#).await;
}

#[tokio::test]
async fn python_quality_deviations_and_final_minimum_change_the_filter() {
    let Some(python) = pinned_python() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let mut daemon = TestDaemon::open(dir.path(), Some(&python)).await;
    let Some(kernel) = daemon.pinned_kernel().await else {
        return;
    };
    let project = quality_project(&python, &daemon, dir.path()).await;
    let session = daemon.start(kernel, &project).await;
    daemon.execute(&session, OFFLINE).await;
    let mads = daemon
        .quality(
            &project,
            &session,
            ScPythonCutoffs {
                mode: ScPythonQualityMode::Mads,
                doublets: false,
                ..Default::default()
            },
        )
        .await;
    assert!(mads.problem.is_none(), "{:?}", mads.problem);
    let rows = mads.facts["samples"].as_array().unwrap();
    assert!(rows[0]["max_counts"].as_f64().unwrap() < rows[1]["min_counts"].as_f64().unwrap());
    for row in rows {
        assert!(row["high_counts"].as_u64().unwrap() > 0);
        assert!(row["high_genes"].is_u64());
    }
    daemon
        .execute(
            &session,
            r#"
import anndata as ad
from pathlib import Path
quality_file = Path("results/sc_filtered.h5ad")
filtered = ad.read_h5ad(quality_file)
for sample in ["ctrl1", "stim1"]:
    assert f"{sample}_high-count-outlier-1" not in filtered.obs_names
    assert f"{sample}_cell-0030-1" in filtered.obs_names
assert not network_attempts, network_attempts
"#,
        )
        .await;
    let lower = daemon
        .quality(
            &project,
            &session,
            ScPythonCutoffs {
                min_genes: 120.,
                doublets: false,
                ..Default::default()
            },
        )
        .await;
    assert!(lower.problem.is_none(), "{:?}", lower.problem);
    for row in lower.facts["samples"].as_array().unwrap() {
        assert_eq!(row["min_genes"], 120.);
        assert_eq!(row["low_genes"], 0);
        assert_eq!(row["below_final_min_genes"], 1);
    }
    let none = daemon
        .quality(
            &project,
            &session,
            ScPythonCutoffs {
                max_mito: 0.,
                doublets: false,
                ..Default::default()
            },
        )
        .await;
    assert_eq!(
        none.problem.unwrap().message,
        "No cells passed the quality cutoffs. Review them and run again."
    );
    daemon
        .execute(&session, "assert not network_attempts, network_attempts")
        .await;
}

#[tokio::test]
async fn python_quality_names_missing_doublet_package_and_guards_the_result() {
    let Some(python) = pinned_python() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let mut daemon = TestDaemon::open(dir.path(), Some(&python)).await;
    let Some(kernel) = daemon.pinned_kernel().await else {
        return;
    };
    let project = quality_project(&python, &daemon, dir.path()).await;
    let session = daemon.start(kernel, &project).await;
    daemon.execute(&session, OFFLINE).await;
    daemon
        .execute(
            &session,
            r#"
from importlib import metadata
original_version = metadata.version
def without_doublets(name):
    if name == 'pyscdblfinder':
        raise metadata.PackageNotFoundError(name)
    return original_version(name)
metadata.version = without_doublets
"#,
        )
        .await;

    let path = Path::new(&project).join(SC_PYTHON_FILTERED);
    let missing = daemon
        .quality(&project, &session, ScPythonCutoffs::default())
        .await;
    let problem = missing.problem.unwrap();
    assert_eq!(problem.missing_packages, ["pyscdblfinder"]);
    assert_eq!(problem.message, "Missing Python packages: pyscdblfinder.");
    assert!(!path.exists());

    let off = ScPythonCutoffs {
        doublets: false,
        ..Default::default()
    };
    let result = daemon.quality(&project, &session, off).await;
    assert!(result.problem.is_none(), "{:?}", result.problem);
    let previous = fs::read(&path).unwrap();
    daemon
        .execute(
            &session,
            r#"
metadata.version = lambda name: '0.1.0' if name == 'pyscdblfinder' else original_version(name)
"#,
        )
        .await;
    let fallback = daemon
        .quality(&project, &session, ScPythonCutoffs::default())
        .await;
    let problem = fallback.problem.unwrap();
    assert!(
        problem.message.contains("fell back to Scrublet"),
        "{problem:?}"
    );
    assert_eq!(
        problem.doublet_fallback.as_deref(),
        Some("pyscdblfinder 0.1.0 is older than OmicVerse needs (0.2.0)")
    );
    assert_eq!(fs::read(&path).unwrap(), previous);

    daemon
        .execute(
            &session,
            r#"
# Exercise the own-environment branch with the real methods, on the isolated
# interpreter. Neither a personal kernel nor a second installation is needed.
scope = _sandhill_quick_py.__globals__
from unittest.mock import patch
original_runtime = scope['runtime']
def own_runtime(*args, **kw):
    facts = original_runtime(*args, **kw)
    facts['python'].update(environment='own-fixture', pinned=False)
    return facts
own = patch.dict(scope, runtime=own_runtime)
own.start()
"#,
        )
        .await;
    let fallback = daemon
        .quality(&project, &session, ScPythonCutoffs::default())
        .await;
    assert!(fallback.problem.is_none(), "{:?}", fallback.problem);
    assert_eq!(fallback.facts["doublet_method"], "scrublet");
    assert_eq!(fallback.facts["doublet_method_label"], "Scrublet");
    assert!(
        fallback.facts["doublet_fallback"]
            .as_str()
            .unwrap()
            .contains("0.1.0")
    );
    assert!(
        fallback.facts["checks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|check| {
                check["outcome"] == "warning"
                    && check["text"]
                        .as_str()
                        .unwrap()
                        .contains("fell back to Scrublet")
            })
    );

    let previous = fs::read(&path).unwrap();
    daemon
        .execute(
            &session,
            r#"
own.stop()
metadata.version = original_version
import omicverse as ov
original_qc = ov.pp.qc
def without_counts(*args, **kwargs):
    result = original_qc(*args, **kwargs)
    del result.layers['counts']
    return result
ov.pp.qc = without_counts
"#,
        )
        .await;
    let incomplete = daemon.quality(&project, &session, off).await;
    let problem = incomplete.problem.unwrap();
    assert_eq!(
        problem.message,
        "OmicVerse did not preserve the raw counts layer and its gene IDs."
    );
    assert_eq!(fs::read(&path).unwrap(), previous);
    daemon
        .execute(&session, "assert not network_attempts, network_attempts")
        .await;
}

#[tokio::test]
async fn python_reads_10x_folder_and_h5_and_stays_offline() {
    let Some(python) = pinned_python() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path();
    let mut daemon = TestDaemon::open(root, Some(&python)).await;
    let Some(kernel) = daemon.pinned_kernel().await else {
        return;
    };
    fixtures(&python, &daemon, root).await;
    let project = daemon
        .create(
            root,
            "Both kinds",
            GuidedLanguage::Python,
            &[root.join("folder_sample"), root.join("h5_sample")],
        )
        .await
        .unwrap();
    let session = daemon.start(kernel.clone(), &project).await;
    daemon.execute(&session, OFFLINE).await;
    daemon.client.subscribe(&session.id, None).await.unwrap();
    let result = daemon.read(&project, &session).await;
    assert!(result.problem.is_none(), "{:?}", result.problem);
    assert_eq!(result.facts["organism"], "human");
    for name in ["folder_sample", "h5_sample"] {
        let row = result.facts["samples"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["sample"] == name)
            .unwrap();
        assert_eq!(row["cells"], 3);
        assert_eq!(row["genes"], 2);
        assert_eq!(row["raw"], true);
        assert_eq!(row["mito_genes"], 1);
        assert_eq!(row["antibody_rows_set_aside"], 1);
        assert_eq!(row["other_feature_rows_set_aside"], 1);
    }
    assert_eq!(result.facts["python"]["omicverse_privacy"], "reviewed");
    assert_eq!(result.facts["python"]["pinned"], true);
    assert_eq!(
        result.facts["checks"][0],
        json!({
            "outcome": "pass",
            "text": "OmicVerse 2.4.3 in sandhill-omicverse, the version Sandhill tested.",
        })
    );
    assert!(Path::new(&project).join(".sandhill/quick.py").is_file());
    assert_eq!(
        fs::read_dir(Path::new(&project).join("results"))
            .unwrap()
            .count(),
        0
    );
    timeout(WAIT, async {
        loop {
            let e = daemon.client.next_event().await.unwrap();
            if e.msg_type == "stream"
                && e.content["text"]
                    .as_str()
                    .is_some_and(|s| s.contains("Reading h5_sample…"))
            {
                break;
            }
        }
    })
    .await
    .expect("the Guide didn't stream its progress");
    daemon
        .execute(
            &session,
            r#"
assert 'omicverse.pp' in sys.modules
from importlib.util import find_spec
assert find_spec('torch') is None
import pandas as pd
import pyscdblfinder
import xgboost
from skmisc.loess import loess
from pydeseq2.dds import DeseqDataSet
rows = ['A1', 'A2', 'B1', 'B2']
counts = pd.DataFrame([[7, 12], [6, 11], [4, 9], [5, 10]], columns=['g1', 'g2'], index=rows)
labels = pd.DataFrame({'condition': ['A', 'A', 'B', 'B']}, index=rows)
dds = DeseqDataSet(counts=counts, metadata=labels, design_factors='condition', n_cpus=1, quiet=True)
assert dds.shape == (4, 2)
assert not network_attempts, network_attempts
"#,
        )
        .await;

    let refused = daemon
        .create(
            root,
            "Raw folder",
            GuidedLanguage::Python,
            &[root.join("raw_sample")],
        )
        .await
        .unwrap_err();
    assert!(
        refused
            .to_string()
            .contains("raw matrix, with empty droplets"),
        "{refused}"
    );
    let unfiltered = daemon
        .create(
            root,
            "Unfiltered mask",
            GuidedLanguage::Python,
            &[root.join("renamed_sample")],
        )
        .await
        .unwrap();
    let other = daemon.start(kernel, &unfiltered).await;
    daemon.execute(&other, OFFLINE).await;
    let result = daemon.read(&unfiltered, &other).await;
    assert!(
        result
            .problem
            .unwrap()
            .message
            .contains("raw matrix, with empty droplets")
    );
    daemon
        .execute(&other, "assert not network_attempts, network_attempts")
        .await;
}

#[tokio::test]
async fn python_guide_names_missing_packages_and_checks_versions_in_the_live_kernel() {
    let Some(python) = pinned_python() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path();
    let mut daemon = TestDaemon::open(root, Some(&python)).await;
    let Some(kernel) = daemon.pinned_kernel().await else {
        return;
    };
    let metadata = root.join("metadata");
    let old = metadata.join("omicverse-2.3.2.dist-info");
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join("METADATA"), "Name: omicverse\nVersion: 2.3.2\n").unwrap();
    daemon.add_kernel(
        "version-fixture",
        vec![
            python.to_string_lossy().into_owned(),
            "-B".into(),
            "-m".into(),
            "ipykernel_launcher".into(),
            "-f".into(),
            "{connection_file}".into(),
        ],
        json!({"PYTHONPATH": metadata}),
    );
    let old = daemon
        .ready(Some("version-fixture".into()))
        .await
        .selected
        .unwrap();
    assert_eq!(old.omicverse_version.as_deref(), Some("2.3.2"));
    assert_eq!(old.compatibility, GuidedOmicverseCompatibility::TooOld);
    assert_eq!(old.omicverse_privacy, OmicversePrivacy::NotReviewed);
    assert!(!old.pinned);
    fixtures(&python, &daemon, root).await;
    let project = daemon
        .create(
            root,
            "Versions",
            GuidedLanguage::Python,
            &[root.join("folder_sample")],
        )
        .await
        .unwrap();
    let session = daemon.start(kernel, &project).await;
    daemon.execute(&session, OFFLINE).await;
    daemon
        .execute(
            &session,
            r#"
from importlib import metadata
real_version = metadata.version
def missing_scanpy(name):
    if name == 'scanpy':
        raise metadata.PackageNotFoundError(name)
    return real_version(name)
metadata.version = missing_scanpy
"#,
        )
        .await;
    let problem = daemon.read(&project, &session).await.problem.unwrap();
    assert_eq!(problem.missing_packages, ["scanpy"]);
    assert_eq!(problem.message, "Missing Python packages: scanpy.");
    daemon.execute(&session, "metadata.version = lambda name: '2.3.2' if name == 'omicverse' else real_version(name)").await;
    let problem = daemon.read(&project, &session).await.problem.unwrap();
    assert_eq!(
        problem.message,
        "OmicVerse 2.3.2 is older than the guided analysis needs (2.4 or newer)."
    );
    assert!(problem.missing_packages.is_empty());
    assert_eq!(
        problem.python_compatibility,
        Some(GuidedOmicverseCompatibility::TooOld)
    );
    daemon
        .execute(&session, "assert 'omicverse' not in sys.modules")
        .await;
    daemon.execute(&session, "metadata.version = lambda name: '2.4.1' if name == 'omicverse' else real_version(name)").await;
    let result = daemon.read(&project, &session).await;
    assert!(result.problem.is_none(), "{:?}", result.problem);
    assert_eq!(
        result.facts["checks"][0]["text"],
        "Tested with OmicVerse 2.4.3; this Python has 2.4.1."
    );
    assert_eq!(result.facts["python"]["omicverse_privacy"], "not_reviewed");
    daemon
        .execute(&session, "assert not network_attempts, network_attempts")
        .await;
}

#[tokio::test]
async fn python_guide_warns_when_the_kernel_wrapper_drops_the_hook() {
    let Some(python) = pinned_python() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path();
    let mut daemon = TestDaemon::open(root, Some(&python)).await;
    let Some(_) = daemon.pinned_kernel().await else {
        return;
    };
    let wrapper = root.join("wrapped-python");
    fs::write(&wrapper, "unset PYTHONPATH SANDHILL_OMICVERSE_HOOK_DIR\nexec \"$TEST_PIN_PYTHON\" -m ipykernel_launcher \"$@\"\n").unwrap();
    let kernel = "wrapped-fixture".to_string();
    daemon.add_kernel(
        &kernel,
        vec![
            "/bin/sh".into(),
            wrapper.to_string_lossy().into_owned(),
            "-f".into(),
            "{connection_file}".into(),
        ],
        json!({"TEST_PIN_PYTHON": python}),
    );
    let selected = daemon.ready(Some(kernel.clone())).await.selected.unwrap();
    assert_eq!(
        selected.compatibility,
        GuidedOmicverseCompatibility::Unchecked
    );
    assert_eq!(
        selected.omicverse_privacy,
        OmicversePrivacy::ProtectionNotConfirmed
    );

    fixtures(&python, &daemon, root).await;
    let project = daemon
        .create(
            root,
            "Wrapped",
            GuidedLanguage::Python,
            &[root.join("folder_sample")],
        )
        .await
        .unwrap();
    let session = daemon.start(kernel, &project).await;
    daemon.execute(&session, OFFLINE).await;
    daemon
        .execute(&session, "assert 'omicverse' not in sys.modules")
        .await;
    let result = daemon.read(&project, &session).await;
    assert!(result.problem.is_none(), "{:?}", result.problem);
    assert_eq!(
        result.facts["python"]["omicverse_privacy"],
        "protection_not_confirmed"
    );
    assert_eq!(
        result.facts["checks"][1],
        json!({
            "outcome": "warning",
            "text": "Protection not confirmed for this kernel (Python 3.12 (sandhill-omicverse)): its launcher may drop Sandhill's OmicVerse block. The methods will say so.",
        })
    );
    daemon
        .execute(&session, "assert not network_attempts, network_attempts")
        .await;
}

#[tokio::test]
async fn a_legacy_r_record_opens_and_can_start_again_without_moving_results() {
    let Some(python) = pinned_python() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path();
    let mut daemon = TestDaemon::open(root, Some(&python)).await;
    let Some(kernel) = daemon.pinned_kernel().await else {
        return;
    };
    fixtures(&python, &daemon, root).await;
    let project = daemon
        .create(
            root,
            "Legacy",
            GuidedLanguage::R,
            &[root.join("folder_sample")],
        )
        .await
        .unwrap();
    let record = Path::new(&project).join(GUIDED_RECORD);
    let mut prior: Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
    prior.as_object_mut().unwrap().remove("language");
    prior["steps"][0]["status"] = json!("done");
    let old = serde_json::to_vec(&prior).unwrap();
    fs::write(&record, &old).unwrap();
    let result = Path::new(&project).join("results/sc_filtered.rds");
    fs::write(&result, "first analysis").unwrap();
    let legacy = daemon.analysis(&project).await;
    assert_eq!(legacy.language, GuidedLanguage::R);
    assert_eq!(legacy.steps.len(), 8);

    let next: String = daemon
        .call(Call::GuidedStartAgain {
            project: project.clone(),
            language: GuidedLanguage::Python,
        })
        .await
        .unwrap();
    assert_eq!(Path::new(&next).parent(), Path::new(&project).parent());
    let fresh = daemon.analysis(&next).await;
    assert_eq!(fresh.language, GuidedLanguage::Python);
    assert_eq!(
        fresh.steps.iter().map(|s| s.id).collect::<Vec<_>>(),
        [
            GuidedStepId::Samples,
            GuidedStepId::Quality,
            GuidedStepId::Normalise,
            GuidedStepId::Clusters,
            GuidedStepId::Markers,
            GuidedStepId::Names,
            GuidedStepId::Compare,
            GuidedStepId::Pathways,
            GuidedStepId::Report
        ]
    );
    assert_eq!(fresh.inputs, legacy.inputs);
    assert!(
        fresh
            .steps
            .iter()
            .all(|step| step.status == GuidedStatus::NotRun)
    );
    assert!(
        fs::read_dir(Path::new(&next).join("results"))
            .unwrap()
            .next()
            .is_none()
    );
    assert_eq!(fs::read(&record).unwrap(), old);
    assert_eq!(fs::read_to_string(&result).unwrap(), "first analysis");
    let mut changed = fresh;
    changed.language = GuidedLanguage::R;
    let error = daemon
        .call::<()>(Call::GuidedSave {
            project: next.clone(),
            analysis: changed,
        })
        .await
        .unwrap_err();
    assert!(error.to_string().contains("Choose Start Again"), "{error}");
    let session = daemon.start(kernel, &next).await;
    daemon.execute(&session, OFFLINE).await;
    assert!(daemon.read(&next, &session).await.problem.is_none());
    daemon
        .execute(&session, "assert not network_attempts, network_attempts")
        .await;
}

#[tokio::test]
async fn python_guide_reads_the_local_pbmc3k_copy() {
    let matrix = std::env::var_os("SANDHILL_PBMC3K_MATRIX")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from).map(|home| {
            home.join("Documents/projects/sandhill-sample-real/data/pbmc3k/filtered_gene_bc_matrices/hg19")
        }));
    let Some(matrix) = matrix.filter(|path| path.is_dir()) else {
        eprintln!("skipping Python Guide PBMC3k: no local 10x v2 matrix (SANDHILL_PBMC3K_MATRIX)");
        return;
    };
    let Some(python) = pinned_python() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let mut daemon = TestDaemon::open(dir.path(), Some(&python)).await;
    let Some(kernel) = daemon.pinned_kernel().await else {
        return;
    };
    let project = daemon
        .create(dir.path(), "PBMC3k", GuidedLanguage::Python, &[matrix])
        .await
        .unwrap();
    let session = daemon.start(kernel, &project).await;
    daemon.execute(&session, OFFLINE).await;
    daemon.execute(&session, r#"
import os
limits = ['OMP_NUM_THREADS', 'OPENBLAS_NUM_THREADS', 'NUMBA_NUM_THREADS', 'KMP_DUPLICATE_LIB_OK']
assert all(name not in os.environ for name in limits), {name: os.environ.get(name) for name in limits}
"#).await;
    let result = daemon.read(&project, &session).await;
    assert!(result.problem.is_none(), "{:?}", result.problem);
    assert_eq!(result.facts["samples"][0]["cells"], 2700);
    assert_eq!(result.facts["samples"][0]["genes"], 32738);
    assert_eq!(result.facts["samples"][0]["raw"], true);
    assert_eq!(result.facts["organism"], "human");
    let quality = daemon
        .quality(&project, &session, ScPythonCutoffs::default())
        .await;
    assert!(quality.problem.is_none(), "{:?}", quality.problem);
    assert_eq!(quality.facts["cells"], 2700);
    assert_eq!(quality.facts["doublet_method"], "scdblfinder");
    assert_eq!(quality.facts["doublets_per_sample"], true);
    assert_eq!(quality.facts["outputs"], json!([SC_PYTHON_FILTERED]));
    let kept = quality.facts["kept"].as_u64().unwrap();
    let doublets = quality.facts["doublets"].as_u64().unwrap();
    let scored = quality.facts["samples"][0]["cells_scored"]
        .as_u64()
        .unwrap();
    eprintln!(
        "PBMC3k Python Quality check: kept {kept}/2700, called {doublets} doublets, scored {scored} cells"
    );
    assert_eq!(scored, 2695);
    assert_eq!(kept + doublets, scored);
    assert!(doublets > 0);
    quality_figures(&project, &quality);
    daemon
        .execute(
            &session,
            r#"
from anndata import read_h5ad
from pathlib import Path
import ctypes

if sys.platform == 'darwin':
    loader = ctypes.CDLL(None)
    loader._dyld_image_count.restype = ctypes.c_uint32
    loader._dyld_get_image_name.argtypes = [ctypes.c_uint32]
    loader._dyld_get_image_name.restype = ctypes.c_char_p
    paths = [os.fsdecode(loader._dyld_get_image_name(i)) for i in range(loader._dyld_image_count())]
else:
    paths = [row.split(maxsplit=5)[-1] for row in Path('/proc/self/maps').read_text().splitlines()]
openmp = {Path(p) for p in paths if Path(p).name.startswith(('libomp.', 'libgomp.', 'libgomp-', 'libiomp'))}
assert len(openmp) == 1, openmp
library, = openmp
assert library.resolve().parent == Path(sys.prefix).resolve() / 'lib', library

pbmc = read_h5ad('results/sc_filtered.h5ad')
assert pbmc.n_vars == 13714, pbmc.shape
assert (pbmc.X != pbmc.layers['counts']).nnz == 0
assert not network_attempts, network_attempts
"#,
        )
        .await;
}

#[tokio::test]
async fn the_pinned_environment_uses_the_ask_first_runtime_review() {
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::open(dir.path(), None).await;
    let ready = daemon.ready(None).await;
    if ready.pinned.state == GuidedPythonPinState::UnsupportedPlatform {
        eprintln!("skipping {PIN} review: no pin for this platform");
        return;
    }
    assert_eq!(ready.pinned.state, GuidedPythonPinState::NotMade);
    let runtime = NewRuntime::GuidedOmicverse;
    let failure = daemon
        .call::<Value>(Call::RunRuntime {
            runtime: runtime.clone(),
        })
        .await
        .unwrap_err();
    assert!(
        failure
            .to_string()
            .contains("Review the sandhill-omicverse installation"),
        "{failure}"
    );
    let plan: RuntimePlan = daemon.call(Call::PlanRuntime { runtime }).await.unwrap();
    assert!(plan.refused.is_none(), "{:?}", plan.refused);
    let details = plan.details.unwrap();
    assert_eq!(details.commands.len(), 2);
    assert!(
        details.commands[0].contains("'create'") && details.commands[0].contains("conda-forge'")
    );
    assert!(
        details.commands[1].contains("'--no-deps'")
            && details.commands[1].contains("'omicverse[scanpy]==2.4.3'")
    );
    assert_eq!(plan.command, details.commands.join(" && "));
    assert_eq!(details.measurements, ready.pinned.measurements.unwrap());
    assert_eq!(details.packages, ready.pinned.packages);
    assert!(
        details
            .reason
            .contains("links anndataoom-fast to the OpenMP library")
    );
    assert!(
        details
            .packages
            .iter()
            .any(|p| p.name == "anndataoom-fast" && p.source.contains("linked to conda-forge"))
    );
    assert!(details.free_mb.is_some());
    assert!(
        details
            .privacy
            .contains("known location lookup and usage report")
    );
    assert!(
        !Path::new(&plan.folder).exists(),
        "Review created an environment"
    );
}

#[tokio::test]
async fn check_and_repair_restores_a_separate_real_pin() {
    let configured = |name| std::env::var_os(name).map(PathBuf::from);
    let Some(home) = configured("SANDHILL_GUIDED_REPAIR_TEST_HOME") else {
        eprintln!("skipping real {PIN} repair: no SANDHILL_GUIDED_REPAIR_TEST_HOME");
        return;
    };
    let Some(mamba) = configured("SANDHILL_GUIDED_REPAIR_TEST_MAMBA").filter(|path| path.is_file())
    else {
        eprintln!("skipping real {PIN} repair: no SANDHILL_GUIDED_REPAIR_TEST_MAMBA");
        return;
    };
    let dir = common::tempdir_in(&home).unwrap();
    let root = dir.path();
    let mut daemon = TestDaemon::open(root, None).await;
    if daemon.ready(None).await.pinned.state == GuidedPythonPinState::UnsupportedPlatform {
        eprintln!("skipping real {PIN} repair: no pin for this platform");
        return;
    }
    let forge = daemon.home.join("miniforge3");
    let mamba_cli = forge.join("bin/mamba");
    let cache =
        configured("SANDHILL_GUIDED_REPAIR_TEST_CONDA_CACHE").unwrap_or_else(|| forge.join("pkgs"));
    let quote = |path: &Path| format!("'{}'", path.to_str().unwrap().replace('\'', "'\\''"));
    fs::write(
        &mamba_cli,
        format!(
            "#!/bin/sh\nexport MAMBA_ROOT_PREFIX={} CONDA_PKGS_DIRS={}\nexec {} --no-rc \"$@\"\n",
            quote(&forge),
            quote(&cache),
            quote(&mamba)
        ),
    )
    .unwrap();

    let repair = NewRuntime::GuidedOmicverseRepair;
    let make = NewRuntime::GuidedOmicverse;
    let confirmed = async |daemon: &TestDaemon, runtime: NewRuntime| {
        let started: QuickInstalling = daemon.call(Call::RunRuntime { runtime }).await.unwrap();
        let ended = timeout(Duration::from_secs(360), async {
            loop {
                let terminals: Vec<TerminalInfo> = daemon.call(Call::ListTerminals).await.unwrap();
                if let Some(ended) = terminals
                    .into_iter()
                    .find(|t| t.id == started.job.id && !t.running)
                {
                    break ended;
                }
                sleep(Duration::from_millis(250)).await;
            }
        })
        .await;
        let log = fs::read_to_string(started.log).unwrap_or_default();
        assert_eq!(
            ended.expect(&log).exit.and_then(|status| status.code),
            Some(0),
            "{log}"
        );
    };
    let create: RuntimePlan = daemon
        .call(Call::PlanRuntime {
            runtime: make.clone(),
        })
        .await
        .unwrap();
    assert!(create.refused.is_none(), "{create:?}");
    let prefix = PathBuf::from(create.folder);
    assert_eq!(prefix, forge.join("envs").join(PIN));
    confirmed(&daemon, make).await;
    let ready = daemon.ready(None).await;
    assert!(ready.pinned.can_repair);
    assert!(ready.pinned.problems.is_empty());
    assert_eq!(ready.pinned.sccoda, GuidedScCodaState::NotInstalled);

    let record = root.join("state/installed-by-sandhill.tsv");
    let outside = record.with_extension("held");
    let addon = NewRuntime::GuidedOmicverseScCoda;
    let before = daemon
        .call::<Value>(Call::RunRuntime {
            runtime: addon.clone(),
        })
        .await
        .unwrap_err();
    assert!(before.to_string().contains("Review the scCODA add-on"));
    fs::rename(&record, &outside).unwrap();
    let refused: RuntimePlan = daemon
        .call(Call::PlanRuntime {
            runtime: addon.clone(),
        })
        .await
        .unwrap();
    assert!(
        refused
            .refused
            .unwrap()
            .contains("Make sandhill-omicverse in Sandhill")
    );
    fs::rename(&outside, &record).unwrap();
    let review: RuntimePlan = daemon
        .call(Call::PlanRuntime {
            runtime: addon.clone(),
        })
        .await
        .unwrap();
    assert!(review.refused.is_none(), "{review:?}");
    let details = review.details.unwrap();
    assert_eq!(Path::new(&review.folder), prefix);
    assert!(details.commands[0].contains("'--freeze-installed'"));
    assert!(details.commands[1].contains("'--only-binary=:all:'"));
    assert!(details.commands[1].contains("'pertpy==1.4.0'"));
    assert!(!details.commands[1].contains("omicverse[scanpy]"));
    assert!(details.measurements.download_bytes > 70_000_000);
    assert_eq!(daemon.ready(None).await.pinned, ready.pinned);
    confirmed(&daemon, addon).await;
    let extended = daemon.ready(None).await.pinned;
    assert_eq!(extended.state, GuidedPythonPinState::Ready);
    assert_eq!(extended.sccoda, GuidedScCodaState::Ready);
    assert_eq!(extended.packages, ready.pinned.packages);

    // Restore the pre-repair layout in this disposable prefix. The package
    // version still matches the pin, so the Check must inspect its library.
    let pin: Value =
        serde_json::from_str(include_str!("../assets/quick/sandhill-omicverse.json")).unwrap();
    let platform = if cfg!(target_os = "macos") {
        "osx-arm64"
    } else {
        "linux-64"
    };
    let openmp = &pin["platforms"][platform]["openmp"];
    let runtime = prefix.join(openmp["runtime"].as_str().unwrap());
    let wheel = openmp["wheel_files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|name| prefix.join(name.as_str().unwrap()))
        .find(|file| file.is_symlink())
        .expect("new pin's OpenMP link");
    assert_eq!(
        wheel.canonicalize().unwrap(),
        runtime.canonicalize().unwrap()
    );
    let separate_copy = wheel.with_extension("separate");
    fs::copy(&runtime, &separate_copy).unwrap();
    fs::rename(&separate_copy, &wheel).unwrap();
    let needs_openmp = daemon.ready(None).await.pinned;
    assert_eq!(needs_openmp.state, GuidedPythonPinState::NeedsAttention);
    assert_eq!(needs_openmp.problems.len(), 1);
    assert_eq!(needs_openmp.problems[0].package, "anndataoom-fast");

    let python = prefix.join("bin/python");
    fixtures(&python, &daemon, root).await;
    let project = daemon
        .create(
            root,
            "OpenMP needs Repair",
            GuidedLanguage::Python,
            &[root.join("folder_sample/outs/filtered_feature_bc_matrix")],
        )
        .await
        .unwrap();
    let session = daemon.start(needs_openmp.kernel.unwrap(), &project).await;
    daemon.execute(&session, OFFLINE).await;
    let problem = daemon.read(&project, &session).await.problem.unwrap();
    assert!(
        problem.message.contains("Use Check and Repair"),
        "{problem:?}"
    );
    daemon
        .execute(
            &session,
            "assert 'omicverse' not in sys.modules and not network_attempts",
        )
        .await;
    timeout(WAIT, daemon.client.shutdown(&session.id))
        .await
        .unwrap()
        .unwrap();

    for args in [
        vec!["uninstall", "-y", "pyscdblfinder"],
        vec![
            "install",
            "--no-deps",
            "--no-cache-dir",
            "--only-binary=:all:",
            "pydeseq2==0.5.2",
        ],
    ] {
        let output = timeout(
            WAIT,
            Command::new(&python)
                .env_clear()
                .env("HOME", &daemon.home)
                .env("PATH", "/usr/bin:/bin")
                .env("PIP_CONFIG_FILE", "/dev/null")
                .args([
                    "-IB",
                    "-m",
                    "pip",
                    "--isolated",
                    "--disable-pip-version-check",
                ])
                .args(args)
                .kill_on_drop(true)
                .output(),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let jax = prefix.join("lib/python3.12/site-packages/jax-0.12.1.dist-info");
    fs::rename(&jax, jax.with_extension("held")).unwrap();
    let broken = daemon.ready(None).await.pinned;
    assert_eq!(broken.state, GuidedPythonPinState::NeedsAttention);
    assert!(broken.can_repair);
    assert_eq!(broken.sccoda, GuidedScCodaState::NeedsAttention);
    assert_eq!(broken.problems.len(), 4);
    assert!(
        broken
            .problems
            .iter()
            .any(|p| p.package == "jax" && p.expected == "0.12.1" && p.installed.is_none())
    );
    assert!(
        broken.problems.iter().any(|p| p.package == "pyscdblfinder"
            && p.expected == "0.3.2"
            && p.installed.is_none())
    );
    assert!(broken.problems.iter().any(|p| p.package == "pydeseq2"
        && p.expected == "0.7.0"
        && p.installed.as_deref() == Some("0.5.2")));

    // A personal environment can have even the same name and packages.
    // The install record is what authorizes Sandhill to make changes here.
    fs::rename(&record, &outside).unwrap();
    let personal = daemon.ready(None).await.pinned;
    assert_eq!(personal.problems, broken.problems);
    assert!(!personal.can_repair);
    let refused: RuntimePlan = daemon
        .call(Call::PlanRuntime {
            runtime: repair.clone(),
        })
        .await
        .unwrap();
    assert!(
        refused
            .refused
            .as_deref()
            .unwrap()
            .contains("environment it made")
    );
    fs::rename(&outside, &record).unwrap();

    let failure = daemon
        .call::<Value>(Call::RunRuntime {
            runtime: repair.clone(),
        })
        .await
        .unwrap_err();
    assert!(
        failure
            .to_string()
            .contains("Review the sandhill-omicverse repair")
    );
    let plan: RuntimePlan = daemon
        .call(Call::PlanRuntime {
            runtime: repair.clone(),
        })
        .await
        .unwrap();
    assert!(plan.refused.is_none(), "{plan:?}");
    assert_eq!(Path::new(&plan.folder), prefix);
    let details = plan.details.unwrap();
    assert_eq!(details.commands.len(), 2);
    assert!(
        details.commands[0].contains("'--force-reinstall'")
            && details.commands[0].contains("'install'")
    );
    assert!(
        details.commands[1].contains("'--force-reinstall'")
            && details.commands[1].contains("'pyscdblfinder==0.3.2'")
    );
    assert!(details.packages.starts_with(&broken.packages));
    assert!(details.commands[1].contains("'jax==0.12.1'"));
    assert!(details.free_mb.is_some());
    assert!(plan.download_mb.is_some());
    assert_eq!(daemon.ready(None).await.pinned, broken);
    confirmed(&daemon, repair).await;
    let ready = daemon.ready(None).await;
    assert_eq!(ready.pinned.state, GuidedPythonPinState::Ready);
    assert!(ready.pinned.can_repair);
    assert!(ready.pinned.problems.is_empty());
    assert_eq!(ready.pinned.sccoda, GuidedScCodaState::Ready);
    assert!(wheel.is_symlink());
    assert_eq!(
        wheel.canonicalize().unwrap(),
        runtime.canonicalize().unwrap()
    );
    let kernel = if let Some(other) = pinned_python() {
        // A base-only pin in another Conda installation can be listed
        // first. The repaired, recorded prefix must still supply scCODA.
        let other = other.parent().unwrap().parent().unwrap();
        fs::write(
            daemon.home.join(".conda/environments.txt"),
            format!("{}\n{}\n", other.display(), prefix.display()),
        )
        .unwrap();
        let chosen = daemon.ready(None).await.pinned;
        assert_eq!(chosen.folder.as_deref(), prefix.to_str());
        assert_eq!(chosen.sccoda, GuidedScCodaState::Ready);
        chosen.kernel.expect("the recorded pin with scCODA")
    } else {
        ready.pinned.kernel.expect("the repaired kernel")
    };
    let project = root.to_str().unwrap();
    let session = daemon.start(kernel, project).await;
    daemon.execute(&session, OFFLINE).await;
    daemon
        .execute(
            &session,
            r#"
import omicverse as ov
from pyscdblfinder import ScDblFinder
from pydeseq2.dds import DeseqDataSet
from pertpy.tools import Sccoda
assert callable(ov.pp.qc)
assert not network_attempts, network_attempts
"#,
        )
        .await;
}
