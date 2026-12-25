//! The full pipeline's requests, as the Guide's pages call them. The review
//! itself asks the person's login shell for a container system, so it is
//! checked in the daemon's own tests with a plain shell instead.
use crate::common;

use std::path::Path;

use sandhill_daemon::{Daemon, StateDir};
use sandhill_proto::client::Client;
use sandhill_proto::{
    Call, PipelineDeleteKind, PipelineRunState, PipelineStage, PipelineStorage,
    PipelineWorkFolders, ReadsFound, ReadsOrganism, ReadsRoute, ReadsSelection, ReadsToolsReview,
};
use serde_json::Value;
use tokio::net::UnixListener;

#[tokio::test]
async fn the_full_pipelines_requests_answer_before_a_review() {
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let daemon = Daemon::open(StateDir::new(root.join("state")))
        .await
        .unwrap();
    let socket = root.join("pipeline.sock");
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
    let project: String = client
        .call(Call::CreateReads {
            language: None,
            parent: root.to_string_lossy().into_owned(),
            name: "Full pipeline".into(),
            selection: ReadsSelection {
                organism: ReadsOrganism::Human,
                reference: None,
                samples: found.samples,
                sample_sheet: None,
            },
        })
        .await
        .unwrap();

    let state: PipelineRunState = client
        .call(Call::PipelineState {
            project: project.clone(),
        })
        .await
        .unwrap();
    assert_eq!(state.stage, PipelineStage::NotStarted);
    assert!(state.samples.is_empty() && !state.can_continue);

    let quality: Value = client
        .call(Call::PipelineQuality {
            project: project.clone(),
        })
        .await
        .unwrap();
    assert!(quality.is_null());

    let error = client
        .call::<Value>(Call::ContinuePipeline {
            project: project.clone(),
        })
        .await
        .unwrap_err();
    assert!(
        format!("{error:#}").contains("no stopped full pipeline"),
        "{error:#}"
    );
    // The quick count's small map answers its stations before a count, and
    // only its own.
    let fastp: sandhill_proto::PipelineStationDetail = client
        .call(Call::ReadsStation {
            project: project.clone(),
            station: "fastp".into(),
        })
        .await
        .unwrap();
    assert!(
        fastp
            .rows
            .iter()
            .all(|r| r.state == sandhill_proto::PipelineStationRowState::Waiting),
        "{fastp:?}"
    );
    let error = client
        .call::<Value>(Call::ReadsStation {
            project: project.clone(),
            station: "star".into(),
        })
        .await
        .unwrap_err();
    assert!(
        format!("{error:#}").contains("no station star"),
        "{error:#}"
    );
    // A station's popup has nothing to read before a run is reviewed.
    let error = client
        .call::<Value>(Call::PipelineStation {
            project: project.clone(),
            station: "star".into(),
        })
        .await
        .unwrap_err();
    assert!(
        format!("{error:#}").contains("Review the full pipeline"),
        "{error:#}"
    );
    let error = client
        .call::<Value>(Call::PlanPipelineDelete {
            project: project.clone(),
            kind: PipelineDeleteKind::WorkFolder,
        })
        .await
        .unwrap_err();
    assert!(
        format!("{error:#}").contains("Review the full pipeline"),
        "{error:#}"
    );
    let error = client
        .call::<Value>(Call::StartPipeline {
            project: project.clone(),
            review: "not-reviewed".into(),
            allow_scheduler_node: false,
        })
        .await
        .unwrap_err();
    assert!(
        format!("{error:#}").contains("Review the full pipeline"),
        "{error:#}"
    );

    // Use These Counts needs a finished count of that way.
    for route in [ReadsRoute::Quick, ReadsRoute::Pipeline] {
        let error = client
            .call::<Value>(Call::UseReadsCounts {
                project: project.clone(),
                route,
            })
            .await
            .unwrap_err();
        assert!(
            format!("{error:#}").contains("These counts aren't ready yet."),
            "{error:#}"
        );
    }
    // Nothing to compare until both ways have counted.
    let compared: Option<sandhill_proto::ReadsComparison> = client
        .call(Call::ReadsComparison {
            project: project.clone(),
        })
        .await
        .unwrap();
    assert_eq!(compared, None);
    let error = client
        .call::<Value>(Call::StartReadsCompare {
            project: project.clone(),
        })
        .await
        .unwrap_err();
    assert!(
        format!("{error:#}").contains("Find changed genes runs first"),
        "{error:#}"
    );

    let folders: PipelineWorkFolders = client.call(Call::PipelineWorkFolder).await.unwrap();
    assert_eq!(folders.folder, None);
    let scratch = root.join("scratch disk");
    let folders: PipelineWorkFolders = client
        .call(Call::SetPipelineWorkFolder {
            folder: Some(scratch.to_string_lossy().into_owned()),
        })
        .await
        .unwrap();
    assert_eq!(folders.folder.as_deref(), Some(scratch.to_str().unwrap()));
    assert!(folders.free_bytes.is_some());
    let folders: PipelineWorkFolders = client
        .call(Call::SetPipelineWorkFolder { folder: None })
        .await
        .unwrap();
    assert_eq!(folders.folder, None);

    let tools: ReadsToolsReview = client.call(Call::PlanPipelineTools).await.unwrap();
    assert_eq!(tools.plan.name, "sandhill-nextflow");
    assert_eq!(
        tools.review.is_some(),
        tools.problems.is_empty()
            && tools.plan.state != sandhill_proto::ReadsToolsState::Ready
            && tools.plan.state != sandhill_proto::ReadsToolsState::Unsupported
    );
    if cfg!(target_os = "macos") {
        assert_eq!(
            tools.plan.state,
            sandhill_proto::ReadsToolsState::Unsupported
        );
    }

    let storage: PipelineStorage = client.call(Call::PipelineStorage).await.unwrap();
    assert!(storage.star_indexes.iter().all(|entry| !entry.in_use));

    drop(client);
    serving.abort();
}
