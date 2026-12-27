//! Area settings, measured regions and immutable area results.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use sandhill_proto::*;
use serde_json::{Value, json};

pub(crate) mod preview;
pub(crate) mod vessel_count;

use super::analysis::{
    advance, imaging, marker_channel, read, revision, source_channel, template, worker_lock,
    worker_lock_for,
};
use super::{cells, run, view};
use crate::quick::guided::record_lock;

pub(super) const STEP: usize = 7;

pub(super) fn ready(analysis: &GuidedAnalysis) -> bool {
    cells::ready(analysis, STEP)
}

pub(super) fn choices(analysis: &GuidedAnalysis) -> Result<Vec<ImageAreaMarker>> {
    let data = &analysis.steps[1].facts["area_markers"];
    if data.is_null() {
        return Ok(Vec::new());
    }
    Ok(serde_json::from_value(data.clone())?)
}

pub(super) fn regions(analysis: &GuidedAnalysis) -> Result<Vec<ImageRegion>> {
    let data = &analysis.steps[STEP].facts["regions"];
    if data.is_null() {
        return Ok(Vec::new());
    }
    Ok(serde_json::from_value(data.clone())?)
}

pub(super) fn field<'a>(state: &'a GuidedImaging, id: &str) -> Result<&'a ImageField> {
    state
        .fields
        .iter()
        .find(|field| field.id == id)
        .context("Unknown image field.")
}

pub(super) fn marker(state: &GuidedImaging, c: u32) -> Result<&ImageMarker> {
    state
        .channel_map
        .get(c as usize)
        .filter(|m| m.use_as == ImageChannelUse::Marker)
        .context("Choose a marker from Channels.")
}

pub(crate) fn set_markers(
    project: &Path,
    expected: u64,
    mut proposed: Vec<ImageAreaMarker>,
) -> Result<GuidedAnalysis> {
    let _guard = record_lock(project)?;
    let mut analysis = read(project)?;
    revision(&analysis, expected)?;
    ensure!(cells::ready(&analysis, 1), "Confirm Channels first.");
    let state = imaging(&analysis);
    let mut seen = BTreeSet::new();
    let mut coverage = BTreeSet::new();
    for choice in &proposed {
        marker(state, choice.channel)?;
        ensure!(seen.insert(choice.channel), "Choose each marker once.");
        if let Some(c) = choice.coverage {
            marker(state, c)?;
            ensure!(
                choice.vessels && c != choice.channel,
                "Choose a separate marker for vessel coverage."
            );
            coverage.insert(c);
        }
    }
    proposed.extend(coverage.difference(&seen).map(|c| ImageAreaMarker {
        channel: *c,
        vessels: false,
        positive_area: false,
        coverage: None,
    }));
    proposed.sort_unstable_by_key(|m| m.channel);
    if choices(&analysis)? != proposed {
        analysis.steps[1].facts["area_markers"] = json!(proposed);
        analysis.steps[1].facts["area_blind_samples"] = json!(cells::blind_codes(&analysis));
        cells::invalidate(&mut analysis, STEP);
        advance(project, analysis)?;
    }
    read(project)
}

pub(super) fn validate_regions(state: &GuidedImaging, regions: &[ImageRegion]) -> Result<()> {
    let mut ids = BTreeSet::new();
    let mut points = 0;
    let mut remainders = BTreeSet::new();
    for region in regions {
        let field = field(state, &region.field)?;
        ensure!(
            !region.id.trim().is_empty()
                && region.id.len() <= 128
                && ids.insert(region.id.as_str())
                && !region.name.trim().is_empty()
                && region.name.len() <= 256
                && (!region.exclude || !region.polygons.is_empty()),
            "Give each region a unique ID, a name and a boundary."
        );
        ensure!(
            !region.polygons.is_empty() || remainders.insert(region.field.as_str()),
            "Choose at most one rest-of-tissue region per field."
        );
        for polygon in &region.polygons {
            ensure!(
                !polygon.rings.is_empty(),
                "A region needs an exterior boundary."
            );
            for ring in &polygon.rings {
                points += ring.len();
                ensure!(
                    points <= 200_000
                        && ring.len() >= 3
                        && ring.iter().all(|[x, y]| {
                            (0.0..=f64::from(field.width)).contains(x)
                                && (0.0..=f64::from(field.height)).contains(y)
                        }),
                    "Draw the region inside the full-resolution image."
                );
            }
        }
    }
    Ok(())
}

pub(crate) fn save_regions(
    project: &Path,
    expected: u64,
    proposed: Vec<ImageRegion>,
) -> Result<GuidedAnalysis> {
    let _guard = record_lock(project)?;
    let mut analysis = read(project)?;
    revision(&analysis, expected)?;
    validate_regions(imaging(&analysis), &proposed)?;
    if regions(&analysis)? != proposed {
        analysis.steps[STEP].facts["regions"] = json!(proposed);
        analysis.steps[3].facts["regions"] = json!(proposed);
        cells::invalidate(&mut analysis, 6);
        advance(project, analysis)?;
    }
    read(project)
}

fn validate(
    analysis: &GuidedAnalysis,
    expected: u64,
    settings: &ImageAreaSettings,
    lines: &[CellThreshold],
    complete: bool,
) -> Result<Vec<ImageAreaMarker>> {
    revision(analysis, expected)?;
    ensure!(
        cells::ready(analysis, 3) && imaging(analysis).quality.is_some(),
        "Run Image quality before measuring areas."
    );
    let markers = choices(analysis)?;
    ensure!(
        !markers.is_empty(),
        "Choose a marker for areas or vessels in Channels."
    );
    for m in &markers {
        marker(imaging(analysis), m.channel)?;
    }
    let mut seen = BTreeSet::new();
    ensure!(
        lines.iter().all(|t| t.value.is_finite()
            && seen.insert(t.channel)
            && markers.iter().any(|m| m.channel == t.channel))
            && (!complete || lines.len() == markers.len()),
        "Set one finite threshold for each area marker."
    );
    ensure!(
        [
            settings.smoothing_um,
            settings.close_gap_um,
            settings.ring_um
        ]
        .into_iter()
        .all(|n| (0.0..=100.0).contains(&n))
            && [
                settings.min_positive_um2,
                settings.fill_hole_um2,
                settings.min_vessel_um2
            ]
            .into_iter()
            .all(|n| (0.0..=1_000_000.0).contains(&n))
            && (0.0..=1.0).contains(&settings.covered_fraction),
        "Enter area, distance and coverage settings in their valid ranges."
    );
    Ok(markers)
}

pub(super) fn can_run(
    analysis: &GuidedAnalysis,
    expected: u64,
    settings: &ImageAreaSettings,
    lines: &[CellThreshold],
) -> Result<()> {
    validate(analysis, expected, settings, lines, true)?;
    Ok(())
}

pub(super) fn planes(
    project: &Path,
    analysis: &GuidedAnalysis,
    field: &ImageField,
) -> Result<Vec<Value>> {
    field
        .planes
        .iter()
        .map(|plane| source_channel(project, analysis, plane))
        .collect()
}

/// What a run measures, in its progress line.
fn what_is_measured(markers: &[ImageAreaMarker]) -> &'static str {
    if markers.iter().any(|m| m.vessels) {
        "areas and vessels"
    } else {
        "areas"
    }
}

/// What the areas are a share of, as `areas.py` takes it.
fn tissue_methods(settings: &ImageAreaSettings, channels: &[ImageMarker]) -> String {
    if settings.whole_field {
        return "the whole field except exclusions".into();
    }
    let used: Vec<&str> = channels
        .iter()
        .filter(|c| c.use_as != ImageChannelUse::NotUsed)
        .map(|c| c.marker.trim())
        .collect();
    format!(
        "tissue, taken in each field as the pixels where at least one channel in use ({}) was above its background after Gaussian smoothing (σ {} µm): the channel's 10th percentile plus 3% of the way from it to the 99th. Exclusions and pixels dark in every channel were left out: tears, open vessel lumens and tissue with no signal between the cells",
        used.join(", "),
        settings.smoothing_um
    )
}

/// How vessels were found and measured: nothing when none were asked for.
fn vessel_methods(settings: &ImageAreaSettings, markers: &[ImageAreaMarker]) -> String {
    if !markers.iter().any(|marker| marker.vessels) {
        return String::new();
    }
    let coverage = if markers.iter().any(|m| m.vessels && m.coverage.is_some()) {
        format!(
            " Coverage counted positive pixels in the external {} µm ring and called a vessel covered at {}%.",
            settings.ring_um,
            settings.covered_fraction * 100.0
        )
    } else {
        String::new()
    };
    format!(
        " Vessels closed gaps under {} µm, filled holes up to {} µm², and kept profiles of at least {} µm².{coverage} The counting frame included top and left contacts and excluded bottom and right contacts. Sizes used complete profiles.",
        settings.close_gap_um, settings.fill_hole_um2, settings.min_vessel_um2
    )
}

/// How a sample's areas and vessels were put together from its fields: only
/// what was measured is named.
pub(super) fn pooling_methods(markers: &[ImageAreaMarker]) -> &'static str {
    let vessels = markers.iter().any(|m| m.vessels);
    let coverage = markers.iter().any(|m| m.vessels && m.coverage.is_some());
    match (markers.is_empty(), vessels, coverage) {
        (true, ..) => "",
        (_, false, _) => " Area shares pooled pixel areas across fields.",
        (_, true, false) => {
            " Area shares and vessel density pooled pixel areas across fields. Vessel sizes used medians over vessels."
        }
        (_, true, true) => {
            " Area shares and vessel density pooled pixel areas across fields. Vessel sizes and ring coverage used medians over vessels."
        }
    }
}

pub(super) fn field_data(
    project: &Path,
    analysis: &GuidedAnalysis,
    field: &ImageField,
) -> Result<Value> {
    let state = imaging(analysis);
    Ok(json!({
        "id": field.id, "width": field.width, "height": field.height, "slices": field.slices,
        "sharpest": field.sharpest, "sum_first":field.sum_first, "sum_count":field.sum_count,
        "projection": state.settings.projection, "planes":planes(project, analysis, field)?,
        "display_only":field.display_only,
        "spacing": state.settings.pixel_um(field),
    }))
}

pub(super) fn channel_indices(
    state: &GuidedImaging,
    field: &ImageField,
) -> Result<BTreeMap<u32, usize>> {
    let reference = template(&state.fields).context("No confirmed channels are available.")?;
    Ok(state
        .channel_map
        .iter()
        .enumerate()
        .filter_map(|(i, m)| marker_channel(m, reference, field, i).map(|c| (i as u32, c)))
        .collect())
}

fn field_jobs(
    project: &Path,
    analysis: &GuidedAnalysis,
    markers: &[ImageAreaMarker],
    include_controls: bool,
    selected: &[String],
) -> Result<Vec<Value>> {
    let state = imaging(analysis);
    let regions = regions(analysis)?;
    let codes = cells::blind_codes(analysis);
    let mut fields = Vec::new();
    for f in state.fields.iter().filter(|f| f.exclusion.is_none()) {
        if !selected.is_empty() && !selected.contains(&f.id) {
            continue;
        }
        let kept = state
            .samples
            .rows
            .iter()
            .any(|r| r.keep && r.sample == f.sample);
        if !(f.role == ImageRole::Sample && kept
            || include_controls && matches!(f.role, ImageRole::NoPrimary | ImageRole::Isotype))
        {
            continue;
        }
        let mut field = field_data(project, analysis, f)?;
        ensure!(
            field["spacing"]
                .as_array()
                .is_some_and(|values| values.iter().all(Value::is_number)),
            "Enter a pixel size for {}.",
            f.name
        );
        let map = channel_indices(state, f)?;
        let channels: Vec<_> = map
            .iter()
            .filter(|(i, _)| state.channel_map[**i as usize].use_as != ImageChannelUse::NotUsed)
            .map(|(_, c)| *c)
            .collect();
        let measured = markers
            .iter()
            .map(|m| {
                Ok((
                    m.channel,
                    *map.get(&m.channel)
                        .with_context(|| format!("Match all measured channels in {}.", f.name))?,
                ))
            })
            .collect::<Result<BTreeMap<_, _>>>()?;
        let incl: Vec<_> = regions
            .iter()
            .filter(|r| r.field == f.id && !r.exclude)
            .collect();
        let mut excl: Vec<_> = regions
            .iter()
            .filter(|r| r.field == f.id && r.exclude)
            .map(|r| json!(r))
            .collect();
        if let Some(polygons) = analysis.steps[5].facts["excluded_regions"][&f.id].as_array() {
            excl.extend(
                polygons
                    .iter()
                    .map(|r| json!({ "polygons":[{"rings":[r["outline"]]}] })),
            );
        }
        field["channels"] = json!(channels);
        field["measured"] = json!(measured);
        field["sample"] = json!(f.sample);
        field["role"] = json!(f.role);
        field["group"] = json!(super::quality::group(state, f));
        field["blind"] = json!(codes.get(&f.sample));
        field["regions"] = json!(incl);
        field["exclusions"] = json!(excl);
        field["correction"] = super::calibration::for_field(analysis, f)?;
        fields.push(field);
    }
    ensure!(
        !selected.is_empty() || fields.iter().any(|f| f["role"] == "sample"),
        "Keep at least one sample field."
    );
    Ok(fields)
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct AreaRequest {
    pub(crate) settings: ImageAreaSettings,
    pub(crate) thresholds: Vec<CellThreshold>,
    pub(crate) groups_hidden: bool,
}

fn label_rows(analysis: &GuidedAnalysis, choices: &[ImageAreaMarker]) -> Vec<Value> {
    choices.iter().map(|m| json!({"channel":m.channel,"label":imaging(analysis).channel_map[m.channel as usize].marker})).collect()
}

fn suggestions(
    record: &Path,
    project: &Path,
    analysis: &GuidedAnalysis,
    request: &AreaRequest,
    markers: &[ImageAreaMarker],
) -> Result<Vec<Value>> {
    let fields = field_jobs(project, analysis, markers, true, &[])?;
    run(
        record,
        project,
        &json!({"task":"area_suggestions","fields":fields,
        "markers":label_rows(analysis, markers),"settings":request.settings,
        "groups_hidden":request.groups_hidden,"thresholds":request.thresholds}),
    )
}

pub(crate) fn plan(
    record: &Path,
    project: &Path,
    expected: u64,
    request: &AreaRequest,
) -> Result<Value> {
    let analysis = read(project)?;
    let markers = validate(
        &analysis,
        expected,
        &request.settings,
        &request.thresholds,
        false,
    )?;
    Ok(json!({"markers":markers, "settings":request.settings,
        "suggestions":suggestions(record, project, &analysis, request, &markers)?}))
}

pub(super) fn measure(
    record: &Path,
    project: &Path,
    expected: u64,
    request: &AreaRequest,
) -> Result<()> {
    let _worker = worker_lock_for(project, super::AREA_HANDOFF)?;
    let mut analysis = read(project)?;
    let markers = validate(
        &analysis,
        expected,
        &request.settings,
        &request.thresholds,
        true,
    )?;
    let progress_path = project.join(".sandhill/image-area-progress.json");
    crate::files::write_atomic(&progress_path, br#"{"phase":"planning"}"#)?;
    let mut request = request.clone();
    let histograms = suggestions(record, project, &analysis, &request, &markers)?;
    let mut checks = Vec::new();
    for line in &mut request.thresholds {
        let suggested = histograms
            .iter()
            .find(|row| row["channel"] == line.channel)
            .context("No threshold histogram was returned.")?;
        let label = &marker(imaging(&analysis), line.channel)?.marker;
        if line.method != CellThresholdMethod::Manual {
            ensure!(
                suggested["method"] == serde_json::to_value(line.method)?,
                "The threshold source for {label} changed."
            );
            ensure!(
                line.method != CellThresholdMethod::Otsu || suggested["weak"] != true,
                "{label} does not show two clear brightness groups. Confirm a threshold by eye."
            );
            line.value = suggested["suggestion"]
                .as_f64()
                .context("No automatic area threshold is available.")?;
        }
        if suggested["method"] == "control" && suggested["weak"] == true {
            checks.push(cells::warning(format!(
                "{label} has fewer than 200 sampled control pixels."
            )));
        }
    }
    let fields = field_jobs(project, &analysis, &markers, false, &[])?;
    let output = cells::bundle(project, "areas", "area-")?;
    let mut places = BTreeMap::new();
    let mut partials = Vec::new();
    let mut blocks = BTreeMap::new();
    let mut checkpoints = Vec::new();
    for (i, field) in fields.iter().enumerate() {
        let id = field["id"].as_str().context("Missing field ID.")?;
        println!(
            "Field {} of {} · measuring {}",
            i + 1,
            fields.len(),
            what_is_measured(&markers)
        );
        let folder = output.path().join(id);
        super::temp_files(&folder)?;
        // Do not resume masks made with cutoffs sampled on raw pixels.
        let fingerprint = view::key(&(
            "smoothed-tissue",
            &field,
            &markers,
            &request.settings,
            &request.thresholds,
        ))?;
        let checkpoint = output
            .path()
            .parent()
            .context("Missing area results directory.")?
            .join(format!(".resume-{fingerprint}"));
        super::temp_files(&checkpoint)?;
        let answer: Value = run(
            record,
            project,
            &json!({"task":"measure_areas","field":field,
            "choices":markers,"settings":request.settings,"thresholds":request.thresholds,"output":folder,
            "checkpoint":checkpoint,"progress":progress_path}),
        )?;
        blocks.insert(id, answer["progress"].clone());
        checkpoints.push(checkpoint);
        let path = folder.join("measurements.json");
        fs::write(&path, serde_json::to_vec(&answer)?)?;
        partials.push(path);
        places.insert(id, cells::relative(project, &folder)?);
    }
    let titles = label_rows(&analysis, &markers);
    let summary: Value = run(
        record,
        project,
        &json!({"task":"area_tables", "choices":markers,
        "markers":titles,"partials":partials,"output":output.path()}),
    )?;
    let mut saved = serde_json::to_value(&request)?;
    saved["thresholds"] = json!(
        request
            .thresholds
            .iter()
            .map(|line| {
                let mut row = json!(line);
                row["marker"] = json!(imaging(&analysis).channel_map[line.channel as usize].marker);
                row["control_fields"] = histograms
                    .iter()
                    .find(|h| h["channel"] == line.channel)
                    .map_or(Value::Null, |h| h["control_fields"].clone());
                row
            })
            .collect::<Vec<_>>()
    );
    if let Some(squares) = analysis.steps[STEP].facts["vessel_squares"].as_object() {
        let placed: BTreeMap<_, _> = squares
            .iter()
            .filter(|(_, rows)| rows.as_array().is_some_and(|rows| !rows.is_empty()))
            .collect();
        if !placed.is_empty() {
            saved["vessel_squares"] = json!(placed);
        }
    }
    saved["regions"] = json!(regions(&analysis)?);
    saved["qupath"] = analysis.steps[STEP].facts["qupath"].clone();
    saved["qupath_annotations"] = analysis.steps[STEP].facts["qupath_annotations"].clone();
    saved["histograms"] = json!(histograms);
    saved["fields"] = json!(places);
    saved["measures"] = summary["measures"].clone();
    saved["edge_excluded"] = summary["edge_excluded"].clone();
    saved["blocks"] = json!(blocks);
    saved["field_count"] = json!(fields.len());
    saved["bleed_through"] = super::calibration::area_warnings(&analysis, &markers);
    for key in ["areas", "vessels", "comparison_fields"] {
        saved[format!("{key}_table")] = json!(cells::relative(
            project,
            &output.path().join(format!("{key}.csv"))
        )?);
    }
    let tissue = tissue_methods(&request.settings, &imaging(&analysis).channel_map);
    let _guard = record_lock(project)?;
    revision(&read(project)?, expected)?;
    let step = &mut analysis.steps[STEP];
    checks.extend(super::calibration::warnings(&saved["bleed_through"]));
    if markers.iter().any(|choice| choice.vessels) {
        saved["vessel_caution"] = json!(
            "A vessel profile measures a stained piece of the section. The stain can also mark platelets or white blood cells, and projecting thick sections can enlarge profiles."
        );
    }
    step.checks = checks;
    if fields.iter().any(|f| f["display_only"] == true) {
        step.checks.push(cells::warning(
            "Some fields were saved for display. Their areas describe those rendered pixels."
                .into(),
        ));
    }
    step.status = if step.checks.is_empty() {
        GuidedStatus::Done
    } else {
        GuidedStatus::Warning
    };
    step.outputs = ["areas", "vessels", "comparison_fields"]
        .iter()
        .filter_map(|key| saved[format!("{key}_table")].as_str().map(str::to_owned))
        .collect();
    step.methods = Some(format!(
        "Areas were measured on {tissue}. Each marker used one line for the experiment ({}). Group names were {} while setting the lines. Positive pixels used Gaussian smoothing (σ {} µm) and dropped pieces under {} µm².{} Regions were measured separately in source coordinates. Overlapping regions were kept separate from whole-field sample pooling.",
        request
            .thresholds
            .iter()
            .map(|line| format!(
                "{} = {:.2} ({:?})",
                saved["thresholds"]
                    .as_array()
                    .and_then(|rows| rows.iter().find(|r| r["channel"] == line.channel))
                    .and_then(|row| row["marker"].as_str())
                    .unwrap_or("Marker"),
                line.value,
                line.method
            ))
            .collect::<Vec<_>>()
            .join(", "),
        if request.groups_hidden {
            "hidden"
        } else {
            "shown"
        },
        request.settings.smoothing_um,
        request.settings.min_positive_um2,
        vessel_methods(&request.settings, &markers)
    ));
    if let Some(caution) = saved["vessel_caution"].as_str()
        && let Some(methods) = &mut step.methods
    {
        methods.push(' ');
        methods.push_str(caution);
    }
    step.facts = saved;
    cells::invalidate(&mut analysis, STEP + 1);
    advance(project, analysis)?;
    let _ = output.keep();
    for checkpoint in checkpoints {
        let _ = fs::remove_dir_all(checkpoint);
    }
    let peak_memory = blocks
        .values()
        .filter_map(|field| field["peak_memory_bytes"].as_u64())
        .max();
    crate::files::write_atomic(
        &progress_path,
        &serde_json::to_vec(
            &json!({"phase":"done","fields":blocks,"peak_memory_bytes":peak_memory}),
        )?,
    )?;
    Ok(())
}

pub(crate) fn progress(project: &Path, running: bool) -> Result<Value> {
    read(project)?;
    match fs::read(project.join(".sandhill/image-area-progress.json")) {
        Ok(data) => {
            let mut state: Value = serde_json::from_slice(&data)?;
            if !running && state["phase"] != "done" {
                state["phase"] = json!("stopped");
            }
            Ok(state)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Value::Null),
        Err(error) => Err(error.into()),
    }
}

#[derive(serde::Serialize)]
pub(crate) struct OverlayRequest {
    pub(crate) layer: ImageAreaLayer,
    pub(crate) channel: Option<u32>,
    pub(crate) level: u32,
    pub(crate) x: u32,
    pub(crate) y: u32,
}

pub(crate) fn overlay(
    record: &Path,
    project: &Path,
    expected: u64,
    field_id: &str,
    request: &OverlayRequest,
) -> Result<(PathBuf, u32, u32)> {
    let analysis = read(project)?;
    revision(&analysis, expected)?;
    ensure!(ready(&analysis), "Measure Positive areas first.");
    let field = field(imaging(&analysis), field_id)?;
    let folder = &analysis.steps[STEP].facts["fields"][field_id];
    let folder = cells::checked_path(
        project,
        folder.as_str().context("This field has no area results.")?,
    )?;
    let channel = || {
        request
            .channel
            .context("Choose a measured marker for this layer.")
    };
    let name = match request.layer {
        ImageAreaLayer::Tissue => "tissue".into(),
        ImageAreaLayer::Positive => format!("positive-{}", channel()?),
        ImageAreaLayer::Vessels => format!("vessels-{}", channel()?),
        ImageAreaLayer::Rings => format!("rings-{}", channel()?),
    };
    render_overlay(record, project, field, &folder, &name, request)
}

fn render_overlay(
    record: &Path,
    project: &Path,
    field: &ImageField,
    folder: &Path,
    name: &str,
    request: &OverlayRequest,
) -> Result<(PathBuf, u32, u32)> {
    let mask = folder.join(format!("{name}.tif"));
    let edge = request.layer == ImageAreaLayer::Positive;
    ensure!(
        mask.symlink_metadata().is_ok_and(|m| m.is_file()),
        "This layer was not measured."
    );
    let (x, y, width, height, scale) =
        view::tile_geometry(field, request.level, request.x, request.y)?;
    let tile = folder.join(format!(
        "{name}-{edge}-{}-{}-{}.bin",
        request.level, request.x, request.y
    ));
    let size = 4 * u64::from(width) * u64::from(height);
    if !tile
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() == size)
    {
        let temp = tempfile::NamedTempFile::new_in(folder)?;
        run::<Value>(
            record,
            project,
            &json!({"task":"area_overlay","mask":mask,"edge":edge,"x":x,"y":y,"scale":scale,
            "width":width,"height":height,"output":temp.path()}),
        )?;
        ensure!(
            temp.as_file().metadata()?.len() == size,
            "The measurement mask is incomplete."
        );
        temp.persist(&tile)?;
    }
    Ok((tile, width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The methods tell of vessels only where some were measured, and of
    /// their coverage only where a marker for it was chosen (Q1848).
    #[test]
    fn the_methods_name_only_what_was_measured() {
        let marker = |vessels, coverage| ImageAreaMarker {
            channel: 1,
            vessels,
            positive_area: true,
            coverage,
        };
        let area = marker(false, None);
        for (markers, vessels, coverage) in [
            (vec![area.clone()], false, false),
            (vec![area.clone(), marker(true, None)], true, false),
            (vec![marker(true, Some(2)), area.clone()], true, true),
        ] {
            assert_eq!(what_is_measured(&markers).contains("vessels"), vessels);
            let said = vessel_methods(&ImageAreaSettings::default(), &markers);
            let pooled = pooling_methods(&markers);
            assert_eq!(said.contains("Vessels closed gaps"), vessels, "{said}");
            assert_eq!(said.contains("counting frame"), vessels, "{said}");
            assert_eq!(said.contains("ring and called"), coverage, "{said}");
            assert_eq!(pooled.contains("vessel density"), vessels, "{pooled}");
            assert_eq!(pooled.contains("ring coverage"), coverage, "{pooled}");
            assert!(pooled.contains("Area shares"), "{pooled}");
        }
        assert_eq!(pooling_methods(&[]), "", "cells alone");
    }

    /// The methods say how `areas.py` takes the tissue, with the channels
    /// and the smoothing it used (Juanjose, 2026-12-27).
    #[test]
    fn the_methods_say_what_was_taken_as_tissue() {
        let channel = |marker: &str, use_as| ImageMarker {
            marker: marker.into(),
            use_as,
            colour: None,
            source_channels: Default::default(),
        };
        let mut channels = [
            channel("DAPI", ImageChannelUse::Nuclei),
            channel("CD31", ImageChannelUse::Marker),
            channel("aSMA", ImageChannelUse::NotUsed),
        ];
        let mut settings = ImageAreaSettings::default();
        let said = tissue_methods(&settings, &channels);
        assert!(said.contains("in use (DAPI, CD31) was"), "{said}");
        assert!(said.contains("(σ 1 µm)"), "{said}");
        assert!(
            said.contains("10th percentile plus 3% of the way"),
            "{said}"
        );
        let program = include_str!("../../../assets/quick/images/areas.py");
        assert!(program.contains("np.quantile(values, [.1, .99])"));
        assert!(program.contains("lo + .03*(hi-lo)"));
        channels[0].use_as = ImageChannelUse::NotUsed;
        settings.smoothing_um = 2.5;
        let said = tissue_methods(&settings, &channels);
        assert!(said.contains("in use (CD31) was"), "{said}");
        assert!(said.contains("(σ 2.5 µm)"), "{said}");
        settings.whole_field = true;
        let said = tissue_methods(&settings, &channels);
        assert_eq!(said, "the whole field except exclusions");
    }
}
