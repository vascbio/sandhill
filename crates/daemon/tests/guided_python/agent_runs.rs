use super::{OFFLINE, TestDaemon, common, phase_two::local_data, pinned_python};
use sandhill_proto::{
    Call, GuideAuthor, GuidedLanguage, GuidedStepId, QuickRequest, QuickResult,
    SC_PYTHON_CLUSTERED, SC_PYTHON_FILTERED, SC_PYTHON_NORMALISED, ScPythonClustering,
    ScPythonCutoffs, ScPythonNormalisation,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::time::timeout;

/// Every file under `folder`, by its path from there.
fn files(folder: &Path, within: &str, found: &mut BTreeMap<String, Vec<u8>>) {
    for entry in fs::read_dir(folder.join(within)).unwrap() {
        let entry = entry.unwrap();
        let name = format!("{within}/{}", entry.file_name().to_string_lossy());
        if entry.path().is_dir() {
            files(folder, &name, found);
        } else {
            found.insert(name, fs::read(entry.path()).unwrap());
        }
    }
}

/// A Python analysis's steps for an agent leave what they leave by hand
/// (`docs/design/ai-guide-plan.md`, “Single-cell, in R and Python”): Quality
/// check to Marker genes on the local PBMC3k copy, in two projects. Tables
/// and figures are the same byte for byte, saved cells by what they hold.
#[tokio::test]
async fn an_agents_python_runs_leave_the_same_as_by_hand() {
    let Some(matrix) = std::env::var_os("SANDHILL_PBMC3K_MATRIX")
        .map(PathBuf::from)
        .or_else(|| local_data("pbmc3k/filtered_gene_bc_matrices/hg19"))
        .filter(|path| path.is_dir())
    else {
        eprintln!("skipping the agent's Python runs: no local SANDHILL_PBMC3K_MATRIX");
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
    let mut projects = Vec::new();
    for (name, agent) in [("By hand", None), ("For an agent", Some("Codex"))] {
        let project = daemon
            .create(
                dir.path(),
                name,
                GuidedLanguage::Python,
                std::slice::from_ref(&matrix),
            )
            .await
            .unwrap();
        let session = daemon.start(kernel.clone(), &project).await;
        daemon.execute(&session, OFFLINE).await;
        let samples = daemon.samples(&project).await;
        let requests = [
            (
                GuidedStepId::Quality,
                QuickRequest::ScQualityPython {
                    samples,
                    cutoffs: ScPythonCutoffs::default(),
                    output: SC_PYTHON_FILTERED.into(),
                },
            ),
            (
                GuidedStepId::Normalise,
                QuickRequest::ScNormalisePython {
                    input: SC_PYTHON_FILTERED.into(),
                    settings: ScPythonNormalisation::default(),
                    output: SC_PYTHON_NORMALISED.into(),
                },
            ),
            (
                GuidedStepId::Clusters,
                QuickRequest::ScClusterPython {
                    input: SC_PYTHON_NORMALISED.into(),
                    settings: ScPythonClustering::Fixed { resolution: 1.0 },
                    output: SC_PYTHON_CLUSTERED.into(),
                },
            ),
            (
                GuidedStepId::Markers,
                QuickRequest::ScMarkersPython {
                    input: SC_PYTHON_CLUSTERED.into(),
                },
            ),
        ];
        let mut said = Vec::new();
        for (step, request) in requests {
            let result = if let Some(agent) = agent {
                let run = daemon.client.call::<QuickResult>(Call::GuideRunTemplate {
                    session: session.id.clone(),
                    project: project.clone(),
                    step,
                    request,
                    author: Some(GuideAuthor {
                        agent: agent.into(),
                        conversation: "one".into(),
                        model: None,
                    }),
                });
                let result = timeout(Duration::from_secs(620), run).await;
                result.expect("the step didn't finish").unwrap()
            } else {
                daemon
                    .analysis_step(&project, &session, step, request)
                    .await
            };
            assert!(result.problem.is_none(), "{step:?}: {:?}", result.problem);
            said.push((step, result.sentence, result.figures));
        }
        projects.push((project, session, said));
    }
    let [(hand, session, by_hand), (project, _, for_agent)] = projects.as_slice() else {
        unreachable!("two projects");
    };
    assert_eq!(by_hand, for_agent);

    let mut kept = [BTreeMap::new(), BTreeMap::new()];
    for (folder, found) in [hand, project].into_iter().zip(&mut kept) {
        files(Path::new(folder), "results", found);
    }
    let [by_hand, for_agent] = kept;
    assert!(by_hand.keys().eq(for_agent.keys()));
    let mut cells = 0;
    for (name, bytes) in &by_hand {
        if for_agent[name] == *bytes {
            continue;
        }
        assert!(name.ends_with(".h5ad"), "not as by hand: {name}");
        cells += 1;
        let [hand, agent] = [hand, project]
            .map(|folder| serde_json::to_string(&Path::new(folder).join(name)).unwrap());
        let code = format!(
            r"
import anndata as ad
import numpy as np

def same(a, b):
    return (a != b).nnz == 0 if hasattr(a, 'nnz') else np.array_equal(a, b, equal_nan=True)

one, two = ad.read_h5ad({hand}), ad.read_h5ad({agent})
assert one.obs.equals(two.obs) and one.var.equals(two.var)
assert same(one.X, two.X)
for part in ('layers', 'obsm', 'varm', 'obsp'):
    first, second = getattr(one, part), getattr(two, part)
    assert set(first) == set(second), part
    for key in first:
        assert same(first[key], second[key]), (part, key)
assert set(one.uns) == set(two.uns)
"
        );
        daemon.execute(session, &code).await;
    }
    daemon
        .execute(session, "assert not network_attempts, network_attempts")
        .await;
    eprintln!(
        "4 steps for an agent left the same {} files as by hand, {cells} by their contents",
        by_hand.len()
    );
}
