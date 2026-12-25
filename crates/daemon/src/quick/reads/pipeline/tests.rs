//! The full pipeline with a stand-in Nextflow that always runs: it plays
//! back nf-core/rnaseq's log lines, trace rows and output files, made by
//! hand from nf-core's documented outputs until a real run exists.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use sandhill_proto::{
    GuidedStatus, GuidedStepId, PIPELINE_COUNTS, PIPELINE_SHEET, PipelineAction, PipelineContainer,
    PipelineContainerKind, PipelineContainers, PipelineDeleteKind, PipelineFailureKind,
    PipelineOptions, PipelinePlan, PipelineProblemKind, PipelineReference, PipelineSampleStage,
    PipelineStage, PipelineStarIndexState, PipelineStepState, PlannedPackage, ReadsIndex,
    ReadsOrganism, ReadsQuality, ReadsReferenceOrigin, ReadsReferenceUsed, ReadsRoute,
    ReadsSelection, ReadsToolsPlan, ReadsToolsState, skips,
};

use super::events::{TaskState, read_progress};
use super::run::{self, Watch};
use super::*;
use crate::quick::reads::reference::tests::FIXTURE;
use crate::quick::test_common::{TempDir, tempdir};

pub(super) const KEPT: [&str; 3] = ["control1", "treated1", "treated3"];

fn playback() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/pipeline")
}

pub(super) struct Fixture {
    pub _dir: TempDir,
    pub project: PathBuf,
    pub work: Work,
}

/// A FASTQ analysis of three samples (two lanes paired, paired, single).
pub(super) fn project(root: &Path) -> PathBuf {
    let found = crate::quick::reads::find::find(&Path::new(FIXTURE).join("fastq"), false).unwrap();
    let samples = found
        .samples
        .into_iter()
        .map(|mut sample| {
            sample.included = KEPT.contains(&sample.name.as_str());
            sample
        })
        .collect();
    crate::quick::reads::create(
        root.to_str().unwrap(),
        "Treated vs control",
        ReadsSelection {
            organism: ReadsOrganism::Human,
            samples,
            sample_sheet: None,
            reference: None,
        },
        None,
    )
    .unwrap()
}

pub(super) fn tools_plan(prefix: &Path) -> ReadsToolsPlan {
    let package = |name: &str, version: &str| PlannedPackage {
        name: name.into(),
        spec: format!("{name}={version}"),
        source: "conda-forge".into(),
        version: Some(version.into()),
    };
    ReadsToolsPlan {
        name: "sandhill-nextflow".into(),
        folder: prefix.to_string_lossy().into_owned(),
        tool: "Micromamba".into(),
        state: ReadsToolsState::Ready,
        packages: vec![package("Nextflow", "26.10.7"), package("Java", "21.0.13.1")],
        download_bytes: 0,
        installed_bytes: 0,
        steps: Vec::new(),
    }
}

pub(super) fn reference_used(root: &Path) -> ReadsReferenceUsed {
    ReadsReferenceUsed {
        organism: ReadsOrganism::Human,
        release: "50".into(),
        genome: "GRCh38.p14".into(),
        index: ReadsIndex::Full,
        folder: root
            .join("refs/human-50/full-salmon-2.12.0")
            .to_string_lossy()
            .into_owned(),
        salmon_version: "2.12.0".into(),
        origin: ReadsReferenceOrigin::Gencode,
    }
}

pub(super) fn apptainer() -> PipelineContainer {
    PipelineContainer {
        kind: PipelineContainerKind::Apptainer,
        version: Some("1.3.4".into()),
        path: "/usr/bin/apptainer".into(),
        usable: true,
        note: None,
    }
}

/// The approved review, as the worker reads it.
pub(super) fn test_plan(
    root: &Path,
    files: Vec<sandhill_proto::PipelineFile>,
    prefix: &Path,
    work_folder: &Path,
) -> PipelinePlan {
    PipelinePlan {
        review: None,
        options: PipelineOptions::default(),
        device_cores: 16,
        memory_bytes: Some(64_000_000_000),
        minimum_cores: plan::MIN_CORES,
        minimum_memory_bytes: plan::MIN_MEMORY,
        typical_free_bytes: plan::TYPICAL_FREE,
        cores_to_use: 4,
        memory_to_use_bytes: 56_000_000_000,
        scheduler: None,
        containers: containers::choose(vec![apptainer()]),
        tools: tools_plan(prefix),
        pipeline: plan::release(
            &nf_core::RNASEQ,
            PipelineContainerKind::Apptainer,
            None,
            &root.join("nextflow-home"),
        ),
        reference: PipelineReference {
            reference: reference_used(root),
            folder: root.join("refs/human-50").to_string_lossy().into_owned(),
            files: Vec::new(),
            download_bytes: 0,
            copy_bytes: 0,
            gencode: true,
            star_index: index::status(
                &root.join("refs/human-50"),
                &file("genome.fa.gz"),
                &file("genes.gtf.gz"),
            ),
        },
        work_folder: work_folder.to_string_lossy().into_owned(),
        space: Vec::new(),
        download_bytes: 0,
        estimated_seconds: Some(3600),
        problems: Vec::new(),
        files,
        atac: None,
    }
}

pub(super) fn file(name: &str) -> sandhill_proto::ReadsReferenceFile {
    sandhill_proto::ReadsReferenceFile {
        name: name.into(),
        url: format!("https://example.invalid/{name}"),
        md5: "0".repeat(32),
        bytes: 1,
        ready: true,
        sha256: None,
        role: None,
        input: None,
    }
}

/// Writes the four files and the approved record for a run whose tools'
/// prefix has `bin/nextflow`.
pub(super) fn approve(
    root: &Path,
    project: &Path,
    prefix: &Path,
    edit_script: impl Fn(String) -> String,
) -> Work {
    let analysis = guided::read(project).unwrap();
    let samples = sheet_samples(project, &analysis, &Default::default()).unwrap();
    let work_folder = project.join(sandhill_proto::PIPELINE_FOLDER).join("work");
    let star = StarUse::Build;
    let mut files = files::render(&files::Inputs {
        pipeline: &nf_core::RNASEQ,
        project,
        analysis_name: &analysis.name,
        samples: &samples,
        fasta: &root.join("refs/human-50/sources/genome.fa.gz"),
        gtf: &root.join("refs/human-50/sources/genes.gtf.gz"),
        gencode: true,
        atac: None,
        star: &star,
        cores: 4,
        memory_bytes: 56_000_000_000,
        container: PipelineContainerKind::Apptainer,
        images: None,
        work_folder: &work_folder,
        tools: prefix,
        nextflow_home: &plan::nextflow_home(&root.join("nextflow-tools")),
    })
    .unwrap();
    for file in &mut files {
        if file.path == sandhill_proto::PIPELINE_SCRIPT {
            file.text = edit_script(std::mem::take(&mut file.text));
        }
    }
    let plan = test_plan(root, files, prefix, &work_folder);
    run::approve_with(project, plan, root.join("nextflow-tools")).unwrap();
    work(project).unwrap()
}

/// An analysis of `KEPT` whose full pipeline is approved with the human
/// GENCODE reference in the reference folder `record` names, as the
/// server reads it when This Mac sends the reference.
pub(in crate::quick::reads) fn approved_for_sending(root: &Path, record: &Path) -> PathBuf {
    let project = project(root);
    let mut work = approve(root, &project, &root.join("tools"), |text| text);
    let found = plan::sources_for(&guided::read(&project).unwrap(), record).unwrap();
    work.plan.reference.reference = found.reference.reference.clone();
    work.plan.reference.folder = found.release.to_string_lossy().into_owned();
    work.plan.reference.files = vec![found.genome, found.annotation];
    save_work(&project, &work).unwrap();
    project
}

pub(super) fn standin(scenario: &str) -> Fixture {
    let dir = tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (project, work) = standin_at(&root, scenario);
    Fixture {
        _dir: dir,
        project,
        work,
    }
}

/// A stand-in run's analysis in `root`, approved and ready to run.
fn standin_at(root: &Path, scenario: &str) -> (PathBuf, Work) {
    let project = project(root);
    let prefix = root.join("tools");
    fs::create_dir_all(prefix.join("bin")).unwrap();
    let wrapper = prefix.join("bin/nextflow");
    fs::write(
        &wrapper,
        format!(
            "#!/bin/bash\nexec {} \"$@\"\n",
            crate::agents::shell_quote(&playback().join("standin/nextflow").to_string_lossy())
        ),
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
    // The container system's scratch folders aren't needed by the stand-in.
    let work = approve(root, &project, &prefix, |text| {
        let lines: Vec<&str> = text
            .lines()
            .filter(|line| !line.contains("APPTAINER") && !line.starts_with("scratch="))
            .collect();
        lines.join("\n") + "\n"
    });
    use_scenario(&project, scenario);
    (project, work)
}

/// The app's check run: with `SANDHILL_PIPELINE_CHECK_ROOT` naming a
/// folder, leaves there a finished run of the stand-in and runs stopped by
/// STAR's memory, a damaged file, a sample aligning too little and the disk
/// watch, each an analysis a test daemon can open. Only when asked.
#[test]
#[ignore = "makes the app's check-run analyses only when asked"]
fn check_run_analyses() {
    let Some(dest) = std::env::var_os("SANDHILL_PIPELINE_CHECK_ROOT") else {
        skips::test(skips::asked(
            "the app's analyses are made",
            "SANDHILL_PIPELINE_CHECK_ROOT",
        ));
        return;
    };
    for (scenario, reserve) in [
        ("success", None),
        ("memory", None),
        ("damaged", None),
        ("low", None),
        ("slow", Some(u64::MAX)),
    ] {
        let root = PathBuf::from(&dest).join(scenario);
        fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let (project, mut work) = standin_at(&root, scenario);
        let stop = AtomicBool::new(false);
        let watch = Watch {
            every: Duration::from_millis(100),
            reserve,
            ..quiet()
        };
        events::event(&project, "begin", "", "").unwrap();
        let result = run::run(&project, &mut work, false, &stop, None, &watch);
        run::finish(&project, &work, result.as_ref().err(), &stop);
        eprintln!(
            "{scenario}: {:?} in {}",
            state(&project).stage,
            project.display()
        );
    }
}

fn use_scenario(project: &Path, scenario: &str) {
    fs::write(
        project.join("pipeline/standin-scenario"),
        format!(
            "{}\n{}\n",
            playback()
                .join(format!("playback/{scenario}.tsv"))
                .display(),
            playback().join("playback/outputs").display()
        ),
    )
    .unwrap();
}

pub(super) fn attempt(
    fixture: &mut Fixture,
    resume: bool,
    stop: &AtomicBool,
    watch: &Watch,
) -> anyhow::Result<()> {
    events::event(
        &fixture.project,
        "begin",
        if resume { "resume" } else { "" },
        "",
    )
    .unwrap();
    let result = run::run(
        &fixture.project,
        &mut fixture.work,
        resume,
        stop,
        None,
        watch,
    );
    run::finish(&fixture.project, &fixture.work, result.as_ref().err(), stop);
    result
}

/// No R for the figures unless a check asks for it.
pub(super) fn quiet() -> Watch {
    Watch {
        rscript: run::Rscript::None,
        ..Watch::default()
    }
}

fn state(project: &Path) -> sandhill_proto::PipelineRunState {
    super::state::state(project, None, false).unwrap()
}

#[test]
fn a_full_run_hands_over_rounded_counts_and_read_quality() {
    const KNOWN: &str = "every per-sample step of the pinned nf-core release is known";
    let known = sandhill_proto::checks::checked(KNOWN);
    let mut fixture = standin("success");
    let stop = AtomicBool::new(false);
    attempt(&mut fixture, false, &stop, &quiet()).unwrap();
    let project = &fixture.project;
    let state = state(project);
    assert_eq!(state.stage, PipelineStage::Done, "{state:#?}");
    assert_eq!(state.completed_samples, 3);
    // Each sample's steps in the played-back trace had their place in its
    // row, by the runtime check.
    assert!(sandhill_proto::checks::checked(KNOWN) >= known + 3);
    assert!(
        state
            .samples
            .iter()
            .all(|s| s.stage == PipelineSampleStage::Done)
    );
    assert_eq!(state.samples[0].reads, Some(30_123_456));
    assert_eq!(state.samples[0].percent_aligned, Some(91.2));
    assert!(
        state
            .study
            .iter()
            .all(|row| row.state == PipelineStepState::Done)
    );
    assert_eq!(state.counts.as_deref(), Some(PIPELINE_COUNTS));
    assert!(state.counts_in_use);
    assert!(state.missing_samples.is_empty());
    assert!(state.failures.is_empty(), "{:?}", state.failures);
    assert!(!state.can_continue);
    assert_eq!(
        state.multiqc_report.as_deref(),
        Some(sandhill_proto::PIPELINE_MULTIQC)
    );
    let alignments = state.alignments.as_ref().unwrap();
    assert_eq!(alignments.files.len(), 9);
    assert!(alignments.files.iter().all(|f| f.sample.is_some()));
    let building = state
        .setup
        .iter()
        .find(|line| line.step == sandhill_proto::PipelineSetupStep::BuildingStarIndex)
        .unwrap();
    assert_eq!(building.state, PipelineStepState::Done);
    assert_eq!(
        fs::read_to_string(project.join(PIPELINE_COUNTS)).unwrap(),
        "gene_id\tgene_name\tcontrol1\ttreated1\ttreated3\n\
         ENSG00000141510.18\tTP53\t5000\t6100\t4800\n\
         ENSG00000201098.1\tRNY1\t300\t2\t0\n\
         ENSG00000210082.2\tMT-RNR2\t401\t400\t380\n\
         ENSG00000000001.1\tENSG00000000001\t4298\t4000\t4100\n"
    );
    let analysis = guided::read(project).unwrap();
    assert_eq!(analysis.reads_counts(), Some(PIPELINE_COUNTS));
    let record = analysis.reads.as_ref().unwrap().pipeline.as_ref().unwrap();
    assert_eq!(record.release, "3.28.0");
    assert_eq!(record.nextflow_version, "26.10.7");
    assert_eq!(record.samples, KEPT);
    let count = analysis
        .steps
        .iter()
        .find(|step| step.id == GuidedStepId::CountReads)
        .unwrap();
    assert_eq!(count.status, GuidedStatus::Done);
    assert_eq!(
        count.sentence.as_deref(),
        Some("3 of 3 samples counted with nf-core/rnaseq 3.28.0.")
    );
    let quality: ReadsQuality = serde_json::from_value(
        analysis
            .steps
            .iter()
            .find(|step| step.id == GuidedStepId::ReadQuality)
            .unwrap()
            .facts
            .clone(),
    )
    .unwrap();
    assert_eq!(quality.route, ReadsRoute::Pipeline);
    let control = &quality.samples[0];
    assert_eq!(control.sample, "control1");
    assert_eq!(control.reads, Some(30_123_456));
    assert_eq!(control.kept, Some(30_000_000));
    assert_eq!(control.percent_aligned, Some(91.2));
    assert_eq!(control.percent_multimapped, Some(4.0));
    assert_eq!(control.library_type.as_deref(), Some("ISR"));
    assert_eq!(control.library_type_confirmed, Some(true));
    assert!((control.percent_duplicated.unwrap() - 45.0002).abs() < 1e-9);
    assert_eq!(control.percent_exonic, Some(75.0));
    assert_eq!(control.percent_intronic, Some(15.0));
    assert_eq!(control.percent_intergenic, Some(10.0));
    assert_eq!(control.coverage_bias, Some(1.05));
    let single = &quality.samples[2];
    assert!(!single.paired);
    assert_eq!(single.reads, Some(30_123_456));
    assert_eq!(single.kept, Some(30_000_000));
    assert_eq!(quality.warning_count, 0, "{:?}", quality.checks);
    assert!(
        quality.summary.contains("91% uniquely aligned"),
        "{}",
        quality.summary
    );
    assert_eq!(super::quality::saved(project).unwrap(), quality);
    assert_eq!(state.assignment_samples, KEPT);
    assert!(!state.assignments_wait_for_counts);
    // The Guide's own save keeps the three reads steps the run wrote.
    guided::save(project, guided::read(project).unwrap()).unwrap();
    let saved = guided::read(project).unwrap();
    assert_eq!(saved.steps[..3], analysis.steps[..3]);
    assert_eq!(saved.reads_counts(), Some(PIPELINE_COUNTS));
    let methods = super::quality::methods(&analysis, &[]).unwrap();
    assert!(
        methods.contains("nf-core/rnaseq 3.28.0 (commit f24c6c0)"),
        "{methods}"
    );
    assert!(methods.contains("Apptainer 1.3.4"));
    assert!(methods.contains("GRCh38.p14 (GENCODE release 50)"));
}

#[test]
fn a_starting_run_without_a_start_time_or_job_can_continue() {
    let fixture = standin("success");
    let reviewed = state(&fixture.project);
    assert_eq!(reviewed.stage, PipelineStage::NotStarted);
    assert!(!reviewed.can_continue);

    events::stage(&fixture.project, PipelineStage::Starting, "").unwrap();
    let stopped = state(&fixture.project);
    assert_eq!(stopped.started_at, None);
    assert_eq!(stopped.terminal, None);
    assert_eq!(stopped.stage, PipelineStage::Stopped);
    assert!(stopped.can_continue);
}

#[test]
fn a_stopped_run_continues_and_reuses_finished_steps() {
    let mut fixture = standin("slow");
    let stop = Arc::new(AtomicBool::new(false));
    let project = fixture.project.clone();
    let watcher = {
        let stop = stop.clone();
        let project = project.clone();
        std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(60);
            while Instant::now() < deadline {
                let progress = read_progress(&project).unwrap();
                if progress.tasks.values().any(|task| {
                    task.process.ends_with("STAR_ALIGN")
                        && task.tag.as_deref() == Some("treated3")
                        && task.state == TaskState::Running
                }) {
                    let names: Vec<String> = KEPT.iter().map(|s| (*s).to_owned()).collect();
                    let running =
                        super::state::sample_view(&progress, "treated3", &names, true).stage;
                    stop.store(true, Ordering::Relaxed);
                    return Some(running);
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            None
        })
    };
    let result = attempt(&mut fixture, false, &stop, &quiet());
    assert!(result.is_err());
    let during = watcher.join().unwrap().expect("treated3 started aligning");
    assert_eq!(during, PipelineSampleStage::Aligning);
    let stopped = state(&project);
    assert_eq!(stopped.stage, PipelineStage::Stopped);
    assert_eq!(stopped.message.as_deref(), Some("Finished steps are kept."));
    assert!(stopped.can_continue);
    assert_eq!(stopped.completed_samples, 2, "{:?}", stopped.samples);

    use_scenario(&project, "success");
    let stop = AtomicBool::new(false);
    attempt(&mut fixture, true, &stop, &quiet()).unwrap();
    let done = state(&project);
    assert_eq!(done.stage, PipelineStage::Done);
    assert!(done.reused_steps >= 20, "{}", done.reused_steps);
    let control = done.samples.iter().find(|s| s.name == "control1").unwrap();
    assert!(control.reused_steps >= 8);
    let progress = read_progress(&project).unwrap();
    let star = progress
        .tasks
        .values()
        .find(|t| t.process.ends_with("STAR_ALIGN") && t.tag.as_deref() == Some("treated3"))
        .unwrap();
    assert_eq!(star.state, TaskState::Completed, "treated3 aligns again");
}

#[test]
fn memory_after_the_retry_names_the_tool_sample_and_numbers() {
    let mut fixture = standin("memory");
    let stop = AtomicBool::new(false);
    attempt(&mut fixture, false, &stop, &quiet()).unwrap();
    let state = state(&fixture.project);
    assert_eq!(state.stage, PipelineStage::Failed);
    let issue = &state.failures[0];
    assert_eq!(issue.kind, PipelineFailureKind::Memory);
    assert_eq!(
        issue.message,
        "STAR ran out of memory aligning treated1. The server has 64 GB; the pipeline could use 56 GB."
    );
    assert_eq!(
        issue.actions,
        vec![PipelineAction::UseQuickCount, PipelineAction::OtherServer]
    );
    assert_eq!(state.failures.len(), 1);
    let treated1 = state.samples.iter().find(|s| s.name == "treated1").unwrap();
    assert_eq!(treated1.stage, PipelineSampleStage::Failed);
    assert_eq!(treated1.message.as_deref(), Some(issue.message.as_str()));
    assert!(state.can_continue);
}

#[test]
fn damaged_reads_offer_leaving_the_sample_out() {
    let mut fixture = standin("damaged");
    let stop = AtomicBool::new(false);
    attempt(&mut fixture, false, &stop, &quiet()).unwrap();
    let state = state(&fixture.project);
    assert_eq!(state.stage, PipelineStage::Failed);
    let issue = &state.failures[0];
    assert_eq!(issue.kind, PipelineFailureKind::DamagedFastq);
    assert_eq!(issue.sample.as_deref(), Some("treated3"));
    assert!(issue.actions.contains(&PipelineAction::LeaveOut));
    // fq named no file, and treated3's own files are whole: the sample is
    // named instead.
    assert_eq!(
        issue.reason,
        Some(sandhill_proto::PipelineFailureReason::Truncated)
    );
    assert_eq!(issue.file, None);
    assert_eq!(
        issue.message,
        "One of treated3's files ends in the middle of a read. It was probably not copied completely."
    );
    assert!(
        issue
            .step_log
            .as_ref()
            .is_some_and(|log| Path::new(log).is_file())
    );
    run::leave_out(&fixture.project, "treated3").unwrap();
    let sheet = fs::read_to_string(fixture.project.join(PIPELINE_SHEET)).unwrap();
    assert!(!sheet.contains("treated3"));
    assert!(sheet.contains("treated1"));
    let after = super::state::state(&fixture.project, None, false).unwrap();
    assert_eq!(after.left_out.len(), 1);
    assert_eq!(after.samples.len(), 2);
    assert!(after.can_continue);
    assert!(run::leave_out(&fixture.project, "treated1").is_ok());
    assert!(
        run::leave_out(&fixture.project, "control1").is_err(),
        "one sample stays"
    );
}

#[test]
fn a_sample_that_aligned_too_little_is_named_and_left_out() {
    let mut fixture = standin("low");
    let stop = AtomicBool::new(false);
    attempt(&mut fixture, false, &stop, &quiet()).unwrap();
    let state = state(&fixture.project);
    assert_eq!(state.stage, PipelineStage::Done);
    assert_eq!(state.missing_samples, ["treated3"]);
    let issue = state
        .failures
        .iter()
        .find(|issue| issue.kind == PipelineFailureKind::LowMapping)
        .unwrap();
    assert_eq!(
        issue.message,
        "Only 2.1% of treated3's reads aligned to the human genome, so nf-core left it out of the counts."
    );
    let analysis = guided::read(&fixture.project).unwrap();
    let count = analysis
        .steps
        .iter()
        .find(|step| step.id == GuidedStepId::CountReads)
        .unwrap();
    assert_eq!(count.status, GuidedStatus::Warning);
    assert_eq!(count.left_out[0].sample, "treated3");
    assert_eq!(state.completed_samples, 2);
}

#[test]
fn the_disk_watch_stops_the_run_so_it_can_continue() {
    let mut fixture = standin("slow");
    let stop = AtomicBool::new(false);
    let watch = Watch {
        every: Duration::from_millis(100),
        reserve: Some(u64::MAX),
        rscript: run::Rscript::None,
    };
    attempt(&mut fixture, false, &stop, &watch).unwrap();
    let state = state(&fixture.project);
    assert_eq!(state.stage, PipelineStage::Stopped);
    assert!(
        state
            .message
            .as_deref()
            .unwrap()
            .starts_with("Stopped: the disk with the work folder has ")
    );
    assert_eq!(state.failures[0].kind, PipelineFailureKind::Disk);
    assert!(
        state.failures[0]
            .actions
            .contains(&PipelineAction::FreeSpace)
    );
    assert!(state.can_continue);
}

#[test]
fn deleting_the_alignments_and_the_work_folder_is_asked_first() {
    let mut fixture = standin("success");
    let stop = AtomicBool::new(false);
    attempt(&mut fixture, false, &stop, &quiet()).unwrap();
    let project = &fixture.project;
    let plan =
        outputs::delete_plan(project, &fixture.work, PipelineDeleteKind::Alignments, true).unwrap();
    assert_eq!(plan.paths.len(), 9);
    assert!(plan.bytes > 0);
    outputs::delete_alignments(project, &plan).unwrap();
    assert!(state(project).alignments.is_none());
    let mut outside = plan.clone();
    outside.paths = vec![project.join(PIPELINE_COUNTS).to_string_lossy().into_owned()];
    assert!(outputs::delete_alignments(project, &outside).is_err());

    let plan =
        outputs::delete_plan(project, &fixture.work, PipelineDeleteKind::WorkFolder, true).unwrap();
    assert_eq!(
        plan.consequence,
        "Continue Counting won't be possible after this."
    );
    assert_eq!(plan.paths.len(), 2, "{:?}", plan.paths);
    outputs::delete_work_folder(project, &plan).unwrap();
    assert!(!fixture.work.work_folder.exists());
    assert!(!project.join("pipeline/.nextflow").exists());
    let after = state(project);
    assert!(!after.can_continue);
    assert!(after.work_folder.unwrap().bytes.is_none());
    assert!(project.join(PIPELINE_COUNTS).is_file(), "the counts stay");
}

#[test]
fn a_second_count_waits_beside_the_quick_count() {
    let mut fixture = standin("success");
    update_record(&fixture.project, |analysis| {
        analysis.inputs.push(sandhill_proto::GuidedInput {
            role: sandhill_proto::GuidedInputRole::Counts,
            file: sandhill_proto::READS_COUNTS.into(),
            source: sandhill_proto::READS_COUNTS.into(),
            bytes: Some(1),
            sha256: "0".repeat(64),
            downloaded: None,
            sample: None,
        });
        Ok(())
    })
    .unwrap();
    let stop = AtomicBool::new(false);
    attempt(&mut fixture, false, &stop, &quiet()).unwrap();
    let state = state(&fixture.project);
    assert_eq!(state.stage, PipelineStage::Done);
    assert_eq!(state.counts.as_deref(), Some(PIPELINE_COUNTS));
    assert!(!state.counts_in_use);
    let analysis = guided::read(&fixture.project).unwrap();
    assert_eq!(analysis.reads_counts(), Some(sandhill_proto::READS_COUNTS));
    assert!(
        !analysis
            .inputs
            .iter()
            .any(|input| input.file == PIPELINE_COUNTS)
    );
    assert!(analysis.reads.unwrap().pipeline.unwrap().counts.is_some());
}

#[test]
fn the_star_index_is_kept_once_and_found_again() {
    let dir = tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let project = project(&root);
    let release = root.join("refs/human-50");
    fs::create_dir_all(release.join("sources")).unwrap();
    fs::write(release.join(".sandhill-reference"), "GENCODE").unwrap();
    let built = root.join("work/ab/cdef/star");
    fs::create_dir_all(&built).unwrap();
    fs::write(built.join("SA"), "index").unwrap();
    let saved = index::saved_copy(&nf_core::RNASEQ, &project);
    fs::create_dir_all(&saved).unwrap();
    fs::write(saved.join("SA"), "wrong!").unwrap();
    let (genome, gtf) = (file("genome.fa.gz"), file("genes.gtf.gz"));
    let used = reference_used(&root);
    let check = || Ok(());
    assert!(
        index::keep(
            &nf_core::RNASEQ,
            &project,
            &release,
            &built,
            &used,
            &genome,
            &gtf,
            None,
            &check
        )
        .is_err(),
        "the saved copy must match the work folder's"
    );
    fs::write(saved.join("SA"), "index").unwrap();
    let kept = index::keep(
        &nf_core::RNASEQ,
        &project,
        &release,
        &built,
        &used,
        &genome,
        &gtf,
        Some(3840),
        &check,
    )
    .unwrap();
    assert_eq!(kept, release.join("star-2.7.11b-rnaseq-3.28.0"));
    assert_eq!(
        index::receipt(&nf_core::RNASEQ, &kept)
            .unwrap()
            .build_seconds,
        Some(3840)
    );
    assert!(!saved.exists(), "moved, not copied, on one disk");
    assert_eq!(fs::read_to_string(kept.join("index/SA")).unwrap(), "index");
    assert!(index::kept(&nf_core::RNASEQ, &release, &genome, &gtf).is_some());
    // A continued run saves it into the results again: that copy goes.
    fs::create_dir_all(&saved).unwrap();
    fs::write(saved.join("SA"), "index").unwrap();
    assert_eq!(
        index::keep(
            &nf_core::RNASEQ,
            &project,
            &release,
            &built,
            &used,
            &genome,
            &gtf,
            None,
            &check
        )
        .unwrap(),
        kept
    );
    assert!(!saved.exists());
    let status = index::status(&release, &genome, &gtf);
    assert_eq!(status.state, PipelineStarIndexState::Kept);
    assert_eq!(status.build_seconds, 0);
    let other = sandhill_proto::ReadsReferenceFile {
        md5: "1".repeat(32),
        ..gtf.clone()
    };
    assert!(
        index::kept(&nf_core::RNASEQ, &release, &genome, &other).is_none(),
        "another GTF builds anew"
    );
    // A run building the index holds its lock: another review says so,
    // and names the analysis once the run has named itself.
    fs::remove_dir_all(&kept).unwrap();
    let building = index::build_lock(&nf_core::RNASEQ, &release, false).unwrap();
    let status = index::status(&release, &genome, &gtf);
    assert_eq!(status.state, PipelineStarIndexState::BuildingElsewhere);
    assert_eq!(status.builder, None);
    index::claim(&building, &root.join("Time course"), "Time course").unwrap();
    let status = index::status(&release, &genome, &gtf);
    assert_eq!(status.builder.as_deref(), Some("Time course"));
    assert_eq!(
        index::builder(&nf_core::RNASEQ, &release).unwrap().project,
        root.join("Time course").to_string_lossy()
    );
    drop(building);
    // Free again: the name in the lock's file is no longer read.
    let deadline = Instant::now() + Duration::from_secs(5);
    while index::builder(&nf_core::RNASEQ, &release).is_some() {
        assert!(Instant::now() < deadline, "the released lock names no one");
        std::thread::sleep(Duration::from_millis(20));
    }
    // A process another check starts at that moment can hold a copy of the
    // lock's file for a few milliseconds.
    let deadline = Instant::now() + Duration::from_secs(5);
    while index::status(&release, &genome, &gtf).state != PipelineStarIndexState::BuiltByThisRun {
        assert!(Instant::now() < deadline, "the released lock stays free");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn the_review_says_what_a_mac_or_a_small_server_lacks() {
    let dir = tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let project = project(&root);
    let record = root.join("state/installed.json");
    fs::create_dir_all(record.parent().unwrap()).unwrap();
    crate::quick::reads::reference::set_root(&record, Some(&root.join("refs").to_string_lossy()))
        .unwrap();
    let analysis = guided::read(&project).unwrap();
    let small = plan::Device {
        cores: 8,
        memory: Some(16_000_000_000),
        linux: false,
        environment: root.join("nextflow-tools"),
    };
    let none = containers::choose(Vec::new());
    let review = plan::prepare(
        &project,
        &analysis,
        &record,
        PipelineOptions::default(),
        &small,
        none,
    )
    .unwrap();
    let kinds: Vec<_> = review.problems.iter().map(|p| p.kind).collect();
    for kind in [
        PipelineProblemKind::System,
        PipelineProblemKind::Cores,
        PipelineProblemKind::Memory,
        PipelineProblemKind::Containers,
    ] {
        assert!(kinds.contains(&kind), "{kind:?} in {:?}", review.problems);
    }
    assert!(
        review
            .problems
            .iter()
            .any(|p| p.text == containers::ADMINISTRATOR)
    );
    assert!(
        review
            .problems
            .iter()
            .any(|p| p.text == "This server has 8 cores. The full pipeline needs 16.")
    );

    let big = plan::Device {
        cores: 32,
        memory: Some(128_000_000_000),
        linux: true,
        environment: root.join("nextflow-tools"),
    };
    let found = PipelineContainers {
        chosen: Some(apptainer()),
        found: vec![apptainer()],
        problem: None,
    };
    let review = plan::prepare(
        &project,
        &analysis,
        &record,
        PipelineOptions::default(),
        &big,
        found,
    )
    .unwrap();
    let kinds: Vec<_> = review.problems.iter().map(|p| p.kind).collect();
    assert!(
        kinds.iter().all(|k| matches!(k, PipelineProblemKind::Disk)),
        "{:?}",
        review.problems
    );
    // All but two of its 32 processors (Q1262); the rule stopped at 16 before.
    assert_eq!(review.cores_to_use, 30);
    assert_eq!(review.memory_to_use_bytes, 120_000_000_000);
    assert_eq!(
        review.reference.star_index.state,
        PipelineStarIndexState::BuiltByThisRun
    );
    assert_eq!(review.reference.files.len(), 2);
    assert_eq!(review.reference.download_bytes, 845_635_028 + 128_722_279);
    assert!(review.reference.gencode);
    assert_eq!(review.pipeline.image_download_bytes, 7_362_899_968);
    assert_eq!(review.files.len(), 4);
    let sheet = &review.files[0].text;
    assert_eq!(sheet.lines().count(), 5, "{sheet}");
    assert!(sheet.contains("tests/fixtures/reads/fastq/control1_S1_L002_R2_001.fastq.gz"));
    let limits = &review.files[2].text;
    assert!(
        limits.contains("resourceLimits = [cpus: 30, memory: '111.GB'"),
        "{limits}"
    );
    assert!(
        review
            .space
            .iter()
            .any(|disk| disk.purposes.iter().any(|p| p == "Work folder"))
    );
    assert!(review.download_bytes > 8_000_000_000);
    let estimate = review.estimated_seconds.unwrap();
    assert!(estimate >= 3600 + index::BUILD_SECONDS);
}

#[test]
fn read_quality_draws_the_figures_with_r() {
    let Some([rscript]) = crate::quick::reads::reference::tests::tools(["Rscript"]) else {
        return;
    };
    let mut fixture = standin("success");
    let stop = AtomicBool::new(false);
    let watch = Watch {
        rscript: run::Rscript::Use(rscript),
        ..Watch::default()
    };
    attempt(&mut fixture, false, &stop, &watch).unwrap();
    let quality = super::quality::saved(&fixture.project).unwrap();
    let drawn: Vec<_> = quality.figures.iter().map(|f| f.label.as_str()).collect();
    assert_eq!(
        drawn,
        [
            "Read pairs per sample",
            "Where the reads fall",
            "Coverage along genes"
        ],
        "{:?}",
        quality.figure_notes
    );
    for figure in &quality.figures {
        assert!(
            figure.file.starts_with("results/figures/pipeline-"),
            "{}",
            figure.file
        );
        assert!(fixture.project.join(&figure.file).is_file());
    }
    // The Guide accepts the figures when it saves.
    guided::save(&fixture.project, guided::read(&fixture.project).unwrap()).unwrap();
    // Without the annotation's gene types there is no ribosomal share.
    assert_eq!(
        quality.figure_notes,
        ["Reads on ribosomal RNA genes skipped because the needed measurements are missing."]
    );
    let profile = fs::read_to_string(fixture.project.join(super::quality::COVERAGE)).unwrap();
    assert_eq!(profile.lines().count(), 1 + 3 * 100);
}

#[test]
fn work_folders_on_another_disk_are_listed_and_kept_apart() {
    let dir = tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let project = project(&root);
    let record = root.join("state/installed.json");
    fs::create_dir_all(record.parent().unwrap()).unwrap();
    assert!(outputs::outside_work_folders(&record).unwrap().is_empty());
    let scratch = root.join("scratch");
    let chosen = outputs::set_work_folder(&record, Some(&scratch.to_string_lossy())).unwrap();
    assert_eq!(chosen.folder.as_deref(), Some(scratch.to_str().unwrap()));
    let folder = outputs::work_folder_for(&project, &record).unwrap();
    assert!(folder.starts_with(&scratch) && folder.ends_with("work"));
    assert!(
        folder
            .parent()
            .unwrap()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("Treated-vs-control-")
    );
    outputs::prepare_work_folder(&project, &folder).unwrap();
    assert!(folder.is_dir());
    let other = root.join("other analysis");
    assert!(
        outputs::prepare_work_folder(&other, &folder).is_err(),
        "a folder marked for another analysis isn't shared"
    );
    let listed = outputs::outside_work_folders(&record).unwrap();
    assert_eq!(listed, vec![(folder.clone(), project.clone())]);
    let rows = storage::list(&record, false).unwrap().work_folders;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name.as_deref(), Some("Treated vs control"));
    assert!(!rows[0].in_use);
    let item = sandhill_proto::PipelineStorageItem::WorkFolder {
        folder: folder.to_string_lossy().into_owned(),
    };
    assert!(
        storage::remove(&record, &item, false).is_err(),
        "an analysis that is there deletes it by its job"
    );
    // The analysis moved away: its work folder can go from Sandhill's Files.
    fs::rename(&project, root.join("moved")).unwrap();
    storage::remove(&record, &item, false).unwrap();
    assert!(!folder.exists() && !folder.parent().unwrap().exists());
    assert!(outputs::outside_work_folders(&record).unwrap().is_empty());
}

/// Continue is offered after every kind of stop (b49a011b): whichever stage
/// the run was in when it ended without finishing, also one before
/// Nextflow made its work folder. Never before a start or after the end.
/// Every stage is tried: a complete check, not a sample.
#[test]
fn continue_is_offered_after_a_stop_at_every_stage() {
    use PipelineStage as S;
    let fixture = standin("success");
    let every = [
        S::NotStarted,
        S::InstallingNextflow,
        S::DownloadingGenome,
        S::WaitingForStarIndex,
        S::WaitingForBwaIndex,
        S::WaitingForBowtie2Index,
        S::Starting,
        S::Running,
        S::HandingOver,
        S::Done,
        S::Stopped,
        S::Failed,
    ];
    // A stage added later fails to build here until it is in the list.
    for stage in every {
        match stage {
            S::NotStarted
            | S::InstallingNextflow
            | S::DownloadingGenome
            | S::WaitingForStarIndex
            | S::WaitingForBwaIndex
            | S::WaitingForBowtie2Index
            | S::Starting
            | S::Running
            | S::HandingOver
            | S::Done
            | S::Stopped
            | S::Failed => {}
        }
    }
    for stage in every {
        events::stage(&fixture.project, stage, "").unwrap();
        let shown = state(&fixture.project);
        let ended = !matches!(stage, S::NotStarted | S::Done);
        assert_eq!(shown.can_continue, ended, "after {stage:?}: {shown:#?}");
        if ended && stage != S::Failed {
            assert_eq!(shown.stage, S::Stopped, "after {stage:?}");
        }
        // While its folder is being deleted, nothing continues.
        let deleting = super::state::state(&fixture.project, None, true).unwrap();
        assert!(!deleting.can_continue, "deleting after {stage:?}");
    }
}
