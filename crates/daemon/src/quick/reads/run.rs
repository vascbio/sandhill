//! Record the approved work, run it under the job host, and read its progress
//! back from disk. A finished sample is published with its counts and digests
//! in one directory, so getting interrupted cannot mark a half sample done.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail, ensure};
use sandhill_proto::{
    AgentOptions, GuidedAnalysis, GuidedInput, GuidedInputRole, GuidedKind, GuidedLeftOut,
    GuidedStatus, GuidedStepId, READS_COUNTS, READS_SCRIPT, ReadsAction, ReadsCheckDecision,
    ReadsCheckStage, ReadsCleanupItem, ReadsCleanupPlan, ReadsFailure, ReadsFailureKind,
    ReadsIndex, ReadsNotice, ReadsNoticeKind, ReadsPlan, ReadsQuality, ReadsQuickCheck,
    ReadsReferencePlan, ReadsRunState, ReadsSampleProgress, ReadsSampleStage, ReadsStage,
    ReadsToolsPlan, ReadsToolsState, ReadsTransfer, TERMINAL_JOB, TerminalInfo,
};
use serde::{Deserialize, Serialize};

use crate::agents::shell_quote;
use crate::quick::{guided, run as quick_run};
use crate::terminal::Launch;

use super::{FileLock, Sample, cells, check, failure, plan, reference, samples, summary, tools};

mod single_cell;
pub(crate) mod stations;

pub(in crate::quick) fn finished_cell_library(project: &Path, name: &str) -> bool {
    name == super::find::sample_name(name) && single_cell::is_complete(project, name)
}

pub(super) fn cell_complete(project: &Path, sample: &str) -> bool {
    single_cell::is_complete(project, sample)
}

pub(super) fn cell_quality(
    project: &Path,
    sample: &str,
) -> Result<sandhill_proto::ReadsQualitySample> {
    single_cell::quality(project, sample)
}

pub(super) fn cell_script(
    samples: &[Sample],
    tools: &ReadsToolsPlan,
    reference: &ReadsReferencePlan,
    threads: u32,
    lists: &[sandhill_proto::ReadsBarcodeList],
) -> Result<String> {
    single_cell::script(samples, tools, reference, threads, lists)
}

pub(crate) const TITLE: &str = "Count the reads";
const CONTROL: &str = ".sandhill/reads";
const PROGRESS: &str = ".sandhill/reads/progress.tsv";
const WORK: &str = ".sandhill/reads/approved.json";
/// The quick count's Read quality, kept beside the record so it can wait
/// beside the full pipeline's and come back with Use These Counts.
pub(super) const QUALITY: &str = ".sandhill/reads/quality.json";
const SKIP: &str = ".sandhill/reads/skip-samples.txt";
const LIVE_LEAVE_OUT: &str = ".sandhill/reads/leave-out.tsv";
const OUT: &str = "results/reads";
use summary::MULTIQC;
pub(crate) const OUTCOME: &str = "reads-notice.json";
const TEMPLATE: &str = include_str!("../../../assets/quick/count-reads.sh");
static STOP: AtomicBool = AtomicBool::new(false);

#[derive(Serialize, Deserialize)]
struct Work {
    plan: ReadsPlan,
    samples: Vec<Sample>,
    environment: PathBuf,
    #[serde(default)]
    leave_out: BTreeMap<String, String>,
    #[serde(default)]
    go_on: BTreeMap<String, Vec<ReadsFailureKind>>,
}

fn work(project: &Path) -> Result<Work> {
    let text = fs::read(project.join(WORK)).context("Review the count before starting it.")?;
    let mut work: Work = serde_json::from_slice(&text)?;
    if work.plan.reference.reference.index != ReadsIndex::SingleCell {
        match fs::read_to_string(project.join(LIVE_LEAVE_OUT)) {
            Ok(choices) => work.leave_out.extend(
                choices
                    .lines()
                    .filter_map(|line| line.split_once('\t'))
                    .map(|(sample, reason)| (sample.to_owned(), reason.to_owned())),
            ),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(work)
}

pub(super) fn approved_plan(project: &Path) -> Result<Option<ReadsPlan>> {
    has_work(project)
        .then(|| work(project).map(|work| work.plan))
        .transpose()
}

pub(crate) fn has_work(project: &Path) -> bool {
    project.join(WORK).is_file()
}

pub(super) fn reference_fixed(project: &Path) -> Result<bool> {
    Ok(has_work(project)
        && work(project)?
            .samples
            .iter()
            .any(|sample| complete(project, &sample.name)))
}

pub(crate) fn approved_reference(project: &Path) -> Option<sandhill_proto::ReadsReferenceUsed> {
    work(project).ok().map(|work| work.plan.reference.reference)
}

pub(super) fn plain_dir(path: &Path) -> Result<()> {
    if path.symlink_metadata().is_err() {
        match fs::create_dir(path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
    }
    ensure!(
        path.symlink_metadata()?.is_dir(),
        "{} is not an analysis folder.",
        path.display()
    );
    Ok(())
}

pub(crate) fn try_project_lock(project: &Path) -> Result<FileLock> {
    ensure!(
        project.join(".sandhill").symlink_metadata()?.is_dir(),
        "The analysis record folder has moved."
    );
    let path = project.join(".sandhill/.count-reads.lock");
    let file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    file.try_lock()
        .context("This analysis is already counting reads.")?;
    Ok(FileLock(file))
}

pub(crate) fn approve(project: &Path, plan: ReadsPlan) -> Result<()> {
    let _lease = try_project_lock(project)?;
    let _record = guided::record_lock(project)?;
    let analysis = guided::read(project)?;
    let samples = samples(project, &analysis)?;
    let previous = has_work(project).then(|| work(project)).transpose()?;
    if let Some(previous) = &previous {
        let counted = previous
            .samples
            .iter()
            .any(|sample| complete(project, &sample.name));
        ensure!(
            previous.samples.len() == samples.len()
                && previous
                    .samples
                    .iter()
                    .zip(&samples)
                    .all(|(before, after)| {
                        let mut remembered = before.clone();
                        if remembered.kit.is_none() && complete(project, &before.name) {
                            remembered.kit = after.kit;
                        }
                        remembered == *after
                    })
                && (previous.plan.options == plan.options
                    || !counted && plan.reference.reference.index == ReadsIndex::Small)
                && (previous.plan.reference.reference == plan.reference.reference || !counted),
            "Keep the original samples, settings and reference when continuing this count."
        );
    }
    plain_dir(&project.join(CONTROL))?;
    plain_dir(&project.join("results"))?;
    plain_dir(&project.join(OUT))?;
    if analysis.language == sandhill_proto::GuidedLanguage::R {
        quick_run::write_templates(project)?;
    }
    crate::files::write_atomic(&project.join(READS_SCRIPT), plan.script.as_bytes())?;
    let (leave_out, go_on) = previous
        .filter(|previous| previous.plan.reference.reference == plan.reference.reference)
        .map(|previous| (previous.leave_out, previous.go_on))
        .unwrap_or_default();
    let work = Work {
        plan,
        samples,
        environment: tools::environment()?,
        leave_out,
        go_on,
    };
    save_work(project, &work)
}

fn save_work(project: &Path, work: &Work) -> Result<()> {
    crate::files::write_atomic(&project.join(WORK), &serde_json::to_vec_pretty(work)?)
}

pub(super) fn can_edit_selection(project: &Path) -> Result<bool> {
    let progress = read_progress(project)?;
    Ok(!reference_fixed(project)?
        && (progress.quick.stage == ReadsCheckStage::Paused
            || (progress.stage == ReadsStage::Failed
                && progress
                    .failures
                    .iter()
                    .any(|issue| issue.kind == ReadsFailureKind::ReferenceInput))))
}

pub(super) fn reset_selection(project: &Path) -> Result<()> {
    event(project, "reset", "", "")?;
    fs::remove_file(project.join(WORK))?;
    if project.join(SKIP).is_file() {
        fs::remove_file(project.join(SKIP))?;
    }
    if project.join(LIVE_LEAVE_OUT).is_file() {
        fs::remove_file(project.join(LIVE_LEAVE_OUT))?;
    }
    Ok(())
}

/// Returns whether all of the paused samples have been decided.
pub(crate) fn resolve_check(
    project: &Path,
    name: &str,
    decision: ReadsCheckDecision,
) -> Result<bool> {
    let _lease = try_project_lock(project)?;
    let mut work = work(project)?;
    let progress = read_progress(project)?;
    ensure!(
        progress.quick.stage == ReadsCheckStage::Paused,
        "The quick check isn't waiting for an answer."
    );
    let problems = unresolved(&work, &progress.quick);
    let sample: Vec<_> = problems
        .iter()
        .filter(|p| p.sample.as_deref() == Some(name))
        .collect();
    ensure!(
        !sample.is_empty(),
        "Choose a sample that the quick check flagged."
    );
    match decision {
        ReadsCheckDecision::LeaveOut => {
            ensure!(
                work.samples
                    .iter()
                    .filter(|s| !work.leave_out.contains_key(&s.name))
                    .count()
                    > 1,
                "Keep at least one sample to count."
            );
            work.leave_out
                .insert(name.into(), sample[0].message.clone());
        }
        ReadsCheckDecision::GoOn => {
            ensure!(
                sample
                    .iter()
                    .all(|problem| problem.actions.contains(&ReadsAction::GoOn)),
                "Choose the right files or leave this sample out."
            );
            let acknowledged = work.go_on.entry(name.into()).or_default();
            acknowledged.extend(sample.iter().map(|p| p.kind));
        }
    }
    save_work(project, &work)?;
    Ok(unresolved(&work, &progress.quick).is_empty())
}

fn unresolved(work: &Work, check: &ReadsQuickCheck) -> Vec<ReadsFailure> {
    check
        .problems
        .iter()
        .filter(|problem| {
            problem.sample.as_ref().is_some_and(|name| {
                !work.leave_out.contains_key(name)
                    && !work
                        .go_on
                        .get(name)
                        .is_some_and(|kinds| kinds.contains(&problem.kind))
            })
        })
        .cloned()
        .collect()
}

pub(crate) fn launch(executable: &Path, project: &Path, record: &Path) -> Result<Launch> {
    let _lease = try_project_lock(project)?;
    let mut work = work(project)?;
    check_salmon_version(project, &work)?;
    upgrade_script(project, &mut work)?;
    Ok(Launch {
        kind: TERMINAL_JOB.into(),
        title: TITLE.into(),
        program: executable.to_path_buf(),
        args: vec![
            "reads-worker".into(),
            "--project".into(),
            project.to_string_lossy().into_owned(),
            "--record".into(),
            record.to_string_lossy().into_owned(),
        ],
        env: Vec::new(),
        cwd: project.to_path_buf(),
        project: Some(project.to_string_lossy().into_owned()),
        options: AgentOptions::default(),
        size: None,
        // Continue uses the original review and checks the state of this
        // analysis. Generic Run Again doesn't know about that review.
        job: None,
    })
}

fn changed_salmon(project: &Path, work: &Work) -> Option<ReadsFailure> {
    let reference = &work.plan.reference.reference;
    if reference.index == ReadsIndex::SingleCell {
        return None;
    }
    let pinned = tools::salmon_version();
    if reference.salmon_version == pinned {
        return None;
    }
    let (advice, actions) = if work
        .samples
        .iter()
        .any(|sample| complete(project, &sample.name))
    {
        (
            "Start a new count to use this version and keep the counts already made.",
            &[][..],
        )
    } else {
        (
            "Choose Review Count to set up the tools and rebuild the index.",
            &[ReadsAction::Run][..],
        )
    };
    Some(failure::issue(
        ReadsFailureKind::Other,
        None,
        None,
        format!(
            "This count was set up for Salmon {}. Sandhill now uses Salmon {pinned}.",
            reference.salmon_version
        ),
        advice,
        actions,
    ))
}

fn check_salmon_version(project: &Path, work: &Work) -> Result<()> {
    if let Some(issue) = changed_salmon(project, work) {
        return Err(failure::Reported(issue).into());
    }
    Ok(())
}

pub(crate) fn leave_out_failed(project: &Path, name: &str) -> Result<()> {
    let _lease = try_project_lock(project)?;
    let mut work = work(project)?;
    let progress = read_progress(project)?;
    ensure!(
        progress.partial
            && progress.stage == ReadsStage::Failed
            && (project.join(READS_COUNTS).is_file()
                || work.plan.reference.reference.index == ReadsIndex::SingleCell
                    && work.samples.iter().any(|s| complete(project, &s.name))),
        "There are no partial counts to keep."
    );
    let failure = progress
        .failures
        .iter()
        .find(|failure| {
            failure.sample.as_deref() == Some(name)
                && failure.actions.contains(&ReadsAction::LeaveOut)
        })
        .context("Choose a sample that failed.")?;
    ensure!(
        work.samples.iter().any(|sample| sample.name == name) && !complete(project, name),
        "Choose an unfinished sample."
    );
    work.leave_out
        .insert(name.to_owned(), failure.message.clone());
    save_work(project, &work)?;
    if guided::read(project)?.kind == GuidedKind::SingleCell {
        record_left_out(project, &work, &progress)?;
    } else {
        hand_over(project)?;
    }
    if work
        .samples
        .iter()
        .all(|s| work.leave_out.contains_key(&s.name) || complete(project, &s.name))
    {
        stage(project, "done", "")?;
    }
    Ok(())
}

pub(crate) fn leave_out_running(project: &Path, name: &str) -> Result<()> {
    // The worker takes the same lock to close the sample list before tximport.
    let _record = guided::record_lock(project)?;
    let mut work = work(project)?;
    let mut progress = read_progress(project)?;
    ensure!(
        work.plan.reference.reference.index != ReadsIndex::SingleCell && progress.can_leave_out(),
        "Wait for counting to finish before leaving a sample out."
    );
    ensure!(
        work.samples.iter().any(|sample| sample.name == name),
        "Choose a sample to leave out."
    );
    if work.leave_out.contains_key(name) {
        return Ok(());
    }
    ensure!(
        work.samples
            .iter()
            .filter(|s| !work.leave_out.contains_key(&s.name))
            .count()
            > 1,
        "Keep at least one sample to count."
    );
    let analysis = guided::read(project)?;
    classify_samples(project, &analysis, &mut progress);
    let reason = progress
        .failures
        .iter()
        .find(|issue| issue.sample.as_deref() == Some(name) && issue.kind != ReadsFailureKind::Disk)
        .map_or("Left out while counting.", |issue| issue.message.as_str());
    work.leave_out.insert(name.to_owned(), reason.to_owned());
    let mut choices = String::new();
    for (sample, reason) in &work.leave_out {
        writeln!(
            choices,
            "{sample}\t{}",
            reason.replace(['\t', '\r', '\n'], " ")
        )?;
    }
    crate::files::write_atomic(&project.join(LIVE_LEAVE_OUT), choices.as_bytes())?;
    Ok(())
}

fn upgrade_script(project: &Path, work: &mut Work) -> Result<()> {
    let old = &work.plan.script;
    let revised = if work.plan.reference.reference.index == ReadsIndex::SingleCell {
        single_cell::script(
            &work.samples,
            &work.plan.tools,
            &work.plan.reference,
            work.plan.cores_to_use,
            &work.plan.barcode_lists,
        )?
    } else {
        if old.contains("leave_out=.sandhill/reads/leave-out.tsv") {
            return Ok(());
        }
        let reserve = old
            .lines()
            .find_map(|line| line.strip_prefix("reserve=")?.parse().ok())
            .context("The reviewed script is missing its disk space check.")?;
        script(
            &work.samples,
            &guided::read(project)?,
            &work.plan.tools,
            &work.plan.reference,
            work.plan.cores_to_use,
            work.plan.options.keep_trimmed,
            reserve,
        )?
    };
    if revised == *old {
        return Ok(());
    }
    ensure!(
        fs::read_to_string(project.join(READS_SCRIPT))? == *old,
        "The reviewed script has changed. Restore it before continuing."
    );
    work.plan.script = revised;
    crate::files::write_atomic(&project.join(READS_SCRIPT), work.plan.script.as_bytes())?;
    save_work(project, work)
}

pub(super) fn script(
    samples: &[Sample],
    analysis: &GuidedAnalysis,
    tools: &ReadsToolsPlan,
    reference: &ReadsReferencePlan,
    threads: u32,
    keep: bool,
    reserve: u64,
) -> Result<String> {
    let (_, index) = reference::parts(&reference.reference)?;
    let annotation = reference::analysis_annotation(reference)?;
    let bin = Path::new(&tools.folder).join("bin");
    let mut settings = String::new();
    for (var, path) in [
        ("fastp", bin.join("fastp")),
        ("salmon", bin.join("salmon")),
        ("multiqc", bin.join("multiqc")),
        ("rscript", bin.join("Rscript")),
        ("index", index.join("index")),
        ("annotation", annotation),
    ] {
        writeln!(settings, "{var}={}", shell_quote(&path.to_string_lossy()))?;
    }
    let fastp_threads = threads.min(16);
    let keep = if keep { "yes" } else { "no" };
    writeln!(
        settings,
        "threads={threads}\nfastp_threads={fastp_threads}\nkeep_trimmed={keep}\nreserve={reserve}"
    )?;
    let mut calls = String::new();
    let incoming: HashMap<_, _> = analysis
        .inputs
        .iter()
        .map(|file| (file.file.as_str(), file.bytes.unwrap_or(0)))
        .collect();
    let names = samples
        .iter()
        .map(|sample| shell_quote(&sample.name))
        .collect::<Vec<_>>()
        .join(" ");
    writeln!(calls, "sample_names=({names})\ncount_samples() {{")?;
    for sample in samples {
        let mut bytes = 0_u64;
        let inputs = sample
            .lanes
            .iter()
            .flatten()
            .map(|file| {
                bytes = bytes.saturating_add(incoming[file.as_str()]);
                shell_quote(file)
            })
            .collect::<Vec<_>>()
            .join(" ");
        let size = plan::trimmed_room(bytes);
        let layout = if sample.lanes[0].len() == 2 {
            "paired"
        } else {
            "single"
        };
        writeln!(
            calls,
            "    count_sample {} {size} {layout} {inputs}",
            shell_quote(&sample.name)
        )?;
    }
    writeln!(calls, "}}")?;
    // Replace both markers against the original template, so a path
    // containing the other marker is never interpreted as template text.
    let (head, tail) = TEMPLATE
        .split_once("# SANDHILL_SETTINGS")
        .expect("script settings");
    let (middle, end) = tail
        .split_once("# SANDHILL_SAMPLES")
        .expect("script samples");
    Ok(format!("{head}{settings}{middle}{calls}{end}"))
}

extern "C" fn stopping(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}

pub(super) fn check_stop() -> Result<()> {
    if STOP.load(Ordering::Relaxed) {
        bail!("Counting stopped.");
    }
    Ok(())
}

fn stage(project: &Path, name: &str, message: &str) -> Result<()> {
    event(project, "stage", name, message)
}

fn event(project: &Path, kind: &str, first: &str, second: &str) -> Result<()> {
    let mut file = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(project.join(PROGRESS))?;
    let line = format!(
        "{}\t{kind}\t{}\t{}\n",
        now(),
        first.replace(['\n', '\r', '\t'], " "),
        second.replace(['\n', '\r', '\t'], " ")
    );
    file.write_all(line.as_bytes())?;
    Ok(())
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// Run from the job host, which sends Stop to our process group. The handler
/// lets us record the stop and recover temporary files after the tool exits.
#[doc(hidden)]
pub fn worker(project: &Path, record: &Path) -> Result<()> {
    // SAFETY: the handler sets a lock-free flag and captures no state.
    unsafe {
        for signal in [libc::SIGHUP, libc::SIGTERM, libc::SIGINT] {
            libc::signal(signal, stopping as *const () as libc::sighandler_t);
        }
    }
    let _lease = try_project_lock(project)?;
    let work = work(project)?;
    let result = run_worker(project, record, &work);
    if STOP.load(Ordering::Relaxed) {
        let _ = reference::clean_stopped(&work.plan.reference);
        let _ = discard_active_sample(project);
        let _ = stage(project, "stopped", "Finished samples are kept.");
        save_notice(project);
        // The job host reports the same stopped exit as for other jobs.
        unsafe {
            libc::signal(libc::SIGHUP, libc::SIG_DFL);
            libc::raise(libc::SIGHUP);
        }
    } else if let Err(error) = &result {
        let _ = finish_failure(project, &work, error);
    }
    save_notice(project);
    result
}

fn finish_failure(project: &Path, work: &Work, error: &anyhow::Error) -> Result<()> {
    if let Some(partial) = error.downcast_ref::<failure::Partial>() {
        let units = if work.plan.reference.reference.index == ReadsIndex::SingleCell {
            "libraries"
        } else {
            "samples"
        };
        return stage(
            project,
            "partial",
            &format!(
                "{} of {} {units} counted.",
                partial.completed, partial.total
            ),
        );
    }
    let progress = read_progress(project)?;
    let issue = error
        .downcast_ref::<failure::Reported>()
        .map(|e| e.0.clone())
        .unwrap_or_else(|| worker_failure(work, &progress, error));
    let issue = if work.plan.reference.reference.index == ReadsIndex::SingleCell {
        issue
    } else {
        failure::bulk_words(issue)
    };
    report_failure(project, &issue)?;
    stage(project, "failed", &issue.message)
}

fn run_worker(project: &Path, record: &Path, work: &Work) -> Result<()> {
    let terminal = std::env::var_os("SANDHILL_TERMINAL").and_then(|folder| {
        PathBuf::from(folder)
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned)
    });
    event(project, "begin", "", terminal.as_deref().unwrap_or(""))?;
    check_salmon_version(project, work)?;
    let approved_tools = &work.plan.tools;
    let reference = &work.plan.reference;
    let single_cell = reference.reference.index == ReadsIndex::SingleCell;
    let tools = tools::for_reads(single_cell);
    stage(project, "installing_tools", "")?;
    let _tools = tools
        .ensure_installed(
            &work.environment,
            record,
            approved_tools.state != ReadsToolsState::Ready,
            || {
                check_stop()?;
                let now = tools.plan(&work.environment);
                ensure!(
                    now.download_bytes <= approved_tools.download_bytes
                        && now.installed_bytes <= approved_tools.installed_bytes
                        && (now.state != ReadsToolsState::NeedsRepair
                            || approved_tools.state == ReadsToolsState::NeedsRepair),
                    "The tools have changed. Review the setup again."
                );
                plan::check_disk(
                    &work.environment,
                    "Read-counting tools",
                    approved_tools
                        .installed_bytes
                        .saturating_mul(2)
                        .saturating_add(approved_tools.download_bytes),
                )?;
                Ok(())
            },
        )
        .map_err(|error| {
            if approved_tools.state == ReadsToolsState::Ready
                && let Some(tool) = tools.first_missing(&work.environment)
            {
                return failure::Reported(failure::missing_tool(tool)).into();
            }
            error
        })?;
    check_stop()?;
    let salmon = Path::new(&approved_tools.folder).join(if single_cell {
        "bin/simpleaf"
    } else {
        "bin/salmon"
    });
    stage(project, "waiting_for_reference", "")?;
    let _reference = reference::prepare_approved(
        reference,
        &salmon,
        work.plan.cores_to_use,
        &check_stop,
        |update| match update {
            reference::Update::Waiting => stage(project, "waiting_for_reference", ""),
            reference::Update::Download(transfer) => event(
                project,
                "download",
                &transfer.file,
                &format!("{} {}", transfer.bytes, transfer.total_bytes),
            ),
            reference::Update::Building => stage(project, "building_index", ""),
        },
    )?;
    run_prepared(project, work, &salmon)
}

fn run_prepared(project: &Path, work: &Work, salmon: &Path) -> Result<()> {
    {
        let _record = guided::record_lock(project)?;
        let mut analysis = guided::read(project)?;
        let reads = analysis
            .reads
            .as_mut()
            .context("This analysis doesn't start from FASTQ.")?;
        reads.reference = Some(work.plan.reference.reference.clone());
        reads.tools = tools::versions(&work.plan.tools);
        guided::save_record(project, &analysis)?;
    }
    check_stop()?;
    for dir in [
        project.join(OUT).join("samples"),
        project.join(OUT).join("work"),
        project.join(OUT).join("logs"),
    ] {
        plain_dir(&dir)?;
    }
    ensure!(
        fs::read_to_string(project.join(READS_SCRIPT))? == work.plan.script,
        "The reviewed script has changed. Restore it before continuing."
    );
    if work.plan.reference.reference.index == ReadsIndex::SingleCell {
        return single_cell::run(project, work, salmon);
    }
    if !quick_check(project, work, salmon, None)? {
        return Ok(());
    }
    let script = |phase| {
        let mut command = Command::new("/bin/bash");
        command
            .args(["--noprofile", "--norc", READS_SCRIPT, phase])
            .env_remove("BASH_ENV")
            .current_dir(project);
        command
    };
    let mut child = script("--samples-only").spawn()?;
    let mut tracked = HashMap::new();
    let samples_exit = loop {
        if let Some(exit) = child.try_wait()? {
            break exit;
        }
        if let Err(error) = sync_completed(project, &work.samples, &mut tracked, false) {
            eprintln!("Could not record a completed sample yet: {error:#}");
        }
        std::thread::sleep(Duration::from_millis(300));
    };
    check_stop()?;
    let work = {
        let _record = guided::record_lock(project)?;
        event(project, "sample_loop_end", "", "")?;
        if samples_exit.success() {
            stage(project, "adding_up_counts", "")?;
        }
        self::work(project)?
    };
    let exit = if samples_exit.success() {
        check_stop()?;
        script("--finish").status()?
    } else {
        samples_exit
    };
    let mut progress = read_progress(project)?;
    let analysis = guided::read(project)?;
    let reported = progress.failures.len();
    classify_samples(project, &analysis, &mut progress);
    for issue in &progress.failures[reported..] {
        report_failure(project, issue)?;
    }
    let summed = progress.summed && project.join(READS_COUNTS).is_file();
    sync_completed(project, &work.samples, &mut tracked, summed)?;
    check_stop()?;
    if summed {
        if let Err(error) = measure_quality(project, Some(&work)) {
            eprintln!("Read quality could not be recorded: {error:#}");
        }
        add_up_experiments(project, &work);
        hand_over(project)?;
    }
    check_stop()?;
    let total = work
        .samples
        .iter()
        .filter(|sample| !work.leave_out.contains_key(&sample.name))
        .count();
    script_result(
        exit,
        &progress,
        tracked
            .keys()
            .filter(|name| !work.leave_out.contains_key(*name))
            .count(),
        total,
        project,
    )?;
    stage(project, "done", "")
}

fn script_result(
    exit: ExitStatus,
    progress: &Progress,
    count: usize,
    total: usize,
    project: &Path,
) -> Result<()> {
    if !exit.success() {
        let issue = progress
            .failures
            .iter()
            .find(|issue| {
                issue.sample.is_none() || count == 0 || issue.kind == ReadsFailureKind::Disk
            })
            .cloned()
            .unwrap_or_else(|| {
                let log = match progress.stage {
                    ReadsStage::AddingUpCounts => {
                        failure::log_tail(&project.join("results/reads/logs/tximport.log"))
                    }
                    ReadsStage::MakingReport => {
                        failure::log_tail(&project.join("results/reads/logs/multiqc.log"))
                    }
                    _ => String::new(),
                };
                if let Some((tool, 126 | 127)) = progress.tool_exits.get("") {
                    return failure::missing_tool(tool);
                }
                failure::classify(progress.stage, None, None, &log, exit.code() == Some(137))
            });
        return Err(failure::Reported(issue).into());
    }
    ensure!(
        progress.report_ready,
        "Counting ended before MultiQC finished the report."
    );
    if count != total {
        return Err(failure::Partial {
            completed: count,
            total,
        }
        .into());
    }
    Ok(())
}

fn report_failure(project: &Path, issue: &ReadsFailure) -> Result<()> {
    event(project, "failure", "", &serde_json::to_string(issue)?)
}

fn worker_failure(work: &Work, progress: &Progress, error: &anyhow::Error) -> ReadsFailure {
    let mut raw = format!("{error:#}");
    if let Some(folder) = std::env::var_os("SANDHILL_TERMINAL").map(PathBuf::from) {
        let (start, end) = crate::terminal::log::bounds(&folder);
        if let Ok((_, bytes)) =
            crate::terminal::log::read(&folder, end.saturating_sub(32 * 1024).max(start), end)
        {
            raw.push('\n');
            raw.push_str(&String::from_utf8_lossy(&bytes));
        }
    }
    if progress.stage == ReadsStage::InstallingTools
        && raw.contains("Review the tools again before installing")
    {
        return failure::issue(
            ReadsFailureKind::MissingTool,
            None,
            None,
            "The installed read-counting tools have changed.",
            "Check and repair sandhill-rnaseq, then continue counting.",
            &[ReadsAction::RepairTools, ReadsAction::Continue],
        );
    }
    if progress.stage == ReadsStage::WaitingForReference
        || (progress.stage == ReadsStage::BuildingIndex
            && (raw.contains("Permission denied") || raw.contains("No space left")))
    {
        return failure::reference_folder(
            &work.plan.reference.reference.folder,
            "Check that the folder is still available and has room for the reference.",
        );
    }
    let issue = failure::classify(progress.stage, None, None, &raw, false);
    if work.plan.reference.reference.index == ReadsIndex::SingleCell {
        match (progress.stage, issue.kind) {
            (ReadsStage::BuildingIndex, ReadsFailureKind::Memory) => {
                return reference::cells::memory_failure();
            }
            (ReadsStage::MakingReport, ReadsFailureKind::Multiqc) => {
                return failure::issue(
                    ReadsFailureKind::RStopped,
                    None,
                    None,
                    "Read quality could not be made. The cell counts are ready.",
                    "Continue counting to try Read quality again.",
                    &[ReadsAction::Continue],
                );
            }
            _ => {}
        }
    }
    issue
}

pub(super) fn destination(project: &Path, name: &str) -> PathBuf {
    project.join(OUT).join("samples").join(name)
}

/// A quick count that finished with these samples, its table and its Read
/// quality, as its worker leaves them (for the full pipeline's checks).
#[cfg(test)]
pub(crate) fn finish_for_tests(
    project: &Path,
    names: &[&str],
    table: &str,
    quality: &ReadsQuality,
) {
    plain_dir(&project.join(CONTROL)).unwrap();
    for name in names {
        let at = destination(project, name);
        fs::create_dir_all(at.join("salmon")).unwrap();
        fs::write(
            at.join("salmon/quant.sf"),
            "Name\tLength\tEffectiveLength\tTPM\tNumReads\n",
        )
        .unwrap();
        fs::write(at.join("hashes.tsv"), "").unwrap();
        fs::write(at.join("complete"), "").unwrap();
    }
    fs::write(project.join(READS_COUNTS), table).unwrap();
    crate::files::write_atomic(
        &project.join(QUALITY),
        &serde_json::to_vec(quality).unwrap(),
    )
    .unwrap();
    event(project, "begin", "", "").unwrap();
    event(project, "stage", "", "adding_up_counts").unwrap();
    event(project, "stage", "", "making_report").unwrap();
    event(project, "stage", "", "report_ready").unwrap();
    stage(project, "done", "").unwrap();
}

pub(super) fn complete(project: &Path, sample: &str) -> bool {
    let at = destination(project, sample);
    (at.join("complete").is_file()
        && at.join("salmon/quant.sf").is_file()
        && at.join("hashes.tsv").is_file())
        || single_cell::is_complete(project, sample)
}

fn sources(analysis: &GuidedAnalysis) -> HashMap<&str, &str> {
    analysis
        .inputs
        .iter()
        .filter(|input| input.role == GuidedInputRole::Fastq)
        .map(|input| (input.file.as_str(), input.source.as_str()))
        .collect()
}

fn quick_check(
    project: &Path,
    work: &Work,
    salmon: &Path,
    cell_probe: Option<&cells::kit::Probe<'_>>,
) -> Result<bool> {
    let analysis = guided::read(project)?;
    let (_, index) = reference::parts(&work.plan.reference.reference)?;
    let probe = check::Probe {
        project,
        salmon,
        index: &index.join("index"),
        threads: work.plan.cores_to_use,
        sources: sources(&analysis),
    };
    let lists = check::checksum_lists(&probe.sources);
    let mut checksums = check::Checksums::read(lists, &probe.sources);
    event(project, "check", "", "checking")?;
    let mut checked = Vec::new();
    let mut problems = Vec::new();
    let mut skip: Vec<_> = work.leave_out.keys().cloned().collect();
    let mut completed_libraries = Vec::new();
    for sample in &work.samples {
        if work.leave_out.contains_key(&sample.name) {
            continue;
        }
        if complete(project, &sample.name) {
            if let Some(code) =
                summary::salmon_info(&destination(project, &sample.name).join("salmon"))
                    .library_type()
            {
                completed_libraries.push((sample.name.clone(), code));
            }
            continue;
        }
        check_stop()?;
        event(project, "check_sample", &sample.name, "")?;
        if cell_probe.is_some() {
            println!("Checking the first 100,000 read pairs of {}.", sample.name);
        } else {
            println!("Checking the first million reads of {}.", sample.name);
        }
        let at = project.join(OUT).join("work").join(&sample.name);
        plain_dir(&at)?;
        let scratch = tempfile::tempdir_in(&at)?;
        let result = checksums
            .verify(project, sample, &probe.sources, &check_stop)
            .and_then(|()| match cell_probe {
                Some(cell) => cell.sample(sample, scratch.path(), &probe.sources, &check_stop),
                None => probe
                    .sample(sample, scratch.path(), &check_stop)
                    .map(|result| (result, None)),
            });
        drop(scratch);
        let _ = fs::remove_dir(&at);
        match result {
            Ok((result, problem)) => {
                problems.extend(problem);
                event(
                    project,
                    "checked_sample",
                    "",
                    &serde_json::to_string(&result)?,
                )?;
                checked.push(result);
            }
            Err(error) => {
                let Some(mut issue) = error
                    .downcast_ref::<failure::Reported>()
                    .map(|err| err.0.clone())
                else {
                    return Err(error);
                };
                if cell_probe.is_none() {
                    issue = failure::bulk_words(issue);
                }
                match issue.kind {
                    ReadsFailureKind::PairMismatch => problems.push(issue),
                    ReadsFailureKind::Disk
                    | ReadsFailureKind::Memory
                    | ReadsFailureKind::MissingTool => return Err(error),
                    _ => {
                        event(
                            project,
                            "sample",
                            &sample.name,
                            &format!("failed:{}", issue.message),
                        )?;
                        report_failure(project, &issue)?;
                        eprintln!("{}: {}", sample.name, issue.message);
                        skip.push(sample.name.clone());
                    }
                }
            }
        }
    }
    event(
        project,
        "checksums",
        "",
        &serde_json::to_string(&checksums.lists)?,
    )?;
    if cell_probe.is_some() {
        let existing: std::collections::HashSet<_> = problems
            .iter()
            .filter_map(|issue| issue.sample.clone())
            .collect();
        let qualified: Vec<_> = checked
            .into_iter()
            .filter(|row| !existing.contains(&row.sample))
            .collect();
        for mut issue in check::warnings(&qualified, &[], &work.plan.reference.reference) {
            issue.advice =
                "Check the organism and whether this is a gene expression library.".into();
            problems.push(issue);
        }
        problems.extend(cells::kit::mixed(&qualified));
    } else {
        // Each sample against its own experiment's samples, when the
        // folder holds several.
        let experiments = analysis
            .reads
            .as_ref()
            .map(|reads| super::experiments::of_samples(&reads.selection))
            .unwrap_or_default();
        problems.extend(check::warnings_within(
            &checked,
            &completed_libraries,
            &experiments,
            &work.plan.reference.reference,
        ));
    }
    let pending = unresolved(
        work,
        &ReadsQuickCheck {
            problems,
            ..ReadsQuickCheck::default()
        },
    );
    for issue in &pending {
        event(project, "check_problem", "", &serde_json::to_string(issue)?)?;
        println!("{}", issue.message);
    }
    if !pending.is_empty() {
        event(project, "check", "", "paused")?;
        stage(
            project,
            "stopped",
            "Stopped after the quick check, before the long run.",
        )?;
        return Ok(false);
    }
    crate::files::write_atomic(
        &project.join(SKIP),
        skip.iter()
            .map(|name| format!("{name}\n"))
            .collect::<String>()
            .as_bytes(),
    )?;
    event(project, "check", "", "checked")?;
    Ok(true)
}

fn classify_samples(project: &Path, analysis: &GuidedAnalysis, progress: &mut Progress) {
    let sources = sources(analysis);
    for (name, (stage, detail)) in &progress.samples {
        if *stage != ReadsSampleStage::Failed
            || *name != super::find::sample_name(name)
            || progress
                .failures
                .iter()
                .any(|issue| issue.sample.as_deref() == Some(name))
        {
            continue;
        }
        let file = progress
            .failed_files
            .get(name)
            .map(|by_link| sources.get(by_link.as_str()).copied().unwrap_or(by_link));
        let mut text = detail.clone().unwrap_or_default();
        let mut killed = false;
        let mut named_tool = None;
        if let Some((tool, code)) = progress.tool_exits.get(name)
            && matches!(tool.as_str(), "Salmon" | "fastp")
        {
            if matches!(*code, 126 | 127) {
                named_tool = Some(failure::missing_tool(tool));
            }
            let log = project
                .join(OUT)
                .join("logs")
                .join(format!("{name}.{}.log", tool.to_ascii_lowercase()));
            text.push('\n');
            text.push_str(&failure::log_tail(&log));
            killed = *code == 137;
        }
        let mut issue = named_tool.unwrap_or_else(|| {
            if text.contains("0 fragments mapped")
                && let Some(reference) = analysis
                    .reads
                    .as_ref()
                    .and_then(|reads| reads.reference.as_ref())
            {
                let mut low = failure::low_mapping(name, 0., reference);
                low.actions = vec![ReadsAction::ChangeOrganism, ReadsAction::LeaveOut];
                low.advice = "Check the organism in Your reads or leave this sample out.".into();
                return low;
            }
            failure::classify(ReadsStage::CountingSamples, Some(name), file, &text, killed)
        });
        issue.sample = Some(name.clone());
        progress.failures.push(failure::bulk_words(issue));
    }
}

/// Samples left out by the person or by a failure, with the reason.
fn left_out(
    project: &Path,
    leave_out: &BTreeMap<String, String>,
    progress: &Progress,
) -> Vec<GuidedLeftOut> {
    let mut left_out = leave_out.clone();
    for issue in &progress.failures {
        if let Some(sample) = &issue.sample
            && !complete(project, sample)
        {
            left_out
                .entry(sample.clone())
                .or_insert_with(|| issue.message.clone());
        }
    }
    left_out
        .into_iter()
        .map(|(sample, reason)| GuidedLeftOut { sample, reason })
        .collect()
}

/// Single-cell counting's left-out samples, on Count the reads. (A bulk
/// count's go with its hand-over.)
fn record_left_out(project: &Path, work: &Work, progress: &Progress) -> Result<()> {
    let _record = guided::record_lock(project)?;
    let mut analysis = guided::read(project)?;
    if let Some(step) = analysis
        .steps
        .iter_mut()
        .find(|step| step.id == GuidedStepId::CountReads)
    {
        step.left_out = left_out(project, &work.leave_out, progress);
        if !step.left_out.is_empty() {
            step.status = GuidedStatus::Warning;
        }
    }
    guided::save_record(project, &analysis)
}

/// Single-cell counting's Read quality, measured and recorded at once: it
/// has one way of counting, so nothing waits beside it.
fn record_read_quality(project: &Path, work: Option<&Work>) -> Result<ReadsQuality> {
    let quality = measure_quality(project, work)?;
    let _record = guided::record_lock(project)?;
    let mut analysis = guided::read(project)?;
    summary::record(&mut analysis, &quality)?;
    guided::save_record(project, &analysis)?;
    Ok(quality)
}

/// The quick count's table is made: its run added up the counts. Records
/// made before the full pipeline have it as their `counts` input.
fn counted(project: &Path, analysis: &GuidedAnalysis, progress: &Progress) -> bool {
    project.join(READS_COUNTS).is_file()
        && (analysis
            .inputs
            .iter()
            .any(|input| input.role.is_counts() && input.file == READS_COUNTS)
            || progress.summed)
}

/// The quick count's measurements, as last saved.
fn saved_quality(project: &Path, analysis: &GuidedAnalysis) -> Option<ReadsQuality> {
    fs::read(project.join(QUALITY))
        .ok()
        .and_then(|text| serde_json::from_slice(&text).ok())
        .or_else(|| {
            // Made before the full pipeline, or single-cell: only the
            // record has them.
            (analysis.kind == GuidedKind::SingleCell
                || analysis.reads_counts() == Some(READS_COUNTS))
            .then(|| summary::saved(analysis))
            .flatten()
        })
}

/// The annotation the quick count added its transcripts up with.
pub(crate) fn annotation(project: &Path) -> Option<PathBuf> {
    let work = work(project).ok()?;
    reference::analysis_annotation(&work.plan.reference).ok()
}

/// Keeps the quick count's measurements beside the record before Use These
/// Counts replaces Read quality's step with the other way's.
pub(crate) fn keep_quality(project: &Path) -> Result<()> {
    if project.join(QUALITY).is_file() {
        return Ok(());
    }
    let analysis = guided::read(project)?;
    if analysis.reads_counts() == Some(READS_COUNTS)
        && let Some(quality) = summary::saved(&analysis)
    {
        crate::files::write_atomic(
            &project.join(QUALITY),
            &serde_json::to_vec_pretty(&quality)?,
        )?;
    }
    Ok(())
}

/// What the quick count hands to the analysis, from its own files: its
/// table, Count the reads' step and its Read quality.
pub(crate) fn handed(project: &Path) -> Result<Option<super::counts::Handed>> {
    let analysis = guided::read(project)?;
    let progress = read_progress(project)?;
    if !counted(project, &analysis, &progress) {
        return Ok(None);
    }
    let work = has_work(project).then(|| work(project)).transpose()?;
    let names: Vec<String> = match &work {
        Some(work) => work.samples.iter().map(|s| s.name.clone()).collect(),
        None => samples(project, &analysis)?
            .into_iter()
            .map(|s| s.name)
            .collect(),
    };
    let leave_out = work.map(|work| work.leave_out).unwrap_or_default();
    let done = names
        .iter()
        .filter(|name| !leave_out.contains_key(*name) && complete(project, name))
        .count();
    let left_out = left_out(project, &leave_out, &progress);
    let mut quality = saved_quality(project, &analysis);
    if let Some(quality) = &mut quality {
        quality.multiqc_report = quality
            .multiqc_report
            .take()
            .filter(|file| project.join(file).is_file());
    }
    Ok(Some(super::counts::Handed {
        route: sandhill_proto::ReadsRoute::Quick,
        status: if done == names.len() && left_out.is_empty() {
            GuidedStatus::Done
        } else {
            GuidedStatus::Warning
        },
        sentence: format!("{done} of {} samples counted.", names.len()),
        outputs: [
            READS_COUNTS,
            "results/reads/gene_tpm.tsv",
            "results/reads/gene_lengths.tsv",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect(),
        left_out,
        quality,
        multiqc: project.join(MULTIQC).is_file().then(|| MULTIQC.into()),
    }))
}

/// Hands the table to the analysis: the first count becomes its counts; a
/// count made beside the full pipeline's waits for Use These Counts.
pub(crate) fn hand_over(project: &Path) -> Result<()> {
    let Some(handed) = handed(project)? else {
        return Ok(());
    };
    let _record = guided::record_lock(project)?;
    let mut analysis = guided::read(project)?;
    if super::counts::waits_beside(&analysis, sandhill_proto::ReadsRoute::Quick) {
        return Ok(());
    }
    super::counts::apply(project, &mut analysis, &handed)?;
    guided::save_record(project, &analysis)
}

/// Each experiment's own table, added up from its own samples, when the
/// reads folder holds several (`experiments::adding`); the run's table of
/// all samples stays for its Read quality. Beside the full pipeline's
/// counts in use, only the way to add them up is kept, for Use These
/// Counts.
fn add_up_experiments(project: &Path, work: &Work) {
    let result = (|| -> Result<()> {
        let analysis = guided::read(project)?;
        if !analysis.splits_experiments() {
            return Ok(());
        }
        let settings = super::experiments::adding::Settings {
            rscript: Path::new(&work.plan.tools.folder).join("bin/Rscript"),
            annotation: reference::analysis_annotation(&work.plan.reference)?,
        };
        super::experiments::adding::save_settings(
            project,
            sandhill_proto::ReadsRoute::Quick,
            settings,
        )?;
        if super::counts::waits_beside(&analysis, sandhill_proto::ReadsRoute::Quick) {
            return Ok(());
        }
        println!("Adding up each experiment's counts from its own samples.");
        super::experiments::adding::add_up(project, sandhill_proto::ReadsRoute::Quick, None)?;
        // The experiments' analyses made before it counted again.
        super::experiments::analyses::refresh_made(project)
    })();
    if let Err(error) = result {
        eprintln!("Each experiment's counts couldn't be added up: {error:#}");
    }
}

/// Measures Read quality and saves it beside the record.
fn measure_quality(project: &Path, work: Option<&Work>) -> Result<ReadsQuality> {
    let analysis = guided::read(project)?;
    let mut samples = samples(project, &analysis)?;
    if analysis.kind == GuidedKind::BulkRnaseq
        && let Some(work) = work
    {
        samples.retain(|sample| !work.leave_out.contains_key(&sample.name));
    }
    let annotation =
        work.and_then(|work| reference::analysis_annotation(&work.plan.reference).ok());
    let rscript = work
        .map(|work| Path::new(&work.plan.tools.folder).join("bin/Rscript"))
        .filter(|path| crate::own_env::executable(path));
    let quality = if analysis.kind == GuidedKind::SingleCell {
        cells::quality::measure(project, &samples, rscript.as_deref())?
    } else {
        summary::measure(project, &samples, annotation.as_deref(), rscript.as_deref())?
    };
    crate::files::write_atomic(
        &project.join(QUALITY),
        &serde_json::to_vec_pretty(&quality)?,
    )?;
    Ok(quality)
}

/// The quick count's Read quality once its table is made, in use or
/// waiting beside the full pipeline's.
pub(crate) fn read_quality(project: &Path) -> Result<Option<ReadsQuality>> {
    let analysis = guided::read(project)?;
    let made = if analysis.kind == GuidedKind::SingleCell {
        analysis.reads.is_some()
            && analysis.inputs.iter().any(|input| {
                input.role == GuidedInputRole::CellRanger && project.join(&input.file).is_dir()
            })
    } else {
        counted(project, &analysis, &read_progress(project)?)
    };
    if !made {
        return Ok(None);
    }
    if let Some(mut quality) = saved_quality(project, &analysis) {
        quality.multiqc_report = quality
            .multiqc_report
            .filter(|file| project.join(file).is_file());
        return Ok(Some(quality));
    }
    // A phase 1 analysis already has the tool measurements. Catch it up
    // without recounting and without waiting for any live counting job.
    let Ok(_lease) = try_project_lock(project) else {
        return Ok(None);
    };
    let work = work(project).ok();
    let quality = measure_quality(project, work.as_ref())?;
    let _record = guided::record_lock(project)?;
    let mut analysis = guided::read(project)?;
    if analysis.kind == GuidedKind::SingleCell || analysis.reads_counts() == Some(READS_COUNTS) {
        summary::record(&mut analysis, &quality)?;
        guided::save_record(project, &analysis)?;
    }
    Ok(Some(quality))
}

type RecordedReads = HashMap<String, Vec<(String, String, u64)>>;

/// Records each finished sample's read checksums; a single-cell count also
/// records its matrices (`summed` once counting has finished). A bulk
/// count's table is handed over by [`hand_over`].
fn sync_completed(
    project: &Path,
    samples: &[Sample],
    tracked: &mut RecordedReads,
    summed: bool,
) -> Result<()> {
    let mut changed = false;
    for sample in samples {
        if tracked.contains_key(&sample.name) || !complete(project, &sample.name) {
            continue;
        }
        let at = if single_cell::is_complete(project, &sample.name) {
            single_cell::path(project, &sample.name)
        } else {
            destination(project, &sample.name)
        };
        let text = fs::read_to_string(at.join("hashes.tsv"))?;
        let files = sample.lanes.iter().flatten();
        let mut digests = Vec::new();
        for (expected, line) in files.zip(text.lines()) {
            let mut fields = line.split('\t');
            let (Some(digest), Some(file), Some(Ok(bytes))) = (
                fields.next(),
                fields.next(),
                fields.next().map(str::parse::<u64>),
            ) else {
                bail!("A read checksum is incomplete.");
            };
            ensure!(
                expected == file
                    && digest.len() == 64
                    && digest.bytes().all(|b| b.is_ascii_hexdigit()),
                "A read checksum does not match its sample."
            );
            digests.push((file.to_owned(), digest.to_owned(), bytes));
        }
        ensure!(
            digests.len() == sample.lanes.iter().map(Vec::len).sum::<usize>(),
            "A finished sample is missing a read checksum."
        );
        tracked.insert(sample.name.clone(), digests);
        changed = true;
    }
    if !changed && !summed {
        return Ok(());
    }
    let _lock = guided::record_lock(project)?;
    let mut analysis = guided::read(project)?;
    // Single-cell libraries may already be recorded one by one. Their
    // joined matrices are published only at the end of the count.
    if !changed && analysis.kind != GuidedKind::SingleCell {
        return Ok(());
    }
    let by_file: HashMap<_, _> = tracked
        .values()
        .flatten()
        .map(|(file, digest, bytes)| (file, (digest, bytes)))
        .collect();
    for input in &mut analysis.inputs {
        if let Some((digest, bytes)) = by_file.get(&input.file) {
            input.sha256.clone_from(*digest);
            input.bytes = Some(**bytes);
        }
    }
    if analysis.kind == GuidedKind::SingleCell {
        sync_cells(project, samples, tracked, summed, &mut analysis)?;
    }
    guided::save_record(project, &analysis)
}

fn sync_cells(
    project: &Path,
    samples: &[Sample],
    tracked: &RecordedReads,
    finished: bool,
    analysis: &mut GuidedAnalysis,
) -> Result<()> {
    use crate::quick::cell_ranger;
    let mut outputs = Vec::new();
    for library in samples
        .iter()
        .filter(|library| tracked.contains_key(&library.name))
    {
        if let Some(selected) = analysis.reads.as_mut().and_then(|reads| {
            reads
                .selection
                .samples
                .iter_mut()
                .find(|row| row.name == library.name)
        }) && selected.kit.is_none()
        {
            selected.kit = single_cell::quality(project, &library.name)?
                .cells
                .map(|metrics| metrics.kit);
        }
    }
    let mut changed = false;
    for (name, group) in cells::joined::groups(samples) {
        let counted: Vec<_> = group
            .iter()
            .enumerate()
            .filter_map(|(i, &library)| {
                tracked
                    .contains_key(&library.name)
                    .then_some((i + 1, library))
            })
            .collect();
        if counted.is_empty() {
            continue;
        }
        let folder = if group.len() == 1 && group[0].name == name {
            single_cell::path(project, name)
        } else if finished {
            cells::joined::publish(project, name, &counted, &check_stop)?
        } else {
            continue;
        };
        let folder = folder
            .strip_prefix(project)?
            .to_str()
            .context("Invalid sample path.")?;
        let file = format!("{folder}/{}", cells::matrix::FILTERED);
        outputs.extend(
            [cells::matrix::FILTERED, cells::matrix::RAW]
                .map(|matrix| format!("{folder}/{matrix}/matrix.mtx.gz")),
        );
        if analysis.inputs.iter().any(|input| input.file == file) {
            continue;
        }
        let matrix = project.join(&file);
        let parts =
            cell_ranger::matrix_files(&matrix).context("The filtered counts are incomplete.")?;
        analysis.inputs.retain(|input| {
            input.role != GuidedInputRole::CellRanger || input.sample.as_deref() != Some(name)
        });
        analysis.inputs.push(GuidedInput {
            role: GuidedInputRole::CellRanger,
            source: file.clone(),
            file,
            bytes: Some(reference::bytes(&matrix)?),
            sha256: cell_ranger::matrix_sha256(&matrix, Some(parts))?,
            downloaded: None,
            sample: Some(name.to_owned()),
        });
        changed = true;
    }
    if changed {
        for step in analysis.steps.iter_mut().skip(3) {
            if step.status != GuidedStatus::NotRun {
                step.status = GuidedStatus::OutOfDate;
            }
        }
    }
    if finished
        && let Some(step) = analysis
            .steps
            .iter_mut()
            .find(|step| step.id == GuidedStepId::CountReads)
    {
        step.status = if tracked.len() == samples.len() {
            GuidedStatus::Done
        } else {
            GuidedStatus::Warning
        };
        step.sentence = Some(format!(
            "{} of {} libraries counted.",
            tracked.len(),
            samples.len()
        ));
        step.outputs = outputs;
    }
    Ok(())
}

#[derive(Default)]
struct Progress {
    stage: ReadsStage,
    started_at: Option<u64>,
    ended_at: Option<u64>,
    last_at: Option<u64>,
    counting_started_at: Option<u64>,
    counting_ended_at: Option<u64>,
    earlier_counting_seconds: u64,
    accepts_leave_out: bool,
    terminal: Option<String>,
    samples: BTreeMap<String, (ReadsSampleStage, Option<String>)>,
    transfer: Option<ReadsTransfer>,
    message: String,
    summed: bool,
    report_ready: bool,
    partial: bool,
    quick: ReadsQuickCheck,
    failures: Vec<ReadsFailure>,
    failed_files: HashMap<String, String>,
    tool_exits: HashMap<String, (String, i32)>,
}

impl Progress {
    fn can_leave_out(&self) -> bool {
        self.accepts_leave_out && self.stage == ReadsStage::CountingSamples
    }

    fn counting_seconds(&self, end: u64) -> u64 {
        self.counting_started_at.map_or(0, |start| {
            self.counting_ended_at.unwrap_or(end).saturating_sub(start)
        })
    }
}

fn read_progress(project: &Path) -> Result<Progress> {
    let mut state = Progress::default();
    let text = match fs::read_to_string(project.join(PROGRESS)) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(state),
        Err(error) => return Err(error.into()),
    };
    for line in text
        .split_inclusive('\n')
        .filter(|line| line.ends_with('\n'))
    {
        let mut fields = line.trim_end_matches('\n').splitn(4, '\t');
        let (Some(Ok(at)), Some(kind), Some(first), Some(second)) = (
            fields.next().map(str::parse::<u64>),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            continue;
        };
        match kind {
            "reset" => state = Progress::default(),
            "begin" => {
                let earlier_counting_seconds = state
                    .earlier_counting_seconds
                    .saturating_add(state.counting_seconds(state.last_at.unwrap_or(at)));
                state = Progress {
                    started_at: Some(at),
                    stage: ReadsStage::WaitingForReference,
                    terminal: (!second.is_empty()).then(|| second.to_owned()),
                    earlier_counting_seconds,
                    ..Progress::default()
                };
            }
            "check" => {
                state.quick.stage = match second {
                    "checking" => ReadsCheckStage::Checking,
                    "paused" => ReadsCheckStage::Paused,
                    "checked" => ReadsCheckStage::Checked,
                    _ => continue,
                };
                if state.quick.stage == ReadsCheckStage::Checking {
                    state.stage = ReadsStage::CountingSamples;
                }
                state.quick.sample = None;
            }
            "check_sample" => state.quick.sample = Some(first.to_owned()),
            "sample_loop_end" => {
                state.accepts_leave_out = false;
                state.counting_ended_at.get_or_insert(at);
            }
            "checked_sample" => {
                if let Ok(sample) = serde_json::from_str(second) {
                    state.quick.samples.push(sample);
                }
            }
            "check_problem" => {
                if let Ok(problem) = serde_json::from_str(second) {
                    state.quick.problems.push(problem);
                }
            }
            "checksums" => {
                if let Ok(checksums) = serde_json::from_str(second) {
                    state.quick.checksums = checksums;
                }
            }
            "failed_file" => {
                state.failed_files.insert(first.into(), second.into());
            }
            "tool_exit" => {
                if let Some((tool, code)) = second.split_once(' ')
                    && let Ok(code) = code.parse()
                {
                    state.tool_exits.insert(first.into(), (tool.into(), code));
                }
            }
            "failure" => {
                if let Ok(issue) = serde_json::from_str(second)
                    && !state.failures.contains(&issue)
                {
                    state.failures.push(issue);
                }
            }
            "space" => {
                if let Some((free, need)) = second.split_once(' ') {
                    state.failures.push(failure::disk(
                        Some(first),
                        free.parse().ok(),
                        need.parse().ok(),
                    ));
                }
            }
            "sample" => {
                let (stage, message) = second.split_once(':').unwrap_or((second, ""));
                let stage = match stage {
                    "trimming" => ReadsSampleStage::Trimming,
                    "counting" => ReadsSampleStage::Counting,
                    "finding_cells" => ReadsSampleStage::FindingCells,
                    "done" => ReadsSampleStage::Done,
                    "failed" => ReadsSampleStage::Failed,
                    _ => continue,
                };
                state.samples.insert(
                    first.to_owned(),
                    (stage, (!message.is_empty()).then(|| message.to_owned())),
                );
            }
            "download" => {
                if let Some((bytes, total)) = second.split_once(' ')
                    && let (Ok(bytes), Ok(total_bytes)) = (bytes.parse(), total.parse())
                {
                    state.stage = ReadsStage::DownloadingReference;
                    state.transfer = Some(ReadsTransfer {
                        file: first.into(),
                        bytes,
                        total_bytes,
                    });
                }
            }
            "stage" => {
                // The script uses column three for its stage; the worker
                // uses it for a stage and column four for a message.
                let (name, message) = if first.is_empty() {
                    (second, "")
                } else {
                    (first, second)
                };
                state.stage = match name {
                    "installing_tools" => ReadsStage::InstallingTools,
                    "waiting_for_reference" => ReadsStage::WaitingForReference,
                    "building_index" => ReadsStage::BuildingIndex,
                    "counting_samples" => {
                        state.counting_started_at.get_or_insert(at);
                        state.accepts_leave_out = message == "live_leave_out";
                        ReadsStage::CountingSamples
                    }
                    "adding_up_counts" => {
                        state.counting_ended_at.get_or_insert(at);
                        ReadsStage::AddingUpCounts
                    }
                    "making_report" => {
                        state.summed = true;
                        ReadsStage::MakingReport
                    }
                    "report_ready" => {
                        state.report_ready = true;
                        ReadsStage::MakingReport
                    }
                    "done" => ReadsStage::Done,
                    "stopped" => ReadsStage::Stopped,
                    "partial" => {
                        state.partial = true;
                        ReadsStage::Failed
                    }
                    "failed" | "no_counts" | "no_space" => ReadsStage::Failed,
                    _ => continue,
                };
                state.transfer = None;
                state.message = match name {
                    "no_counts" => "No sample finished counting.".into(),
                    "no_space" => {
                        "There is too little space on the analysis disk for the next sample.".into()
                    }
                    "counting_samples" if state.accepts_leave_out => String::new(),
                    _ => message.into(),
                };
                if matches!(
                    state.stage,
                    ReadsStage::Done | ReadsStage::Stopped | ReadsStage::Failed
                ) {
                    state.ended_at = Some(at);
                    state.counting_ended_at.get_or_insert(at);
                }
            }
            _ => {}
        }
        state.last_at = Some(at);
    }
    Ok(state)
}

pub(crate) fn state(project: &Path, terminal: Option<&TerminalInfo>) -> Result<ReadsRunState> {
    let analysis = guided::read(project)?;
    // An experiment's analysis made from a run: its counting is the run's.
    if let Some(counted_in) = analysis
        .reads
        .as_ref()
        .and_then(|reads| reads.counted_in.as_deref())
    {
        return super::experiments::analyses::made_state(project, &analysis, counted_in);
    }
    let single_cell = analysis.kind == GuidedKind::SingleCell;
    let mut progress = read_progress(project)?;
    let counts = counted(project, &analysis, &progress);
    let running = terminal.is_some_and(|job| job.running);
    let work = has_work(project).then(|| work(project)).transpose()?;
    if let Some(job) = terminal.filter(|job| job.running)
        && progress.terminal.as_ref().map_or_else(
            || {
                progress
                    .started_at
                    .is_none_or(|at| job.started_ms / 1000 > at as i64)
            },
            |id| *id != job.id,
        )
    {
        progress = Progress {
            started_at: u64::try_from(job.started_ms / 1000).ok(),
            stage: ReadsStage::WaitingForReference,
            ..Progress::default()
        };
    } else if (progress.started_at.is_some() || work.is_some() && terminal.is_some())
        && !running
        && !matches!(
            progress.stage,
            ReadsStage::Done | ReadsStage::Stopped | ReadsStage::Failed
        )
    {
        progress.stage = ReadsStage::Stopped;
        if progress.started_at.is_none() {
            progress.message = "Counting stopped before it started.".into();
        }
    }
    if let Some(work) = &work
        && progress.quick.stage == ReadsCheckStage::Paused
    {
        progress.quick.problems = unresolved(work, &progress.quick);
    }
    if progress.started_at.is_none() {
        let sources = sources(&analysis);
        progress.quick.checksums =
            check::Checksums::read(check::checksum_lists(&sources), &sources).lists;
    }
    if !single_cell {
        classify_samples(project, &analysis, &mut progress);
        for issue in progress
            .failures
            .iter_mut()
            .chain(&mut progress.quick.problems)
        {
            *issue = failure::bulk_words(issue.clone());
        }
    }
    let mut elapsed_sum = 0_u64;
    let mut completed = 0;
    let mut rows = Vec::new();
    for sample in samples(project, &analysis)? {
        if work
            .as_ref()
            .is_some_and(|work| work.leave_out.contains_key(&sample.name))
        {
            continue;
        }
        let at = if single_cell {
            single_cell::path(project, &sample.name)
        } else {
            destination(project, &sample.name)
        };
        let mut cell_quality = None;
        let (mut stage, message) = progress.samples.remove(&sample.name).unwrap_or_default();
        let info = if complete(project, &sample.name) {
            elapsed_sum += fs::read_to_string(at.join("complete"))
                .ok()
                .and_then(|t| t.trim().parse::<u64>().ok())
                .unwrap_or(0);
            completed += 1;
            stage = ReadsSampleStage::Done;
            if single_cell {
                cell_quality = single_cell::quality(project, &sample.name).ok();
                None
            } else {
                Some(summary::salmon_info(&at.join("salmon")))
            }
        } else {
            if !running
                && matches!(
                    stage,
                    ReadsSampleStage::Trimming
                        | ReadsSampleStage::Counting
                        | ReadsSampleStage::FindingCells
                )
            {
                stage = ReadsSampleStage::Waiting;
            }
            None
        };
        let issue = progress
            .failures
            .iter()
            .find(|issue| issue.sample.as_deref() == Some(&sample.name));
        rows.push(ReadsSampleProgress {
            stage,
            message: issue.map(|issue| issue.message.clone()).or(message),
            name: sample.name,
            reads: cell_quality
                .as_ref()
                .and_then(|row| row.reads)
                .or_else(|| info.as_ref().and_then(|meta| meta.num_processed)),
            percent_counted: cell_quality
                .as_ref()
                .and_then(|row| row.percent_counted)
                .or_else(|| info.as_ref().and_then(|meta| meta.percent_mapped)),
            library_type: info.as_ref().and_then(|meta| meta.library_type()),
            cells: cell_quality.and_then(|row| row.cells),
        });
    }
    if progress.stage == ReadsStage::Stopped && progress.message.is_empty() {
        let restarted = progress
            .started_at
            .zip(crate::system::boot_time())
            .is_some_and(|(start, boot)| boot > start);
        let issue = failure::restarted(completed, rows.len(), restarted);
        let issue = if single_cell {
            issue
        } else {
            failure::bulk_words(issue)
        };
        progress.message = issue.message.clone();
        progress.failures.push(issue);
    }
    let changed_salmon = if !running && progress.stage != ReadsStage::Done {
        work.as_ref().and_then(|work| changed_salmon(project, work))
    } else {
        None
    };
    let needs_new_review = changed_salmon.is_some();
    if let Some(issue) = changed_salmon {
        progress.stage = ReadsStage::Failed;
        if progress.quick.stage == ReadsCheckStage::Paused {
            progress.quick.stage = ReadsCheckStage::Waiting;
        }
        progress.message = issue.message.clone();
        progress.failures.insert(0, issue);
    }
    let duration = terminal.and_then(|job| {
        job.exit
            .as_ref()
            .and_then(|exit| u64::try_from(exit.ended_ms / 1000).ok())
    });
    let end = progress.ended_at.or(duration).unwrap_or_else(|| {
        if running || single_cell {
            now()
        } else {
            progress.last_at.unwrap_or(0)
        }
    });
    let elapsed_seconds = if !single_cell
        && (progress.counting_started_at.is_some() || progress.earlier_counting_seconds > 0)
    {
        let count = progress.counting_seconds(end);
        if progress.stage == ReadsStage::Done || progress.partial {
            count.saturating_add(progress.earlier_counting_seconds)
        } else {
            count
        }
    } else {
        progress.started_at.map_or(0, |at| end.saturating_sub(at))
    };
    let remaining = rows.len().saturating_sub(completed);
    let estimates = (running
        && progress.quick.stage != ReadsCheckStage::Checking
        && remaining > 0
        && completed > 0)
        .then(|| elapsed_sum.saturating_mul(remaining as u64) / completed as u64);
    let cells_ready = single_cell
        && analysis.steps.iter().any(|step| {
            step.id == GuidedStepId::CountReads
                && matches!(step.status, GuidedStatus::Done | GuidedStatus::Warning)
        });
    if cells_ready && work.is_none() && completed > 0 {
        progress.stage = ReadsStage::Done;
    }
    let assignment_samples = if cells_ready {
        analysis
            .inputs
            .iter()
            .filter(|input| input.role == GuidedInputRole::CellRanger)
            .filter_map(|input| input.sample.clone())
            .collect()
    } else if single_cell {
        let active: std::collections::HashSet<_> =
            rows.iter().map(|row| row.name.as_str()).collect();
        let mut seen = std::collections::HashSet::new();
        analysis
            .reads
            .iter()
            .flat_map(|reads| &reads.selection.samples)
            .filter(|row| row.included && active.contains(row.name.as_str()))
            .filter_map(|row| {
                let name = row.sample_name();
                seen.insert(name).then(|| name.to_owned())
            })
            .collect()
    } else if counts {
        let mut header = String::new();
        let _ = std::io::BufRead::read_line(
            &mut std::io::BufReader::new(File::open(project.join(READS_COUNTS))?),
            &mut header,
        )?;
        header
            .trim_end_matches(['\n', '\r'])
            .split('\t')
            .skip(2)
            .map(str::to_owned)
            .collect()
    } else {
        rows.iter().map(|row| row.name.clone()).collect()
    };
    let can_continue = !running
        && !needs_new_review
        && work.is_some()
        && progress.stage != ReadsStage::Done
        && (progress.quick.stage != ReadsCheckStage::Paused || progress.quick.problems.is_empty());
    let can_leave_out = !single_cell && running && progress.can_leave_out() && rows.len() > 1;
    Ok(ReadsRunState {
        single_cell,
        stage: progress.stage,
        terminal: terminal.map(|job| job.id.clone()),
        started_at: progress.started_at,
        elapsed_seconds,
        estimated_remaining_seconds: estimates,
        completed_samples: completed,
        samples: rows,
        transfer: progress.transfer,
        message: (!progress.message.is_empty()).then_some(progress.message),
        counts: counts.then(|| READS_COUNTS.into()),
        counts_in_use: counts && analysis.reads_counts() == Some(READS_COUNTS),
        multiqc_report: (counts && project.join(MULTIQC).is_file()).then(|| MULTIQC.into()),
        can_continue,
        temporary_bytes: work
            .as_ref()
            .filter(|_| !running)
            .and_then(|work| cleanup_plan(project, work).ok())
            .map_or(0, |plan| plan.bytes),
        quick_check: progress.quick,
        failures: progress.failures,
        assignment_samples,
        assignments_wait_for_counts: !counts && !cells_ready,
        partial: progress.partial && progress.stage == ReadsStage::Failed,
        can_leave_out,
        experiments: if analysis.splits_experiments() {
            analysis
                .reads
                .as_ref()
                .map_or(0, |reads| reads.selection.experiments().len())
        } else {
            0
        },
        counted_in: None,
        run_folder: None,
        made: if analysis.splits_experiments() {
            super::experiments::analyses::made_count(&analysis)
        } else {
            0
        },
        left_out: work
            .iter()
            .flat_map(|work| &work.leave_out)
            .map(|(sample, reason)| GuidedLeftOut {
                sample: sample.clone(),
                reason: reason.clone(),
            })
            .collect(),
    })
}

pub(crate) fn plan_cleanup(project: &Path) -> Result<ReadsCleanupPlan> {
    let _lease = try_project_lock(project)?;
    cleanup_plan(project, &work(project)?)
}

fn cleanup_plan(project: &Path, work: &Work) -> Result<ReadsCleanupPlan> {
    let mut items = Vec::new();
    let project = project.canonicalize()?;
    let parent = project.join(OUT).join("work");
    if parent.canonicalize().is_ok_and(|path| path == parent) {
        for sample in &work.samples {
            let path = parent.join(&sample.name);
            if sample.name == super::find::sample_name(&sample.name)
                && !complete(&project, &sample.name)
                && path.canonicalize().is_ok_and(|resolved| resolved == path)
                && path.is_dir()
            {
                items.push(ReadsCleanupItem {
                    sample: sample.name.clone(),
                    path: format!("{OUT}/work/{}", sample.name),
                    bytes: reference::bytes(&path)?,
                });
            }
        }
    }
    Ok(ReadsCleanupPlan {
        review: None,
        bytes: items.iter().map(|item| item.bytes).sum(),
        items,
        keeps: [
            "Your original FASTQ files",
            "Finished samples and count tables",
            "Reports, logs and the counting script",
            "The shared reference",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect(),
    })
}

pub(crate) fn clean(project: &Path, reviewed: &ReadsCleanupPlan) -> Result<()> {
    let project = project.canonicalize()?;
    let _lease = try_project_lock(&project)?;
    let current = cleanup_plan(&project, &work(&project)?)?;
    ensure!(
        current == *reviewed,
        "The unfinished files have changed. Review Clean Up again."
    );
    for file in current.items {
        fs::remove_dir_all(project.join(file.path))?;
    }
    Ok(())
}

fn discard_active_sample(project: &Path) -> Result<()> {
    let progress = read_progress(project)?;
    if let Some(name) = progress
        .quick
        .sample
        .filter(|_| progress.quick.stage == ReadsCheckStage::Checking)
    {
        return discard(project, &name);
    }
    for (name, (stage, _)) in progress.samples {
        if matches!(
            stage,
            ReadsSampleStage::Trimming
                | ReadsSampleStage::Counting
                | ReadsSampleStage::FindingCells
        ) && !complete(project, &name)
        {
            discard(project, &name)?;
        }
    }
    Ok(())
}

fn discard(project: &Path, name: &str) -> Result<()> {
    let Ok(project) = project.canonicalize() else {
        return Ok(());
    };
    let at = project.join(OUT).join("work").join(name);
    if name == super::find::sample_name(name) && at.canonicalize().is_ok_and(|path| path == at) {
        fs::remove_dir_all(at)?;
    }
    Ok(())
}

/// How long counting took: "41s", "1m 56s", "2h 03m" (also the full
/// pipeline's notice).
pub(super) fn duration(seconds: u64) -> String {
    match (seconds / 3600, seconds % 3600 / 60, seconds % 60) {
        (0, 0, s) => format!("{s}s"),
        (0, m, s) => format!("{m}m {s:02}s"),
        (h, m, _) => format!("{h}h {m:02}m"),
    }
}

fn notice(
    project: &Path,
    terminal: &str,
    project_name: &str,
    state: &ReadsRunState,
) -> Option<ReadsNotice> {
    if state.quick_check.stage == ReadsCheckStage::Paused {
        return None;
    }
    let done = state.completed_samples;
    let total = state.samples.len();
    let label = if done == 1 { "sample" } else { "samples" };
    let sample_count = state.assignment_samples.len();
    let cell_label = if sample_count == 1 {
        "sample"
    } else {
        "samples"
    };
    let counted_units = if state.single_cell {
        "libraries"
    } else {
        "samples"
    };
    let partial = state.partial;
    let cells: usize = state
        .samples
        .iter()
        .filter_map(|row| row.cells.as_ref())
        .map(|row| row.called)
        .sum();
    let reason = state
        .failures
        .iter()
        .find(|f| f.sample.is_some() == partial)
        .or(state.failures.first());
    let stop_reason = reason
        .map(|f| f.message.clone())
        .unwrap_or_else(|| "Finished samples are kept.".into());
    let (kind, title, body) = match state.stage {
        ReadsStage::Done if cells > 0 => (
            ReadsNoticeKind::Ready,
            format!("cells ready, {sample_count} {cell_label}, {cells} cells"),
            format!("Counting finished in {}.", duration(state.elapsed_seconds)),
        ),
        ReadsStage::Done => (
            ReadsNoticeKind::Ready,
            format!("counts ready, {done} {label}"),
            format!("Counting finished in {}.", duration(state.elapsed_seconds)),
        ),
        _ if partial => (
            ReadsNoticeKind::Partial,
            format!("{done} of {total} {counted_units} counted"),
            reason
                .and_then(|f| {
                    f.sample
                        .as_ref()
                        .map(|name| format!("{name} failed. {}", f.message))
                })
                .unwrap_or(stop_reason),
        ),
        ReadsStage::Stopped => (
            ReadsNoticeKind::Stopped,
            "counting stopped".into(),
            format!("{stop_reason} {done} of {total} {counted_units} are done."),
        ),
        ReadsStage::Failed => (
            ReadsNoticeKind::Failed,
            "counting stopped".into(),
            format!("{stop_reason} {done} of {total} {counted_units} are done."),
        ),
        _ => return None,
    };
    Some(ReadsNotice {
        terminal: terminal.to_owned(),
        project: project.to_string_lossy().into_owned(),
        ended_ms: 0,
        kind,
        title: format!("{project_name}: {title}"),
        body,
        completed_samples: done,
        total_samples: total,
        elapsed_seconds: state.elapsed_seconds,
        chip: None,
    })
}

fn save_notice(project: &Path) {
    let result = (|| -> Result<()> {
        let Some(folder) = std::env::var_os("SANDHILL_TERMINAL").map(PathBuf::from) else {
            return Ok(());
        };
        let Some(terminal) = folder.file_name().and_then(|name| name.to_str()) else {
            return Ok(());
        };
        let state = state(project, None)?;
        let analysis = guided::read(project)?;
        if let Some(notice) = notice(project, terminal, &analysis.name, &state) {
            crate::files::write_atomic(&folder.join(OUTCOME), &serde_json::to_vec(&notice)?)?;
        }
        Ok(())
    })();
    if let Err(error) = result {
        eprintln!("Could not save the notice for this count: {error:#}");
    }
}

#[cfg(test)]
mod adding_up_tests;

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "run/phase2_tests.rs"]
mod phase2_tests;

#[cfg(test)]
#[path = "run/phase3_tests.rs"]
mod phase3_tests;
