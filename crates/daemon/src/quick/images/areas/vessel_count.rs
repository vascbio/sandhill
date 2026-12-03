//! Independent hand checks of the measured vessel labels in calibrated squares.

use super::*;

const SQUARES: usize = 5;
const SIDE_UM: f64 = 500.0;

#[derive(serde::Deserialize, serde::Serialize)]
struct Square {
    id: String,
    field: String,
    region: Option<String>,
    centre: [f64; 2],
    bounds: [f64; 4],
    pixels: [u32; 4],
}

fn frame(field: &ImageField, manual: Option<[f64; 2]>, centre: [f64; 2]) -> Result<[f64; 4]> {
    let half = |spacing: Option<f64>, axis: usize| {
        spacing
            .or_else(|| manual.map(|p| p[axis]))
            .filter(|p| p.is_finite() && *p > 0.0)
            .map(|p| SIDE_UM / (2.0 * p))
            .context("Enter the pixel size before placing a 0.5 mm square.")
    };
    let [x, y] = centre;
    let (dx, dy) = (half(field.pixel_x_um, 0)?, half(field.pixel_y_um, 1)?);
    let (left, top, right, bottom) = (x - dx, y - dy, x + dx, y + dy);
    ensure!(
        left.is_finite()
            && top.is_finite()
            && left >= 0.0
            && top >= 0.0
            && right <= f64::from(field.width)
            && bottom <= f64::from(field.height),
        "Place the full 0.5 mm square inside the field."
    );
    Ok([left, top, right, bottom])
}

pub(crate) fn save(
    project: &Path,
    expected: u64,
    channel: u32,
    placements: Vec<ImageVesselSquare>,
) -> Result<GuidedAnalysis> {
    let _guard = record_lock(project)?;
    let mut guide = read(project)?;
    revision(&guide, expected)?;
    ensure!(
        choices(&guide)?
            .iter()
            .any(|m| m.channel == channel && m.vessels),
        "Choose a vessel marker from Channels."
    );
    ensure!(
        placements.len() <= SQUARES,
        "Place up to five squares per marker."
    );
    let state = imaging(&guide);
    let named = regions(&guide)?;
    let mut ids = BTreeSet::new();
    let squares: Vec<_> = placements
        .into_iter()
        .map(|placement| {
            ensure!(
                !placement.id.trim().is_empty()
                    && placement.id.len() <= 128
                    && ids.insert(placement.id.clone()),
                "Give each counting square a unique ID."
            );
            let field = field(state, &placement.field)?;
            ensure!(
                field.exclusion.is_none() && field.role == ImageRole::Sample,
                "Place counting squares on sample fields in use."
            );
            if let Some(id) = &placement.region {
                ensure!(
                    named
                        .iter()
                        .any(|r| r.id == *id && r.field == placement.field && !r.exclude),
                    "Choose a named region in this field."
                );
            }
            let bounds = frame(field, state.settings.manual_pixel_um, placement.centre)?;
            // Include pixels whose centres lie in the half-open frame.
            let pixels = bounds.map(|v| (v - 0.5).ceil() as u32);
            ensure!(
                pixels[0] < pixels[2] && pixels[1] < pixels[3],
                "The square needs at least one pixel on each axis."
            );
            Ok(Square {
                id: placement.id,
                field: placement.field,
                region: placement.region,
                centre: placement.centre,
                bounds,
                pixels,
            })
        })
        .collect::<Result<_>>()?;
    let key = channel.to_string();
    let facts = &mut guide.steps[STEP].facts;
    let list = json!(squares);
    if facts["vessel_squares"][&key] != list {
        facts["vessel_squares"][&key] = list;
        if let Some(scores) = facts["vessel_hand_counts"].as_object_mut() {
            scores.remove(&key);
        }
        cells::invalidate(&mut guide, 9);
        advance(project, guide)?;
    }
    read(project)
}

fn saved_squares(facts: &Value, channel: u32) -> Result<Vec<Square>> {
    let data = &facts["vessel_squares"][channel.to_string()];
    if data.is_null() {
        return Ok(Vec::new());
    }
    Ok(serde_json::from_value(data.clone())?)
}

fn square_jobs(
    project: &Path,
    guide: &GuidedAnalysis,
    channel: u32,
    squares: Vec<Square>,
) -> Result<Vec<Value>> {
    let named = regions(guide)?;
    let facts = &guide.steps[STEP].facts;
    squares.into_iter().map(|square| {
        let source = cells::checked_path(
            project,
            facts["fields"][&square.field].as_str().context("Measure this square's field first.")?,
        )?.join(format!("vessels-{channel}.tif"));
        ensure!(source.symlink_metadata().is_ok_and(|m| m.is_file()),
            "Measure this square's vessel marker first.");
        let region = square.region.as_ref().and_then(|id|named.iter().find(|r|r.id==*id)).map(|r|&r.name);
        let field = field(imaging(guide), &square.field)?;
        Ok(json!({"square":square,"source":source,"region_name":region,"field_name":field.name}))
    }).collect()
}

pub(crate) fn read_counts(
    record: &Path,
    project: &Path,
    expected: u64,
    channel: u32,
) -> Result<Value> {
    let guide = read(project)?;
    revision(&guide, expected)?;
    let choice = choices(&guide)?
        .into_iter()
        .find(|m| m.channel == channel && m.vessels)
        .context("Choose a vessel marker from Channels.")?;
    let facts = &guide.steps[STEP].facts;
    let squares = saved_squares(facts, channel)?;
    if squares.is_empty() {
        return Ok(json!([]));
    }
    ensure!(
        ready(&guide),
        "Measure vessels before showing the square counts."
    );
    let table = choice
        .coverage
        .map(|_| {
            cells::checked_path(
                project,
                facts["vessels_table"]
                    .as_str()
                    .context("Measure coverage first.")?,
            )
        })
        .transpose()?;
    run(
        record,
        project,
        &json!({"task":"vessel_square_counts","squares":square_jobs(project,&guide,channel,squares)?,
        "vessels_table":table,"channel":channel}),
    )
}

pub(crate) fn confirm(
    record: &Path,
    project: &Path,
    expected: u64,
    channel: u32,
    counts: Vec<ImageVesselHandCount>,
) -> Result<GuidedAnalysis> {
    let _worker = worker_lock(project)?;
    let mut guide = read(project)?;
    revision(&guide, expected)?;
    ensure!(
        ready(&guide),
        "Measure vessels before confirming a hand count."
    );
    let key = channel.to_string();
    let facts = &guide.steps[STEP].facts;
    let squares = saved_squares(facts, channel)?;
    ensure!(
        squares.len() == SQUARES && counts.len() == SQUARES,
        "Submit a hand count for each of the five squares."
    );
    let mut by_id = BTreeMap::new();
    for count in counts {
        ensure!(
            by_id.insert(count.square, count.marks).is_none(),
            "Submit each square once."
        );
    }
    let mut input = square_jobs(project, &guide, channel, squares)?;
    for row in &mut input {
        let square = &row["square"];
        let id = square["id"].as_str().context("Missing saved square ID.")?;
        let marks = by_id
            .remove(id)
            .context("Submit a count for every saved square.")?;
        let [left, top, right, bottom]: [f64; 4] =
            serde_json::from_value(square["bounds"].clone())?;
        ensure!(
            marks.len() <= 100_000
                && marks
                    .iter()
                    .all(|[x, y]| (left..right).contains(x) && (top..bottom).contains(y)),
            "Keep the hand marks inside their square."
        );
        row["marks"] = json!(marks);
    }
    let rows: Value = run(
        record,
        project,
        &json!({"task":"vessel_hand_counts","squares":input}),
    )?;
    let marker = marker(imaging(&guide), channel)?.marker.clone();
    guide.steps[STEP].facts["vessel_hand_counts"][&key] =
        json!({"channel":channel,"marker":marker,"side_um":SIDE_UM,"squares":rows});
    cells::invalidate(&mut guide, 9);
    let _guard = record_lock(project)?;
    revision(&read(project)?, expected)?;
    advance(project, guide)?;
    read(project)
}

pub(crate) fn report(out: &mut String, facts: &Value) {
    use std::fmt::Write;
    for entry in facts["vessel_hand_counts"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(_, v)| v)
    {
        if let Some(rows) = entry["squares"].as_array() {
            let marker = text(entry, "marker");
            let _ = writeln!(out, "### Vessel hand counts · {marker}\n");
            out.push_str("The five 0.5 × 0.5 mm squares were counted by hand before showing Sandhill's vessels. Top and left contacts count. Bottom and right contacts are left out. The gate is within 15% of the hand count in each square.\n\n");
            for (index, row) in rows.iter().enumerate() {
                let field = text(row, "field_name");
                let region = text(row, "region_name");
                let difference = row["difference_fraction"].as_f64().map_or_else(
                    || "percentage unavailable (zero by hand)".into(),
                    |n| format!("{:+.1}%", n * 100.0),
                );
                let _ = writeln!(
                    out,
                    "- Square {} · {field} · {region}. Sandhill {}, by hand {}, difference {difference}. {} left out at the counting edges.",
                    index + 1,
                    row["sandhill"],
                    row["by_hand"],
                    row["edge_excluded"]
                );
            }
            out.push('\n');
        }
    }
}

fn text(row: &Value, key: &str) -> String {
    row[key]
        .as_str()
        .unwrap_or("Whole tissue")
        .replace(['\n', '\r'], " ")
        .replace(['<', '>'], "")
}
