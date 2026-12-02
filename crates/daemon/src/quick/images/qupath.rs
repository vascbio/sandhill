//! Exchange files with QuPath on the device holding the analysis.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use sandhill_proto::{GuidedAnalysis, ImageRegion};
use serde_json::{Value, json};
use tempfile::TempDir;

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

pub(crate) struct Import<'a> {
    pub(crate) field: &'a str,
    pub(crate) geojson: &'a Path,
    pub(crate) measurements: Option<&'a Path>,
    pub(crate) exclude: bool,
}

pub(crate) fn import(
    record: &Path,
    project: &Path,
    expected: u64,
    request: Import<'_>,
) -> Result<Value> {
    let _worker = analysis::worker_lock(project)?;
    let mut guide = analysis::read(project)?;
    analysis::revision(&guide, expected)?;
    let field = areas::field(analysis::imaging(&guide), request.field)?;
    let geojson = input(request.geojson, 256 * 1024 * 1024)?;
    let table = request
        .measurements
        .map(|p| input(p, 256 * 1024 * 1024))
        .transpose()?;
    let provenance = json!({
        "geometry_sha256":file_sha256(&geojson)?, "measurements_sha256":table.as_deref().map(file_sha256).transpose()?
    });
    let output = cells::bundle(project, "qupath", "import-")?;
    let response: Value = run(
        record,
        project,
        &json!({
            "task":"qupath_import","field":request.field,"name":field.name,"width":field.width,
            "height":field.height,"geojson":geojson,"measurements":table,"exclude":request.exclude,"output":output.path()
        }),
    )?;
    let new: Vec<ImageRegion> = serde_json::from_value(response["regions"].clone())?;
    let mut regions = areas::regions(&guide)?;
    regions.retain(|r| r.field != request.field || !new.iter().any(|n| n.id == r.id));
    regions.extend(new);
    areas::validate_regions(analysis::imaging(&guide), &regions)?;
    let folder = cells::relative(project, output.path())?;
    let result = json!({"folder":folder,"geojson":format!("{folder}/objects.geojson"),
        "measurements":format!("{folder}/measurements.tsv"),"cells":response["cells"],
        "joined":response["joined"],"source":provenance,"field_sha256":field.planes[0].sha256});
    let step = &mut guide.steps[areas::STEP];
    step.facts["regions"] = json!(regions);
    step.facts["qupath"][request.field] = result.clone();
    let owned = inputs(project, &guide)?;
    let known = cells::bundle(project, "qupath", "numeric-")?;
    let columns: Vec<Value> = run(
        record,
        project,
        &json!({
            "task":"qupath_measures","sources":owned,"output":known.path()
        }),
    )?;
    guide.steps[areas::STEP].facts["qupath_measures"] = json!(columns);
    cells::invalidate(&mut guide, areas::STEP);
    let _guard = record_lock(project)?;
    analysis::revision(&analysis::read(project)?, expected)?;
    let saved = analysis::advance(project, guide)?;
    let _ = output.keep();
    Ok(json!({"revision":saved.revision,"import":result}))
}

pub(crate) fn export(
    record: &Path,
    project: &Path,
    expected: u64,
    field_id: &str,
) -> Result<Value> {
    let _worker = analysis::worker_lock(project)?;
    let guide = analysis::read(project)?;
    analysis::revision(&guide, expected)?;
    let field = areas::field(analysis::imaging(&guide), field_id)?;
    let mut regions: Vec<_> = areas::regions(&guide)?
        .into_iter()
        .filter(|r| r.field == field_id)
        .collect();
    if let Some(exclusions) = guide.steps[5].facts["excluded_regions"][field_id].as_array() {
        for (i, region) in exclusions.iter().enumerate() {
            regions.push(ImageRegion {
                id: uuid::Uuid::new_v4().to_string(),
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
        if uuid::Uuid::parse_str(&region.id).is_err() {
            use sha2::{Digest, Sha256};
            let digest = Sha256::digest(format!("{identity}:{field_id}:{}", region.id));
            region.id = uuid::Builder::from_custom_bytes(digest[..16].try_into()?)
                .into_uuid()
                .to_string();
        }
    }
    let source = cells::qupath_source(project, &guide, field_id)?;
    let saved = &guide.steps[areas::STEP].facts["qupath"][field_id];
    let imports = (saved["field_sha256"] == identity)
        .then(|| saved["folder"].as_str())
        .flatten();
    let imports = imports
        .map(|p| cells::checked_path(project, p))
        .transpose()?;
    ensure!(
        source.is_some() || imports.is_some() || !regions.is_empty(),
        "This field has no cells or regions to export."
    );
    let output = cells::bundle(project, "qupath", "export-")?;
    let count: u64 = run(
        record,
        project,
        &json!({"task":"qupath_export","regions":regions,
        "source":source,"imported":imports,"name":field.name,"identity":format!("{identity}:{field_id}"),"output":output.path()}),
    )?;
    let folder = cells::relative(project, output.path())?;
    let _guard = record_lock(project)?;
    analysis::revision(&analysis::read(project)?, expected)?;
    let _ = output.keep();
    Ok(json!({"geojson":format!("{folder}/objects.geojson"),
        "measurements":format!("{folder}/measurements.tsv"),"cells":count,"regions":regions.len()}))
}

fn inputs(project: &Path, guide: &GuidedAnalysis) -> Result<Vec<Value>> {
    let state = analysis::imaging(guide);
    state
        .fields
        .iter()
        .filter(|f| {
            f.exclusion.is_none()
                && f.role == sandhill_proto::ImageRole::Sample
                && state
                    .samples
                    .rows
                    .iter()
                    .any(|r| r.keep && r.sample == f.sample)
        })
        .filter_map(|f| {
            let data = &guide.steps[areas::STEP].facts["qupath"][&f.id];
            let plane = f.planes.first()?;
            let table = data["measurements"].as_str()?;
            (data["field_sha256"] == plane.sha256).then(|| {
                Ok(json!({
                    "field":f.id,"sample":f.sample,"table":cells::checked_path(project, table)?
                }))
            })
        })
        .collect()
}

pub(super) fn numeric(
    record: &Path,
    project: &Path,
    guide: &GuidedAnalysis,
    work: &TempDir,
) -> Result<()> {
    let sources = inputs(project, guide)?;
    run::<Value>(
        record,
        project,
        &json!({"task":"qupath_measures","sources":sources,"output":work.path()}),
    )?;
    Ok(())
}

pub(super) fn options(analysis: &GuidedAnalysis) -> impl Iterator<Item = &Value> {
    analysis.steps[areas::STEP].facts["qupath_measures"]
        .as_array()
        .into_iter()
        .flatten()
}

pub(super) fn ready(analysis: &GuidedAnalysis) -> bool {
    options(analysis).next().is_some()
}
