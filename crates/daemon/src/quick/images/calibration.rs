//! One illumination surface per channel and optional single-stain unmixing.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use sandhill_proto::*;
use serde_json::{Value, json};

use super::analysis::{advance, imaging, imaging_mut, read, revision, worker_lock};
use super::{areas, cells, run};
use crate::quick::guided::record_lock;

pub(super) const STEP: usize = 3;

pub(super) fn validate(
    analysis: &GuidedAnalysis,
    expected: u64,
    settings: &ImageCalibration,
) -> Result<()> {
    revision(analysis, expected)?;
    let state = imaging(analysis);
    ensure!(
        cells::ready(analysis, STEP) && state.quality.is_some(),
        "Run Image quality before correcting it."
    );
    if settings.unmix || !settings.single_stains.is_empty() {
        ensure!(
            state
                .channel_map
                .iter()
                .filter(|m| m.use_as == ImageChannelUse::Marker)
                .count()
                >= 2,
            "Choose at least two marker channels to check bleed-through."
        );
    }
    for (id, c) in &settings.single_stains {
        let field = areas::field(state, id)?;
        ensure!(
            field.role == ImageRole::SingleStained
                && !field.display_only
                && field.exclusion.is_none(),
            "Choose a kept original marked Single-stained in Your images."
        );
        areas::marker(state, *c)?;
    }
    Ok(())
}

pub(crate) fn save_single_stains(
    project: &Path,
    expected: u64,
    controls: BTreeMap<String, u32>,
) -> Result<GuidedAnalysis> {
    let _guard = record_lock(project)?;
    let mut analysis = read(project)?;
    revision(&analysis, expected)?;
    for (id, channel) in &controls {
        let state = imaging(&analysis);
        let field = areas::field(state, id)?;
        ensure!(
            field.role == ImageRole::SingleStained && !field.display_only,
            "Choose an original marked Single-stained in Your images."
        );
        areas::marker(state, *channel)?;
    }
    analysis.steps[2].facts["single_stains"] = json!(controls);
    if analysis.steps[STEP].facts["calibration"].is_object() {
        analysis.steps[STEP].facts["single_stains_changed"] = json!(true);
    }
    advance(project, analysis)?;
    read(project)
}

pub(super) fn apply(
    record: &Path,
    project: &Path,
    expected: u64,
    settings: &ImageCalibration,
) -> Result<()> {
    let _worker = worker_lock(project)?;
    let mut analysis = read(project)?;
    let mut settings = settings.clone();
    if settings.single_stains.is_empty() {
        settings.single_stains =
            serde_json::from_value(analysis.steps[2].facts["single_stains"].clone())
                .unwrap_or_default();
    }
    validate(&analysis, expected, &settings)?;
    let mut references = BTreeMap::new();
    if settings.flat_field {
        for (channel, images) in &settings.flat_references {
            let channel: usize = channel
                .parse()
                .context("Choose a confirmed channel for each reference.")?;
            ensure!(
                imaging(&analysis)
                    .channel_map
                    .get(channel)
                    .is_some_and(|m| m.use_as != ImageChannelUse::NotUsed),
                "Choose a used channel for each reference."
            );
            let open = |path: &str| -> Result<_> {
                let path = crate::files::resolve(path)?.canonicalize()?;
                ensure!(path.is_file(), "Choose an original reference image.");
                let sha256 = crate::quick::guided::file_sha256(&path)?;
                Ok(json!({"path":path,"sha256":sha256}))
            };
            references.insert(
                channel,
                json!({"bright":open(&images.bright)?,"dark":open(&images.dark)?}),
            );
        }
    }
    let state = imaging(&analysis);
    let markers: Vec<_> = state
        .channel_map
        .iter()
        .enumerate()
        .filter(|(_, m)| m.use_as == ImageChannelUse::Marker)
        .map(|(i, _)| i as u32)
        .collect();
    let mut fields = Vec::new();
    for f in state
        .fields
        .iter()
        .filter(|f| f.exclusion.is_none() && !f.display_only)
    {
        if f.role == ImageRole::SingleStained && !settings.single_stains.contains_key(&f.id) {
            continue;
        }
        let channels = areas::channel_indices(state, f)?;
        let channels: BTreeMap<_, _> = channels
            .into_iter()
            .filter(|(i, _)| state.channel_map[*i as usize].use_as != ImageChannelUse::NotUsed)
            .collect();
        if (settings.unmix || settings.single_stains.contains_key(&f.id))
            && markers.iter().any(|i| !channels.contains_key(i))
        {
            anyhow::bail!(
                "Match each marker channel in {} before measuring bleed-through.",
                f.name
            );
        }
        let mut value = areas::field_data(project, &analysis, f)?;
        value["channels"] = json!(channels);
        value["role"] = json!(f.role);
        fields.push(value);
    }
    let mut model: Value = run(
        record,
        project,
        &json!({
            "task":"image_calibration","settings":settings,"fields":fields,"markers":markers,"references":references
        }),
    )?;
    ensure!(
        !settings.flat_field || model["flat"].as_object().is_some_and(|m| !m.is_empty()),
        "There was no measurable background for the flat-field correction."
    );
    cells::name_bleed(state, &mut model["pairs"]);
    let flagged = flagged_pairs(&model["pairs"]);
    let quality = imaging_mut(&mut analysis)
        .quality
        .as_mut()
        .expect("validated");
    quality
        .checks
        .retain(|check| check.id != "single_stained_bleed");
    if !settings.single_stains.is_empty() {
        quality.checks.push(ImageCheck {
            id: "single_stained_bleed".into(),
            status: if flagged.is_empty() {
                ImageCheckStatus::Passed
            } else {
                ImageCheckStatus::Warning
            },
            text: if flagged.is_empty() {
                "No measured dye pair was above 5% bleed-through.".into()
            } else {
                warnings(&json!(flagged))
                    .into_iter()
                    .map(|w| w.text)
                    .collect::<Vec<_>>()
                    .join(" ")
            },
            fields: flagged
                .iter()
                .flat_map(|row| row["fields"].as_array().into_iter().flatten())
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            findings: flagged
                .iter()
                .flat_map(|row| {
                    row["fields"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(move |f| (row, f))
                })
                .filter_map(|(row, f)| {
                    Some(ImageFinding {
                        field: f.as_str()?.into(),
                        channel: Some(row["channels"][1].as_u64()? as u32),
                        value: row["fraction"].as_f64(),
                        limit: Some(0.05),
                        example_field: None,
                        points: Vec::new(),
                    })
                })
                .collect(),
        });
    }
    analysis.steps[STEP].status = if quality
        .checks
        .iter()
        .any(|check| check.status == ImageCheckStatus::Warning)
    {
        GuidedStatus::Warning
    } else {
        GuidedStatus::Done
    };
    let correction_changed = [
        "flat",
        "dark",
        "matrix",
        "baselines",
        "brightness_baselines",
    ]
    .iter()
    .any(|key| {
        let active = |m: &Value| m.as_object().is_some_and(|map| !map.is_empty());
        let old = &analysis.steps[STEP].facts["calibration"]["model"][key];
        let new = &model[key];
        (active(old) || active(new)) && old != new
    });
    let measured = model["pairs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|row| {
            format!(
                "{} to {}: {:.2}%",
                row["markers"][0].as_str().unwrap_or("Marker"),
                row["markers"][1].as_str().unwrap_or("marker"),
                100.0 * row["fraction"].as_f64().unwrap_or_default()
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    analysis.steps[STEP].facts["single_stains_changed"] = json!(false);
    analysis.steps[STEP].facts["calibration"] =
        json!({"settings":settings,"model":model,"reference_images":references});
    analysis.steps[STEP].methods = Some(format!(
        "Flat-field correction {}. Per-channel surfaces were applied in normalized image coordinates. Channels without a lab reference used the original sample fields. Single-stained controls estimated leakage above background ({}). Linear unmixing {}. Calibration and control fields are recorded.",
        if settings.flat_field {
            "was applied"
        } else {
            "was off"
        },
        if measured.is_empty() {
            "no single-stain estimate"
        } else {
            &measured
        },
        if settings.unmix {
            "was applied"
        } else {
            "was off"
        }
    ));
    let brightness = if correction_changed {
        let brightness = cells::refresh_brightness(record, project, &mut analysis)?;
        cells::invalidate(&mut analysis, 6);
        brightness
    } else {
        None
    };
    let _guard = record_lock(project)?;
    revision(&read(project)?, expected)?;
    advance(project, analysis)?;
    if let Some(brightness) = brightness {
        let _ = brightness.keep();
    }
    Ok(())
}

pub(crate) fn scatter(
    project: &Path,
    expected: u64,
    channels: [u32; 2],
    field: Option<&str>,
) -> Result<Value> {
    let analysis = read(project)?;
    revision(&analysis, expected)?;
    let calibration = &analysis.steps[STEP].facts["calibration"];
    let pair = calibration["model"]["pairs"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|pair| pair["channels"] == json!(channels))
        .context("Measure this pair from its single-stained controls first.")?;
    let controls: Vec<_> = pair["controls"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| field.is_none_or(|id| row["field"] == id))
        .collect();
    ensure!(
        !controls.is_empty(),
        "Choose a measured control for this pair."
    );
    Ok(
        json!({"channels":channels,"markers":pair["markers"],"fraction":pair["fraction"],
        "suggest_correction":pair["suggest_correction"],"controls":controls,
        "correction_applied": calibration["settings"]["unmix"] == true && pair["suggest_correction"] == true}),
    )
}

pub(super) fn for_field(analysis: &GuidedAnalysis, f: &ImageField) -> Result<Value> {
    let model = &analysis.steps[STEP].facts["calibration"]["model"];
    if f.display_only || model.is_null() {
        return Ok(Value::Null);
    }
    let map = areas::channel_indices(imaging(analysis), f)?;
    let source = |c: &str| c.parse::<u32>().ok().and_then(|i| map.get(&i)).copied();
    let surfaces = |key: &str| {
        model[key]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(c, v)| Some((source(c)?, v)))
            .collect::<BTreeMap<_, _>>()
    };
    let surface = surfaces("flat");
    let dark = surfaces("dark");
    let mut matrix = BTreeMap::new();
    let baseline = |key: &str| {
        model[key][&f.id]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(c, v)| Some((source(c)?, v)))
            .collect::<BTreeMap<_, _>>()
    };
    let base = baseline("baselines");
    let mut brightness_base = baseline("brightness_baselines");
    if brightness_base.is_empty() {
        brightness_base.clone_from(&base);
    }
    if !base.is_empty() {
        for (c, weights) in model["matrix"].as_object().into_iter().flatten() {
            let c = source(c).context("Match every marker for bleed-through correction.")?;
            let mut row = BTreeMap::new();
            for (k, weight) in weights.as_object().into_iter().flatten() {
                let k = source(k).context("Match every marker for bleed-through correction.")?;
                row.insert(k, weight);
            }
            matrix.insert(c, row);
        }
    }
    Ok(
        json!({"flat":surface,"dark":dark,"matrix":matrix,"base":base,"brightness_base":brightness_base}),
    )
}

pub(super) fn flagged_pairs(pairs: &Value) -> Vec<Value> {
    pairs
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["fraction"].as_f64().is_some_and(|v| v > 0.05))
        .cloned()
        .collect()
}

pub(super) fn recorded_pairs(analysis: &GuidedAnalysis) -> &Value {
    &analysis.steps[STEP].facts["calibration"]["model"]["pairs"]
}

pub(super) fn warnings(pairs: &Value) -> Vec<GuidedCheck> {
    pairs
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["fraction"].is_number())
        .map(|p| {
            cells::warning(format!(
                "Single-stained controls measured {:.1}% bleed-through from {} into {}.",
                100.0 * p["fraction"].as_f64().unwrap_or_default(),
                p["markers"][0].as_str().unwrap_or("one marker"),
                p["markers"][1].as_str().unwrap_or("another marker")
            ))
        })
        .collect()
}

/// The measured pairs above 5% that still reach the measurements. Once
/// bleed-through is corrected in every field, cell brightness and areas
/// are read from the corrected pictures (`refresh_brightness` measures
/// the cells again), so none is carried on to Positive cells, Positive
/// areas or Compare groups.
pub(super) fn uncorrected_pairs(analysis: &GuidedAnalysis) -> Vec<Value> {
    if analysis.steps[STEP].facts["calibration"]["settings"]["unmix"] == true {
        return Vec::new();
    }
    flagged_pairs(recorded_pairs(analysis))
}

pub(super) fn area_warnings(analysis: &GuidedAnalysis, markers: &[ImageAreaMarker]) -> Value {
    let mut pairs = uncorrected_pairs(analysis);
    for pair in &mut pairs {
        let contains = |c: u32| {
            pair["channels"]
                .as_array()
                .is_some_and(|v| v.contains(&json!(c)))
        };
        let mut ids = Vec::new();
        for choice in markers {
            let c = choice.channel;
            if contains(c) {
                ids.push(format!("area_fraction_{c}"));
                ids.push(format!("positive_area_{c}"));
                if choice.vessels {
                    for key in [
                        "vessel_count",
                        "vessel_density",
                        "vessel_size",
                        "vessel_diameter",
                        "vessel_width",
                        "vessel_lumen",
                    ] {
                        ids.push(format!("{key}_{c}"));
                    }
                }
            }
            if choice
                .coverage
                .is_some_and(|marker| contains(marker) || contains(c))
            {
                ids.push(format!("vessels_covered_{c}"));
                ids.push(format!("ring_coverage_{c}"));
            }
        }
        pair["measures"] = json!(ids);
    }
    pairs.retain(|p| p["measures"].as_array().is_some_and(|m| !m.is_empty()));
    json!(pairs)
}

/// Build the proposed correction in the source plane order of this control.
fn preview_model(
    analysis: &GuidedAnalysis,
    field: &ImageField,
    source: u32,
    receiver: u32,
) -> Result<Value> {
    let calibration = &analysis.steps[STEP].facts["calibration"];
    let pairs = &calibration["model"]["pairs"];
    ensure!(
        field.role == ImageRole::SingleStained
            && field.exclusion.is_none()
            && !field.display_only
            && calibration["settings"]["single_stains"][&field.id] == source
            && pairs
                .as_array()
                .into_iter()
                .flatten()
                .any(|pair| pair["channels"] == json!([source, receiver])
                    && pair["fields"]
                        .as_array()
                        .is_some_and(|ids| ids.iter().any(|id| id == &field.id))),
        "Choose a pair measured in this single-stained control."
    );
    if calibration["settings"]["unmix"] == true {
        return Ok(Value::Null);
    }
    let state = imaging(analysis);
    let rows = areas::channel_indices(state, field)?;
    let planes = state
        .channel_map
        .iter()
        .enumerate()
        .filter(|(_, m)| m.use_as == ImageChannelUse::Marker)
        .map(|(i, _)| {
            rows.get(&(i as u32))
                .copied()
                .context("Match every marker in the control.")
        })
        .collect::<Result<Vec<_>>>()?;
    let mut remapped = Vec::new();
    for mut pair in flagged_pairs(pairs) {
        let channels: [u32; 2] = serde_json::from_value(pair["channels"].clone())?;
        let Some(a) = rows.get(&channels[0]) else {
            continue;
        };
        let Some(b) = rows.get(&channels[1]) else {
            continue;
        };
        pair["channels"] = json!([a, b]);
        remapped.push(pair);
    }
    Ok(json!({"markers":planes,"pairs":remapped}))
}

pub(crate) fn tile(
    record: &Path,
    project: &Path,
    expected: u64,
    field_id: &str,
    request: super::TileRequest,
    preview_source: Option<u32>,
) -> Result<(std::path::PathBuf, u32, u32)> {
    let analysis = read(project)?;
    revision(&analysis, expected)?;
    let state = imaging(&analysis);
    let field = areas::field(state, field_id)?;
    ensure!(
        matches!(request.layer, ImageLayer::Finding | ImageLayer::Brightness),
        "Choose a projection to preview the image correction."
    );
    let source = channel_for_tile(state, field, request.channel)?;
    let correction = for_field(&analysis, field)?;
    let proposed = preview_source
        .map(|c| preview_model(&analysis, field, c, request.channel))
        .transpose()?
        .unwrap_or(Value::Null);
    let mut data = areas::field_data(project, &analysis, field)?;
    data["correction"] = correction;
    let (x, y, width, height, scale) =
        super::view::tile_geometry(field, request.level, request.x, request.y)?;
    let folder = super::view::display_folder(project)?;
    super::temp_files(&folder)?;
    let key = super::view::key(&(field_id, &data, request, &proposed))?;
    let tile = folder.join(format!("corrected-{key}.bin"));
    let size = 8 * u64::from(width) * u64::from(height);
    if !tile
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() == size)
    {
        let temporary = tempfile::NamedTempFile::new_in(&folder)?;
        run::<Value>(
            record,
            project,
            &json!({
                "task":"calibration_tile","field":data,"source":source,"layer":request.layer,"proposed":proposed,
                "x":x,"y":y,"scale":scale,"width":width,"height":height,"output":temporary.path(),
            }),
        )?;
        ensure!(
            temporary.as_file().metadata()?.len() == size,
            "The corrected tile is incomplete."
        );
        temporary.persist(&tile)?;
    }
    Ok((tile, width, height))
}

fn channel_for_tile(state: &GuidedImaging, field: &ImageField, channel: u32) -> Result<usize> {
    areas::channel_indices(state, field)?
        .remove(&channel)
        .context("That Channels row has no matching channel in this field.")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measured(unmix: bool) -> GuidedAnalysis {
        let steps: Vec<_> = sandhill_proto::GuidedKind::Immunofluorescence
            .steps()
            .iter()
            .map(|id| json!({"id": id, "status": "done", "facts": {}}))
            .collect();
        let mut analysis: GuidedAnalysis = serde_json::from_value(json!({
            "version": 1, "kind": "immunofluorescence", "name": "Tumour vessels",
            "inputs": [], "steps": steps,
        }))
        .unwrap();
        analysis.steps[STEP].facts = json!({"calibration": {
            "settings": {"unmix": unmix},
            "model": {"pairs": [
                {"fraction": 0.08, "markers": ["CD31", "αSMA"], "channels": [1, 2]},
                {"fraction": 0.02, "markers": ["αSMA", "CD31"], "channels": [2, 1]},
            ]},
        }});
        analysis
    }

    /// Bleed-through above 5% reaches the cells' and areas' measurements
    /// while it isn't corrected; once corrected in every field, no warning
    /// is carried to the cells (2d6efd06), nor to the areas.
    #[test]
    fn a_corrected_bleed_through_carries_no_warning() {
        let before = uncorrected_pairs(&measured(false));
        assert_eq!(before.len(), 1);
        assert_eq!(before[0]["markers"], json!(["CD31", "αSMA"]));
        assert!(uncorrected_pairs(&measured(true)).is_empty());
        let markers = [ImageAreaMarker {
            channel: 1,
            vessels: true,
            positive_area: true,
            coverage: None,
        }];
        assert_eq!(area_warnings(&measured(true), &markers), json!([]));
    }
}
