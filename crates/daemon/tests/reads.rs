//! The same requests the Guide uses to create and review a FASTQ analysis.
use crate::common;

use std::fmt::Write as _;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use sandhill_daemon::{Daemon, StateDir};
use sandhill_proto::client::Client;
use sandhill_proto::{
    Call, GuidedAnalysis, GuidedInputRole, GuidedKind, GuidedLanguage, GuidedStepId, ProjectInfo,
    READS_SCRIPT, READS_SHEET, ReadsCleanupPlan, ReadsExperiments, ReadsFound, ReadsIndex,
    ReadsLayout, ReadsOptions, ReadsOrganism, ReadsPlan, ReadsQualitySample, ReadsReferences,
    ReadsRunState, ReadsSampleStage, ReadsSelection, ReadsStage, TrustedFolder,
};
use serde_json::{Value, json};
use tokio::net::UnixListener;

#[tokio::test]
async fn a_fastq_analysis_is_trusted_linked_and_reviewed_before_it_can_run() {
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let state = StateDir::new(root.join("state"));
    let daemon = Daemon::open(state).await.unwrap();
    let socket = root.join("reads.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let serving = tokio::spawn(async move { daemon.serve(listener).await.unwrap() });
    let client = Client::connect_unix(&socket).await.unwrap();
    let fastq = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/reads/fastq");
    let reads_folder = root.join("human reads");
    fs::create_dir(&reads_folder).unwrap();
    let mut checksums = String::new();
    let digest = "d41d8cd98f00b204e9800998ecf8427e";
    for entry in fs::read_dir(&fastq).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), reads_folder.join(entry.file_name())).unwrap();
        writeln!(
            checksums,
            "{digest}  {}",
            entry.file_name().to_string_lossy()
        )
        .unwrap();
    }
    let listed_files = checksums.lines().count();
    let other = format!("{digest}  other-run.fastq.gz\n");
    checksums.push_str(&other);
    checksums.push_str(&other);
    fs::write(reads_folder.join("MD5.txt"), checksums).unwrap();
    let folder = reads_folder.to_string_lossy().into_owned();
    let found: ReadsFound = client
        .call(Call::FindReads {
            folder,
            single_cell: false,
        })
        .await
        .unwrap();
    assert_eq!(found.samples.len(), 6);
    assert_eq!(found.layout, ReadsLayout::Mixed);
    let mut selection = ReadsSelection {
        organism: ReadsOrganism::Human,
        reference: None,
        samples: found.samples,
        sample_sheet: None,
    };
    let project: String = client
        .call(Call::CreateReads {
            language: None,
            parent: root.to_string_lossy().into_owned(),
            name: "Read count".into(),
            selection: selection.clone(),
        })
        .await
        .unwrap();
    let folder = Path::new(&project);
    let folders: Vec<TrustedFolder> = client.call(Call::ListTrustedFolders).await.unwrap();
    assert!(folders.iter().any(|item| item.path == project));
    let analysis: GuidedAnalysis = client
        .call(Call::GuidedRead {
            project: project.clone(),
        })
        .await
        .unwrap();
    assert_eq!(analysis.kind, GuidedKind::BulkRnaseq);
    // Experiment design first, skipped: started from the reads (Q844).
    assert_eq!(analysis.steps.len(), 9);
    assert_eq!(analysis.steps[0].id, GuidedStepId::Design);
    assert!(analysis.design.as_ref().is_some_and(|d| d.skipped()));
    assert_eq!(analysis.steps[1].id, GuidedStepId::Reads);
    let file = &analysis.inputs[0];
    assert_eq!(file.role, GuidedInputRole::Fastq);
    assert!(file.bytes.is_some_and(|bytes| bytes > 0));
    assert!(file.sha256.is_empty());
    assert!(folder.join(&file.file).is_symlink());
    assert!(
        fs::read_to_string(folder.join(READS_SHEET))
            .unwrap()
            .starts_with("sample,fastq_1,fastq_2,strandedness\n")
    );
    assert!(!folder.join(READS_SCRIPT).exists());

    // Changing devices' reference location is a setting. Reviewing only
    // reports what should be fetched or built.
    let reference_root = root.join("another volume");
    let saved: ReadsReferences = client
        .call(Call::SetReadsReferenceFolder {
            folder: Some(reference_root.to_string_lossy().into_owned()),
        })
        .await
        .unwrap();
    assert_eq!(saved.folder, reference_root.to_string_lossy());
    assert!(saved.entries.is_empty());
    assert!(!reference_root.exists());
    let plan: ReadsPlan = client
        .call(Call::PlanReads {
            project: project.clone(),
            options: ReadsOptions::default(),
        })
        .await
        .unwrap();
    assert_eq!(plan.reference.reference.organism, ReadsOrganism::Human);
    assert!(Path::new(&plan.reference.reference.folder).starts_with(&reference_root));
    let files = if plan.reference.reference.index == ReadsIndex::Full {
        3
    } else {
        2
    };
    assert_eq!(plan.reference.files.len(), files);
    assert_eq!(plan.review.is_some(), plan.problems.is_empty());
    assert!(!reference_root.exists());
    assert!(!folder.join(READS_SCRIPT).exists());

    let options = ReadsOptions {
        cores: Some(4),
        keep_trimmed: true,
        ..Default::default()
    };
    let smaller: ReadsPlan = client
        .call(Call::PlanReadsSmallerIndex {
            project: project.clone(),
            options: Some(options.clone()),
        })
        .await
        .unwrap();
    assert_eq!(smaller.options, options);
    assert_eq!(smaller.reference.reference.index, ReadsIndex::Small);
    assert!(Path::new(&smaller.reference.reference.folder).starts_with(&reference_root));
    assert!(smaller.script.contains("threads=4\n"));
    assert!(smaller.script.contains("keep_trimmed=yes\n"));

    let state: ReadsRunState = client
        .call(Call::ReadsState {
            project: project.clone(),
        })
        .await
        .unwrap();
    assert_eq!(state.stage, ReadsStage::NotStarted);
    assert_eq!(state.samples.len(), 6);
    let [list] = state.quick_check.checksums.as_slice() else {
        panic!(
            "expected one checksum list: {:?}",
            state.quick_check.checksums
        );
    };
    assert_eq!(list.named_files, Some(listed_files + 1));
    assert_eq!(list.selected_files, listed_files);
    assert_eq!(list.matched_files, 0);
    let error = client
        .call::<Value>(Call::StartReads {
            project: project.clone(),
            review: "wrong review".into(),
            allow_scheduler_node: false,
        })
        .await
        .unwrap_err();
    assert!(format!("{error:#}").contains("Review the count"));
    selection.samples[0].included = false;
    let edited: GuidedAnalysis = client
        .call(Call::SaveReads {
            project: project.clone(),
            selection,
        })
        .await
        .unwrap();
    assert_eq!(edited.inputs.len() + 4, analysis.inputs.len());
    assert!(!folder.join(&file.file).exists());
    if let Some(review) = plan.review {
        let error = client
            .call::<Value>(Call::StartReads {
                project,
                review,
                allow_scheduler_node: false,
            })
            .await
            .unwrap_err();
        assert!(format!("{error:#}").contains("Review the count"));
    }
    serving.abort();
    let _ = serving.await;
}

#[tokio::test]
async fn a_project_shortcut_recognises_completed_cell_counts_and_cleans_unfinished_work() {
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let daemon = Daemon::open(StateDir::new(root.join("state")))
        .await
        .unwrap();
    let socket = root.join("reads.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let serving = tokio::spawn(async move { daemon.serve(listener).await.unwrap() });
    let client = Client::connect_unix(&socket).await.unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let found: ReadsFound = client
        .call(Call::FindReads {
            folder: fixtures.join("cells/fastq/Run1").to_str().unwrap().into(),
            single_cell: true,
        })
        .await
        .unwrap();
    let project: String = client
        .call(Call::CreateReads {
            language: Some(GuidedLanguage::Python),
            parent: root.to_str().unwrap().into(),
            name: "Cell counts".into(),
            selection: ReadsSelection {
                organism: ReadsOrganism::Human,
                reference: None,
                samples: found.samples,
                sample_sheet: None,
            },
        })
        .await
        .unwrap();
    let _: ReadsReferences = client
        .call(Call::SetReadsReferenceFolder {
            folder: Some(root.join("reference").to_str().unwrap().into()),
        })
        .await
        .unwrap();
    let plan: ReadsPlan = client
        .call(Call::PlanReads {
            project: project.clone(),
            options: ReadsOptions::default(),
        })
        .await
        .unwrap();

    // Set up the files left by a stopped count. No counting tools are needed.
    let folder = Path::new(&project);
    let approved = json!({
        "plan": plan,
        "samples": [
            { "name": "Lanes", "lanes": [] },
            { "name": "Runs", "lanes": [] }
        ],
        "environment": root.join("tools")
    });
    fs::create_dir_all(folder.join(".sandhill/reads")).unwrap();
    fs::write(
        folder.join(".sandhill/reads/approved.json"),
        approved.to_string(),
    )
    .unwrap();
    let output = folder.join("results/reads");
    let completed = output.join("Lanes");
    let geo = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/geo");
    for name in ["filtered_feature_bc_matrix", "raw_feature_bc_matrix"] {
        let matrix = completed.join(name);
        fs::create_dir_all(&matrix).unwrap();
        for (source, name) in [
            ("GSE999880.mtx", "matrix.mtx"),
            ("GSE999880.features.tsv", "features.tsv"),
            ("GSE999880.barcodes.tsv", "barcodes.tsv"),
        ] {
            fs::copy(geo.join(source), matrix.join(name)).unwrap();
        }
    }
    fs::write(completed.join("complete"), "4").unwrap();
    fs::write(completed.join("hashes.tsv"), "").unwrap();
    let metrics = ReadsQualitySample {
        sample: "Lanes".into(),
        paired: true,
        reads: Some(12),
        ..Default::default()
    };
    fs::write(
        completed.join("metrics.json"),
        serde_json::to_vec(&metrics).unwrap(),
    )
    .unwrap();
    let finished_work = output.join("work/Lanes");
    let unfinished = output.join("work/Runs");
    for work in [&finished_work, &unfinished] {
        fs::create_dir_all(work).unwrap();
        fs::write(work.join("scratch"), b"partial").unwrap();
    }

    let shortcut = root.join("shortcut to cell counts");
    symlink(folder, &shortcut).unwrap();
    let project = shortcut.to_str().unwrap().to_owned();
    let opened: ProjectInfo = client
        .call(Call::OpenProject {
            path: project.clone(),
        })
        .await
        .unwrap();
    assert!(opened.trusted);
    let state: ReadsRunState = client
        .call(Call::ReadsState {
            project: project.clone(),
        })
        .await
        .unwrap();
    assert_eq!(state.completed_samples, 1);
    let finished = state
        .samples
        .iter()
        .find(|sample| sample.name == "Lanes")
        .unwrap();
    assert_eq!(finished.stage, ReadsSampleStage::Done);
    assert_eq!(finished.reads, Some(12));
    assert_eq!(state.temporary_bytes, 7);

    let cleanup: ReadsCleanupPlan = client
        .call(Call::PlanCleanReads {
            project: project.clone(),
        })
        .await
        .unwrap();
    let [item] = cleanup.items.as_slice() else {
        panic!("expected only the unfinished sample: {cleanup:?}");
    };
    assert_eq!(item.sample, "Runs");
    assert_eq!(cleanup.bytes, 7);
    let state: ReadsRunState = client
        .call(Call::CleanReads {
            project: project.clone(),
            review: cleanup.review,
        })
        .await
        .unwrap();
    assert_eq!(state.completed_samples, 1);
    assert_eq!(state.temporary_bytes, 0);
    assert!(!unfinished.exists());
    assert!(completed.join("complete").is_file());
    assert!(finished_work.join("scratch").is_file());
    symlink(&finished_work, &unfinished).unwrap();
    let cleanup: ReadsCleanupPlan = client.call(Call::PlanCleanReads { project }).await.unwrap();
    assert!(cleanup.items.is_empty());
    serving.abort();
    let _ = serving.await;
}

/// A run of several experiments through the Guide's requests
/// (`docs/design/experiment-groups-plan.md`): its steps end at Experiments,
/// the step lists each experiment's samples, nothing is made before the
/// reads are counted, Rename… and Move to… keep two experiments at least,
/// and an experiment's analysis made from a run never counts again.
#[tokio::test]
async fn a_run_of_several_experiments_ends_at_experiments_and_its_analyses_keep_their_counts() {
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let daemon = Daemon::open(StateDir::new(root.join("state")))
        .await
        .unwrap();
    let socket = root.join("reads.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let serving = tokio::spawn(async move { daemon.serve(listener).await.unwrap() });
    let client = Client::connect_unix(&socket).await.unwrap();
    let fastq = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/reads/fastq");
    let found: ReadsFound = client
        .call(Call::FindReads {
            folder: fastq.to_string_lossy().into_owned(),
            single_cell: false,
        })
        .await
        .unwrap();
    let mut samples = found.samples;
    for sample in &mut samples {
        let experiment = if sample.name.starts_with("control") {
            "LNCaP"
        } else {
            "MCF7"
        };
        sample.experiment = Some(experiment.into());
    }
    let selection = ReadsSelection {
        organism: ReadsOrganism::Human,
        reference: None,
        samples,
        sample_sheet: None,
    };
    let run: String = client
        .call(Call::CreateReads {
            language: None,
            parent: root.to_string_lossy().into_owned(),
            name: "Run 2026-12-15".into(),
            selection: selection.clone(),
        })
        .await
        .unwrap();
    let analysis: GuidedAnalysis = client
        .call(Call::GuidedRead {
            project: run.clone(),
        })
        .await
        .unwrap();
    let steps: Vec<GuidedStepId> = analysis.steps.iter().map(|step| step.id).collect();
    assert_eq!(
        steps,
        [
            GuidedStepId::Reads,
            GuidedStepId::CountReads,
            GuidedStepId::ReadQuality,
            GuidedStepId::Experiments
        ]
    );

    let names = |state: &ReadsExperiments| -> Vec<(String, Vec<String>)> {
        state
            .experiments
            .iter()
            .map(|e| (e.name.clone(), e.samples.clone()))
            .collect()
    };
    let state: ReadsExperiments = client
        .call(Call::ReadsExperiments {
            project: run.clone(),
        })
        .await
        .unwrap();
    assert_eq!(
        names(&state),
        [
            (
                "LNCaP".to_string(),
                vec!["control1".into(), "control2".into(), "control3".into()]
            ),
            (
                "MCF7".to_string(),
                vec!["treated1".into(), "treated2".into(), "treated3".into()]
            ),
        ]
    );
    assert!(state.experiments.iter().all(|e| e.analysis.is_none()));
    assert_eq!(state.experiments[0].folder_name, "LNCaP");
    assert!(!state.compared && state.outside.is_empty());
    assert_eq!(state.parent, root.to_string_lossy());
    let counting: ReadsRunState = client
        .call(Call::ReadsState {
            project: run.clone(),
        })
        .await
        .unwrap();
    assert_eq!((counting.experiments, counting.made), (2, 0));
    assert!(counting.counted_in.is_none() && counting.run_folder.is_none());

    // Nothing is made before the reads are counted.
    let error = client
        .call::<ReadsExperiments>(Call::MakeExperimentAnalyses {
            project: run.clone(),
            experiments: vec!["LNCaP".into()],
        })
        .await
        .unwrap_err();
    assert!(
        format!("{error:#}").contains("once the reads are counted"),
        "{error:#}"
    );
    assert!(!root.join("LNCaP").exists());

    // Rename… to another experiment's name is refused, whatever its case.
    let error = client
        .call::<ReadsExperiments>(Call::RenameExperiment {
            project: run.clone(),
            from: "MCF7".into(),
            to: "lncap".into(),
        })
        .await
        .unwrap_err();
    assert!(format!("{error:#}").contains("is an experiment already"));
    let state: ReadsExperiments = client
        .call(Call::RenameExperiment {
            project: run.clone(),
            from: "MCF7".into(),
            to: "MCF-7".into(),
        })
        .await
        .unwrap();
    assert_eq!(state.experiments[1].name, "MCF-7");

    // Move to… takes an experiment's own spelling; Not in an Experiment
    // keeps the sample counted, in no analysis.
    let state: ReadsExperiments = client
        .call(Call::MoveExperimentSample {
            project: run.clone(),
            sample: "treated3".into(),
            to: Some(" lncap ".into()),
        })
        .await
        .unwrap();
    assert_eq!(state.experiments[0].samples.len(), 4);
    let state: ReadsExperiments = client
        .call(Call::MoveExperimentSample {
            project: run.clone(),
            sample: "treated1".into(),
            to: None,
        })
        .await
        .unwrap();
    assert_eq!(state.outside, ["treated1"]);
    let state: ReadsExperiments = client
        .call(Call::MoveExperimentSample {
            project: run.clone(),
            sample: "treated2".into(),
            to: Some("LNCaP".into()),
        })
        .await
        .unwrap();
    assert_eq!(names(&state).len(), 1);
    let error = client
        .call::<ReadsExperiments>(Call::MoveExperimentSample {
            project: run.clone(),
            sample: "treated1".into(),
            to: Some("LNCaP".into()),
        })
        .await
        .unwrap_err();
    assert!(format!("{error:#}").contains("keeps at least two"));

    // An experiment's analysis made from the run keeps its counts: what
    // would count it again is refused, and it says where it was counted.
    let made: String = client
        .call(Call::CreateReads {
            language: None,
            parent: root.to_string_lossy().into_owned(),
            name: "LNCaP".into(),
            selection: ReadsSelection {
                samples: selection
                    .samples
                    .iter()
                    .filter(|s| s.name.starts_with("control"))
                    .cloned()
                    .map(|mut s| {
                        s.experiment = None;
                        s
                    })
                    .collect(),
                ..selection.clone()
            },
        })
        .await
        .unwrap();
    let record = Path::new(&made).join(".sandhill/analysis.json");
    let mut stored: Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
    stored["reads"]["counted_in"] = json!({
        "run": run,
        "run_name": "Run 2026-12-15",
        "experiment": "LNCaP",
        "other_samples": 3,
        "other_experiments": 1,
    });
    fs::write(&record, serde_json::to_vec(&stored).unwrap()).unwrap();
    let error = client
        .call::<ReadsPlan>(Call::PlanReads {
            project: made.clone(),
            options: ReadsOptions::default(),
        })
        .await
        .unwrap_err();
    assert!(
        format!("{error:#}").contains("These samples were counted in Run 2026-12-15"),
        "{error:#}"
    );
    let error = client
        .call::<GuidedAnalysis>(Call::SaveReads {
            project: made.clone(),
            selection: selection.clone(),
        })
        .await
        .unwrap_err();
    assert!(format!("{error:#}").contains("keeps the counts it was made with"));
    let state: ReadsRunState = client
        .call(Call::ReadsState {
            project: made.clone(),
        })
        .await
        .unwrap();
    assert_eq!(state.stage, ReadsStage::Done);
    assert_eq!(state.counted_in.as_deref(), Some("Run 2026-12-15"));
    assert_eq!(state.run_folder.as_deref(), Some(run.as_str()));
    serving.abort();
    let _ = serving.await;
}
