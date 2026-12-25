//! The full pipeline with real Nextflow and a tiny pipeline of Sandhill's
//! own: plain shell steps named and tagged like nf-core's, no containers,
//! seconds long. Skipped without Nextflow and Java: set
//! `SANDHILL_NEXTFLOW_TEST_PREFIX` to a folder with `bin/nextflow` and
//! `lib/jvm` (a sandhill-nextflow environment). nf-core's own stub run
//! needs the network and runs only when `SANDHILL_NFCORE_STUB=1` too; with
//! `SANDHILL_NFCORE_STUB_HOME` its download is kept in that folder, and
//! `SANDHILL_NFCORE_STUB_OFFLINE=1` then runs it without the network.
//! `SANDHILL_NFCORE_STUB_SOURCE` names a local copy of the pinned commit
//! to run instead of fetching it (GitHub limits fetches without signing in).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use sandhill_proto::{
    PIPELINE_PARAMS, PIPELINE_RESULTS, PipelineFailureKind, PipelineSampleStage, PipelineStage,
    skips,
};

use super::events::{TaskState, TraceReader, read_progress};
use super::run::{self, Watch};
use super::tests::{KEPT, approve, project};
use super::*;
use crate::quick::test_common::tempdir;

/// The folder with a Nextflow and a Java to run, or says that the test was
/// skipped.
#[track_caller]
pub(super) fn prefix() -> Option<PathBuf> {
    let prefix = std::env::var_os("SANDHILL_NEXTFLOW_TEST_PREFIX").map(PathBuf::from);
    let prefix = prefix.filter(|prefix| {
        crate::own_env::executable(&prefix.join("bin/nextflow"))
            && crate::own_env::executable(&prefix.join("lib/jvm/bin/java"))
    });
    if prefix.is_none() {
        skips::test("no Nextflow and Java for tests (SANDHILL_NEXTFLOW_TEST_PREFIX)");
    }
    prefix
}

fn tiny() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/pipeline/tiny/main.nf")
        .canonicalize()
        .unwrap()
}

/// The reviewed script, running the tiny pipeline instead of nf-core's.
fn tiny_script(text: String) -> String {
    let start = text.find(" run nf-core/rnaseq").expect("the run line");
    let end = text.find("  -params-file").expect("the parameters");
    format!(
        "{} run {} \\\n{}",
        &text[..start],
        crate::agents::shell_quote(&tiny().to_string_lossy()),
        &text[end..]
    )
    .lines()
    .filter(|line| !line.contains("APPTAINER") && !line.starts_with("scratch="))
    .collect::<Vec<_>>()
    .join("\n")
        + "\n"
}

struct Real {
    _dir: crate::quick::test_common::TempDir,
    project: PathBuf,
    work: Work,
}

#[track_caller]
fn real(align_seconds: u32) -> Option<Real> {
    let prefix = prefix()?;
    let dir = tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let project = project(&root);
    let mut work = approve(&root, &project, &prefix, tiny_script);
    // The tiny pipeline's own setting: how long each alignment takes.
    set_align_seconds(&project, &mut work, align_seconds);
    Some(Real {
        _dir: dir,
        project,
        work,
    })
}

fn set_align_seconds(project: &Path, work: &mut Work, seconds: u32) {
    let file = work
        .plan
        .files
        .iter_mut()
        .find(|file| file.path == PIPELINE_PARAMS)
        .unwrap();
    let kept: Vec<&str> = file
        .text
        .lines()
        .filter(|line| !line.starts_with("align_seconds:"))
        .collect();
    file.text = format!("{}\nalign_seconds: {seconds}\n", kept.join("\n"));
    fs::write(project.join(PIPELINE_PARAMS), &file.text).unwrap();
}

fn attempt(real: &mut Real, resume: bool, stop: &AtomicBool, watch: &Watch) -> anyhow::Result<()> {
    events::event(
        &real.project,
        "begin",
        if resume { "resume" } else { "" },
        "",
    )
    .unwrap();
    let result = run::run(&real.project, &mut real.work, resume, stop, None, watch);
    run::finish(&real.project, &real.work, result.as_ref().err(), stop);
    result
}

/// No R for the figures unless a check asks for it.
fn quiet() -> Watch {
    Watch {
        rscript: run::Rscript::None,
        ..Watch::default()
    }
}

fn state(project: &Path) -> sandhill_proto::PipelineRunState {
    super::state::state(project, None, false).unwrap()
}

fn trace_rows(project: &Path) -> Vec<events::TraceRow> {
    let mut reader = TraceReader::new(
        project.join(PIPELINE_RESULTS).join("pipeline_info"),
        SystemTime::UNIX_EPOCH,
    );
    reader.poll()
}

#[test]
fn real_nextflow_reports_steps_as_they_finish_within_the_limits() {
    let Some(mut real) = real(2) else { return };
    let project = real.project.clone();
    let seen = Arc::new(AtomicBool::new(false));
    let done = Arc::new(AtomicBool::new(false));
    let watcher = {
        let (seen, done, project) = (seen.clone(), done.clone(), project.clone());
        std::thread::spawn(move || {
            while !done.load(Ordering::Relaxed) {
                if let Ok(progress) = read_progress(&project) {
                    let finished = progress
                        .tasks
                        .values()
                        .filter(|t| t.state == TaskState::Completed)
                        .count();
                    let running = progress
                        .tasks
                        .values()
                        .any(|t| t.state == TaskState::Running);
                    if finished > 0 && running && progress.stage == PipelineStage::Running {
                        seen.store(true, Ordering::Relaxed);
                    }
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        })
    };
    let stop = AtomicBool::new(false);
    let result = attempt(&mut real, false, &stop, &quiet());
    done.store(true, Ordering::Relaxed);
    watcher.join().unwrap();
    result.unwrap();
    assert!(
        seen.load(Ordering::Relaxed),
        "trace rows arrived while other steps still ran"
    );
    let state = state(&project);
    assert_eq!(state.stage, PipelineStage::Done, "{state:#?}");
    assert!(
        state
            .samples
            .iter()
            .all(|s| s.stage == PipelineSampleStage::Done)
    );
    assert_eq!(super::state::handover_samples(&project), KEPT);
    // The tiny STAR_ALIGN asks for 64 cores and 500 GB; the limits file
    // caps it at what the run may use.
    let rows = trace_rows(&project);
    let star: Vec<_> = rows
        .iter()
        .filter(|row| row.process.ends_with(":STAR_ALIGN"))
        .collect();
    assert_eq!(star.len(), 3);
    let limit = files::nextflow_gb(real.work.plan.memory_to_use_bytes) << 30;
    for row in star {
        assert_eq!(row.cpus, Some(real.work.plan.cores_to_use), "{row:?}");
        assert_eq!(row.memory, Some(limit), "{row:?}");
        assert_eq!(row.status, "COMPLETED");
        assert!(
            row.workdir
                .as_ref()
                .is_some_and(|dir| Path::new(dir).is_dir())
        );
    }
}

#[test]
fn a_real_run_stopped_by_a_signal_is_picked_up_by_resume() {
    let Some(mut real) = real(30) else { return };
    let project = real.project.clone();
    let stop = Arc::new(AtomicBool::new(false));
    let watcher = {
        let (stop, project) = (stop.clone(), project.clone());
        std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(120);
            while Instant::now() < deadline {
                let progress = read_progress(&project).unwrap_or_default();
                let trimmed = progress
                    .tasks
                    .values()
                    .filter(|t| {
                        t.process.ends_with(":TRIMGALORE") && t.state == TaskState::Completed
                    })
                    .count();
                let aligning = progress
                    .tasks
                    .values()
                    .any(|t| t.process.ends_with(":STAR_ALIGN") && t.state == TaskState::Running);
                if trimmed == KEPT.len() && aligning {
                    stop.store(true, Ordering::Relaxed);
                    return true;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            false
        })
    };
    let result = attempt(&mut real, false, &stop, &quiet());
    assert!(
        watcher.join().unwrap(),
        "every sample was trimmed and one aligning"
    );
    assert!(result.is_err(), "the run stopped");
    let stopped = state(&project);
    assert_eq!(stopped.stage, PipelineStage::Stopped);
    assert!(stopped.can_continue);
    let first = trace_rows(&project);
    assert!(
        !first
            .iter()
            .any(|row| row.process.ends_with(":STAR_ALIGN") && row.status == "COMPLETED"),
        "no alignment finished before the stop"
    );
    // nf-core publishes with copies; see whether a continued run saves
    // reused steps' files again.
    let reports = project.join(PIPELINE_RESULTS).join("trimgalore");
    fs::remove_dir_all(&reports).unwrap();

    set_align_seconds(&project, &mut real.work, 1);
    let stop = AtomicBool::new(false);
    attempt(&mut real, true, &stop, &quiet()).unwrap();
    let done = state(&project);
    assert_eq!(done.stage, PipelineStage::Done, "{done:#?}");
    let progress = read_progress(&project).unwrap();
    let reused: Vec<_> = progress
        .tasks
        .values()
        .filter(|t| t.state == TaskState::Cached)
        .map(|t| t.process.rsplit(':').next().unwrap().to_owned())
        .collect();
    for step in ["FQ_LINT", "TRIMGALORE", "STAR_GENOMEGENERATE"] {
        assert!(
            reused.iter().any(|name| name == step),
            "{step} reused: {reused:?}"
        );
    }
    assert!(
        !reused.iter().any(|name| name == "STAR_ALIGN"),
        "the stopped alignments ran again"
    );
    let rows = trace_rows(&project);
    assert!(
        rows.iter()
            .any(|row| row.status == "CACHED" && row.process.ends_with(":TRIMGALORE")),
        "a reused step's trace row says CACHED"
    );
    assert!(
        reports.is_dir(),
        "a continued run saves the reused steps' files into the results again"
    );
}

#[test]
fn the_disk_watch_stops_a_real_run_that_continues_later() {
    let Some(mut real) = real(5) else { return };
    let stop = AtomicBool::new(false);
    let watch = Watch {
        every: Duration::from_millis(300),
        reserve: Some(u64::MAX),
        rscript: run::Rscript::None,
    };
    attempt(&mut real, false, &stop, &watch).unwrap();
    let stopped = state(&real.project);
    assert_eq!(stopped.stage, PipelineStage::Stopped);
    assert_eq!(stopped.failures[0].kind, PipelineFailureKind::Disk);
    assert!(stopped.can_continue);
    set_align_seconds(&real.project, &mut real.work, 1);
    attempt(&mut real, true, &stop, &quiet()).unwrap();
    let done = state(&real.project);
    assert_eq!(done.stage, PipelineStage::Done, "{done:#?}");
}

/// nf-core's own stub run of the pinned release with Sandhill's sheet,
/// parameters and limits: it checks they pass the release's own checks.
#[test]
fn nf_cores_stub_run_accepts_sandhills_files() {
    if std::env::var_os("SANDHILL_NFCORE_STUB").is_none() {
        skips::test(skips::asked("nf-core's stub runs", "SANDHILL_NFCORE_STUB"));
        return;
    }
    let Some(prefix) = prefix() else {
        return;
    };
    let dir = tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let project = project(&root);
    let sources = root.join("refs/human-50/sources");
    fs::create_dir_all(&sources).unwrap();
    let fixture = Path::new(crate::quick::reads::reference::tests::FIXTURE);
    for (from, to) in [
        ("transcripts.fa", "genome.fa.gz"),
        ("annotation.gtf", "genes.gtf.gz"),
    ] {
        use std::io::Write;
        let mut gz = flate2::write::GzEncoder::new(
            fs::File::create(sources.join(to)).unwrap(),
            flate2::Compression::fast(),
        );
        gz.write_all(&fs::read(fixture.join(from)).unwrap())
            .unwrap();
        gz.finish().unwrap();
    }
    let home = std::env::var_os("SANDHILL_NFCORE_STUB_HOME").map(PathBuf::from);
    let source = std::env::var_os("SANDHILL_NFCORE_STUB_SOURCE").map(PathBuf::from);
    let offline = std::env::var_os("SANDHILL_NFCORE_STUB_OFFLINE").is_some();
    let mut work = approve(&root, &project, &prefix, |text| {
        text.lines()
            .filter(|line| !line.contains("APPTAINER") && !line.starts_with("scratch="))
            .map(|line| line.replace("  -profile apptainer \\", "  -stub \\"))
            .filter(|line| source.is_none() || !line.starts_with("  -r "))
            .map(|line| match &source {
                Some(source) => line.replace(
                    " run nf-core/rnaseq \\",
                    &format!(
                        " run {} \\",
                        crate::agents::shell_quote(&source.to_string_lossy())
                    ),
                ),
                None => line,
            })
            // Only the system's own programs: never the person's tools.
            .map(|line| match line.as_str() {
                "set -euo pipefail" => format!("{line}\nexport PATH=/usr/bin:/bin"),
                _ => line,
            })
            .map(|line| match &home {
                Some(home) if line.starts_with("export NXF_HOME=") => format!(
                    "export NXF_HOME={}{}",
                    crate::agents::shell_quote(&home.to_string_lossy()),
                    if offline {
                        "\nexport NXF_OFFLINE=true"
                    } else {
                        ""
                    }
                ),
                _ => line,
            })
            .collect::<Vec<_>>()
            .join("\n")
            + "\n"
    });
    let stop = AtomicBool::new(false);
    events::event(&project, "begin", "", "").unwrap();
    let result = run::run(&project, &mut work, false, &stop, None, &quiet());
    run::finish(&project, &work, result.as_ref().err(), &stop);
    let state = state(&project);
    assert!(
        matches!(state.stage, PipelineStage::Done | PipelineStage::Failed),
        "{state:#?}"
    );
    // nf-core checks the parameters and the sheet before any step runs:
    // steps in the trace mean it accepted Sandhill's files and limits.
    let rows = trace_rows(&project);
    assert!(
        !rows.is_empty(),
        "nf-core accepted Sandhill's sheet, parameters and limits: {state:#?}"
    );
    // From 3.28.0 each step asks its tool for its version even in a stub
    // run, so without a container system the run stops at the first tool
    // that isn't installed; with every tool there, it reaches the end.
    if state.stage == PipelineStage::Failed {
        let issue = &state.failures[0];
        let log =
            fs::read_to_string(issue.step_log.as_deref().unwrap_or_default()).unwrap_or_default();
        let output = issue
            .step_log
            .as_deref()
            .and_then(|path| Path::new(path).parent())
            .map(|dir| fs::read_to_string(dir.join(".command.out")).unwrap_or_default())
            .unwrap_or_default();
        assert!(
            issue.kind == PipelineFailureKind::StepFailed,
            "only a step without its tool stops a stub run: {state:#?}\n{log}{output}"
        );
    }
}
