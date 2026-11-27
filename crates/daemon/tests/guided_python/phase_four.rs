use super::{OFFLINE, TestDaemon, common, phase_two::figures, pinned_python};
use sandhill_proto::{
    GuidedLanguage, GuidedStepId, QuickRequest, QuickResult, SC_PYTHON_FILTERED, SC_PYTHON_NAMED,
    ScPythonCompareSettings, ScPythonCutoffs, ScSample, SessionInfo,
};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

const OUTPUT: &str = "results/pseudobulk";

impl TestDaemon {
    pub(super) async fn compare(
        &self,
        project: &str,
        session: &SessionInfo,
        samples: &[ScSample],
        conditions: &[&str],
    ) -> QuickResult {
        self.analysis_step(
            project,
            session,
            GuidedStepId::Compare,
            QuickRequest::ScComparePython {
                input: SC_PYTHON_NAMED.into(),
                samples: samples.to_vec(),
                conditions: conditions.iter().map(|s| (*s).into()).collect(),
                settings: ScPythonCompareSettings::default(),
                directory: OUTPUT.into(),
            },
        )
        .await
    }
}

pub(super) fn assign(samples: &mut [ScSample]) {
    for sample in samples {
        sample.condition = Some(
            match sample.name.rsplit_once('_').unwrap() {
                ("ctrl", _) | (_, "ctrl") => "control",
                ("stim", _) | (_, "stim") => "stimulated",
                ("rec", _) => "recovery",
                _ => panic!("unexpected sample {}", sample.name),
            }
            .into(),
        );
    }
}

fn cell_type<'a>(result: &'a QuickResult, label: &str) -> &'a Value {
    result.facts["cell_types"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["cell_type"] == label)
        .unwrap_or_else(|| panic!("no {label}: {}", result.facts["cell_types"]))
}

#[tokio::test]
async fn python_compare_sums_samples_and_checks_replication_before_testing() {
    let Some(python) = pinned_python() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let mut daemon = TestDaemon::open(dir.path(), Some(&python)).await;
    let Some(kernel) = daemon.pinned_kernel().await else {
        return;
    };
    super::write_fixtures(
        &python,
        &daemon,
        dir.path(),
        include_str!("../fixtures/guided_python_compare.py"),
    )
    .await;
    let inputs = ["ctrl_1", "ctrl_2", "stim_1", "stim_2", "rec_1", "rec_2"]
        .map(|name| dir.path().join(name).join("filtered_feature_bc_matrix"));
    let project = daemon
        .create(
            dir.path(),
            "Planted changes",
            GuidedLanguage::Python,
            &inputs,
        )
        .await
        .unwrap();
    let into = Path::new(&project);
    fs::copy(dir.path().join("named.h5ad"), into.join(SC_PYTHON_NAMED)).unwrap();
    let session = daemon.start(kernel, &project).await;
    daemon.execute(&session, OFFLINE).await;

    let mut samples = daemon.samples(&project).await;
    for sample in &mut samples {
        sample.condition = Some("control".into());
    }
    let skipped = daemon
        .compare(&project, &session, &samples, &["control"])
        .await;
    assert_eq!(skipped.facts["status"], "skipped");
    assert!(
        skipped
            .sentence
            .unwrap()
            .contains("there is nothing to compare")
    );
    assert!(skipped.figures.is_empty() && skipped.table.is_none() && skipped.tables.is_empty());
    assert_eq!(skipped.facts["outputs"], json!([]));
    assert!(!into.join(OUTPUT).join("summary.csv").exists());

    assign(&mut samples);
    let mut singleton = samples.clone();
    singleton
        .iter_mut()
        .find(|s| s.name == "stim_2")
        .unwrap()
        .condition = None;
    let conditions = ["control", "stimulated", "recovery"];
    let shares_only = daemon
        .compare(&project, &session, &singleton, &conditions)
        .await;
    assert_eq!(shares_only.facts["status"], "shares_only");
    assert!(
        shares_only
            .sentence
            .as_deref()
            .unwrap()
            .contains("There is only 1 stimulated sample.")
    );
    assert_eq!(shares_only.facts["shares_tested"], false);
    assert_eq!(shares_only.facts["sccoda"]["status"], "too_few_samples");
    assert!(shares_only.tables.is_empty());
    assert!(!into.join(OUTPUT).join("Population_A/counts.csv").exists());
    figures(
        &project,
        &shares_only,
        &["Each sample’s share of each cell type"],
    );

    let no_type = daemon
        .analysis_step(
            &project,
            &session,
            GuidedStepId::Compare,
            QuickRequest::ScComparePython {
                input: SC_PYTHON_NAMED.into(),
                samples: samples.clone(),
                conditions: conditions.iter().map(|value| (*value).into()).collect(),
                settings: ScPythonCompareSettings {
                    min_cells: 100,
                    ..Default::default()
                },
                directory: OUTPUT.into(),
            },
        )
        .await;
    assert_eq!(no_type.facts["status"], "no_eligible_cell_types");
    assert!(no_type.tables.is_empty());
    figures(
        &project,
        &no_type,
        &["Each sample’s share of each cell type"],
    );

    let result = daemon
        .compare(&project, &session, &samples, &conditions)
        .await;
    assert_eq!(result.facts["status"], "compared");
    assert_eq!(result.facts["shares"], json!([]));
    assert_eq!(result.facts["min_cells"], 10);
    assert_eq!(result.facts["min_samples"], 2);
    assert_eq!(result.facts["cutoffs"], json!({"padj":0.05,"lfc":1.0}));
    assert_eq!(result.facts["shares_tested"], false);
    assert_eq!(result.facts["sccoda"]["status"], "not_installed");
    assert!(!into.join(OUTPUT).join("shares.csv").exists());
    assert_ne!(result.facts["shares_note"], Value::Null);
    assert_eq!(
        result.table.as_ref().unwrap().file,
        format!("{OUTPUT}/summary.csv")
    );
    assert_eq!(result.tables.len(), 4);
    assert_eq!(cell_type(&result, "Population A")["cells"], 96);
    assert_eq!(
        cell_type(&result, "Population A")["samples"],
        json!({"control":2,"stimulated":2,"recovery":2})
    );
    let small = cell_type(&result, "Population C");
    assert_eq!(small["compared"], false);
    assert_eq!(
        small["samples"],
        json!({"control":2,"stimulated":1,"recovery":2})
    );
    assert_eq!(small["left_out"], json!(["stim_2"]));
    assert!(
        small["reason"]
            .as_str()
            .unwrap()
            .contains("Only 1 stimulated sample has 10 or more of them.")
    );
    for id in [5, 6] {
        let unnamed = cell_type(&result, &format!("Unknown (cluster {id})"));
        assert_eq!(unnamed["compared"], false);
        assert_eq!(unnamed["cells"], 48);
        assert!(
            unnamed["reason"]
                .as_str()
                .unwrap()
                .starts_with("No control sample has 10 or more of them.")
        );
    }
    figures(
        &project,
        &result,
        &[
            "Genes higher and lower by cell type",
            "Each sample’s share of each cell type",
            "Volcano: Population A: stimulated vs control",
            "Volcano: Population A: recovery vs control",
            "Volcano: Population B: stimulated vs control",
            "Volcano: Population B: recovery vs control",
        ],
    );
    daemon.execute(&session, r#"
import anndata as ad
import numpy as np
import pandas as pd
from scipy import io
from pathlib import Path
named = ad.read_h5ad('results/sc_named.h5ad')
output = Path('results/pseudobulk')
for type_name in ['Population A', 'Population B']:
    folder = output / type_name.replace(' ', '_')
    a = pd.read_csv(folder / 'counts.csv', index_col='gene')
    sheet = pd.read_csv(folder / 'samples.csv')
    assert list(a.columns) == sheet['sample'].to_list()
    for sample in a.columns:
        provided = io.mmread(Path('data') / sample / 'filtered_feature_bc_matrix' / 'matrix.mtx.gz').tocsc()
        select = named.obs.loc[named.obs['sample'] == sample, 'cell_type'] == type_name
        assert np.array_equal(a[sample].to_numpy(), np.asarray(provided[:, select.to_numpy()].sum(axis=1)).ravel())
    for condition in ['stimulated', 'recovery']:
        de = pd.read_csv(folder / f'changed_{condition}_vs_control.csv', index_col='gene')
        assert list(de.columns) == ['log2FoldChange', 'pvalue', 'padj', 'baseMean', 'pct_higher', 'pct_lower']
        assert de.index.is_unique
        for gene, label, expected_condition in [('ISG15', 'Population A', 'stimulated'),
                ('IFI6', 'Population A', 'stimulated'), ('RecoveryMarker', 'Population B', 'recovery')]:
            called = de.loc[gene, 'log2FoldChange'] > 1 and de.loc[gene, 'padj'] < .05
            assert called == (label == type_name and condition == expected_condition), (type_name, condition, gene, de.loc[gene])
assert not network_attempts, network_attempts
"#).await;
}

#[tokio::test]
async fn python_compare_kang2018_finds_stimulated_isg15_and_ifi6() {
    let Some(filtered) = std::env::var_os("SANDHILL_KANG2018_FILTERED")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| {
                PathBuf::from(home)
                    .join("Documents/projects/sandhill-sample-real/data/kang2018/filtered")
            })
        })
        .filter(|path| path.is_dir() && path.with_file_name("cells.tsv.gz").is_file())
    else {
        eprintln!(
            "skipping Python Compare Kang 2018: no SANDHILL_KANG2018_FILTERED with local 10x data and cells.tsv.gz"
        );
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
        .create(
            dir.path(),
            "Matched Kang models",
            GuidedLanguage::Python,
            &inputs,
        )
        .await
        .unwrap();
    let session = daemon.start(kernel, &project).await;
    daemon.execute(&session, OFFLINE).await;
    let mut samples = daemon.samples(&project).await;
    assign(&mut samples);

    let parity = std::env::var_os("SANDHILL_KANG2018_PARITY").map(PathBuf::from);
    if let Some(folder) = parity.as_ref() {
        let path = serde_json::to_string(folder).unwrap();
        daemon
            .execute(
                &session,
                &format!(
                    "parity = {path}\n{}",
                    include_str!("../fixtures/guided_compare_kang_parity.py")
                ),
            )
            .await;
    } else {
        daemon
            .analysis_step(
                &project,
                &session,
                GuidedStepId::Quality,
                QuickRequest::ScQualityPython {
                    samples: samples.clone(),
                    cutoffs: ScPythonCutoffs {
                        doublets: false,
                        ..Default::default()
                    },
                    output: SC_PYTHON_FILTERED.into(),
                },
            )
            .await;
        let path = serde_json::to_string(&filtered.with_file_name("cells.tsv.gz")).unwrap();
        daemon
            .execute(
                &session,
                &format!(
                    r#"
import anndata as ad
import numpy as np
import pandas as pd
data = ad.read_h5ad('results/sc_filtered.h5ad')
labels = pd.read_csv({path}, sep='\t', dtype=str)
named = labels.set_index(labels['sample'] + '_' + labels['barcode'])['cell_type']
assert named.index.is_unique and data.obs_names.isin(named.index).all()
data.obs['cell_type'] = named.reindex(data.obs_names).fillna('Unknown')
data.obs['cluster'] = (pd.factorize(data.obs['cell_type'], sort=True)[0] + 1).astype(str)
data.X = data.layers['counts'].astype(np.float32).copy()
np.log1p(data.X.data, out=data.X.data)
data.uns['sandhill_normalise'] = {{'dims': 2}}
data.write_h5ad('results/sc_named.h5ad')
"#
                ),
            )
            .await;
    }
    let result = daemon
        .compare(&project, &session, &samples, &["control", "stimulated"])
        .await;
    assert_eq!(result.facts["status"], "compared");
    let cd14 = cell_type(&result, "CD14+ Monocytes");
    assert_eq!(cd14["samples"], json!({"control":8,"stimulated":8}));
    let comparison = &cd14["comparisons"][0];
    assert_eq!(comparison["higher"], "stimulated");
    assert_eq!(comparison["lower"], "control");
    eprintln!("Kang 2018 Python CD14+ Monocytes: {comparison}");
    let file = serde_json::to_string(comparison["file"].as_str().unwrap()).unwrap();
    daemon
        .execute(
            &session,
            &format!(
                r#"
import pandas as pd
de = pd.read_csv({file}, index_col='gene')
for gene in ['ISG15', 'IFI6']:
    assert de.loc[gene, 'log2FoldChange'] > 1 and de.loc[gene, 'padj'] < .05, de.loc[gene]
assert not network_attempts, network_attempts
"#
            ),
        )
        .await;
    if let Some(folder) = parity {
        let checked = folder.join("python-facts.json");
        fs::write(&checked, serde_json::to_vec_pretty(&result.facts).unwrap()).unwrap();
        daemon
            .execute(
                &session,
                include_str!("../fixtures/guided_compare_kang_metrics.py"),
            )
            .await;
        eprintln!(
            "Matched Kang 2018 models: {}",
            fs::read_to_string(folder.join("measurements.json")).unwrap()
        );
    }
    super::phase_five::check_kang(&mut daemon, &project, &session, &samples, &result).await;
}
