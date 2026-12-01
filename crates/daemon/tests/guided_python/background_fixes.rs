use super::{
    OFFLINE, PIN, TestDaemon, common, fixtures, pinned_python, quality_project, write_fixtures,
};
use sandhill_proto::{
    Call, GuidedKind, GuidedLanguage, GuidedPythonPinState, GuidedReportWritten, GuidedStatus,
    GuidedStepId, QuickRequest, QuickResult, ScPythonCutoffs,
};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

#[tokio::test]
async fn count_wording_uses_no_and_singular_forms() {
    let Some(python) = pinned_python() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::open(dir.path(), None).await;
    write_fixtures(
        &python,
        &daemon,
        dir.path(),
        concat!(
            include_str!("../../assets/quick/python_words.py"),
            "\n",
            r#"
assert sample_shortfall(0, 'control', 10) == 'No control sample has 10 or more of them.'
assert sample_shortfall(1, 'stimulated', 10) == 'Only 1 stimulated sample has 10 or more of them.'
assert sample_shortfall(2, 'treated', 20) == 'Only 2 treated samples have 20 or more of them.'
assert sample_shortfall(0, 'control') == 'There are no control samples.'
assert sample_shortfall(1, 'stimulated') == 'There is only 1 stimulated sample.'
assert sccoda_cell_types_shortfall(0).startswith('No cell types are present')
assert sccoda_cell_types_shortfall(1).startswith('Only 1 cell type is present')
assert [counted(n, 'term', 'terms') for n in range(3)] == ['no terms', '1 term', '2 terms']
assert kept_cells(0, 10, 'control') == 'Kept no cells in control'
assert kept_cells(1, 1, 'control') == 'Kept 1 of 1 cell in control'
assert kept_cells(2, 3, 'control') == 'Kept 2 of 3 cells in control'
"#,
        ),
    )
    .await;
}

#[tokio::test]
async fn python_report_has_one_paragraph_per_step_and_one_runtime_description() {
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
    let read = daemon.read(&project, &session).await;
    let quality = daemon
        .quality(
            &project,
            &session,
            ScPythonCutoffs {
                doublets: false,
                ..Default::default()
            },
        )
        .await;
    assert!(
        read.problem.is_none() && quality.problem.is_none(),
        "{:?} / {:?}",
        read.problem,
        quality.problem
    );
    let mut analysis = daemon.analysis(&project).await;
    analysis.steps[0].status = GuidedStatus::Done;
    analysis.steps[0].methods = Some("Conditions came from the sample sheet.".into());
    analysis.steps[0].facts = read.facts;
    analysis.steps[1].status = GuidedStatus::Done;
    analysis.steps[1].methods = quality.facts["methods"].as_str().map(str::to_owned);
    analysis.steps[1].facts = quality.facts;
    let _: Value = daemon
        .call(Call::GuidedSave {
            project: project.clone(),
            analysis: Box::new(analysis),
        })
        .await
        .unwrap();
    let written: GuidedReportWritten = daemon
        .call(Call::GuidedReport {
            project: project.clone(),
            render: false,
        })
        .await
        .unwrap();
    let report = fs::read_to_string(Path::new(&project).join(written.file)).unwrap();
    let methods = report
        .split_once("## Methods\n\n")
        .unwrap()
        .1
        .split("## References")
        .next()
        .unwrap()
        .trim();
    let paragraphs: Vec<_> = methods.split("\n\n").collect();
    assert_eq!(paragraphs.len(), 3, "{methods}");
    assert_eq!(methods.matches("CPU mode, with OmicVerse").count(), 1);
    assert!(paragraphs[0].contains("Sandhill blocked OmicVerse’s location lookup"));
    assert!(paragraphs[1].contains("Conditions came from the sample sheet. Scanpy read"));
    assert!(paragraphs[2].starts_with(
        "Scanpy read the filtered 10x matrices for quality filtering. Quality thresholds"
    ));
    assert_eq!(methods.matches("Quality thresholds").count(), 1);
    daemon
        .execute(&session, "assert not network_attempts, network_attempts")
        .await;
}

#[tokio::test]
async fn a_python_guide_reads_csv_and_excel_sample_factors_through_quick_tools() {
    let Some(python) = pinned_python() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let mut daemon = TestDaemon::open(dir.path(), Some(&python)).await;
    let Some(kernel) = daemon.pinned_kernel().await else {
        return;
    };
    fixtures(&python, &daemon, dir.path()).await;
    write_fixtures(
        &python,
        &daemon,
        dir.path(),
        include_str!("../fixtures/guided_python_sheet.py"),
    )
    .await;
    let sheet = dir.path().join("provided.csv");
    fs::write(
        &sheet,
        "sample,condition,batch\nh5_sample,stimulated,2\nfolder_sample,control,1\n001,,NA\n",
    )
    .unwrap();
    let project: String = daemon
        .call(Call::GuidedCreate {
            kind: GuidedKind::SingleCell,
            language: GuidedLanguage::Python,
            parent: dir.path().to_string_lossy().into_owned(),
            name: "Samples from a sheet".into(),
            inputs: [
                "folder_sample/outs/filtered_feature_bc_matrix",
                "h5_sample/outs/filtered_feature_bc_matrix.h5",
            ]
            .map(|file| dir.path().join(file).to_string_lossy().into_owned())
            .to_vec(),
            sheet: Some(sheet.to_string_lossy().into_owned()),
        })
        .await
        .unwrap();
    let session = daemon.start(kernel, &project).await;
    daemon.execute(&session, OFFLINE).await;
    let run = |request| {
        daemon.call::<QuickResult>(Call::QuickRun {
            session: session.id.clone(),
            project: project.clone(),
            request,
            guided_step: None,
        })
    };
    let loaded = run(QuickRequest::Load {
        file: "data/provided.csv".into(),
        sheet: None,
        name: "provided".into(),
    })
    .await
    .unwrap()
    .table
    .unwrap();
    assert_eq!(
        loaded.columns[0].examples,
        ["h5_sample", "folder_sample", "001"]
    );
    let factors = run(QuickRequest::Factors {
        table: loaded.name,
        key: "sample".into(),
    })
    .await
    .unwrap()
    .factors;
    assert_eq!(factors[0].name, "condition");
    assert_eq!(factors[0].levels, ["stimulated", "control"]);
    assert_eq!(
        factors[0].assignments,
        [
            ("h5_sample".into(), "stimulated".into()),
            ("folder_sample".into(), "control".into())
        ]
    );
    assert_eq!(factors[1].levels, ["2", "1"]);
    let added: Vec<String> = daemon
        .call(Call::QuickAddTables {
            project: project.clone(),
            tables: vec![
                dir.path()
                    .join("conditions.xlsx")
                    .to_string_lossy()
                    .into_owned(),
            ],
        })
        .await
        .unwrap();
    let file = added[0].clone();
    let listed = run(QuickRequest::Sheets { file: file.clone() })
        .await
        .unwrap();
    assert_eq!(listed.sheets, ["Readme", "Conditions"]);
    let loaded = run(QuickRequest::Load {
        file: file.clone(),
        sheet: Some("Conditions".into()),
        name: "picked".into(),
    })
    .await
    .unwrap()
    .table
    .unwrap();
    assert_eq!(loaded.file, file);
    assert_eq!(loaded.sheet.as_deref(), Some("Conditions"));
    let picked = run(QuickRequest::Pairs {
        table: loaded.name,
        key: "sample".into(),
        value: "condition".into(),
    })
    .await
    .unwrap();
    assert_eq!(
        picked.pairs,
        [
            ("folder_sample".into(), "control".into()),
            ("h5_sample".into(), "stimulated".into())
        ]
    );
    let mut samples = daemon.samples(&project).await;
    for sample in &mut samples {
        sample.condition = factors[0]
            .assignments
            .iter()
            .find(|(name, _)| name == &sample.name)
            .map(|(_, v)| v.clone());
    }
    assert!(samples.iter().all(|s| s.condition.is_some()));
    let result = daemon
        .call::<QuickResult>(Call::QuickRun {
            session: session.id.clone(),
            project: project.clone(),
            guided_step: Some(GuidedStepId::Samples),
            request: QuickRequest::ScRead { samples },
        })
        .await
        .unwrap();
    assert!(result.problem.is_none(), "{:?}", result.problem);
    assert_eq!(result.facts["samples"].as_array().unwrap().len(), 2);
    daemon
        .execute(&session, "assert not network_attempts, network_attempts")
        .await;
}

#[tokio::test]
async fn the_recorded_pin_wins_over_an_earlier_conda_environment_with_the_same_name() {
    let Some(python) = pinned_python() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let mut daemon = TestDaemon::open(dir.path(), Some(&python)).await;
    let recorded = python.parent().unwrap().parent().unwrap();
    let earlier = dir.path().join("other/envs").join(PIN);
    fs::create_dir_all(earlier.join("conda-meta")).unwrap();
    fs::create_dir_all(earlier.join("share/jupyter/kernels/python3")).unwrap();
    fs::write(earlier.join("share/jupyter/kernels/python3/kernel.json"), json!({
        "argv": ["/usr/bin/false", "-f", "{connection_file}"], "language": "python", "display_name": "Other Python"
    }).to_string()).unwrap();
    let list = daemon.home.join(".conda/environments.txt");
    fs::write(
        &list,
        format!("{}\n{}\n", earlier.display(), recorded.display()),
    )
    .unwrap();
    fs::write(dir.path().join("state/installed-by-sandhill.tsv"), format!(
        "python-env\t{PIN}\t3.12\t{}\t2026-11-27\tconda\tMade for the guided single-cell analysis in Python with conda-forge and PyPI\n", recorded.display()
    )).unwrap();
    let answer = daemon.ready(None).await;
    assert!(answer.pinned.can_repair);
    assert_eq!(answer.pinned.folder.as_deref(), recorded.to_str());
    assert_eq!(answer.pinned.state, GuidedPythonPinState::Ready);
    let kernel = answer.pinned.kernel.expect("the recorded pin's kernel");
    assert_ne!(answer.selected.unwrap().environment.as_deref(), Some(PIN));
    fixtures(&python, &daemon, dir.path()).await;
    let project = daemon
        .create(
            dir.path(),
            "Which Python ran",
            GuidedLanguage::Python,
            &[dir
                .path()
                .join("folder_sample/outs/filtered_feature_bc_matrix")],
        )
        .await
        .unwrap();
    let session = daemon.start(kernel, &project).await;
    daemon.execute(&session, OFFLINE).await;
    let result = daemon.read(&project, &session).await;
    assert!(result.problem.is_none(), "{:?}", result.problem);
    let message = format!(
        "More than one environment is named {PIN}. This run used the one Sandhill made at {}.",
        recorded.display()
    );
    assert!(
        result.facts["checks"]
            .as_array()
            .unwrap()
            .contains(&json!({"outcome":"pass","text":message}))
    );
    assert!(
        result.facts["python"]["methods"]
            .as_str()
            .unwrap()
            .contains(&message)
    );
    daemon
        .execute(&session, "assert not network_attempts, network_attempts")
        .await;
    fs::write(
        list,
        format!("{}\n{}\n", recorded.display(), earlier.display()),
    )
    .unwrap();
    assert_eq!(
        daemon.ready(None).await.pinned.folder.as_deref(),
        recorded.to_str()
    );
}
