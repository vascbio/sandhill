//! The same requests the Guide uses to create and review a FASTQ analysis.
mod common;

use std::fmt::Write as _;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use sandhill_daemon::{Daemon, StateDir};
use sandhill_proto::client::Client;
use sandhill_proto::{
    Call, GuidedAnalysis, GuidedInputRole, GuidedKind, GuidedLanguage, GuidedStepId, ProjectInfo,
    READS_SCRIPT, READS_SHEET, ReadsCleanupPlan, ReadsFound, ReadsIndex, ReadsLayout, ReadsOptions,
    ReadsOrganism, ReadsPlan, ReadsQualitySample, ReadsReferences, ReadsRunState, ReadsSampleStage,
    ReadsSelection, ReadsStage, TrustedFolder,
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
