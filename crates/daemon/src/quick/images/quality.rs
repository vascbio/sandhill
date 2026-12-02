use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::Result;
use sandhill_proto::*;
use serde::Deserialize;
use serde_json::{Value, json};

use super::analysis::*;
use crate::quick::guided;

#[derive(Deserialize)]
struct Measurement {
    field: String,
    error: Option<String>,
    #[serde(default)]
    channels: Vec<ChannelMeasurement>,
    focus: Option<f64>,
    #[serde(default)]
    objects: u64,
    #[serde(default)]
    hits: u64,
    #[serde(default)]
    points: Vec<[u32; 2]>,
    #[serde(default)]
    stitched: bool,
    #[serde(default)]
    blocks: Vec<Value>,
}

#[derive(Deserialize)]
struct ChannelMeasurement {
    saturated: Option<f64>,
    dim: Option<f64>,
    corner: Option<f64>,
    background: f64,
}

pub(super) fn group<'a>(state: &'a GuidedImaging, field: &ImageField) -> Option<&'a str> {
    let factor = state.samples.group_factor.as_ref()?;
    state
        .samples
        .rows
        .iter()
        .find(|row| row.sample == field.sample && row.keep)?
        .factors
        .get(factor)
        .map(String::as_str)
        .filter(|group| !group.is_empty())
}

fn metric_fields(state: &GuidedImaging) -> Vec<&ImageField> {
    state
        .fields
        .iter()
        .filter(|field| {
            field.exclusion.is_none()
                && (field.role != ImageRole::Sample
                    || state
                        .samples
                        .rows
                        .iter()
                        .any(|row| row.sample == field.sample && row.keep))
        })
        .collect()
}

fn metric_job(
    project: &Path,
    analysis: &GuidedAnalysis,
    field: &ImageField,
    template: &ImageField,
) -> Result<Value> {
    let state = imaging(analysis);
    let planes = field
        .planes
        .iter()
        .map(|plane| source_channel(project, analysis, plane))
        .collect::<Result<Vec<_>>>()?;
    let index = |i, marker: &ImageMarker| marker_channel(marker, template, field, i);
    let nuclei = state
        .channel_map
        .iter()
        .enumerate()
        .find_map(|(i, marker)| {
            (marker.use_as == ImageChannelUse::Nuclei)
                .then(|| index(i, marker))
                .flatten()
        });
    let auto_channels: Vec<_> = state
        .channel_map
        .iter()
        .enumerate()
        .filter_map(|(i, marker)| {
            (marker.use_as == ImageChannelUse::Marker
                || marker.use_as == ImageChannelUse::NotUsed
                    && marker.marker.to_ascii_lowercase().contains("unstained"))
            .then(|| index(i, marker))
            .flatten()
        })
        .collect();
    Ok(json!({
        "id": field.id, "width":field.width, "height":field.height, "slices":field.slices, "planes": planes,
        "nuclei":nuclei, "auto_channels":auto_channels, "sharpest":field.sharpest,
        "projection":state.settings.projection,
    }))
}

pub(super) fn check(record: &Path, project: &Path) -> Result<()> {
    let _worker = worker_lock(project)?;
    super::can_run(project, &super::Work::Quality)?;
    let mut analysis = read(project)?;
    let state = imaging(&analysis);
    let expected = state.revision;
    let mut results = Vec::new();
    if let Some(reference) = template(&state.fields) {
        let fields = metric_fields(state);
        for (i, field) in fields.iter().enumerate() {
            println!(
                "Field {} of {} · checking {}",
                i + 1,
                fields.len(),
                field.name
            );
            let measured = (|| -> Result<Measurement> {
                let fields = [metric_job(project, &analysis, field, reference)?];
                let mut values: Vec<Measurement> =
                    super::run(record, project, &json!({"task":"quality","fields":fields}))?;
                values
                    .pop()
                    .ok_or_else(|| anyhow::anyhow!("The reader didn't return a field."))
            })();
            results.push(measured.unwrap_or_else(|error| Measurement {
                field: field.id.clone(),
                error: Some(error.to_string()),
                channels: Vec::new(),
                focus: None,
                objects: 0,
                hits: 0,
                points: Vec::new(),
                stitched: false,
                blocks: Vec::new(),
            }));
        }
    }
    let quality = summarise(state, &results);
    let _guard = guided::record_lock(project)?;
    revision(&read(project)?, expected)?;
    analysis.steps[3].status = if quality
        .checks
        .iter()
        .any(|c| c.status == ImageCheckStatus::Warning)
    {
        GuidedStatus::Warning
    } else {
        GuidedStatus::Done
    };
    analysis.steps[3].facts["stitched_blocks"] = json!(
        results
            .iter()
            .filter(|row| row.stitched)
            .map(|row| (row.field.as_str(), &row.blocks))
            .collect::<BTreeMap<_, _>>()
    );
    imaging_mut(&mut analysis).quality = Some(quality);
    advance(project, analysis)?;
    Ok(())
}

fn finding(
    field: &str,
    channel: Option<usize>,
    value: Option<f64>,
    limit: Option<f64>,
) -> ImageFinding {
    ImageFinding {
        field: field.into(),
        channel: channel.map(|c| c as u32),
        value,
        limit,
        example_field: None,
        points: Vec::new(),
    }
}

fn row(
    id: &str,
    severity: ImageCheckStatus,
    found: Vec<ImageFinding>,
    text: &str,
    clear: &str,
) -> ImageCheck {
    let (status, text) = if found.is_empty() {
        (ImageCheckStatus::Passed, clear)
    } else {
        (severity, text)
    };
    let fields = found
        .iter()
        .map(|item| item.field.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    ImageCheck {
        id: id.into(),
        status,
        text: text.into(),
        fields,
        findings: found,
    }
}

fn median(values: impl IntoIterator<Item = f64>) -> Option<f64> {
    let mut values: Vec<_> = values.into_iter().collect();
    values.sort_unstable_by(f64::total_cmp);
    let mid = values.len() / 2;
    let upper = *values.get(mid)?;
    Some(if values.len().is_multiple_of(2) {
        (values[mid - 1] + upper) / 2.0
    } else {
        upper
    })
}

fn summarise(state: &GuidedImaging, measured: &[Measurement]) -> ImageQuality {
    use ImageCheckStatus::{Later, Note, Warning};
    let fields: BTreeMap<_, _> = state
        .fields
        .iter()
        .map(|field| (field.id.as_str(), field))
        .collect();
    let mut checks = Vec::new();
    let valid: Vec<_> = measured.iter().filter(|m| m.error.is_none()).collect();
    let failed: Vec<_> = measured.iter().filter(|m| m.error.is_some()).collect();
    if !failed.is_empty() {
        let text = failed
            .iter()
            .map(|m| {
                format!(
                    "{}: {}",
                    fields[m.field.as_str()].name,
                    m.error.as_deref().unwrap_or_default()
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        checks.push(row(
            "read_error",
            Warning,
            failed
                .iter()
                .map(|m| finding(&m.field, None, None, None))
                .collect(),
            &text,
            "",
        ));
    }
    let display = metric_fields(state)
        .into_iter()
        .filter(|f| f.display_only)
        .map(|f| finding(&f.id, None, None, None))
        .collect();
    checks.push(row("display_copies", Warning, display, "These look like pictures saved for display. Brightness measures need the microscope originals.", "The fields in use are microscope originals."));
    let mut saturated = Vec::new();
    let mut dim = Vec::new();
    let mut uneven = Vec::new();
    for m in &valid {
        for (c, v) in m.channels.iter().enumerate() {
            if fields[m.field.as_str()].display_only {
                continue;
            }
            if v.saturated.is_some_and(|x| x > 0.001) {
                saturated.push(finding(&m.field, Some(c), v.saturated, Some(0.001)));
            }
            if v.dim.is_some_and(|x| x < 1.0 / 16.0) {
                dim.push(finding(&m.field, Some(c), v.dim, Some(1.0 / 16.0)));
            }
            if v.corner.is_some_and(|x| x < 0.70) {
                uneven.push(finding(&m.field, Some(c), v.corner, Some(0.70)));
            }
        }
    }
    checks.push(row("saturation", Warning, saturated, "More than 1 in 1,000 tissue pixels reach the top step. Channel brightness is underestimated in these fields.", "No measured channel exceeded the saturation mark."));
    checks.push(row(
        "dim",
        Note,
        dim,
        "These fields use less than a sixteenth of their channels' range. Noise weighs more.",
        "No measured channel was below the dimness mark.",
    ));
    let stitched: Vec<_> = valid
        .iter()
        .filter(|row| row.stitched)
        .map(|row| row.field.clone())
        .collect();
    if !stitched.is_empty() {
        checks.push(ImageCheck { id:"stitched_quality".into(), status:Note,
            text:"Stitched sections use focus by block. Uneven light is evaluated on individual microscope fields.".into(),
            fields:stitched,findings:Vec::new() });
    }
    checks.push(row("uneven_light", Warning, uneven, "A corner is below 70% of the middle's brightness. Correct all fields the same way or leave out a field with a reason.", "No measured corner was below the uneven illumination mark."));

    let focus: Vec<_> = valid
        .iter()
        .filter_map(|m| Some((m.field.as_str(), m.focus?)))
        .collect();
    let sharp = focus.iter().max_by(|a, b| a.1.total_cmp(&b.1));
    let mut blurry = Vec::new();
    if let Some(center) = median(focus.iter().map(|(_, v)| *v)) {
        let spread = median(focus.iter().map(|(_, v)| (v - center).abs())).unwrap_or_default();
        let limit = center - 3.0 * spread;
        for &(id, score) in &focus {
            if score < limit {
                let mut item = finding(id, None, Some(score), Some(limit));
                item.example_field = sharp.map(|(field, _)| (*field).into());
                blurry.push(item);
            }
        }
    }
    if focus.is_empty() {
        checks.push(ImageCheck {
            id: "focus".into(),
            status: Note,
            text: "Focus could not be compared on a nuclei channel.".into(),
            fields: Vec::new(),
            findings: Vec::new(),
        });
    } else {
        checks.push(row("focus", Warning, blurry, "The nuclei channel's power spectrum falls more steeply than the experiment's mark (median less three median absolute deviations).", "No nuclei channel was below the focus mark."));
    }

    let reference = template(&state.fields);
    let mut background = Vec::new();
    let mut bg_comparisons = Vec::new();
    if let Some(reference) = reference {
        for (idx, marker) in state
            .channel_map
            .iter()
            .enumerate()
            .filter(|(_, m)| m.use_as != ImageChannelUse::NotUsed)
        {
            let values: Vec<_> = valid
                .iter()
                .filter_map(|m| {
                    let field = fields[m.field.as_str()];
                    if field.display_only || field.role != ImageRole::Sample {
                        return None;
                    }
                    let c = marker_channel(marker, reference, field, idx)?;
                    Some((
                        m.field.as_str(),
                        c,
                        m.channels.get(c)?.background,
                        group(state, field),
                    ))
                })
                .collect();
            let Some(center) = median(values.iter().map(|(_, _, v, _)| *v)) else {
                continue;
            };
            let mut groups = BTreeMap::<&str, Vec<f64>>::new();
            for (field, c, value, group) in &values {
                if *value > 2.0 * center {
                    background.push(finding(field, Some(*c), Some(*value), Some(2.0 * center)));
                }
                if let Some(group) = group {
                    groups.entry(group).or_default().push(*value);
                }
            }
            let levels: Vec<_> = groups
                .iter()
                .filter_map(|(group, levels)| {
                    Some((*group, median(levels.iter().copied())?, levels.len()))
                })
                .collect();
            let low = levels.iter().map(|(_, v, _)| *v).min_by(f64::total_cmp);
            let high = levels.iter().map(|(_, v, _)| *v).max_by(f64::total_cmp);
            let differs = low.zip(high).is_some_and(|(l, h)| h > l + l.abs() * 0.5);
            if differs {
                background.extend(values.iter().filter_map(|(field, c, value, group)| {
                    let above = levels
                        .iter()
                        .any(|(g, v, _)| Some(*g) == *group && Some(*v) == high);
                    above.then(|| {
                        finding(
                            field,
                            Some(*c),
                            Some(*value),
                            low.map(|v| v + v.abs() * 0.5),
                        )
                    })
                }));
            }
            if !levels.is_empty() {
                bg_comparisons.push(ImageSettingComparison {
                    setting: "background".into(),
                    channel: Some(idx as u32),
                    differs_by_group: differs,
                    values: levels
                        .into_iter()
                        .map(|(group, level, count)| {
                            (
                                (*group).into(),
                                BTreeMap::from([(level.to_string(), count as u32)]),
                            )
                        })
                        .collect(),
                });
            }
        }
    }
    checks.push(row(
        "background",
        Warning,
        background,
        "Background can explain some of the brightness difference. See values by group.",
        "No measured background was above the field or group mark.",
    ));

    let mut object_counts = BTreeMap::<_, (u64, u64)>::new();
    for m in &valid {
        let field = fields[m.field.as_str()];
        if field.role == ImageRole::Sample && !field.display_only {
            let total = object_counts.entry(field.sample.as_str()).or_default();
            total.0 += m.objects;
            total.1 += m.hits;
        }
    }
    let auto: Vec<_> = valid
        .iter()
        .filter_map(|m| {
            let field = fields[m.field.as_str()];
            let &(objects, hits) = object_counts.get(field.sample.as_str())?;
            let fraction = hits as f64 / objects as f64;
            if fraction >= 0.01
                && !m.points.is_empty()
                && !field.display_only
                && field.role == ImageRole::Sample
            {
                let mut item = finding(&m.field, None, Some(fraction), Some(0.01));
                item.points.clone_from(&m.points);
                Some(item)
            } else {
                None
            }
        })
        .collect();
    let suggested = !auto.is_empty();
    checks.push(row("autofluorescence", Note, auto, "At least 1% of a sample's bright objects shine in every marker channel. Review the examples. Leaving them out takes effect once cells are found.", "No measured sample was above the autofluorescence mark."));
    let ordered = reference
        .map(|reference| {
            metric_fields(state)
                .into_iter()
                .filter(|f| {
                    f.role == ImageRole::Sample
                        && !f.display_only
                        && state
                            .channel_map
                            .iter()
                            .enumerate()
                            .any(|(idx, m)| marker_channel(m, reference, f, idx) != Some(idx))
                })
                .map(|f| finding(&f.id, None, None, None))
                .collect()
        })
        .unwrap_or_default();
    checks.push(row(
        "channel_order",
        Note,
        ordered,
        "These fields use a different channel order. See the channel assignments.",
        "Fields in use have their channels in the same order.",
    ));
    let kept: Vec<_> = state.samples.rows.iter().filter(|r| r.keep).collect();
    let mut balance = Vec::new();
    if let Some(mid) = median(kept.iter().map(|r| f64::from(r.usable_fields))) {
        let limit = mid / 3.0;
        balance.extend(
            kept.iter()
                .filter(|r| f64::from(r.usable_fields) < limit)
                .flat_map(|r| {
                    state
                        .fields
                        .iter()
                        .filter(move |f| f.role == ImageRole::Sample && f.sample == r.sample)
                        .map(move |f| {
                            finding(&f.id, None, Some(f64::from(r.usable_fields)), Some(limit))
                        })
                }),
        );
    }
    checks.push(row(
        "balance",
        Note,
        balance,
        "Some samples have under a third of the usual number of usable fields.",
        "Field counts are balanced across the samples in use.",
    ));
    checks.push(ImageCheck { id:"bleed_through".into(), status:Later, text:"Choose single-stained controls to measure bleed-through. Check the cells can flag correlated brightness without them.".into(), fields:Vec::new(), findings:Vec::new() });

    let (mut settings, missing, different_fields) = compare_settings(state);
    let mut settings_check = row(
        "settings",
        Warning,
        different_fields,
        "Microscope settings differ. Settings that follow the groups can prevent brightness comparisons.",
        "No differences were found in the recorded microscope settings.",
    );
    if missing {
        if settings_check.status != Warning {
            settings_check.status = Warning;
            settings_check.text = "Some files have no acquisition settings to compare. Confirm if every field used the same settings.".into();
        } else {
            settings_check
                .text
                .push_str(" Some files also lack acquisition settings.");
        }
    }
    checks.insert(0, settings_check);
    settings.extend(bg_comparisons);
    ImageQuality {
        fields_checked: valid.len() as u32,
        checks,
        settings_by_group: settings,
        needs_settings_confirmation: missing,
        suggest_exclude_autofluorescence: suggested,
    }
}

type Comparable = BTreeMap<(String, Option<u32>), String>;

fn microscope_settings(
    state: &GuidedImaging,
    reference: &ImageField,
    field: &ImageField,
) -> Comparable {
    let display_settings = ["objective", "microscope", "binning"];
    let mut kept: Comparable = field
        .serial_settings
        .iter()
        .filter(|(name, _)| display_settings.contains(&name.as_str()))
        .map(|(name, value)| ((name.clone(), None), value.clone()))
        .collect();
    for (key, val) in [
        ("pixel_x_um", field.pixel_x_um),
        ("pixel_y_um", field.pixel_y_um),
        ("z_step_um", field.z_step_um),
    ] {
        if let Some(val) = val {
            kept.insert((key.into(), None), format!("{val:.6} µm"));
        }
    }
    for (i, marker) in state
        .channel_map
        .iter()
        .enumerate()
        .filter(|(_, m)| m.use_as != ImageChannelUse::NotUsed)
    {
        let Some(c) = marker_channel(marker, reference, field, i) else {
            continue;
        };
        let channel = &field.channels[c];
        let index = Some(i as u32);
        if let Some(bits) = channel.bit_depth {
            kept.insert(("bit_depth".into(), index), bits.to_string());
        }
        kept.extend(
            channel
                .settings
                .iter()
                .map(|(name, val)| ((name.clone(), index), val.clone())),
        );
    }
    kept
}

fn compare_settings(
    state: &GuidedImaging,
) -> (Vec<ImageSettingComparison>, bool, Vec<ImageFinding>) {
    let Some(reference) = template(&state.fields) else {
        return (Vec::new(), false, Vec::new());
    };
    let fields: Vec<_> = metric_fields(state)
        .into_iter()
        .filter(|f| f.role == ImageRole::Sample && !f.display_only)
        .map(|field| (field, microscope_settings(state, reference, field)))
        .collect();
    let missing = fields.iter().any(|(field, values)| {
        field.format == "tiff"
            && values.keys().all(|(name, _)| {
                matches!(
                    name.as_str(),
                    "bit_depth" | "pixel_x_um" | "pixel_y_um" | "z_step_um"
                )
            })
    });
    let keys: BTreeSet<_> = fields
        .iter()
        .flat_map(|(_, values)| values.keys().cloned())
        .collect();
    let mut differing = BTreeSet::new();
    let rows = keys
        .into_iter()
        .map(|key| {
            let mut values = BTreeMap::<String, BTreeMap<String, u32>>::new();
            let mut known = BTreeSet::new();
            for (field, settings) in &fields {
                let group = group(state, field).unwrap_or("Unassigned");
                let value = settings.get(&key).map_or("Unknown", String::as_str);
                if value != "Unknown" {
                    known.insert(value);
                }
                *values
                    .entry(group.into())
                    .or_default()
                    .entry(value.into())
                    .or_default() += 1;
            }
            let differs_by_group = known.len() > 1
                && values.len() > 1
                && values
                    .values()
                    .all(|v| v.len() == 1 && !v.contains_key("Unknown"));
            if known.len() > 1 {
                differing.extend(
                    fields
                        .iter()
                        .filter(|(_, settings)| settings.contains_key(&key))
                        .map(|(field, _)| field.id.as_str()),
                );
            }
            ImageSettingComparison {
                setting: key.0,
                channel: key.1,
                values,
                differs_by_group,
            }
        })
        .collect();
    (
        rows,
        missing,
        differing
            .into_iter()
            .map(|field| finding(field, None, None, None))
            .collect(),
    )
}
