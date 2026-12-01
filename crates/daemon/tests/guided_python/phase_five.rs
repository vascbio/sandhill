use super::{OFFLINE, TestDaemon, common, phase_two::figures, pinned_python};
use sandhill_proto::{
    Call, GuidedLanguage, GuidedStatus, GuidedStepId, QuickInstalling, QuickRequest, QuickResult,
    SC_PYTHON_NAMED, ScEnrichMethod, ScGeneSetDownloadPlan, ScGeneSetState, ScPathwayLibraries,
    ScPathwayLibrary, ScPathwaySpecies, ScPythonCompareSettings, ScPythonPathwaysSettings,
    ScSample, SessionInfo, TerminalInfo,
};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::time::{sleep, timeout};

const GO_FILE: &str = "GO_Biological_Process_2021.txt";
const MOUSE_FILE: &str = "WikiPathways_2019_Mouse.txt";

fn reference_dir() -> Option<PathBuf> {
    let path = std::env::var_os("SANDHILL_PATHWAY_REFERENCE_DIR")
        .map(PathBuf::from)
        .filter(|folder| {
            [GO_FILE, MOUSE_FILE]
                .iter()
                .all(|file| folder.join(file).is_file())
        });
    if path.is_none() {
        eprintln!(
            "skipping Python Pathways with real gene sets: set SANDHILL_PATHWAY_REFERENCE_DIR to the local GO biological process 2021 and WikiPathways 2019 mouse files"
        );
    }
    path
}

fn comparison_request(samples: &[ScSample]) -> QuickRequest {
    QuickRequest::ScComparePython {
        input: SC_PYTHON_NAMED.into(),
        samples: samples.to_vec(),
        conditions: vec!["control".into(), "stimulated".into()],
        settings: ScPythonCompareSettings::default(),
        directory: "results/pseudobulk".into(),
    }
}

impl TestDaemon {
    async fn save_comparison(&self, project: &str, samples: &[ScSample], facts: Value) {
        let mut analysis = self.analysis(project).await;
        let compare = analysis
            .steps
            .iter_mut()
            .find(|step| step.id == GuidedStepId::Compare)
            .unwrap();
        compare.status = GuidedStatus::Done;
        compare.requests = vec![comparison_request(samples)];
        compare.facts = facts;
        let _: Value = self
            .call(Call::GuidedSave {
                project: project.into(),
                analysis: Box::new(analysis),
            })
            .await
            .unwrap();
    }

    async fn pathway_plan(
        &self,
        project: &str,
        library: ScPathwayLibrary,
    ) -> ScGeneSetDownloadPlan {
        self.call(Call::PlanPathwayDownload {
            project: project.into(),
            library,
        })
        .await
        .unwrap()
    }

    async fn pathways(
        &self,
        project: &str,
        session: &SessionInfo,
        organism: ScPathwaySpecies,
        settings: ScPythonPathwaysSettings,
    ) -> QuickResult {
        timeout(
            Duration::from_secs(620),
            self.client.call(Call::QuickRun {
                project: project.into(),
                session: session.id.clone(),
                guided_step: Some(GuidedStepId::Pathways),
                request: QuickRequest::ScPathwaysPython {
                    organism,
                    settings,
                    directory: "results/pathways".into(),
                },
            }),
        )
        .await
        .expect("Pathways did not finish")
        .unwrap()
    }
}

fn pathway_for<'a>(result: &'a QuickResult, name: &str) -> &'a Value {
    result.facts["pathways"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["cell_type"] == name)
        .unwrap()
}

#[tokio::test]
async fn python_pathways_checks_saved_libraries_and_runs_mouse_offline() {
    let (Some(reference), Some(python)) = (reference_dir(), pinned_python()) else {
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
            "Mouse pathways",
            GuidedLanguage::Python,
            &[dir
                .path()
                .join("folder_sample/outs/filtered_feature_bc_matrix")],
        )
        .await
        .unwrap();
    let session = daemon.start(kernel, &project).await;
    daemon.execute(&session, OFFLINE).await;
    let failure = daemon
        .pathways(
            &project,
            &session,
            ScPathwaySpecies::Mouse,
            Default::default(),
        )
        .await;
    assert!(
        failure
            .problem
            .unwrap()
            .message
            .contains("Run Compare conditions")
    );

    let choices: ScPathwayLibraries = daemon
        .call(Call::PathwayLibraries {
            project: project.clone(),
            organism: ScPathwaySpecies::Mouse,
        })
        .await
        .unwrap();
    use ScPathwayLibrary::{GoBp2021, Reactome2022, WikiPathwaysMouse2019};
    assert_eq!(
        choices
            .libraries
            .iter()
            .map(|row| row.info.library)
            .collect::<Vec<_>>(),
        [GoBp2021, Reactome2022, WikiPathwaysMouse2019]
    );
    assert!(
        choices
            .mouse_note
            .as_deref()
            .unwrap()
            .contains("ISG15 becomes Isg15")
    );
    assert!(
        choices
            .libraries
            .iter()
            .all(|row| row.state == ScGeneSetState::Missing)
    );
    let approve = |library| Call::RunPathwayDownload {
        project: project.clone(),
        library,
    };
    assert!(
        daemon
            .call::<QuickInstalling>(approve(WikiPathwaysMouse2019))
            .await
            .unwrap_err()
            .to_string()
            .contains("Review this gene set download")
    );
    let plan = daemon.pathway_plan(&project, WikiPathwaysMouse2019).await;
    assert_eq!(plan.state, ScGeneSetState::Missing);
    assert_eq!(plan.info.bytes, 63_863);
    assert_eq!(
        plan.info
            .sources
            .iter()
            .map(|source| source.name.as_str())
            .collect::<Vec<_>>(),
        ["Stanford Digital Repository", "figshare"]
    );
    assert!(plan.refused.is_none());
    assert!(!Path::new(&plan.file).parent().unwrap().exists());
    assert!(
        daemon
            .call::<QuickInstalling>(approve(GoBp2021))
            .await
            .is_err(),
        "review is per library"
    );

    let reference_literal = serde_json::to_string(&reference).unwrap();
    daemon
        .execute(
            &session,
            &format!(
                "from pathlib import Path\nreference_dir = Path({reference_literal})\n{}",
                include_str!("../fixtures/guided_python_pathways.py"),
            ),
        )
        .await;
    let row = |label: &str| {
        json!({
            "cell_type": label, "folder": label, "compared": true,
            "comparisons": [{"higher":"stimulated", "lower":"control",
                "file":format!("results/pseudobulk/{label}/changed_stimulated_vs_control.csv")}],
        })
    };
    let samples = daemon.samples(&project).await;
    daemon
        .save_comparison(
            &project,
            &samples,
            json!({
                "cutoffs":{"padj":0.05, "lfc":1.0}, "cell_types":[row("Quiet")],
            }),
        )
        .await;
    let quiet = daemon
        .pathways(
            &project,
            &session,
            ScPathwaySpecies::Mouse,
            Default::default(),
        )
        .await;
    assert_eq!(quiet.facts["status"], "no_changed_genes", "{quiet:?}");
    assert!(quiet.figures.is_empty() && quiet.tables.is_empty());
    assert_eq!(quiet.facts["genesets"], json!([]));

    daemon
        .save_comparison(
            &project,
            &samples,
            json!({
                "cutoffs":{"padj":0.05, "lfc":1.0}, "cell_types":[row("Responders"), row("Quiet")],
            }),
        )
        .await;
    let native = ScPythonPathwaysSettings {
        library: WikiPathwaysMouse2019,
        ..Default::default()
    };
    let missing = daemon
        .pathways(&project, &session, ScPathwaySpecies::Mouse, native)
        .await;
    assert!(
        missing
            .problem
            .unwrap()
            .message
            .contains("is missing from this analysis")
    );
    assert!(!Path::new(&plan.file).exists());
    let target = Path::new(&plan.file);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(target, vec![0; plan.info.bytes as usize]).unwrap();
    let invalid = daemon.pathway_plan(&project, WikiPathwaysMouse2019).await;
    assert_eq!(invalid.state, ScGeneSetState::Invalid);
    let damaged = daemon
        .pathways(&project, &session, ScPathwaySpecies::Mouse, native)
        .await;
    assert!(
        damaged
            .problem
            .unwrap()
            .message
            .contains("incomplete or damaged")
    );
    assert!(!Path::new(&project).join("results/pathways").exists());

    // A checked local copy becomes available between review and approval.
    // The real job must find it ready and finish without using the network.
    fs::copy(reference.join(MOUSE_FILE), target).unwrap();
    let job: QuickInstalling = daemon.call(approve(WikiPathwaysMouse2019)).await.unwrap();
    let ended = timeout(Duration::from_secs(25), async {
        loop {
            let jobs: Vec<TerminalInfo> = daemon.call(Call::ListTerminals).await.unwrap();
            if let Some(ended) = jobs
                .into_iter()
                .find(|row| row.id == job.job.id && !row.running)
            {
                break ended;
            }
            sleep(Duration::from_millis(200)).await;
        }
    })
    .await
    .expect("Pathways download job did not finish");
    assert_eq!(
        ended.exit.and_then(|status| status.code),
        Some(0),
        "{}",
        fs::read_to_string(job.log).unwrap()
    );
    assert_eq!(
        daemon
            .pathway_plan(&project, WikiPathwaysMouse2019)
            .await
            .state,
        ScGeneSetState::Ready
    );
    assert!(
        daemon
            .call::<QuickInstalling>(approve(WikiPathwaysMouse2019))
            .await
            .is_err()
    );

    let result = daemon
        .pathways(&project, &session, ScPathwaySpecies::Mouse, native)
        .await;
    assert_eq!(result.facts["status"], "tested", "{result:?}");
    assert_eq!(result.facts["gene_set_origin"], "native_mouse");
    assert_eq!(
        result.facts["mouse_note"].as_str(),
        choices.mouse_note.as_deref()
    );
    assert!(
        result.facts["methods"]
            .as_str()
            .unwrap()
            .contains("made for mouse genes")
    );
    assert!(pathway_for(&result, "Responders")["up"].as_u64().unwrap() > 0);
    assert_eq!(pathway_for(&result, "Responders")["down"], 0);
    assert_eq!(pathway_for(&result, "Quiet")["tables"], json!([]));
    figures(
        &project,
        &result,
        &["Pathway enrichment: Responders: stimulated vs control"],
    );
    let output = &result.tables[0].file;
    let native_rows = fs::read(Path::new(&project).join(output)).unwrap();
    assert!(
        String::from_utf8_lossy(&native_rows)
            .contains("WP1253,Type II interferon signaling (IFNG)")
    );
    let rerun = daemon
        .pathways(&project, &session, ScPathwaySpecies::Mouse, native)
        .await;
    assert_eq!(rerun.facts, result.facts);
    assert_eq!(
        fs::read(Path::new(&project).join(output)).unwrap(),
        native_rows
    );

    let go = daemon.pathway_plan(&project, GoBp2021).await;
    fs::copy(reference.join(GO_FILE), &go.file).unwrap();
    let mapped = daemon
        .pathways(
            &project,
            &session,
            ScPathwaySpecies::Mouse,
            Default::default(),
        )
        .await;
    assert_eq!(
        mapped.facts["gene_set_origin"], "human_spelling",
        "{mapped:?}"
    );
    assert!(
        mapped.facts["methods"]
            .as_str()
            .unwrap()
            .contains("human gene sets used mouse spelling")
    );
    let mapped_file = serde_json::to_string(&mapped.tables[0].file).unwrap();
    daemon.execute(&session, &format!(r#"
from scipy.stats import hypergeom, false_discovery_control
results = pd.read_csv({mapped_file})
go = results.set_index('term_id').loc['GO:0060333']
hits, changed = map(int, go['GeneRatio'].split('/'))
size, tested = map(int, go['BgRatio'].split('/'))
assert tested == len(planted) + len(background)
assert changed == len(planted)
np.testing.assert_allclose(go['pvalue'], hypergeom.sf(hits - 1, tested, size, changed), atol=0)
np.testing.assert_allclose(results['p.adjust'], false_discovery_control(results['pvalue']), rtol=1e-10, atol=0)
assert sum(results['p.adjust'] < .05) == {}
"#, pathway_for(&mapped, "Responders")["up"])).await;

    let ranked = daemon
        .pathways(
            &project,
            &session,
            ScPathwaySpecies::Mouse,
            ScPythonPathwaysSettings {
                method: ScEnrichMethod::Gsea,
                ..native
            },
        )
        .await;
    assert_eq!(ranked.facts["status"], "tested", "{ranked:?}");
    assert_eq!(pathway_for(&ranked, "Quiet")["tables"], json!([]));
    assert_eq!(
        pathway_for(&ranked, "Responders")["tables"][0]["direction"],
        "gsea"
    );
    assert!(pathway_for(&ranked, "Responders")["up"].as_u64().unwrap() > 0);
    figures(
        &project,
        &ranked,
        &["Gene set enrichment: Responders: stimulated vs control"],
    );
    daemon
        .execute(&session, "assert not network_attempts, network_attempts")
        .await;
}

pub(super) async fn check_kang(
    daemon: &mut TestDaemon,
    project: &str,
    session: &SessionInfo,
    samples: &[ScSample],
    compare: &QuickResult,
) {
    let Some(reference) = reference_dir() else {
        return;
    };
    daemon
        .save_comparison(project, samples, compare.facts.clone())
        .await;
    let plan = daemon
        .pathway_plan(project, ScPathwayLibrary::GoBp2021)
        .await;
    assert_eq!(plan.info.bytes, 1_537_117);
    fs::create_dir_all(Path::new(&plan.file).parent().unwrap()).unwrap();
    fs::copy(reference.join(GO_FILE), &plan.file).unwrap();
    for method in [ScEnrichMethod::Ora, ScEnrichMethod::Gsea] {
        let result = daemon
            .pathways(
                project,
                session,
                ScPathwaySpecies::Human,
                ScPythonPathwaysSettings {
                    method,
                    ..Default::default()
                },
            )
            .await;
        assert_eq!(result.facts["status"], "tested", "{result:?}");
        let cd14 = pathway_for(&result, "CD14+ Monocytes");
        assert!(cd14["up"].as_u64().unwrap() > 0, "{cd14:?}");
        let direction = if method == ScEnrichMethod::Ora {
            "up"
        } else {
            "gsea"
        };
        let table = cd14["tables"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["direction"] == direction)
            .unwrap();
        let path = serde_json::to_string(&table["file"]).unwrap();
        let measure = r#"
import pandas as pd
from pathlib import Path
top = pd.read_csv(PATH)
if 'NES' in top:
    top = top[top['NES'] > 0]
top = top[top['p.adjust'] < .05]
columns = [name for name in ['term_id', 'term_name', 'p.adjust', 'NES'] if name in top]
first = top[columns].head(10)
assert first['term_name'].str.contains('virus|viral|interferon', case=False).any(), first
Path('kang-top-pathways.json').write_text(first.to_json(orient='records', double_precision=15))
assert not network_attempts, network_attempts
"#
        .replace("PATH", &path);
        daemon.execute(session, &measure).await;
        let top = fs::read_to_string(Path::new(project).join("kang-top-pathways.json")).unwrap();
        eprintln!("Kang 2018 Python {method:?}, CD14+ monocytes: {cd14}; {top}");
    }
}
