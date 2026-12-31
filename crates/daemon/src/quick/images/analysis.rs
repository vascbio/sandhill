use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs::{self, File, OpenOptions};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use sandhill_proto::bench_samples::{BenchSample, before, remembered};
use sandhill_proto::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::super::guided;
use super::super::number::{self, There};
use super::super::step_run::{MOVED, REPLACED};
use super::super::{bench_samples, step_result};
use super::files::{export, find, original, parts, sample_guess};
use super::reread;

pub(crate) fn create(
    kind: GuidedKind,
    parent: &str,
    name: &str,
    root: &Path,
    sheet: Option<&str>,
) -> Result<PathBuf> {
    let mut sources = find(root)?;
    if kind == GuidedKind::Brightfield {
        sources.retain(|f| matches!(f.format.as_str(), "tiff" | "png" | "jpeg"));
    }
    ensure!(
        !sources.is_empty(),
        "No microscope images were found in this folder."
    );
    // The sample sheet, read in Your samples, is linked beside the images.
    let sheet = sheet
        .map(|sheet| -> Result<PathBuf> {
            let path = super::super::folder::table_path(sheet)?.canonicalize()?;
            ensure!(path.is_file(), "The sample sheet isn't a file.");
            Ok(path)
        })
        .transpose()?;
    let state = GuidedImaging {
        sources: sources.clone(),
        ..Default::default()
    };
    guided::create_imaging(kind, parent, name, state, |data| {
        let mut inputs = Vec::new();
        for image in &sources {
            let relative = Path::new(&image.relative);
            let link = data.join(relative);
            if let Some(parent) = link.parent() {
                fs::create_dir_all(parent)?;
            }
            symlink(&image.source, link)?;
            inputs.push(GuidedInput {
                role: GuidedInputRole::MicroscopeImage,
                file: format!("data/{}", image.relative),
                source: image.source.clone(),
                bytes: Some(image.bytes),
                sha256: String::new(),
                sample: None,
                downloaded: None,
            });
        }
        if let Some(sheet) = &sheet {
            let file_name = sheet
                .file_name()
                .context("The sample sheet has no file name.")?
                .to_string_lossy()
                .into_owned();
            let link = data.join(&file_name);
            ensure!(
                link.symlink_metadata().is_err(),
                "The sample sheet has the same name as an image. Rename one of them first."
            );
            symlink(sheet, &link)?;
            inputs.push(GuidedInput {
                role: GuidedInputRole::SampleSheet,
                file: format!("data/{file_name}"),
                source: sheet.to_string_lossy().into_owned(),
                bytes: None,
                sha256: guided::file_sha256(&link)?,
                sample: None,
                downloaded: None,
            });
        }
        Ok((inputs, QuickCard::default()))
    })
}

/// The number of the analysis that this program's job is for: each job is a
/// program of its own.
static JOB_FOR: OnceLock<String> = OnceLock::new();

/// From here on this program reads and writes that analysis alone.
pub(crate) fn belongs_to(number: Option<String>) {
    if let Some(number) = number {
        let _ = JOB_FOR.set(number);
    }
}

fn still_there(project: &Path) -> Result<()> {
    let number = JOB_FOR.get().map(String::as_str);
    match number::there(project, number) {
        There::Same => Ok(()),
        There::Gone if number.is_none() => Ok(()),
        There::Gone => bail!("Nothing was saved: {MOVED}."),
        There::Another => bail!("Nothing was saved: {REPLACED}."),
    }
}

/// Every job reads the record as it starts, and with the record's lock
/// again before it writes it.
pub(super) fn read(project: &Path) -> Result<GuidedAnalysis> {
    still_there(project)?;
    let mut analysis = guided::read(project)?;
    ensure!(
        analysis.kind.imaging() && analysis.imaging.is_some(),
        "This isn't an immunofluorescence analysis."
    );
    // An analysis from before answers were kept with their images: they
    // are taken as they stand, before a sample is named or read again.
    let state = imaging_mut(&mut analysis);
    if state.saved_samples.is_empty() && state.samples.unit.is_some() {
        state.saved_samples = state.bench_samples();
    }
    Ok(analysis)
}

/// The most images named one by one in the methods.
const NAMED: usize = 6;

/// What the methods say was left out: samples and images, with the reasons
/// given for them; nothing when all were compared.
pub(crate) fn left_out_methods(analysis: &GuidedAnalysis) -> Option<String> {
    let state = analysis.imaging.as_deref()?;
    let reasons = |sample: &str| {
        let fields = state.fields.iter();
        let of = fields.filter(|f| f.role == ImageRole::Sample && f.sample == sample);
        of.map(|f| f.exclusion.as_deref().map(reread::left_out_words))
            .collect()
    };
    let mut said = bench_samples::left_out_methods(&state.samples, "image", reasons);
    let fields = state.fields.iter();
    let left: Vec<(&str, String)> = fields
        .filter_map(|f| {
            let reason = reread::left_out_words(f.exclusion.as_deref()?);
            Some((f.name.as_str(), bench_samples::as_words(&reason)))
        })
        .collect();
    let mut by_reason: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (name, reason) in &left {
        by_reason.entry(reason).or_default().push(name);
    }
    let each = by_reason.iter().map(|(reason, names)| {
        if left.len() <= NAMED {
            format!("{} ({reason})", names.join(", "))
        } else {
            format!("{} ({reason})", names.len())
        }
    });
    let each = each.collect::<Vec<_>>().join("; ");
    match left.len() {
        0 => {}
        1 => said.push(format!("One image was left out: {each}.")),
        n if n <= NAMED => said.push(format!("{n} images were left out: {each}.")),
        n => said.push(format!(
            "{n} images were left out: {each}. Each is named with its reason in {IMAGE_FIELDS}."
        )),
    }
    (!said.is_empty()).then(|| said.join(" "))
}

/// The samples left out when an older Sandhill last saved Your samples that
/// have lost their name since, and their tick with it: their images can't be
/// told any more, so the page says their names while the step waits to be
/// saved again. They stand in the table it wrote.
pub(crate) fn left_out_before(project: &Path, analysis: &mut GuidedAnalysis) {
    let Some(state) = analysis.imaging.as_deref_mut() else {
        return;
    };
    let waits =
        |s: &GuidedStep| s.id == GuidedStepId::Samples && s.status == GuidedStatus::OutOfDate;
    if !analysis.steps.iter().any(waits) {
        return;
    }
    let table = fs::read_to_string(project.join(IMAGE_SAMPLES)).unwrap_or_default();
    let left_out = table.lines().skip(1).filter_map(|line| {
        let mut cells = line.split('\t');
        let name = cells.next()?;
        let name = name
            .strip_prefix('"')
            .and_then(|n| n.strip_suffix('"'))
            .unwrap_or(name);
        (cells.nth(2)? == "false").then(|| name.replace("\"\"", "\""))
    });
    bench_samples::say_lost(left_out.collect(), &mut state.samples, &state.saved_samples);
}

/// An older Sandhill took the first group with a sample left in as the
/// control, so leaving out the first sample could exchange it without a word.
/// Its comparison with another group than the control now is out of date and
/// says so (Juanjose, 2026-12-26).
pub(crate) fn control_before(analysis: &mut GuidedAnalysis) {
    let compare = |s: &GuidedStep| s.id == GuidedStepId::CompareGroups;
    let (Some(at), Some(state)) = (
        analysis.steps.iter().position(compare),
        analysis.imaging.as_deref(),
    ) else {
        return;
    };
    let step = &analysis.steps[at];
    if !step_result::stands(step) || !step.facts["control"].is_null() {
        return;
    }
    let groups = state.samples.group_factor.iter().flat_map(|factor| {
        let rows = state.samples.rows.iter();
        rows.filter_map(|row| row.factors.get(factor).map(String::as_str))
    });
    let was = compared_with(&step.facts, &groups.collect());
    let now = state.groups().first().copied();
    if let (Some(was), Some(now)) = (was, now)
        && was != now
    {
        let why = format!(
            "The control group is {now} now, the first in Your samples. This was compared with {was}."
        );
        step_result::outdate_reread(analysis, at, &why);
    }
}

/// An older Sandhill took a TIFF's print resolution for its pixel size:
/// what was worked out with it is out of date and says so, until a size is
/// typed or the files are read again (Juanjose, 2026-12-26, Q1848).
pub(crate) fn pixel_before(analysis: &mut GuidedAnalysis) {
    let Some(state) = analysis.imaging.as_deref() else {
        return;
    };
    let mut used = state.fields.iter().filter(|f| f.exclusion.is_none());
    let Some(um) = used.find(|f| f.pixel_doubtful()).and_then(|f| f.pixel_x_um) else {
        return;
    };
    let um = (um * 100.0).round() / 100.0;
    let why = format!(
        "This was worked out with {um} µm per pixel, which looks like a print resolution (dpi) in the TIFF files. The microscope's pixel size goes in Your images."
    );
    step_result::outdate_reread(analysis, 0, &why);
}

/// How the pixel size came to be, for the methods, when it isn't simply the
/// microscope's own.
pub(super) fn pixel_methods(state: &GuidedImaging) -> String {
    let used: Vec<_> = state
        .fields
        .iter()
        .filter(|f| f.exclusion.is_none())
        .collect();
    let settings = &state.settings;
    let own = |f: &&&ImageField| f.pixel_x_um.is_some() && f.pixel_y_um.is_some();
    let (own, none) = (used.iter().filter(own).count(), used.len());
    let of = |n: usize| {
        if n == 1 {
            "one image".into()
        } else {
            format!("{n} images")
        }
    };
    let mut said = String::new();
    if let Some([x, _]) = settings.manual_pixel_um {
        if settings.pixel_for_all || own == 0 {
            said = format!(" The pixel size, {x} µm, was typed in.");
        } else if own < none {
            said = format!(
                " The pixel size of {}, {x} µm, was typed in, as their files had none.",
                of(none - own)
            );
        }
    }
    let tags = |f: &&&ImageField| f.pixel_from == Some(PixelFrom::Resolution);
    let tags = used.iter().filter(tags).count();
    if tags > 0 && !settings.pixel_for_all {
        said += &format!(
            " The pixel size of {} was read from the TIFF's resolution.",
            of(tags)
        );
    }
    said
}

/// The group that each of the others was compared with, from the names of the
/// comparisons, "Tumour - Normal" ("Tumour minus Normal" before 2026-12-09);
/// none when pairs were compared.
fn compared_with<'a>(facts: &Value, groups: &BTreeSet<&'a str>) -> Option<&'a str> {
    let asked: ImageComparison = serde_json::from_value(facts["comparison"].clone()).ok()?;
    if asked.compare != CompareWith::Control || !asked.pairs.is_empty() || asked.reference.is_some()
    {
        return None;
    }
    let mut control: Option<BTreeSet<&str>> = None;
    for test in facts["tests"].as_array()? {
        let name = test["comparison"].as_str().unwrap_or_default();
        let with = groups.iter().copied().filter(|with| {
            let group = name.strip_suffix(with).and_then(|n| {
                let minus = n.strip_suffix(" minus ");
                minus.or_else(|| n.strip_suffix(" - "))
            });
            group.is_some_and(|group| group != *with && groups.contains(group))
        });
        let with: BTreeSet<&str> = with.collect();
        // The other rows are a test of all groups, or of regions.
        if !with.is_empty() {
            control = Some(match control {
                Some(before) => &before & &with,
                None => with,
            });
        }
    }
    let mut control = control?.into_iter();
    control.next().filter(|_| control.next().is_none())
}

pub(super) fn imaging(analysis: &GuidedAnalysis) -> &GuidedImaging {
    analysis.imaging.as_ref().expect("read imaging analysis")
}

pub(super) fn imaging_mut(analysis: &mut GuidedAnalysis) -> &mut GuidedImaging {
    analysis.imaging.as_mut().expect("read imaging analysis")
}

pub(super) fn worker_lock(project: &Path) -> Result<File> {
    worker_lock_for(project, Duration::ZERO)
}

pub(super) fn worker_lock_for(project: &Path, wait: Duration) -> Result<File> {
    still_there(project)?;
    let folder = project.join(".sandhill");
    ensure!(
        folder.symlink_metadata()?.is_dir(),
        "The analysis record folder has moved."
    );
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(folder.join("images-work.lock"))?;
    let deadline = Instant::now() + wait;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(std::fs::TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(error) => return Err(error).context("An image job is already running here."),
        }
    }
}

pub(super) fn revision(analysis: &GuidedAnalysis, expected: u64) -> Result<()> {
    ensure!(
        imaging(analysis).revision == expected,
        "The image analysis changed. Read it again before saving."
    );
    Ok(())
}

pub(super) fn advance(project: &Path, mut analysis: GuidedAnalysis) -> Result<GuidedImaging> {
    let state = imaging_mut(&mut analysis);
    state.revision += 1;
    guided::save_record(project, &analysis)?;
    Ok(*analysis.imaging.expect("read imaging analysis"))
}

pub(super) fn downstream(analysis: &mut GuidedAnalysis, index: usize) {
    for step in &mut analysis.steps[index + 1..] {
        if step.status != GuidedStatus::NotRun {
            step.status = GuidedStatus::OutOfDate;
        }
    }
    imaging_mut(analysis).quality = None;
    let quality = &mut analysis.steps[3].facts;
    if let Some(facts) = quality.as_object_mut() {
        facts.retain(|key, _| matches!(key.as_str(), "regions" | "qupath_region_fixes"));
    }
    analysis.steps[3].methods = None;
    super::cells::forget_trial(analysis);
}

pub(super) fn results(project: &Path) -> Result<PathBuf> {
    let base = project.join("results");
    super::temp_files(&base)?;
    let images = base.join("images");
    super::temp_files(&images)?;
    Ok(images)
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Highlight {
    focus: Vec<Option<f64>>,
    range: ImageRange,
    values: Vec<f64>,
    histogram: Option<Vec<(f64, f64)>>,
    slice_values: Vec<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pyramid: Option<serde_json::Value>,
}

#[derive(Deserialize, Serialize)]
pub(super) struct ScanEntry {
    series: u32,
    #[serde(default)]
    pub(super) plain: bool,
    #[serde(default)]
    version: String,
    #[serde(default)]
    pub(super) error: Option<String>,
    #[serde(default)]
    pub(super) format: Option<String>,
    #[serde(default)]
    pub(super) highlights: Vec<Highlight>,
    #[serde(flatten)]
    pub(super) metadata: serde_json::Value,
}

impl ScanEntry {
    pub(super) fn field(
        &self,
        input: &GuidedInput,
        candidate: &ImageCandidate,
        id: String,
        modified: Option<[i64; 2]>,
        endings: &[String],
    ) -> Result<ImageField> {
        let (stem, name_channel, is_display, thumbnail) = parts(&candidate.relative, endings);
        let (sample, role) = sample_guess(&stem);
        let mut metadata = self.metadata.clone();
        let title = metadata["name"].as_str().filter(|name| !name.is_empty());
        metadata["name"] = match title {
            Some(title) if !candidate.relative.contains(title) => {
                json!(format!("{stem} · {title}"))
            }
            _ => json!(stem),
        };
        let channels = metadata["channels"]
            .as_array_mut()
            .context("No channels were found.")?;
        if channels.len() == 1
            && let Some((label, _)) = name_channel
            && channels[0]["name"].is_null()
        {
            channels[0]["name"] = json!(label);
        }
        let planes: Vec<_> = channels
            .iter()
            .enumerate()
            .map(|(channel, _)| ImagePlane {
                file: input.file.clone(),
                series: self.series,
                channel: channel as u32,
                reader_version: self.version.clone(),
                sha256: input.sha256.clone(),
                modified,
            })
            .collect();
        metadata["id"] = json!(id);
        metadata["sample"] = json!(sample);
        metadata["role"] = json!(role);
        metadata["format"] = json!(self.format.as_ref().unwrap_or(&candidate.format));
        metadata["bytes"] = json!(input.bytes.unwrap_or(candidate.bytes));
        metadata["display_only"] =
            json!(is_display || metadata["display_only"].as_bool().unwrap_or(false));
        metadata["thumbnail"] =
            json!(thumbnail || metadata["thumbnail"].as_bool().unwrap_or(false));
        metadata["planes"] = json!(planes);
        metadata["warnings"] = json!([]);
        metadata["sharpest"] = json!(0);
        metadata["sum_first"] = json!(0);
        metadata["sum_count"] = metadata["slices"].clone();
        metadata["ranges"] = json!(self.highlights.iter().map(|h| h.range).collect::<Vec<_>>());
        let mut field: ImageField = serde_json::from_value(metadata)?;
        if field.time_points > 1 {
            field
                .warnings
                .push("This file has time points. Sandhill uses the first.".into());
        }
        if field.display_only {
            field.warnings.push("This looks like a picture saved for display. It can be used for counts and areas only.".into());
        }
        if field
            .thickness_um()
            .is_some_and(|thickness| thickness > 10.0)
        {
            field.warnings.push(
                "Thicker than 10 µm. Projecting can merge cells lying at different depths.".into(),
            );
        }
        Ok(field)
    }
}

pub(super) fn inspect(
    record: &Path,
    path: &Path,
    prepared: Option<&Path>,
    dab: bool,
) -> Result<Vec<ScanEntry>> {
    super::run(
        record,
        path.parent().context("The image folder is missing.")?,
        &json!({"task":"inspect","dab":dab,"path":path,"display_stem":prepared}),
    )
}

const HIGHLIGHTS: &str = ".sandhill/image-range-samples.json.gz";

type Highlights = BTreeMap<String, Vec<Highlight>>;

fn put_aside(
    aside: &mut Vec<ImageAside>,
    input: &GuidedInput,
    field: Option<String>,
    reason: String,
    how: bool,
) {
    aside.push(ImageAside {
        file: input.file.clone(),
        field,
        reason,
        export: how.then(|| export(Path::new(&input.source))),
    });
}

/// Why a file couldn't be read, with what lay behind it: "Couldn't start the
/// microscope image reader: Argument list too long (os error 7)".
fn why_unread(error: &anyhow::Error) -> String {
    let mut said = error.to_string();
    for cause in error.chain().skip(1) {
        said = format!("{}: {cause}", said.trim_end_matches('.'));
    }
    said
}

/// What a read that found no image ends with: it names the first file that
/// couldn't be read and its reason, so that the job's log tells it too.
fn nothing_read(aside: &[ImageAside]) -> String {
    let first = aside.iter().find(|a| a.export.is_some()).or(aside.first());
    let first = first.map_or_else(String::new, |a| {
        format!(" {}: {}.", a.file, a.reason.trim_end_matches('.'))
    });
    format!(
        "No image fields could be read.{first} See Your images for every file's reason and export instructions."
    )
}

pub(super) fn read_inputs(record: &Path, project: &Path) -> Result<()> {
    let _worker = worker_lock(project)?;
    let mut analysis = read(project)?;
    let expected = imaging(&analysis).revision;
    let sources = imaging(&analysis).sources.clone();
    let endings = imaging(&analysis).settings.channel_endings.clone();
    let mut fields = Vec::new();
    let mut highlights = Highlights::new();
    let mut aside = Vec::new();
    let mut stems = BTreeMap::new();
    let count = sources.len();
    let display = super::view::display_folder(project)?;
    super::temp_files(&display)?;
    for (index, (candidate, input)) in sources.iter().zip(&mut analysis.inputs).enumerate() {
        println!(
            "File {} of {count} · reading {}",
            index + 1,
            candidate.relative
        );
        let (stem, named_channel, _, thumbnail) = parts(&candidate.relative, &endings);
        let mut modified = None;
        let inspection = (|| -> Result<Vec<ScanEntry>> {
            let path = original(project, input)?;
            let metadata = path.metadata()?;
            input.bytes = Some(metadata.len());
            modified = Some([metadata.mtime(), metadata.mtime_nsec()]);
            input.sha256 = guided::file_sha256(&path)?;
            if thumbnail {
                put_aside(
                    &mut aside,
                    input,
                    None,
                    "Thumbnail or preview.".into(),
                    false,
                );
                return Ok(Vec::new());
            }
            let stem = display.join(&input.sha256);
            let entries = inspect(
                record,
                &path,
                Some(&stem),
                analysis.kind == GuidedKind::Brightfield,
            )?;
            let current = path.metadata()?;
            ensure!(
                modified == Some([current.mtime(), current.mtime_nsec()])
                    && current.len() == metadata.len(),
                "This file changed while it was being read. Try reading the images again."
            );
            ensure!(!entries.is_empty(), "No image series could be read.");
            Ok(entries)
        })();
        match inspection {
            Ok(entries) => {
                for entry in entries {
                    let id = format!("f{}-{}", index + 1, entry.series + 1);
                    if let Some(error) = &entry.error {
                        put_aside(&mut aside, input, Some(id), error.clone(), true);
                        continue;
                    }
                    match entry.field(input, candidate, id.clone(), modified, &endings) {
                        Ok(field) if !field.thumbnail => {
                            stems.insert(
                                id.clone(),
                                (stem.to_ascii_lowercase(), named_channel.clone()),
                            );
                            highlights.insert(id, entry.highlights);
                            fields.push(field);
                        }
                        Ok(_) => put_aside(
                            &mut aside,
                            input,
                            Some(id),
                            "Thumbnail or preview.".into(),
                            false,
                        ),
                        Err(error) => {
                            put_aside(&mut aside, input, Some(id), why_unread(&error), true)
                        }
                    }
                }
            }
            Err(error) => put_aside(&mut aside, input, None, why_unread(&error), true),
        }
    }
    let input_for = |file: &str| {
        analysis
            .inputs
            .iter()
            .find(|input| input.file == file)
            .expect("known input")
    };
    let originals: HashSet<_> = fields
        .iter()
        .filter(|field| !field.display_only)
        .map(|field| &stems[&field.id].0)
        .collect();
    fields.retain(|field| {
        if field.display_only && originals.contains(&stems[&field.id].0) {
            let source = input_for(&field.planes[0].file);
            put_aside(
                &mut aside,
                source,
                Some(field.id.clone()),
                "The microscope original for this field was found.".into(),
                false,
            );
            return false;
        }
        true
    });
    let mut groups: BTreeMap<String, Vec<ImageField>> = BTreeMap::new();
    let mut single = Vec::new();
    for field in fields {
        let (stem, channel) = &stems[&field.id];
        if channel.is_some() && field.channels.len() == 1 {
            let series = field.planes[0].series;
            groups
                .entry(format!("{stem}/{series}/{}", field.display_only))
                .or_default()
                .push(field);
        } else {
            single.push(field);
        }
    }
    for (_, mut group) in groups {
        group.sort_by_key(|field| stems[&field.id].1.as_ref().map(|(_, index)| *index));
        let mut joined = group.remove(0);
        let mut indices = HashSet::from([stems[&joined.id].1.as_ref().map(|(_, index)| *index)]);
        for mut field in group {
            if (joined.width, joined.height, joined.slices)
                != (field.width, field.height, field.slices)
                || [joined.pixel_x_um, joined.pixel_y_um, joined.z_step_um]
                    != [field.pixel_x_um, field.pixel_y_um, field.z_step_um]
                || !indices.insert(stems[&field.id].1.as_ref().map(|(_, index)| *index))
            {
                put_aside(&mut aside, input_for(&field.planes[0].file), Some(field.id), "The separate channel files have different sizes, settings or duplicate channel names.".into(), false);
            } else {
                joined.bytes += field.bytes;
                joined.channels.append(&mut field.channels);
                joined.planes.append(&mut field.planes);
                if let Some(mut extra) = highlights.remove(&field.id) {
                    highlights
                        .entry(joined.id.clone())
                        .or_default()
                        .append(&mut extra);
                }
            }
        }
        single.push(joined);
    }
    single.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    // Different named/order-compatible channel layouts can be resolved in
    // Channels. A different number of original channels cannot be mapped.
    let mut counts = BTreeMap::<usize, usize>::new();
    for field in single
        .iter()
        .filter(|field| !field.display_only && field.role == ImageRole::Sample)
    {
        *counts.entry(field.channels.len()).or_default() += 1;
    }
    if let Some((usual, _)) = counts
        .into_iter()
        .max_by_key(|(count, frequency)| (*frequency, *count))
    {
        single.retain(|field| {
            if field.role == ImageRole::Sample
                && !field.display_only
                && field.channels.len() != usual
            {
                put_aside(
                    &mut aside,
                    input_for(&field.planes[0].file),
                    Some(field.id.clone()),
                    "This field has a different number of channels from the other files.".into(),
                    false,
                );
                return false;
            }
            true
        });
    }
    let state = imaging_mut(&mut analysis);
    let first = state.fields.is_empty() && state.away.is_empty();
    let doubted = state.fields.iter().any(ImageField::pixel_doubtful);
    let why = reread::taken_in(state, single);
    state.aside = aside;
    let another = first || why.is_some();
    // `read` had put the steps out of date.
    let why = why.or_else(|| {
        doubted.then(|| {
            "The pixel size was read again and is right: confirm Your images again.".into()
        })
    });
    if another {
        state.channel_map.clear();
        state.quality = None;
    }
    recompute(state, &highlights);
    let _guard = guided::record_lock(project)?;
    revision(&read(project)?, expected)?;
    // The same images leave every step as it was.
    if another {
        downstream(&mut analysis, 0);
        let was = analysis.steps[0].status;
        analysis.steps[0] = GuidedStep::new(GuidedStepId::Images);
        analysis.steps[0].status = was;
    }
    if let Some(why) = &why {
        step_result::outdate_reread(&mut analysis, 0, why);
    } else if first {
        analysis.steps[0].status = GuidedStatus::NotRun;
    }
    analysis.steps[0].sentence = Some(format!(
        "{} fields read, {} files or series set aside.",
        imaging(&analysis).fields.len(),
        imaging(&analysis).aside.len()
    ));
    analysis.steps[0].facts["display_pyramids"] = json!(
        highlights
            .iter()
            .filter_map(|(id, values)| {
                let ranges: Vec<_> = values
                    .iter()
                    .enumerate()
                    .filter_map(|(i, channel)| {
                        let mut info = channel.pyramid.clone()?;
                        info["channel"] = json!(i);
                        Some(info)
                    })
                    .collect();
                (!ranges.is_empty()).then_some((id, ranges))
            })
            .collect::<BTreeMap<_, _>>()
    );
    let state = imaging(&analysis);
    let unread = state.fields.is_empty().then(|| nothing_read(&state.aside));
    let mut compressed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    serde_json::to_writer(&mut compressed, &highlights)?;
    crate::files::write_atomic(&project.join(HIGHLIGHTS), &compressed.finish()?)?;
    write_fields(project, &mut analysis)?;
    advance(project, analysis)?;
    unread.map_or(Ok(()), |why| bail!(why))
}

pub(super) fn overlaps(field: &ImageField, other: &ImageField) -> bool {
    let close = |a: Option<f64>, b: Option<f64>, spacing: Option<f64>, size: u32, other: u32| {
        a.zip(b).zip(spacing).is_some_and(|((a, b), spacing)| {
            (a - b).abs() < spacing * f64::from(size.min(other)) * 0.99
        })
    };
    // Stage positions from different acquisitions may reuse the same coordinates.
    field.planes[0].file == other.planes[0].file
        && close(
            field.stage_x_um,
            other.stage_x_um,
            field.pixel_x_um,
            field.width,
            other.width,
        )
        && close(
            field.stage_y_um,
            other.stage_y_um,
            field.pixel_y_um,
            field.height,
            other.height,
        )
}

pub(super) fn samples_data(project: &Path) -> Result<Highlights> {
    let compressed = File::open(project.join(HIGHLIGHTS))?;
    let stream = flate2::read::GzDecoder::new(compressed);
    Ok(serde_json::from_reader(std::io::BufReader::new(stream))?)
}

pub(super) fn sharpest(highlights: &[Highlight], nuclei: usize) -> u32 {
    highlights
        .get(nuclei)
        .and_then(|stats| {
            stats
                .focus
                .iter()
                .enumerate()
                .filter_map(|(z, score)| Some((z, (*score)?)))
                .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
                .map(|(z, _)| z as u32)
        })
        .unwrap_or(0)
}

pub(super) fn guess_nuclei(field: &ImageField) -> usize {
    field
        .channels
        .iter()
        .position(|channel| {
            channel.name.as_deref().is_some_and(|name| {
                let name = name.to_ascii_lowercase();
                name.contains("dapi") || name.contains("hoechst") || name.contains("nuclei")
            })
        })
        .unwrap_or(0)
}

pub(super) fn marker_channel(
    marker: &ImageMarker,
    template: &ImageField,
    field: &ImageField,
    index: usize,
) -> Option<usize> {
    if let Some(c) = marker.source_channels.get(&field.id) {
        let c = *c as usize;
        return (c < field.channels.len()).then_some(c);
    }
    match_channel(template, field, index)
}

pub(super) fn match_channel(
    template: &ImageField,
    field: &ImageField,
    index: usize,
) -> Option<usize> {
    let target = template.channels.get(index)?;
    if field.id == template.id {
        return Some(index);
    }
    let mut matches = field.channels.iter().enumerate().filter(|(_, source)| {
        target
            .name
            .as_ref()
            .zip(source.name.as_ref())
            .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
            || target
                .emission_nm
                .zip(source.emission_nm)
                .is_some_and(|(a, b)| (a - b).abs() < 2.0)
    });
    if let Some((c, _)) = matches.next() {
        return matches.next().is_none().then_some(c);
    }
    let source = field.channels.get(index)?;
    (target.name.is_none()
        && source.name.is_none()
        && target.emission_nm.is_none()
        && source.emission_nm.is_none())
    .then_some(index)
}

pub(super) use sandhill_proto::channel_template as template;

fn recompute(state: &mut GuidedImaging, highlights: &Highlights) {
    let thinnest = state
        .fields
        .iter()
        .filter(|field| field.exclusion.is_none() && !field.display_only && field.slices > 1)
        .map(|field| field.slices)
        .min()
        .unwrap_or(1);
    let template = template(&state.fields).cloned();
    let nuclei = state
        .channel_map
        .iter()
        .position(|marker| marker.use_as == ImageChannelUse::Nuclei);
    for field in &mut state.fields {
        if let Some(data) = highlights.get(&field.id) {
            let index = nuclei
                .and_then(|i| marker_channel(&state.channel_map[i], template.as_ref()?, field, i))
                .unwrap_or_else(|| guess_nuclei(field));
            field.sharpest = sharpest(data, index);
            field.ranges = data
                .iter()
                .map(|h| {
                    if state.settings.projection == ImageProjection::Sharpest {
                        sample_range(
                            h.slice_values
                                .get(field.sharpest as usize)
                                .map(Vec::as_slice)
                                .unwrap_or_default(),
                        )
                    } else {
                        h.range
                    }
                })
                .collect();
        }
        field.sum_count = if state.settings.projection == ImageProjection::Sharpest {
            1
        } else {
            thinnest.min(field.slices)
        };
        field.sum_first = field
            .sharpest
            .saturating_sub((field.sum_count - 1) / 2)
            .min(field.slices - field.sum_count);
    }
    state.ranges = template
        .map(|template| {
            (0..template.channels.len())
                .map(|i| {
                    let values = state
                        .fields
                        .iter()
                        .filter(|field| {
                            field.exclusion.is_none()
                                && (template.display_only || !field.display_only)
                        })
                        .flat_map(|field| {
                            let stats = if let Some(marker) = state.channel_map.get(i) {
                                marker_channel(marker, &template, field, i)
                            } else {
                                match_channel(&template, field, i)
                            }
                            .and_then(|c| highlights.get(&field.id)?.get(c));
                            let Some(stats) = stats else {
                                return Vec::new();
                            };
                            let values = if state.settings.projection == ImageProjection::Sharpest {
                                stats
                                    .slice_values
                                    .get(field.sharpest as usize)
                                    .map(Vec::as_slice)
                                    .unwrap_or_default()
                            } else if let Some(histogram) = &stats.histogram {
                                return histogram.clone();
                            } else {
                                &stats.values
                            };
                            let weight = f64::from(field.width) * f64::from(field.height)
                                / (values.len().max(1) as f64);
                            values.iter().map(|v| (*v, weight)).collect()
                        })
                        .collect();
                    weighted_range(values)
                })
                .collect()
        })
        .unwrap_or_default();
    update_samples(state);
}

fn sample_range(values: &[f64]) -> ImageRange {
    weighted_range(values.iter().map(|v| (*v, 1.0)).collect())
}

fn weighted_range(mut values: Vec<(f64, f64)>) -> ImageRange {
    values.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let total = values.iter().map(|(_, weight)| weight).sum::<f64>();
    let at = |quantile: f64| {
        let mut remaining = total * quantile;
        values
            .iter()
            .find(|(_, weight)| {
                remaining -= weight;
                remaining <= 0.0
            })
            .map(|(v, _)| *v)
            .unwrap_or_default()
    };
    let low = at(0.001);
    let high = at(0.999);
    ImageRange {
        low,
        high: if high > low { high } else { low + 1.0 },
    }
}

fn field_count(rows: &[ImageField], name: &str) -> (u32, u32) {
    let fields = rows
        .iter()
        .filter(|field| field.sample == name && field.role == ImageRole::Sample);
    (
        fields.clone().count() as u32,
        fields.filter(|field| field.exclusion.is_none()).count() as u32,
    )
}

/// Your samples' rows for the names in Your images as they are: what was
/// said of the samples in these images, in the places they had. The first
/// group is the control, so a new name moves no row; samples that are new
/// stand after the others.
pub(super) fn update_samples(state: &mut GuidedImaging) {
    let fields = state.fields.iter();
    let names = fields.filter(|field| field.role == ImageRole::Sample);
    let names: BTreeSet<&String> = names.map(|field| &field.sample).collect();
    let said = &state.saved_samples;
    let place = |sample: &BenchSample| {
        let was = before(said, sample).first().copied();
        let is = |old: &BenchSample| was.map_or(old.sample == sample.sample, |w| w == old);
        said.iter().position(is).unwrap_or(said.len())
    };
    let mut now: Vec<BenchSample> = names
        .into_iter()
        .map(|sample| BenchSample {
            images: state.images_of(sample),
            sample: sample.clone(),
            ..BenchSample::default()
        })
        .collect();
    now.sort_by_cached_key(place);
    // Once Your samples was saved, a name gives no factor it doesn't have.
    let factors: BTreeSet<&String> = said.iter().flat_map(|s| s.factors.keys()).collect();
    let guess = |name: &str, _: &BenchSample| {
        let parts = name.rsplit_once('_');
        let parts = parts.filter(|(id, group)| !id.is_empty() && !group.is_empty());
        let parts = parts.into_iter().flat_map(|(id, group)| {
            [("group", group), ("sample_id", id)].map(|(f, v)| (f.to_owned(), v.to_owned()))
        });
        parts
            .filter(|(factor, _)| said.is_empty() || factors.contains(factor))
            .collect()
    };
    let group = state.samples.group_factor.as_deref().unwrap_or("group");
    let (mut rows, mut checks) =
        bench_samples::rows(said, &now, guess, group, bench_samples::IMAGES);
    for row in &mut rows {
        (row.fields, row.usable_fields) = field_count(&state.fields, &row.sample);
    }
    state.samples.rows = rows;
    let kept = state.samples.rows.iter().filter(|row| row.keep);
    checks.extend(
        kept.clone()
            .filter(|row| row.usable_fields == 0)
            .map(|row| format!("{} has no usable fields.", row.sample)),
    );
    if let Some(factor) = &state.samples.group_factor {
        let mut groups = BTreeMap::new();
        let mut batches = BTreeMap::<_, HashSet<_>>::new();
        for row in kept.filter(|row| row.usable_fields > 0) {
            if let Some(value) = row.factors.get(factor).filter(|value| !value.is_empty()) {
                *groups.entry(value).or_insert(0) += 1;
                if let Some(batch) = state
                    .samples
                    .batch_factor
                    .as_ref()
                    .and_then(|name| row.factors.get(name))
                {
                    batches.entry(batch).or_default().insert(value);
                }
            } else {
                checks.push(format!("{} has no value for {factor}.", row.sample));
            }
        }
        if groups.len() < 2 {
            checks.push("There are fewer than two groups to compare.".into());
        }
        for (group, count) in groups.iter().filter(|(_, count)| **count < 2) {
            checks.push(format!("{group} has only {count} usable sample."));
        }
        if groups.len() > 1
            && !batches.is_empty()
            && batches.values().all(|values| values.len() == 1)
        {
            checks.push("The batches follow the groups. Their effects can't be separated.".into());
        }
    }
    state.samples.checks = checks;
}

/// Every image's pixel size as the later steps use it.
fn pixels(state: &GuidedImaging) -> Vec<[Option<f64>; 2]> {
    let size = |field| state.settings.pixel_um(field);
    state.fields.iter().map(size).collect()
}

pub(crate) fn save_images(
    project: &Path,
    expected: u64,
    assignments: Vec<ImageAssignment>,
    projection: ImageProjection,
    field_choice: FieldChoice,
    (manual_pixel_um, pixel_for_all): (Option<[f64; 2]>, bool),
    without_brightness: Option<bool>,
) -> Result<GuidedImaging> {
    let _guard = guided::record_lock(project)?;
    let mut analysis = read(project)?;
    revision(&analysis, expected)?;
    // What the later steps depend on, before this save: a change of how
    // the fields were chosen alone feeds only the methods.
    let confirmed = analysis.steps[0].status == GuidedStatus::Done;
    let before = {
        let state = imaging(&analysis);
        (
            state
                .fields
                .iter()
                .map(|f| (f.id.clone(), f.sample.clone(), f.role))
                .collect::<Vec<_>>(),
            state.settings.projection,
            pixels(state),
            state.settings.without_brightness,
        )
    };
    let state = imaging_mut(&mut analysis);
    ensure!(!state.fields.is_empty(), "No image fields could be read.");
    if state.fields.iter().any(ImageField::dab) {
        let mut seen = HashSet::new();
        ensure!(
            state
                .fields
                .iter()
                .filter(|f| f.exclusion.is_none())
                .filter_map(|f| f.planes.first())
                .all(|p| seen.insert(&p.sha256)),
            "The same photo occurs more than once. Keep only one copy before scoring."
        );
    }
    let mut assigned = HashSet::new();
    for assignment in assignments {
        ensure!(
            assigned.insert(assignment.field.clone()),
            "A field can be assigned only once."
        );
        let field = state
            .fields
            .iter_mut()
            .find(|field| field.id == assignment.field)
            .context("Unknown image field.")?;
        let name = assignment.sample.trim();
        ensure!(
            !name.is_empty() && !name.contains(char::is_control),
            "Give every field a sample or control name."
        );
        field.sample = name.into();
        field.role = assignment.role;
    }
    if let Some(size) = manual_pixel_um {
        ensure!(
            size.iter().all(|n| n.is_finite() && *n > 0.0),
            "Pixel size must be a positive value in µm."
        );
    }
    state.settings.manual_pixel_um = manual_pixel_um;
    state.settings.pixel_for_all = pixel_for_all && manual_pixel_um.is_some();
    let sized = |f: &ImageField| state.settings.pixel_um(f).iter().all(Option::is_some);
    ensure!(
        state
            .fields
            .iter()
            .all(|f| f.dab() || f.exclusion.is_some() || sized(f)),
        "Enter the pixel size in µm for images that don't record it."
    );
    // The typed size stands in its place from here on.
    for field in state.fields.iter_mut().filter(|f| f.pixel_doubtful()) {
        (field.pixel_x_um, field.pixel_y_um) = (None, None);
    }
    state.settings.projection = projection;
    state.settings.field_choice = field_choice;
    if let Some(without) = without_brightness {
        state.settings.without_brightness = without;
    }
    // Pictures saved for display alone allow counts and areas, never
    // brightness (question 481): the person says so before going on.
    let in_use: Vec<_> = state
        .fields
        .iter()
        .filter(|f| f.exclusion.is_none() && f.role == ImageRole::Sample)
        .collect();
    let only_display = in_use.iter().all(|f| f.display_only);
    ensure!(
        in_use.is_empty() || !only_display || state.settings.without_brightness,
        "These are pictures saved for display only. Choose the microscope files, or go on without brightness."
    );
    let after = (
        state
            .fields
            .iter()
            .map(|f| (f.id.clone(), f.sample.clone(), f.role))
            .collect::<Vec<_>>(),
        state.settings.projection,
        pixels(state),
        state.settings.without_brightness,
    );
    // Said of other files, before these were read.
    state.settings.without_brightness &= only_display;
    let without = state.settings.without_brightness;
    recompute(state, &samples_data(project)?);
    if !(confirmed && before == after) {
        downstream(&mut analysis, 0);
    }
    analysis.steps[0].status = GuidedStatus::Done;
    analysis.steps[0].methods = Some(format!(
        "Field selection: {}.",
        match field_choice {
            FieldChoice::NotRecorded => "not recorded",
            FieldChoice::RandomOrFixed => "random or a fixed pattern",
            FieldChoice::ByNuclei => "by eye using nuclei",
            FieldChoice::ByStaining => "by eye using staining",
        }
    ));
    if without && let Some(methods) = analysis.steps[0].methods.as_mut() {
        methods.push_str(
            " Only pictures saved for display were available: counts and areas only, no brightness.",
        );
    }
    let pixel = pixel_methods(imaging(&analysis));
    if let Some(methods) = analysis.steps[0].methods.as_mut() {
        methods.push_str(&pixel);
    }
    write_fields(project, &mut analysis)?;
    advance(project, analysis)
}

pub(crate) fn save_channels(
    project: &Path,
    expected: u64,
    markers: Vec<ImageMarker>,
) -> Result<GuidedImaging> {
    let _guard = guided::record_lock(project)?;
    let mut analysis = read(project)?;
    revision(&analysis, expected)?;
    ensure!(
        analysis.steps[0].status == GuidedStatus::Done,
        "Confirm Your images first."
    );
    let state = imaging_mut(&mut analysis);
    let template = template(&state.fields).context("No fields are available.")?;
    ensure!(
        markers.len() == template.channels.len(),
        "Give each channel a use."
    );
    ensure!(
        markers
            .iter()
            .filter(|marker| marker.use_as == ImageChannelUse::Nuclei)
            .count()
            <= 1,
        "Choose at most one nuclei channel."
    );
    let mut names = HashSet::new();
    for marker in &markers {
        ensure!(
            marker.use_as == ImageChannelUse::NotUsed
                || (!marker.marker.trim().is_empty()
                    && names.insert(marker.marker.trim().to_lowercase())),
            "Enter a different name for each channel in use."
        );
        ensure!(
            marker
                .source_channels
                .keys()
                .all(|id| state.fields.iter().any(|field| &field.id == id)),
            "Unknown field in a channel assignment."
        );
    }
    for field in state
        .fields
        .iter()
        .filter(|f| f.exclusion.is_none() && !f.display_only)
    {
        let mut mapped = HashSet::new();
        for (i, marker) in markers.iter().enumerate() {
            if let Some(source) = marker_channel(marker, template, field, i) {
                ensure!(
                    mapped.insert(source),
                    "A channel in {} was mapped twice.",
                    field.name
                );
            } else if field.role == ImageRole::Sample && marker.use_as != ImageChannelUse::NotUsed {
                anyhow::bail!("Say which channel in {} is {}.", field.name, marker.marker);
            }
        }
    }
    state.channel_map = markers;
    recompute(state, &samples_data(project)?);
    downstream(&mut analysis, 1);
    let suggestions = super::cells::suggested_compartments(&imaging(&analysis).channel_map);
    analysis.steps[1].facts = json!({"suggested_compartments":suggestions,
        "suggested_area_markers":super::cells::suggested_areas(&imaging(&analysis).channel_map)});
    analysis.steps[1].status = GuidedStatus::Done;
    write_fields(project, &mut analysis)?;
    advance(project, analysis)
}

pub(crate) fn save_samples(
    project: &Path,
    expected: u64,
    mut samples: ImageSamples,
) -> Result<GuidedImaging> {
    let _guard = guided::record_lock(project)?;
    let mut analysis = read(project)?;
    revision(&analysis, expected)?;
    ensure!(
        analysis.steps[1].status == GuidedStatus::Done,
        "Confirm Channels first."
    );
    let state = imaging_mut(&mut analysis);
    let wanted: HashSet<_> = state.samples.rows.iter().map(|row| &row.sample).collect();
    let supplied: HashSet<_> = samples.rows.iter().map(|row| &row.sample).collect();
    ensure!(
        wanted == supplied && supplied.len() == samples.rows.len(),
        "Use one row for each assigned sample."
    );
    if state.fields.iter().any(ImageField::dab) {
        ensure!(
            samples.unit == Some(ImageSampleUnit::Person),
            "Assign each photo to its patient. Nuclei are not independent samples."
        );
        if let Some(key) = &samples.batch_factor {
            let batches: HashSet<_> = samples
                .rows
                .iter()
                .filter(|r| r.keep)
                .map(|r| r.factors.get(key))
                .collect();
            ensure!(
                batches.len() <= 1,
                "Use one staining batch per manual analysis."
            );
        }
    }
    ensure!(samples.unit.is_some(), "Choose what one sample is.");
    samples.table = None;
    let rows = &state.samples.rows;
    let place = |row: &ImageSample| rows.iter().position(|old| old.sample == row.sample);
    samples.rows.sort_by_cached_key(place);
    state.samples = samples;
    state.saved_samples = remembered(&state.saved_samples, state.bench_samples());
    update_samples(state);
    write_samples(project, state)?;
    let left_out = bench_samples::left_out(&state.samples);
    downstream(&mut analysis, 2);
    analysis.steps[2].left_out = left_out;
    analysis.steps[2].outputs = vec![IMAGE_SAMPLES.into()];
    analysis.steps[2].status = if imaging(&analysis).samples.checks.is_empty() {
        GuidedStatus::Done
    } else {
        GuidedStatus::Warning
    };
    advance(project, analysis)
}

pub(crate) fn save_quality(
    record: &Path,
    project: &Path,
    expected: u64,
    settings_confirmed: bool,
    exclude_autofluorescence: bool,
) -> Result<GuidedImaging> {
    let _guard = guided::record_lock(project)?;
    let mut analysis = read(project)?;
    revision(&analysis, expected)?;
    let state = imaging_mut(&mut analysis);
    ensure!(state.quality.is_some(), "Run Image quality first.");
    let changed = state.settings.exclude_autofluorescence != exclude_autofluorescence;
    state.settings.settings_confirmed = settings_confirmed;
    state.settings.exclude_autofluorescence = exclude_autofluorescence;
    if changed {
        super::cells::apply_auto_switch(record, project, &mut analysis)?;
    }
    advance(project, analysis)
}

pub(crate) fn set_exclusion(
    project: &Path,
    expected: u64,
    id: &str,
    reason: Option<String>,
) -> Result<GuidedImaging> {
    let _guard = guided::record_lock(project)?;
    let mut analysis = read(project)?;
    revision(&analysis, expected)?;
    let state = imaging_mut(&mut analysis);
    let field = state
        .fields
        .iter()
        .position(|field| field.id == id)
        .context("Unknown image field.")?;
    let reason = reason.map(|text| text.trim().to_string());
    ensure!(
        reason.as_ref().is_none_or(|text| !text.is_empty()),
        "Enter a reason for leaving the field out."
    );
    if reason.is_none() {
        ensure!(
            !state.fields.iter().enumerate().any(|(other, other_field)| {
                other != field
                    && other_field.exclusion.is_none()
                    && overlaps(&state.fields[field], other_field)
            }),
            "Leave out the overlapping field first or use a stitched original."
        );
    }
    state.fields[field].exclusion = reason;
    recompute(state, &samples_data(project)?);
    if state.samples.table.is_some() {
        write_samples(project, state)?;
    }
    downstream(&mut analysis, 2);
    write_fields(project, &mut analysis)?;
    advance(project, analysis)
}

fn tsv(value: &str) -> String {
    if value.contains(['\t', '\n', '\r', '"']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.into()
    }
}

fn rows_text(headers: &[&str], rows: impl IntoIterator<Item = Vec<String>>) -> String {
    let mut text = headers
        .iter()
        .map(|name| tsv(name))
        .collect::<Vec<_>>()
        .join("\t");
    text.push('\n');
    for row in rows {
        text.push_str(
            &row.iter()
                .map(|value| tsv(value))
                .collect::<Vec<_>>()
                .join("\t"),
        );
        text.push('\n');
    }
    text
}

fn write_fields(project: &Path, analysis: &mut GuidedAnalysis) -> Result<()> {
    results(project)?;
    let state = imaging_mut(analysis);
    let headers = [
        "field",
        "name",
        "sample",
        "role",
        "format",
        "bytes",
        "width",
        "height",
        "slices",
        "pixel_x_um",
        "pixel_y_um",
        "z_step_um",
        "channels",
        "files_series_sha256",
        "settings",
        "display_only",
        "excluded_reason",
    ];
    let val = |option: Option<f64>| option.map(|v| v.to_string()).unwrap_or_default();
    let rows = state.fields.iter().map(|field| {
        let [x, y] = state.settings.pixel_um(field);
        vec![
            field.id.clone(),
            field.name.clone(),
            field.sample.clone(),
            json!(field.role).as_str().unwrap_or_default().into(),
            field.format.clone(),
            field.bytes.to_string(),
            field.width.to_string(),
            field.height.to_string(),
            field.slices.to_string(),
            val(x),
            val(y),
            val(field.z_step_um),
            json!(field.channels).to_string(),
            json!(field.planes).to_string(),
            json!(field.serial_settings).to_string(),
            field.display_only.to_string(),
            field.exclusion.clone().unwrap_or_default(),
        ]
    });
    let path = project.join(IMAGE_FIELDS);
    crate::files::write_atomic(&path, rows_text(&headers, rows).as_bytes())?;
    state.table = Some(ImageTable {
        file: IMAGE_FIELDS.into(),
        sha256: guided::file_sha256(&path)?,
    });
    analysis.steps[0].outputs = vec![IMAGE_FIELDS.into()];
    Ok(())
}

fn write_samples(project: &Path, state: &mut GuidedImaging) -> Result<()> {
    results(project)?;
    let factors: std::collections::BTreeSet<_> = state
        .samples
        .rows
        .iter()
        .flat_map(|row| row.factors.keys())
        .collect();
    let mut headers = vec!["sample", "fields", "usable_fields", "keep"];
    headers.extend(factors.iter().map(|name| name.as_str()));
    let rows = state.samples.rows.iter().map(|row| {
        let mut columns = vec![
            row.sample.clone(),
            row.fields.to_string(),
            row.usable_fields.to_string(),
            row.keep.to_string(),
        ];
        columns.extend(
            factors
                .iter()
                .map(|name| row.factors.get(*name).cloned().unwrap_or_default()),
        );
        columns
    });
    let path = project.join(IMAGE_SAMPLES);
    crate::files::write_atomic(&path, rows_text(&headers, rows).as_bytes())?;
    state.samples.table = Some(ImageTable {
        file: IMAGE_SAMPLES.into(),
        sha256: guided::file_sha256(&path)?,
    });
    Ok(())
}

pub(super) fn source_channel(
    project: &Path,
    analysis: &GuidedAnalysis,
    plane: &ImagePlane,
) -> Result<serde_json::Value> {
    let input = analysis
        .inputs
        .iter()
        .find(|input| input.file == plane.file)
        .context("The original image isn't recorded.")?;
    let path = original(project, input)?;
    let metadata = path.metadata()?;
    if input.bytes != Some(metadata.len())
        || plane
            .modified
            .is_some_and(|mtime| mtime != [metadata.mtime(), metadata.mtime_nsec()])
    {
        ensure!(
            guided::file_sha256(&path)? == plane.sha256,
            "The original changed since Your images read it. Read the images again."
        );
    }
    let display_stem = super::view::display_stem(project, plane);
    Ok(
        json!({"path":path,"series":plane.series,"channel":plane.channel,"display_stem":display_stem,"dab":analysis.kind==GuidedKind::Brightfield,"bioformats":plane.reader_version.starts_with("Bio-Formats ")}),
    )
}

/// Change the Endings…: the person's own channel endings, saved before the
/// files are read again. An empty list goes back to the usual endings.
pub(crate) fn save_endings(project: &Path, endings: Vec<String>) -> Result<()> {
    let _guard = guided::record_lock(project)?;
    let mut analysis = read(project)?;
    let endings: Vec<String> = endings
        .into_iter()
        .map(|ending| ending.trim().to_string())
        .filter(|ending| !ending.is_empty())
        .collect();
    ensure!(
        endings.len() <= 12,
        "Give at most 12 channel endings, one per channel."
    );
    let mut seen = HashSet::new();
    for ending in &endings {
        ensure!(
            ending.chars().count() <= 40
                && !ending.contains(['/', '\\'])
                && !ending.contains(char::is_control),
            "A channel ending is the end of a file's name, such as _w1."
        );
        ensure!(
            seen.insert(ending.to_lowercase()),
            "Give each channel ending once."
        );
    }
    let state = imaging_mut(&mut analysis);
    // A name that was read from the file's is read from it anew; a name a
    // person typed stays with its images.
    for field in &mut state.fields {
        let file = field.planes.first().map(|p| p.file.as_str());
        let file = file
            .and_then(|f| f.strip_prefix("data/"))
            .unwrap_or_default();
        let guess = |endings: &[String]| sample_guess(&parts(file, endings).0);
        let (then, now) = (guess(&state.settings.channel_endings), guess(&endings));
        if field.sample == then.0 {
            field.sample = now.0;
        }
        if field.role == then.1 {
            field.role = now.1;
        }
    }
    state.settings.channel_endings = endings;
    advance(project, analysis)?;
    Ok(())
}

/// Choose the Microscope Files… or Choose Another Folder…: the analysis's
/// images come from `folder` (on the same device) instead. The old links in
/// `data/` go, the new ones come, and every step starts again: the files are
/// read again from Your images. The sample sheet stays.
pub(crate) fn change_folder(project: &Path, expected: u64, folder: &Path) -> Result<GuidedImaging> {
    let _worker = worker_lock(project)?;
    let _guard = guided::record_lock(project)?;
    let mut analysis = read(project)?;
    revision(&analysis, expected)?;
    let sources = find(folder)?;
    ensure!(
        !sources.is_empty(),
        "No microscope images were found in this folder."
    );
    let data = project.join("data");
    ensure!(
        data.symlink_metadata()?.is_dir(),
        "The analysis's data folder has moved."
    );
    // The old images' links: only symbolic links in data/ that the record
    // names, and the folders made for them once empty.
    for input in analysis
        .inputs
        .iter()
        .filter(|input| input.role == GuidedInputRole::MicroscopeImage)
    {
        let link = project.join(&input.file);
        if !link.starts_with(&data) || link.components().any(|c| c.as_os_str() == "..") {
            continue;
        }
        if link
            .symlink_metadata()
            .is_ok_and(|meta| meta.file_type().is_symlink())
        {
            fs::remove_file(&link)?;
        }
        let mut dir = link.parent();
        while let Some(parent) = dir {
            if parent == data || fs::remove_dir(parent).is_err() {
                break;
            }
            dir = parent.parent();
        }
    }
    let mut inputs = Vec::new();
    for image in &sources {
        let relative = Path::new(&image.relative);
        let link = data.join(relative);
        ensure!(
            link.symlink_metadata().is_err(),
            "{} is already in the analysis's data folder.",
            image.relative
        );
        if let Some(parent) = link.parent() {
            fs::create_dir_all(parent)?;
        }
        symlink(&image.source, &link)?;
        inputs.push(GuidedInput {
            role: GuidedInputRole::MicroscopeImage,
            file: format!("data/{}", image.relative),
            source: image.source.clone(),
            bytes: Some(image.bytes),
            sha256: String::new(),
            sample: None,
            downloaded: None,
        });
    }
    // The images first: the reader pairs the sources with the first inputs.
    inputs.extend(
        analysis
            .inputs
            .drain(..)
            .filter(|input| input.role != GuidedInputRole::MicroscopeImage),
    );
    analysis.inputs = inputs;
    let state = imaging_mut(&mut analysis);
    *state = GuidedImaging {
        revision: state.revision,
        sources,
        settings: ImageSettings {
            channel_endings: state.settings.channel_endings.clone(),
            ..ImageSettings::default()
        },
        ..GuidedImaging::default()
    };
    for step in &mut analysis.steps {
        step.status = GuidedStatus::NotRun;
    }
    advance(project, analysis)
}

#[cfg(test)]
pub(super) mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn a_read_that_found_nothing_says_why() {
        let file = |file: &str| -> GuidedInput {
            serde_json::from_value(json!({
                "role": "microscope-image", "file": format!("data/{file}"), "sha256": "",
                "source": format!("/microscope/{file}"),
            }))
            .unwrap()
        };
        let mut aside = Vec::new();
        assert_eq!(
            nothing_read(&aside),
            "No image fields could be read. See Your images for every file's reason and export instructions."
        );
        let preview = "Thumbnail or preview.".into();
        put_aside(&mut aside, &file("a_thumb.tif"), None, preview, false);
        let started = Err::<(), _>(std::io::Error::from_raw_os_error(7))
            .context("Couldn't start the microscope image reader.");
        let why = why_unread(&started.unwrap_err());
        put_aside(&mut aside, &file("b.nd2"), None, why, true);
        assert_eq!(
            nothing_read(&aside),
            "No image fields could be read. data/b.nd2: Couldn't start the microscope image reader: Argument list too long (os error 7). See Your images for every file's reason and export instructions."
        );
    }

    /// Compare groups done by an older Sandhill, which kept no control, with
    /// comparisons of these names; the first sample is left out.
    pub(in crate::quick::images) fn compared(names: &[&str], asked: Value) -> GuidedAnalysis {
        let steps = GuidedKind::Immunofluorescence.steps().iter();
        let steps = steps.map(|id| json!({"id": id, "status": "done", "facts": {}}));
        let row = |(sample, keep): (&str, bool)| {
            let tissue = &sample[4..];
            json!({"sample": sample, "factors": {"tissue": tissue}, "keep": keep, "fields": 2, "usable_fields": 2})
        };
        let samples = [("P01_Normal", false), ("P01_Tumour", true)];
        let samples = samples
            .into_iter()
            .chain([("P02_Normal", true), ("P02_Tumour", true)]);
        let mut state = serde_json::to_value(GuidedImaging::default()).unwrap();
        state["samples"]["group_factor"] = json!("tissue");
        state["samples"]["rows"] = samples.map(row).collect();
        let mut analysis: GuidedAnalysis = serde_json::from_value(json!({
            "version": 1, "kind": "immunofluorescence", "name": "Vessels", "inputs": [],
            "steps": steps.collect::<Vec<_>>(), "imaging": state,
        }))
        .unwrap();
        let compare = analysis.steps.iter_mut();
        let mut compare = compare.filter(|s| s.id == GuidedStepId::CompareGroups);
        let tests = names.iter().map(|name| json!({"comparison": name}));
        compare.next().unwrap().facts =
            json!({"comparison": asked, "tests": tests.collect::<Vec<_>>()});
        analysis
    }

    #[test]
    fn an_older_comparison_with_another_control_is_out_of_date_and_says_so() {
        let exchanged = "The control group is Normal now, the first in Your samples. This was compared with Tumour.";
        for (names, asked, why) in [
            (&["", "Normal - Tumour"][..], json!({}), Some(exchanged)),
            (&["Normal minus Tumour"], json!({}), Some(exchanged)),
            (&["", "Tumour - Normal"], json!({}), None),
            (&["Normal - Tumour"], json!({"compare": "every pair"}), None),
            (
                &["Normal - Tumour"],
                json!({"compare": "pairs", "pairs": [["Normal", "Tumour"]]}),
                None,
            ),
            (&["interaction", "Edge - Centre"], json!({}), None),
        ] {
            let mut analysis = compared(names, asked);
            control_before(&mut analysis);
            for step in &analysis.steps {
                let after = matches!(step.id, GuidedStepId::CompareGroups | GuidedStepId::Report);
                let why = why.filter(|_| after);
                let status = if why.is_some() {
                    GuidedStatus::OutOfDate
                } else {
                    GuidedStatus::Done
                };
                let is = (step.status, step.why.as_deref());
                assert_eq!(is, (status, why), "{names:?} {:?}", step.id);
            }
        }
    }

    /// An older analysis is out of date only for a size that a TIFF's print
    /// resolution gave, in an image that is used.
    #[test]
    fn an_older_print_resolution_puts_every_step_out_of_date() {
        for (format, um, from, left_out, doubted) in [
            ("tiff", 25400.0 / 300.0, None, false, true),
            ("ome-tiff", 25400.0 / 72.0, None, false, true),
            ("tiff", 25400.0 / 300.0, None, true, false),
            ("tiff", 0.65, None, false, false),
            ("tiff", 12.0, Some("imagej"), false, false),
            ("czi", 12.0, None, false, false),
        ] {
            let mut analysis = compared(&["Tumour - Normal"], json!({}));
            let state = imaging_mut(&mut analysis);
            let mut field = json!({
                "id": "f1", "name": "P01", "sample": "P01", "role": "sample", "format": format,
                "bytes": 1, "width": 100, "height": 100, "slices": 1, "time_points": 1,
                "pixel_x_um": um, "pixel_y_um": um, "z_step_um": null, "stage_x_um": null,
                "stage_y_um": null, "channels": [], "planes": [], "serial_settings": {},
                "display_only": false, "thumbnail": false, "warnings": [], "sharpest": 0,
                "exclusion": left_out.then_some("Out of focus"), "sum_first": 0, "sum_count": 1,
                "ranges": []
            });
            if let Some(from) = from {
                field["pixel_from"] = json!(from);
            }
            state.fields = vec![serde_json::from_value(field).unwrap()];
            pixel_before(&mut analysis);
            for step in &analysis.steps {
                let status = if doubted {
                    GuidedStatus::OutOfDate
                } else {
                    GuidedStatus::Done
                };
                assert_eq!(step.status, status, "{format} {um} {from:?} {:?}", step.id);
                let why = step.why.as_deref().unwrap_or_default();
                assert_eq!(why.contains("print resolution (dpi)"), doubted, "{why}");
            }
        }
    }

    proptest! {
        /// Whatever the groups are called, no other group than the control
        /// is taken for it.
        #[test]
        fn no_other_group_is_taken_for_an_older_control(
            groups in prop::collection::btree_set("[ab](( - | |-)[ab]){0,3}", 2..5),
            control in any::<prop::sample::Index>(),
        ) {
            let groups: BTreeSet<&str> = groups.iter().map(String::as_str).collect();
            let control = *control.get(&groups.iter().copied().collect::<Vec<_>>());
            let others = groups.iter().filter(|g| **g != control);
            let tests = others.map(|g| json!({"comparison": format!("{g} - {control}")}));
            let facts = json!({"comparison": {}, "tests": tests.collect::<Vec<_>>()});
            let found = compared_with(&facts, &groups);
            prop_assert!(found.is_none_or(|found| found == control), "{found:?}");
            let plain = groups.iter().all(|g| !g.contains(" - "));
            prop_assert!(!plain || found.is_some());
        }
    }
}
