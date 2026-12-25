//! Experiment design through the daemon's own requests
//! (`docs/design/done/experiment-design-plan.md`): a plan made before
//! sequencing, its answers and suggestions, Make the Sheet's files, a count
//! table analysis's skipped step filled in later, the report's paragraph,
//! the reads that come compared with the plan, an analysis continued on
//! another device, and a Bulk ATAC-seq plan. Human studies only. No kernel runs: the step needs no R,
//! Python or server. The PDF is checked when Quarto 1.4 or later is there,
//! else the plain text and the line saying why.

use crate::common;

use std::fs;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use sandhill_proto::client::Client;
use sandhill_proto::{
    Call, DesignAdvice, DesignAmount, DesignAnswers, DesignCollected, DesignFind, DesignGroup,
    DesignKept, DesignOrganism, DesignQuality, DesignRna, DesignSamples, DesignSheet, DesignStart,
    DesignTubes, GuidedAnalysis, GuidedKind, GuidedReportWritten, GuidedStatus, GuidedStepId,
};
use tokio::process::Child;

async fn daemon(root: &Path) -> (Client, Child) {
    let home = root.join("home");
    fs::create_dir(&home).unwrap();
    let state = root.join("state");
    let mut command =
        common::subprocess::isolated_daemon(env!("CARGO_BIN_EXE_sandhilld"), &state, &home);
    // The test's own Quarto, if any, found as the daemon would find it.
    if let Some(quarto) =
        sandhill_daemon::preview::find_quarto(&sandhill_daemon::kernelspecs::Search::from_env())
    {
        command.env("QUARTO_PATH", quarto);
    }
    command
        .stdin(Stdio::null())
        .stderr(fs::File::create(root.join("daemon.log")).unwrap())
        .kill_on_drop(true);
    let child = command.spawn().unwrap();
    let client = common::subprocess::connect_when_ready(
        &state.join("sandhilld.sock"),
        Duration::from_millis(25),
    )
    .await
    .unwrap();
    (client, child)
}

/// Frozen tumour and normal tissue from 6 people, paired.
fn tumour_and_normal() -> DesignAnswers {
    DesignAnswers {
        samples: Some(DesignSamples::Tissue),
        kept: Some(DesignKept::Frozen),
        organism: Some(DesignOrganism::Human),
        find: Some(DesignFind::Changed),
        rna: Some(DesignRna::Mrna),
        amount: Some(DesignAmount::Over100),
        quality: Some(DesignQuality::RinOver7),
        groups: vec![DesignGroup::new("Normal", 6), DesignGroup::new("Tumour", 6)],
        paired: true,
        collected: Some(DesignCollected::InBatches),
        ..DesignAnswers::default()
    }
}

async fn read(client: &Client, project: &str) -> GuidedAnalysis {
    client
        .call(Call::GuidedRead {
            project: project.to_owned(),
        })
        .await
        .unwrap()
}

fn status(analysis: &GuidedAnalysis, id: GuidedStepId) -> GuidedStatus {
    analysis
        .steps
        .iter()
        .find(|step| step.id == id)
        .unwrap()
        .status
}

#[tokio::test]
async fn a_planned_human_study_gets_its_suggestions_and_its_sheet() {
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (client, _child) = daemon(&root).await;
    let parent = root.join("Documents");
    fs::create_dir(&parent).unwrap();

    let folder: String = client
        .call(Call::GuidedCreatePlan {
            kind: GuidedKind::BulkRnaseq,
            parent: parent.to_string_lossy().into_owned(),
            name: "Tumour and normal".into(),
        })
        .await
        .unwrap();
    let project = Path::new(&folder);
    assert!(project.join("design").is_dir());
    assert!(project.join("data").is_dir());
    let analysis = read(&client, &folder).await;
    assert!(analysis.inputs.is_empty());
    assert!(analysis.waits_for_reads());
    let ids: Vec<GuidedStepId> = analysis.steps.iter().map(|step| step.id).collect();
    assert_eq!(
        ids,
        [
            GuidedStepId::Design,
            GuidedStepId::Reads,
            GuidedStepId::CountReads,
            GuidedStepId::ReadQuality,
            GuidedStepId::Samples,
            GuidedStepId::Quality,
            GuidedStepId::Changed,
            GuidedStepId::Pathways,
            GuidedStepId::Report,
        ]
    );
    assert!(
        analysis
            .steps
            .iter()
            .all(|s| s.status == GuidedStatus::NotRun)
    );
    let design = analysis.design.as_ref().unwrap();
    assert_eq!(design.start, DesignStart::Planned);
    assert_eq!(design.answers.as_ref().unwrap().total_samples(), 6);

    // Bulk RNA-seq, Bulk ATAC-seq, Western blot and RT-qPCR can be
    // planned (phase 5 of western-qpcr-plan.md); not single-cell.
    let refused = client
        .call::<String>(Call::GuidedCreatePlan {
            kind: GuidedKind::SingleCell,
            parent: parent.to_string_lossy().into_owned(),
            name: "Cells".into(),
        })
        .await
        .unwrap_err();
    assert!(
        format!("{refused:#}").contains(
            "Only Bulk RNA-seq, Bulk ATAC-seq, ChIP-seq, CUT&RUN, CUT&Tag, Western blot and RT-qPCR"
        ),
        "{refused:#}"
    );

    // The suggestions follow the answers without saving anything.
    let advice: DesignAdvice = client
        .call(Call::GuidedDesignAdvice {
            answers: tumour_and_normal(),
        })
        .await
        .unwrap();
    assert!(advice.complete);
    assert!(
        advice.summary.starts_with("Poly(A), stranded"),
        "{}",
        advice.summary
    );
    assert_eq!(advice.work_it_out[1].people, 11);

    // A sheet needs every answer.
    let saved: DesignAdvice = client
        .call(Call::GuidedDesignSave {
            project: folder.clone(),
            answers: DesignAnswers {
                organism: None,
                ..tumour_and_normal()
            },
        })
        .await
        .unwrap();
    assert!(!saved.complete && saved.suggestions.is_empty());
    let early = client
        .call::<DesignSheet>(Call::GuidedDesignSheet {
            project: folder.clone(),
        })
        .await
        .unwrap_err();
    assert!(
        format!("{early:#}").contains("Answer every question"),
        "{early:#}"
    );

    let saved: DesignAdvice = client
        .call(Call::GuidedDesignSave {
            project: folder.clone(),
            answers: tumour_and_normal(),
        })
        .await
        .unwrap();
    assert_eq!(saved, advice);
    let analysis = read(&client, &folder).await;
    let design = analysis.design.as_ref().unwrap();
    assert_eq!(design.suggestions, advice.suggestions);
    assert_eq!(design.rules_checked, "2026-12-06");
    assert_eq!(
        status(&analysis, GuidedStepId::Design),
        GuidedStatus::NotRun
    );

    let sheet: DesignSheet = client
        .call(Call::GuidedDesignSheet {
            project: folder.clone(),
        })
        .await
        .unwrap();
    assert_eq!(
        sheet.files,
        [
            "design/sequencing-request.txt",
            "design/samples.csv",
            "design/design.md"
        ]
    );
    let text = fs::read_to_string(project.join("design/sequencing-request.txt")).unwrap();
    assert!(
        text.starts_with("Sequencing request\nTumour and normal · "),
        "{text}"
    );
    assert!(text.contains("Organism: Human (Homo sapiens)"));
    let samples = fs::read_to_string(project.join("design/samples.csv")).unwrap();
    assert_eq!(samples.lines().next(), Some("sample,group,person,batch"));
    assert_eq!(samples.lines().count(), 13);
    assert!(
        fs::read_to_string(project.join("design/design.md"))
            .unwrap()
            .contains("## What Sandhill suggests")
    );
    // The PDF's source is gone once it was used.
    assert!(!project.join("design/sequencing-request.qmd").exists());
    match &sheet.pdf {
        Some(pdf) => {
            assert_eq!(pdf, "design/sequencing-request.pdf");
            let bytes = fs::read(project.join(pdf)).unwrap();
            assert!(bytes.starts_with(b"%PDF"), "not a PDF");
            assert!(sheet.note.is_none());
        }
        None => {
            let note = sheet.note.as_deref().unwrap();
            assert!(note.starts_with("No PDF") || note.starts_with("The PDF wasn't made"));
            eprintln!("no PDF here: {note}");
        }
    }
    let analysis = read(&client, &folder).await;
    let step = analysis
        .steps
        .iter()
        .find(|step| step.id == GuidedStepId::Design)
        .unwrap();
    assert_eq!(step.status, GuidedStatus::Done);
    assert_eq!(step.sentence.as_deref(), Some(advice.summary.as_str()));
    assert_eq!(
        step.facts["rail"],
        "Poly(A) · SE 50–75 · 20–30M · 6 per group"
    );
    assert!(step.methods.as_deref().unwrap().starts_with(
        "The experiment was planned in Sandhill before sequencing, with suggestions checked against published sources on 6 December 2026: frozen tissue"
    ));
    // The later steps still wait for the reads.
    assert_eq!(status(&analysis, GuidedStepId::Reads), GuidedStatus::NotRun);

    // Batches set: a changed answer, and the sheet made again fills in
    // the batch column, each person's samples in one batch (question 860).
    let _: DesignAdvice = client
        .call(Call::GuidedDesignSave {
            project: folder.clone(),
            answers: DesignAnswers {
                batches: Some(2),
                ..tumour_and_normal()
            },
        })
        .await
        .unwrap();
    assert_eq!(
        status(&read(&client, &folder).await, GuidedStepId::Design),
        GuidedStatus::NotRun
    );
    let _: DesignSheet = client
        .call(Call::GuidedDesignSheet {
            project: folder.clone(),
        })
        .await
        .unwrap();
    let samples = fs::read_to_string(project.join("design/samples.csv")).unwrap();
    let rows: Vec<&str> = samples.lines().collect();
    assert_eq!(rows[1..3], ["P1_N,Normal,P1,1", "P2_N,Normal,P2,2"]);
    assert_eq!(rows[7], "P1_T,Tumour,P1,1");
    let text = fs::read_to_string(project.join("design/sequencing-request.txt")).unwrap();
    assert!(text.contains("collected in 2 batches"), "{text}");
    assert_eq!(
        status(&read(&client, &folder).await, GuidedStepId::Design),
        GuidedStatus::Done
    );

    // A changed answer leaves the sheet to be made again, nothing else.
    let _: DesignAdvice = client
        .call(Call::GuidedDesignSave {
            project: folder.clone(),
            answers: DesignAnswers {
                samples: Some(DesignSamples::WholeBlood),
                collected_in: Some(DesignTubes::NotYet),
                ..tumour_and_normal()
            },
        })
        .await
        .unwrap();
    let analysis = read(&client, &folder).await;
    assert_eq!(
        status(&analysis, GuidedStepId::Design),
        GuidedStatus::NotRun
    );
    assert!(analysis.design.as_ref().unwrap().sheet.is_some());
}

#[tokio::test]
async fn a_count_table_analysis_skips_the_step_and_can_fill_it_in_for_the_report() {
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (client, _child) = daemon(&root).await;
    let downloads = root.join("Downloads");
    fs::create_dir(&downloads).unwrap();
    // Human genes, two groups of three.
    fs::write(
        downloads.join("counts.csv"),
        "gene,N1,N2,N3,T1,T2,T3\nGAPDH,900,880,910,940,925,890\nTP53,120,130,110,45,50,40\nMKI67,20,25,22,160,150,170\n",
    )
    .unwrap();
    let folder: String = client
        .call(Call::GuidedCreate {
            language: Default::default(),
            kind: GuidedKind::BulkRnaseq,
            parent: downloads.to_string_lossy().into_owned(),
            name: "Tumour and normal counts".into(),
            inputs: vec![downloads.join("counts.csv").to_string_lossy().into_owned()],
            sheet: None,
        })
        .await
        .unwrap();
    let analysis = read(&client, &folder).await;
    assert_eq!(analysis.steps[0].id, GuidedStepId::Design);
    assert_eq!(analysis.steps[1].id, GuidedStepId::Samples);
    let design = analysis.design.as_ref().unwrap();
    assert_eq!(design.start, DesignStart::FromData);
    assert!(design.skipped());
    assert!(!analysis.waits_for_reads());

    // The Guide's own save can't change the step.
    let mut sent = analysis.clone();
    sent.steps[0].status = GuidedStatus::Done;
    sent.design = None;
    client
        .call::<serde_json::Value>(Call::GuidedSave {
            project: folder.clone(),
            analysis: Box::new(sent),
        })
        .await
        .unwrap();
    assert_eq!(read(&client, &folder).await, analysis);

    // Fill In, then the answers and the sheet: the report's methods start
    // with the plan's paragraph.
    let _: DesignAdvice = client
        .call(Call::GuidedDesignSave {
            project: folder.clone(),
            answers: tumour_and_normal(),
        })
        .await
        .unwrap();
    let _: DesignSheet = client
        .call(Call::GuidedDesignSheet {
            project: folder.clone(),
        })
        .await
        .unwrap();
    let written: GuidedReportWritten = client
        .call(Call::GuidedReport {
            project: folder.clone(),
            render: false,
        })
        .await
        .unwrap();
    let project = Path::new(&folder);
    let report = fs::read_to_string(project.join(&written.file)).unwrap();
    assert!(report.contains("## Experiment design"), "{report}");
    let methods = fs::read_to_string(project.join("methods.txt")).unwrap();
    // Filled in after sequencing: it doesn't claim a plan made before.
    assert!(
        methods.starts_with(
            "Methods\n\nThe experiment's design was recorded in Sandhill after sequencing"
        ),
        "{methods}"
    );
    let slides = fs::read_to_string(project.join("report-slides.qmd")).unwrap();
    assert!(slides.contains("Methods: Experiment design"), "{slides}");
}

/// A plan's reads come: the human test reads the quick count's tests use,
/// with the plan's samples.csv as the sample sheet; then another plan
/// takes a count table instead.
#[tokio::test]
async fn the_reads_come_for_a_human_plan_and_are_compared_with_it() {
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (client, _child) = daemon(&root).await;
    let parent = root.join("Documents");
    fs::create_dir(&parent).unwrap();
    let plan = |name: &str| Call::GuidedCreatePlan {
        kind: GuidedKind::BulkRnaseq,
        parent: parent.to_string_lossy().into_owned(),
        name: name.into(),
    };
    let folder: String = client.call(plan("Control and treated")).await.unwrap();
    let answers = DesignAnswers {
        groups: vec![
            DesignGroup::new("Control", 3),
            DesignGroup::new("Treated", 3),
        ],
        paired: false,
        collected: Some(DesignCollected::AtOnce),
        ..tumour_and_normal()
    };
    let _: DesignAdvice = client
        .call(Call::GuidedDesignSave {
            project: folder.clone(),
            answers,
        })
        .await
        .unwrap();
    let _: DesignSheet = client
        .call(Call::GuidedDesignSheet {
            project: folder.clone(),
        })
        .await
        .unwrap();
    let project = Path::new(&folder);
    let sheet = project.join("design/samples.csv");
    // The plan's samples list reads as a sample sheet of groups.
    let read: sandhill_proto::ReadsSheet = client
        .call(Call::ReadReadsSheet {
            path: sheet.to_string_lossy().into_owned(),
            single_cell: false,
        })
        .await
        .unwrap();
    let sandhill_proto::ReadsSheet::Conditions {
        samples, columns, ..
    } = read
    else {
        panic!("a sheet of groups");
    };
    assert_eq!(samples[0], "Control_1");
    assert_eq!(columns, ["group"]);

    let fastq = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/reads/fastq");
    let reads_folder = root.join("human reads");
    fs::create_dir(&reads_folder).unwrap();
    for entry in fs::read_dir(&fastq).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), reads_folder.join(entry.file_name())).unwrap();
    }
    let found: sandhill_proto::ReadsFound = client
        .call(Call::FindReads {
            folder: reads_folder.to_string_lossy().into_owned(),
            single_cell: false,
        })
        .await
        .unwrap();
    let selection = sandhill_proto::ReadsSelection {
        organism: sandhill_proto::ReadsOrganism::Human,
        samples: found.samples.clone(),
        sample_sheet: Some(sheet.to_string_lossy().into_owned()),
        reference: None,
    };
    let analysis: GuidedAnalysis = client
        .call(Call::GuidedPlanReads {
            project: folder.clone(),
            selection: selection.clone(),
        })
        .await
        .unwrap();
    assert!(!analysis.waits_for_reads());
    assert!(analysis.reads.is_some());
    assert_eq!(status(&analysis, GuidedStepId::Design), GuidedStatus::Done);
    assert_eq!(status(&analysis, GuidedStepId::Reads), GuidedStatus::Done);
    assert!(project.join("data/reads.csv").is_file());
    // The facility named them its own way: the sheet matches them.
    let compared = &analysis.design.as_ref().unwrap().compared;
    assert_eq!(
        compared,
        &["None of the samples is named as planned: Your reads matches the sample sheet to them."]
    );
    let summary = fs::read_to_string(project.join("design/design.md")).unwrap();
    assert!(
        summary
            .contains("| Samples | 6 (Control 3, Treated 3) | 6 arrived, none named as planned |"),
        "{summary}"
    );
    assert!(
        summary.contains("| Reads | Single-end 50 to 75 is enough; paired-end 2×100 or 2×150 is fine when the facility charges the same | Single-end and paired-end |"),
        "{summary}"
    );
    let sequenced = analysis.design.as_ref().unwrap().sequenced.clone().unwrap();
    // The human test reads are 85 bases long; treated3 is single-end.
    assert_eq!(
        (sequenced.samples, sequenced.paired, sequenced.length),
        (6, 5, Some(85))
    );
    // A second time, or a plan with its reads, is refused.
    let again = client
        .call::<GuidedAnalysis>(Call::GuidedPlanReads {
            project: folder.clone(),
            selection,
        })
        .await
        .unwrap_err();
    assert!(format!("{again:#}").contains("already has"), "{again:#}");

    // Another plan: the facility sent a count table instead.
    let other: String = client.call(plan("Counts instead")).await.unwrap();
    let counts = root.join("counts.csv");
    fs::write(
        &counts,
        "gene,C1,C2,C3,T1,T2,T3\nGAPDH,900,880,910,940,925,890\nTP53,120,130,110,45,50,40\n",
    )
    .unwrap();
    let switched: GuidedAnalysis = client
        .call(Call::GuidedPlanCounts {
            project: other.clone(),
            counts: counts.to_string_lossy().into_owned(),
        })
        .await
        .unwrap();
    let ids: Vec<GuidedStepId> = switched.steps.iter().map(|s| s.id).collect();
    assert_eq!(
        ids,
        [
            GuidedStepId::Design,
            GuidedStepId::Samples,
            GuidedStepId::Quality,
            GuidedStepId::Changed,
            GuidedStepId::Pathways,
            GuidedStepId::Report,
        ]
    );
    assert_eq!(switched.inputs.len(), 1);
    assert_eq!(
        switched.design.as_ref().unwrap().start,
        DesignStart::Planned
    );
    // What the Guide saves of it is taken.
    client
        .call::<serde_json::Value>(Call::GuidedSave {
            project: other.clone(),
            analysis: Box::new(switched.clone()),
        })
        .await
        .unwrap();
}

/// An analysis made from the human test reads, filled in later: making the
/// sheet compares the reads with the plan, as a plan's reads are.
#[tokio::test]
async fn a_fastq_analysis_filled_in_later_is_compared_with_its_plan() {
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (client, _child) = daemon(&root).await;
    let fastq = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/reads/fastq");
    let reads_folder = root.join("human reads");
    fs::create_dir(&reads_folder).unwrap();
    for entry in fs::read_dir(&fastq).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), reads_folder.join(entry.file_name())).unwrap();
    }
    let found: sandhill_proto::ReadsFound = client
        .call(Call::FindReads {
            folder: reads_folder.to_string_lossy().into_owned(),
            single_cell: false,
        })
        .await
        .unwrap();
    let folder: String = client
        .call(Call::CreateReads {
            parent: root.to_string_lossy().into_owned(),
            name: "Control and treated reads".into(),
            selection: sandhill_proto::ReadsSelection {
                organism: sandhill_proto::ReadsOrganism::Human,
                samples: found.samples,
                sample_sheet: None,
                reference: None,
            },
            language: None,
        })
        .await
        .unwrap();
    let analysis = read(&client, &folder).await;
    assert!(analysis.design.as_ref().unwrap().skipped());
    // Fill In, then the answers: isoforms need paired reads, and one
    // sample is single-end.
    let _: DesignAdvice = client
        .call(Call::GuidedDesignSave {
            project: folder.clone(),
            answers: DesignAnswers {
                find: Some(DesignFind::Splicing),
                groups: vec![
                    DesignGroup::new("Control", 3),
                    DesignGroup::new("Treated", 3),
                ],
                paired: false,
                ..tumour_and_normal()
            },
        })
        .await
        .unwrap();
    let _: DesignSheet = client
        .call(Call::GuidedDesignSheet {
            project: folder.clone(),
        })
        .await
        .unwrap();
    let analysis = read(&client, &folder).await;
    let compared = &analysis.design.as_ref().unwrap().compared;
    // A paired plan, single-end reads among them: one line, and they are
    // counted as they are.
    assert!(
        compared.iter().any(|line| line
            == "Planned paired-end, 2×100 or longer; some of these reads are single-end. They are counted as they are."),
        "{compared:?}"
    );
    let step = analysis
        .steps
        .iter()
        .find(|step| step.id == GuidedStepId::Design)
        .unwrap();
    let methods = step.methods.as_deref().unwrap();
    assert!(
        methods.starts_with("The experiment's design was recorded in Sandhill after sequencing"),
        "{methods}"
    );
    assert!(
        methods.contains(" The reads arrived as single-end and paired-end (paired-end, 2×100 or longer was planned)"),
        "{methods}"
    );
    let summary = fs::read_to_string(Path::new(&folder).join("design/design.md")).unwrap();
    assert!(summary.contains("## As sequenced\n"), "{summary}");
    assert!(
        summary.contains("|  | As planned | As sequenced |"),
        "{summary}"
    );
}

/// The human test reads copied as the plan names its samples (Control_1 …),
/// into a new folder: the same reads, renamed; only the paired ones when
/// `paired_only` (treated3 is single-end).
fn reads_named_as_planned(root: &Path, folder: &str, paired_only: bool) -> std::path::PathBuf {
    let fastq = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/reads/fastq");
    let reads_folder = root.join(folder);
    fs::create_dir(&reads_folder).unwrap();
    for entry in fs::read_dir(&fastq).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().to_string_lossy().into_owned();
        if paired_only && name == "treated3.fastq.gz" {
            continue;
        }
        let named = name
            .replacen("control", "Control_", 1)
            .replacen("treated", "Treated_", 1);
        fs::copy(entry.path(), reads_folder.join(named)).unwrap();
    }
    reads_folder
}

/// A Bulk ATAC-seq plan of human samples: its own questions and
/// suggestions, a sheet with replicates, and the reads, named as planned,
/// taking their groups and replicates from it with nothing to confirm.
#[tokio::test]
async fn a_human_atac_seq_plan_carries_its_groups_and_replicates_into_the_reads() {
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (client, _child) = daemon(&root).await;
    let folder: String = client
        .call(Call::GuidedCreatePlan {
            kind: GuidedKind::BulkAtacseq,
            parent: root.to_string_lossy().into_owned(),
            name: "Open chromatin".into(),
        })
        .await
        .unwrap();
    let analysis = read(&client, &folder).await;
    let ids: Vec<GuidedStepId> = analysis.steps.iter().map(|step| step.id).collect();
    assert_eq!(ids.len(), 11);
    assert_eq!(
        ids[..3],
        [
            GuidedStepId::Design,
            GuidedStepId::Reads,
            GuidedStepId::FindPeaks
        ]
    );
    assert!(analysis.waits_for_reads());
    let first = analysis.design.as_ref().unwrap().answers.clone().unwrap();
    assert_eq!(first.kind, GuidedKind::BulkAtacseq);
    // RNA's answers sent by mistake are dropped: no pairs in ATAC-seq.
    let advice: DesignAdvice = client
        .call(Call::GuidedDesignSave {
            project: folder.clone(),
            answers: DesignAnswers {
                samples: Some(DesignSamples::Cells),
                kept: Some(DesignKept::Fresh),
                cells: Some(sandhill_proto::DesignCells::From50000),
                organism: Some(DesignOrganism::Human),
                find: Some(DesignFind::OpenRegions),
                collected: Some(DesignCollected::AtOnce),
                paired: true,
                ..first
            },
        })
        .await
        .unwrap();
    assert!(advice.complete);
    assert_eq!(
        advice.rail,
        "50,000 cells · 50M pairs · 2×50 or longer · 3 per group"
    );
    let _: DesignSheet = client
        .call(Call::GuidedDesignSheet {
            project: folder.clone(),
        })
        .await
        .unwrap();
    let project = Path::new(&folder);
    assert_eq!(
        fs::read_to_string(project.join("design/samples.csv")).unwrap(),
        "sample,group,replicate\nControl_1,Control,1\nControl_2,Control,2\nControl_3,Control,3\nTreated_1,Treated,1\nTreated_2,Treated,2\nTreated_3,Treated,3\n"
    );
    // nf-core wants one layout per group: the paired reads only.
    let reads_folder = reads_named_as_planned(&root, "atac reads", true);
    let found: sandhill_proto::ReadsFound = client
        .call(Call::FindReads {
            folder: reads_folder.to_string_lossy().into_owned(),
            single_cell: false,
        })
        .await
        .unwrap();
    let analysis: GuidedAnalysis = client
        .call(Call::GuidedPlanReads {
            project: folder.clone(),
            selection: sandhill_proto::ReadsSelection {
                organism: sandhill_proto::ReadsOrganism::Human,
                samples: found.samples,
                sample_sheet: Some(
                    project
                        .join("design/samples.csv")
                        .to_string_lossy()
                        .into_owned(),
                ),
                reference: None,
            },
        })
        .await
        .unwrap();
    let groups = analysis.reads.as_ref().unwrap().atac.as_ref().unwrap();
    assert!(!groups.needs_confirmation);
    let mut rows: Vec<(String, String, u32)> = groups
        .assignments
        .iter()
        .map(|a| (a.sample.clone(), a.group.clone(), a.replicate))
        .collect();
    rows.sort();
    assert_eq!(rows[0], ("Control_1".into(), "Control".into(), 1));
    assert_eq!(rows[4], ("Treated_2".into(), "Treated".into(), 2));
    assert_eq!(status(&analysis, GuidedStepId::Reads), GuidedStatus::Done);
    let compared = &analysis.design.as_ref().unwrap().compared;
    assert_eq!(
        compared,
        &["Planned 6 samples; 5 arrived. Treated_3 is missing."]
    );
}

/// Continue on…: the plan on one device, the reads on another. The
/// analysis is made where the reads are, with the plan, its step and its
/// design/ files copied, and the reads used; the plan says where it went.
#[tokio::test]
async fn a_human_plan_continues_where_the_reads_are() {
    use base64::Engine as _;
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (client, _child) = daemon(&root).await;
    let folder: String = client
        .call(Call::GuidedCreatePlan {
            kind: GuidedKind::BulkRnaseq,
            parent: root.to_string_lossy().into_owned(),
            name: "Planned on this Mac".into(),
        })
        .await
        .unwrap();
    let _: DesignAdvice = client
        .call(Call::GuidedDesignSave {
            project: folder.clone(),
            answers: DesignAnswers {
                groups: vec![
                    DesignGroup::new("Control", 3),
                    DesignGroup::new("Treated", 3),
                ],
                paired: false,
                ..tumour_and_normal()
            },
        })
        .await
        .unwrap();
    let sheet: DesignSheet = client
        .call(Call::GuidedDesignSheet {
            project: folder.clone(),
        })
        .await
        .unwrap();
    let plan = read(&client, &folder).await;
    let files: Vec<sandhill_proto::DesignFile> = sheet
        .files
        .iter()
        .chain(&sheet.pdf)
        .map(|file| sandhill_proto::DesignFile {
            path: file.clone(),
            base64: base64::engine::general_purpose::STANDARD
                .encode(fs::read(Path::new(&folder).join(file)).unwrap()),
        })
        .collect();
    let reads_folder = reads_named_as_planned(&root, "reads on the server", false);
    let found: sandhill_proto::ReadsFound = client
        .call(Call::FindReads {
            folder: reads_folder.to_string_lossy().into_owned(),
            single_cell: false,
        })
        .await
        .unwrap();
    let elsewhere = root.join("server");
    fs::create_dir(&elsewhere).unwrap();
    let step = plan
        .steps
        .iter()
        .find(|step| step.id == GuidedStepId::Design)
        .cloned();
    let made: String = client
        .call(Call::GuidedContinuePlan {
            kind: GuidedKind::BulkRnaseq,
            parent: elsewhere.to_string_lossy().into_owned(),
            name: "Control and treated".into(),
            design: plan.design.clone().unwrap(),
            step,
            files: files.clone(),
            selection: sandhill_proto::ReadsSelection {
                organism: sandhill_proto::ReadsOrganism::Human,
                samples: found.samples.clone(),
                sample_sheet: None,
                reference: None,
            },
        })
        .await
        .unwrap();
    let analysis = read(&client, &made).await;
    assert!(!analysis.waits_for_reads());
    let design = analysis.design.as_ref().unwrap();
    assert_eq!(design.start, DesignStart::Planned);
    assert_eq!(design.answers, plan.design.as_ref().unwrap().answers);
    assert_eq!(status(&analysis, GuidedStepId::Design), GuidedStatus::Done);
    // Copied as they are; design.md then gets its As sequenced here.
    for file in &files {
        let copied = fs::read_to_string(Path::new(&made).join(&file.path));
        let planned = fs::read_to_string(Path::new(&folder).join(&file.path));
        match (copied, planned) {
            (Ok(copied), Ok(planned)) => assert_eq!(
                copied.split("\n## As sequenced\n").next(),
                Some(planned.as_str()),
                "{}",
                file.path
            ),
            _ => assert_eq!(
                fs::read(Path::new(&made).join(&file.path)).unwrap(),
                fs::read(Path::new(&folder).join(&file.path)).unwrap(),
                "{}",
                file.path
            ),
        }
    }
    // Every sample named as planned; treated3, single-end, is still fine
    // for changed genes.
    assert!(design.compared.is_empty(), "{:?}", design.compared);
    // The plan's samples list, copied with it, is the sample sheet.
    let sheet = analysis
        .reads
        .as_ref()
        .and_then(|reads| reads.selection.sample_sheet.clone())
        .unwrap_or_default();
    assert!(sheet.ends_with("design/samples.csv"), "{sheet}");
    // Only design/ files are copied.
    let refused = client
        .call::<String>(Call::GuidedContinuePlan {
            kind: GuidedKind::BulkRnaseq,
            parent: elsewhere.to_string_lossy().into_owned(),
            name: "Elsewhere".into(),
            design: plan.design.clone().unwrap(),
            step: None,
            files: vec![sandhill_proto::DesignFile {
                path: "../outside.txt".into(),
                base64: String::new(),
            }],
            selection: sandhill_proto::ReadsSelection {
                organism: sandhill_proto::ReadsOrganism::Human,
                samples: found.samples,
                sample_sheet: None,
                reference: None,
            },
        })
        .await
        .unwrap_err();
    assert!(
        format!("{refused:#}").contains("Only the plan's design/ files"),
        "{refused:#}"
    );
    assert!(!elsewhere.join("Elsewhere").exists());
    // The plan's own project says where it went.
    let noted: GuidedAnalysis = client
        .call(Call::GuidedDesignContinued {
            project: folder.clone(),
            continued: sandhill_proto::DesignContinued {
                host: "lab".into(),
                path: made.clone(),
            },
        })
        .await
        .unwrap();
    assert_eq!(
        noted
            .design
            .as_ref()
            .unwrap()
            .continued
            .as_ref()
            .unwrap()
            .path,
        made
    );
    assert!(noted.waits_for_reads());
}

/// A CUT&RUN plan of human cells (phase 5 of `docs/design/chip-cut-plan.md`):
/// its own questions, a sheet listing every library with its IgG, and the
/// human test reads, named as planned, taking each library's group,
/// replicate, antibody and control from the plan, with the method, the
/// target and the spike-in from its answers and nothing to confirm.
#[tokio::test]
async fn a_human_cut_and_run_plan_carries_its_libraries_and_controls_into_the_reads() {
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (client, _child) = daemon(&root).await;
    let folder: String = client
        .call(Call::GuidedCreatePlan {
            kind: GuidedKind::ChipCut,
            parent: root.to_string_lossy().into_owned(),
            name: "LNCaP AR CUT&RUN".into(),
        })
        .await
        .unwrap();
    let analysis = read(&client, &folder).await;
    assert_eq!(analysis.steps.len(), 11);
    assert!(analysis.waits_for_reads());
    let first = analysis.design.as_ref().unwrap().answers.clone().unwrap();
    assert_eq!(first.kind, GuidedKind::ChipCut);
    let advice: DesignAdvice = client
        .call(Call::GuidedDesignSave {
            project: folder.clone(),
            answers: DesignAnswers {
                samples: Some(DesignSamples::Cells),
                kept: Some(DesignKept::Fresh),
                organism: Some(DesignOrganism::Human),
                groups: vec![DesignGroup::new("Vehicle", 2), DesignGroup::new("R1881", 2)],
                collected: Some(DesignCollected::AtOnce),
                // RNA's answers sent by mistake are dropped.
                find: Some(DesignFind::Changed),
                chip: Some(sandhill_proto::ChipPlan {
                    method: Some(sandhill_proto::ChipPlanMethod::CutRun),
                    antibody: "AR".into(),
                    cells: Some(sandhill_proto::ChipCells::From100000),
                    across: Some(sandhill_proto::ChipAcross::Yes),
                    ..Default::default()
                }),
                ..first
            },
        })
        .await
        .unwrap();
    assert!(advice.complete);
    assert_eq!(advice.rail, "CUT&RUN · IgG · E. coli · 3+ per group");
    let _: DesignSheet = client
        .call(Call::GuidedDesignSheet {
            project: folder.clone(),
        })
        .await
        .unwrap();
    let project = Path::new(&folder);
    assert_eq!(
        fs::read_to_string(project.join("design/samples.csv")).unwrap(),
        "sample,group,replicate,antibody,control,batch\nVehicle_1,Vehicle,1,AR,Vehicle_IgG,1\nVehicle_2,Vehicle,2,AR,Vehicle_IgG,1\nR1881_1,R1881,1,AR,R1881_IgG,1\nR1881_2,R1881,2,AR,R1881_IgG,1\nVehicle_IgG,,,IgG,,1\nR1881_IgG,,,IgG,,1\n"
    );
    let text = fs::read_to_string(project.join("design/sequencing-request.txt")).unwrap();
    assert!(
        text.contains("Libraries: 6 CUT&RUN libraries from fresh cells"),
        "{text}"
    );
    // The human test reads, paired, named as the plan names its libraries.
    let fastq = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/reads/fastq");
    let reads_folder = root.join("cut reads");
    fs::create_dir(&reads_folder).unwrap();
    for (from, to) in [
        ("control1", "Vehicle_1"),
        ("control2", "Vehicle_2"),
        ("control3", "Vehicle_IgG"),
        ("treated1", "R1881_1"),
        ("treated2", "R1881_2"),
    ] {
        for entry in fs::read_dir(&fastq).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some(rest) = name.strip_prefix(&format!("{from}_")) {
                fs::copy(entry.path(), reads_folder.join(format!("{to}_{rest}"))).unwrap();
            }
        }
    }
    // The R1881 IgG: control3's reads again under its name.
    for read in ["R1", "R2"] {
        fs::copy(
            fastq.join(format!("control3_S3_L001_{read}_001.fastq.gz")),
            reads_folder.join(format!("R1881_IgG_S6_L001_{read}_001.fastq.gz")),
        )
        .unwrap();
    }
    let found: sandhill_proto::ReadsFound = client
        .call(Call::FindReads {
            folder: reads_folder.to_string_lossy().into_owned(),
            single_cell: false,
        })
        .await
        .unwrap();
    assert_eq!(found.samples.len(), 6);
    let analysis: GuidedAnalysis = client
        .call(Call::GuidedPlanReads {
            project: folder.clone(),
            selection: sandhill_proto::ReadsSelection {
                organism: sandhill_proto::ReadsOrganism::Human,
                samples: found.samples,
                sample_sheet: Some(
                    project
                        .join("design/samples.csv")
                        .to_string_lossy()
                        .into_owned(),
                ),
                reference: None,
            },
        })
        .await
        .unwrap();
    let groups = analysis.reads.as_ref().unwrap().atac.as_ref().unwrap();
    assert!(!groups.needs_confirmation);
    let chip = groups.chip.as_ref().unwrap();
    assert_eq!(chip.method, sandhill_proto::ChipMethod::CutRun);
    assert_eq!(chip.antibody, "AR");
    assert_eq!(chip.target, sandhill_proto::ChipTarget::Factor);
    assert_eq!(chip.spike_in, sandhill_proto::ChipSpikeIn::EColi);
    let row = |name: &str| {
        groups
            .assignments
            .iter()
            .find(|a| a.sample == name)
            .unwrap_or_else(|| panic!("{name}"))
    };
    assert_eq!(row("R1881_2").group, "R1881");
    assert_eq!(row("R1881_2").replicate, 2);
    assert_eq!(row("R1881_2").antibody.as_deref(), Some("AR"));
    assert_eq!(row("R1881_2").control.as_deref(), Some("R1881_IgG"));
    assert_eq!(
        row("Vehicle_IgG").control_kind,
        Some(sandhill_proto::ChipControlKind::Igg)
    );
    assert_eq!(status(&analysis, GuidedStepId::Reads), GuidedStatus::Done);
    assert_eq!(analysis.steps.len(), 11);
    let compared = &analysis.design.as_ref().unwrap().compared;
    assert_eq!(
        compared[0], "Planned 6 libraries; all 6 arrived.",
        "{compared:?}"
    );
}
