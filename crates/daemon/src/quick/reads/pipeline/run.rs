//! Approve the review, launch the job, and the worker that runs Nextflow.
//! The job runs in the user's login shell, so the container system their
//! start-up files load is found as in their Terminal. The job host signals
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
    PipelineFailure, PipelinePlan, PipelineSetupStep as Setup, PipelineStage,
    PipelineStarIndexState, PipelineStepState, ReadsToolsState, TERMINAL_JOB,
};

use super::events::{self, LogLine, TaskState, TraceReader, event, read_progress, setup, stage};
use super::{
    PIN, StarUse, TITLE, Work, failure, files, handover, index, outputs, plan, quality, reserve,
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
    let sheet = files::sheet(&samples);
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
    let star = match plan.reference.star_index.state {
        PipelineStarIndexState::Kept => StarUse::Use {
            folder: plan.reference.star_index.folder.clone(),
        },
        _ => StarUse::Build,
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
        plan,
    };
    event(project, "reset", "", "")?;
    save_work(project, &work)
}

/// The job: Sandhill's worker in the user's login shell.
pub(crate) fn launch(
    executable: &Path,
    project: &Path,
    record: &Path,
    resume: bool,
) -> Result<Launch> {
    drop(try_lock(project)?);
    ensure!(
        super::has_work(project),
        "Review the full pipeline before starting it."
    );
    let mut line = format!(
        "exec {} pipeline-worker --project {} --record {}",
        shell_quote(&executable.to_string_lossy()),
        shell_quote(&project.to_string_lossy()),
        shell_quote(&record.to_string_lossy()),
    );
    if resume {
        line.push_str(" --resume");
    }
    Ok(Launch {
        kind: TERMINAL_JOB.into(),
        title: TITLE.into(),
        program: crate::jobs::login_shell(),
        // Interactive too, as jobs are: most shells load modules only then.
        args: vec!["-l".into(), "-i".into(), "-c".into(), line],
        env: Vec::new(),
        cwd: project.to_path_buf(),
        project: Some(project.to_string_lossy().into_owned()),
        options: AgentOptions::default(),
        size: None,
        // Continue Counting uses the approved review; a generic Run Again
        // wouldn't know about it.
        job: None,
    })
}

/// Leaves a failed sample out of the sheet, for Continue Counting: the
/// other samples' finished steps are reused.
pub(crate) fn leave_out(project: &Path, sample: &str) -> Result<()> {
    let _lock = try_lock(project)?;
    let mut work = work(project)?;
    let progress = read_progress(project)?;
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
    let kept: Vec<_> = work
        .samples
        .iter()
        .filter(|s| !work.leave_out.contains_key(&s.name))
        .cloned()
        .collect();
    let text = files::sheet(&kept);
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
    let result = prepare_and_run(project, record, &mut work, resume, &STOP);
    finish(project, &work, result.as_ref().err(), &STOP);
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
    let found = plan::sources_for(&analysis, record)?;
    ensure!(
        found.release.to_string_lossy() == work.plan.reference.folder
            && work
                .plan
                .reference
                .files
                .first()
                .is_some_and(|f| f.name == found.genome.name && f.md5 == found.genome.md5)
            && work
                .plan
                .reference
                .files
                .get(1)
                .is_some_and(|f| f.name == found.annotation.name && f.md5 == found.annotation.md5),
        "The reference has changed since the review. Review the full pipeline again."
    );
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
            reported(failure::reference(
                &found.release.to_string_lossy(),
                &format!("{error:#}"),
            ))
        })?;
        setup(project, Setup::DownloadingGenome, PipelineStepState::Done)?;
    }
    let _sources = sources::sources_lease(&found.release, true)?;
    let mut held = Vec::new();
    if work.star == StarUse::Build {
        let lock = match index::build_lock(&found.release, false) {
            Ok(lock) => lock,
            Err(_) => {
                stage(project, PipelineStage::WaitingForStarIndex, "")?;
                setup(
                    project,
                    Setup::WaitingForStarIndex,
                    PipelineStepState::Running,
                )?;
                let mut named = None;
                let lock = loop {
                    check(stop)?;
                    if let Ok(lock) = index::build_lock(&found.release, false) {
                        break lock;
                    }
                    // Named so the page says whose run it waits for, also
                    // after a reconnect.
                    let builder = index::builder(&found.release).map(|b| b.name);
                    if builder.is_some() && builder != named {
                        let name = builder.clone().unwrap_or_default();
                        println!("{name}'s run is building the STAR index; waiting for it.");
                        event(project, "star_builder", &name, "")?;
                        named = builder;
                    } else if named.is_none() && builder.is_none() {
                        named = Some(String::new());
                        println!("Another analysis is building the STAR index; waiting for it.");
                    }
                    std::thread::sleep(Duration::from_millis(500));
                };
                setup(project, Setup::WaitingForStarIndex, PipelineStepState::Done)?;
                lock
            }
        };
        index::claim(&lock, project, &analysis.name)?;
        if !resume && index::kept(&found.release, &found.genome, &found.annotation).is_some() {
            // Kept meanwhile: use it. A stopped first run keeps building
            // its own, since passing the kept one would redo every alignment.
            drop(lock);
            let folder = index::folder(&found.release);
            use_kept_index(project, work, &folder)?;
            held.push(index::usage_lease(&folder, true)?);
        } else {
            held.push(lock);
        }
    } else if let StarUse::Use { folder } = &work.star {
        ensure!(
            index::kept(&found.release, &found.genome, &found.annotation).is_some(),
            "The kept STAR index has been removed. Review the full pipeline again."
        );
        held.push(index::usage_lease(Path::new(folder), true)?);
    }
    run(project, work, resume, stop, Some(&found), &Watch::default())
}

/// Switches the parameters to a STAR index another run kept meanwhile.
fn use_kept_index(project: &Path, work: &mut Work, folder: &Path) -> Result<()> {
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
        "star_index: \"{}\"",
        folder
            .join("index")
            .to_string_lossy()
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
    );
    file.text = file.text.replace("save_reference: true", &index_line);
    crate::files::write_atomic(&project.join(params), file.text.as_bytes())?;
    println!("Using the STAR index kept in {}.", folder.display());
    save_work(project, work)
}

/// How the worker watches the work folder's disk, and which R draws the
/// Read quality figures.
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

/// Runs Nextflow through the reviewed script and follows it to the end.
/// `sources` is None only in tests that bring their own tiny pipeline.
pub(super) fn run(
    project: &Path,
    work: &mut Work,
    resume: bool,
    stop: &AtomicBool,
    found: Option<&sources::Sources>,
    watch: &Watch,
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
        if let Some(images) = &work.images
            && work.plan.pipeline.image_download_bytes > 0
            && last_images.elapsed() >= Duration::from_secs(10)
        {
            last_images = Instant::now();
            let bytes = image_bytes(images);
            event(project, "images", "", &bytes.to_string())?;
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
                let issue = failure::disk(&work.work_folder, disk.available);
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
    let star = keep_star_index(project, work, &progress, found, stop);
    if stop.load(Ordering::Relaxed) {
        return Err(Stopped.into());
    }
    if let Some(free) = disk_stop {
        stage(
            project,
            PipelineStage::Stopped,
            &failure::disk(&work.work_folder, free).message,
        )?;
        return Ok(());
    }
    let log: String = tail.iter().map(|line| format!("{line}\n")).collect();
    if !exit.success() {
        let issues = failure::classify(work, &progress, &log);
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
    let r = rscript(project, &watch.rscript);
    hand_over(project, work, found, star, r.as_deref())
}

/// Bytes of finished images in the images folder.
fn image_bytes(folder: &Path) -> u64 {
    PIN.images
        .iter()
        .filter_map(|image| fs::metadata(folder.join(plan::image_file(&image.singularity))).ok())
        .map(|meta| meta.len())
        .sum()
}

/// Keeps the STAR index once its step finished in this run, whatever the
/// run's end: a later analysis then saves the hour.
fn keep_star_index(
    project: &Path,
    work: &Work,
    progress: &events::Progress,
    found: Option<&sources::Sources>,
    stop: &AtomicBool,
) -> Option<String> {
    if let StarUse::Use { folder } = &work.star {
        return Some(folder.clone());
    }
    let found = found?;
    let built = progress.tasks.values().find(|task| {
        task.process.ends_with("STAR_GENOMEGENERATE")
            && matches!(task.state, TaskState::Completed | TaskState::Cached)
    })?;
    let workdir = PathBuf::from(built.workdir.as_ref()?).join("star");
    let _ = setup(project, Setup::KeepingStarIndex, PipelineStepState::Running);
    println!("Keeping the STAR index in the reference folder for later runs.");
    // Keeping finishes even after a stop: it only moves a finished index.
    let never = AtomicBool::new(false);
    let _ = stop;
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
        project,
        &found.release,
        &workdir,
        &work.plan.reference.reference,
        &found.genome,
        &found.annotation,
        build_seconds,
        &|| check(&never),
    ) {
        Ok(folder) => {
            let folder = folder.to_string_lossy().into_owned();
            let _ = event(project, "star_kept", &folder, "");
            let _ = setup(project, Setup::KeepingStarIndex, PipelineStepState::Done);
            Some(folder)
        }
        Err(error) => {
            eprintln!("The STAR index wasn't kept: {error:#}");
            let _ = setup(project, Setup::KeepingStarIndex, PipelineStepState::Failed);
            None
        }
    }
}

fn hand_over(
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
    handover::take_over(project, work)?;
    event(project, "handed_over", sandhill_proto::PIPELINE_COUNTS, "")?;
    stage(project, PipelineStage::Done, "")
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
