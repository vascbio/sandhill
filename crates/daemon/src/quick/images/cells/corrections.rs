//! Replay field edits on the original labels and publish one immutable revision.

use std::{collections::HashSet, path::Path};

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    CellCorrection, FindCellSettings, GuidedAnalysis, GuidedImaging, GuidedStatus, ImageField,
};
use serde_json::{Value, json};

use super::{
    CHECK, FIND, advance, bundle, cell_fixes, check_data, checked_path, field_job, full_run,
    imaging, invalidate, read, record_lock, region_polygons, relative, revision, run, worker_lock,
};

pub(crate) fn edit(
    record: &Path,
    project: &Path,
    expected: u64,
    field: &str,
    corrections: &[CellCorrection],
) -> Result<GuidedImaging> {
    // Reading the updated table after the previous mark can still own the
    // worker. Wait briefly, then check the revision under the lock as usual.
    let _worker = if corrections
        .iter()
        .any(|c| matches!(c, CellCorrection::Grade { .. }))
    {
        super::super::analysis::worker_lock_for(project, super::super::AREA_HANDOFF)?
    } else {
        worker_lock(project)?
    };
    let analysis = read(project)?;
    revision(&analysis, expected)?;
    let image = image(&analysis, field)?;
    validate(image, corrections)?;
    let mut checked = analysis.steps[CHECK].facts.clone();
    let before = checked["corrections"][field].as_array().map_or(0, Vec::len);
    let timestamp = crate::journal::now_ms();
    for correction in corrections {
        if let CellCorrection::ExcludeRegion { outline } = correction {
            entries(&mut checked["excluded_regions"], field)?
                .push(json!({"outline":outline,"at_ms":timestamp}));
        } else {
            let mut entry = serde_json::to_value(correction)?;
            entry["at_ms"] = json!(timestamp);
            entry["revision"] = json!(expected + 1);
            entries(&mut checked["corrections"], field)?.push(entry);
        }
    }
    publish(record, project, analysis, checked, expected, field, before)
}

pub(crate) fn apply_qupath(
    record: &Path,
    project: &Path,
    expected: u64,
    field_id: &str,
    use_detections: bool,
    complete: bool,
    settings: FindCellSettings,
) -> Result<GuidedImaging> {
    let _worker = worker_lock(project)?;
    let mut analysis = read(project)?;
    revision(&analysis, expected)?;
    let field = image(&analysis, field_id)?;
    let identity = &field
        .planes
        .first()
        .context("This field has no source plane.")?
        .sha256;
    let import = &analysis.steps[super::super::areas::STEP].facts["qupath"][field_id];
    ensure!(
        import["field_sha256"] == *identity,
        "Import this field's QuPath objects first."
    );
    let imported = checked_path(
        project,
        import["folder"]
            .as_str()
            .context("Missing QuPath objects.")?,
    )?;
    let current = super::qupath_source(project, &analysis, field_id)?;
    if field.dab() {
        ensure!(
            current.is_some() && !use_detections && !complete,
            "Prepare manual marking first. Bring outlines in for review without replacing other marks."
        );
    }
    ensure!(
        !use_detections || current.is_none(),
        "Use QuPath fixes for a field that already has cells."
    );
    ensure!(
        use_detections || current.is_some(),
        "Find the cells or choose Use QuPath detections first."
    );
    let mut changes: Vec<Value> = run(
        record,
        project,
        &json!({"task":"qupath_changes","dab":field.dab(),"imported":imported,
        "source":current,"thresholds":super::super::qupath::thresholds(&analysis),"identity":format!("{identity}:{field_id}"),"complete":complete}),
    )?;
    if changes.is_empty() {
        return Ok(imaging(&analysis).clone());
    }
    let mut blank = None;
    if current.is_none() {
        let dir = bundle(project, "cells", "qupath-base-")?;
        let folder = relative(project, dir.path())?;
        let mut found = super::finding(&analysis)?;
        let full = found.full.get_or_insert_with(|| super::CellRun {
            settings,
            device: "cpu".into(),
            model: None,
            version: "QuPath detections".into(),
            runtime_version: "QuPath GeoJSON".into(),
            fields: Vec::new(),
        });
        full.fields.retain(|f| f.field != field_id);
        full.fields.push(super::FoundField {
            field: field_id.into(),
            folder,
            cells: 0,
            ungraded: 0,
            autofluorescence: 0,
            background: Default::default(),
            diameter_um: None,
            original_folder: None,
        });
        analysis.steps[FIND].status = GuidedStatus::Done;
        analysis.steps[FIND].facts = json!(found);
        if analysis.steps[FIND].methods.is_none() {
            analysis.steps[FIND].methods = Some("QuPath detections supplied the outlines. Sandhill measured the original pixels within them.".into());
        }
        blank = Some(dir);
    }
    let mut checked = analysis.steps[CHECK].facts.clone();
    if checked["excluded_regions"].is_null() {
        checked["excluded_regions"] = json!({});
    }
    if checked["corrections"].is_null() {
        checked["corrections"] = json!({});
    }
    let fixes = entries(&mut checked["corrections"], field_id)?;
    let first = fixes.len();
    for change in &mut changes {
        change["source"] = json!("in QuPath");
        change["revision"] = json!(expected + 1);
        change["at_ms"] = json!(crate::journal::now_ms());
    }
    fixes.extend(changes);
    let state = publish(
        record, project, analysis, checked, expected, field_id, first,
    )?;
    if let Some(blank) = blank {
        let _ = blank.keep();
    }
    Ok(state)
}

pub(crate) fn undo(
    record: &Path,
    project: &Path,
    expected: u64,
    selected: Option<(String, usize)>,
) -> Result<GuidedImaging> {
    let _worker = worker_lock(project)?;
    let analysis = read(project)?;
    revision(&analysis, expected)?;
    let fixes = cell_fixes(&analysis);
    let (field, index) = match selected {
        Some(selected) => selected,
        None => fixes
            .iter()
            .filter_map(|(field, rows)| {
                let rows = rows.as_array()?;
                let last = rows.last()?;
                Some((field, rows.len() - 1, last))
            })
            .max_by_key(|(field, _, fix)| (fix["revision"].as_u64(), fix["at_ms"].as_u64(), *field))
            .map(|(field, index, _)| (field.clone(), index))
            .context("There is no cell fix to undo.")?,
    };
    let mut checked = analysis.steps[CHECK].facts.clone();
    let rows = entries(&mut checked["corrections"], &field)?;
    ensure!(index < rows.len(), "There is no cell fix at that position.");
    let fix = rows.remove(index);
    let mut affected: HashSet<_> = affected_cells(&fix).collect();
    let timestamp = crate::journal::now_ms();
    let mut undone = vec![json!({"field":field,"fix":fix,"at_ms":timestamp,
        "revision":expected + 1,"reason":"selected"})];
    let mut current = 0;
    rows.retain(|later| {
        let later_index = current;
        current += 1;
        if later_index < index {
            return true;
        }
        if input_cells(later).any(|cell| affected.contains(&cell)) {
            affected.extend(affected_cells(later));
            undone.push(json!({"field":field,"fix":later,"at_ms":timestamp,
                "revision":expected + 1,"reason":"depends_on_undone_fix"}));
            false
        } else {
            true
        }
    });
    if rows.is_empty() {
        checked["corrections"]
            .as_object_mut()
            .context("Invalid cell fixes.")?
            .remove(&field);
    }
    if checked["undone_fixes"].is_null() {
        checked["undone_fixes"] = json!([]);
    }
    checked["undone_fixes"]
        .as_array_mut()
        .context("Invalid undo history.")?
        .extend(undone);
    publish(
        record,
        project,
        analysis,
        checked,
        expected,
        &field,
        usize::MAX,
    )
}

fn input_cells(fix: &Value) -> impl Iterator<Item = u64> {
    fix["cell"]
        .as_u64()
        .into_iter()
        .chain(cell_ids(&fix["cells"]))
}

fn cell_ids(ids: &Value) -> impl Iterator<Item = u64> {
    ids.as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
}

fn affected_cells(fix: &Value) -> impl Iterator<Item = u64> {
    input_cells(fix).chain(cell_ids(&fix["result_cells"]))
}

fn entries<'a>(map: &'a mut Value, field: &str) -> Result<&'a mut Vec<Value>> {
    let row = map
        .as_object_mut()
        .context("Invalid cell edits.")?
        .entry(field)
        .or_insert_with(|| json!([]));
    row.as_array_mut().context("Invalid field edits.")
}

fn image<'a>(analysis: &'a GuidedAnalysis, field: &str) -> Result<&'a ImageField> {
    imaging(analysis)
        .fields
        .iter()
        .find(|row| row.id == field)
        .context("Unknown image field.")
}

fn publish(
    record: &Path,
    project: &Path,
    mut analysis: GuidedAnalysis,
    mut checked: Value,
    expected: u64,
    field: &str,
    first_new: usize,
) -> Result<GuidedImaging> {
    let mut facts = full_run(&analysis)?;
    let found = facts.full.as_mut().context("Find the cells first.")?;
    let entry = found
        .fields
        .iter_mut()
        .find(|row| row.field == field)
        .context("Unknown field with outlines.")?;
    let data = field_job(
        project,
        &analysis,
        image(&analysis, field)?,
        &found.settings,
    )?;
    let original = entry.original_folder.as_deref().unwrap_or(&entry.folder);
    let source = checked_path(project, original)?;
    let output = bundle(project, "cells", "corrected-")?;
    let regions = checked["excluded_regions"]
        .as_object()
        .context("Invalid excluded regions.")?;
    let changes = checked["corrections"][field]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    let last_id = checked["undone_fixes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| row["field"] == field)
        .flat_map(|row| cell_ids(&row["fix"]["result_cells"]))
        .chain(
            changes
                .iter()
                .flat_map(|row| cell_ids(&row["result_cells"])),
        )
        .max()
        .unwrap_or(0);
    let mut result: Value = run(
        record,
        project,
        &json!({
            "task":"edit_cells", "field":data, "settings":found.settings,
            "source":source, "output":output.path(), "corrections":changes,
            "last_fix_id":last_id,
            "regions":region_polygons(regions, field),
        }),
    )?;
    if let Some(changes) = checked["corrections"]
        .get_mut(field)
        .and_then(Value::as_array_mut)
    {
        let effects = result["fix_results"]
            .as_array()
            .context("Missing cell edit results.")?;
        ensure!(
            changes.len() == effects.len(),
            "The cell edit record is incomplete."
        );
        for (index, (change, effect)) in changes.iter_mut().zip(effects).enumerate() {
            if index >= first_new {
                change["result_cells"] = effect.clone();
            } else {
                ensure!(
                    change["result_cells"] == *effect,
                    "A saved fix changed while replaying it."
                );
            }
        }
    }
    result["field"] = json!(field);
    result["folder"] = json!(relative(project, output.path())?);
    result["original_folder"] = json!(original);
    result["diameter_um"] = json!(entry.diameter_um);
    *entry = serde_json::from_value(result)?;
    let fresh = check_data(record, project, &analysis, found)?;
    checked["bleed_through"] = fresh["bleed_through"].clone();
    checked["used_single_stained"] = fresh["used_single_stained"].clone();
    checked["autofluorescence"] = fresh["autofluorescence"].clone();
    if checked["manual_patches"].is_null() {
        checked["manual_patches"] = fresh["manual_patches"].clone();
        checked["patches"] = fresh["patches"].clone();
        checked["blind_samples"] = fresh["blind_samples"].clone();
    }
    // The old score described the previous labels. The marks remain
    // available for review against the corrected outlines.
    checked["hand_score"] = Value::Null;
    analysis.steps[FIND].outputs = found
        .fields
        .iter()
        .map(|row| format!("{}/cells.tif", row.folder))
        .collect();
    analysis.steps[FIND].facts = json!(facts);
    analysis.steps[CHECK].facts = checked;
    invalidate(&mut analysis, CHECK);
    let _guard = record_lock(project)?;
    revision(&read(project)?, expected)?;
    let updated = advance(project, analysis)?;
    let _ = output.keep();
    Ok(updated)
}

fn validate(field: &ImageField, corrections: &[CellCorrection]) -> Result<()> {
    ensure!(
        (1..=256).contains(&corrections.len()),
        "Send between 1 and 256 cell edits."
    );
    let in_field = |[x, y]: [f64; 2]| {
        (0.0..f64::from(field.width)).contains(&x) && (0.0..f64::from(field.height)).contains(&y)
    };
    let polygon = |points: &[[f64; 2]]| {
        (3..=4096).contains(&points.len()) && points.iter().copied().all(in_field)
    };
    for correction in corrections {
        let valid = match correction {
            CellCorrection::Grade { point, cell, grade } => {
                field.dab() && *grade <= 3 && in_field(*point) && cell != &Some(0)
            }
            CellCorrection::Remove { cell } => *cell > 0,
            CellCorrection::Merge { cells: [a, b] } => *a > 0 && *b > 0 && a != b,
            CellCorrection::Split { cell, line } => {
                *cell > 0 && line[0] != line[1] && line.iter().copied().all(in_field)
            }
            CellCorrection::Draw { outline, nucleus } => {
                polygon(outline) && nucleus.as_deref().is_none_or(polygon)
            }
            CellCorrection::ExcludeRegion { outline } => polygon(outline),
        };
        ensure!(
            valid,
            "The cell edit is outside the field or has invalid geometry."
        );
    }
    Ok(())
}
