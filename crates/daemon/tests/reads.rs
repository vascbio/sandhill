//! The same requests the Guide uses to create and review a FASTQ analysis.
mod common;

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use sandhill_daemon::{Daemon, StateDir};
use sandhill_proto::client::Client;
use sandhill_proto::{
    Call, GuidedAnalysis, GuidedInputRole, GuidedKind, GuidedStepId, READS_SCRIPT, READS_SHEET,
    ReadsFound, ReadsIndex, ReadsLayout, ReadsOptions, ReadsOrganism, ReadsPlan, ReadsReferences,
    ReadsRunState, ReadsSelection, ReadsStage, TrustedFolder,
};
use serde_json::Value;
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
    assert_eq!(analysis.steps.len(), 8);
    assert_eq!(analysis.steps[0].id, GuidedStepId::Reads);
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
