use super::{OFFLINE, TestDaemon, common, phase_two::figures, pinned_python};
use sandhill_proto::{
    Call, GuidedLanguage, GuidedStepId, QuickInstalling, QuickRequest, QuickResult,
    SC_CLUSTER_NAMES, SC_PYTHON_CLUSTERED, SC_PYTHON_MARKERS, SC_PYTHON_NAMED, SCSA_DATABASE,
    ScClusterName, ScsaDatabaseState, ScsaDownloadPlan, ScsaSpecies, SessionInfo, TerminalInfo,
};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::time::{sleep, timeout};

fn reference() -> Option<PathBuf> {
    let file = std::env::var_os("SANDHILL_SCSA_DB")
        .map(PathBuf::from)
        .or_else(|| {
            let home = PathBuf::from(std::env::var_os("HOME")?);
            Some(home.join("phase3-scsa/pySCSA_2023_v2_plus.db"))
        });
    let file = file.filter(|file| file.is_file());
    if file.is_none() {
        eprintln!("skipping SCSA scoring: no local SANDHILL_SCSA_DB (pySCSA_2023_v2_plus.db)");
    }
    file
}

impl TestDaemon {
    async fn markers(&self, project: &str, session: &SessionInfo) -> QuickResult {
        self.analysis_step(
            project,
            session,
            GuidedStepId::Markers,
            QuickRequest::ScMarkersPython {
                input: SC_PYTHON_CLUSTERED.into(),
            },
        )
        .await
    }

    async fn suggest_scsa(
        &self,
        project: &str,
        session: &SessionInfo,
        species: Option<ScsaSpecies>,
    ) -> QuickResult {
        self.call(Call::QuickRun {
            session: session.id.clone(),
            project: project.into(),
            guided_step: Some(GuidedStepId::Names),
            request: QuickRequest::ScSuggestScsa {
                input: SC_PYTHON_CLUSTERED.into(),
                species,
            },
        })
        .await
        .unwrap()
    }

    async fn scsa_plan(&self, project: &str) -> ScsaDownloadPlan {
        self.call(Call::PlanScsaDownload {
            project: project.into(),
        })
        .await
        .unwrap()
    }
}

#[tokio::test]
async fn python_wilcoxon_finds_planted_markers_and_saves_only_the_names_chosen() {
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
            "Planted markers",
            GuidedLanguage::Python,
            &[dir
                .path()
                .join("folder_sample/outs/filtered_feature_bc_matrix")],
        )
        .await
        .unwrap();
    let session = daemon.start(kernel, &project).await;
    daemon.execute(&session, OFFLINE).await;
    daemon.execute(&session, r#"
import anndata as ad
import numpy as np
import pandas as pd
from scipy import sparse

markers1 = ['Ms4a1', 'Cd79a', 'Cd19', 'Cd74', 'Cd79b', 'H2-Aa', 'Bank1']
markers2 = ['Lyz2', 'Cd14', 'S100a8', 'S100a9', 'Lst1', 'Csf1r', 'Ctss']
genes = markers1 + markers2 + ['Actb', 'Gapdh', 'mt-Nd1']
raw = np.zeros((72, len(genes)), dtype=np.int32)
raw[:36, :7] = np.arange(16, 9, -1)
raw[36:, 7:14] = np.arange(20, 13, -1)
raw[:, 14:] = [20, 9, 7]
obs = pd.DataFrame({'cluster': pd.Categorical(['1'] * 36 + ['2'] * 36), 'sample': 'fixture'},
                   index=[f'cell{i}' for i in range(len(raw))])
var = pd.DataFrame({'gene_id': genes, 'gene_symbol': genes, 'highly_variable': [False] * 14 + [True] * 3}, index=genes)
clustered = ad.AnnData(sparse.csr_matrix(np.log1p(raw).astype(np.float32)), obs=obs, var=var)
clustered.layers['counts'] = sparse.csr_matrix(raw)
clustered.obsm['X_umap'] = np.column_stack((np.arange(len(raw)) // 36, np.arange(len(raw)) % 36)).astype(float)
clustered.uns['sandhill_normalise'] = {'dims': 2}
clustered.write_h5ad('results/sc_clustered.h5ad')
"#).await;
    let markers = daemon.markers(&project, &session).await;
    assert_eq!(markers.facts["rows"], 14);
    assert_eq!(markers.facts["genes_tested"], 17);
    assert_eq!(markers.facts["exploratory"], true);
    assert_eq!(markers.table.as_ref().unwrap().file, SC_PYTHON_MARKERS);
    figures(&project, &markers, &["Top cluster marker genes"]);
    daemon.execute(&session, r#"
table = pd.read_csv('results/sc_markers.csv')
assert list(table.columns) == ['cluster', 'gene', 'avg_log2FC', 'pct.1', 'pct.2', 'p_val', 'p_val_adj']
assert set(table.loc[table['cluster'] == 1, 'gene']) == set(markers1)
assert set(table.loc[table['cluster'] == 2, 'gene']) == set(markers2)
assert (table['pct.1'] == 1).all() and (table['pct.2'] == 0).all()
assert not network_attempts, network_attempts
"#).await;

    let target = Path::new(&project).join(SCSA_DATABASE);
    let refused = daemon
        .call::<QuickInstalling>(Call::RunScsaDownload {
            project: project.clone(),
        })
        .await
        .unwrap_err();
    assert!(
        refused
            .to_string()
            .contains("Review the SCSA database download")
    );
    let missing = daemon.scsa_plan(&project).await;
    assert_eq!(missing.state, ScsaDatabaseState::Missing);
    assert_eq!(missing.file, target.to_str().unwrap());
    assert_eq!(missing.bytes, 14_772_644);
    assert!(missing.source.starts_with("https://stacks.stanford.edu/"));
    assert!(!target.parent().unwrap().exists());
    let problem = daemon
        .suggest_scsa(&project, &session, Some(ScsaSpecies::Mouse))
        .await
        .problem
        .unwrap();
    assert!(problem.message.contains("Get the Database"));

    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, vec![0; missing.bytes as usize]).unwrap();
    assert_eq!(
        daemon.scsa_plan(&project).await.state,
        ScsaDatabaseState::Invalid
    );
    let problem = daemon
        .suggest_scsa(&project, &session, None)
        .await
        .problem
        .unwrap();
    assert!(problem.message.contains("incomplete or different"));
    if let Some(reference) = reference() {
        // Another approved window may have finished while the review was open.
        // Exercise the real job with the checked local file.
        fs::copy(reference, &target).unwrap();
        let started: QuickInstalling = daemon
            .call(Call::RunScsaDownload {
                project: project.clone(),
            })
            .await
            .unwrap();
        let ended = timeout(Duration::from_secs(30), async {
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
        .await
        .expect("SCSA job did not finish");
        let log = fs::read_to_string(started.log).unwrap();
        assert_eq!(ended.exit.and_then(|status| status.code), Some(0), "{log}");
        assert!(log.contains("marker database is ready"), "{log}");
        assert_eq!(
            daemon.scsa_plan(&project).await.state,
            ScsaDatabaseState::Ready
        );
        let result = daemon
            .suggest_scsa(&project, &session, Some(ScsaSpecies::Mouse))
            .await;
        assert!(result.problem.is_none(), "{:?}", result.problem);
        assert_eq!(result.facts["species"], "mouse");
        let rows = result.facts["suggestions"].as_array().unwrap();
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert_eq!(rows[0]["source"], "scsa");
        assert_eq!(rows[0]["name"], "B cell");
        assert!(
            rows[0]["markers"]
                .as_array()
                .unwrap()
                .contains(&json!("Ms4a1"))
        );
        assert_eq!(rows[0]["cluster"], "1");
        assert_eq!(rows[1]["cluster"], "2");
    }

    assert!(!Path::new(&project).join(SC_PYTHON_NAMED).exists());
    assert!(!Path::new(&project).join(SC_CLUSTER_NAMES).exists());
    let names = vec![
        ScClusterName {
            cluster: "1".into(),
            name: "My B cells".into(),
            markers: vec!["Ms4a1".into(), "Cd79a".into()],
        },
        ScClusterName {
            cluster: "2".into(),
            name: " ".into(),
            markers: vec![],
        },
    ];
    let result = daemon
        .analysis_step(
            &project,
            &session,
            GuidedStepId::Names,
            QuickRequest::ScNamesPython {
                input: SC_PYTHON_CLUSTERED.into(),
                names,
                output: SC_PYTHON_NAMED.into(),
            },
        )
        .await;
    assert_eq!(result.table.as_ref().unwrap().file, SC_CLUSTER_NAMES);
    assert_eq!(result.facts["named"], 1);
    assert_eq!(result.facts["unknown"], 1);
    figures(&project, &result, &["UMAP by named cluster"]);
    daemon.execute(&session, r#"
summary = pd.read_csv('results/sc_cluster_names.csv', keep_default_na=False)
assert summary.to_dict('records') == [
    {'cluster': 1, 'name': 'My B cells', 'cells': 36, 'markers': 'Ms4a1; Cd79a'},
    {'cluster': 2, 'name': 'Unknown', 'cells': 36, 'markers': ''},
]
assert 'cell_type' not in ad.read_h5ad('results/sc_clustered.h5ad').obs
named = ad.read_h5ad('results/sc_named.h5ad')
assert named.obs['cell_type'].to_list() == ['My B cells'] * 36 + ['Unknown'] * 36
assert named.obs_names.equals(clustered.obs_names)
assert named.var_names.equals(clustered.var_names)
assert (named.X != clustered.X).nnz == (named.layers['counts'] != clustered.layers['counts']).nnz == 0
assert not network_attempts, network_attempts
"#).await;
}

pub(super) async fn pbmc3k_markers(daemon: &mut TestDaemon, project: &str, session: &SessionInfo) {
    let markers = daemon.markers(project, session).await;
    assert_eq!(markers.facts["genes_tested"], 13714);
    figures(project, &markers, &["Top cluster marker genes"]);
    eprintln!(
        "PBMC3k Python markers: {} rows; top {}",
        markers.facts["rows"], markers.facts["top"]
    );
    daemon
        .execute(
            session,
            r#"
import pandas as pd
table = pd.read_csv('results/sc_markers.csv')
assert {'MS4A1', 'LYZ'}.issubset(set(table['gene']))
assert not network_attempts, network_attempts
"#,
        )
        .await;
    if let Some(reference) = reference() {
        let target = Path::new(project).join(SCSA_DATABASE);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::copy(reference, target).unwrap();
        assert_eq!(
            daemon.scsa_plan(project).await.state,
            ScsaDatabaseState::Ready
        );
        let suggestions = daemon.suggest_scsa(project, session, None).await;
        assert!(suggestions.problem.is_none(), "{:?}", suggestions.problem);
        assert_eq!(suggestions.facts["species"], "human");
        let rows = suggestions.facts["suggestions"].as_array().unwrap();
        eprintln!("PBMC3k Python SCSA: {}", suggestions.facts["suggestions"]);
        assert!(
            rows.iter().any(|row| matches_label(row, "B cell", "MS4A1")),
            "{rows:?}"
        );
        assert!(
            rows.iter().any(|row| matches_label(row, "Monocyte", "LYZ")),
            "{rows:?}"
        );
        daemon
            .execute(session, "assert not network_attempts, network_attempts")
            .await;
    }
}

fn matches_label(row: &Value, label: &str, gene: &str) -> bool {
    row["name"] == label
        && row["markers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|marker| marker == gene)
}
