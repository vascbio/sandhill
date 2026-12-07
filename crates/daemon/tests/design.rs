//! Experiment design through the daemon's own requests
//! (`docs/design/experiment-design-plan.md`): a plan made before
//! sequencing, its answers and suggestions, Make the Sheet's files, a count
//! table analysis's skipped step filled in later, and the report's
//! paragraph. Human studies only. No kernel runs: the step needs no R,
//! Python or server. The PDF is checked when Quarto 1.4 or later is there,
//! else the plain text and the line saying why.

mod common;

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

    // Only Bulk RNA-seq can be planned for now.
    let refused = client
        .call::<String>(Call::GuidedCreatePlan {
            kind: GuidedKind::BulkAtacseq,
            parent: parent.to_string_lossy().into_owned(),
            name: "Open chromatin".into(),
        })
        .await
        .unwrap_err();
    assert!(
        format!("{refused:#}").contains("Only Bulk RNA-seq"),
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
    assert!(summary.contains("## As sequenced\n\n6 samples arrived, single-end and paired-end."));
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
    assert!(
        compared
            .iter()
            .any(|line| line.starts_with("Planned paired-end reads")),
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
    assert!(methods.contains(" As sequenced: "), "{methods}");
    let summary = fs::read_to_string(Path::new(&folder).join("design/design.md")).unwrap();
    assert!(summary.contains("## As sequenced\n"), "{summary}");
}
