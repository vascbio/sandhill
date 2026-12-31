//! The cells and markers steps use immutable, revision-addressed results.

mod corrections;
mod statistics;

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use sandhill_proto::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::{Builder, TempDir};

use super::analysis::{
    advance, imaging, marker_channel, read, revision, source_channel, template, worker_lock,
};
use super::{Tools, Work, interpreter, run, temp_files};
use crate::quick::guided::record_lock;

pub(crate) use corrections::{apply_qupath, edit, undo};
pub(super) use statistics::{compare, put_away, report};
pub(crate) use statistics::{comparison_plan, preview_superplots};

const CHANNELS: usize = 1;
const SAMPLES: usize = 2;
const QUALITY: usize = 3;
const FIND: usize = 4;
const CHECK: usize = 5;
const POSITIVE: usize = 6;
const COMPARE: usize = 8;
const REPORT: usize = 9;

#[derive(Clone, Deserialize, Serialize)]
struct FoundField {
    field: String,
    folder: String,
    cells: u32,
    #[serde(default)]
    ungraded: u32,
    autofluorescence: u32,
    background: BTreeMap<u32, f64>,
    diameter_um: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    original_folder: Option<String>,
}

#[derive(Deserialize, Serialize)]
struct CellRun {
    settings: FindCellSettings,
    device: String,
    model: Option<Value>,
    version: String,
    runtime_version: String,
    fields: Vec<FoundField>,
}

#[derive(Default, Deserialize, Serialize)]
struct Finding {
    full: Option<CellRun>,
    trial: Option<CellRun>,
    #[serde(default)]
    classical_trial: Option<CellRun>,
    #[serde(default)]
    trial_agreement: Option<Value>,
    #[serde(default)]
    can_try_other_fields: bool,
}

pub(super) fn ready(analysis: &GuidedAnalysis, step: usize) -> bool {
    matches!(
        analysis.steps[step].status,
        GuidedStatus::Done | GuidedStatus::Warning
    )
}

pub(super) fn invalidate(analysis: &mut GuidedAnalysis, first: usize) {
    for step in &mut analysis.steps[first..] {
        if step.status != GuidedStatus::NotRun {
            step.status = GuidedStatus::OutOfDate;
        }
    }
}

pub(super) fn forget_trial(analysis: &mut GuidedAnalysis) {
    if let Some(facts) = analysis.steps[FIND].facts.as_object_mut() {
        facts.remove("trial");
        facts.remove("classical_trial");
        facts.remove("trial_agreement");
        facts.remove("can_try_other_fields");
    }
}

fn finding(analysis: &GuidedAnalysis) -> Result<Finding> {
    let facts = &analysis.steps[FIND].facts;
    Ok(if facts.is_null() {
        Finding::default()
    } else {
        serde_json::from_value(facts.clone())?
    })
}

fn full_run(analysis: &GuidedAnalysis) -> Result<Finding> {
    ensure!(ready(analysis, FIND), "Find the cells first.");
    finding(analysis)
}

pub(super) fn refresh_brightness(
    record: &Path,
    project: &Path,
    analysis: &mut GuidedAnalysis,
) -> Result<Option<TempDir>> {
    if !ready(analysis, FIND) {
        return Ok(None);
    }
    let mut facts = finding(analysis)?;
    let Some(found) = facts.full.as_mut() else {
        return Ok(None);
    };
    let dir = bundle(project, "cells", "calibrated-")?;
    let exclusions = analysis.steps[CHECK].facts["excluded_regions"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    for (index, entry) in found.fields.iter_mut().enumerate() {
        let field = super::areas::field(imaging(analysis), &entry.field)?;
        let data = field_job(project, analysis, field, &found.settings)?;
        let folder = dir.path().join(format!("field-{}", index + 1));
        temp_files(&folder)?;
        let source = checked_path(project, &entry.folder)?;
        let mut measured: Value = run(
            record,
            project,
            &json!({"task":"remeasure_cells","source":source,
            "field":data,"settings":found.settings,"regions":region_polygons(&exclusions,&field.id),"output":folder}),
        )?;
        measured["field"] = json!(entry.field);
        measured["folder"] = json!(relative(project, &folder)?);
        measured["original_folder"] =
            json!(entry.original_folder.as_ref().unwrap_or(&entry.folder));
        measured["diameter_um"] = json!(entry.diameter_um);
        *entry = serde_json::from_value(measured)?;
    }
    analysis.steps[FIND].outputs = found
        .fields
        .iter()
        .map(|e| format!("{}/cells.tif", e.folder))
        .collect();
    let updated = check_data(record, project, analysis, found)?;
    analysis.steps[CHECK].facts["autofluorescence"] = updated["autofluorescence"].clone();
    analysis.steps[CHECK].facts["bleed_through"] = updated["bleed_through"].clone();
    analysis.steps[FIND].facts = json!(facts);
    Ok(Some(dir))
}

pub(super) fn qupath_source(
    project: &Path,
    analysis: &GuidedAnalysis,
    field: &str,
) -> Result<Option<PathBuf>> {
    if !ready(analysis, FIND) {
        return Ok(None);
    }
    finding(analysis)?
        .full
        .and_then(|run| run.fields.into_iter().find(|entry| entry.field == field))
        .map(|entry| checked_path(project, &entry.folder))
        .transpose()
}

fn chosen_markers(analysis: &GuidedAnalysis) -> Result<Vec<CellMarkerUse>> {
    let Some(choices) = analysis.steps[CHANNELS].facts.get("positive_cells") else {
        return Ok(Vec::new());
    };
    Ok(serde_json::from_value(choices.clone())?)
}

pub(crate) fn set_markers(
    project: &Path,
    expected: u64,
    markers: Vec<CellMarkerUse>,
) -> Result<GuidedImaging> {
    let _guard = record_lock(project)?;
    let mut analysis = read(project)?;
    revision(&analysis, expected)?;
    ensure!(ready(&analysis, CHANNELS), "Confirm Channels first.");
    let state = imaging(&analysis);
    let mut present = HashSet::new();
    for row in &markers {
        ensure!(
            present.insert(row.channel)
                && state
                    .channel_map
                    .get(row.channel as usize)
                    .is_some_and(|m| m.use_as == ImageChannelUse::Marker),
            "Choose Positive cells once for each marker channel."
        );
    }
    // "Not counted" for every marker is a choice too (a vessels-only
    // analysis): an empty list is saved once, not taken as nothing chosen.
    let saved = analysis.steps[CHANNELS]
        .facts
        .get("positive_cells")
        .is_some();
    if saved && chosen_markers(&analysis)? == markers {
        return Ok(imaging(&analysis).clone());
    }
    analysis.steps[CHANNELS].facts["positive_cells"] = json!(markers);
    invalidate(&mut analysis, FIND);
    forget_trial(&mut analysis);
    advance(project, analysis)
}

pub(super) fn suggested_compartments(markers: &[ImageMarker]) -> Vec<Value> {
    markers
        .iter()
        .enumerate()
        .filter(|(_, marker)| marker.use_as == ImageChannelUse::Marker)
        .map(|(i, marker)| {
            // The same list as the Channels screen's live Guess.
            let compartment = CellCompartment::guess(&marker.marker);
            json!({"channel":i,"compartment":compartment,
                "guess":compartment == CellCompartment::Nucleus})
        })
        .collect()
}

pub(super) fn suggested_areas(markers: &[ImageMarker]) -> Vec<Value> {
    let rows = markers
        .iter()
        .enumerate()
        .filter(|(_, m)| m.use_as == ImageChannelUse::Marker);
    let cover = rows
        .clone()
        .find(|(_, m)| AreaRole::guess(&m.marker) == AreaRole::Coverage)
        .map(|(i, _)| i);
    rows.filter(|(_, m)| AreaRole::guess(&m.marker) == AreaRole::Vessels)
        .map(|(i, _)| json!({"channel":i,"vessels":true,"positive_area":true,"coverage":cover,"guess":true}))
        .collect()
}

pub(super) fn can_run(analysis: &GuidedAnalysis, work: &Work) -> Result<()> {
    match work {
        Work::Find(expected, settings, trial, replace_fixes) => {
            revision(analysis, *expected)?;
            if analysis.kind == GuidedKind::Brightfield {
                ensure!(
                    settings
                        .dab_rule
                        .as_ref()
                        .is_some_and(|rule| rule.iter().all(|s| !s.trim().is_empty()
                            && s.len() <= 2048
                            && !s.contains(char::is_control))),
                    "Enter a marker, batch, eligibility rule and control examples before marking."
                );
                ensure!(
                    !*trial
                        && !*replace_fixes
                        && finding(analysis)?.full.is_none()
                        && settings.finder == CellFinder::Classical
                        && settings.growth_um == 0.
                        && matches!(settings.background, CellBackground::PerField),
                    "Prepare empty fields once for manual DAB scoring."
                );
            }
            ensure!(
                *trial || *replace_fixes || cell_fixes(analysis).is_empty(),
                "Confirm Find Again before dropping the saved cell fixes."
            );
            ensure!(
                ready(analysis, QUALITY),
                "Run Image quality before finding cells."
            );
            ensure!(
                imaging(analysis)
                    .channel_map
                    .iter()
                    .any(|m| m.use_as == ImageChannelUse::Nuclei),
                "Choose a nuclei channel in Channels."
            );
            let finite = |n: f64, ceiling| n.is_finite() && (0.0..=ceiling).contains(&n);
            ensure!(
                finite(settings.min_nucleus_um2, 1_000_000.0)
                    && finite(settings.growth_um, 100.0)
                    && settings
                        .nucleus_diameter_um
                        .is_none_or(|n| n >= 0.1 && finite(n, 200.0)),
                "Enter a positive nucleus diameter and valid area and growth in µm."
            );
            if settings.device == CellDevice::Nvidia {
                ensure!(
                    settings.finder == CellFinder::InstanSeg,
                    "The reviewed NVIDIA tools use InstanSeg."
                );
                super::addons::cuda()?;
            }
            if let CellBackground::RollingBall { radius_um } = settings.background {
                ensure!(
                    (0.1..=200.0).contains(&radius_um),
                    "Enter a rolling-ball radius between 0.1 and 200 µm."
                );
            }
        }
        Work::TryOtherFields(expected) => {
            revision(analysis, *expected)?;
            let trial = finding(analysis)?
                .trial
                .context("Try on a Few Fields first.")?;
            ensure!(
                can_try_other_fields(imaging(analysis), &trial.fields),
                "There is no other field available for this trial."
            );
            can_run(
                analysis,
                &Work::Find(*expected, trial.settings, true, false),
            )?;
        }
        Work::Compare(expected, comparison) => {
            revision(analysis, *expected)?;
            ensure!(
                ready(analysis, POSITIVE) || super::areas::ready(analysis),
                "Confirm Positive cells or measure Positive areas before comparing groups."
            );
            statistics::validate_comparison(analysis, comparison)?;
        }
        Work::Report(expected, _, vessel) => {
            revision(analysis, *expected)?;
            ensure!(
                ready(analysis, POSITIVE) || super::areas::ready(analysis),
                "Confirm Positive cells or measure Positive areas before writing the report."
            );
            if let Some(channel) = vessel {
                ensure!(
                    super::areas::ready(analysis)
                        && super::areas::choices(analysis)?
                            .iter()
                            .any(|marker| marker.channel == *channel && marker.vessels),
                    "Measure this vessel marker before drawing its outlines."
                );
            }
        }
        _ => (),
    }
    Ok(())
}

pub(super) fn bundle(project: &Path, collection: &str, prefix: &str) -> Result<TempDir> {
    let results = project.join("results");
    temp_files(&results)?;
    let folder = results.join(collection);
    temp_files(&folder)?;
    Ok(Builder::new().prefix(prefix).tempdir_in(folder)?)
}

pub(super) fn relative(project: &Path, path: &Path) -> Result<String> {
    Ok(path
        .strip_prefix(project)?
        .to_str()
        .context("The results path is not UTF-8.")?
        .into())
}

pub(super) fn checked_path(project: &Path, relative: &str) -> Result<PathBuf> {
    let project = project.canonicalize()?;
    let path = project.join(relative);
    ensure!(
        relative.starts_with("results/")
            && Path::new(relative)
                .components()
                .all(|part| matches!(part, std::path::Component::Normal(_)))
            && path.canonicalize()? == path,
        "The saved result has moved outside its analysis."
    );
    Ok(path)
}

fn field_job(
    project: &Path,
    analysis: &GuidedAnalysis,
    field: &ImageField,
    settings: &FindCellSettings,
) -> Result<Value> {
    let state = imaging(analysis);
    let reference = template(&state.fields).context("No channels are available.")?;
    let source = |i, marker| marker_channel(marker, reference, field, i);
    let mut nuclei = None;
    let mut edges = Vec::new();
    let mut measurements = Vec::new();
    let choices = chosen_markers(analysis)?;
    for (i, marker) in state.channel_map.iter().enumerate() {
        let candidate = source(i, marker);
        let auto = !field.dab()
            && (marker.use_as == ImageChannelUse::Marker
                || (marker.use_as == ImageChannelUse::NotUsed
                    && marker.marker.to_ascii_lowercase().contains("unstained")));
        match marker.use_as {
            ImageChannelUse::Nuclei => nuclei = candidate,
            ImageChannelUse::CellEdge
                if settings.preparation == CellPreparation::Culture
                    && settings.finder != CellFinder::Classical =>
            {
                edges.extend(candidate)
            }
            _ => (),
        }
        let compartment = choices
            .iter()
            .find(|c| c.channel as usize == i)
            .map_or(CellCompartment::WholeCell, |c| c.compartment);
        if marker.use_as != ImageChannelUse::NotUsed || auto {
            measurements.push(
                json!({"channel":i,"source":candidate,"compartment":compartment,
                                     "auto":auto}),
            );
        }
    }
    let spacing = if field.dab() {
        [Some(1.), Some(1.)]
    } else {
        state.settings.pixel_um(field)
    };
    ensure!(
        spacing.iter().all(Option::is_some),
        "Enter a pixel size for {}.",
        field.name
    );
    let nuclei = nuclei.context(format!(
        "Say which channel contains the nuclei in {}.",
        field.name
    ))?;
    let planes = field
        .planes
        .iter()
        .map(|plane| source_channel(project, analysis, plane))
        .collect::<Result<Vec<_>>>()?;
    Ok(
        json!({"id":field.id,"dab":field.dab(),"pixels":field.dab() && state.settings.manual_pixel_um.is_none(),"planes":planes,"width":field.width,"height":field.height,"slices":field.slices,
        "nuclei":nuclei,"edges":edges,"measurements":measurements,"spacing":spacing,
        "sharpest":field.sharpest,"sum_first":field.sum_first,"sum_count":field.sum_count,
        "projection":state.settings.projection,"display_only":field.display_only,
        "correction":super::calibration::for_field(analysis,field)?}),
    )
}

fn sample_fields(state: &GuidedImaging) -> impl Iterator<Item = &ImageField> {
    state.fields.iter().filter(|f| {
        f.exclusion.is_none()
            && f.role == ImageRole::Sample
            && state
                .samples
                .rows
                .iter()
                .any(|row| row.sample == f.sample && row.keep)
    })
}

fn seed(field: &str, salt: &str) -> u64 {
    let hash = Sha256::digest(format!("{salt}:{field}"));
    u64::from_le_bytes(hash[..8].try_into().expect("sha256 prefix"))
}

fn can_try_other_fields(state: &GuidedImaging, previous: &[FoundField]) -> bool {
    sample_fields(state).any(|field| previous.iter().all(|used| used.field != field.id))
}

fn select_trials<'a>(state: &'a GuidedImaging, previous: &[FoundField]) -> Vec<&'a ImageField> {
    let mut fields: Vec<_> = sample_fields(state).collect();
    fields.sort_by_key(|field| {
        (
            previous.iter().any(|used| used.field == field.id),
            seed(&field.id, "trial"),
        )
    });
    let mut seen = HashSet::new();
    fields
        .into_iter()
        .filter(|f| seen.insert(&f.sample))
        .take(3)
        .collect()
}

fn progress_path(project: &Path) -> PathBuf {
    project.join(".sandhill/image-cell-job.json")
}

fn save_progress(project: &Path, progress: &Value) -> Result<()> {
    crate::files::write_atomic(&progress_path(project), &serde_json::to_vec(progress)?)
}

pub(crate) fn progress(project: &Path, running: bool) -> Result<Value> {
    read(project)?;
    let mut progress = match fs::read(progress_path(project)) {
        Ok(bytes) => serde_json::from_slice::<Value>(&bytes)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Value::Null),
        Err(error) => return Err(error.into()),
    };
    if progress["state"] == "running" && !running {
        progress["state"] = json!("stopped");
        progress["failure"] =
            json!({"kind":"interrupted","message":"The cell job ended before it could finish."});
    }
    Ok(progress)
}

pub(super) fn failure_kind(error: &anyhow::Error, device: &str) -> &'static str {
    let text = format!("{error:#}").to_lowercase();
    if text.contains("macos 14") {
        "mac_too_old"
    } else if text.contains("no cells were found in any sample field") {
        "no_cells"
    } else if text.contains("checksum") || text.contains("model is missing or has changed") {
        "checksum"
    } else if matches!(device, "mps" | "cuda")
        && (text.contains("mps")
            || text.contains("cuda")
            || text.contains("gpu acceleration")
            || text.contains("out of memory")
            || text.contains("metal"))
    {
        "graphics_chip"
    } else if matches!(
        error.downcast_ref::<ureq::Error>(),
        Some(
            ureq::Error::Io(_)
                | ureq::Error::Timeout(_)
                | ureq::Error::HostNotFound
                | ureq::Error::ConnectionFailed
                | ureq::Error::Tls(_)
        )
    ) || [
        "network",
        "couldn't download",
        "connection",
        "timed out",
        "resolve host",
    ]
    .iter()
    .any(|msg| text.contains(msg))
    {
        "no_network"
    } else if [
        "import",
        "module named",
        "check and repair",
        "microscope image reader",
        "sandhill-imaging",
    ]
    .iter()
    .any(|msg| text.contains(msg))
    {
        "environment"
    } else {
        "field_error"
    }
}

fn cell_device(settings: &FindCellSettings) -> &'static str {
    if settings.device == CellDevice::Nvidia {
        "cuda"
    } else if cfg!(target_os = "macos")
        && settings.finder != CellFinder::Classical
        && settings.device == CellDevice::Default
    {
        "mps"
    } else {
        "cpu"
    }
}

pub(super) fn find(record: &Path, project: &Path, work: &Work) -> Result<()> {
    let _worker = worker_lock(project)?;
    let previous;
    let retry;
    let work = if let Work::TryOtherFields(expected) = work {
        let analysis = read(project)?;
        can_run(&analysis, work)?;
        let last = finding(&analysis)?
            .trial
            .context("Try on a Few Fields first.")?;
        retry = Work::Find(*expected, last.settings, true, false);
        previous = last.fields;
        &retry
    } else {
        previous = Vec::new();
        work
    };
    let Work::Find(expected, settings, trial, _) = work else {
        unreachable!()
    };
    let device = cell_device(settings);
    let mut progress = json!({"state":"running","device":device,"finder":settings.finder,
        "revision":expected,"trial":trial,"elapsed_seconds":0,"fields":[]});
    save_progress(project, &progress)?;
    let outcome = find_run(record, project, settings, work, &previous, &mut progress);
    progress["state"] = json!(if outcome.is_ok() { "done" } else { "failed" });
    if outcome.is_ok()
        && progress["fields"]
            .as_array()
            .is_some_and(|rows| rows.iter().any(|row| row["state"] == "empty"))
    {
        progress["warning"] =
            json!({"kind":"no_cells","message":"No cells were found in one or more fields."});
    }
    if let Err(error) = &outcome {
        progress["failure"] = json!({"kind":failure_kind(error, device),"message":format!("{error:#}"),
            "devices": if failure_kind(error, device) == "graphics_chip" { json!(["cpu",if device == "cuda" { "nvidia" } else { "default" }]) } else { json!([]) }});
    }
    save_progress(project, &progress)?;
    outcome
}

fn cell_fixes(analysis: &GuidedAnalysis) -> serde_json::Map<String, Value> {
    analysis.steps[CHECK].facts["corrections"]
        .as_object()
        .cloned()
        .unwrap_or_default()
}

fn find_run(
    record: &Path,
    project: &Path,
    settings: &FindCellSettings,
    work: &Work,
    previous: &[FoundField],
    progress: &mut Value,
) -> Result<()> {
    let Work::Find(expected, _, trial, _) = work else {
        unreachable!()
    };
    let (expected, trial) = (*expected, *trial);
    let mut analysis = read(project)?;
    can_run(&analysis, work)?;
    let state = imaging(&analysis);
    let device = cell_device(settings);
    let exclusions = analysis.steps[CHECK].facts["excluded_regions"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    let local = if settings.finder == CellFinder::Classical {
        let (python, lease) =
            interpreter()?.context("Make sandhill-imaging before finding cells.")?;
        if lease.is_some() {
            let prefix = python
                .parent()
                .and_then(Path::parent)
                .context("Couldn't find the imaging environment.")?;
            ensure!(
                super::probe_classical(prefix),
                "Review the classical cell tools in sandhill-imaging. Use Check and Repair if they were already added."
            );
        }
        None
    } else {
        let (python, lease) =
            interpreter()?.context("Make sandhill-imaging before finding cells.")?;
        let prefix = python
            .parent()
            .and_then(Path::parent)
            .context("Couldn't find the imaging environment.")?;
        Some((Tools::for_finder(settings.finder).model(prefix)?, lease))
    };
    let model_path = local.as_ref().map(|((path, ..), _)| path);
    let model = local.as_ref().map(|((_, name, version, checksum), _)| {
        json!({"name":name,"version":version,"sha256":checksum})
    });
    let version = super::environment::finder_version(settings.finder);
    let fields = if trial {
        select_trials(state, previous)
    } else {
        let mut selected: Vec<_> = sample_fields(state)
            .chain(state.fields.iter().filter(|f| {
                f.exclusion.is_none() && matches!(f.role, ImageRole::NoPrimary | ImageRole::Isotype)
            }))
            .collect();
        selected.sort_by_key(|f| (f.role != ImageRole::Sample, &f.sample, &f.id));
        selected
    };
    ensure!(
        fields.iter().any(|f| f.role == ImageRole::Sample),
        "Keep at least one field from a sample."
    );
    let outputs = bundle(project, "cells", if trial { "trial-" } else { "found-" })?;
    let total = fields
        .iter()
        .filter(|f| f.role == ImageRole::Sample)
        .map(|f| &f.sample)
        .collect::<HashSet<_>>()
        .len();
    progress["fields"] = json!(
        fields
            .iter()
            .map(|f| json!({"field":f.id, "sample":f.sample, "role":f.role, "state":"waiting"}))
            .collect::<Vec<_>>()
    );
    save_progress(project, progress)?;
    println!(
        "Finding cells on {}.",
        match device {
            "mps" => "Apple's graphics chip",
            "cuda" => "an NVIDIA card",
            _ => "the processor",
        }
    );
    let mut samples = HashSet::new();
    let started = std::time::Instant::now();
    let mut found = Vec::new();
    let mut runtime_version = String::new();
    let mut skipped = Vec::new();
    let mut classical = Vec::new();
    let mut matched = 0u64;
    let mut reference_count = 0u64;
    let mut found_in_sample = false;
    for (index, field) in fields.into_iter().enumerate() {
        progress["fields"][index]["state"] = json!("running");
        progress["elapsed_seconds"] = json!(started.elapsed().as_secs());
        save_progress(project, progress)?;
        println!("Finding cells in {}.", field.name);
        if field.role == ImageRole::Sample && samples.insert(&field.sample) {
            println!(
                "Sample {} of {total} · finding cells · {}s so far · {}",
                samples.len(),
                started.elapsed().as_secs(),
                field.sample
            );
        }
        let data = match field_job(project, &analysis, field, settings) {
            Ok(data) => data,
            Err(error) if field.role != ImageRole::Sample => {
                skipped.push(format!("Control {} was skipped ({error}).", field.name));
                progress["fields"][index]["state"] = json!("skipped");
                continue;
            }
            Err(error) => return Err(error),
        };
        let folder = outputs.path().join(format!("field-{}", index + 1));
        temp_files(&folder)?;
        let mut parameters = settings.clone();
        if analysis.kind != sandhill_proto::GuidedKind::Brightfield
            && parameters.nucleus_diameter_um.is_none()
            && let Some(estimate) = found_diameter(&found)
        {
            parameters.nucleus_diameter_um = Some(estimate);
        }
        let mut result: Value = run(
            record,
            project,
            &json!({"task":"find_cells","field":data,
            "settings":parameters,"device":device,"model":model_path,"output":folder,
            "regions":region_polygons(&exclusions, &field.id)}),
        )
        .with_context(|| format!("Couldn't find cells in {}.", field.name))?;
        runtime_version = result["runtime_version"]
            .as_str()
            .unwrap_or_default()
            .into();
        result["field"] = json!(field.id);
        result["folder"] = json!(relative(project, &folder)?);
        progress["fields"][index]["cells"] = result["cells"].clone();
        progress["fields"][index]["state"] = json!(if result["cells"] == 0 && !field.dab() {
            "empty"
        } else {
            "done"
        });
        if result["cells"] == 0 && !field.dab() {
            skipped.push(format!("No cells were found in {}.", field.name));
        } else if field.role == ImageRole::Sample {
            found_in_sample = true;
        }
        found.push(serde_json::from_value(result)?);
        if trial && settings.finder == CellFinder::InstanSeg {
            parameters.finder = CellFinder::Classical;
            let classical_folder = outputs.path().join(format!("classical-{}", index + 1));
            temp_files(&classical_folder)?;
            let mut alternate: Value = run(
                record,
                project,
                &json!({"task":"find_cells","field":data,
                "settings":parameters,"device":"cpu","output":classical_folder,
                "regions":region_polygons(&exclusions, &field.id)}),
            )?;
            let overlap: [u64; 2] = run(
                record,
                project,
                &json!({"task":"nucleus_agreement",
                "reference":folder.join("nuclei.tif"),"classical":classical_folder.join("nuclei.tif")}),
            )?;
            matched += overlap[0];
            reference_count += overlap[1];
            alternate["field"] = json!(field.id);
            alternate["folder"] = json!(relative(project, &classical_folder)?);
            classical.push(serde_json::from_value::<FoundField>(alternate)?);
        }
        progress["elapsed_seconds"] = json!(started.elapsed().as_secs());
        save_progress(project, progress)?;
    }
    ensure!(found_in_sample, "No cells were found in any sample field.");
    let result = CellRun {
        settings: settings.clone(),
        device: device.into(),
        model,
        version,
        runtime_version,
        fields: found,
    };
    let mut facts = finding(&analysis)?;
    if trial {
        let more = can_try_other_fields(state, &result.fields);
        facts.trial = Some(result);
        let scipy = super::environment::finder_version(CellFinder::Classical);
        facts.classical_trial = (!classical.is_empty()).then(|| CellRun {
            settings: FindCellSettings {
                finder: CellFinder::Classical,
                ..settings.clone()
            },
            device: "cpu".into(),
            model: None,
            version: scipy.clone(),
            runtime_version: scipy,
            fields: classical,
        });
        facts.trial_agreement = (reference_count > 0).then(|| {
            json!({"matched":matched,
            "reference":reference_count,"share":matched as f64/reference_count as f64,
            "suggest_classical":matched as f64/reference_count as f64 >= 0.95})
        });
        facts.can_try_other_fields = more;
    } else {
        let mut data = check_data(record, project, &analysis, &result)?;
        let prior = cell_fixes(&analysis);
        let mut dropped = analysis.steps[CHECK].facts["dropped_fixes"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        if !prior.is_empty() {
            dropped.push(json!({"revision":expected,"fixes":prior}));
        }
        data["dropped_fixes"] = json!(dropped);
        data["undone_fixes"] = analysis.steps[CHECK].facts["undone_fixes"].clone();
        data["corrections"] = json!({});
        data["excluded_regions"] = json!(exclusions);
        let count: u64 = result.fields.iter().map(|f| u64::from(f.cells)).sum();
        analysis.steps[FIND].status = if !skipped.is_empty() {
            GuidedStatus::Warning
        } else {
            GuidedStatus::Done
        };
        analysis.steps[FIND].sentence = Some(format!(
            "{count} cells found in {} fields, including any controls.",
            result.fields.len()
        ));
        if settings.dab_rule.is_some() && analysis.kind == GuidedKind::Brightfield {
            analysis.steps[FIND].sentence = Some(format!(
                "{} fields prepared for manual grading.",
                result.fields.len()
            ));
        }
        analysis.steps[FIND].checks = skipped.into_iter().map(warning).collect();
        analysis.steps[FIND].methods = Some(find_methods(&analysis, &result));
        analysis.steps[FIND].outputs = result
            .fields
            .iter()
            .map(|field| format!("{}/cells.tif", field.folder))
            .collect();
        invalidate(&mut analysis, CHECK);
        analysis.steps[CHECK].status = GuidedStatus::NotRun;
        analysis.steps[CHECK].facts = data;
        facts.full = Some(result);
        facts.trial = None;
        facts.classical_trial = None;
        facts.trial_agreement = None;
        facts.can_try_other_fields = false;
    }
    analysis.steps[FIND].facts = serde_json::to_value(facts)?;
    let _guard = record_lock(project)?;
    revision(&read(project)?, expected)?;
    advance(project, analysis)?;
    let _ = outputs.keep();
    Ok(())
}

fn found_diameter(found: &[FoundField]) -> Option<f64> {
    found.iter().find_map(|field| field.diameter_um)
}

fn find_methods(analysis: &GuidedAnalysis, run: &CellRun) -> String {
    if analysis.kind == sandhill_proto::GuidedKind::Brightfield {
        return "A reader marked nuclei or reviewed imported outlines and assigned DAB grades from 0 to 3. Stain separation was for display only.".into();
    }
    let state = imaging(analysis);
    let finder = match run.settings.finder {
        CellFinder::InstanSeg => "InstanSeg",
        CellFinder::Cellpose => "Cellpose",
        CellFinder::Classical => "Gaussian smoothing, Otsu threshold and distance watershed",
    };
    let projection = if state.settings.projection == ImageProjection::Sharpest {
        "the selected sharpest plane"
    } else {
        "maximum projections for finding and matched-slice sum projections for brightness"
    };
    let model = run
        .model
        .as_ref()
        .map(|m| {
            format!(
                " Model {} {} (weights SHA-256 {}).",
                m["name"].as_str().unwrap_or_default(),
                m["version"].as_str().unwrap_or_default(),
                m["sha256"].as_str().unwrap_or_default()
            )
        })
        .unwrap_or_default();
    let background = match run.settings.background {
        CellBackground::RollingBall { radius_um } => {
            format!("Local background was subtracted using a rolling ball with a radius of {radius_um} µm.")
        }
        CellBackground::PerField if run.settings.preparation == CellPreparation::Culture => {
            "Background was the median outside the cells, per channel and field.".into()
        }
        CellBackground::PerField => {
            "Background was the median of the darkest tenth of the estimated tissue, per channel and field.".into()
        }
    };
    format!(
        "Cells were found by {finder} ({}; runtime {}) on {} from {projection}.{} The minimum nuclear area was {} µm². The nucleus diameter was {} µm and nuclei were grown by up to {} µm where no whole-cell edge was used. {background}",
        run.version,
        run.runtime_version,
        run.device,
        model,
        run.settings.min_nucleus_um2,
        run.settings
            .nucleus_diameter_um
            .or_else(|| found_diameter(&run.fields))
            .unwrap_or_default(),
        run.settings.growth_um
    )
}

pub(super) fn warning(text: String) -> GuidedCheck {
    GuidedCheck {
        outcome: GuidedOutcome::Warning,
        text,
    }
}

fn region_polygons(exclusions: &serde_json::Map<String, Value>, field: &str) -> Vec<Value> {
    exclusions
        .get(field)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.get("outline").cloned())
        .collect()
}

fn letters(mut index: usize) -> String {
    let mut label = String::new();
    loop {
        label.insert(0, char::from(b'A' + (index % 26) as u8));
        if index < 26 {
            return label;
        }
        index = index / 26 - 1;
    }
}

pub(super) fn blind_codes(analysis: &GuidedAnalysis) -> BTreeMap<String, String> {
    let mut map: BTreeMap<String, String> =
        serde_json::from_value(analysis.steps[CHECK].facts["blind_samples"].clone())
            .or_else(|_| {
                serde_json::from_value(analysis.steps[CHANNELS].facts["area_blind_samples"].clone())
            })
            .unwrap_or_default();
    let mut names: Vec<_> = imaging(analysis)
        .samples
        .rows
        .iter()
        .filter(|row| !map.contains_key(&row.sample))
        .map(|row| (&row.sample, uuid::Uuid::new_v4()))
        .collect();
    names.sort_by_key(|(_, key)| *key);
    for (name, _) in names {
        map.insert(name.clone(), letters(map.len()));
    }
    map
}

fn table_inputs(project: &Path, analysis: &GuidedAnalysis, found: &CellRun) -> Result<Vec<Value>> {
    let state = imaging(analysis);
    let codes = blind_codes(analysis);
    let regions = super::areas::regions(analysis)?;
    found
        .fields
        .iter()
        .map(|entry| {
            let field = state
                .fields
                .iter()
                .find(|f| f.id == entry.field)
                .context("A found field is no longer in the analysis.")?;
            let folder = checked_path(project, &entry.folder)?;
            let selected: Vec<_> = regions.iter().filter(|r| r.field == field.id && !r.exclude).collect();
            let exclusions: Vec<_> = regions.iter().filter(|r| r.field == field.id && r.exclude).collect();
            Ok(
                json!({"field":field.id,"folder":folder,"sample":field.sample,"role":field.role,"pixels":field.dab() && state.settings.manual_pixel_um.is_none(),
            "auto":state.settings.exclude_autofluorescence,
            "regions":selected,"exclusions":exclusions, "group":super::quality::group(state, field),"blind":codes.get(&field.sample)}),
            )
        })
        .collect()
}

fn check_data(
    record: &Path,
    project: &Path,
    analysis: &GuidedAnalysis,
    found: &CellRun,
) -> Result<Value> {
    let state = imaging(analysis);
    let channels: Vec<_> = state
        .channel_map
        .iter()
        .enumerate()
        .filter_map(|(i, row)| (row.use_as == ImageChannelUse::Marker).then_some(i))
        .collect();
    let mut facts: Value = run(
        record,
        project,
        &json!({"task":"check_cell_data",
        "fields":table_inputs(project, analysis, found)?,"channels":channels,
        "has_single_stained":super::calibration::recorded_pairs(analysis).as_array().is_some_and(|pairs| !pairs.is_empty()),
        "measured_bleed":super::calibration::uncorrected_pairs(analysis)}),
    )?;
    name_bleed(state, &mut facts["bleed_through"]);
    let mut candidates: Vec<_> = sample_fields(state).collect();
    candidates.sort_by_key(|f| seed(&f.id, "check"));
    let eligible = |f: &&ImageField| found.fields.iter().any(|entry| entry.field == f.id);
    let patches = sheet_patches(state, found, "check");
    let manual_patches: Vec<_> = candidates
        .iter()
        .copied()
        .filter(eligible)
        .take(3)
        .map(|f| patch(state, f, "manual"))
        .collect();
    facts["patches"] = json!(patches);
    facts["manual_patches"] = json!(manual_patches);
    facts["corrections"] = json!(cell_fixes(analysis));
    facts["excluded_regions"] = analysis.steps[CHECK]
        .facts
        .get("excluded_regions")
        .cloned()
        .unwrap_or_else(|| json!({}));
    facts["dropped_fixes"] = analysis.steps[CHECK]
        .facts
        .get("dropped_fixes")
        .cloned()
        .unwrap_or_else(|| json!([]));
    facts["undone_fixes"] = analysis.steps[CHECK]
        .facts
        .get("undone_fixes")
        .cloned()
        .unwrap_or_else(|| json!([]));
    facts["blind_samples"] = json!(blind_codes(analysis));
    let left_out = if state.settings.exclude_autofluorescence {
        found
            .fields
            .iter()
            .map(|f| u64::from(f.autofluorescence))
            .sum::<u64>()
    } else {
        0
    };
    facts["autofluorescence"] = json!({"exclude":state.settings.exclude_autofluorescence,
        "excluded_cells":left_out, "candidates":found.fields.iter().map(|f|u64::from(f.autofluorescence)).sum::<u64>()});
    Ok(facts)
}

fn sheet_patches(state: &GuidedImaging, found: &CellRun, salt: &str) -> Vec<CellPatch> {
    let fields: HashSet<_> = found.fields.iter().map(|row| row.field.as_str()).collect();
    let mut by_sample: BTreeMap<&str, Vec<&ImageField>> = BTreeMap::new();
    for field in sample_fields(state).filter(|field| fields.contains(field.id.as_str())) {
        by_sample.entry(&field.sample).or_default().push(field);
    }
    let mut patches = Vec::new();
    for fields in by_sample.values_mut() {
        fields.sort_by_key(|field| seed(&field.id, salt));
        for i in 0..3 {
            let candidate = patch(state, fields[i % fields.len()], &format!("{salt}-{i}"));
            if !patches.contains(&candidate) {
                patches.push(candidate);
            }
        }
    }
    patches
}

pub(crate) fn refresh_patches(project: &Path, expected: u64) -> Result<GuidedImaging> {
    let _worker = worker_lock(project)?;
    let _guard = record_lock(project)?;
    let mut analysis = read(project)?;
    revision(&analysis, expected)?;
    let found = full_run(&analysis)?.full.context("Find the cells first.")?;
    let state = imaging(&analysis);
    let previous: Vec<CellPatch> =
        serde_json::from_value(analysis.steps[CHECK].facts["patches"].clone())?;
    for _ in 0..8 {
        let patches = sheet_patches(state, &found, &uuid::Uuid::new_v4().to_string());
        if patches.len() != previous.len() || patches.iter().any(|patch| !previous.contains(patch))
        {
            analysis.steps[CHECK].facts["patches"] = json!(patches);
            return advance(project, analysis);
        }
    }
    anyhow::bail!("There are no other patches large enough to show in these fields.")
}

pub(super) fn apply_auto_switch(
    record: &Path,
    project: &Path,
    analysis: &mut GuidedAnalysis,
) -> Result<()> {
    if ready(analysis, FIND)
        && let Some(found) = finding(analysis)?.full
    {
        let fresh = check_data(record, project, analysis, &found)?;
        let step = &mut analysis.steps[CHECK];
        step.facts["autofluorescence"] = fresh["autofluorescence"].clone();
        step.facts["bleed_through"] = fresh["bleed_through"].clone();
        if matches!(step.status, GuidedStatus::Done | GuidedStatus::Warning) {
            step.checks = bleed_checks(&step.facts["bleed_through"]);
            step.status = if step.checks.is_empty() {
                GuidedStatus::Done
            } else {
                GuidedStatus::Warning
            };
            step.methods = Some(checked_methods(&step.facts));
        }
    }
    invalidate(analysis, POSITIVE);
    Ok(())
}

fn patch(state: &GuidedImaging, field: &ImageField, salt: &str) -> CellPatch {
    let [x, y] = state.settings.pixel_um(field);
    let side =
        |um: Option<f64>, size: u32| ((100.0 / um.unwrap_or(1.0)).round() as u32).clamp(1, size);
    let width = side(x, field.width);
    let height = side(y, field.height);
    let sample = seed(&field.id, salt);
    CellPatch {
        field: field.id.clone(),
        width,
        height,
        x: (sample % u64::from(field.width - width + 1)) as u32,
        y: ((sample >> 32) % u64::from(field.height - height + 1)) as u32,
    }
}

pub(crate) struct OutlineRequest {
    pub field: String,
    pub trial: bool,
    pub classical_trial: bool,
    pub at: [u32; 3],
    pub thresholds: [Option<CellThreshold>; 2],
    pub nucleus: bool,
}

fn view_run(analysis: &GuidedAnalysis, trial: bool, classical_trial: bool) -> Result<CellRun> {
    let facts = if trial {
        finding(analysis)?
    } else {
        full_run(analysis)?
    };
    (if trial && classical_trial {
        facts.classical_trial
    } else if trial {
        facts.trial
    } else {
        facts.full
    })
    .context("Find cells for this view first.")
}

pub(crate) fn cell_details(
    project: &Path,
    expected: u64,
    field: &str,
    cell: u32,
    trial: bool,
    classical_trial: bool,
) -> Result<Option<ImageCellDetails>> {
    let analysis = read(project)?;
    revision(&analysis, expected)?;
    let found = view_run(&analysis, trial, classical_trial)?;
    let row = found
        .fields
        .iter()
        .find(|row| row.field == field)
        .context("No cell outlines were found for this field.")?;
    let source = checked_path(project, &format!("{}/cells.csv", row.folder))?;
    let state = imaging(&analysis);
    // The per-field worker file starts with the ID and has only numbers
    // and fixed exclusion codes. Names are added in the combined table.
    let mut input = BufReader::new(fs::File::open(source)?);
    let mut header = String::new();
    input.read_line(&mut header)?;
    ensure!(
        header.starts_with("cell,"),
        "Invalid saved cell measurements."
    );
    let mut line = String::new();
    while input.read_line(&mut line)? > 0 {
        if line.split_once(',').and_then(|(id, _)| id.parse().ok()) == Some(cell) {
            let values: BTreeMap<_, _> = header
                .trim_end()
                .split(',')
                .zip(line.trim_end().split(','))
                .collect();
            let number = |key: &str| {
                values
                    .get(key)?
                    .parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite())
            };
            let excluded = match values.get("excluded").copied() {
                Some(reason) if !reason.is_empty() => Some(reason.into()),
                _ if state.settings.exclude_autofluorescence
                    && values.get("autofluorescent") == Some(&"1") =>
                {
                    Some("autofluorescence".into())
                }
                _ => None,
            };
            let mean = state
                .channel_map
                .iter()
                .enumerate()
                .filter(|(_, marker)| marker.use_as == ImageChannelUse::Marker)
                .filter_map(|(i, _)| Some((i as u32, number(&format!("mean_{i}"))?)))
                .collect();
            return Ok(Some(ImageCellDetails {
                cell,
                area_um2: number("area_um2")
                    .or_else(|| number("area_px2"))
                    .context("The measured cell area is missing.")?,
                nucleus_area_um2: number("nucleus_area_um2"),
                mean,
                excluded,
            }));
        }
        line.clear();
    }
    Ok(None)
}

pub(crate) fn found_cells(record: &Path, project: &Path, expected: u64) -> Result<ImageFoundCells> {
    let _worker = worker_lock(project)?;
    let analysis = read(project)?;
    revision(&analysis, expected)?;
    let found = view_run(&analysis, false, false)?;
    let inputs = table_inputs(project, &analysis, &found)?;
    let channels: Vec<_> = (0..imaging(&analysis).channel_map.len()).collect();
    let key = hex(&Sha256::digest(serde_json::to_vec(&(
        &inputs,
        &channels,
        found.settings.min_nucleus_um2,
    ))?));
    let tables = project.join("results/tables");
    temp_files(&project.join("results"))?;
    temp_files(&tables)?;
    let path = format!("results/tables/found-{key}");
    let folder = project.join(&path);
    let cells_table = format!("{path}/cells.csv");
    let summary = format!("{path}/nucleus-sizes.json");
    let nucleus_sizes = if folder.exists() {
        checked_path(project, &cells_table)?;
        serde_json::from_slice(&fs::read(checked_path(project, &summary)?)?)?
    } else {
        let output = bundle(project, "tables", ".found-")?;
        let sizes: Vec<ImageNucleusSizes> = run(
            record,
            project,
            &json!({"task":"found_cells",
            "output":output.path(), "fields":inputs, "channels":channels,
            "min_nucleus_um2":found.settings.min_nucleus_um2}),
        )?;
        crate::files::write_atomic(
            &output.path().join("nucleus-sizes.json"),
            &serde_json::to_vec(&sizes)?,
        )?;
        fs::rename(output.path(), &folder)?;
        sizes
    };
    Ok(ImageFoundCells {
        cells_table,
        min_nucleus_um2: found.settings.min_nucleus_um2,
        nucleus_sizes,
    })
}

pub(crate) fn outlines(
    record: &Path,
    project: &Path,
    request: OutlineRequest,
) -> Result<(PathBuf, u32, u32)> {
    let OutlineRequest {
        field,
        trial,
        classical_trial,
        at,
        thresholds,
        nucleus,
    } = request;
    let analysis = read(project)?;
    let state = imaging(&analysis);
    let found = view_run(&analysis, trial, classical_trial)?;
    let row = found
        .fields
        .iter()
        .find(|row| row.field == field)
        .context("No cell outlines were found for this field.")?;
    let image = state
        .fields
        .iter()
        .find(|row| row.id == field)
        .context("Unknown image field.")?;
    for value in thresholds.iter().flatten() {
        ensure!(
            value.value.is_finite()
                && chosen_markers(&analysis)?
                    .iter()
                    .any(|m| m.channel == value.channel),
            "Choose a measured marker and a finite threshold."
        );
    }
    let [level, x, y] = at;
    let scale = 1u32
        .checked_shl(level)
        .filter(|_| level <= 24)
        .context("Invalid outline zoom.")?;
    let at = |tile: u32| tile.checked_mul(IMAGE_TILE_SIZE)?.checked_mul(scale);
    let x = at(x)
        .filter(|x| *x < image.width)
        .context("The tile is outside this field.")?;
    let y = at(y)
        .filter(|y| *y < image.height)
        .context("The tile is outside this field.")?;
    let width = (image.width - x).div_ceil(scale).min(IMAGE_TILE_SIZE);
    let height = (image.height - y).div_ceil(scale).min(IMAGE_TILE_SIZE);
    let source = checked_path(project, &row.folder)?;
    let cache = source.join("tiles");
    temp_files(&cache)?;
    let auto = state.settings.exclude_autofluorescence;
    let key = Sha256::digest(serde_json::to_vec(&(
        x,
        y,
        level,
        &thresholds,
        image.dab(),
        auto,
        nucleus,
    ))?);
    let output = cache.join(format!("{}.bin", hex(&key)));
    if !output
        .symlink_metadata()
        .is_ok_and(|meta| meta.is_file() && meta.len() == u64::from(width * height) * 4)
    {
        let temporary = tempfile::NamedTempFile::new_in(cache)?;
        run::<()>(
            record,
            project,
            &json!({"task":"outlines","source":source,"dab":image.dab(),
            "output":temporary.path(),"x":x,"y":y,"width":width,"height":height,"scale":scale,"threshold":thresholds[0],
            "second_threshold":thresholds[1],"auto":auto,"nucleus":nucleus}),
        )?;
        temporary.persist(&output)?;
    }
    Ok((output, width, height))
}

pub(crate) fn confirm(
    record: &Path,
    project: &Path,
    expected: u64,
    hand_counts: &[HandCount],
) -> Result<GuidedImaging> {
    let _worker = worker_lock(project)?;
    let mut analysis = read(project)?;
    revision(&analysis, expected)?;
    let found = full_run(&analysis)?.full.context("Find the cells first.")?;
    if analysis.kind == GuidedKind::Brightfield {
        let remaining: u64 = found.fields.iter().map(|f| u64::from(f.ungraded)).sum();
        ensure!(
            remaining == 0,
            "{remaining} nuclei still need a grade. Open each marked field and grade or exclude them."
        );
    }
    let patches: Vec<CellPatch> =
        serde_json::from_value(analysis.steps[CHECK].facts["manual_patches"].clone())?;
    let mut used = Vec::new();
    let mut counts = Vec::new();
    for count in hand_counts {
        ensure!(
            patches.contains(&count.patch) && !used.contains(&count.patch),
            "Use each Count a Few by Hand patch once."
        );
        used.push(count.patch.clone());
        let CellPatch {
            ref field,
            x,
            y,
            width,
            height,
        } = count.patch;
        let area = |[px, py]: [f64; 2]| {
            (f64::from(x)..f64::from(x + width)).contains(&px)
                && (f64::from(y)..f64::from(y + height)).contains(&py)
        };
        ensure!(
            count.marks.len() <= 10_000 && count.marks.iter().copied().all(area),
            "Keep the hand-count marks inside their patch."
        );
        let entry = found
            .fields
            .iter()
            .find(|f| &f.field == field)
            .context("Unknown hand count field.")?;
        counts.push(json!({"patch":count.patch,"marks":count.marks,"source":checked_path(project,&entry.folder)?}));
    }
    let score: Value = if counts.is_empty() {
        Value::Null
    } else {
        run(
            record,
            project,
            &json!({"task":"hand_score","counts":counts,"auto":imaging(&analysis).settings.exclude_autofluorescence}),
        )?
    };
    let step = &mut analysis.steps[CHECK];
    step.facts["hand_counts"] = json!(hand_counts);
    step.facts["hand_score"] = score.clone();
    step.checks = bleed_checks(&step.facts["bleed_through"]);
    step.methods = Some(checked_methods(&step.facts));
    step.status = if step.checks.is_empty() {
        GuidedStatus::Done
    } else {
        GuidedStatus::Warning
    };
    invalidate(&mut analysis, POSITIVE);
    let _guard = record_lock(project)?;
    revision(&read(project)?, expected)?;
    advance(project, analysis)
}

fn checked_methods(facts: &Value) -> String {
    let mut counts = BTreeMap::new();
    for correction in facts["corrections"]
        .as_object()
        .into_iter()
        .flat_map(|f| f.values())
        .filter_map(Value::as_array)
        .flatten()
        .filter_map(|row| row["kind"].as_str())
    {
        *counts.entry(correction).or_insert(0) += 1;
    }
    let removed = counts.get("remove").copied().unwrap_or_default();
    let merged = counts.get("merge").copied().unwrap_or_default();
    let split = counts.get("split").copied().unwrap_or_default();
    let drawn = counts.get("draw").copied().unwrap_or_default();
    let left_out = facts["autofluorescence"]["excluded_cells"]
        .as_u64()
        .unwrap_or_default();
    let score = &facts["hand_score"];
    let manual = match (score["recall"].as_f64(), score["precision"].as_f64()) {
        (Some(recall), Some(precision)) => format!(
            " Found {:.1}% of hand-marked nuclei and {:.1}% of detections matched a hand mark.",
            recall * 100.0,
            precision * 100.0
        ),
        _ => String::new(),
    };
    format!(
        "Outlines were reviewed on up to three sampled patches per sample. Cell fixes removed {removed}, merged {merged}, split {split}, and drew {drawn}. {left_out} cells were left out by the autofluorescence switch.{manual}"
    )
}

fn bleed_checks(pairs: &Value) -> Vec<GuidedCheck> {
    let mut checks = super::calibration::warnings(pairs);
    checks.extend(pairs.as_array().into_iter().flatten().filter(|pair| pair["fraction"].is_null()).map(|pair| {
        let names = pair["markers"].as_array().into_iter().flatten()
            .filter_map(Value::as_str).collect::<Vec<_>>();
        let subject = if names.is_empty() { "Some marker pairs".into() } else { names.join(" and ") };
        warning(format!("{subject} rose and fell together. Single-stained controls can tell whether this is bleed-through."))
    }));
    checks
}

pub(super) fn name_bleed(state: &GuidedImaging, pairs: &mut Value) {
    for row in pairs.as_array_mut().into_iter().flatten() {
        row["markers"] = json!(
            row["channels"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_u64)
                .filter_map(|id| state.channel_map.get(id as usize))
                .map(|marker| &marker.marker)
                .collect::<Vec<_>>()
        );
    }
}

fn measured_bleed(
    pairs: &Value,
    saved: &[CellThreshold],
    double: Option<&DoublePositive>,
) -> Value {
    json!(
        pairs
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|pair| {
                let channels: Vec<_> = pair["channels"]
                    .as_array()?
                    .iter()
                    .filter_map(Value::as_u64)
                    .map(|id| id as u32)
                    .collect();
                let mut measures = Vec::new();
                for threshold in saved.iter().filter(|line| channels.contains(&line.channel)) {
                    measures.push(format!("positive_{}", threshold.channel));
                    measures.push(format!("brightness_{}", threshold.channel));
                }
                if double.is_some_and(|both| both.channels.iter().any(|id| channels.contains(id))) {
                    measures.push("double_positive".into());
                }
                if measures.is_empty() {
                    return None;
                }
                let mut row = pair.clone();
                row["measures"] = json!(measures);
                Some(row)
            })
            .collect::<Vec<_>>()
    )
}

fn marker_rows(analysis: &GuidedAnalysis) -> Result<Vec<Value>> {
    let state = imaging(analysis);
    Ok(chosen_markers(analysis)?.iter().map(|choice| {
        let marker = &state.channel_map[choice.channel as usize];
        json!({"channel":choice.channel,"marker":marker.marker,"compartment":choice.compartment})
    }).collect())
}

fn suggestions(
    record: &Path,
    project: &Path,
    analysis: &GuidedAnalysis,
    groups_hidden: bool,
    thresholds: &[CellThreshold],
) -> Result<Vec<Value>> {
    ensure!(
        ready(analysis, CHECK),
        "Confirm Check the cells before setting thresholds."
    );
    let found = full_run(analysis)?.full.context("Find the cells first.")?;
    if analysis.kind == GuidedKind::Brightfield {
        return Ok(vec![
            json!({"channel":1,"label":"Human grade","method":"manual","weak":false}),
        ]);
    }
    let markers = marker_rows(analysis)?;
    let mut seen = HashSet::new();
    ensure!(
        thresholds
            .iter()
            .all(|threshold| threshold.value.is_finite()
                && seen.insert(threshold.channel)
                && markers
                    .iter()
                    .any(|marker| marker["channel"] == threshold.channel)),
        "Set one finite threshold for each chosen marker."
    );
    run(
        record,
        project,
        &json!({"task":"thresholds","groups_hidden":groups_hidden,
        "markers":markers,"fields":table_inputs(project, analysis, &found)?,"thresholds":thresholds}),
    )
}

pub(crate) fn thresholds(
    record: &Path,
    project: &Path,
    expected: u64,
    groups_hidden: bool,
    thresholds: &[CellThreshold],
) -> Result<Vec<Value>> {
    let analysis = read(project)?;
    revision(&analysis, expected)?;
    suggestions(record, project, &analysis, groups_hidden, thresholds)
}

pub(crate) fn save_thresholds(
    record: &Path,
    project: &Path,
    expected: u64,
    groups_hidden: bool,
    thresholds: &[CellThreshold],
    double_positive: Option<DoublePositive>,
    dab_bands: Option<[f64; 2]>,
) -> Result<GuidedImaging> {
    let _worker = worker_lock(project)?;
    let mut analysis = read(project)?;
    revision(&analysis, expected)?;
    let found = full_run(&analysis)?.full.context("Find the cells first.")?;
    let suggested = suggestions(record, project, &analysis, true, thresholds)?;
    let mut saved = Vec::new();
    let mut facts = Vec::new();
    let mut checks = Vec::new();
    for row in suggested {
        let label = row["label"].as_str().unwrap_or("Marker");
        if row["histogram"]["cells"] == 0 {
            checks.push(warning(format!(
                "{label} has no usable brightness values and could not be classified."
            )));
            continue;
        }
        let mut line = thresholds
            .iter()
            .find(|t| row["channel"] == t.channel)
            .cloned()
            .with_context(|| format!("Confirm the threshold for {label}."))?;
        if line.method != CellThresholdMethod::Manual {
            ensure!(
                row["method"] == serde_json::to_value(line.method)?,
                "The threshold source for {label} changed."
            );
            ensure!(
                line.method != CellThresholdMethod::Otsu || row["weak"] != true,
                "{label} does not show two clear brightness groups. Confirm a threshold by eye."
            );
            line.value = row["suggestion"]
                .as_f64()
                .context("No automatic threshold is available.")?;
        }
        if row["method"] == "control" && row["weak"] == true {
            checks.push(warning(format!(
                "{label} has fewer than 200 usable negative-control cells."
            )));
        }
        facts.push(
            json!({"channel":line.channel,"value":line.value,"method":line.method,"marker":label,
            "control_cells":row["control_cells"],"control_fields":row["control_fields"],"control_level":row["control_level"],
            "coded_letters":blind_codes(&analysis),"groups_hidden":groups_hidden}),
        );
        saved.push(line);
    }
    if let Some(double) = &double_positive {
        ensure!(
            double.channels[0] != double.channels[1]
                && double
                    .channels
                    .iter()
                    .all(|c| saved.iter().any(|line| line.channel == *c)),
            "A double-positive share needs two different measured markers."
        );
    }
    let dab = analysis.kind == GuidedKind::Brightfield;
    ensure!(
        dab == dab_bands.is_some(),
        "Confirm the DAB strength lines."
    );
    if let Some([medium, strong]) = dab_bands {
        ensure!(
            matches!(saved.as_slice(),[line] if line.channel==1 && line.value==1. && medium==2. && strong==3.),
            "Use manual grades 0, 1, 2 and 3."
        );
    }
    let output = bundle(project, "tables", "image-cells-")?;
    let mut summary: Value = run(
        record,
        project,
        &json!({"task":"write_cell_tables","dab_bands":dab_bands,"output":output.path(),
        "thresholds":saved,"marker_names":saved.iter().map(|line| (line.channel, &imaging(&analysis).channel_map[line.channel as usize].marker)).collect::<BTreeMap<_,_>>(),"double_positive":double_positive,"fields":table_inputs(project, &analysis, &found)?,
            "channels": (0..imaging(&analysis).channel_map.len()).collect::<Vec<_>>() }),
    )?;
    if dab {
        summary["dab_bands"] = json!(dab_bands);
        summary["dab_rule"] = json!(found.settings.dab_rule);
        summary["patients_table"] = json!(relative(project, &output.path().join("patients.csv"))?);
    }
    summary["thresholds"] = json!(facts);
    summary["groups_hidden"] = json!(groups_hidden);
    summary["double_positive"] = json!(double_positive);
    let calibration = super::calibration::recorded_pairs(&analysis);
    let pairs = if calibration.as_array().is_some_and(|p| !p.is_empty()) {
        json!(super::calibration::uncorrected_pairs(&analysis))
    } else {
        analysis.steps[CHECK].facts["bleed_through"].clone()
    };
    summary["bleed_through"] = measured_bleed(&pairs, &saved, double_positive.as_ref());
    checks.extend(bleed_checks(&summary["bleed_through"]));
    if summary["qupath_agreement"]["disagreement"]
        .as_f64()
        .is_some_and(|v| v > 0.05)
    {
        checks.push(warning(format!(
            "Sandhill and QuPath disagreed on {:.1}% of comparable classifications.",
            100.0
                * summary["qupath_agreement"]["disagreement"]
                    .as_f64()
                    .unwrap()
        )));
    }
    let tables =
        ["cells.csv", "fields.csv"].map(|name| relative(project, &output.path().join(name)));
    let [cells, fields] = tables;
    let [cells, fields] = [cells?, fields?];
    summary["cells_table"] = json!(cells);
    summary["fields_table"] = json!(fields);
    let methods = facts
        .iter()
        .zip(&saved)
        .map(|(row, line)| {
            format!(
                "{} > {:.2} ({}, {} control cells)",
                row["marker"].as_str().unwrap_or("Marker"),
                line.value,
                row["method"].as_str().unwrap_or_default(),
                row["control_cells"]
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    let step = &mut analysis.steps[POSITIVE];
    step.status = if checks.is_empty() {
        GuidedStatus::Done
    } else {
        GuidedStatus::Warning
    };
    step.checks = checks;
    step.facts = summary;
    step.outputs = vec![cells, fields];
    if let Some(path) = step.facts["patients_table"].as_str() {
        step.outputs.push(path.to_owned());
    }
    step.figures.clear();
    step.methods = Some(format!(
        "One threshold on background-corrected mean brightness was applied across the experiment for each marker. Group names were {} while thresholds were set. {methods}.",
        if groups_hidden { "hidden" } else { "visible" }
    ));
    if dab {
        step.methods=Some("Nuclei graded by hand (0 negative, 1 weak, 2 moderate, 3 strong). Positive share = 100 × (weak + moderate + strong) / eligible nuclei. H-score = 100 × (weak + 2 × moderate + 3 × strong) / eligible nuclei. Counts pooled by donor. No automated stain grading.".into());
    }
    invalidate(&mut analysis, COMPARE);
    let _guard = record_lock(project)?;
    revision(&read(project)?, expected)?;
    let result = advance(project, analysis)?;
    let _ = output.keep();
    Ok(result)
}

pub(crate) fn read_sample_shares(
    record: &Path,
    project: &Path,
    expected: u64,
) -> Result<Vec<ImageSampleShare>> {
    let analysis = read(project)?;
    revision(&analysis, expected)?;
    ensure!(ready(&analysis, POSITIVE), "Save the positive lines first.");
    let facts = &analysis.steps[POSITIVE].facts;
    if let Some(shares) = facts.get("sample_shares") {
        return Ok(serde_json::from_value(shares.clone())?);
    }
    let table = facts["fields_table"]
        .as_str()
        .context("The fields table is missing.")?;
    run(
        record,
        project,
        &json!({"task":"sample_shares", "path":checked_path(project, table)?}),
    )
}
