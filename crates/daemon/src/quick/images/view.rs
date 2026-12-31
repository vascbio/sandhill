use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use sandhill_proto::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::analysis::{self, ScanEntry, imaging};
use super::files::{export, format, plain_tiff};

const DISPLAY_FOLDER: &str = "displays";

struct Target {
    fields: Vec<ImageField>,
    ranges: Vec<ImageRange>,
    projection: ImageProjection,
    group: Option<String>,
    planes: Vec<Value>,
    cache: PathBuf,
    cwd: PathBuf,
    identity: String,
}

enum Selection {
    Early(ImageOpen),
    Ready(Target),
}

pub(super) fn key(value: &impl serde::Serialize) -> Result<String> {
    Ok(hex(&Sha256::digest(serde_json::to_vec(value)?)))
}

pub(super) fn file_identity(path: &Path) -> Result<(u64, i64, i64, u64)> {
    let metadata = path.metadata()?;
    ensure!(metadata.is_file(), "The image isn't a regular file.");
    Ok((
        metadata.len(),
        metadata.mtime(),
        metadata.mtime_nsec(),
        metadata.ino(),
    ))
}

fn effective_size(field: &mut ImageField, state: &GuidedImaging) {
    [field.pixel_x_um, field.pixel_y_um] = state.settings.pixel_um(field);
}

fn analysis_target(project: &Path, field: &str) -> Result<Selection> {
    let analysis = analysis::read(project)?;
    let state = imaging(&analysis);
    let selected = state
        .fields
        .iter()
        .find(|value| value.id == field)
        .context("This field isn't in the analysis.")?;
    let mut selected = selected.clone();
    let mut shared = vec![None; selected.channels.len()];
    let mut order = Vec::new();
    let mut labels = vec![None; selected.channels.len()];
    let mut colours = vec![None; selected.channels.len()];
    if let Some(template) = analysis::template(&state.fields) {
        for i in 0..template.channels.len() {
            let marker = state.channel_map.get(i);
            let source = if let Some(marker) = marker {
                analysis::marker_channel(marker, template, &selected, i)
            } else {
                analysis::match_channel(template, &selected, i)
            };
            if let Some(c) = source
                && !order.contains(&c)
            {
                order.push(c);
                if !selected.display_only {
                    shared[c] = state.ranges.get(i).copied();
                }
                labels[c] = marker;
                colours[c] = Some(state.channel_colour(i));
            }
        }
    }
    for c in 0..selected.channels.len() {
        if !order.contains(&c) {
            order.push(c);
        }
    }
    let ranges = order
        .iter()
        .map(|&c| {
            shared[c]
                .or_else(|| selected.ranges.get(c).copied())
                .unwrap_or_default()
        })
        .collect();
    selected.channels = order
        .iter()
        .map(|&c| {
            let mut channel = selected.channels[c].clone();
            if let Some(marker) = labels[c]
                && !marker.marker.is_empty()
            {
                channel.name = Some(marker.marker.clone());
            }
            channel.colour = colours[c].take().or(channel.colour);
            channel
        })
        .collect();
    selected.planes = order.iter().map(|&c| selected.planes[c].clone()).collect();
    selected.ranges = order
        .iter()
        .map(|&c| selected.ranges.get(c).copied().unwrap_or_default())
        .collect();
    let cache = display_folder(project)?;
    super::temp_files(&cache)?;
    let planes = selected
        .planes
        .iter()
        .map(|plane| analysis::source_channel(project, &analysis, plane))
        .collect::<Result<Vec<_>>>()?;
    effective_size(&mut selected, state);
    let identity = key(&(
        selected.id.as_str(),
        &selected.planes,
        state.settings.projection,
        selected.sharpest,
        selected.sum_first,
        selected.sum_count,
        planes
            .iter()
            .map(|p| file_identity(Path::new(p["path"].as_str().unwrap_or_default())))
            .collect::<Result<Vec<_>>>()?,
    ))?;
    Ok(Selection::Ready(Target {
        ranges,
        projection: state.settings.projection,
        group: super::quality::group(state, &selected).map(str::to_string),
        fields: vec![selected],
        planes,
        cache,
        cwd: project.into(),
        identity,
    }))
}

fn standalone(record: &Path, state: &Path, path: &Path, series: u32) -> Result<Selection> {
    let path = path
        .canonicalize()
        .context("The image file can't be opened.")?;
    let format = format(&path);
    match format {
        None | Some("jpeg" | "png") => return Ok(Selection::Early(ImageOpen::PlainPicture)),
        Some("tiff") if plain_tiff(&path) == Some(true) => {
            return Ok(Selection::Early(ImageOpen::PlainPicture));
        }
        _ => {}
    }
    if super::interpreter()?.is_none() {
        return Ok(Selection::Early(ImageOpen::NeedsImaging));
    }
    let fingerprint = file_identity(&path)?;
    let identity = key(&(&path, fingerprint))?;
    let cache = state.join("imaging-files");
    super::temp_files(&cache)?;
    prune_standalone(&cache, &identity);
    let cache = cache.join(&identity);
    super::temp_files(&cache)?;
    // "fields.json" may hold a print resolution as the pixel size.
    let descriptor = cache.join("fields-2.json");
    let stem = cache.join("source");
    let entries = if let Ok(bytes) = fs::read(&descriptor)
        && let Ok(entries) = serde_json::from_slice::<Vec<ScanEntry>>(&bytes)
        && entries.iter().any(|entry| entry.error.is_none())
    {
        entries
    } else {
        match analysis::inspect(record, &path, Some(&stem), false) {
            Ok(entries) => {
                crate::files::write_atomic(&descriptor, &serde_json::to_vec(&entries)?)?;
                entries
            }
            Err(error) => {
                return Ok(Selection::Early(ImageOpen::Unsupported {
                    reason: error.to_string(),
                    export: export(&path),
                }));
            }
        }
    };
    let input = GuidedInput {
        role: GuidedInputRole::MicroscopeImage,
        bytes: Some(fingerprint.0),
        file: path.to_string_lossy().into(),
        source: path.to_string_lossy().into(),
        sha256: String::new(),
        downloaded: None,
        sample: None,
    };
    let candidate = ImageCandidate {
        relative: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into(),
        source: input.source.clone(),
        bytes: fingerprint.0,
        format: format.unwrap_or_default().into(),
    };
    let fields = entries
        .iter()
        .enumerate()
        .filter_map(|(i, entry)| {
            if entry.error.is_some() || entry.plain {
                return None;
            }
            let mut field = entry
                .field(&input, &candidate, format!("f1-{}", i + 1), None, &[])
                .ok()?;
            if field.thumbnail {
                return None;
            }
            field.sample.clear();
            field.sharpest = analysis::sharpest(&entry.highlights, analysis::guess_nuclei(&field));
            Some(field)
        })
        .collect::<Vec<_>>();
    let chosen = fields.iter().find(|field| field.planes[0].series == series);
    let Some(chosen) = chosen else {
        if entries.iter().any(|entry| entry.plain) && fields.is_empty() {
            return Ok(Selection::Early(ImageOpen::PlainPicture));
        }
        return Ok(Selection::Early(ImageOpen::Unsupported {
            reason: entries
                .get(series as usize)
                .and_then(|entry| entry.error.clone())
                .unwrap_or_else(|| "There is no readable image in this series.".into()),
            export: export(&path),
        }));
    };
    let planes = chosen
        .planes
        .iter()
        .map(|plane| {
            let display = cache.join(format!("source-{}-{}", plane.series, plane.channel));
            json!({"path":path,"series":plane.series,"channel":plane.channel,"display_stem":display,"bioformats":plane.reader_version.starts_with("Bio-Formats ")})
        })
        .collect();
    Ok(Selection::Ready(Target {
        ranges: chosen.ranges.clone(),
        projection: ImageProjection::Projection,
        group: None,
        cwd: path
            .parent()
            .context("The image folder couldn't be found.")?
            .into(),
        cache,
        identity: format!("{identity}-{series}"),
        fields,
        planes,
    }))
}

fn prune_standalone(cache: &Path, current: &str) {
    let Ok(entries) = fs::read_dir(cache) else {
        return;
    };
    let mut entries: Vec<_> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let name = name.to_str()?;
            if name == current || name.len() != 64 || !name.bytes().all(|c| c.is_ascii_hexdigit()) {
                return None;
            }
            let metadata = entry.metadata().ok()?;
            metadata
                .is_dir()
                .then(|| (metadata.modified().ok(), entry.path()))
        })
        .collect();
    entries.sort_unstable();
    let excess = entries.len().saturating_sub(11);
    for (_, folder) in entries.into_iter().take(excess) {
        let _ = fs::remove_dir_all(folder);
    }
}

fn target(record: &Path, state: &Path, source: &ImageSource) -> Result<Selection> {
    match source {
        ImageSource::Analysis { project, field } => {
            analysis_target(&crate::files::resolve(project)?.canonicalize()?, field)
        }
        ImageSource::File { path, series } => {
            standalone(record, state, &crate::files::resolve(path)?, *series)
        }
    }
}

pub(crate) fn open(record: &Path, state: &Path, source: &ImageSource) -> Result<ImageOpen> {
    match target(record, state, source)? {
        Selection::Early(value) => Ok(value),
        Selection::Ready(target) => Ok(ImageOpen::Ready {
            fields: target.fields,
            ranges: target.ranges,
            projection: target.projection,
            group: target.group,
            tile_size: IMAGE_TILE_SIZE,
        }),
    }
}

fn ready(
    record: &Path,
    state: &Path,
    source: &ImageSource,
    layer: ImageLayer,
) -> Result<(Target, ImageField)> {
    let Selection::Ready(target) = target(record, state, source)? else {
        anyhow::bail!("Open a readable microscope image first.");
    };
    let field = match source {
        ImageSource::Analysis { .. } => target.fields.first(),
        ImageSource::File { series, .. } => target
            .fields
            .iter()
            .find(|field| field.planes[0].series == *series),
    }
    .context("Choose a readable series.")?;
    if let ImageLayer::Slice { z } = layer {
        ensure!(z < field.slices, "That slice isn't in the stack.");
    }
    let field = field.clone();
    Ok((target, field))
}

fn settings(target: &Target, field: &ImageField) -> Value {
    json!({ "projection":target.projection, "sharpest":field.sharpest, "slices":field.slices,
        "sum_first":field.sum_first,"sum_count":field.sum_count })
}

#[derive(Debug, Clone, Copy, serde::Serialize)]
pub(crate) struct TileRequest {
    pub(crate) layer: ImageLayer,
    pub(crate) channel: u32,
    pub(crate) level: u32,
    pub(crate) x: u32,
    pub(crate) y: u32,
}

pub(super) fn tile_geometry(
    field: &ImageField,
    level: u32,
    tile_x: u32,
    tile_y: u32,
) -> Result<(u32, u32, u32, u32, u32)> {
    let start = |tile: u32, scale: u32, full_size: u32| {
        tile.checked_mul(IMAGE_TILE_SIZE)?
            .checked_mul(scale)
            .filter(|pixel| *pixel < full_size)
    };
    let scale = 1_u32
        .checked_shl(level)
        .filter(|scale| {
            *scale
                <= field
                    .width
                    .max(field.height)
                    .checked_next_power_of_two()
                    .unwrap_or(u32::MAX)
        })
        .context("Choose a tile level for this image.")?;
    let x = start(tile_x, scale, field.width).context("The tile is past the image's width.")?;
    let y = start(tile_y, scale, field.height).context("The tile is past the image's height.")?;
    let width = (field.width - x).div_ceil(scale).min(IMAGE_TILE_SIZE);
    let height = (field.height - y).div_ceil(scale).min(IMAGE_TILE_SIZE);
    Ok((x, y, width, height, scale))
}

pub(crate) fn tile(
    record: &Path,
    state: &Path,
    source: &ImageSource,
    request: TileRequest,
) -> Result<(PathBuf, u32, u32)> {
    let (target, field) = ready(record, state, source, request.layer)?;
    let (x, y, width, height, scale) = tile_geometry(&field, request.level, request.x, request.y)?;
    let plane = target
        .planes
        .get(request.channel as usize)
        .context("That channel isn't in the image.")?;
    super::temp_files(&target.cache)?;
    let file = target.cache.join(format!(
        "{}.bin",
        key(&(target.identity.as_str(), request))?
    ));
    let expected_bytes = u64::from(width) * u64::from(height) * 8;
    if !file
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() == expected_bytes)
    {
        let temp = tempfile::NamedTempFile::new_in(&target.cache)?;
        super::run::<Value>(
            record,
            &target.cwd,
            &json!({
                "task":"tile", "field":settings(&target,&field),"plane":plane, "layer":request.layer,
                "x":x,"y":y,"scale":scale,"width":width,"height":height,"output":temp.path(),
            }),
        )?;
        ensure!(
            temp.as_file().metadata()?.len() == expected_bytes,
            "The reader wrote an incomplete tile."
        );
        temp.persist(&file)?;
    }
    Ok((file, width, height))
}

pub(crate) fn display_request(
    record: &Path,
    state: &Path,
    source: &ImageSource,
    channel: u32,
    prepare: bool,
    approved: bool,
) -> Result<Value> {
    let (target, _) = ready(record, state, source, ImageLayer::Finding)?;
    let plane = target
        .planes
        .get(channel as usize)
        .context("Choose an image channel.")?;
    ensure!(
        plane["display_stem"].is_string(),
        "The display cache is unavailable."
    );
    super::run(
        record,
        &target.cwd,
        &json!({"task":"display_request","plane":plane,
        "prepare":prepare,"approved":approved}),
    )
}

pub(crate) fn pixel(
    record: &Path,
    state: &Path,
    source: &ImageSource,
    layer: ImageLayer,
    x: u32,
    y: u32,
) -> Result<Vec<f64>> {
    let (target, field) = ready(record, state, source, layer)?;
    ensure!(
        x < field.width && y < field.height,
        "The pointer is outside the image."
    );
    super::run(
        record,
        &target.cwd,
        &json!({
            "task":"pixel", "field":settings(&target,&field),"planes":target.planes,"layer":layer,"x":x,"y":y,
        }),
    )
}

pub(super) fn display_folder(project: &Path) -> Result<PathBuf> {
    Ok(analysis::results(project)?.join(DISPLAY_FOLDER))
}

pub(super) fn display_stem(project: &Path, plane: &ImagePlane) -> Option<PathBuf> {
    if plane.sha256.len() != 64 || !plane.sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let folder = project.join("results/images").join(DISPLAY_FOLDER);
    // Never serve image originals or files reached through replaced cache directories.
    if !folder
        .ancestors()
        .take(3)
        .all(|dir| dir.symlink_metadata().is_ok_and(|meta| meta.is_dir()))
    {
        return None;
    }
    Some(folder.join(format!(
        "{}-{}-{}",
        plane.sha256, plane.series, plane.channel
    )))
}

pub(crate) fn storage(project: &Path) -> Result<u64> {
    analysis::read(project)?;
    let folder = display_folder(project)?;
    match folder.symlink_metadata() {
        Ok(info) => ensure!(
            info.is_dir(),
            "The display folder points outside the analysis."
        ),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error.into()),
    }
    Ok(fs::read_dir(folder)?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let info = entry.path().symlink_metadata().ok()?;
            info.is_file().then_some(info.len())
        })
        .sum())
}

pub(crate) fn delete_storage(project: &Path) -> Result<u64> {
    let _worker = analysis::worker_lock(project)?;
    let bytes = storage(project)?;
    let folder = display_folder(project)?;
    if folder.is_dir() {
        fs::remove_dir_all(folder)?;
    }
    Ok(bytes)
}
