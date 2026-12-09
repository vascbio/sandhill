//! ChIP-seq's requests, as the Guide's pages call them before a review
//! (`docs/design/chip-cut-plan.md`, phase 1): the guesses from the names,
//! the analysis with its controls, and the refusals before a run.
mod common;

use std::path::Path;

use sandhill_daemon::{Daemon, StateDir};
use sandhill_proto::client::Client;
use sandhill_proto::{
    Call, ChipMethod, ChipSuggestion, ChipTarget, GuidedAnalysis, GuidedKind, GuidedStepId,
    PipelineRunState, PipelineStage, ReadsFound, ReadsOrganism, ReadsSelection,
};
use serde_json::Value;
use tokio::net::UnixListener;

#[tokio::test]
async fn a_chipseq_analysis_is_made_with_its_controls_before_any_run() {
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    // One small single-end FASTQ, named as a lab would name its ChIP-seq.
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/reads/fastq/control1_S1_L001_R1_001.fastq.gz");
    let reads = root.join("reads");
    std::fs::create_dir(&reads).unwrap();
    for name in [
        "K562_CTCF_rep1",
        "K562_CTCF_rep2",
        "K562_input_rep1",
        "K562_input_rep2",
        "K562_H3K27me3_rep1",
        "GM12878_CTCF_rep1",
        "GM12878_CTCF_rep2",
        "GM12878_input_rep1",
    ] {
        std::fs::copy(&fixture, reads.join(format!("{name}.fastq.gz"))).unwrap();
    }
    let daemon = Daemon::open(StateDir::new(root.join("state")))
        .await
        .unwrap();
    let socket = root.join("chip.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let serving = tokio::spawn(async move { daemon.serve(listener).await.unwrap() });
    let client = Client::connect_unix(&socket).await.unwrap();

    let found: ReadsFound = client
        .call(Call::FindReads {
            folder: reads.to_string_lossy().into_owned(),
            single_cell: false,
        })
        .await
        .unwrap();
    assert_eq!(found.samples.len(), 8);
    let suggestion: ChipSuggestion = client
        .call(Call::SuggestChipReads {
            samples: found.samples.clone(),
            sample_sheet: None,
            method: ChipMethod::ChipSeq,
            antibody: None,
        })
        .await
        .unwrap();
    assert_eq!(suggestion.choice.antibody, "CTCF");
    assert_eq!(suggestion.choice.target, ChipTarget::Factor);
    assert_eq!(
        suggestion.antibodies,
        vec!["CTCF".to_owned(), "H3K27me3".to_owned()]
    );
    let row = |name: &str| {
        suggestion
            .assignments
            .iter()
            .find(|row| row.sample == name)
            .unwrap()
    };
    assert_eq!(
        row("K562_CTCF_rep2").control.as_deref(),
        Some("K562_input_rep2")
    );
    assert_eq!(row("K562_CTCF_rep2").replicate, 2);
    // GM12878's one input serves both of its samples.
    assert_eq!(
        row("GM12878_CTCF_rep2").control.as_deref(),
        Some("GM12878_input_rep1")
    );
    assert!(row("K562_input_rep1").is_control());
    let unticked: Vec<&str> = suggestion
        .unticked
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(unticked, ["K562_H3K27me3_rep1"]);

    let mut selection = ReadsSelection {
        organism: ReadsOrganism::Human,
        reference: None,
        samples: found.samples,
        sample_sheet: None,
    };
    for sample in &mut selection.samples {
        sample.included = !unticked.contains(&sample.name.as_str());
    }
    let assignments: Vec<_> = suggestion
        .assignments
        .iter()
        .filter(|row| !unticked.contains(&row.sample.as_str()))
        .cloned()
        .collect();

    // CUT&RUN and CUT&Tag show on the method page but come later (Q1006).
    let mut later = suggestion.choice.clone();
    later.method = ChipMethod::CutRun;
    let error = client
        .call::<Value>(Call::CreateAtacReads {
            parent: root.to_string_lossy().into_owned(),
            name: "Later".into(),
            selection: selection.clone(),
            assignments: assignments.clone(),
            needs_confirmation: true,
            chip: Some(later),
        })
        .await
        .unwrap_err();
    assert!(
        format!("{error:#}").contains("CUT&RUN comes in a later version of Sandhill"),
        "{error:#}"
    );

    let project: String = client
        .call(Call::CreateAtacReads {
            parent: root.to_string_lossy().into_owned(),
            name: "ENCODE CTCF".into(),
            selection: selection.clone(),
            assignments: assignments.clone(),
            needs_confirmation: true,
            chip: Some(suggestion.choice.clone()),
        })
        .await
        .unwrap();
    // What the antibody is against sets the steps: a histone mark has no
    // Motifs, and the step comes back with a transcription factor (Q981).
    let has_motifs = |analysis: &GuidedAnalysis| {
        analysis
            .steps
            .iter()
            .any(|step| step.id == GuidedStepId::Motifs)
    };
    let mut mark = suggestion.choice.clone();
    mark.target = ChipTarget::BroadMark;
    let marked: GuidedAnalysis = client
        .call(Call::SaveAtacReads {
            project: project.clone(),
            selection: selection.clone(),
            assignments: assignments.clone(),
            chip: Some(mark),
        })
        .await
        .unwrap();
    assert!(!has_motifs(&marked));
    assert_eq!(
        marked.steps.iter().map(|s| s.id).collect::<Vec<_>>(),
        marked.step_order().to_vec()
    );
    let analysis: GuidedAnalysis = client
        .call(Call::SaveAtacReads {
            project: project.clone(),
            selection,
            assignments,
            chip: Some(suggestion.choice.clone()),
        })
        .await
        .unwrap();
    assert!(has_motifs(&analysis));
    assert_eq!(analysis.kind, GuidedKind::ChipCut);
    assert_eq!(analysis.chip(), Some(&suggestion.choice));
    let groups = analysis
        .reads
        .as_ref()
        .and_then(|reads| reads.atac.as_ref())
        .unwrap();
    assert!(!groups.needs_confirmation);
    assert_eq!(
        groups
            .assignments
            .iter()
            .filter(|row| row.is_control())
            .count(),
        3
    );

    let state: PipelineRunState = client
        .call(Call::PipelineState {
            project: project.clone(),
        })
        .await
        .unwrap();
    assert_eq!(state.stage, PipelineStage::NotStarted);
    let quality: Value = client
        .call(Call::AtacQuality {
            project: project.clone(),
        })
        .await
        .unwrap();
    assert!(quality.is_null());
    let error = client
        .call::<Value>(Call::ContinuePipelineWithFragmentLength {
            project: project.clone(),
            sample: "K562_CTCF_rep1".into(),
        })
        .await
        .unwrap_err();
    assert!(
        format!("{error:#}").contains("There is no stopped ChIP-seq run to continue."),
        "{error:#}"
    );

    drop(client);
    serving.abort();
}
