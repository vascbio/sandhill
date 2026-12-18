//! Approve the review, launch the job, and the worker that runs Nextflow.
//! The job uses the reviewed container system. The job host signals
//! all the job's processes at once on Stop, Nextflow and its running steps
//! together; the worker records the stop and keeps what finished.

use std::collections::VecDeque;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    AgentOptions, PIPELINE_FOLDER, PIPELINE_RESULTS, PIPELINE_SHEET, PipelineContainerKind,
    PipelineFailure, PipelineFailureKind, PipelinePlan, PipelineSetupStep as Setup, PipelineStage,
    PipelineStepState, ReadsToolsState, TERMINAL_JOB,
};

use super::events::{self, LogLine, TaskState, TraceReader, event, read_progress, setup, stage};
use super::nf_core::{self, HandOver};
use super::{
    StarUse, Work, atac, failure, files, handover, index, outputs, plan, quality, reserve,
    save_work, sheet_samples, try_lock, work,
};
use crate::agents::shell_quote;
use crate::quick::guided;
use crate::quick::reads::reference::{Update, pipeline as sources};
use crate::quick::reads::tools::NEXTFLOW;
use crate::terminal::Launch;

static STOP: AtomicBool = AtomicBool::new(false);

/// A failure already said in plain words.
#[derive(Debug)]
pub(crate) struct Reported(pub PipelineFailure);

impl std::fmt::Display for Reported {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0.message)
    }
}

impl std::error::Error for Reported {}

#[derive(Debug, thiserror::Error)]
#[error("The full pipeline stopped.")]
struct Stopped;

/// Writes the four files and the approved record. A new approval starts
/// the run again from the start; Continue Counting keeps the approval.
pub(crate) fn approve(project: &Path, plan: PipelinePlan) -> Result<()> {
    let environment = NEXTFLOW.environment()?;
    approve_with(project, plan, environment)
}

/// The same, with sandhill-nextflow's folder given.
pub(super) fn approve_with(project: &Path, plan: PipelinePlan, environment: PathBuf) -> Result<()> {
    let _lock = try_lock(project)?;
    let analysis = guided::read(project)?;
    let samples = sheet_samples(project, &analysis, &Default::default())?;
    let sheet = (nf_core::for_plan(&plan).sheet)(&samples);
    ensure!(
        plan.files
            .iter()
            .any(|file| file.path == PIPELINE_SHEET && file.text == sheet),
        "Your reads have changed. Review the full pipeline again."
    );
    let container = plan
        .containers
        .chosen
        .clone()
        .context("The full pipeline needs Apptainer, Singularity or Docker.")?;
    let star = match &plan.atac {
        Some(atac) => plan::use_index(atac.bwa_index.state, &atac.bwa_index.folder),
        None => plan::use_index(
            plan.reference.star_index.state,
            &plan.reference.star_index.folder,
        ),
    };
    super::plain_dir(&project.join(super::CONTROL))?;
    super::plain_dir(&project.join(PIPELINE_FOLDER))?;
    for file in &plan.files {
        crate::files::write_atomic(&project.join(&file.path), file.text.as_bytes())?;
    }
    files::link_sheet(project, &plan::nextflow_home(&environment))?;
    let work = Work {
        samples,
        container,
        nextflow_home: plan::nextflow_home(&environment),
        environment,
        work_folder: PathBuf::from(&plan.work_folder),
        images: plan.pipeline.images_folder.as_ref().map(PathBuf::from),
        star,
        leave_out: Default::default(),
        skip_group_tracks: false,
        fixed_fragment: Vec::new(),
        plan,
    };
    event(project, "reset", "", "")?;
    save_work(project, &work)
}

/// The job and whether it needs the host's Apptainer namespace.
pub(crate) fn launch(
    executable: &Path,
    project: &Path,
    record: &Path,
    resume: bool,
) -> Result<(Launch, bool)> {
    drop(try_lock(project)?);
    let work = work(project)?;
    let host_apptainer = apptainer_own(&work, record).is_some();
    let mut args = vec![
        "pipeline-worker".into(),
        "--project".into(),
        project.to_string_lossy().into_owned(),
        "--record".into(),
        record.to_string_lossy().into_owned(),
    ];
    if resume {
        args.push("--resume".into());
    }
    let (program, args) = if host_apptainer {
        (executable.to_path_buf(), args)
    } else {
        let line = std::iter::once(executable.to_string_lossy().as_ref())
            .chain(args.iter().map(String::as_str))
            .map(shell_quote)
            .collect::<Vec<_>>()
            .join(" ");
        // An interactive zsh can ask to set up a fresh home before -c runs.
        (
            crate::jobs::login_shell(),
            vec!["-l".into(), "-c".into(), format!("exec {line}")],
        )
    };
    Ok((
        Launch {
            kind: TERMINAL_JOB.into(),
            title: work.pipeline().title.into(),
            program,
            args,
            env: Vec::new(),
            cwd: project.to_path_buf(),
            project: Some(project.to_string_lossy().into_owned()),
            options: AgentOptions::default(),
            size: None,
            // Continue Counting uses the approved review; a generic Run Again
            // wouldn't know about it.
            job: None,
        },
        host_apptainer,
    ))
}

fn apptainer_own(work: &Work, record: &Path) -> Option<PathBuf> {
    (cfg!(target_os = "linux") && work.container.kind == PipelineContainerKind::Apptainer)
        .then(|| crate::own_env::chosen(record))
        .flatten()
}

/// Leaves a sample out of the next attempt, or out of finished ATAC counts.
pub(crate) fn leave_out(project: &Path, sample: &str) -> Result<()> {
    let _lock = try_lock(project)?;
    let mut work = work(project)?;
    let progress = read_progress(project)?;
    let pipeline = work.pipeline();
    if pipeline.hand_over == HandOver::Peaks && progress.stage == PipelineStage::Done {
        return super::atac_outputs::leave_out(project, sample);
    }
    ensure!(
        matches!(
            progress.stage,
            PipelineStage::Failed | PipelineStage::Stopped
        ),
        "Leave a sample out after the pipeline stops."
    );
    ensure!(
        work.samples.iter().any(|s| s.name == sample),
        "Choose a sample of this analysis."
    );
    if work.leave_out.contains_key(sample) {
        return Ok(());
    }
    ensure!(
        work.samples
            .iter()
            .filter(|s| s.name != sample && !work.leave_out.contains_key(&s.name))
            .count()
            > 0,
        "Keep at least one sample to count."
    );
    let reason = progress
        .failures
        .iter()
        .find(|issue| issue.sample.as_deref() == Some(sample))
        .map_or_else(
            || "Left out after a failure.".to_owned(),
            |issue| issue.message.clone(),
        );
    work.leave_out.insert(sample.to_owned(), reason);
    let kept = work.active_samples();
    let text = (pipeline.sheet)(&kept);
    if pipeline.numbers_replicates {
        // Replicate numbers can close up after a sample is left out. A
        // cached step republishes its files on resume, but existing files
        // under a reassigned name could otherwise win.
        let results = project.join(PIPELINE_RESULTS);
        let previous = archive_results(project)?;
        let update = update_approved_file(project, &mut work, PIPELINE_SHEET, text);
        if update.is_err()
            && let Some(previous) = previous
        {
            fs::rename(&previous, results).with_context(|| {
                format!("The previous output is still in {}.", previous.display())
            })?;
        }
        return update;
    }
    crate::files::write_atomic(&project.join(PIPELINE_SHEET), text.as_bytes())?;
    if let Some(file) = work
        .plan
        .files
        .iter_mut()
        .find(|f| f.path == PIPELINE_SHEET)
    {
        file.text = text;
    }
    save_work(project, &work)
}

fn archive_results(project: &Path) -> Result<Option<PathBuf>> {
    let results = project.join(PIPELINE_RESULTS);
    let meta = match results.symlink_metadata() {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    ensure!(meta.is_dir(), "The pipeline output folder has moved.");
    let previous = project
        .join("results")
        .join(format!("pipeline-before-{}", uuid::Uuid::new_v4().simple()));
    fs::rename(results, &previous)?;
    Ok(Some(previous))
}

fn update_approved_file(project: &Path, work: &mut Work, path: &str, text: String) -> Result<()> {
    let file = work
        .plan
        .files
        .iter_mut()
        .find(|file| file.path == path)
        .with_context(|| format!("The reviewed {path} is missing."))?;
    let target = project.join(path);
    ensure!(
        fs::read_to_string(&target)? == file.text,
        "{path} has changed since the review."
    );
    crate::files::write_atomic(&target, text.as_bytes())?;
    let previous = std::mem::replace(&mut file.text, text);
    if let Err(error) = save_work(project, work) {
        crate::files::write_atomic(&target, previous.as_bytes())
            .with_context(|| format!("Couldn't restore {path} after {error}."))?;
        return Err(error);
    }
    Ok(())
}

pub(crate) fn skip_group_tracks(project: &Path) -> Result<()> {
    let _lock = try_lock(project)?;
    let mut work = work(project)?;
    let progress = read_progress(project)?;
    ensure!(
        work.pipeline().group_tracks
            && progress.stage == PipelineStage::Failed
            && progress
                .failures
                .iter()
                .any(|issue| issue.kind == PipelineFailureKind::GroupTrackMemory),
        "Continue without group tracks after making a group track runs out of memory."
    );
    work.skip_group_tracks = true;
    let path = sandhill_proto::PIPELINE_PARAMS;
    let mut text = work
        .plan
        .files
        .iter()
        .find(|file| file.path == path)
        .context("The reviewed parameters are missing.")?
        .text
        .clone();
    if !text
        .lines()
        .any(|line| line == "skip_merged_replicate_bigwig: true")
    {
        text.push_str("skip_merged_replicate_bigwig: true\n");
    }
    update_approved_file(project, &mut work, path, text)
}

extern "C" fn stopping(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}

fn check(stop: &AtomicBool) -> Result<()> {
    if stop.load(Ordering::Relaxed) {
        return Err(Stopped.into());
    }
    Ok(())
}

/// Run from the job host, which sends Stop to the job's process group.
#[doc(hidden)]
pub fn worker(project: &Path, record: &Path, resume: bool) -> Result<()> {
    // SAFETY: the handler sets a lock-free flag and captures no state.
    unsafe {
        for signal in [libc::SIGHUP, libc::SIGTERM, libc::SIGINT] {
            libc::signal(signal, stopping as *const () as libc::sighandler_t);
        }
    }
    let _lock = try_lock(project)?;
    let mut work = work(project)?;
    let scratch = super::scratch::hold(work.images.as_deref(), work.container.kind);
    let result = prepare_and_run(project, record, &mut work, resume, &STOP);
    finish(project, &work, result.as_ref().err(), &STOP);
    // Apptainer's leftover layers, however the run ended (Q1108).
    if let Some(scratch) = scratch {
        scratch.clear();
    }
    save_notice(project);
    if STOP.load(Ordering::Relaxed) {
        // The job host reports the same stopped exit as for other jobs.
        unsafe {
            libc::signal(libc::SIGHUP, libc::SIG_DFL);
            libc::raise(libc::SIGHUP);
        }
    }
    result.map(|_| ())
}

/// Records how an attempt ended, when the run itself didn't.
pub(super) fn finish(
    project: &Path,
    work: &Work,
    error: Option<&anyhow::Error>,
    stop: &AtomicBool,
) {
    let progress = read_progress(project).unwrap_or_default();
    if matches!(
        progress.stage,
        PipelineStage::Done | PipelineStage::Stopped | PipelineStage::Failed
    ) && progress
        .ended_at
        .is_some_and(|end| progress.started_at.is_some_and(|start| end >= start))
    {
        return;
    }
    if stop.load(Ordering::Relaxed) || error.is_some_and(|e| e.is::<Stopped>()) {
        stop_docker_steps(work);
        let _ = stage(project, PipelineStage::Stopped, "Finished steps are kept.");
        return;
    }
    if let Some(error) = error {
        let issue = error
            .downcast_ref::<Reported>()
            .map(|reported| reported.0.clone())
            .unwrap_or_else(|| failure::other(&format!("{error:#}")));
        let _ = event(
            project,
            "failure",
            "",
            &serde_json::to_string(&issue).unwrap_or_default(),
        );
        let _ = stage(project, PipelineStage::Failed, &issue.message);
    }
}

/// Docker's steps run under Docker's service, outside the job's processes,
/// and may keep running after a stop: find them by the names Nextflow gives
/// them and the work folder they use.
fn stop_docker_steps(work: &Work) {
    if work.container.kind != PipelineContainerKind::Docker {
        return;
    }
    let docker = &work.container.path;
    let Ok(listed) = Command::new(docker)
        .args(["ps", "--filter", "name=nxf-", "--format", "{{.ID}}"])
        .output()
    else {
        return;
    };
    let folder = work.work_folder.to_string_lossy().into_owned();
    for id in String::from_utf8_lossy(&listed.stdout)
        .lines()
        .map(str::trim)
    {
        if id.is_empty() {
            continue;
        }
        let mounts = Command::new(docker)
            .args([
                "inspect",
                "--format",
                "{{range .Mounts}}{{.Source}} {{end}}",
                id,
            ])
            .output()
            .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
            .unwrap_or_default();
        if mounts
            .split_whitespace()
            .any(|source| source.starts_with(&folder))
        {
            println!("Stopping Docker step {id}.");
            let _ = Command::new(docker).args(["rm", "-f", id]).status();
        }
    }
}

fn reported(issue: PipelineFailure) -> anyhow::Error {
    Reported(issue).into()
}

fn prepare_and_run(
    project: &Path,
    record: &Path,
    work: &mut Work,
    resume: bool,
    stop: &AtomicBool,
) -> Result<()> {
    let pipeline = work.pipeline();
    let terminal = std::env::var_os("SANDHILL_TERMINAL").and_then(|folder| {
        PathBuf::from(folder)
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned)
    });
    event(
        project,
        "begin",
        if resume { "resume" } else { "" },
        terminal.as_deref().unwrap_or(""),
    )?;
    let installing = work.plan.tools.state != ReadsToolsState::Ready;
    if installing {
        stage(project, PipelineStage::InstallingNextflow, "")?;
        setup(
            project,
            Setup::InstallingNextflow,
            PipelineStepState::Running,
        )?;
    }
    let tools_plan = work.plan.tools.clone();
    let _tools = NEXTFLOW
        .ensure_installed(&work.environment, record, installing, || {
            check(stop)?;
            crate::quick::reads::plan::check_disk(
                &work.environment,
                NEXTFLOW.purpose,
                crate::quick::reads::tools::Spec::needed(&tools_plan),
            )
        })
        .map_err(|error| {
            if error.is::<Stopped>() {
                return error;
            }
            reported(failure::tools(
                pipeline,
                &match NEXTFLOW.first_missing(&work.environment) {
                    Some(tool) => format!("{tool} isn't where Sandhill installed it."),
                    None => format!("sandhill-nextflow couldn't be made: {error:#}"),
                },
            ))
        })?;
    if installing {
        setup(project, Setup::InstallingNextflow, PipelineStepState::Done)?;
    }
    check(stop)?;
    let analysis = guided::read(project)?;
    if pipeline.checks_reads {
        atac::verify_checksums(work, &|| check(stop))?;
    }
    let found = plan::reviewed_sources(&analysis, record, &work.plan.reference)?;
    let (download, copy) = found.missing();
    if download + copy > 0 {
        stage(project, PipelineStage::DownloadingGenome, "")?;
        setup(
            project,
            Setup::DownloadingGenome,
            PipelineStepState::Running,
        )?;
        sources::prepare(&found, &|| check(stop), &mut |update| match update {
            Update::Download(transfer) => event(
                project,
                "download",
                &transfer.file,
                &format!("{} {}", transfer.bytes, transfer.total_bytes),
            ),
            _ => Ok(()),
        })
        .map_err(|error| {
            if error.is::<Stopped>() {
                return error;
            }
            let issue = failure::reference(pipeline, &found, &error);
            error.context(Reported(issue))
        })?;
        setup(project, Setup::DownloadingGenome, PipelineStepState::Done)?;
    }
    let _sources = sources::sources_lease(&found.release, true)?;
    if let Some(prepare) = pipeline.prepare_reference {
        prepare(project, work, &found, stop)?;
    }
    let tool = pipeline.index.tool;
    let (waiting_stage, waiting) = (pipeline.index.waiting_stage, pipeline.index.waiting);
    let mut kept_lease = None;
    let mut building = None;
    if work.star == StarUse::Build {
        let lock = match index::build_lock(pipeline, &found.release, false) {
            Ok(lock) => lock,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                stage(project, waiting_stage, "")?;
                setup(project, waiting, PipelineStepState::Running)?;
                let mut named = None;
                let lock = loop {
                    check(stop)?;
                    match index::build_lock(pipeline, &found.release, false) {
                        Ok(lock) => break lock,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                        Err(error) => return Err(error.into()),
                    }
                    // Named so the page says whose run it waits for, also
                    // after a reconnect.
                    let builder = index::builder(pipeline, &found.release).map(|b| b.name);
                    if builder.is_some() && builder != named {
                        let name = builder.clone().unwrap_or_default();
                        println!("{name}'s run is building the {tool} index; waiting for it.");
                        event(project, "star_builder", &name, "")?;
                        named = builder;
                    } else if named.is_none() && builder.is_none() {
                        named = Some(String::new());
                        println!("Another analysis is building the {tool} index; waiting for it.");
                    }
                    std::thread::sleep(Duration::from_millis(500));
                };
                setup(project, waiting, PipelineStepState::Done)?;
                lock
            }
            Err(error) => return Err(error.into()),
        };
        index::claim(&lock, project, &analysis.name)?;
        if !resume
            && index::kept(pipeline, &found.release, &found.genome, &found.annotation).is_some()
        {
            // Kept meanwhile: use it. A stopped first run keeps building
            // its own, since passing the kept one would redo every alignment.
            let folder = index::folder(pipeline, &found.release);
            kept_lease = Some(index::usage_lease(&folder, true)?);
            drop(lock);
            use_kept_index(project, work, &folder)?;
        } else {
            building = Some(lock);
        }
    } else if let StarUse::Use { folder } = &work.star {
        kept_lease = Some(index::usage_lease(Path::new(folder), true)?);
        ensure!(
            index::kept(pipeline, &found.release, &found.genome, &found.annotation).is_some(),
            "The kept {tool} index has been removed. Review this run again."
        );
    }
    let _kept_lease = kept_lease;
    run_with_reference(
        project,
        work,
        resume,
        stop,
        Some(ReferenceRun {
            sources: &found,
            building,
        }),
        &Watch::default(),
        Some(record),
    )
}

/// Reference files Sandhill prepares before Nextflow starts.
pub(super) type PrepareReference =
    fn(&Path, &mut Work, &sources::Sources, &AtomicBool) -> Result<()>;

/// nf-core/atacseq's: the filtered annotation, the problem regions, the
/// gene starts, the mitochondrial name and the effective genome size.
pub(super) fn prepare_atac_reference(
    project: &Path,
    work: &mut Work,
    sources: &sources::Sources,
    stop: &AtomicBool,
) -> Result<()> {
    let atac = work
        .plan
        .atac
        .as_mut()
        .context("The ATAC review is missing.")?;
    let before = files::atac_params(atac);
    setup(
        project,
        Setup::PreparingReference,
        PipelineStepState::Running,
    )?;
    let (used, non_n, mito) =
        crate::quick::reads::reference::atac::prepare(sources, &|| check(stop)).map_err(
            |error| {
                if error.is::<Stopped>() {
                    error
                } else {
                    let issue = failure::reference(&nf_core::ATACSEQ, sources, &error);
                    error.context(Reported(issue))
                }
            },
        )?;
    if atac.macs_gsize.is_none() {
        ensure!(
            non_n > 0,
            "The reference genome has no bases MACS3 can use."
        );
        atac.macs_gsize = Some(non_n);
    }
    atac.reference_files = used;
    atac.mito_name = mito;
    let after = files::atac_params(atac);
    let params = sandhill_proto::PIPELINE_PARAMS;
    if after != before {
        let file = work
            .plan
            .files
            .iter_mut()
            .find(|file| file.path == params)
            .context("The reviewed parameters are missing.")?;
        let path = project.join(params);
        ensure!(
            fs::read_to_string(&path)? == file.text && file.text.contains(&before),
            "params.yaml has changed since the review."
        );
        file.text = file.text.replacen(&before, &after, 1);
        crate::files::write_atomic(&path, file.text.as_bytes())?;
    }
    save_work(project, work)?;
    setup(project, Setup::PreparingReference, PipelineStepState::Done)
}

/// nf-core/chipseq's: the filtered annotation, the problem regions cut to
/// the genome's own sequences, and the effective genome size.
pub(super) fn prepare_chip_reference(
    project: &Path,
    work: &mut Work,
    sources: &sources::Sources,
    stop: &AtomicBool,
) -> Result<()> {
    prepare_cut_to_genome(
        project,
        work,
        sources,
        stop,
        crate::quick::reads::reference::atac::Flavor::Chip,
    )
}

/// nf-core/cutandrun's: the filtered annotation and the CUT&RUN suspect
/// list cut to the genome's own sequences (plan section 6).
pub(super) fn prepare_cut_reference(
    project: &Path,
    work: &mut Work,
    sources: &sources::Sources,
    stop: &AtomicBool,
) -> Result<()> {
    prepare_cut_to_genome(
        project,
        work,
        sources,
        stop,
        crate::quick::reads::reference::atac::Flavor::Cut,
    )
}

fn prepare_cut_to_genome(
    project: &Path,
    work: &mut Work,
    sources: &sources::Sources,
    stop: &AtomicBool,
    flavor: crate::quick::reads::reference::atac::Flavor,
) -> Result<()> {
    let pipeline = work.pipeline();
    let params_of: fn(&sandhill_proto::AtacReview) -> String =
        if flavor == crate::quick::reads::reference::atac::Flavor::Cut {
            files::cut_params
        } else {
            files::chip_params
        };
    let review = work
        .plan
        .atac
        .as_mut()
        .context("The ChIP-seq review is missing.")?;
    let before = params_of(review);
    setup(
        project,
        Setup::PreparingReference,
        PipelineStepState::Running,
    )?;
    let (used, non_n) =
        crate::quick::reads::reference::atac::prepare_chip(sources, &|| check(stop), flavor)
            .map_err(|error| {
                if error.is::<Stopped>() {
                    error
                } else {
                    let issue = failure::reference(pipeline, sources, &error);
                    error.context(Reported(issue))
                }
            })?;
    // SEACR uses no effective genome size: only MACS3 does, and CUT&RUN's
    // MACS2 against Input DNA (Q1229).
    let macs2 = sandhill_proto::CutCaller::of(review.samples.iter().map(|s| &s.assignment))
        == Some(sandhill_proto::CutCaller::Macs2);
    if review.macs_gsize.is_none()
        && (flavor != crate::quick::reads::reference::atac::Flavor::Cut || macs2)
    {
        ensure!(
            non_n > 0,
            "The reference genome has no bases MACS3 can use."
        );
        review.macs_gsize = Some(non_n);
    }
    review.reference_files = used;
    // A CUT&RUN or CUT&Tag spike-in's genome, fetched once from NCBI and
    // checked (plan section 5, Q976).
    if flavor == crate::quick::reads::reference::atac::Flavor::Cut
        && review
            .chip
            .as_ref()
            .is_some_and(|chip| chip.spike_in == sandhill_proto::ChipSpikeIn::EColi)
    {
        let spike =
            &crate::quick::reads::reference::spike::fetch(&sources.release, &|| check(stop))
                .map_err(|error| {
                    if error.is::<Stopped>() {
                        error
                    } else {
                        let issue = failure::reference(pipeline, sources, &error);
                        error.context(Reported(issue))
                    }
                })?;
        let mut file = crate::quick::reads::reference::spike::genome_file(&sources.release);
        file.sha256 = Some(crate::quick::guided::file_sha256(spike)?);
        review.reference_files.push(file);
    }
    let after = params_of(review);
    let params = sandhill_proto::PIPELINE_PARAMS;
    if after != before {
        let file = work
            .plan
            .files
            .iter_mut()
            .find(|file| file.path == params)
            .context("The reviewed parameters are missing.")?;
        let path = project.join(params);
        ensure!(
            fs::read_to_string(&path)? == file.text && file.text.contains(&before),
            "params.yaml has changed since the review."
        );
        file.text = file.text.replacen(&before, &after, 1);
        crate::files::write_atomic(&path, file.text.as_bytes())?;
    }
    save_work(project, work)?;
    setup(project, Setup::PreparingReference, PipelineStepState::Done)
}

/// Continue with 200 Bases (Q1008): MACS3 is told this sample's fragment
/// length in the limits file, and only its peaks are found again.
pub(crate) fn fix_fragment_length(project: &Path, sample: &str) -> Result<()> {
    let _lock = try_lock(project)?;
    let mut work = work(project)?;
    let progress = read_progress(project)?;
    ensure!(
        progress.stage == PipelineStage::Failed
            && progress.failures.iter().any(|issue| {
                issue.kind == PipelineFailureKind::FragmentLength
                    && issue.sample.as_deref() == Some(sample)
            }),
        "Continue with {} Bases after MACS3 couldn't measure {sample}'s fragment length.",
        files::FIXED_FRAGMENT
    );
    let id = work
        .samples
        .iter()
        .find(|row| row.name == sample)
        .and_then(|row| row.atac.as_ref())
        .map(sandhill_proto::AtacSample::pipeline_sample)
        .with_context(|| format!("{sample} isn't in this run."))?;
    if !work.fixed_fragment.contains(&id) {
        work.fixed_fragment.push(id);
    }
    let path = sandhill_proto::PIPELINE_LIMITS;
    let mut text = work
        .plan
        .files
        .iter()
        .find(|file| file.path == path)
        .context("The reviewed limits file is missing.")?
        .text
        .clone();
    if let Some(at) = text.find(FIXED_MARK) {
        text.truncate(at);
    }
    text.push_str(FIXED_MARK);
    text.push_str(&files::fixed_fragments(&work.fixed_fragment));
    update_approved_file(project, &mut work, path, text)
}

/// Find the Peaks Again by Sample Size (plan section 5): a CUT&RUN or
/// CUT&Tag run with *E. coli* DNA named is set to each sample's own size,
/// as if no spike-in had been named, and continued: nf-core reuses the
/// alignments and makes the tracks, peaks and counts again.
pub(crate) fn by_sample_size(project: &Path) -> Result<()> {
    let _lock = try_lock(project)?;
    let mut work = work(project)?;
    ensure!(
        work.pipeline().name == sandhill_proto::PipelineName::Cutandrun,
        "Only a CUT&RUN or CUT&Tag run is scaled by a spike-in."
    );
    let review = work
        .plan
        .atac
        .as_mut()
        .context("The CUT&RUN review is missing.")?;
    let chip = review
        .chip
        .as_mut()
        .context("The CUT&RUN choices are missing.")?;
    ensure!(
        chip.spike_in == sandhill_proto::ChipSpikeIn::EColi,
        "This run is already scaled by each sample's own size."
    );
    chip.spike_in = sandhill_proto::ChipSpikeIn::None;
    review
        .reference_files
        .retain(|file| file.label != crate::quick::reads::reference::atac::SPIKE_GENOME);
    let after = files::cut_params(review);
    let path = sandhill_proto::PIPELINE_PARAMS;
    let text = work
        .plan
        .files
        .iter()
        .find(|file| file.path == path)
        .context("The reviewed parameters are missing.")?
        .text
        .clone();
    let changed = replace_cut_settings(&text, &after)?;
    update_approved_file(project, &mut work, path, changed)?;
    crate::quick::reads::pipeline::update_record(project, |analysis| {
        if let Some(chip) = analysis
            .reads
            .as_mut()
            .and_then(|reads| reads.atac.as_mut())
            .and_then(|atac| atac.chip.as_mut())
        {
            chip.spike_in = sandhill_proto::ChipSpikeIn::None;
        }
        Ok(())
    })
}

/// nf-core/cutandrun's settings Sandhill wrote stand between the genome and
/// the index or `save_reference`: new ones take their place.
fn replace_cut_settings(text: &str, settings: &str) -> Result<String> {
    let start = text
        .find("gtf: ")
        .context("The reviewed parameters have no annotation.")?;
    let end = text
        .find("igenomes_ignore: true\n")
        .map(|at| at + "igenomes_ignore: true\n".len())
        .context("The reviewed parameters have changed.")?;
    ensure!(start < end, "The reviewed parameters have changed.");
    let mut changed = text.to_owned();
    changed.replace_range(start..end, settings);
    Ok(changed)
}

/// Where the limits file's MACS3 settings for fixed fragment lengths begin.
const FIXED_MARK: &str = "// Sandhill: fragment lengths set after MACS3 couldn't measure them.\n";

/// Switches the parameters to a STAR index another run kept meanwhile.
fn use_kept_index(project: &Path, work: &mut Work, folder: &Path) -> Result<()> {
    let pipeline = work.pipeline();
    work.star = StarUse::Use {
        folder: folder.to_string_lossy().into_owned(),
    };
    let params = sandhill_proto::PIPELINE_PARAMS;
    let file = work
        .plan
        .files
        .iter_mut()
        .find(|file| file.path == params)
        .context("The reviewed parameters are missing.")?;
    let index_line = format!(
        "{}_index: {}",
        pipeline.index.dir,
        files::yaml(&folder.join("index").to_string_lossy()),
    );
    let replacement = if pipeline.index.save_reference_always {
        format!("save_reference: true\n{index_line}")
    } else {
        index_line
    };
    file.text = file.text.replacen("save_reference: true", &replacement, 1);
    crate::files::write_atomic(&project.join(params), file.text.as_bytes())?;
    println!(
        "Using the {} index kept in {}.",
        pipeline.index.tool,
        folder.display()
    );
    save_work(project, work)
}

/// How the worker watches the work folder's disk, and which R draws the
/// Read quality figures (RNA-seq's and ATAC-seq's).
pub(crate) struct Watch {
    pub every: Duration,
    /// Tests raise the reserve; the run uses the settled one.
    pub reserve: Option<u64>,
    pub rscript: Rscript,
}

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) enum Rscript {
    /// The analysis's R, else Sandhill's counting R, else one on the server.
    Find,
    Use(PathBuf),
    None,
}

impl Default for Watch {
    fn default() -> Self {
        Self {
            every: Duration::from_secs(15),
            reserve: None,
            rscript: Rscript::Find,
        }
    }
}

pub(crate) fn rscript(project: &Path, choice: &Rscript) -> Option<PathBuf> {
    match choice {
        Rscript::Use(path) => Some(path.clone()),
        Rscript::None => None,
        Rscript::Find => crate::jobs::project_rscript(project)
            .or_else(|| {
                let rnaseq = &crate::quick::reads::tools::RNASEQ;
                let program = rnaseq
                    .prefix(&rnaseq.environment().ok()?)
                    .join("bin/Rscript");
                crate::own_env::executable(&program).then_some(program)
            })
            .or_else(|| crate::agents::find("Rscript")),
    }
}

fn spawn_lines(child: &mut Child) -> mpsc::Receiver<String> {
    let (sender, receiver) = mpsc::channel();
    let pipes: Vec<Box<dyn Read + Send>> = [
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    ]
    .into_iter()
    .flatten()
    .collect();
    for pipe in pipes {
        let sender = sender.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(pipe).lines() {
                let Ok(line) = line else { break };
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
    }
    receiver
}

fn signal(child: &Child, signal: libc::c_int) {
    // SAFETY: signalling our own child, which we haven't reaped.
    unsafe { libc::kill(child.id() as libc::pid_t, signal) };
}

#[cfg(test)]
pub(super) fn run(
    project: &Path,
    work: &mut Work,
    resume: bool,
    stop: &AtomicBool,
    found: Option<&sources::Sources>,
    watch: &Watch,
) -> Result<()> {
    run_with_reference(
        project,
        work,
        resume,
        stop,
        found.map(|sources| ReferenceRun {
            sources,
            building: None,
        }),
        watch,
        None,
    )
}

struct ReferenceRun<'a> {
    sources: &'a sources::Sources,
    building: Option<fs::File>,
}

/// Runs Nextflow through the reviewed script and follows it to the end.
fn run_with_reference(
    project: &Path,
    work: &mut Work,
    resume: bool,
    stop: &AtomicBool,
    mut reference: Option<ReferenceRun<'_>>,
    watch: &Watch,
    record: Option<&Path>,
) -> Result<()> {
    for file in &work.plan.files {
        let text = fs::read_to_string(project.join(&file.path)).unwrap_or_default();
        ensure!(
            text == file.text,
            "{} has changed since the review. Restore it, or review the full pipeline again.",
            file.path
        );
    }
    files::link_sheet(project, &work.nextflow_home)?;
    outputs::prepare_work_folder(project, &work.work_folder)?;
    super::plain_dir(&project.join("results"))?;
    super::plain_dir(&project.join(PIPELINE_RESULTS))?;
    if let Some(images) = &work.images {
        fs::create_dir_all(images)?;
    }
    stage(project, PipelineStage::Starting, "")?;
    let started = SystemTime::now();
    let mut command = Command::new("/bin/bash");
    command
        .args(["--noprofile", "--norc"])
        .arg(sandhill_proto::PIPELINE_SCRIPT)
        .current_dir(project)
        .env_remove("BASH_ENV")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let own = record.and_then(|record| apptainer_own(work, record));
    let _isolated = if let Some(record) = record.filter(|_| own.is_some()) {
        let sources = reference
            .as_ref()
            .context("No reviewed reference.")?
            .sources;
        let sandbox = super::apptainer::prepare(project, work, record, sources)?;
        sandbox.apply(&mut command)?;
        Some(sandbox)
    } else {
        if let Some(bin) = Path::new(&work.container.path)
            .parent()
            .filter(|p| p.is_absolute())
        {
            let path = std::env::join_paths(
                std::iter::once(bin.to_path_buf()).chain(
                    std::env::var_os("PATH")
                        .iter()
                        .flat_map(std::env::split_paths),
                ),
            )?;
            command.env("PATH", path);
        }
        None
    };
    if resume {
        command.arg("-resume");
    }
    let mut child = command
        .spawn()
        .context("The pipeline's script couldn't start.")?;
    let lines = spawn_lines(&mut child);
    let mut trace = TraceReader::new(
        project.join(PIPELINE_RESULTS).join("pipeline_info"),
        started,
    );
    let mut tail: VecDeque<String> = VecDeque::new();
    let mut running = false;
    let mut disk_stop: Option<u64> = None;
    let mut stopping_since: Option<Instant> = None;
    let mut last_watch = Instant::now() - Duration::from_secs(3600);
    let mut last_images = Instant::now() - Duration::from_secs(3600);
    let mut last_trace = Instant::now();
    let mut last_keep = Instant::now();
    let mut kept = None;
    let exit = loop {
        loop {
            let line = match lines.recv_timeout(Duration::from_millis(200)) {
                Ok(line) => line,
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                // Nextflow closed its output: wait a little for its exit.
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    std::thread::sleep(Duration::from_millis(50));
                    break;
                }
            };
            println!("{line}");
            if let Some(read) = events::read_log_line(&line) {
                if !running && matches!(read, LogLine::Submitted { .. } | LogLine::Cached { .. }) {
                    running = true;
                    stage(project, PipelineStage::Running, "")?;
                }
                events::record_line(project, &read)?;
            }
            tail.push_back(line);
            if tail.len() > 400 {
                tail.pop_front();
            }
            if last_trace.elapsed() >= Duration::from_secs(1) {
                break;
            }
        }
        if last_trace.elapsed() >= Duration::from_millis(500) {
            events::record_rows(project, &trace.poll())?;
            last_trace = Instant::now();
        }
        if work.pipeline().index.keep_while_running
            && last_keep.elapsed() >= Duration::from_secs(3)
            && let Some(reference) = reference
                .as_mut()
                .filter(|reference| reference.building.is_some())
        {
            last_keep = Instant::now();
            let progress = read_progress(project)?;
            let pipeline = work.pipeline();
            if let Some(task) = index_task(pipeline, &progress)
                && let Some(dir) = task.workdir.as_deref()
                && index::published(pipeline, project, &Path::new(dir).join(pipeline.index.dir))
            {
                kept = keep_index(project, work, &progress, Some(reference.sources));
                if kept.is_some() {
                    drop(reference.building.take());
                }
            }
        }
        if let Some(images) = &work.images
            && work.plan.pipeline.image_download_bytes > 0
            && last_images.elapsed() >= Duration::from_secs(10)
        {
            last_images = Instant::now();
            let (count, bytes) = images_ready(work, images);
            event(project, "images", &count.to_string(), &bytes.to_string())?;
        }
        if disk_stop.is_none() && last_watch.elapsed() >= watch.every {
            last_watch = Instant::now();
            let at = work
                .work_folder
                .ancestors()
                .find(|dir| dir.is_dir())
                .unwrap_or(project)
                .to_path_buf();
            if let Some(disk) = crate::system::disk(&at)
                && disk.available <= watch.reserve.unwrap_or_else(|| reserve(disk.total))
            {
                println!(
                    "Stopping: the disk with the work folder has {} left.",
                    crate::quick::reads::plan::size(disk.available)
                );
                disk_stop = Some(disk.available);
                let issue = failure::disk(work.pipeline(), &work.work_folder, disk.available);
                event(project, "failure", "", &serde_json::to_string(&issue)?)?;
                signal(&child, libc::SIGTERM);
                stopping_since = Some(Instant::now());
            }
        }
        if stop.load(Ordering::Relaxed) && stopping_since.is_none() {
            // The job host's hangup reached Nextflow too; this also covers a
            // stop asked of the worker alone.
            signal(&child, libc::SIGHUP);
            stopping_since = Some(Instant::now());
        }
        if let Some(since) = stopping_since
            && since.elapsed() > Duration::from_secs(120)
        {
            signal(&child, libc::SIGKILL);
        }
        if let Some(status) = child.try_wait()? {
            break status;
        }
    };
    while let Ok(line) = lines.recv_timeout(Duration::from_millis(300)) {
        println!("{line}");
        if let Some(read) = events::read_log_line(&line) {
            events::record_line(project, &read)?;
        }
        tail.push_back(line);
    }
    events::record_rows(project, &trace.poll())?;
    event(
        project,
        "nextflow_exit",
        "",
        &exit
            .code()
            .map_or_else(|| "signal".into(), |code| code.to_string()),
    )?;
    if let Ok(bytes) = crate::quick::reads::reference::bytes(&work.work_folder) {
        event(project, "work_bytes", "", &bytes.to_string())?;
    }
    let progress = read_progress(project)?;
    let found = reference.as_ref().map(|reference| reference.sources);
    let star = kept.or_else(|| keep_index(project, work, &progress, found));
    if stop.load(Ordering::Relaxed) {
        return Err(Stopped.into());
    }
    if let Some(free) = disk_stop {
        stage(
            project,
            PipelineStage::Stopped,
            &failure::disk(work.pipeline(), &work.work_folder, free).message,
        )?;
        return Ok(());
    }
    let log: String = tail.iter().map(|line| format!("{line}\n")).collect();
    if !exit.success() {
        let mut issues = failure::classify(work, &progress, &log);
        if let Some(read) = work.pipeline().after_failure {
            read(project, work, &mut issues);
        }
        for issue in &issues {
            event(project, "failure", "", &serde_json::to_string(issue)?)?;
        }
        let message = issues
            .first()
            .map(|issue| issue.message.clone())
            .unwrap_or_default();
        stage(project, PipelineStage::Failed, &message)?;
        return Ok(());
    }
    let r = match own {
        Some(own) => {
            let r = crate::own_env::prefix(&own, "r").join("bin/Rscript");
            (crate::own_env::executable(&r) && crate::own_env::inside(&own, &r)).then_some(r)
        }
        None => rscript(project, &watch.rscript),
    };
    (work.pipeline().finish)(project, work, found, star, r.as_deref())
}

/// What a finished run hands over: the sources it used, the kept index's
/// folder and the R that draws Read quality.
pub(super) type Finish =
    fn(&Path, &Work, Option<&sources::Sources>, Option<String>, Option<&Path>) -> Result<()>;

/// What a failed run still reads before it reports: Read quality so far,
/// and failures the steps' own files show.
pub(super) type AfterFailure = fn(&Path, &Work, &mut Vec<PipelineFailure>);

/// nf-core/atacseq's: Read quality so far, and samples with too few reads
/// left after trimming.
pub(super) fn atacseq_after_failure(
    project: &Path,
    work: &Work,
    issues: &mut Vec<PipelineFailure>,
) {
    if let Err(error) = super::atac_outputs::partial_quality(project, work) {
        eprintln!("Read quality couldn't be read after the run stopped: {error:#}");
    }
    for sample in work.active_samples() {
        let trimmed = super::atac_quality::trimmed_lanes(project, &sample);
        if trimmed.len() == sample.lanes.len()
            && trimmed
                .iter()
                .all(|(_, kept)| *kept < super::atac_quality::MIN_TRIMMED)
        {
            issues.push(atac::too_few_reads(&sample.name));
        }
    }
}

/// nf-core/atacseq's: the peaks, regions and counts, and Read quality.
pub(super) fn atacseq_finish(
    project: &Path,
    work: &Work,
    _found: Option<&sources::Sources>,
    star: Option<String>,
    rscript: Option<&Path>,
) -> Result<()> {
    stage(project, PipelineStage::HandingOver, "")?;
    super::atac_outputs::hand_over(project, work, star, rscript)
}

/// nf-core/chipseq's: Read quality so far, and samples with too few reads
/// left after trimming.
pub(super) fn chipseq_after_failure(
    project: &Path,
    work: &Work,
    issues: &mut Vec<PipelineFailure>,
) {
    if let Err(error) = super::chip_outputs::partial_quality(project, work) {
        eprintln!("Read quality couldn't be read after the run stopped: {error:#}");
    }
    // A step that failed for a sample with no read left after aligning:
    // its reads were too short for BWA (found in phase 0).
    for issue in issues.iter_mut() {
        let Some(sample) = issue.sample.clone() else {
            continue;
        };
        if !matches!(
            issue.kind,
            PipelineFailureKind::StepFailed | PipelineFailureKind::Other
        ) {
            continue;
        }
        let Some(row) = work.samples.iter().find(|row| row.name == sample) else {
            continue;
        };
        let Some(id) = row
            .atac
            .as_ref()
            .map(sandhill_proto::AtacSample::pipeline_sample)
        else {
            continue;
        };
        let flagstat = project.join(PIPELINE_RESULTS).join(format!(
            "bwa/merged_library/samtools_stats/{id}.mLb.clN.sorted.bam.flagstat"
        ));
        let empty = fs::read_to_string(flagstat).ok().and_then(|text| {
            text.lines()
                .find(|line| line.contains(" in total"))
                .and_then(|line| line.split_whitespace().next()?.parse::<u64>().ok())
        }) == Some(0);
        if empty {
            let length = row
                .lanes
                .iter()
                .filter_map(|lane| crate::quick::reads::check::read_length(Path::new(&lane[0])))
                .min();
            let step = issue.step.take();
            let tool = issue.tool.take();
            let log = issue.step_log.take();
            *issue = super::chip::no_reads_aligned(&sample, length);
            issue.step = step;
            issue.tool = tool;
            issue.step_log = log;
        }
    }
    for sample in work.active_samples() {
        let trimmed = super::atac_quality::trimmed_lanes(project, &sample);
        if trimmed.len() == sample.lanes.len()
            && trimmed
                .iter()
                .all(|(_, kept)| *kept < super::atac_quality::MIN_TRIMMED)
        {
            issues.push(atac::too_few_reads(&sample.name));
        }
    }
}

/// nf-core/cutandrun's: Read quality so far, and the samples with nothing
/// left after aligning and filtering, on which SEACR stopped the run.
// The hook's type takes the list itself: the other pipelines' add to it.
#[allow(clippy::ptr_arg)]
pub(super) fn cutandrun_after_failure(
    project: &Path,
    work: &Work,
    issues: &mut Vec<PipelineFailure>,
) {
    if let Err(error) = super::cutrun_outputs::partial_quality(project, work) {
        eprintln!("Read quality couldn't be read after the run stopped: {error:#}");
    }
    let empty = super::cutrun_outputs::empty_samples(project, work);
    for issue in issues.iter_mut() {
        let Some(sample) = issue.sample.clone().filter(|sample| empty.contains(sample)) else {
            continue;
        };
        if !matches!(
            issue.kind,
            PipelineFailureKind::StepFailed | PipelineFailureKind::Other
        ) {
            continue;
        }
        let step = issue.step.take();
        let tool = issue.tool.take();
        let log = issue.step_log.take();
        *issue = super::cutrun::no_fragments(&sample);
        issue.step = step;
        issue.tool = tool;
        issue.step_log = log;
    }
}

/// nf-core/cutandrun's: the merged peaks, Sandhill's count of the
/// fragments in them, the tracks with the IgG's, and Read quality.
pub(super) fn cutandrun_finish(
    project: &Path,
    work: &Work,
    _found: Option<&sources::Sources>,
    star: Option<String>,
    _rscript: Option<&Path>,
) -> Result<()> {
    stage(project, PipelineStage::HandingOver, "")?;
    super::cutrun_outputs::hand_over(project, work, star)
}

/// nf-core/chipseq's: the antibody's merged peaks and their counts, the
/// tracks with the controls', and Read quality.
pub(super) fn chipseq_finish(
    project: &Path,
    work: &Work,
    _found: Option<&sources::Sources>,
    star: Option<String>,
    _rscript: Option<&Path>,
) -> Result<()> {
    stage(project, PipelineStage::HandingOver, "")?;
    super::chip_outputs::hand_over(project, work, star)
}

/// Bytes of finished images in the images folder.
fn images_ready(work: &Work, folder: &Path) -> (usize, u64) {
    work.pipeline()
        .pin()
        .images
        .iter()
        .filter_map(|image| {
            let url = image.uri(work.container.kind);
            let meta = fs::metadata(folder.join(plan::image_file(url))).ok()?;
            Some(if url == image.singularity {
                meta.len()
            } else {
                image.bytes
            })
        })
        .fold((0, 0), |(n, bytes), size| (n + 1, bytes + size))
}

fn index_task<'a>(
    pipeline: &nf_core::Pipeline,
    progress: &'a events::Progress,
) -> Option<&'a events::Task> {
    let step = pipeline.index.step;
    progress.tasks.values().find(|task| {
        task.process.rsplit(':').next() == Some(step)
            && matches!(task.state, TaskState::Completed | TaskState::Cached)
    })
}

/// Keeps the aligner index once its step finished in this run, whatever the
/// run's end: a later analysis then saves the hour.
fn keep_index(
    project: &Path,
    work: &Work,
    progress: &events::Progress,
    found: Option<&sources::Sources>,
) -> Option<String> {
    if let StarUse::Use { folder } = &work.star {
        return Some(folder.clone());
    }
    let found = found?;
    let pipeline = work.pipeline();
    let keeping = pipeline.index.keeping;
    let tool = pipeline.index.tool;
    let built = index_task(pipeline, progress)?;
    let workdir = PathBuf::from(built.workdir.as_ref()?).join(pipeline.index.dir);
    let _ = setup(project, keeping, PipelineStepState::Running);
    println!("Keeping the {tool} index in the reference folder for later runs.");
    // Keeping finishes even after a stop: it only moves a finished index.
    // STAR's own time, from the trace; else from when it was handed out.
    let build_seconds = built
        .realtime_ms
        .map(|ms| ms.div_ceil(1000))
        .or_else(|| {
            built
                .ended_at
                .map(|end| end.saturating_sub(built.submitted_at))
        })
        .filter(|seconds| *seconds > 0);
    match index::keep(
        pipeline,
        project,
        &found.release,
        &workdir,
        &work.plan.reference.reference,
        &found.genome,
        &found.annotation,
        build_seconds,
        &|| Ok(()),
    ) {
        Ok(folder) => {
            let folder = folder.to_string_lossy().into_owned();
            let _ = event(project, "star_kept", &folder, "");
            let _ = setup(project, keeping, PipelineStepState::Done);
            Some(folder)
        }
        Err(error) => {
            eprintln!("The {tool} index wasn't kept: {error:#}");
            let _ = setup(project, keeping, PipelineStepState::Failed);
            None
        }
    }
}

/// nf-core/rnaseq's: the gene count table, and Read quality.
pub(super) fn rnaseq_finish(
    project: &Path,
    work: &Work,
    found: Option<&sources::Sources>,
    star: Option<String>,
    rscript: Option<&Path>,
) -> Result<()> {
    stage(project, PipelineStage::HandingOver, "")?;
    let present = {
        let table = project.join(PIPELINE_RESULTS).join(handover::NFCORE_COUNTS);
        fs::read_to_string(&table)
            .ok()
            .and_then(|text| text.lines().next().map(str::to_owned))
            .map(|header| {
                header
                    .split('\t')
                    .skip(2)
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .with_context(|| {
                format!(
                    "nf-core didn't write its count table ({}).",
                    handover::NFCORE_COUNTS
                )
            })?
    };
    let organism = work.plan.reference.reference.organism_name().to_owned();
    // A sample missing from nf-core's table is named, with its reason; the
    // hand-over reads these back as the samples left out.
    for sample in work
        .samples
        .iter()
        .filter(|s| !work.leave_out.contains_key(&s.name))
    {
        if present.contains(&sample.name) {
            continue;
        }
        let issue = match quality::star(project, &sample.name).and_then(|star| star.unique) {
            Some(percent) if percent < 5. => failure::low_mapping(&sample.name, percent, &organism),
            _ => failure::step_failed("TXIMETA_TXIMPORT", Some(&sample.name), None),
        };
        event(project, "failure", "", &serde_json::to_string(&issue)?)?;
    }
    let version = |name: &str| {
        work.plan
            .tools
            .packages
            .iter()
            .find(|package| package.name == name)
            .and_then(|package| package.version.clone())
            .unwrap_or_default()
    };
    handover::hand_over(project, work, &version("Nextflow"), &version("Java"), star)?;
    let annotation = found.map(|found| found.annotation_path());
    if let Err(error) = quality::measure(project, work, annotation.as_deref(), rscript) {
        eprintln!("Read quality couldn't be measured: {error:#}");
    }
    add_up_experiments(project, annotation.as_deref());
    handover::take_over(project, work)?;
    event(project, "handed_over", sandhill_proto::PIPELINE_COUNTS, "")?;
    stage(project, PipelineStage::Done, "")
}

/// Each experiment's own table, added up from its own samples' Salmon
/// results in `star_salmon/`, when the reads folder holds several
/// (`experiments::adding`), with an R that has tximport; nf-core's table of
/// all samples stays for the run's Read quality. Beside the quick count's
/// counts in use, only the way to add them up is kept, for Use These
/// Counts.
fn add_up_experiments(project: &Path, annotation: Option<&Path>) {
    use crate::quick::reads::experiments::adding;
    let result = (|| -> Result<()> {
        let analysis = guided::read(project)?;
        if !analysis.splits_experiments() {
            return Ok(());
        }
        let settings = adding::Settings {
            rscript: adding::rscript_with_tximport(project)
                .context("No R with tximport was found to add up each experiment.")?,
            annotation: annotation
                .context("The pipeline's annotation wasn't found.")?
                .to_path_buf(),
        };
        adding::save_settings(project, sandhill_proto::ReadsRoute::Pipeline, settings)?;
        if crate::quick::reads::counts::waits_beside(
            &analysis,
            sandhill_proto::ReadsRoute::Pipeline,
        ) {
            return Ok(());
        }
        println!("Adding up each experiment's counts from its own samples.");
        adding::add_up(project, sandhill_proto::ReadsRoute::Pipeline, None)?;
        // The experiments' analyses made before it ran again.
        crate::quick::reads::experiments::analyses::refresh_made(project)
    })();
    if let Err(error) = result {
        eprintln!("Each experiment's counts couldn't be added up: {error:#}");
    }
}

/// Writes the notice for Recent and the macOS notification.
fn save_notice(project: &Path) {
    let result = (|| -> Result<()> {
        let Some(folder) = std::env::var_os("SANDHILL_TERMINAL").map(PathBuf::from) else {
            return Ok(());
        };
        let Some(terminal) = folder.file_name().and_then(|name| name.to_str()) else {
            return Ok(());
        };
        let state = super::state::state(project, None, false)?;
        let analysis = guided::read(project)?;
        if let Some(notice) = super::state::notice(project, terminal, &analysis.name, &state) {
            crate::files::write_atomic(
                &folder.join(crate::quick::reads::run::OUTCOME),
                &serde_json::to_vec(&notice)?,
            )?;
        }
        Ok(())
    })();
    if let Err(error) = result {
        eprintln!("Could not save the notice for this run: {error:#}");
    }
}

#[cfg(test)]
mod sample_size_tests {
    use super::replace_cut_settings;

    #[test]
    fn the_spike_in_settings_give_way_to_each_samples_own_size() {
        let before = "input: \"/p/pipeline/samplesheet.csv\"\nfasta: \"/r/genome.fa.gz\"\ngtf: \"/r/genes.gtf.gz\"\nblacklist: \"/r/suspects.bed.gz\"\nspikein_fasta: \"/r/ecoli.fna.gz\"\nmito_name: \"chrM\"\npeakcaller: \"seacr\"\nconsensus_peak_mode: \"all\"\nnormalisation_mode: \"Spikein\"\ndump_scale_factors: true\nigenomes_ignore: true\nbowtie2: \"/r/bowtie2-2.4.4/index\"\nsave_reference: true\nmultiqc_title: \"ctcf\"\n";
        let settings = "gtf: \"/r/genes.gtf.gz\"\nblacklist: \"/r/suspects.bed.gz\"\nmito_name: \"chrM\"\npeakcaller: \"seacr\"\nconsensus_peak_mode: \"all\"\nnormalisation_mode: \"CPM\"\ndump_scale_factors: true\nigenomes_ignore: true\n";
        let after = replace_cut_settings(before, settings).unwrap();
        assert!(after.contains("normalisation_mode: \"CPM\""));
        assert!(!after.contains("spikein"));
        assert!(after.starts_with("input: \"/p/pipeline/samplesheet.csv\"\nfasta:"));
        assert!(after.ends_with(
            "bowtie2: \"/r/bowtie2-2.4.4/index\"\nsave_reference: true\nmultiqc_title: \"ctcf\"\n"
        ));
        assert!(replace_cut_settings("fasta: x\n", settings).is_err());
    }
}
