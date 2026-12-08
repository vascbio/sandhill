use super::{OFFLINE, TestDaemon, common, pinned_python};
use sandhill_proto::{
    Call, GuidedLanguage, GuidedStepId, QuickRequest, QuickResult, SC_PYTHON_CLUSTERED,
    SC_PYTHON_FILTERED, SC_PYTHON_NORMALISED, ScPythonClustering, ScPythonCutoffs,
    ScPythonNormalisation, SessionInfo,
};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::time::timeout;

impl TestDaemon {
    pub(super) async fn analysis_step(
        &self,
        project: &str,
        session: &SessionInfo,
        step: GuidedStepId,
        request: QuickRequest,
    ) -> QuickResult {
        let result: QuickResult = timeout(
            Duration::from_secs(620),
            self.client.call(Call::QuickRun {
                session: session.id.clone(),
                project: project.into(),
                guided_step: Some(step),
                request,
            }),
        )
        .await
        .unwrap_or_else(|_| panic!("{} timed out", step.label()))
        .unwrap();
        assert!(
            result.problem.is_none(),
            "{}: {:?}",
            step.label(),
            result.problem
        );
        result
    }

    async fn normalise(
        &self,
        project: &str,
        session: &SessionInfo,
        settings: ScPythonNormalisation,
    ) -> QuickResult {
        self.analysis_step(
            project,
            session,
            GuidedStepId::Normalise,
            QuickRequest::ScNormalisePython {
                input: SC_PYTHON_FILTERED.into(),
                settings,
                output: SC_PYTHON_NORMALISED.into(),
            },
        )
        .await
    }

    async fn clusters(
        &self,
        project: &str,
        session: &SessionInfo,
        settings: ScPythonClustering,
    ) -> QuickResult {
        self.analysis_step(
            project,
            session,
            GuidedStepId::Clusters,
            QuickRequest::ScClusterPython {
                input: SC_PYTHON_NORMALISED.into(),
                settings,
                output: SC_PYTHON_CLUSTERED.into(),
            },
        )
        .await
    }
}

pub(super) fn figures(project: &str, reply: &QuickResult, labels: &[&str]) {
    assert!(reply.plot_run.is_some());
    assert_eq!(
        reply
            .figures
            .iter()
            .map(|f| f.label.as_str())
            .collect::<Vec<_>>(),
        labels
    );
    for figure in &reply.figures {
        assert!(
            fs::read(Path::new(project).join(&figure.file))
                .unwrap()
                .starts_with(b"\x89PNG\r\n\x1a\n")
        );
    }
}

fn auto_curve(result: &QuickResult) {
    let curve = result.facts["stability"].as_array().unwrap();
    let chosen = result.facts["resolution"].as_f64().unwrap();
    assert_eq!(curve.len(), 14);
    assert_eq!(
        (
            curve[0]["resolution"].as_f64().unwrap(),
            curve[13]["resolution"].as_f64().unwrap()
        ),
        (0.2, 1.5)
    );
    let point = curve
        .iter()
        .find(|point| point["resolution"] == chosen)
        .unwrap();
    assert_eq!(point["n_clusters"], result.facts["cluster_count"]);
    let score = |point: &serde_json::Value| point["excess_stability"].as_f64().unwrap();
    assert!(
        curve
            .iter()
            .any(|point| point["stability_null"].as_f64().unwrap() != 0.)
    );
    for row in curve {
        let observed = row["stability_real"].as_f64().unwrap();
        let null = row["stability_null"].as_f64().unwrap();
        assert!((observed - null - score(row)).abs() < 1e-12);
        if row["n_clusters"].as_u64().unwrap() >= 3 {
            assert!(score(row) <= score(point));
        }
    }
}

#[tokio::test]
async fn normalise_keeps_rare_genes_and_clusters_repeat_with_the_same_seed() {
    let Some(python) = pinned_python() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let mut daemon = TestDaemon::open(dir.path(), Some(&python)).await;
    let Some(kernel) = daemon.pinned_kernel().await else {
        return;
    };
    super::fixtures(&python, &daemon, dir.path()).await;
    let project = daemon
        .create(
            dir.path(),
            "Python phases",
            GuidedLanguage::Python,
            &[dir.path().join("folder_sample")],
        )
        .await
        .unwrap();
    let session = daemon.start(kernel, &project).await;
    daemon.execute(&session, OFFLINE).await;
    daemon
        .execute(
            &session,
            include_str!("../fixtures/guided_python_normalise.py"),
        )
        .await;
    let normal = daemon
        .normalise(
            &project,
            &session,
            ScPythonNormalisation {
                variable_genes: 300,
                dims: 50,
                integrate: true,
            },
        )
        .await;
    assert_eq!(normal.facts["cells"], 2400);
    assert_eq!(normal.facts["genes"], 600);
    assert_eq!(normal.facts["dims"], 50);
    assert_eq!(normal.facts["variable_genes"], 300);
    assert_eq!(normal.facts["raw_counts_kept"], true);
    assert_eq!(normal.facts["integrated"], true);
    assert_eq!(normal.facts["harmony_key"], "X_pca_harmony");
    assert_eq!(
        normal.facts["pca_variance_ratio"].as_array().unwrap().len(),
        50
    );
    assert_eq!(normal.facts["outputs"], json!([SC_PYTHON_NORMALISED]));
    figures(&project, &normal, &["Variable genes", "PCA elbow plot"]);
    daemon
        .execute(
            &session,
            r#"
normalised = ad.read_h5ad('results/sc_normalised.h5ad')
assert normalised.shape == adata.shape
assert (normalised.layers['counts'] != adata.X).nnz == 0
expected = adata.X.multiply(1 / normalised.obs['normalisation_factor'].to_numpy()[:, None]).tocsr()
expected.data = np.log1p(expected.data)
assert np.max(np.abs((expected - normalised.X).data), initial=0) < 1e-6
assert not normalised.var.loc['Rare', 'highly_variable']
assert normalised.var.loc['Rare', 'residual_variances'] > 0
assert (normalised[:, ['Rare']].X > 0).sum() == 1
assert np.allclose(normalised.obsm['X_pca_harmony'], normalised.obsm['X_harmony'])
assert not np.allclose(normalised.obsm['X_pca'], normalised.obsm['X_pca_harmony'])
assert not network_attempts, network_attempts
"#,
        )
        .await;
    let inferred = daemon
        .clusters(&project, &session, ScPythonClustering::Automatic)
        .await;
    auto_curve(&inferred);
    assert_eq!(inferred.facts["embedding"], "X_pca_harmony");
    assert_eq!(inferred.facts["cell_cycle_scored"], true);
    assert_eq!(inferred.facts["outputs"], json!([SC_PYTHON_CLUSTERED]));
    figures(
        &project,
        &inferred,
        &[
            "Resolution stability",
            "UMAP by cluster",
            "UMAP by cell-cycle phase",
            "UMAP by sample",
        ],
    );
    timeout(Duration::from_secs(10), async {
        let mut saw_real = false;
        let mut saw_null = false;
        // The Guide's thin bar reads these (2026-12-07, Q927).
        let mut counted_real = false;
        let mut counted_null = false;
        while !saw_real || !saw_null || !counted_real || !counted_null {
            let event = daemon.client.next_event().await.unwrap();
            if let Some(text) = event.content["text"].as_str() {
                saw_real |= text.contains("Choosing a resolution: 6 of 14 tried…");
                saw_null |= text.contains("Checking shuffled data: 14 of 14 tried…");
                counted_real |=
                    text.contains("SANDHILL_QUICK_PROGRESS 6 14 Choosing a resolution");
                counted_null |=
                    text.contains("SANDHILL_QUICK_PROGRESS 14 14 Checking shuffled data");
            }
        }
    })
    .await
    .expect("no resolution progress");
    daemon.execute(&session, r#"
first = ad.read_h5ad('results/sc_clustered.h5ad')
assert list(first.obs['cluster'].cat.categories) == [str(i) for i in range(1, first.obs['cluster'].nunique() + 1)]
assert first.obs_names.equals(normalised.obs_names)
assert (first.layers['counts'] != adata.X).nnz == 0
assert (first.X != normalised.X).nnz == 0
assert first.obsm['X_umap'].shape == (2400, 2)
assert first.obs['phase'].isin(['G1', 'S', 'G2M']).all()
assert not network_attempts, network_attempts
"#).await;
    let repeated = daemon
        .clusters(&project, &session, ScPythonClustering::Automatic)
        .await;
    assert_eq!(inferred.facts["clusters"], repeated.facts["clusters"]);
    assert_eq!(inferred.facts["stability"], repeated.facts["stability"]);
    daemon
        .execute(
            &session,
            r#"
second = ad.read_h5ad('results/sc_clustered.h5ad')
assert first.obs['cluster'].equals(second.obs['cluster'])
assert not network_attempts, network_attempts
"#,
        )
        .await;
    let fixed = daemon
        .clusters(
            &project,
            &session,
            ScPythonClustering::Fixed { resolution: 1.0 },
        )
        .await;
    assert_eq!(fixed.facts["resolution_mode"], "fixed");
    assert_eq!(fixed.facts["resolution"], 1.0);
    assert_eq!(fixed.facts["stability"], json!([]));
    figures(
        &project,
        &fixed,
        &[
            "UMAP by cluster",
            "UMAP by cell-cycle phase",
            "UMAP by sample",
        ],
    );
    daemon
        .execute(&session, "assert not network_attempts, network_attempts")
        .await;
}

#[tokio::test]
async fn python_clusters_the_local_pbmc3k_copy() {
    let Some(matrix) = std::env::var_os("SANDHILL_PBMC3K_MATRIX")
        .map(PathBuf::from)
        .or_else(|| local_data("pbmc3k/filtered_gene_bc_matrices/hg19"))
        .filter(|path| path.is_dir())
    else {
        eprintln!("skipping Python Clusters PBMC3k: no local SANDHILL_PBMC3K_MATRIX");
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
        .create(
            dir.path(),
            "PBMC3k clusters",
            GuidedLanguage::Python,
            &[matrix],
        )
        .await
        .unwrap();
    let session = daemon.start(kernel, &project).await;
    daemon.execute(&session, OFFLINE).await;
    daemon
        .execute(
            &session,
            r#"
from functools import wraps
from pyscdblfinder import ScDblFinder
from anndata import read_h5ad
doublet_calls = []
run_doublets = ScDblFinder.run
@wraps(run_doublets)
def record_calls(self, *args, **kwargs):
    result = run_doublets(self, *args, **kwargs)
    doublet_calls.append(self.adata.obs['scDblFinder_class'].copy())
    return result
ScDblFinder.run = record_calls
"#,
        )
        .await;
    let quality = daemon
        .quality(&project, &session, ScPythonCutoffs::default())
        .await;
    assert!(quality.problem.is_none(), "{:?}", quality.problem);
    let normal = daemon
        .normalise(&project, &session, ScPythonNormalisation::default())
        .await;
    let clusters = daemon
        .clusters(&project, &session, ScPythonClustering::Automatic)
        .await;
    assert_eq!(clusters.facts["cells"], quality.facts["kept"]);
    assert_eq!(normal.facts["variable_genes"], 2000);
    assert_eq!(normal.facts["dims"], 50);
    assert_eq!(clusters.facts["embedding"], "X_pca");
    assert_eq!(clusters.facts["cell_cycle_scored"], true);
    assert_eq!(clusters.facts["integration_suggested"], false);
    auto_curve(&clusters);
    eprintln!(
        "PBMC3k Python: {} cells, {} genes, {} clusters at {}, sizes {}, cell cycle {}",
        clusters.facts["cells"],
        normal.facts["genes"],
        clusters.facts["cluster_count"],
        clusters.facts["resolution"],
        cluster_sizes(&clusters),
        clusters.facts["cell_cycle"]
    );
    daemon
        .execute(
            &session,
            r#"
kept_first = read_h5ad('results/sc_filtered.h5ad', backed='r')
kept_first_ids = kept_first.obs_names.copy()
kept_first.file.close()
clustered_first = read_h5ad('results/sc_clustered.h5ad', backed='r')
cluster_first = clustered_first.obs['cluster'].copy()
clustered_first.file.close()
assert not network_attempts, network_attempts
"#,
        )
        .await;
    let quality_again = daemon
        .quality(&project, &session, ScPythonCutoffs::default())
        .await;
    assert!(
        quality_again.problem.is_none(),
        "{:?}",
        quality_again.problem
    );
    assert_eq!(quality_again.facts, quality.facts);
    daemon
        .normalise(&project, &session, ScPythonNormalisation::default())
        .await;
    let clusters_again = daemon
        .clusters(&project, &session, ScPythonClustering::Automatic)
        .await;
    assert_eq!(clusters_again.facts["clusters"], clusters.facts["clusters"]);
    assert_eq!(
        clusters_again.facts["stability"],
        clusters.facts["stability"]
    );
    daemon
        .execute(
            &session,
            r#"
assert len(doublet_calls) == 2
assert doublet_calls[0].equals(doublet_calls[1])
kept_again = read_h5ad('results/sc_filtered.h5ad', backed='r')
assert kept_first_ids.equals(kept_again.obs_names)
kept_again.file.close()
clustered_again = read_h5ad('results/sc_clustered.h5ad', backed='r')
assert cluster_first.equals(clustered_again.obs['cluster'])
clustered_again.file.close()
assert not network_attempts, network_attempts
"#,
        )
        .await;
    super::phase_three::pbmc3k_markers(&mut daemon, &project, &session).await;
}

fn local_data(relative: &str) -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    Some(
        home.join("Documents/projects/sandhill-sample-real/data")
            .join(relative),
    )
}

fn cluster_sizes(result: &QuickResult) -> String {
    result.facts["clusters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["cells"].to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

#[tokio::test]
async fn python_clusters_kang_with_and_without_harmony() {
    let Some(filtered) = std::env::var_os("SANDHILL_KANG2018_FILTERED")
        .map(PathBuf::from)
        .or_else(|| local_data("kang2018/filtered"))
        .filter(|path| path.is_dir())
    else {
        eprintln!("skipping Python Clusters Kang 2018: no local SANDHILL_KANG2018_FILTERED");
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
    let mut inputs: Vec<_> = fs::read_dir(&filtered)
        .unwrap()
        .filter_map(|entry| {
            let matrix = entry.ok()?.path().join("filtered_feature_bc_matrix");
            matrix.is_dir().then_some(matrix)
        })
        .collect();
    inputs.sort_unstable();
    assert_eq!(inputs.len(), 16);
    let project = daemon
        .create(dir.path(), "Kang 2018", GuidedLanguage::Python, &inputs)
        .await
        .unwrap();
    let session = daemon.start(kernel, &project).await;
    daemon.execute(&session, OFFLINE).await;
    let mut samples = daemon.samples(&project).await;
    for sample in &mut samples {
        sample.condition = Some(
            match sample.name.rsplit_once('_').unwrap().1 {
                "ctrl" => "control",
                "stim" => "stimulated",
                _ => panic!("unexpected sample {}", sample.name),
            }
            .into(),
        );
    }
    let quality = daemon
        .analysis_step(
            &project,
            &session,
            GuidedStepId::Quality,
            QuickRequest::ScQualityPython {
                samples,
                cutoffs: ScPythonCutoffs {
                    doublets: false,
                    ..Default::default()
                },
                output: SC_PYTHON_FILTERED.into(),
            },
        )
        .await;
    for integrate in [false, true] {
        let normal = daemon
            .normalise(
                &project,
                &session,
                ScPythonNormalisation {
                    integrate,
                    ..Default::default()
                },
            )
            .await;
        let clusters = daemon
            .clusters(&project, &session, ScPythonClustering::Automatic)
            .await;
        assert_eq!(normal.facts["integrated"], integrate);
        assert_eq!(clusters.facts["integrated"], integrate);
        assert_eq!(clusters.facts["cells"], quality.facts["kept"]);
        assert_eq!(clusters.facts["cell_cycle_scored"], true);
        auto_curve(&clusters);
        eprintln!(
            "Kang 2018 Python, Harmony {integrate}: {} of {} cells, {} genes, {} clusters at {}, sizes {}, sample warning {}, cell cycle {}",
            clusters.facts["cells"],
            quality.facts["cells"],
            normal.facts["genes"],
            clusters.facts["cluster_count"],
            clusters.facts["resolution"],
            cluster_sizes(&clusters),
            clusters.facts["integration_suggested"],
            clusters.facts["cell_cycle"]
        );
        daemon
            .execute(&session, "assert not network_attempts, network_attempts")
            .await;
    }
}
