//! Exchange files with QuPath on the device holding the analysis.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use sandhill_proto::{GuidedAnalysis, ImageQuPathExport, ImageRegion};
use serde_json::{Value, json};
use std::collections::BTreeMap;

use super::{analysis, areas, cells, run};
use crate::quick::guided::{file_sha256, record_lock};

fn input(path: &Path, limit: u64) -> Result<PathBuf> {
    let path = path.canonicalize()?;
    let metadata = path.metadata()?;
    ensure!(
        metadata.is_file() && metadata.len() <= limit,
        "Choose a regular QuPath export under 256 MiB."
    );
    Ok(path)
}

const QUALITY: usize = 3;

#[derive(serde::Serialize, serde::Deserialize)]
struct RegionFix {
    id: uuid::Uuid,
    source: String,
    #[serde(default)]
    revision: u64,
    #[serde(default)]
    at_ms: i64,
    before: Option<ImageRegion>,
    after: ImageRegion,
}

fn region_uuid(identity: &str, field: &str, id: &str) -> String {
    if uuid::Uuid::parse_str(id).is_ok() {
        return id.into();
    }
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(format!("{identity}:{field}:{id}"));
    uuid::Builder::from_custom_bytes(std::array::from_fn(|i| digest[i]))
        .into_uuid()
        .to_string()
}

/// The same region in the same place. GeoJSON writes a ring closed, its
/// first corner repeated last, while a region drawn in Sandhill keeps it
/// open: a region sent to QuPath and brought back unchanged is no change.
fn same_region(a: &ImageRegion, b: &ImageRegion) -> bool {
    let open = |r: &ImageRegion| -> Vec<Vec<Vec<[f64; 2]>>> {
        r.polygons
            .iter()
            .map(|p| {
                p.rings
                    .iter()
                    .map(|ring| match ring.split_last() {
                        Some((last, rest)) if rest.first() == Some(last) => rest.to_vec(),
                        _ => ring.clone(),
                    })
                    .collect()
            })
            .collect()
    };
    a.id == b.id
        && a.field == b.field
        && a.name == b.name
        && a.exclude == b.exclude
        && open(a) == open(b)
}

fn region_fixes(guide: &GuidedAnalysis) -> Result<Vec<RegionFix>> {
    let saved = &guide.steps[QUALITY].facts["qupath_region_fixes"];
    Ok(if saved.is_null() {
        Vec::new()
    } else {
        serde_json::from_value(saved.clone())?
    })
}

pub(crate) fn undo_region(project: &Path, expected: u64, id: uuid::Uuid) -> Result<GuidedAnalysis> {
    let _worker = analysis::worker_lock(project)?;
    let mut guide = analysis::read(project)?;
    analysis::revision(&guide, expected)?;
    let mut fixes = region_fixes(&guide)?;
    let index = fixes
        .iter()
        .position(|fix| fix.id == id)
        .context("Choose a saved QuPath region fix.")?;
    let fix = fixes.remove(index);
    ensure!(
        fixes[index..]
            .iter()
            .all(|later| later.after.id != fix.after.id),
        "Undo the newer fix for this region first."
    );
    let mut regions = areas::regions(&guide)?;
    let current = regions
        .iter_mut()
        .find(|r| **r == fix.after)
        .context("This region has changed since the QuPath fix.")?;
    if let Some(before) = fix.before {
        *current = before;
    } else {
        regions.retain(|r| r.id != fix.after.id);
    }
    guide.steps[QUALITY].facts["qupath_region_fixes"] = json!(fixes);
    guide.steps[QUALITY].facts["regions"] = json!(regions);
    guide.steps[areas::STEP].facts["regions"] = json!(regions);
    cells::invalidate(&mut guide, 6);
    let _guard = record_lock(project)?;
    analysis::revision(&analysis::read(project)?, expected)?;
    analysis::advance(project, guide)?;
    analysis::read(project)
}

pub(crate) struct Import<'a> {
    pub(crate) field: &'a str,
    pub(crate) geojson: &'a Path,
    pub(crate) measurements: Option<&'a Path>,
    pub(crate) exclude: bool,
    pub(crate) class_regions: BTreeMap<String, String>,
}

pub(crate) fn import(
    record: &Path,
    project: &Path,
    expected: u64,
    request: Import<'_>,
    preview: bool,
) -> Result<Value> {
    let _worker = (!preview)
        .then(|| analysis::worker_lock(project))
        .transpose()?;
    let mut guide = analysis::read(project)?;
    analysis::revision(&guide, expected)?;
    let field = if request.field.is_empty() {
        let name = request
            .geojson
            .file_stem()
            .and_then(|s| s.to_str())
            .context("The QuPath file needs a name.")?;
        let candidates: Vec<_> = analysis::imaging(&guide)
            .fields
            .iter()
            .filter(|f| {
                f.name.eq_ignore_ascii_case(name)
                    || f.planes.iter().any(|plane| {
                        let path = Path::new(&plane.file);
                        path.file_stem()
                            .and_then(|s| s.to_str())
                            .is_some_and(|s| s.eq_ignore_ascii_case(name))
                            || path
                                .file_name()
                                .and_then(|s| s.to_str())
                                .is_some_and(|s| s.eq_ignore_ascii_case(name))
                    })
            })
            .collect();
        ensure!(
            candidates.len() == 1,
            "Choose which field matches this QuPath image name."
        );
        candidates[0]
    } else {
        areas::field(analysis::imaging(&guide), request.field)?
    };
    let field_id = field.id.clone();
    let geojson = input(request.geojson, 256 * 1024 * 1024)?;
    let table = request
        .measurements
        .map(|p| input(p, 256 * 1024 * 1024))
        .transpose()?;
    let output = (!preview)
        .then(|| cells::bundle(project, "qupath", "import-"))
        .transpose()?;
    let mut previous = Vec::new();
    let snapshots = &guide.steps[areas::STEP].facts["qupath"];
    for (id, entry) in snapshots.as_object().into_iter().flatten() {
        if id == &field_id {
            continue;
        }
        if let Ok(other) = areas::field(analysis::imaging(&guide), id)
            && other
                .planes
                .first()
                .is_some_and(|plane| entry["field_sha256"] == plane.sha256)
            && let Some(folder) = entry["folder"].as_str()
        {
            previous
                .push(json!({"name":other.name,"folder":cells::checked_path(project, folder)?}));
        }
    }
    let response: Value = run(
        record,
        project,
        &json!({
            "task":"qupath_import","dab":field.dab(),"field_sha256":field.planes[0].sha256,"field":field_id,"name":field.name,"width":field.width,
            "height":field.height,"geojson":geojson,"measurements":table,"previous":previous,"exclude":request.exclude,"class_regions":request.class_regions,"output":output.as_ref().map(|dir| dir.path())
        }),
    )?;
    if preview {
        return Ok(json!({"field":field_id,"regions":response["regions"],
            "cells":response["cells"],"joined":response["joined"],"classes":response["classes"]}));
    }
    let output = output.context("Missing QuPath import folder.")?;
    let provenance = json!({
        "geometry_sha256":file_sha256(&geojson)?, "measurements_sha256":table.as_deref().map(file_sha256).transpose()?
    });
    let new: Vec<ImageRegion> = serde_json::from_value(response["regions"].clone())?;
    let mut regions = areas::regions(&guide)?;
    let mut fixes = region_fixes(&guide)?;
    let identity = &field.planes[0].sha256;
    let mut annotations = guide.steps[areas::STEP].facts["qupath_annotations"][&field_id]
        .as_object()
        .cloned()
        .unwrap_or_default();
    if let Some(classes) = response["annotations"].as_object() {
        annotations.extend(classes.clone());
    }
    let mut changed = false;
    for mut incoming in new {
        let existing = regions.iter_mut().find(|r| {
            r.field == field_id && region_uuid(identity, &field_id, &r.id) == incoming.id
        });
        if let Some(existing) = existing.as_deref() {
            incoming.id.clone_from(&existing.id);
        }
        if existing
            .as_deref()
            .is_some_and(|e| same_region(e, &incoming))
        {
            continue;
        }
        fixes.push(RegionFix {
            id: uuid::Uuid::new_v4(),
            source: "in QuPath".into(),
            revision: expected + 1,
            at_ms: crate::journal::now_ms(),
            before: existing.as_deref().cloned(),
            after: incoming.clone(),
        });
        if let Some(existing) = existing {
            *existing = incoming;
        } else {
            regions.push(incoming);
        }
        changed = true;
    }
    areas::validate_regions(analysis::imaging(&guide), &regions)?;
    let folder = cells::relative(project, output.path())?;
    let result = json!({"folder":folder,"geojson":format!("{folder}/objects.geojson"),
        "measurements":format!("{folder}/measurements.tsv"),"cells":response["cells"],
        "joined":response["joined"],"classes":response["classes"],"source":provenance,"field_sha256":field.planes[0].sha256});
    guide.steps[QUALITY].facts["regions"] = json!(regions);
    guide.steps[QUALITY].facts["qupath_region_fixes"] = json!(fixes);
    let step = &mut guide.steps[areas::STEP];
    step.facts["regions"] = json!(regions);
    step.facts["qupath"][&field_id] = result.clone();
    step.facts["qupath_annotations"][&field_id] = json!(annotations);
    if changed {
        cells::invalidate(&mut guide, 6);
    }
    let _guard = record_lock(project)?;
    analysis::revision(&analysis::read(project)?, expected)?;
    let saved = analysis::advance(project, guide)?;
    let _ = output.keep();
    Ok(json!({"revision":saved.revision,"field":field_id,"import":result}))
}

pub(super) fn thresholds(guide: &GuidedAnalysis) -> Value {
    if cells::ready(guide, 6) {
        guide.steps[6].facts["thresholds"].clone()
    } else {
        json!([])
    }
}

/// Accepts a selected folder without creating or replacing anything in it.
pub(crate) fn destination(project: &Path, into: &str) -> Result<PathBuf> {
    let rel = Path::new(into);
    let path = if rel.is_absolute() || into.starts_with('~') {
        crate::files::resolve(into)?.canonicalize()?
    } else {
        ensure!(
            !into.is_empty()
                && rel
                    .components()
                    .all(|part| matches!(part, std::path::Component::Normal(_))),
            "Choose an absolute folder or a folder within the project."
        );
        let resolved = project.join(rel).canonicalize()?;
        ensure!(
            resolved.starts_with(project.canonicalize()?),
            "Choose an absolute folder outside the project."
        );
        resolved
    };
    ensure!(path.is_dir(), "Choose an existing folder for QuPath files.");
    Ok(path)
}

fn shown_path(project: &Path, path: &Path) -> Result<String> {
    path.strip_prefix(project)
        .unwrap_or(path)
        .to_str()
        .map(str::to_owned)
        .context("Use a Unicode path for QuPath export.")
}

fn field_selection(guide: &GuidedAnalysis, fields: &[String]) -> Result<()> {
    ensure!(
        !fields.is_empty(),
        "Choose which fields to save for QuPath."
    );
    let mut seen = std::collections::BTreeSet::new();
    for id in fields {
        ensure!(seen.insert(id), "Choose each field once.");
        areas::field(analysis::imaging(guide), id)?;
    }
    Ok(())
}

pub(crate) fn plan_export(
    record: &Path,
    project: &Path,
    expected: u64,
    fields: &[String],
    include: &ImageQuPathExport,
    into: Option<&Path>,
) -> Result<Value> {
    let guide = analysis::read(project)?;
    analysis::revision(&guide, expected)?;
    field_selection(&guide, fields)?;
    let mut objects = BTreeMap::new();
    let (mut cells, mut regions, mut exclusions, mut vessels) = (0, 0, 0, 0);
    for id in fields {
        let row = export_field(record, project, &guide, id, include, None)?;
        cells += row["cells"].as_u64().unwrap_or_default();
        regions += row["regions"].as_u64().unwrap_or_default();
        exclusions += row["exclusions"].as_u64().unwrap_or_default();
        vessels += row["vessels"].as_u64().unwrap_or_default();
        objects.insert(id, row);
    }
    let into = into
        .map(|path| shown_path(project, path))
        .transpose()?
        .unwrap_or_else(|| "results/qupath".into());
    Ok(
        json!({"into":into,"fields":objects,"geojson_files":fields.len(),"cells":cells,
        "regions":regions,"exclusions":exclusions,"vessels":vessels,"writes_cells_table":cells > 0}),
    )
}

pub(crate) fn export(
    record: &Path,
    project: &Path,
    expected: u64,
    field_id: &str,
    include: &ImageQuPathExport,
) -> Result<Value> {
    let _worker = analysis::worker_lock(project)?;
    let guide = analysis::read(project)?;
    analysis::revision(&guide, expected)?;
    let output = cells::bundle(project, "qupath", "export-")?;
    let answer = export_field(
        record,
        project,
        &guide,
        field_id,
        include,
        Some(output.path()),
    )?;
    let _guard = record_lock(project)?;
    analysis::revision(&analysis::read(project)?, expected)?;
    let _ = output.keep();
    Ok(answer)
}

pub(crate) fn export_fields(
    record: &Path,
    project: &Path,
    expected: u64,
    fields: &[String],
    include: &ImageQuPathExport,
    into: Option<&Path>,
) -> Result<Value> {
    let _worker = analysis::worker_lock(project)?;
    let guide = analysis::read(project)?;
    analysis::revision(&guide, expected)?;
    field_selection(&guide, fields)?;
    let output = match into {
        Some(parent) => tempfile::Builder::new()
            .prefix("export-")
            .tempdir_in(parent)?,
        None => cells::bundle(project, "qupath", "export-")?,
    };
    let mut objects = BTreeMap::new();
    let mut tables = Vec::new();
    for (i, field) in fields.iter().enumerate() {
        let folder = output.path().join(format!("field-{}", i + 1));
        std::fs::create_dir(&folder)?;
        let reply = export_field(record, project, &guide, field, include, Some(&folder))?;
        if reply["cells_table"].is_string() {
            tables.push(folder.join("cells.csv"));
        }
        objects.insert(field, reply);
    }
    let csv = output.path().join("cells.csv");
    let (count, table) = if tables.is_empty() {
        (0, None)
    } else {
        let count: u64 = run(
            record,
            project,
            &json!({"task":"qupath_tables","tables":tables,"output":csv}),
        )?;
        (count, Some(shown_path(project, &csv)?))
    };
    let folder = shown_path(project, output.path())?;
    let _guard = record_lock(project)?;
    analysis::revision(&analysis::read(project)?, expected)?;
    let _ = output.keep();
    Ok(json!({"fields":objects,"cells_table":table,"cells":count,"into":folder}))
}

fn export_field(
    record: &Path,
    project: &Path,
    guide: &GuidedAnalysis,
    field_id: &str,
    include: &ImageQuPathExport,
    output: Option<&Path>,
) -> Result<Value> {
    let field = areas::field(analysis::imaging(guide), field_id)?;
    let mut regions: Vec<_> = areas::regions(guide)?
        .into_iter()
        .filter(|r| {
            r.field == field_id
                && if r.exclude {
                    include.exclusions
                } else {
                    include.regions
                }
        })
        .collect();
    if include.exclusions
        && let Some(exclusions) = guide.steps[5].facts["excluded_regions"][field_id].as_array()
    {
        for (i, region) in exclusions.iter().enumerate() {
            regions.push(ImageRegion {
                id: format!("cell-check-exclusion-{i}"),
                field: field_id.into(),
                name: format!("Excluded region {}", i + 1),
                exclude: true,
                polygons: vec![sandhill_proto::ImagePolygon {
                    rings: vec![serde_json::from_value(region["outline"].clone())?],
                }],
            });
        }
    }
    // QuPath expects UUIDs for object IDs. Imported UUIDs pass through;
    // the generated ID is stable even after the exported file is reopened.
    let identity = field
        .planes
        .first()
        .context("This field has no source plane.")?
        .sha256
        .as_str();
    for region in &mut regions {
        region.id = region_uuid(identity, field_id, &region.id);
    }
    let source = include
        .cells
        .then(|| cells::qupath_source(project, guide, field_id))
        .transpose()?
        .flatten();
    let mut vessels = BTreeMap::new();
    if include.vessels
        && areas::ready(guide)
        && let Some(saved) = guide.steps[areas::STEP].facts["fields"][field_id].as_str()
    {
        let folder = cells::checked_path(project, saved)?;
        for marker in areas::choices(guide)?.into_iter().filter(|m| m.vessels) {
            let path = folder.join(format!("vessels-{}.tif", marker.channel));
            if path.is_file() {
                vessels.insert(marker.channel, path);
            }
        }
    }
    let saved = &guide.steps[areas::STEP].facts["qupath"][field_id];
    let imports = (include.cells && source.is_none() && saved["field_sha256"] == identity)
        .then(|| saved["folder"].as_str())
        .flatten();
    let imports = imports
        .map(|p| cells::checked_path(project, p))
        .transpose()?;
    let prior_annotations = (saved["field_sha256"] == identity)
        .then(|| saved["folder"].as_str())
        .flatten()
        .map(|p| cells::checked_path(project, p))
        .transpose()?;
    let annotation_classes = guide.steps[areas::STEP].facts["qupath_annotations"][field_id]
        .as_object()
        .cloned()
        .unwrap_or_default();
    let table = guide.steps[areas::STEP].facts["vessels_table"]
        .as_str()
        .filter(|_| !vessels.is_empty())
        .map(|path| cells::checked_path(project, path))
        .transpose()?;
    let count: Value = run(
        record,
        project,
        &json!({"task":"qupath_export","regions":regions,
        "source":source,"imported":imports,"thresholds":thresholds(guide),"vessels":vessels,
        "vessels_table":table,"prior_annotations":prior_annotations,"annotation_classes":annotation_classes,
        "field":field_id,"cells_as_annotations":include.cells_as_annotations,"name":field.name,
        "identity":format!("{identity}:{field_id}"),"output":output}),
    )?;
    let Some(output) = output else {
        return Ok(count);
    };
    let folder = shown_path(project, output)?;
    let cells_table =
        (count["cells"].as_u64().unwrap_or_default() > 0).then(|| format!("{folder}/cells.csv"));
    let name = Path::new(&field.name)
        .file_name()
        .and_then(|name| name.to_str())
        .context("This field needs a filename.")?;
    let geojson = format!("{name}.geojson");
    std::fs::rename(output.join("objects.geojson"), output.join(&geojson))?;
    Ok(json!({"geojson":format!("{folder}/{geojson}"),
        "measurements":format!("{folder}/measurements.tsv"),"cells_table":cells_table,"cells":count["cells"],"vessels":count["vessels"],"regions":count["regions"],"exclusions":count["exclusions"]}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandhill_proto::ImagePolygon;

    #[test]
    fn a_closed_ring_is_the_same_region_as_an_open_one() {
        let region = |ring: Vec<[f64; 2]>| ImageRegion {
            id: "r5".into(),
            field: "f6-1".into(),
            name: "Tumour".into(),
            exclude: false,
            polygons: vec![ImagePolygon { rings: vec![ring] }],
        };
        let open = region(vec![[384., 0.], [768., 0.], [768., 768.], [384., 768.]]);
        let closed = region(vec![
            [384., 0.],
            [768., 0.],
            [768., 768.],
            [384., 768.],
            [384., 0.],
        ]);
        assert!(same_region(&open, &closed) && same_region(&closed, &open));
        let moved = region(vec![
            [380., 0.],
            [768., 0.],
            [768., 768.],
            [384., 768.],
            [380., 0.],
        ]);
        assert!(!same_region(&open, &moved));
        assert!(!same_region(
            &open,
            &ImageRegion {
                name: "Stroma".into(),
                ..open.clone()
            }
        ));
    }

    mod round_trip {
        use super::*;
        use proptest::prelude::*;

        /// A ring as QuPath's file writes it (`qupath.py`): closed, its first
        /// corner repeated last unless it already is.
        fn closed(ring: &[[f64; 2]]) -> Vec<[f64; 2]> {
            match (ring.first(), ring.last()) {
                (Some(first), Some(last)) if first != last => {
                    let mut ring = ring.to_vec();
                    ring.push(*first);
                    ring
                }
                _ => ring.to_vec(),
            }
        }

        fn written(region: &ImageRegion) -> ImageRegion {
            ImageRegion {
                polygons: region
                    .polygons
                    .iter()
                    .map(|p| ImagePolygon {
                        rings: p.rings.iter().map(|r| closed(r)).collect(),
                    })
                    .collect(),
                ..region.clone()
            }
        }

        /// Corners on a coarse grid, so rings that already end where they
        /// start come up often.
        fn ring() -> impl Strategy<Value = Vec<[f64; 2]>> {
            let corner =
                (0..6u32, 0..6u32).prop_map(|(x, y)| [f64::from(x) * 128.0, f64::from(y) * 128.0]);
            prop::collection::vec(corner, 3..12)
        }

        fn region() -> impl Strategy<Value = ImageRegion> {
            let polygon =
                prop::collection::vec(ring(), 1..3).prop_map(|rings| ImagePolygon { rings });
            (
                prop::sample::select(vec!["Tumour", "Stroma", "Necrosis"]),
                any::<bool>(),
                prop::collection::vec(polygon, 1..3),
            )
                .prop_map(|(name, exclude, polygons)| ImageRegion {
                    id: "r5".into(),
                    field: "f6-1".into(),
                    name: name.into(),
                    exclude,
                    polygons,
                })
        }

        proptest! {
            /// A region written for QuPath and read back is unchanged,
            /// whether or not its outline was closed (bfaf9bb4); one corner
            /// moved is a change.
            #[test]
            fn a_region_back_from_qupath_is_unchanged_unless_a_corner_moved(
                region in region(),
                polygon in any::<prop::sample::Index>(),
                ring in any::<prop::sample::Index>(),
                corner in any::<prop::sample::Index>(),
                shift in prop::sample::select(vec![[1.0, 0.0], [0.0, -1.0], [64.0, 64.0]]),
            ) {
                let back = written(&region);
                prop_assert!(same_region(&region, &back));
                prop_assert!(same_region(&back, &region));
                prop_assert!(same_region(&back, &written(&back)));

                let mut moved = region.clone();
                let p = polygon.index(moved.polygons.len());
                let r = ring.index(moved.polygons[p].rings.len());
                let points = &mut moved.polygons[p].rings[r];
                let c = corner.index(points.len());
                points[c] = [points[c][0] + shift[0], points[c][1] + shift[1]];
                prop_assert!(!same_region(&moved, &back));
                prop_assert!(!same_region(&written(&moved), &region));
            }
        }
    }
}
