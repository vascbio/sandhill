//! Read-only microscope image processing on the device holding the originals.

mod addons;
mod analysis;
pub(crate) mod areas;
pub(crate) mod calibration;
mod cells;
mod environment;
mod files;
mod quality;
pub(crate) mod qupath;
mod reread;
pub(crate) mod transfer;
mod view;

use std::ffi::OsStr;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use sandhill_proto::{
    GuideAuthor, GuideHistory, GuidedAnalysis, GuidedStepId, ImageComparison, ImagingMeasurement,
    ImagingReview,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::reads::tools::IMAGING;

pub(crate) use addons::graphics_review;
pub(in crate::quick) use addons::probe_cuda;
pub(crate) use analysis::{
    belongs_to, control_before, left_out_before, left_out_methods, pixel_before,
};
pub(crate) use analysis::{
    change_folder, create, save_channels, save_endings, save_images, save_quality, save_samples,
    set_exclusion,
};
pub(crate) use cells::{
    OutlineRequest, apply_qupath, cell_details, comparison_plan, confirm, edit, found_cells,
    outlines, preview_superplots, progress, read_sample_shares, refresh_patches, save_thresholds,
    set_markers, thresholds, undo,
};
pub(crate) use environment::Tools;
pub(crate) use files::{find, sample_sheet};
pub(crate) use view::{TileRequest, delete_storage, display_request, open, pixel, storage, tile};

pub(crate) const AREA_HANDOFF: Duration = Duration::from_secs(2);

const PYTHON: &str = concat!(
    include_str!("../../../assets/quick/letters.py"),
    "\n",
    include_str!("../../../assets/quick/images/readers.py"),
    "\n",
    include_str!("../../../assets/quick/images/brightfield.py"),
    "\n",
    include_str!("../../../assets/quick/images/cells.py"),
    "\n",
    include_str!("../../../assets/quick/images/area_blocks.py"),
    "\n",
    include_str!("../../../assets/quick/images/area_quality.py"),
    "\n",
    include_str!("../../../assets/quick/images/tissue.py"),
    "\n",
    include_str!("../../../assets/quick/images/areas.py"),
    "\n",
    include_str!("../../../assets/quick/images/qupath.py"),
    "\n",
    include_str!("../../../assets/quick/images/bioformats.py"),
    "\n",
    include_str!("../../../assets/quick/images/work.py"),
);

pub(crate) const TOOLS_JOB: &str = "Make or repair sandhill-imaging";

fn tool_review(record: &Path, spec: &super::reads::tools::Spec) -> Result<ImagingReview> {
    let tools = spec.review(record)?;
    let licences = tools
        .pinned_packages
        .iter()
        .filter_map(|package| {
            let prefix = format!("{} {} | ", package.name, package.version.as_deref()?);
            include_str!("../../../../../notices/sandhill-imaging.txt")
                .lines()
                .find_map(|line| line.strip_prefix(&prefix))
                .map(|licence| (package.name.clone(), licence.to_owned()))
        })
        .collect();
    let measurement =
        spec.measurements()
            .map(
                |(download_bytes, installed_bytes, seconds, estimated)| ImagingMeasurement {
                    download_bytes,
                    installed_bytes,
                    seconds,
                    estimated,
                },
            );
    Ok(ImagingReview {
        tools,
        licences,
        measurement,
        scheduler: scheduler(),
    })
}

pub(crate) fn scheduler() -> Option<String> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let search = crate::kernelspecs::Search::from_env();
    ["sbatch", "qsub", "bsub"]
        .into_iter()
        .find(|tool| super::install::on_path(&search, tool).is_some())
        .map(str::to_owned)
}

pub(in crate::quick) fn probe(prefix: &Path) -> bool {
    let mut command = Command::new(prefix.join("bin/python"));
    command.current_dir(prefix);
    run_python(command, &json!({"task":"probe"})).is_ok_and(|value: bool| value)
}

pub(in crate::quick) fn probe_instanseg(prefix: &Path) -> bool {
    probe(prefix) && Tools::InstanSeg.verify(prefix)
}

pub(in crate::quick) fn probe_classical(prefix: &Path) -> bool {
    let mut command = Command::new(prefix.join("bin/python"));
    command.current_dir(prefix);
    run_python(command, &json!({"task":"probe_classical"})).is_ok_and(|value: bool| value)
}

pub(in crate::quick) fn probe_cellpose(prefix: &Path) -> bool {
    probe(prefix) && Tools::Cellpose.verify(prefix)
}

pub(in crate::quick) fn install_instanseg(prefix: &Path, local: Option<&Path>) -> Result<()> {
    Tools::InstanSeg.finish(prefix, local)
}

pub(in crate::quick) fn install_cellpose(prefix: &Path, local: Option<&Path>) -> Result<()> {
    Tools::Cellpose.finish(prefix, local)
}

pub(in crate::quick) fn interpreter() -> Result<Option<(PathBuf, Option<std::fs::File>)>> {
    // Integration tests supply their own isolated interpreter explicitly.
    if let Some(scope) = crate::test_runtime::Scope::current()
        && let Some(python) = scope.image_python()
    {
        return Ok(Some((python.to_path_buf(), None)));
    }
    let env = IMAGING.environment()?;
    let program = IMAGING.prefix(&env).join("bin/python");
    if !IMAGING.owned_directory(&env) || !crate::own_env::executable(&program) {
        return Ok(None);
    }
    let lease = IMAGING
        .lease(&env, true, false)
        .context("The microscope readers are being repaired.")?;
    ensure!(
        crate::own_env::executable(&program),
        "Make sandhill-imaging to read these images."
    );
    Ok(Some((program, Some(lease))))
}

fn run<T: for<'a> Deserialize<'a>>(record: &Path, cwd: &Path, args: &Value) -> Result<T> {
    let (python, _lease) = if args["device"] == "cuda" {
        let (python, lease) = addons::cuda()?;
        (python, Some(lease))
    } else {
        interpreter()?.context("Make sandhill-imaging to read these images.")?
    };
    let mut command = Command::new(python);
    command.current_dir(cwd);
    if let Some(lock) = super::own_lock::current(record)
        && let Some(image_command) = lock.wrap(&command, &[], super::own_lock::Run::Host)
    {
        command = image_command;
    }
    run_worker(command, args, true)
}

fn run_python<T: for<'a> Deserialize<'a>>(command: Command, args: &Value) -> Result<T> {
    run_worker(command, args, false)
}

fn run_worker<T: for<'a> Deserialize<'a>>(
    mut command: Command,
    args: &Value,
    fallback: bool,
) -> Result<T> {
    let scratch = tempfile::tempdir()?;
    // As a file: Linux starts no program with an argument of 128 KB or more.
    let program = scratch.path().join("images.py");
    std::fs::write(&program, PYTHON)?;
    command
        .arg("-IB")
        .arg(&program)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("OMP_NUM_THREADS", "1")
        .env("OPENBLAS_NUM_THREADS", "1")
        .env("MPLCONFIGDIR", scratch.path())
        .env("TMPDIR", scratch.path())
        .env("HOME", scratch.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let _java = fallback
        .then(|| addons::bioformats(&mut command, scratch.path()))
        .transpose()?;
    let mut child = command
        .spawn()
        .context("Couldn't start the microscope image reader.")?;
    let mut sink = child
        .stdin
        .take()
        .context("The reader's input couldn't be opened.")?;
    let sent = serde_json::to_writer(&mut sink, args)
        .and_then(|()| sink.flush().map_err(serde_json::Error::io));
    drop(sink);
    let output = child.wait_with_output()?;
    ensure!(
        output.status.success(),
        "The microscope image reader stopped: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    sent?;
    let value: Value = serde_json::from_slice(&output.stdout)
        .context("Couldn't read the image reader's reply.")?;
    if let Some(error) = value.get("error").and_then(Value::as_str) {
        bail!("{error}");
    }
    Ok(serde_json::from_value(value)?)
}

#[derive(Debug, Clone, serde::Serialize, Deserialize)]
pub(crate) enum Work {
    Read,
    Quality,
    Calibrate(u64, sandhill_proto::ImageCalibration),
    Areas(u64, areas::AreaRequest),
    Tissue(u64, sandhill_proto::ImageAreaSettings, Vec<String>),
    Find(u64, sandhill_proto::FindCellSettings, bool, bool),
    TryOtherFields(u64),
    Compare(u64, Box<sandhill_proto::ImageComparison>),
    Report(u64, Vec<String>, #[serde(default)] Option<u32>),
}

impl Work {
    pub(crate) fn title(&self) -> &'static str {
        match self {
            Self::Read => "Read microscope images",
            Self::Quality => "Check microscope images",
            Self::Calibrate(..) => "Calibrate microscope images",
            Self::Areas(..) => sandhill_proto::MEASURE_AREAS_JOB,
            Self::Tissue(..) => "Prepare tissue preview",
            Self::Find(_, _, true, _) | Self::TryOtherFields(..) => {
                "Try finding cells on a few fields"
            }
            Self::Find(..) => "Find cells in microscope images",
            Self::Compare(..) => "Compare groups in microscope images",
            Self::Report(..) => "Write the immunofluorescence report",
        }
    }

    pub(crate) fn is_title(title: &str) -> bool {
        matches!(
            title,
            "Read microscope images"
                | "Check microscope images"
                | "Calibrate microscope images"
                | sandhill_proto::MEASURE_AREAS_JOB
                | "Prepare tissue preview"
                | "Try finding cells on a few fields"
                | "Find cells in microscope images"
                | "Compare groups in microscope images"
                | "Write the immunofluorescence report"
        )
    }
}

impl Work {
    /// The step whose History a finished job goes in: the runs an agent
    /// may ask for. A trial on a few fields isn't one.
    pub(crate) fn run_of(&self) -> Option<GuidedStepId> {
        match self {
            Self::Quality => Some(GuidedStepId::ImageQuality),
            Self::Find(_, _, false, _) => Some(GuidedStepId::FindCells),
            Self::Compare(..) => Some(GuidedStepId::CompareGroups),
            _ => None,
        }
    }

    /// [`Self::run_of`] by the job's title.
    pub(crate) fn run_titled(title: &str) -> Option<GuidedStepId> {
        match title {
            "Check microscope images" => Some(GuidedStepId::ImageQuality),
            "Find cells in microscope images" => Some(GuidedStepId::FindCells),
            "Compare groups in microscope images" => Some(GuidedStepId::CompareGroups),
            _ => None,
        }
    }
}

/// The comparison Compare groups last ran.
fn compared(analysis: &GuidedAnalysis) -> Option<ImageComparison> {
    let step = analysis
        .steps
        .iter()
        .find(|step| step.id == GuidedStepId::CompareGroups)?;
    serde_json::from_value(step.facts["comparison"].clone()).ok()
}

/// A job, and its line in the step's History when it ended well: the
/// window may be closed by then, so the job writes it, whoever asked
/// (Juanjose, 2026-12-22, `docs/design/ai-guide-plan.md`).
pub(crate) fn work_for(
    record: &Path,
    project: &Path,
    task: &Work,
    author: Option<GuideAuthor>,
) -> Result<()> {
    let started = std::time::Instant::now();
    let before = (task.run_of() == Some(GuidedStepId::CompareGroups))
        .then(|| compared(&analysis::read(project).ok()?))
        .flatten();
    work(record, project, task)?;
    let Some(id) = task.run_of() else {
        return Ok(());
    };
    let _guard = super::guided::record_lock(project)?;
    let mut analysis = analysis::read(project)?;
    let after = compared(&analysis);
    if let Some(step) = analysis.steps.iter_mut().find(|step| step.id == id) {
        let took = started.elapsed().as_millis() as u64;
        step.last_run_ms = Some(took);
        step.history.push(GuideHistory {
            at_ms: crate::journal::now_ms(),
            elapsed_ms: Some(took),
            author,
            changes: match (before, after) {
                (Some(before), Some(after)) => after.rows_since(&before),
                _ => Vec::new(),
            },
            made_from: None,
            stopped_ms: None,
            unsaved: None,
            applied: None,
        });
    }
    super::guided::save_record(project, &analysis)
}

pub(crate) fn work(record: &Path, project: &Path, task: &Work) -> Result<()> {
    match task {
        Work::Read => analysis::read_inputs(record, project),
        Work::Quality => quality::check(record, project),
        Work::Calibrate(revision, settings) => {
            calibration::apply(record, project, *revision, settings)
        }
        Work::Areas(revision, request) => areas::measure(record, project, *revision, request),
        Work::Tissue(revision, settings, fields) => {
            areas::preview::prepare_tissue(record, project, *revision, settings, fields)
        }
        Work::Find(..) | Work::TryOtherFields(..) => cells::find(record, project, task),
        Work::Compare(revision, comparison) => {
            cells::compare(record, project, *revision, comparison)
        }
        Work::Report(revision, fields, vessel) => {
            cells::report(record, project, *revision, fields, *vessel)
        }
    }
}

/// What of the record goes as a job starts, once it can run.
pub(crate) fn starts(project: &Path, work: &Work) -> Result<()> {
    match work {
        Work::Compare(revision, _) => cells::put_away(project, *revision),
        _ => Ok(()),
    }
}

pub(crate) fn can_run(project: &Path, work: &Work) -> Result<()> {
    let stored = analysis::read(project)?;
    if matches!(work, Work::Quality) {
        ensure!(
            stored.steps[..3].iter().all(|step| matches!(
                step.status,
                sandhill_proto::GuidedStatus::Done | sandhill_proto::GuidedStatus::Warning
            )),
            "Confirm Your images, Channels, and Your samples before checking the images."
        );
    }
    match work {
        Work::Calibrate(revision, settings) => calibration::validate(&stored, *revision, settings)?,
        Work::Tissue(revision, ..) => analysis::revision(&stored, *revision)?,

        Work::Areas(revision, request) => {
            areas::can_run(&stored, *revision, &request.settings, &request.thresholds)?
        }
        _ => cells::can_run(&stored, work)?,
    }
    ensure!(
        interpreter()?.is_some(),
        "Make sandhill-imaging to read these images."
    );
    Ok(())
}

pub(crate) fn temp_files(root: &Path) -> Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    match std::fs::DirBuilder::new().mode(0o700).create(root) {
        Ok(()) => (),
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => (),
        Err(err) => return Err(err.into()),
    }
    ensure!(
        root.symlink_metadata()?.is_dir(),
        "The image cache points outside its folder."
    );
    Ok(())
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(OsStr::to_str)
        .unwrap_or_default()
        .to_ascii_lowercase()
}
