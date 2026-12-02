//! The cells and markers steps use immutable, revision-addressed results.

mod statistics;

use std::collections::{BTreeMap, HashSet};
use std::fs;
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

pub(crate) use statistics::comparison_plan;
pub(super) use statistics::{compare, report};

const CHANNELS: usize = 1;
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
    autofluorescence: u32,
    background: BTreeMap<u32, f64>,
    diameter_um: Option<f64>,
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
}

fn ready(analysis: &GuidedAnalysis, step: usize) -> bool {
    matches!(
        analysis.steps[step].status,
        GuidedStatus::Done | GuidedStatus::Warning
    )
}

fn invalidate(analysis: &mut GuidedAnalysis, first: usize) {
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
    if chosen_markers(&analysis)? == markers {
        return Ok(imaging(&analysis).clone());
    }
    analysis.steps[CHANNELS].facts["positive_cells"] = json!(markers);
    invalidate(&mut analysis, FIND);
    forget_trial(&mut analysis);
    advance(project, analysis)
}

pub(super) fn suggested_compartments(markers: &[ImageMarker]) -> Vec<CellMarkerUse> {
    markers
        .iter()
        .enumerate()
        .filter(|(_, marker)| marker.use_as == ImageChannelUse::Marker)
        .map(|(i, marker)| {
            let name: String = marker
                .marker
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .map(|c| c.to_ascii_lowercase())
                .collect();
            let compartment = if matches!(
                name.as_str(),
                "ki67" | "mki67" | "phh3" | "histoneh3" | "laminb1"
            ) {
                CellCompartment::Nucleus
            } else {
                CellCompartment::WholeCell
            };
            CellMarkerUse {
                channel: i as u32,
                compartment,
            }
        })
        .collect()
}

pub(super) fn can_run(analysis: &GuidedAnalysis, work: &Work) -> Result<()> {
    match work {
        Work::Find(expected, settings, trial, replace_fixes) => {
            revision(analysis, *expected)?;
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
            if let CellBackground::RollingBall { radius_um } = settings.background {
                ensure!(
                    (0.1..=200.0).contains(&radius_um),
                    "Enter a rolling-ball radius between 0.1 and 200 µm."
                );
            }
        }
        Work::Compare(expected, comparison) => {
            revision(analysis, *expected)?;
            ensure!(
                ready(analysis, POSITIVE),
                "Confirm Positive cells before comparing groups."
            );
            statistics::validate_comparison(analysis, comparison)?;
        }
        Work::Report(expected, _) => {
            revision(analysis, *expected)?;
            ensure!(
                ready(analysis, POSITIVE),
                "Confirm Positive cells before writing the report."
            );
        }
        _ => (),
    }
    Ok(())
}

fn bundle(project: &Path, collection: &str, prefix: &str) -> Result<TempDir> {
    let results = project.join("results");
    temp_files(&results)?;
    let folder = results.join(collection);
    temp_files(&folder)?;
    Ok(Builder::new().prefix(prefix).tempdir_in(folder)?)
}

fn relative(project: &Path, path: &Path) -> Result<String> {
    Ok(path
        .strip_prefix(project)?
        .to_str()
        .context("The results path is not UTF-8.")?
        .into())
}

fn checked_path(project: &Path, relative: &str) -> Result<PathBuf> {
    let path = project.join(relative);
    ensure!(
        relative.starts_with("results/") && path.canonicalize()? == path,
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
        let auto = marker.use_as == ImageChannelUse::Marker
            || (marker.use_as == ImageChannelUse::NotUsed
                && marker.marker.to_ascii_lowercase().contains("unstained"));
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
    let manual = state.settings.manual_pixel_um;
    let spacing = [
        field.pixel_x_um.or(manual.map(|a| a[0])),
        field.pixel_y_um.or(manual.map(|a| a[1])),
    ];
    ensure!(
        spacing
            .iter()
            .all(|size| size.is_some_and(|n| n.is_finite() && n > 0.0)),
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
        json!({"id":field.id,"planes":planes,"width":field.width,"height":field.height,"slices":field.slices,
        "nuclei":nuclei,"edges":edges,"measurements":measurements,"spacing":spacing,
        "sharpest":field.sharpest,"sum_first":field.sum_first,"sum_count":field.sum_count,
        "projection":state.settings.projection,"display_only":field.display_only}),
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

fn select_trials(state: &GuidedImaging) -> Vec<&ImageField> {
    let mut fields: Vec<_> = sample_fields(state).collect();
    fields.sort_by_key(|field| seed(&field.id, "trial"));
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
    } else if device == "mps"
        && (text.contains("mps")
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
    if cfg!(target_os = "macos")
        && settings.finder != CellFinder::Classical
        && settings.device == CellDevice::Default
    {
        "mps"
    } else {
        "cpu"
    }
}

pub(super) fn find(
    record: &Path,
    project: &Path,
    expected: u64,
    settings: &FindCellSettings,
    trial: bool,
    replace_fixes: bool,
) -> Result<()> {
    let _worker = worker_lock(project)?;
    let device = cell_device(settings);
    let mut progress = json!({"state":"running","device":device,"finder":settings.finder,
        "revision":expected,"trial":trial,"elapsed_seconds":0,"fields":[]});
    save_progress(project, &progress)?;
    let outcome = find_run(
        record,
        project,
        settings,
        &Work::Find(expected, settings.clone(), trial, replace_fixes),
        &mut progress,
    );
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
            "devices": if failure_kind(error, device) == "graphics_chip" { json!(["cpu","default"]) } else { json!([]) }});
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
        None
    } else {
        let (python, lease) =
            interpreter()?.context("Make sandhill-imaging before finding cells.")?;
        let prefix = python
            .parent()
            .and_then(Path::parent)
            .context("Couldn't find the imaging environment.")?;
        Some((Tools::for_finder(settings.finder)?.model(prefix)?, lease))
    };
    let model_path = local.as_ref().map(|((path, ..), _)| path);
    let model = local.as_ref().map(|((_, name, version, checksum), _)| {
        json!({"name":name,"version":version,"sha256":checksum})
    });
    let version = super::environment::finder_version(settings.finder);
    let fields = if trial {
        select_trials(state)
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
        if device == "mps" {
            "Apple's graphics chip"
        } else {
            "the processor"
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
        if parameters.nucleus_diameter_um.is_none()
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
        progress["fields"][index]["state"] = json!(if result["cells"] == 0 {
            "empty"
        } else {
            "done"
        });
        if result["cells"] == 0 {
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

fn warning(text: String) -> GuidedCheck {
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

fn blind_codes(analysis: &GuidedAnalysis) -> BTreeMap<String, String> {
    let mut map: BTreeMap<String, String> =
        serde_json::from_value(analysis.steps[CHECK].facts["blind_samples"].clone())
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
            Ok(
                json!({"field":field.id,"folder":folder,"sample":field.sample,"role":field.role,
            "auto":state.settings.exclude_autofluorescence,
            "group":super::quality::group(state, field),"blind":codes.get(&field.sample)}),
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
        "has_single_stained":state.fields.iter().any(|f| f.role == ImageRole::SingleStained && f.exclusion.is_none())}),
    )?;
    let mut candidates: Vec<_> = sample_fields(state).collect();
    candidates.sort_by_key(|f| seed(&f.id, "check"));
    let eligible = |f: &&ImageField| found.fields.iter().any(|entry| entry.field == f.id);
    let mut by_sample: BTreeMap<&str, Vec<&ImageField>> = BTreeMap::new();
    for field in candidates.iter().copied().filter(eligible) {
        by_sample.entry(&field.sample).or_default().push(field);
    }
    let mut patches = Vec::new();
    for fields in by_sample.values() {
        for i in 0..3 {
            let sample = patch(state, fields[i % fields.len()], &format!("check-{i}"));
            if !patches.contains(&sample) {
                patches.push(sample);
            }
        }
    }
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
            step.methods = Some(checked_methods(&step.facts));
        }
    }
    invalidate(analysis, POSITIVE);
    Ok(())
}

fn patch(state: &GuidedImaging, field: &ImageField, salt: &str) -> CellPatch {
    let spacing = state.settings.manual_pixel_um.unwrap_or([1.0, 1.0]);
    let side = |pixel: f64, size: u32| ((100.0 / pixel).round() as u32).clamp(1, size);
    let width = side(field.pixel_x_um.unwrap_or(spacing[0]), field.width);
    let height = side(field.pixel_y_um.unwrap_or(spacing[1]), field.height);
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
    } = request;
    let analysis = read(project)?;
    let state = imaging(&analysis);
    let facts = if trial {
        finding(&analysis)?
    } else {
        full_run(&analysis)?
    };
    let found = (if trial && classical_trial {
        facts.classical_trial
    } else if trial {
        facts.trial
    } else {
        facts.full
    })
    .context("Find cells for this view first.")?;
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
    let key = Sha256::digest(serde_json::to_vec(&(x, y, level, &thresholds, auto))?);
    let output = cache.join(format!("{}.bin", hex(&key)));
    if !output
        .symlink_metadata()
        .is_ok_and(|meta| meta.is_file() && meta.len() == u64::from(width * height) * 4)
    {
        let temporary = tempfile::NamedTempFile::new_in(cache)?;
        run::<()>(
            record,
            project,
            &json!({"task":"outlines","source":source,
            "output":temporary.path(),"x":x,"y":y,"width":width,"height":height,"scale":scale,"threshold":thresholds[0],
            "second_threshold":thresholds[1],"auto":auto}),
        )?;
        temporary.persist(&output)?;
    }
    Ok((output, width, height))
}

pub(crate) fn edit(
    record: &Path,
    project: &Path,
    expected: u64,
    field: &str,
    corrections: &[CellCorrection],
) -> Result<GuidedImaging> {
    let _worker = worker_lock(project)?;
    let mut analysis = read(project)?;
    revision(&analysis, expected)?;
    let mut facts = full_run(&analysis)?;
    let found = facts.full.as_mut().context("Find the cells first.")?;
    let index = found
        .fields
        .iter()
        .position(|entry| entry.field == field)
        .context("Unknown field with outlines.")?;
    let state = imaging(&analysis);
    let image = state
        .fields
        .iter()
        .find(|row| row.id == field)
        .context("Unknown image field.")?;
    validate_corrections(image, corrections)?;
    let mut fixes = cell_fixes(&analysis);
    let mut regions = analysis.steps[CHECK].facts["excluded_regions"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    let source = checked_path(project, &found.fields[index].folder)?;
    let output = bundle(project, "cells", "corrected-")?;
    let mut result: Value = run(
        record,
        project,
        &json!({"task":"edit_cells",
        "shape":[image.height,image.width],"source":source,"output":output.path(),"corrections":corrections}),
    )?;
    result["field"] = json!(field);
    result["folder"] = json!(relative(project, output.path())?);
    result["diameter_um"] = json!(found.fields[index].diameter_um);
    result["background"] = json!(found.fields[index].background);
    found.fields[index] = serde_json::from_value(result)?;
    let timestamp = crate::journal::now_ms();
    for correction in corrections {
        let (list, entry) = match correction {
            CellCorrection::Remove { cell } => (
                &mut fixes,
                json!({"kind":"remove","cell":cell,"at_ms":timestamp}),
            ),
            CellCorrection::ExcludeRegion { outline } => {
                (&mut regions, json!({"outline":outline,"at_ms":timestamp}))
            }
        };
        list.entry(field)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .context("Invalid correction record.")?
            .push(entry);
    }
    let mut check = check_data(record, project, &analysis, found)?;
    check["corrections"] = json!(fixes);
    check["excluded_regions"] = json!(regions);
    analysis.steps[FIND].outputs = found
        .fields
        .iter()
        .map(|row| format!("{}/cells.tif", row.folder))
        .collect();
    analysis.steps[FIND].facts = json!(facts);
    analysis.steps[CHECK].facts = check;
    invalidate(&mut analysis, CHECK);
    let _guard = record_lock(project)?;
    revision(&read(project)?, expected)?;
    let updated = advance(project, analysis)?;
    let _ = output.keep();
    Ok(updated)
}

fn validate_corrections(field: &ImageField, corrections: &[CellCorrection]) -> Result<()> {
    ensure!(
        (1..=256).contains(&corrections.len()),
        "Send between 1 and 256 cell corrections."
    );
    let in_field = |[x, y]: [f64; 2]| {
        (0.0..f64::from(field.width)).contains(&x) && (0.0..f64::from(field.height)).contains(&y)
    };
    let polygon = |points: &[[f64; 2]]| {
        (3..=4096).contains(&points.len()) && points.iter().copied().all(in_field)
    };
    for correction in corrections {
        let valid = match correction {
            CellCorrection::Remove { cell } => *cell > 0,
            CellCorrection::ExcludeRegion { outline } => polygon(outline),
        };
        ensure!(
            valid,
            "The cell correction is outside the field or has invalid geometry."
        );
    }
    Ok(())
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
    let bleed = step.facts["bleed_through"]
        .as_array()
        .context("No cell checks are available.")?;
    step.checks = if bleed.is_empty() {
        Vec::new()
    } else {
        vec![warning("Some marker pairs rose and fell together. Single-stained controls can tell whether this is bleed-through.".into())]
    };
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
    let edits = facts["corrections"]
        .as_object()
        .into_iter()
        .flat_map(|f| f.values())
        .map(|v| v.as_array().map_or(0, Vec::len))
        .sum::<usize>();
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
        "Outlines were reviewed on up to three sampled patches per sample. {edits} corrections were recorded. {left_out} cells were left out by the autofluorescence switch.{manual}"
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
    let output = bundle(project, "tables", "image-cells-")?;
    let mut summary: Value = run(
        record,
        project,
        &json!({"task":"write_cell_tables","output":output.path(),
        "thresholds":saved,"double_positive":double_positive,"fields":table_inputs(project, &analysis, &found)?,
            "channels": (0..imaging(&analysis).channel_map.len()).collect::<Vec<_>>() }),
    )?;
    summary["thresholds"] = json!(facts);
    summary["groups_hidden"] = json!(groups_hidden);
    summary["double_positive"] = json!(double_positive);
    summary["bleed_through"] = analysis.steps[CHECK].facts["bleed_through"].clone();
    if let Some(bleed) = summary["bleed_through"].as_array() {
        for row in bleed {
            if row["channels"].as_array().is_some_and(|channels| {
                channels
                    .iter()
                    .any(|c| saved.iter().any(|t| *c == t.channel))
            }) {
                checks.push(warning("Some measured markers rose and fell together. Single-stained controls can tell whether this is bleed-through.".into()));
                break;
            }
        }
    }
    let tables =
        ["cells.csv", "fields.csv"].map(|name| relative(project, &output.path().join(name)));
    let [cells, fields] = tables;
    let [cells, fields] = [cells?, fields?];
    summary["cells_table"] = json!(cells);
    summary["fields_table"] = json!(fields);
    let methods = facts
        .iter()
        .map(|line| {
            format!(
                "{} > {} ({}, {} control cells)",
                line["marker"].as_str().unwrap_or("Marker"),
                line["value"],
                line["method"].as_str().unwrap_or_default(),
                line["control_cells"]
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
    step.methods = Some(format!(
        "One threshold on background-corrected mean brightness was applied across the experiment for each marker. Group names were {} while thresholds were set. {methods}.",
        if groups_hidden { "hidden" } else { "visible" }
    ));
    invalidate(&mut analysis, COMPARE);
    let _guard = record_lock(project)?;
    revision(&read(project)?, expected)?;
    let result = advance(project, analysis)?;
    let _ = output.keep();
    Ok(result)
}
