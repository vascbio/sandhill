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
    AgentOptions, GuidedAnalysis, GuidedInput, GuidedInputRole, GuidedStatus, GuidedStepId,
    READS_COUNTS, READS_SCRIPT, ReadsPlan, ReadsReferencePlan, ReadsRunState, ReadsSampleProgress,
    ReadsSampleStage, ReadsStage, ReadsToolsPlan, ReadsToolsState, ReadsTransfer, TERMINAL_JOB,
    TerminalInfo,
};
use serde::{Deserialize, Serialize};

use crate::agents::shell_quote;
use crate::quick::{guided, run as quick_run};
use crate::terminal::Launch;

use super::{Sample, plan, reference, samples, tools};

pub(crate) const TITLE: &str = "Count the reads";
const CONTROL: &str = ".sandhill/reads";
const PROGRESS: &str = ".sandhill/reads/progress.tsv";
const WORK: &str = ".sandhill/reads/approved.json";
const OUT: &str = "results/reads";
const MULTIQC: &str = "results/reads/multiqc_report.html";
const TEMPLATE: &str = include_str!("../../../assets/quick/count-reads.sh");
static STOP: AtomicBool = AtomicBool::new(false);

#[derive(Serialize, Deserialize)]
struct Work {
    plan: ReadsPlan,
    samples: Vec<Sample>,
    environment: PathBuf,
}

fn work(project: &Path) -> Result<Work> {
    let text = fs::read(project.join(WORK)).context("Review the count before starting it.")?;
    Ok(serde_json::from_slice(&text)?)
}

pub(super) fn approved_plan(project: &Path) -> Result<Option<ReadsPlan>> {
    has_work(project)
        .then(|| work(project).map(|work| work.plan))
        .transpose()
}

pub(crate) fn has_work(project: &Path) -> bool {
    project.join(WORK).is_file()
}

fn plain_dir(path: &Path) -> Result<()> {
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

pub(super) fn try_project_lock(project: &Path) -> Result<File> {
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
    Ok(file)
}

pub(crate) fn approve(project: &Path, plan: ReadsPlan) -> Result<()> {
    let _lease = try_project_lock(project)?;
    let _record = guided::record_lock(project)?;
    let analysis = guided::read(project)?;
    let samples = samples(project, &analysis)?;
    if has_work(project) {
        let previous = work(project)?;
        ensure!(
            previous.samples == samples
                && previous.plan.options == plan.options
                && previous.plan.reference.reference == plan.reference.reference,
            "Keep the original samples, settings and reference when continuing this count."
        );
    }
    plain_dir(&project.join(CONTROL))?;
    plain_dir(&project.join("results"))?;
    plain_dir(&project.join(OUT))?;
    quick_run::write_templates(project)?;
    crate::files::write_atomic(&project.join(READS_SCRIPT), plan.script.as_bytes())?;
    let work = Work {
        plan,
        samples,
        environment: tools::environment()?,
    };
    crate::files::write_atomic(&project.join(WORK), &serde_json::to_vec_pretty(&work)?)
}

pub(crate) fn launch(executable: &Path, project: &Path, record: &Path) -> Result<Launch> {
    let _lease = try_project_lock(project)?;
    let _ = work(project)?;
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
    let (_, _, annotation) = reference::sources(reference)?;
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
    let mut calls = String::from("event stage '' counting_samples\n");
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
    writeln!(calls, "sample_names=({names})")?;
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
            "count_sample {} {size} {layout} {inputs}",
            shell_quote(&sample.name)
        )?;
    }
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

fn check_stop() -> Result<()> {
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
        let _ = clean_work(project, Some(&work), false);
        let _ = stage(project, "stopped", "Finished samples are kept.");
        // The job host reports the same stopped exit as for other jobs.
        unsafe {
            libc::signal(libc::SIGHUP, libc::SIG_DFL);
            libc::raise(libc::SIGHUP);
        }
    } else if let Err(error) = &result {
        let _ = stage(project, "failed", &format!("{error:#}"));
    }
    result
}

fn run_worker(project: &Path, record: &Path, work: &Work) -> Result<()> {
    event(project, "begin", "", "")?;
    let approved_tools = &work.plan.tools;
    let reference = &work.plan.reference;
    let _tools = tools::ensure_installed(
        &work.environment,
        record,
        approved_tools.state != ReadsToolsState::Ready,
        || {
            check_stop()?;
            plan::check_disk(
                &work.environment,
                "Read-counting tools",
                approved_tools
                    .installed_bytes
                    .saturating_mul(2)
                    .saturating_add(approved_tools.download_bytes),
            )?;
            stage(project, "installing_tools", "")
        },
    )?;
    check_stop()?;
    let salmon = Path::new(&approved_tools.folder).join("bin/salmon");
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
    {
        let _record = guided::record_lock(project)?;
        let mut analysis = guided::read(project)?;
        let reads = analysis
            .reads
            .as_mut()
            .context("This analysis doesn't start from FASTQ.")?;
        reads.reference = Some(reference.reference.clone());
        reads.tools = tools::versions(approved_tools);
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
    let mut child = Command::new("/bin/bash")
        .args(["--noprofile", "--norc", READS_SCRIPT])
        .env_remove("BASH_ENV")
        .current_dir(project)
        .spawn()?;
    let mut tracked = HashMap::new();
    let exit = loop {
        if let Some(exit) = child.try_wait()? {
            break exit;
        }
        if let Err(error) = sync_completed(project, &work.samples, &mut tracked, false) {
            eprintln!("Could not record a completed sample yet: {error:#}");
        }
        std::thread::sleep(Duration::from_millis(300));
    };
    let progress = read_progress(project)?;
    let summed = progress.summed && project.join(READS_COUNTS).is_file();
    sync_completed(project, &work.samples, &mut tracked, summed)?;
    check_stop()?;
    script_result(exit, &progress, tracked.len(), work.samples.len())?;
    stage(project, "done", "")
}

fn script_result(exit: ExitStatus, progress: &Progress, count: usize, total: usize) -> Result<()> {
    if !exit.success() {
        match progress.stage {
            ReadsStage::AddingUpCounts => {
                bail!("R couldn't add up the counts. The job log has details.")
            }
            ReadsStage::MakingReport => {
                bail!("MultiQC couldn't make the report. Gene counts are available.")
            }
            _ if !progress.message.is_empty() => bail!("{}", progress.message),
            _ => bail!("Counting ended early. Open the job log for details."),
        }
    }
    ensure!(
        progress.report_ready,
        "Counting ended before MultiQC finished the report."
    );
    ensure!(
        count == total,
        "{count} of {total} samples counted. Open the failed samples' logs for details."
    );
    Ok(())
}

fn destination(project: &Path, name: &str) -> PathBuf {
    project.join(OUT).join("samples").join(name)
}

fn complete(project: &Path, sample: &str) -> bool {
    let at = destination(project, sample);
    at.join("complete").is_file()
        && at.join("salmon/quant.sf").is_file()
        && at.join("hashes.tsv").is_file()
}

type RecordedReads = HashMap<String, Vec<(String, String, u64)>>;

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
        let text = fs::read_to_string(destination(project, &sample.name).join("hashes.tsv"))?;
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
    if summed {
        let path = project.join(READS_COUNTS);
        let checksum = guided::file_sha256(&path)?;
        let old = analysis
            .inputs
            .iter()
            .find(|input| input.file == READS_COUNTS);
        if old.is_some_and(|input| input.sha256 != checksum) {
            for step in analysis.steps.iter_mut().skip(3) {
                if step.status != GuidedStatus::NotRun {
                    step.status = GuidedStatus::OutOfDate;
                }
            }
        }
        analysis.inputs.retain(|input| input.file != READS_COUNTS);
        analysis.inputs.push(GuidedInput {
            role: GuidedInputRole::Counts,
            file: READS_COUNTS.into(),
            source: READS_COUNTS.into(),
            bytes: Some(fs::metadata(&path)?.len()),
            sha256: checksum,
            downloaded: None,
            sample: None,
        });
        if let Some(step) = analysis
            .steps
            .iter_mut()
            .find(|step| step.id == GuidedStepId::CountReads)
        {
            step.status = if tracked.len() == samples.len() {
                GuidedStatus::Done
            } else {
                GuidedStatus::Warning
            };
            step.outputs = [
                READS_COUNTS,
                "results/reads/gene_tpm.tsv",
                "results/reads/gene_lengths.tsv",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect();
            step.sentence = Some(format!(
                "{} of {} samples counted.",
                tracked.len(),
                samples.len()
            ));
        }
        if let Some(step) = analysis
            .steps
            .iter_mut()
            .find(|step| step.id == GuidedStepId::ReadQuality)
        {
            step.outputs = if project.join(MULTIQC).is_file() {
                vec![MULTIQC.into()]
            } else {
                Vec::new()
            };
        }
    }
    guided::save_record(project, &analysis)
}

#[derive(Default)]
struct Progress {
    stage: ReadsStage,
    started_at: Option<u64>,
    ended_at: Option<u64>,
    samples: BTreeMap<String, (ReadsSampleStage, Option<String>)>,
    transfer: Option<ReadsTransfer>,
    message: String,
    summed: bool,
    report_ready: bool,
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
            "begin" => {
                state = Progress {
                    started_at: Some(at),
                    stage: ReadsStage::WaitingForReference,
                    ..Progress::default()
                };
            }
            "sample" => {
                let (stage, message) = second.split_once(':').unwrap_or((second, ""));
                let stage = match stage {
                    "trimming" => ReadsSampleStage::Trimming,
                    "counting" => ReadsSampleStage::Counting,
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
                    "counting_samples" => ReadsStage::CountingSamples,
                    "adding_up_counts" => ReadsStage::AddingUpCounts,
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
                    "failed" | "no_counts" | "no_space" => ReadsStage::Failed,
                    _ => continue,
                };
                state.transfer = None;
                state.message = match name {
                    "no_counts" => "No sample finished counting.".into(),
                    "no_space" => {
                        "There is too little space on the analysis disk for the next sample.".into()
                    }
                    _ => message.into(),
                };
                if matches!(
                    state.stage,
                    ReadsStage::Done | ReadsStage::Stopped | ReadsStage::Failed
                ) {
                    state.ended_at = Some(at);
                }
            }
            _ => {}
        }
    }
    Ok(state)
}

pub(crate) fn state(project: &Path, terminal: Option<&TerminalInfo>) -> Result<ReadsRunState> {
    let analysis = guided::read(project)?;
    let mut progress = read_progress(project)?;
    let running = terminal.is_some_and(|job| job.running);
    if running
        && progress
            .started_at
            .is_none_or(|at| terminal.is_some_and(|job| job.started_ms / 1000 > at as i64))
    {
        progress.stage = ReadsStage::WaitingForReference;
    } else if (progress.started_at.is_some() || terminal.is_some())
        && !running
        && !matches!(
            progress.stage,
            ReadsStage::Done | ReadsStage::Stopped | ReadsStage::Failed
        )
    {
        progress.stage = ReadsStage::Stopped;
        progress.message =
            "Counting stopped before the run finished. Finished samples are kept.".into();
    }
    let mut elapsed_sum = 0_u64;
    let mut completed = 0;
    let mut rows = Vec::new();
    for sample in samples(project, &analysis)? {
        let at = destination(project, &sample.name);
        let (mut stage, message) = progress.samples.remove(&sample.name).unwrap_or_default();
        let info = if complete(project, &sample.name) {
            elapsed_sum += fs::read_to_string(at.join("complete"))
                .ok()
                .and_then(|t| t.trim().parse::<u64>().ok())
                .unwrap_or(0);
            completed += 1;
            stage = ReadsSampleStage::Done;
            fs::read(at.join("salmon/aux_info/meta_info.json"))
                .ok()
                .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        } else {
            if !running
                && matches!(
                    stage,
                    ReadsSampleStage::Trimming | ReadsSampleStage::Counting
                )
            {
                stage = ReadsSampleStage::Waiting;
            }
            None
        };
        rows.push(ReadsSampleProgress {
            stage,
            message,
            name: sample.name,
            reads: info
                .as_ref()
                .and_then(|meta| meta["num_processed"].as_u64()),
            percent_counted: info
                .as_ref()
                .and_then(|meta| meta["percent_mapped"].as_f64()),
            library_type: info.as_ref().and_then(|meta| {
                meta["library_types"]
                    .as_array()?
                    .first()?
                    .as_str()
                    .map(str::to_owned)
            }),
        });
    }
    let duration = terminal.and_then(|job| {
        job.exit
            .as_ref()
            .and_then(|exit| u64::try_from(exit.ended_ms / 1000).ok())
    });
    let elapsed_seconds = progress.started_at.map_or(0, |at| {
        progress
            .ended_at
            .or(duration)
            .unwrap_or_else(now)
            .saturating_sub(at)
    });
    let remaining = rows.len().saturating_sub(completed);
    let estimates = (running && remaining > 0 && completed > 0)
        .then(|| elapsed_sum.saturating_mul(remaining as u64) / completed as u64);
    let counts = analysis
        .inputs
        .iter()
        .any(|input| input.file == READS_COUNTS)
        && project.join(READS_COUNTS).is_file();
    Ok(ReadsRunState {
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
        multiqc_report: (counts && project.join(MULTIQC).is_file()).then(|| MULTIQC.into()),
        can_continue: !running && has_work(project) && !matches!(progress.stage, ReadsStage::Done),
        temporary_bytes: reference::bytes(&project.join(OUT).join("work")).unwrap_or(0),
    })
}

pub(crate) fn clean(project: &Path) -> Result<()> {
    let _lease = try_project_lock(project)?;
    let work = work(project)?;
    clean_work(project, Some(&work), true)
}

fn clean_work(project: &Path, work: Option<&Work>, all: bool) -> Result<()> {
    if let Some(work) = work {
        reference::clean_stopped(&work.plan.reference)?;
    }
    let path = project.join(OUT).join("work");
    if fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_dir()) {
        if all {
            fs::remove_dir_all(&path)?;
        } else {
            let progress = read_progress(project)?;
            for (name, (stage, _)) in progress.samples {
                if matches!(
                    stage,
                    ReadsSampleStage::Trimming | ReadsSampleStage::Counting
                ) && name == super::find::sample_name(&name)
                {
                    let at = path.join(name);
                    if fs::symlink_metadata(&at).is_ok_and(|meta| meta.is_dir()) {
                        fs::remove_dir_all(at)?;
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
