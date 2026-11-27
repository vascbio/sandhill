//! A filtered GEO study through the Python Guide and its Quarto report.

use super::*;
use sandhill_daemon::kernelspecs::{Search, conda_envs};
use sandhill_proto::{
    EVENT_RUN_FINISHED, GuidedPythonPinState, GuidedPythonReadiness, GuidedStatus, GuidedStepId,
    SC_PYTHON_CLUSTERED, SC_PYTHON_FILTERED, SC_PYTHON_NAMED, SC_PYTHON_NORMALISED, ScClusterName,
    ScPathwaySpecies, ScPythonClustering, ScPythonCutoffs, ScPythonNormalisation, ScSample,
};
use serde_json::Value;
use std::collections::BTreeMap;

const PIN: &str = "sandhill-omicverse";
const WAIT: Duration = Duration::from_secs(180);
const OFFLINE: &str = include_str!("../fixtures/guided_python_offline.py");

async fn study(place: &TestPlace, python: &Path) -> Option<MockGeo> {
    let fixtures = place.root.path().join("matrices");
    fs::create_dir(&fixtures).unwrap();
    let offline = include_str!("../fixtures/loopback_only.py");
    let code = include_str!("../fixtures/guided_python_geo.py");
    let output = timeout(
        WAIT,
        home_command(python, &place.home)
            .args(["-I", "-B", "-S", "-c"])
            .arg(format!(
                "{offline}\nimport site; site.main()\n{code}\nassert not _external_attempts"
            ))
            .arg(&fixtures)
            .kill_on_drop(true)
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    if output.status.code() == Some(77) {
        eprintln!(
            "skipping Python GEO Guide: {PIN}: {}",
            String::from_utf8_lossy(&output.stdout).trim()
        );
        return None;
    }
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let mut studies = study_fixtures();
    let study = studies
        .iter_mut()
        .find(|study| study.accession == SC_ACCESSION)
        .unwrap();
    for file in &mut study.files {
        let name = file.path.rsplit('/').next().unwrap();
        let source = match name {
            "GSM9998801_A_barcodes.tsv" => "1/barcodes.tsv",
            "GSM9998801_A_genes.tsv" => "1/genes.tsv",
            "GSM9998801_A_matrix.mtx" => "1/matrix.mtx",
            "GSM9998802_B_5DGE_barcodes.tsv.gz" => "2/barcodes.tsv.gz",
            "GSM9998802_B_5DGE_features.tsv.gz" => "2/features.tsv.gz",
            "GSM9998802_B_5DGE_matrix.mtx.gz" => "2/matrix.mtx.gz",
            "GSM9998803_B_filtered_feature_bc_matrix.h5" => "3/matrix.h5",
            "GSM9998806_filtered_barcodes.tsv.gz" => "6/barcodes.tsv.gz",
            "GSM9998806_filtered_genes.tsv.gz" => "6/features.tsv.gz",
            "GSM9998806_filtered_matrix.mtx.gz" => "6/matrix.mtx.gz",
            _ => continue,
        };
        file.body = fs::read(fixtures.join(source)).unwrap();
    }
    Some(MockGeo::with_studies(AnnotationTransfer::Complete, studies).await)
}

async fn run_code(client: &mut Client, session: &str, code: &str) {
    client.subscribe(session, None).await.unwrap();
    let run = client.execute(session, code, None).await.unwrap().run;
    timeout(WAIT, async {
        while let Some(event) = client.next_event().await {
            if event.run.as_deref() != Some(&run) {
                continue;
            }
            assert_ne!(event.msg_type, "error", "{}", event.content);
            if event.msg_type == EVENT_RUN_FINISHED {
                assert_eq!(event.content["status"], "ok");
                return;
            }
        }
        panic!("Python kernel stopped during the test");
    })
    .await
    .expect("Python did not answer");
}

/// Like the app, save the completed step and its original request for the report.
async fn step(
    client: &Client,
    project: &str,
    session: &str,
    id: GuidedStepId,
    request: QuickRequest,
) -> QuickResult {
    let result: QuickResult = timeout(
        WAIT,
        client.call(Call::QuickRun {
            project: project.into(),
            session: session.into(),
            guided_step: Some(id),
            request: request.clone(),
        }),
    )
    .await
    .unwrap_or_else(|_| panic!("{} timed out", id.label()))
    .unwrap();
    assert!(
        result.problem.is_none(),
        "{}: {:?}",
        id.label(),
        result.problem
    );
    let mut analysis = record(client, project).await;
    let saved = analysis
        .steps
        .iter_mut()
        .find(|step| step.id == id)
        .unwrap();
    saved.status = GuidedStatus::Done;
    saved.requests = vec![request];
    saved.facts = result.facts.clone();
    saved.sentence = result.sentence.clone();
    saved.methods = result.facts["methods"].as_str().map(str::to_owned);
    saved.outputs = serde_json::from_value(result.facts["outputs"].clone()).unwrap_or_default();
    saved.set_figures(result.figures.clone());
    let _: Value = client
        .call(Call::GuidedSave {
            project: project.into(),
            analysis,
        })
        .await
        .unwrap();
    result
}

#[tokio::test]
async fn geo_tenx_python_runs_through_report_and_keeps_the_edited_report() {
    use GuidedStepId::*;
    let Some(prefix) = conda_envs(&Search::from_env())
        .into_iter()
        .find(|env| env.file_name().is_some_and(|name| name == PIN))
    else {
        eprintln!("skipping Python GEO Guide: no conda environment named {PIN}");
        return;
    };
    let python = prefix.join("bin/python");
    if !python.is_file() {
        eprintln!("skipping Python GEO Guide: {PIN} has no Python");
        return;
    }
    let place = TestPlace::new();
    fs::create_dir(place.home.join(".conda")).unwrap();
    fs::write(
        place.home.join(".conda/environments.txt"),
        format!("{}\n", prefix.display()),
    )
    .unwrap();
    let Some(mock) = study(&place, &python).await else {
        return;
    };
    let (_daemon, mut client) = place.start(Some(&mock), None).await;
    let ready: GuidedPythonReadiness = client
        .call(Call::GuidedPythonReadiness {
            kernel: None,
            project: None,
        })
        .await
        .unwrap();
    let Some(selected) = &ready.selected else {
        eprintln!("skipping Python GEO Guide: no usable kernel in {PIN}");
        return;
    };
    if !selected.missing_packages.is_empty() {
        eprintln!(
            "skipping Python GEO Guide: {PIN} is missing {}",
            selected.missing_packages.join(", ")
        );
        return;
    }
    assert_eq!(ready.pinned.state, GuidedPythonPinState::Ready, "{ready:?}");
    assert!(selected.pinned);

    let found = lookup(&client, SC_ACCESSION).await;
    assert_eq!(found.kind, GeoKind::SingleCell);
    let mut create = place.create_tenx(
        SC_ACCESSION,
        &["GSM9998801", "GSM9998802", "GSM9998803", "GSM9998806"],
        Some(SC_GROUP),
        "Python GEO",
    );
    if let Call::GuidedCreateGeo { language, .. } = &mut create {
        *language = GuidedLanguage::Python;
    }
    let project: String = timeout(WAIT, client.call(create)).await.unwrap().unwrap();
    let root = Path::new(&project);
    let analysis = record(&client, &project).await;
    assert_eq!(analysis.language, GuidedLanguage::Python);
    let card: QuickCard = client
        .call(Call::QuickCard {
            project: project.clone(),
        })
        .await
        .unwrap();
    let factor = &card.factors.as_ref().unwrap().value[0];
    let samples: Vec<_> = analysis
        .inputs
        .into_iter()
        .filter_map(|input| {
            let name = input.sample?;
            let condition = factor
                .assignments
                .iter()
                .find(|(sample, _)| sample == &name)
                .unwrap()
                .1
                .clone();
            Some(ScSample {
                name,
                path: input.file,
                condition: Some(condition),
            })
        })
        .collect();
    assert_eq!(samples.len(), 4);
    assert_eq!(factor.levels, ["Healthy", "Ill"]);
    assert!(samples.iter().any(|sample| sample.path.ends_with(".h5")));

    let startup = place.home.join("report-audit");
    fs::create_dir(&startup).unwrap();
    fs::write(
        startup.join("sitecustomize.py"),
        include_str!("../fixtures/guided_report_startup.py"),
    )
    .unwrap();
    let audit = startup.join("audit.log");
    fs::write(
        root.join(".env"),
        format!(
            "PYTHONPATH={}\nSANDHILL_QUARTO_TEST_AUDIT={}\n",
            startup.display(),
            audit.display(),
        ),
    )
    .unwrap();

    let session: SessionInfo = client
        .call(Call::StartSession {
            kernel: selected.kernel.clone(),
            cwd: Some(project.clone()),
            project: Some(project.clone()),
        })
        .await
        .unwrap();
    let id = &session.id;
    run_code(&mut client, id, OFFLINE).await;
    let read = step(
        &client,
        &project,
        id,
        Samples,
        QuickRequest::ScRead {
            samples: samples.clone(),
        },
    )
    .await;
    assert_eq!(read.facts["samples"].as_array().unwrap().len(), 4);
    let quality = step(
        &client,
        &project,
        id,
        Quality,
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
    assert_eq!(quality.facts["kept"], 400);
    step(
        &client,
        &project,
        id,
        Normalise,
        QuickRequest::ScNormalisePython {
            input: SC_PYTHON_FILTERED.into(),
            output: SC_PYTHON_NORMALISED.into(),
            settings: ScPythonNormalisation {
                variable_genes: 250,
                dims: 10,
                integrate: false,
            },
        },
    )
    .await;
    let clusters = step(
        &client,
        &project,
        id,
        Clusters,
        QuickRequest::ScClusterPython {
            input: SC_PYTHON_NORMALISED.into(),
            output: SC_PYTHON_CLUSTERED.into(),
            settings: ScPythonClustering::Fixed { resolution: 0.5 },
        },
    )
    .await;
    assert!(clusters.facts["cluster_count"].as_u64().unwrap() >= 2);
    step(
        &client,
        &project,
        id,
        Markers,
        QuickRequest::ScMarkersPython {
            input: SC_PYTHON_CLUSTERED.into(),
        },
    )
    .await;
    let names = clusters.facts["clusters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| ScClusterName {
            cluster: row["cluster"].as_str().unwrap().into(),
            name: "Fixture cells".into(),
            markers: vec![],
        })
        .collect();
    step(
        &client,
        &project,
        id,
        Names,
        QuickRequest::ScNamesPython {
            input: SC_PYTHON_CLUSTERED.into(),
            names,
            output: SC_PYTHON_NAMED.into(),
        },
    )
    .await;
    let comparison = step(
        &client,
        &project,
        id,
        Compare,
        QuickRequest::ScComparePython {
            input: SC_PYTHON_NAMED.into(),
            samples,
            conditions: factor.levels.clone(),
            settings: Default::default(),
            directory: "results/pseudobulk".into(),
        },
    )
    .await;
    assert_eq!(comparison.facts["status"], "compared");

    let reference = std::env::var_os("SANDHILL_PATHWAY_REFERENCE_DIR")
        .map(PathBuf::from)
        .map(|dir| dir.join("GO_Biological_Process_2021.txt"))
        .filter(|file| file.is_file());
    let pathway_figure = if let Some(reference) = reference {
        let directory = root.join("results/genesets");
        fs::create_dir_all(&directory).unwrap();
        fs::copy(reference, directory.join("GO_Biological_Process_2021.txt")).unwrap();
        let pathways = step(
            &client,
            &project,
            id,
            Pathways,
            QuickRequest::ScPathwaysPython {
                organism: ScPathwaySpecies::Human,
                settings: Default::default(),
                directory: "results/pathways".into(),
            },
        )
        .await;
        assert_eq!(pathways.facts["status"], "tested");
        assert!(!pathways.figures.is_empty());
        true
    } else {
        eprintln!(
            "skipping Python GEO Pathways: set SANDHILL_PATHWAY_REFERENCE_DIR to the local GO biological process 2021 file"
        );
        false
    };
    run_code(
        &mut client,
        id,
        "assert not network_attempts, network_attempts",
    )
    .await;

    let original = write_report(&client, root).await;
    assert!(original.contains("jupyter: python3"));
    assert!(original.contains("Filtered 10x files were downloaded from NCBI GEO (GSE999880)"));
    assert!(original.contains("OmicVerse 2.4.3") && original.contains("CPU mode"));
    assert!(original.contains("Sandhill's pinned sandhill-omicverse"));
    assert!(original.contains("Sandhill blocked OmicVerse’s location lookup and usage report"));
    assert!(original.contains("### Fixture cells"));
    let edited = format!("{original}\nMy report notes.\n");
    fs::write(root.join("report.qmd"), &edited).unwrap();
    let copied: GuidedReportWritten = client
        .call(Call::GuidedReport {
            project: project.clone(),
            render: false,
        })
        .await
        .unwrap();
    assert_eq!(copied.file, "report-2.qmd");
    assert_eq!(copied.rendered, None);
    assert_eq!(fs::read_to_string(root.join("report.qmd")).unwrap(), edited);

    if sandhill_daemon::preview::find_quarto(&Search::from_env()).is_none() {
        eprintln!("skipping Python GEO HTML render: Quarto is not installed");
        client.shutdown(id).await.unwrap();
        return;
    }
    let before = record(&client, &project).await;
    let saved_results: BTreeMap<_, _> = before
        .steps
        .into_iter()
        .flat_map(|step| step.outputs)
        .filter(|file| file.starts_with("results/"))
        .map(|file| {
            let path = root.join(file);
            let digest = sha256(&fs::read(&path).unwrap());
            (path, digest)
        })
        .collect();
    assert!(!saved_results.is_empty());
    let report: GuidedReportWritten = timeout(
        WAIT,
        client.call(Call::GuidedReport {
            project: project.clone(),
            render: true,
        }),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(report.file, "report-2.qmd");
    assert_eq!(report.rendered.as_deref(), Some("report-2.html"));
    assert_eq!(fs::read_to_string(root.join("report.qmd")).unwrap(), edited);
    for (path, digest) in saved_results {
        assert_eq!(
            sha256(&fs::read(&path).unwrap()),
            digest,
            "report changed {}",
            path.display()
        );
    }
    let html = fs::read_to_string(root.join("report-2.html")).unwrap();
    for text in [
        "data:image/png;base64",
        "Quality check",
        "Marker genes",
        "Fixture cells",
        "PyDESeq2",
        "sc_cluster_names.csv",
    ] {
        assert!(html.contains(text), "rendered report missing {text}");
    }
    if pathway_figure {
        assert!(html.contains("Pathway enrichment"));
        assert!(html.contains("GO biological process 2021"));
    }
    let audit = fs::read_to_string(audit).unwrap();
    assert!(audit.contains("Quarto protected"), "{audit}");
    assert_eq!(
        audit
            .lines()
            .filter(|line| *line == "kernel protected")
            .count(),
        2,
        "{audit}"
    );
    assert!(!audit.contains("network attempt"), "{audit}");
    assert!(!audit.contains("privacy block missing"), "{audit}");
    assert!(!audit.contains("unprotected OmicVerse import"), "{audit}");
    let state = record(&client, &project).await;
    let report_step = state.steps.iter().find(|step| step.id == Report).unwrap();
    assert_eq!(report_step.outputs, ["report-2.qmd", "report-2.html"]);
    assert!(
        report_step
            .methods
            .as_ref()
            .unwrap()
            .contains("OmicVerse 2.4.3")
    );
    let _: Value = client
        .call(Call::StopResources { force: true })
        .await
        .unwrap();
}
