//! Two counts in one analysis (FASTQ phase 4b): a quick count made after
//! the full pipeline waits beside it, and Use These Counts switches the
//! table the later steps read.

use std::sync::atomic::AtomicBool;

use sandhill_proto::{
    GuidedStatus, GuidedStepId, PIPELINE_COUNTS, PipelineStage, READS_COUNTS, ReadsQuality,
    ReadsRoute,
};

use super::tests::{attempt, quiet, standin};
use super::*;
use crate::quick::reads::{counts, run as quick};

pub(super) fn quick_quality() -> ReadsQuality {
    ReadsQuality {
        route: ReadsRoute::Quick,
        summary: "3 samples; 85% to 94% counted.".into(),
        samples: Vec::new(),
        median_reads: Some(30_000_000.),
        median_percent_counted: Some(93.),
        warning_count: 0,
        checks: Vec::new(),
        table: "results/reads/read_quality.tsv".into(),
        figures: Vec::new(),
        figure_notes: Vec::new(),
        multiqc_report: None,
    }
}

pub(super) const QUICK_TABLE: &str =
    "gene_id\tgene_name\tcontrol1\ttreated1\ttreated3\nENSG1.1\tA\t10\t20\t30\n";

fn step(analysis: &GuidedAnalysis, id: GuidedStepId) -> &sandhill_proto::GuidedStep {
    analysis.steps.iter().find(|step| step.id == id).unwrap()
}

fn counts_inputs(analysis: &GuidedAnalysis) -> Vec<String> {
    analysis
        .inputs
        .iter()
        .filter(|input| input.role.is_counts())
        .map(|input| input.file.clone())
        .collect()
}

#[test]
fn a_quick_count_after_the_pipeline_waits_beside_it_until_use_these_counts() {
    let mut fixture = standin("success");
    let stop = AtomicBool::new(false);
    attempt(&mut fixture, false, &stop, &quiet()).unwrap();
    let project = fixture.project.clone();
    let first = guided::read(&project).unwrap();
    assert_eq!(first.reads_counts(), Some(PIPELINE_COUNTS));
    let pipeline_sentence = step(&first, GuidedStepId::CountReads).sentence.clone();
    assert_eq!(
        pipeline_sentence.as_deref(),
        Some("3 of 3 samples counted with nf-core/rnaseq 3.28.0.")
    );
    // The later steps had run on the pipeline's table.
    update_record(&project, |analysis| {
        for step in analysis
            .steps
            .iter_mut()
            .filter(|step| matches!(step.id, GuidedStepId::Samples | GuidedStepId::Quality))
        {
            step.status = GuidedStatus::Done;
        }
        Ok(())
    })
    .unwrap();

    // Also Count the Quick Way…: its hand-over leaves the record alone.
    quick::finish_for_tests(&project, &KEPT_NAMES, QUICK_TABLE, &quick_quality());
    quick::hand_over(&project).unwrap();
    let beside = guided::read(&project).unwrap();
    assert_eq!(beside.reads_counts(), Some(PIPELINE_COUNTS));
    assert_eq!(counts_inputs(&beside), [PIPELINE_COUNTS]);
    assert_eq!(
        step(&beside, GuidedStepId::CountReads).sentence,
        pipeline_sentence
    );
    assert_eq!(
        step(&beside, GuidedStepId::Samples).status,
        GuidedStatus::Done
    );
    let read_quality = step(&beside, GuidedStepId::ReadQuality);
    let recorded: ReadsQuality = serde_json::from_value(read_quality.facts.clone()).unwrap();
    assert_eq!(recorded.route, ReadsRoute::Pipeline);
    let state = quick::state(&project, None).unwrap();
    assert_eq!(state.counts.as_deref(), Some(READS_COUNTS));
    assert!(!state.counts_in_use);
    let measured = quick::read_quality(&project).unwrap().unwrap();
    assert_eq!(measured.route, ReadsRoute::Quick);
    assert!(
        super::state::state(&project, None, false)
            .unwrap()
            .counts_in_use
    );

    // Use These Counts on the quick count's card.
    let quick_way = quick::handed(&project).unwrap().unwrap();
    assert_eq!(quick_way.sentence, "3 of 3 samples counted.");
    quick::keep_quality(&project).unwrap();
    let after = counts::use_counts(&project, &quick_way).unwrap();
    assert_eq!(after.reads_counts(), Some(READS_COUNTS));
    assert_eq!(counts_inputs(&after), [READS_COUNTS]);
    assert_eq!(
        step(&after, GuidedStepId::CountReads).sentence.as_deref(),
        Some("3 of 3 samples counted.")
    );
    let shown: ReadsQuality =
        serde_json::from_value(step(&after, GuidedStepId::ReadQuality).facts.clone()).unwrap();
    assert_eq!(shown.route, ReadsRoute::Quick);
    for id in [GuidedStepId::Samples, GuidedStepId::Quality] {
        assert_eq!(step(&after, id).status, GuidedStatus::OutOfDate, "{id:?}");
    }
    assert_eq!(
        step(&after, GuidedStepId::Changed).status,
        GuidedStatus::NotRun
    );
    assert!(
        project.join(PIPELINE_COUNTS).is_file(),
        "the other table stays"
    );
    let pipeline_state = super::state::state(&project, None, false).unwrap();
    assert_eq!(pipeline_state.stage, PipelineStage::Done);
    assert_eq!(pipeline_state.counts.as_deref(), Some(PIPELINE_COUNTS));
    assert!(!pipeline_state.counts_in_use);
    assert!(quick::state(&project, None).unwrap().counts_in_use);
    // The full pipeline's Read quality still reads beside it.
    assert_eq!(
        super::quality::saved(&project).unwrap().route,
        ReadsRoute::Pipeline
    );

    // And back: the pipeline's step comes back as its hand-over left it.
    let pipeline_way = handed(&project).unwrap().unwrap();
    let back = counts::use_counts(&project, &pipeline_way).unwrap();
    assert_eq!(back.reads_counts(), Some(PIPELINE_COUNTS));
    assert_eq!(counts_inputs(&back), [PIPELINE_COUNTS]);
    assert_eq!(
        step(&back, GuidedStepId::CountReads).sentence,
        pipeline_sentence
    );
    let shown: ReadsQuality =
        serde_json::from_value(step(&back, GuidedStepId::ReadQuality).facts.clone()).unwrap();
    assert_eq!(shown.route, ReadsRoute::Pipeline);
    // The quick count's measurements were kept beside the record.
    assert_eq!(
        quick::read_quality(&project).unwrap().unwrap().route,
        ReadsRoute::Quick
    );
}

#[test]
fn the_full_pipelines_start_fixes_the_samples() {
    let mut fixture = standin("success");
    let stop = AtomicBool::new(false);
    attempt(&mut fixture, false, &stop, &quiet()).unwrap();
    let analysis = guided::read(&fixture.project).unwrap();
    let selection = analysis.reads.as_ref().unwrap().selection.clone();
    let error = crate::quick::reads::save_selection(&fixture.project, selection).unwrap_err();
    assert!(
        format!("{error:#}").contains("The samples are fixed after counting starts."),
        "{error:#}"
    );
    // The counts input is still there.
    let after = guided::read(&fixture.project).unwrap();
    assert_eq!(after.inputs, analysis.inputs);
}

#[test]
fn use_these_counts_refuses_a_count_that_isnt_made() {
    let mut fixture = standin("success");
    let stop = AtomicBool::new(false);
    attempt(&mut fixture, false, &stop, &quiet()).unwrap();
    assert!(quick::handed(&fixture.project).unwrap().is_none());
    let analysis = guided::read(&fixture.project).unwrap();
    // The way in use asks for nothing.
    let pipeline_way = handed(&fixture.project).unwrap().unwrap();
    let same = counts::use_counts(&fixture.project, &pipeline_way).unwrap();
    assert_eq!(same.inputs, analysis.inputs);
}

const KEPT_NAMES: [&str; 3] = super::tests::KEPT;

#[test]
fn a_run_waiting_for_the_star_index_names_the_analysis_building_it() {
    let fixture = standin("success");
    let project = &fixture.project;
    events::event(project, "begin", "", "").unwrap();
    events::stage(project, PipelineStage::WaitingForStarIndex, "").unwrap();
    events::event(project, "star_builder", "Time course", "").unwrap();
    let state = super::state::state(project, None, false).unwrap();
    // Without a job the run counts as stopped; the name is the waiting's.
    assert_eq!(state.star_builder, None);
    let release = std::path::PathBuf::from(&fixture.work.plan.reference.folder);
    std::fs::create_dir_all(&release).unwrap();
    let lock = index::build_lock(&super::nf_core::RNASEQ, &release, false).unwrap();
    index::claim(&lock, &release.join("Mouse liver"), "Mouse liver").unwrap();
    // While the job waits, the name comes from the lock itself.
    let terminal = waiting_job();
    let waiting = super::state::state(project, Some(&terminal), false).unwrap();
    assert_eq!(waiting.stage, PipelineStage::WaitingForStarIndex);
    assert_eq!(waiting.star_builder.as_deref(), Some("Mouse liver"));
    drop(lock);
    // A process another check starts at that moment can hold a copy of the
    // lock's file for a few milliseconds.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let later = super::state::state(project, Some(&terminal), false).unwrap();
        if later.star_builder.as_deref() == Some("Time course") {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "{later:#?}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

fn waiting_job() -> sandhill_proto::TerminalInfo {
    serde_json::from_value(serde_json::json!({
        "id": "job-1",
        "kind": "job",
        "title": "Full pipeline",
        "cwd": "/",
        "created_ms": 0,
        "started_ms": 0,
        "running": true,
        "end": 0,
    }))
    .unwrap()
}

#[test]
fn sandhills_files_say_which_analyses_use_the_images_and_the_pipelines() {
    let fixture = standin("success");
    // An Apptainer run keeps its images beside the references.
    let images = fixture.project.parent().unwrap().join("references/images");
    let mut work = super::work(&fixture.project).unwrap();
    work.images = Some(images.clone());
    super::save_work(&fixture.project, &work).unwrap();
    let row = |folder: &std::path::Path| sandhill_proto::PipelineStorageFolder {
        folder: folder.to_string_lossy().into_owned(),
        bytes: 1,
        files: 1,
        in_use: false,
        analyses: Vec::new(),
        releases: Vec::new(),
    };
    let mut list = sandhill_proto::PipelineStorage {
        star_indexes: Vec::new(),
        images: Some(row(&images)),
        pipelines: Some(row(&fixture.project.join("nextflow-home"))),
        work_folders: Vec::new(),
        gene_files: Vec::new(),
    };
    super::storage::note_user(&mut list, &fixture.project, false);
    let names = |row: &Option<sandhill_proto::PipelineStorageFolder>| {
        row.as_ref()
            .unwrap()
            .analyses
            .iter()
            .map(|a| a.name.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&list.pipelines), ["Treated vs control"]);
    assert_eq!(names(&list.images), ["Treated vs control"]);
    // The images row names the pipeline and version its users run.
    let rnaseq = format!(
        "{} {}",
        super::nf_core::RNASEQ.pin().name,
        super::nf_core::RNASEQ.pin().release
    );
    assert_eq!(
        list.images.as_ref().unwrap().releases,
        std::slice::from_ref(&rnaseq)
    );
    // An analysis that never ran the full pipeline uses neither.
    let elsewhere = fixture.project.parent().unwrap().join("other");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let other = super::tests::project(&elsewhere);
    super::storage::note_user(&mut list, &other, false);
    assert_eq!(names(&list.pipelines).len(), 1);
    assert_eq!(list.images.as_ref().unwrap().releases, [rnaseq]);
}

/// The Methods the Report step keeps for its page are the report's own, the
/// two countings' paragraph with them, word for word (Juanjose, 2026-12-23).
fn the_report_steps_methods_are_the_reports(project: &Path, compared: &str) {
    let report = guided::write_report(project).unwrap();
    let text = std::fs::read_to_string(project.join(report.file)).unwrap();
    let (_, rest) = text.split_once("\n## Methods\n\n").expect(&text);
    let written = rest.split("\n## ").next().unwrap().trim();
    let analysis = guided::read(project).unwrap();
    let kept = step(&analysis, GuidedStepId::Report).methods.as_deref();
    assert_eq!(kept, Some(written));
    assert!(written.contains(compared), "{written}");
}

#[test]
fn both_counts_are_compared_once_both_ways_have_counted() {
    use crate::quick::reads::compare;
    use sandhill_proto::ReadsCompareChangedState;

    let mut fixture = standin("success");
    let stop = AtomicBool::new(false);
    attempt(&mut fixture, false, &stop, &quiet()).unwrap();
    let project = fixture.project.clone();
    // One way alone has nothing to compare.
    assert_eq!(compare::comparison(&project, None).unwrap(), None);

    quick::finish_for_tests(&project, &KEPT_NAMES, QUICK_TABLE, &quick_quality());
    quick::hand_over(&project).unwrap();
    let compared = compare::comparison(&project, None).unwrap().unwrap();
    assert!(compared.pipeline.in_use);
    assert!(!compared.quick.in_use);
    assert_eq!(compared.quick.samples, KEPT_NAMES);
    assert_eq!(compared.pipeline_release, "nf-core/rnaseq 3.28.0");
    assert_eq!(
        compared
            .samples
            .iter()
            .map(|s| s.sample.as_str())
            .collect::<Vec<_>>(),
        KEPT_NAMES
    );
    // Find changed genes hasn't run, so its groups and settings are missing.
    assert_eq!(
        compared.changed_state,
        ReadsCompareChangedState::WaitingForSettings
    );
    assert!(!compared.in_report);
    assert!(
        compared
            .files
            .iter()
            .any(|file| file == "results/compare/samples.tsv")
    );
    assert!(project.join("results/compare/genes.tsv").is_file());

    // The tick puts the paragraph in the report's methods.
    assert_eq!(
        compare::report_paragraph(&project, &guided::read(&project).unwrap()),
        None
    );
    compare::set_in_report(&project, true).unwrap();
    let analysis = guided::read(&project).unwrap();
    let paragraph = compare::report_paragraph(&project, &analysis).unwrap();
    assert!(
        paragraph.starts_with("Two ways of counting. The same reads were also counted with fastp"),
        "{paragraph}"
    );
    assert!(
        compare::comparison(&project, None)
            .unwrap()
            .unwrap()
            .in_report
    );
    // In the methods, right after the counting's own paragraph.
    let report = guided::report_text_with(&analysis, "2026-11-28", Some(&paragraph));
    let counted = report
        .find("Reads were processed with nf-core/rnaseq")
        .expect(&report);
    let compared_at = report.find("Two ways of counting.").unwrap();
    assert!(counted < compared_at, "{report}");
    assert_eq!(
        report[counted..compared_at].matches("\n\n").count(),
        1,
        "{report}"
    );
    the_report_steps_methods_are_the_reports(&project, &paragraph);

    // Use These Counts turns the cards round.
    let quick_way = quick::handed(&project).unwrap().unwrap();
    quick::keep_quality(&project).unwrap();
    counts::use_counts(&project, &quick_way).unwrap();
    let turned = compare::comparison(&project, None).unwrap().unwrap();
    assert!(turned.quick.in_use);
    assert!(!turned.pipeline.in_use);
    let analysis = guided::read(&project).unwrap();
    let paragraph = compare::report_paragraph(&project, &analysis).unwrap();
    assert!(
        paragraph.starts_with(
            "Two ways of counting. The same reads were also counted with nf-core/rnaseq 3.28.0, its default settings"
        ),
        "{paragraph}"
    );
    the_report_steps_methods_are_the_reports(&project, &paragraph);
}
