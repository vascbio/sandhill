//! Tissue-only passes and unsaved positive-area previews.

use super::*;

pub(crate) fn prepare_tissue(
    record: &Path,
    project: &Path,
    expected: u64,
    settings: &ImageAreaSettings,
    fields: &[String],
) -> Result<()> {
    let _worker = worker_lock_for(project, super::super::AREA_HANDOFF)?;
    let mut analysis = read(project)?;
    let markers = validate(&analysis, expected, settings, &[], false)?;
    let selected: BTreeSet<_> = fields.iter().collect();
    ensure!(selected.len() == fields.len(), "Choose each field once.");
    let jobs = field_jobs(project, &analysis, settings, &markers, false, fields)?;
    ensure!(
        fields.is_empty() || fields.len() == jobs.len(),
        "Choose kept sample fields for tissue preview."
    );
    let output = cells::bundle(project, "areas", "tissue-")?;
    let mut tissue = BTreeMap::new();
    for field in jobs {
        let id = field["id"].as_str().context("Missing image field ID.")?;
        println!("Preparing tissue for {id}.");
        let folder = output.path().join(id);
        super::super::temp_files(&folder)?;
        let mut row: Value = run(
            record,
            project,
            &json!({"task":"tissue_preview","field":field,
            "settings":settings,"output":folder}),
        )?;
        row["folder"] = json!(cells::relative(project, &folder)?);
        tissue.insert(id.to_owned(), row);
    }
    let _guard = record_lock(project)?;
    revision(&read(project)?, expected)?;
    analysis.steps[STEP].facts["tissue_preview"] =
        json!({"revision":expected+1,"settings":settings,"fields":tissue});
    advance(project, analysis)?;
    let _ = output.keep();
    Ok(())
}

pub(crate) fn tissue_tile(
    record: &Path,
    project: &Path,
    expected: u64,
    field_id: &str,
    tile: &OverlayRequest,
) -> Result<(PathBuf, u32, u32)> {
    let analysis = read(project)?;
    revision(&analysis, expected)?;
    let preview = &analysis.steps[STEP].facts["tissue_preview"];
    ensure!(
        preview["revision"] == expected,
        "Prepare tissue for this revision first."
    );
    let field = field(imaging(&analysis), field_id)?;
    let folder = cells::checked_path(
        project,
        preview["fields"][field_id]["folder"]
            .as_str()
            .context("Prepare tissue for this field first.")?,
    )?;
    render_overlay(record, project, field, &folder, "tissue", tile)
}

pub(crate) fn draft_tile(
    record: &Path,
    project: &Path,
    expected: u64,
    field_id: &str,
    tile: &DraftRequest,
) -> Result<(Vec<u8>, u32, u32)> {
    let analysis = read(project)?;
    let markers = validate(
        &analysis,
        expected,
        &tile.settings,
        std::slice::from_ref(&tile.threshold),
        false,
    )?;
    let jobs = field_jobs(
        project,
        &analysis,
        &tile.settings,
        &markers,
        true,
        &[field_id.into()],
    )?;
    let data = jobs
        .iter()
        .find(|f| f["id"] == field_id)
        .context("Choose a kept field or a threshold control.")?;
    let field = field(imaging(&analysis), field_id)?;
    let (x, y, width, height, scale) = view::tile_geometry(field, tile.level, tile.x, tile.y)?;
    let temp = tempfile::NamedTempFile::new()?;
    run::<Value>(
        record,
        project,
        &json!({"task":"draft_area_tile","field":data,
        "channel":tile.threshold.channel,"value":tile.threshold.value,
        "settings":tile.settings,"x":x,"y":y,"width":width,"height":height,"scale":scale,
        "output":temp.path()}),
    )?;
    let bytes = fs::read(temp.path())?;
    ensure!(
        bytes.len() as u64 == 4 * u64::from(width) * u64::from(height),
        "The draft outline is incomplete."
    );
    Ok((bytes, width, height))
}

pub(crate) struct DraftRequest {
    pub(crate) settings: ImageAreaSettings,
    pub(crate) threshold: CellThreshold,
    pub(crate) level: u32,
    pub(crate) x: u32,
    pub(crate) y: u32,
}
