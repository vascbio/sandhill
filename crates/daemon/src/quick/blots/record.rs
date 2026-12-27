//! The Western blot record: the pictures read, what Sandhill guessed and
//! the person's changes applied on top, each membrane's lanes, Your
//! samples and the bands, with the checks in plain words and the tables
//! written for the person (every digit kept; only what is shown is
//! rounded).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use sandhill_proto::bench_samples::{BenchSample, remembered};
use sandhill_proto::{
    BLOT_DISPLAY_WARNING, BLOTS_BANDS, BLOTS_LANES, BLOTS_PICTURES, BLOTS_PROFILES,
    BLOTS_SAMPLE_GROUPS, BlotAside, BlotAsk, BlotBackground, BlotBand, BlotEdits, BlotFix,
    BlotLane, BlotLaneHolds, BlotMembrane, BlotPicture, BlotProfile, BlotRole, BlotTotal,
    GuidedAnalysis, GuidedBlots, GuidedCheck, GuidedInput, GuidedInputRole, GuidedKind,
    GuidedLeftOut, GuidedOutcome, GuidedStatus, GuidedStepId, ImageSample, ImageSampleUnit,
    ImageSamples, ImageTable,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{names, plan, proteins, reread};
use crate::quick::{bench_samples, guided};

const DISPLAY: &str = ".sandhill/blots/display";

#[derive(Deserialize)]
struct ReadReply {
    pictures: Vec<ReadItem>,
}

#[derive(Deserialize)]
struct ReadItem {
    id: String,
    #[serde(default)]
    facts: Option<Facts>,
    #[serde(default)]
    error: Option<String>,
}

#[derive(Deserialize)]
struct Facts {
    width: u32,
    height: u32,
    brightest: f64,
    #[serde(default)]
    top: Option<f64>,
    saturated: u64,
    #[serde(default)]
    real_bits: Option<u32>,
    dark_bands: bool,
    stored_bits: u32,
    colour: String,
    alpha: bool,
    float: bool,
    compression: String,
    #[serde(default)]
    software: String,
    #[serde(default)]
    display: Option<HashMap<String, String>>,
    #[serde(default)]
    display_scale: Option<f64>,
}

#[derive(Deserialize)]
struct LanesReply {
    lanes: Vec<(f64, f64)>,
    slant: f64,
    #[serde(default)]
    marker: Option<Marker>,
}

#[derive(Deserialize)]
struct Marker {
    lane: u32,
    rows: Vec<f64>,
}

#[derive(Deserialize)]
struct BandsReply {
    bands: Vec<BandRow>,
    totals: Vec<TotalRow>,
}

#[derive(Deserialize)]
struct BandRow {
    picture: String,
    band: u32,
    lane: u32,
    peak: f64,
    top: f64,
    bottom: f64,
    volume: f64,
    raw: f64,
    background: f64,
    pixels: u64,
    saturated: u64,
    faint: bool,
    below_noise: bool,
    below_tenth: bool,
    fixed: bool,
    #[serde(default)]
    joined_above: bool,
    #[serde(default)]
    joined_below: bool,
}

#[derive(Deserialize)]
struct TotalRow {
    picture: String,
    lane: u32,
    volume: f64,
}

// ---- The record ----------------------------------------------------------------

pub(super) fn read_analysis(project: &Path) -> Result<GuidedAnalysis> {
    let analysis = guided::read(project)?;
    ensure!(
        analysis.kind == GuidedKind::WesternBlot && analysis.blots.is_some(),
        "This isn't a Western blot analysis."
    );
    Ok(analysis)
}

pub(super) fn blots_mut(analysis: &mut GuidedAnalysis) -> &mut GuidedBlots {
    analysis.blots.as_mut().expect("read Western blot analysis")
}

pub(super) fn revision(analysis: &GuidedAnalysis, expected: u64) -> Result<()> {
    ensure!(
        analysis
            .blots
            .as_ref()
            .is_some_and(|b| b.revision == expected),
        "The Western blot analysis changed. Read it again before saving."
    );
    Ok(())
}

pub(super) fn index(analysis: &GuidedAnalysis, id: GuidedStepId) -> Result<usize> {
    analysis
        .steps
        .iter()
        .position(|s| s.id == id)
        .with_context(|| format!("This analysis has no {} step.", id.label()))
}

pub(super) fn done(analysis: &GuidedAnalysis, id: GuidedStepId) -> bool {
    analysis
        .steps
        .iter()
        .find(|s| s.id == id)
        .is_some_and(|s| matches!(s.status, GuidedStatus::Done | GuidedStatus::Warning))
}

pub(super) fn downstream(analysis: &mut GuidedAnalysis, at: usize) {
    for step in &mut analysis.steps[at + 1..] {
        if step.status != GuidedStatus::NotRun {
            step.status = GuidedStatus::OutOfDate;
        }
    }
}

pub(super) fn advance(project: &Path, mut analysis: GuidedAnalysis) -> Result<GuidedBlots> {
    blots_mut(&mut analysis).revision += 1;
    guided::save_record(project, &analysis)?;
    Ok(*analysis.blots.expect("read Western blot analysis"))
}

pub(super) fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [a, b] => format!("{a} and {b}"),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

pub(super) fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub(super) fn number_word(n: usize) -> String {
    match n {
        1 => "one".into(),
        2 => "two".into(),
        3 => "three".into(),
        4 => "four".into(),
        _ => n.to_string(),
    }
}

pub(super) fn check(outcome: GuidedOutcome, text: impl Into<String>) -> GuidedCheck {
    GuidedCheck {
        outcome,
        text: text.into(),
    }
}

/// Lanes "5 to 7", "2 and 4", "3".
pub(super) fn lanes_words(lanes: &[u32]) -> String {
    let mut sorted: Vec<u32> = lanes.iter().map(|l| l + 1).collect();
    sorted.sort_unstable();
    sorted.dedup();
    match sorted.as_slice() {
        [] => String::new(),
        [one] => format!("lane {one}"),
        many if many.windows(2).all(|w| w[1] == w[0] + 1) => {
            format!("lanes {} to {}", many[0], many[many.len() - 1])
        }
        many => format!(
            "lanes {}",
            and_list(&many.iter().map(u32::to_string).collect::<Vec<_>>())
        ),
    }
}

// ---- Reading ---------------------------------------------------------------------

pub(super) fn picture_name(p: &BlotPicture) -> String {
    p.protein
        .clone()
        .unwrap_or_else(|| p.file.rsplit('/').next().unwrap_or(&p.file).to_string())
}

/// Why a picture is a display copy, when it is one (section 3, phase 0's
/// change 8): a JPEG or PNG, colour, 8-bit grey stored as colour, or 8 bits
/// beside the imager's 16-bit pictures. A grey 8-bit TIFF with no 16-bit
/// picture beside it is a film scan: the original. A 16-bit file ImageJ
/// saved is a copy when it holds pixels at 65,535 or when `imager` says
/// the imager's own 16-bit pictures are beside it (Q1142).
fn display_reason(p: &BlotPicture, deeper: bool, imager: bool) -> Option<String> {
    let lower = p.file.to_lowercase();
    if lower.ends_with(".jpg") || lower.ends_with(".jpeg") || p.compression.contains("JPEG") {
        return Some("a JPEG, saved for a figure".into());
    }
    if lower.ends_with(".png") || lower.ends_with(".bmp") {
        return Some("a PNG or BMP, saved for a figure".into());
    }
    if p.colour == "colour" {
        return Some(format!("{}-bit colour, saved for a figure", p.stored_bits));
    }
    if p.colour == "grey stored as colour" && p.stored_bits <= 8 {
        return Some(if p.software.trim().is_empty() {
            "8-bit grey stored as colour, saved for a figure".into()
        } else {
            format!(
                "8-bit grey stored as colour, saved by {}",
                p.software.trim()
            )
        });
    }
    if p.stored_bits <= 8 && deeper {
        return Some("8 bits, beside the imager's 16-bit pictures".into());
    }
    // ImageJ's 16-bit copies (Q1142): its contrast stretch clips at
    // 65,535, which the imager's picture never reached; and beside the
    // imager's own pictures, a file ImageJ saved again is a copy of one.
    if saved_by_imagej(p) && p.stored_bits > 8 && !p.float {
        if p.saturated > 0 && p.top == Some(65535.0) {
            return Some("16 bits saved by ImageJ, with pixels at 65,535".into());
        }
        if imager {
            return Some("16 bits saved by ImageJ, beside the imager's own pictures".into());
        }
    }
    None
}

/// The measurer names ImageJ as the program that saved a file it wrote.
fn saved_by_imagej(p: &BlotPicture) -> bool {
    p.software.trim_start().starts_with("ImageJ")
}

/// The pictures read again from `data/`: their facts from the measurer,
/// the display copies told apart, then the guesses and the person's
/// changes applied.
fn read_pictures(
    project: &Path,
    analysis: &GuidedAnalysis,
) -> Result<(Vec<BlotPicture>, Vec<BlotAside>)> {
    let blots = analysis
        .blots
        .as_deref()
        .expect("read Western blot analysis");
    let sha: HashMap<&str, &str> = analysis
        .inputs
        .iter()
        .map(|i| (i.file.as_str(), i.sha256.as_str()))
        .collect();
    let display = project.join(DISPLAY);
    fs::create_dir_all(&display)?;
    let mut requests = Vec::new();
    for source in &blots.sources {
        let file = format!("data/{}", source.relative);
        let key = sha.get(file.as_str()).copied().unwrap_or_default();
        requests.push(json!({
            "id": file,
            "path": project.join(&file),
            "display": display.join(key.get(..16).unwrap_or(key)),
        }));
    }
    let reply: ReadReply = super::run(&json!({"action": "read", "pictures": requests}))?;
    let mut pictures = Vec::new();
    let mut aside = blots.aside.clone();
    aside.retain(|a| !a.display_copy);
    for item in reply.pictures {
        let Some(f) = item.facts else {
            aside.push(BlotAside {
                file: item.id.trim_start_matches("data/").to_string(),
                reason: format!(
                    "Couldn't be read: {}",
                    item.error.unwrap_or_else(|| "no reason given".into())
                ),
                display_copy: false,
            });
            continue;
        };
        let relative = |path: Option<&String>| {
            path.and_then(|p| Path::new(p).strip_prefix(project).ok())
                .and_then(Path::to_str)
                .map(str::to_owned)
        };
        let shown = f.display.as_ref();
        pictures.push(BlotPicture {
            id: item.id.clone(),
            file: item.id.clone(),
            page: 0,
            sha256: sha
                .get(item.id.as_str())
                .copied()
                .unwrap_or_default()
                .to_string(),
            width: f.width,
            height: f.height,
            stored_bits: f.stored_bits,
            real_bits: f.real_bits,
            float: f.float,
            colour: f.colour,
            alpha: f.alpha,
            compression: f.compression,
            software: f.software,
            brightest: f.brightest,
            top: f.top,
            saturated: f.saturated,
            dark_bands: f.dark_bands,
            display_copy: None,
            exposure: names::exposure(&item.id),
            protein: None,
            guessed: true,
            role: BlotRole::Interest,
            membrane: 1,
            display: relative(shown.and_then(|d| d.get("dark"))),
            display_saved: relative(shown.and_then(|d| d.get("saved"))),
            display_scale: f.display_scale.unwrap_or(1.0),
        });
    }
    let deeper = pictures.iter().any(|p| p.stored_bits > 8 || p.float);
    let imager = pictures
        .iter()
        .any(|p| (p.stored_bits > 8 || p.float) && !saved_by_imagej(p));
    for p in &mut pictures {
        p.display_copy = display_reason(p, deeper, imager);
    }
    // The imager's own pictures are there: every display copy is set aside.
    let originals = pictures.iter().any(|p| p.display_copy.is_none());
    if originals {
        let (kept, copies): (Vec<_>, Vec<_>) =
            pictures.into_iter().partition(|p| p.display_copy.is_none());
        pictures = kept;
        for p in copies {
            aside.push(BlotAside {
                file: p.file.trim_start_matches("data/").to_string(),
                reason: format!(
                    "Saved for a figure ({}): the brightness was changed when it was saved, so it can't be measured.",
                    p.display_copy.unwrap_or_default()
                ),
                display_copy: true,
            });
        }
    }
    aside.sort_by(|a, b| a.file.cmp(&b.file));
    Ok((pictures, aside))
}

/// What Sandhill guesses for each picture, then the person's changes: the
/// protein and role from the name, the membrane from the size and the
/// blot's name, and the one exposure measured when a blot was imaged
/// several times (the longest without a saturated pixel).
pub(super) fn apply(blots: &mut GuidedBlots) {
    let mut keys: Vec<(u32, u32, String)> = Vec::new();
    for p in &mut blots.pictures {
        let (protein, role) = names::guess(&p.file);
        p.protein = protein;
        p.role = role;
        p.guessed = true;
        let key = (
            p.width,
            p.height,
            names::blot_of(&p.file).unwrap_or_default(),
        );
        let at = keys.iter().position(|k| *k == key).unwrap_or_else(|| {
            keys.push(key.clone());
            keys.len() - 1
        });
        p.membrane = at as u32 + 1;
    }
    // Several exposures of one protein on one membrane.
    let mut groups: BTreeMap<(u32, String), Vec<usize>> = BTreeMap::new();
    for (i, p) in blots.pictures.iter().enumerate() {
        if let (Some(_), Some(protein)) = (p.exposure, &p.protein) {
            groups
                .entry((p.membrane, protein.clone()))
                .or_default()
                .push(i);
        }
    }
    for members in groups.values().filter(|m| m.len() > 1) {
        let pick = members
            .iter()
            .copied()
            .filter(|&i| blots.pictures[i].saturated == 0)
            .max_by(|&a, &b| {
                blots.pictures[a]
                    .exposure
                    .partial_cmp(&blots.pictures[b].exposure)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .or_else(|| members.first().copied());
        for &i in members {
            if Some(i) != pick {
                blots.pictures[i].role = BlotRole::NotUsed;
            }
        }
    }
    for edit in &blots.edits.pictures {
        if let Some(p) = blots.pictures.iter_mut().find(|p| p.id == edit.id) {
            if let Some(protein) = &edit.protein {
                p.protein = Some(protein.trim().to_string()).filter(|s| !s.is_empty());
                p.guessed = false;
            }
            if let Some(role) = edit.role {
                p.role = role;
                p.guessed = false;
            }
            if let Some(membrane) = edit.membrane {
                p.membrane = membrane.max(1);
            }
        }
    }
}

/// Whether a picture's numbers are measured.
pub(super) fn measured(blots: &GuidedBlots, p: &BlotPicture) -> bool {
    matches!(
        p.role,
        BlotRole::Interest | BlotRole::LoadingProtein | BlotRole::LoadingTotal
    ) && (p.display_copy.is_none() || blots.edits.only_picture)
}

/// The pictures a membrane's lanes are found on: its total-protein picture
/// when there is one, every column of it showing; else all its pictures
/// added together.
fn lane_pictures(blots: &GuidedBlots, membrane: u32) -> Vec<String> {
    let of: Vec<&BlotPicture> = blots
        .pictures
        .iter()
        .filter(|p| p.membrane == membrane && measured(blots, p))
        .collect();
    let total: Vec<String> = of
        .iter()
        .filter(|p| p.role == BlotRole::LoadingTotal)
        .map(|p| p.id.clone())
        .collect();
    if !total.is_empty() {
        return total;
    }
    of.iter().map(|p| p.id.clone()).collect()
}

fn picture_paths(project: &Path, blots: &GuidedBlots, ids: &[String]) -> Vec<Value> {
    ids.iter()
        .filter_map(|id| blots.pictures.iter().find(|p| p.id == *id))
        .map(|p| json!({"id": p.id, "path": project.join(&p.file), "page": p.page}))
        .collect()
}

/// Lanes found on a membrane, keeping the names typed for lanes that are
/// still there.
fn find_membrane_lanes(
    project: &Path,
    blots: &GuidedBlots,
    membrane: u32,
    count: Option<u32>,
    ends: Option<(f64, f64)>,
    turn: f64,
) -> Result<BlotMembrane> {
    let on = lane_pictures(blots, membrane);
    ensure!(
        !on.is_empty(),
        "This membrane has no picture to find its lanes on."
    );
    let mut request =
        json!({"action": "lanes", "pictures": picture_paths(project, blots, &on), "turn": turn});
    if let (Some(count), Some(ends)) = (count, ends) {
        ensure!((1..=60).contains(&count), "Choose between 1 and 60 lanes.");
        ensure!(
            ends.1 > ends.0,
            "Drag the right end to the right of the left one."
        );
        request["count"] = json!(count);
        request["ends"] = json!([ends.0, ends.1]);
    }
    let reply: LanesReply = super::run(&request)?;
    let before = blots.membranes.iter().find(|m| m.membrane == membrane);
    let mut lanes: Vec<BlotLane> = reply
        .lanes
        .iter()
        .map(|&(left, right)| BlotLane {
            left,
            right,
            holds: BlotLaneHolds::Sample,
            sample: String::new(),
            load_ug: None,
        })
        .collect();
    let mut marker_rows = Vec::new();
    if let Some(marker) = reply.marker
        && let Some(lane) = lanes.get_mut(marker.lane as usize)
    {
        lane.holds = BlotLaneHolds::Marker;
        marker_rows = marker.rows;
    }
    if let Some(before) = before {
        for (lane, old) in lanes.iter_mut().zip(&before.lanes) {
            lane.sample = old.sample.clone();
            lane.load_ug = old.load_ug;
            if old.holds != BlotLaneHolds::Sample {
                lane.holds = old.holds;
            }
        }
    }
    // Phase 5: lanes found, not placed by hand, and not yet named take
    // their names from the loading order when as many were found.
    if count.is_none() && lanes.iter().all(|l| l.sample.is_empty()) {
        plan::name_lanes(&mut lanes, &blots.planned, membrane);
    }
    Ok(BlotMembrane {
        membrane,
        found_on: on,
        found: reply.lanes.len() as u32,
        lanes,
        slant: reply.slant,
        turn,
        by_hand: count.is_some(),
        marker_rows,
        marker_sizes: before.map(|b| b.marker_sizes.clone()).unwrap_or_default(),
        confirmed: false,
    })
}

// ---- Checks ------------------------------------------------------------------------

fn picture_checks(blots: &GuidedBlots) -> Vec<GuidedCheck> {
    let mut warnings = Vec::new();
    let mut passes = Vec::new();
    let used: Vec<&BlotPicture> = blots
        .pictures
        .iter()
        .filter(|p| measured(blots, p))
        .collect();
    for p in &blots.pictures {
        if p.saturated > 0 && p.role != BlotRole::NotUsed {
            let top = p.top.map_or_else(String::new, |t| {
                if t == 0.0 {
                    " (0, the darkest value of a dark-band copy)".to_string()
                } else {
                    format!(" ({})", thousands(t as u64))
                }
            });
            warnings.push(format!(
                "{}: {} {} on the top value{top}. Those bands were brighter than the camera could record, so their numbers come out too low. A shorter exposure of the same blot would fix it.",
                picture_name(p),
                thousands(p.saturated),
                if p.saturated == 1 { "pixel sits" } else { "pixels sit" }
            ));
        }
        if p.stored_bits >= 16 && !p.float && p.brightest < 2000.0 && p.role != BlotRole::NotUsed {
            passes.push(format!(
                "{}: the brightest pixel is {}, under about 2,000: the bands are close to the noise.",
                picture_name(p),
                thousands(p.brightest as u64)
            ));
        }
    }
    let copies: Vec<&BlotPicture> = blots
        .pictures
        .iter()
        .filter(|p| p.display_copy.is_some())
        .collect();
    if !copies.is_empty() {
        if blots.edits.only_picture {
            warnings.push(BLOT_DISPLAY_WARNING.to_string());
        } else {
            warnings.push(format!(
                "{} saved for a figure, and no picture the imager saved itself. Tick \"This is the only picture I have\" to measure {}; its numbers will be rough.",
                if copies.len() == 1 { "This picture was".to_string() } else { format!("These {} pictures were", copies.len()) },
                if copies.len() == 1 { "it" } else { "them" }
            ));
        }
    }
    let originals: Vec<&&BlotPicture> = used.iter().filter(|p| p.display_copy.is_none()).collect();
    if !originals.is_empty() {
        let depths: BTreeSet<String> = originals
            .iter()
            .map(|p| {
                if p.float {
                    "floating-point".to_string()
                } else {
                    format!("{}-bit", p.stored_bits)
                }
            })
            .collect();
        let film = originals.iter().any(|p| p.stored_bits <= 8);
        let all = if originals.len() == 1 {
            "The picture is".to_string()
        } else {
            format!("All {} pictures are", originals.len())
        };
        passes.push(if film {
            format!(
                "{all} grey 8-bit scans, read as the originals. Film runs out of range quickly: a strong band's number may be too low."
            )
        } else {
            format!(
                "{all} the imager's own: {}, one colour, not compressed.",
                and_list(&depths.into_iter().collect::<Vec<_>>())
            )
        });
    }
    let membranes: BTreeSet<u32> = used.iter().map(|p| p.membrane).collect();
    for m in &membranes {
        let on: Vec<&&BlotPicture> = used.iter().filter(|p| p.membrane == *m).collect();
        if on.len() > 1 {
            let size = format!(
                "{} × {}",
                thousands(on[0].width as u64),
                thousands(on[0].height as u64)
            );
            passes.push(if membranes.len() == 1 {
                format!(
                    "The {} pictures are the same size ({size}), so they share their lanes.",
                    on.len()
                )
            } else {
                format!(
                    "Membrane {m}: {} pictures of the same size ({size}), sharing their lanes.",
                    number_word(on.len())
                )
            });
        }
    }
    let skipped: Vec<String> = blots
        .pictures
        .iter()
        .filter(|p| p.role == BlotRole::NotUsed && p.exposure.is_some())
        .map(picture_name)
        .collect();
    if !skipped.is_empty() {
        passes.push(format!(
            "Several exposures of {}: the longest without a saturated pixel is measured; the others are kept, not measured.",
            and_list(&skipped.into_iter().collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>())
        ));
    }
    let set: Vec<&BlotAside> = blots.aside.iter().collect();
    if !set.is_empty() {
        let figure = set.iter().filter(|a| a.display_copy).count();
        let other = set.len() - figure;
        let mut parts = Vec::new();
        let both = figure > 0 && other > 0;
        if figure > 0 {
            parts.push(if both {
                format!("{figure} saved for a figure")
            } else {
                "saved for a figure".to_string()
            });
        }
        if other > 0 {
            parts.push(if both {
                format!("{other} not a picture Sandhill measures")
            } else {
                "not a picture Sandhill measures".to_string()
            });
        }
        passes.push(format!(
            "{} set aside: {}.",
            if set.len() == 1 {
                "1 picture".to_string()
            } else {
                format!("{} pictures", set.len())
            },
            and_list(&parts)
        ));
    }
    warnings
        .into_iter()
        .map(|t| check(GuidedOutcome::Warning, t))
        .chain(passes.into_iter().map(|t| check(GuidedOutcome::Pass, t)))
        .collect()
}

fn lane_checks(blots: &GuidedBlots) -> Vec<GuidedCheck> {
    let mut warnings = Vec::new();
    let mut passes = Vec::new();
    for m in &blots.membranes {
        let pictures = blots
            .pictures
            .iter()
            .filter(|p| p.membrane == m.membrane && measured(blots, p))
            .count();
        let prefix = if blots.membranes.len() > 1 {
            format!("Membrane {}: ", m.membrane)
        } else {
            String::new()
        };
        passes.push(format!(
            "{prefix}{} lanes {}; their edges are used on all {} {}.",
            m.lanes.len(),
            if m.by_hand { "placed by hand" } else { "found" },
            pictures,
            if pictures == 1 { "picture" } else { "pictures" }
        ));
        // Phase 5: the loading order, when Experiment design wrote one.
        let planned = plan::loaded(&blots.planned, m.membrane);
        // The plan's lanes these stand for: all, or all but the marker
        // when the picture doesn't show it.
        let matched = plan::matched(&blots.planned, m.membrane, &m.lanes);
        let no_marker = matched.as_ref().is_some_and(|p| p.len() < planned.len());
        let from_plan = matched.as_ref().is_some_and(|plan| {
            plan.iter().zip(&m.lanes).all(|(p, l)| {
                p.holds != sandhill_proto::PlannedHolds::Sample || p.sample == l.sample
            })
        });
        if !planned.is_empty() {
            let samples = planned
                .iter()
                .filter(|p| p.holds == sandhill_proto::PlannedHolds::Sample)
                .count();
            let series: Vec<usize> = m
                .lanes
                .iter()
                .enumerate()
                .filter(|(_, l)| l.holds == BlotLaneHolds::Series)
                .map(|(i, _)| i + 1)
                .collect();
            if from_plan {
                let series_words = if series.is_empty() {
                    String::new()
                } else {
                    format!(" and {} steps of the series", series.len())
                };
                passes.push(if no_marker {
                    format!(
                        "{prefix}{} lanes found: the loading order's {samples} samples{series_words}. The marker isn’t on this picture, so lane 1 is the first sample.",
                        m.lanes.len()
                    )
                } else {
                    format!(
                        "{prefix}{} lanes found, as the loading order has: the marker, {samples} samples{series_words}.",
                        m.lanes.len()
                    )
                });
                passes.push(format!(
                    "{prefix}Each lane’s sample, group, experiment and load come from the loading order; nothing is guessed from names."
                ));
                if let (Some(first), Some(last)) = (series.first(), series.last()) {
                    let loads: Vec<f64> = m
                        .lanes
                        .iter()
                        .filter(|l| l.holds == BlotLaneHolds::Series)
                        .filter_map(|l| l.load_ug)
                        .collect();
                    let most = loads.iter().copied().fold(f64::MIN, f64::max);
                    let least = loads.iter().copied().fold(f64::MAX, f64::min);
                    passes.push(format!(
                        "{prefix}Lanes {first} to {last} hold the series, {} to {} µg: Normalise finds each antibody’s range from them.",
                        super::super::design::bench_amount(most),
                        super::super::design::bench_amount(least)
                    ));
                }
            } else if matched.is_none() {
                let without = if planned[0].holds == sandhill_proto::PlannedHolds::Marker {
                    format!(
                        ", or {} when the marker isn’t on the picture",
                        planned.len() - 1
                    )
                } else {
                    String::new()
                };
                warnings.push(format!(
                    "{prefix}{} lanes found; the loading order has {} on gel {}{without}. Move or add lanes until they match, then Use the Loading Order Again, or name them here.",
                    m.lanes.len(),
                    planned.len(),
                    m.membrane
                ));
            }
        }
        if m.lanes.iter().any(|l| l.holds == BlotLaneHolds::Marker) {
            passes.push(format!(
                "{prefix}Lane {} looks like a size marker: sharp, evenly spread bands and no smear.",
                m.lanes.iter().position(|l| l.holds == BlotLaneHolds::Marker).unwrap_or(0) + 1
            ));
        }
        let empty: Vec<u32> = m
            .lanes
            .iter()
            .enumerate()
            .filter(|(_, l)| matches!(l.holds, BlotLaneHolds::Empty | BlotLaneHolds::NotUsed))
            .map(|(i, _)| i as u32)
            .collect();
        if !empty.is_empty() {
            let words = lanes_words(&empty);
            passes.push(format!(
                "{prefix}{} {} nothing and {} measured.",
                words[..1].to_uppercase() + &words[1..],
                if empty.len() == 1 { "holds" } else { "hold" },
                if empty.len() == 1 { "isn't" } else { "aren't" }
            ));
        }
        let unnamed: Vec<u32> = m
            .lanes
            .iter()
            .enumerate()
            .filter(|(_, l)| l.holds == BlotLaneHolds::Sample && l.sample.trim().is_empty())
            .map(|(i, _)| i as u32)
            .collect();
        if !unnamed.is_empty() {
            warnings.push(format!(
                "{prefix}Name the sample in {}, or say it holds nothing.",
                lanes_words(&unnamed)
            ));
        }
        if !m.confirmed && !from_plan {
            warnings.push(format!(
                "{prefix}The groups and experiments are guesses from the sample names. Check them, then Confirm."
            ));
        }
    }
    warnings
        .into_iter()
        .map(|t| check(GuidedOutcome::Warning, t))
        .chain(passes.into_iter().map(|t| check(GuidedOutcome::Pass, t)))
        .collect()
}

fn band_checks(blots: &GuidedBlots) -> Vec<GuidedCheck> {
    let mut warnings = Vec::new();
    let mut passes = Vec::new();
    for p in blots.pictures.iter().filter(|p| measured(blots, p)) {
        let bands: Vec<&BlotBand> = blots.bands.iter().filter(|b| b.picture == p.id).collect();
        let name = picture_name(p);
        let saturated: Vec<u32> = bands
            .iter()
            .filter(|b| b.saturated > 0)
            .map(|b| b.lane)
            .collect();
        if !saturated.is_empty() {
            warnings.push(if p.role == BlotRole::LoadingProtein {
                format!(
                    "{name}: the bands in {} hold pixels at the top value. Their numbers are too low, so Normalise will suggest total protein.",
                    lanes_words(&saturated)
                )
            } else {
                format!(
                    "{name}: the bands in {} hold pixels at the top value. Their numbers are too low and are kept out of the tests unless you choose Test Anyway.",
                    lanes_words(&saturated)
                )
            });
        }
        let faint: Vec<u32> = bands.iter().filter(|b| b.faint).map(|b| b.lane).collect();
        if !faint.is_empty() {
            warnings.push(format!(
                "{name}: the bands in {} are faint (under three times the noise, or under a tenth of the same band in its strongest lane). Their numbers may be noise.",
                lanes_words(&faint)
            ));
        }
        let asked: BTreeSet<u32> = bands.iter().map(|b| b.band).collect();
        let names = sandhill_proto::blot_band_names(blots, &p.id);
        if !asked.is_empty() {
            for band in &asked {
                let name = names
                    .iter()
                    .find(|(b, _)| b == band)
                    .map_or_else(|| name.clone(), |(_, n)| n.clone());
                let of: Vec<&&BlotBand> = bands.iter().filter(|b| b.band == *band).collect();
                let kda = of.iter().filter_map(|b| b.kda).collect::<Vec<_>>();
                let size = if kda.is_empty() {
                    String::new()
                } else {
                    let mid = kda.iter().sum::<f64>() / kda.len() as f64;
                    format!(", at {} kDa by the marker", mid.round() as i64)
                };
                let whole = blots
                    .asks
                    .iter()
                    .any(|a| a.picture == p.id && a.band == *band && a.whole);
                if whole {
                    passes.push(format!(
                        "{name}: the whole band in each of the {} sample lanes{size}, as you chose.",
                        of.len()
                    ));
                    continue;
                }
                passes.push(format!(
                    "{name}: one band in each of the {} sample lanes{size}.",
                    of.len()
                ));
                if let Some(lanes) = joined_lanes(&of) {
                    warnings.push(format!(
                        "{name}: {lanes}, joined to it by a shallow dip. If both are {name}, as a doublet is, choose The whole band under the profile."
                    ));
                }
            }
        }
        if p.role == BlotRole::LoadingTotal && blots.totals.iter().any(|t| t.picture == p.id) {
            passes.push(format!(
                "{name} is each whole lane, measured above the ground between the lanes."
            ));
        }
    }
    let unmeasured: Vec<String> = blots
        .pictures
        .iter()
        .filter(|p| {
            blots.asks.iter().any(|a| a.picture == p.id)
                && !blots.bands.iter().any(|b| b.picture == p.id)
        })
        .map(picture_name)
        .collect();
    if !unmeasured.is_empty() {
        warnings.push(format!(
            "The lanes changed after {} was measured: Find the Bands Again to measure {} on the new lanes.",
            and_list(&unmeasured),
            if unmeasured.len() == 1 { "it" } else { "them" }
        ));
    }
    if !blots.bands.is_empty() && !blots.bands.iter().any(|b| b.faint) {
        passes.push("Every band stands at least 3 times above its background.".into());
    }
    if blots.edits.only_picture {
        warnings.push(BLOT_DISPLAY_WARNING.into());
    }
    warnings
        .into_iter()
        .map(|t| check(GuidedOutcome::Warning, t))
        .chain(passes.into_iter().map(|t| check(GuidedOutcome::Pass, t)))
        .collect()
}

/// A second peak joined to the box, on the same side, in most of a band's
/// lanes: more than half of those that aren't faint, at least two of them
/// (Q1141; Juanjose, 2026-12-09, Q1156). A doublet, or two proteins; the
/// person says which. Says where and in how many lanes.
fn joined_lanes(of: &[&&BlotBand]) -> Option<String> {
    let solid: Vec<&&&BlotBand> = of.iter().filter(|b| !b.faint).collect();
    let below = solid.iter().filter(|b| b.joined_below).count();
    let above = solid.iter().filter(|b| b.joined_above).count();
    let (side, n) = if below >= above {
        ("below", below)
    } else {
        ("above", above)
    };
    let m = solid.len();
    if m < 2 || 2 * n <= m {
        return None;
    }
    let lanes = match (n == m, m == of.len()) {
        (true, true) => "in every lane".to_string(),
        (true, false) => "in every lane that isn't faint".to_string(),
        (false, true) => format!("in {n} of the {m} lanes"),
        (false, false) => format!("in {n} of the {m} lanes that aren't faint"),
    };
    Some(format!("{lanes} a second peak sits just {side} the box"))
}

// ---- Tables ----------------------------------------------------------------------

pub(super) fn tsv(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if matches!(c, '\t' | '\n' | '\r') {
                ' '
            } else {
                c
            }
        })
        .collect()
}

pub(super) fn write_table(
    project: &Path,
    file: &str,
    headers: &[&str],
    rows: Vec<Vec<String>>,
) -> Result<()> {
    let mut text = headers.join("\t");
    text.push('\n');
    for row in rows {
        text.push_str(&row.iter().map(|c| tsv(c)).collect::<Vec<_>>().join("\t"));
        text.push('\n');
    }
    let path = project.join(file);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    crate::files::write_atomic(&path, text.as_bytes())
}

pub(super) fn num(x: f64) -> String {
    format!("{x}")
}

fn write_pictures(project: &Path, blots: &GuidedBlots) -> Result<()> {
    let rows = blots
        .pictures
        .iter()
        .map(|p| {
            vec![
                p.file.clone(),
                p.sha256.clone(),
                p.membrane.to_string(),
                p.protein.clone().unwrap_or_default(),
                p.role.label().to_string(),
                p.width.to_string(),
                p.height.to_string(),
                if p.float {
                    "float".into()
                } else {
                    p.stored_bits.to_string()
                },
                num(p.brightest),
                p.saturated.to_string(),
                p.display_copy.clone().unwrap_or_default(),
            ]
        })
        .collect();
    write_table(
        project,
        BLOTS_PICTURES,
        &[
            "file",
            "sha256",
            "membrane",
            "shows",
            "role",
            "width",
            "height",
            "bits",
            "brightest",
            "saturated",
            "saved_for_display",
        ],
        rows,
    )
}

fn write_lanes(project: &Path, blots: &GuidedBlots) -> Result<()> {
    let mut rows = Vec::new();
    for m in &blots.membranes {
        for (i, l) in m.lanes.iter().enumerate() {
            rows.push(vec![
                m.membrane.to_string(),
                (i + 1).to_string(),
                num(l.left),
                num(l.right),
                num(m.slant),
                num(m.turn),
                l.holds.label().to_string(),
                l.sample.clone(),
            ]);
        }
    }
    write_table(
        project,
        BLOTS_LANES,
        &[
            "membrane", "lane", "left", "right", "slant", "turn", "holds", "sample",
        ],
        rows,
    )
}

fn write_bands(project: &Path, blots: &GuidedBlots) -> Result<()> {
    let sample = |picture: &str, lane: u32| -> String {
        let membrane = blots
            .pictures
            .iter()
            .find(|p| p.id == picture)
            .map(|p| p.membrane);
        blots
            .membranes
            .iter()
            .find(|m| Some(m.membrane) == membrane)
            .and_then(|m| m.lanes.get(lane as usize))
            .map(|l| l.sample.clone())
            .unwrap_or_default()
    };
    let shows = |picture: &str| -> String {
        blots
            .pictures
            .iter()
            .find(|p| p.id == picture)
            .map(picture_name)
            .unwrap_or_default()
    };
    let band_name = |picture: &str, band: u32| -> String {
        sandhill_proto::blot_band_names(blots, picture)
            .into_iter()
            .find(|(b, _)| *b == band)
            .map_or_else(|| shows(picture), |(_, name)| name)
    };
    let mut rows: Vec<Vec<String>> = blots
        .bands
        .iter()
        .map(|b| {
            vec![
                b.picture.clone(),
                band_name(&b.picture, b.band),
                (b.band + 1).to_string(),
                (b.lane + 1).to_string(),
                sample(&b.picture, b.lane),
                num(b.volume),
                num(b.raw),
                num(b.background),
                b.pixels.to_string(),
                b.kda.map(num).unwrap_or_default(),
                b.saturated.to_string(),
                b.faint.to_string(),
                b.fixed.to_string(),
                num(b.top),
                num(b.bottom),
            ]
        })
        .collect();
    for t in &blots.totals {
        rows.push(vec![
            t.picture.clone(),
            shows(&t.picture),
            "total".into(),
            (t.lane + 1).to_string(),
            sample(&t.picture, t.lane),
            num(t.volume),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            "false".into(),
            String::new(),
            String::new(),
        ]);
    }
    write_table(
        project,
        BLOTS_BANDS,
        &[
            "picture",
            "shows",
            "band",
            "lane",
            "sample",
            "volume",
            "raw",
            "background",
            "pixels",
            "kda",
            "saturated",
            "faint",
            "fixed_by_hand",
            "top",
            "bottom",
        ],
        rows,
    )
}

// ---- Your samples ------------------------------------------------------------------

/// "Veh_1" is group Veh in experiment 1; a name with no number at its end
/// is its own group.
fn group_and_experiment(sample: &str) -> (String, Option<String>) {
    let trimmed = sample.trim();
    for sep in ['_', '-', ' ', '.'] {
        if let Some((stem, end)) = trimmed.rsplit_once(sep) {
            let lower = end.to_ascii_lowercase();
            let digits = lower
                .strip_prefix("rep")
                .or_else(|| lower.strip_prefix("exp"))
                .or_else(|| lower.strip_prefix('r'))
                .unwrap_or(&lower);
            if !stem.is_empty() && !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
            {
                return (stem.trim().to_string(), Some(digits.to_string()));
            }
        }
    }
    (trimmed.to_string(), None)
}

fn update_samples(blots: &mut GuidedBlots) {
    let mut names: Vec<String> = Vec::new();
    let mut lanes: HashMap<String, u32> = HashMap::new();
    for m in &blots.membranes {
        for l in m.lanes.iter().filter(|l| l.holds == BlotLaneHolds::Sample) {
            let s = l.sample.trim();
            if s.is_empty() {
                continue;
            }
            if !names.iter().any(|n| n == s) {
                names.push(s.to_string());
            }
            *lanes.entry(s.to_string()).or_default() += 1;
        }
    }
    let now: Vec<BenchSample> = names
        .into_iter()
        .map(|sample| BenchSample {
            lanes: blots.lanes_of(&sample),
            sample,
            ..BenchSample::default()
        })
        .collect();
    let guess = |name: &str, _: &BenchSample| {
        // Phase 5: the loading order's group, else a guess.
        let (group, experiment) =
            plan::factors(&blots.planned, name).unwrap_or_else(|| group_and_experiment(name));
        let mut factors = BTreeMap::from([("group".to_string(), group)]);
        factors.extend(experiment.map(|e| ("experiment".to_string(), e)));
        factors
    };
    // Until the person has saved Your samples, its guesses follow the names
    // as they are now.
    let fresh = blots.saved_samples.is_empty();
    let said = &blots.saved_samples;
    let (mut rows, notes) = bench_samples::rows(said, &now, guess, bench_samples::LANES);
    for row in &mut rows {
        row.fields = lanes.get(&row.sample).copied().unwrap_or(0);
        row.usable_fields = row.fields;
    }
    blots.samples.rows = rows;
    blots.samples.checks = notes;
    if fresh {
        let groups: BTreeSet<&String> = blots
            .samples
            .rows
            .iter()
            .filter_map(|r| r.factors.get("group"))
            .collect();
        blots.samples.group_factor = (groups.len() > 1).then(|| "group".to_string());
        blots.samples.batch_factor = blots
            .samples
            .rows
            .iter()
            .any(|r| r.factors.contains_key("experiment"))
            .then(|| "experiment".to_string());
    }
}

/// An analysis from before answers were kept with their lanes: they are
/// taken as they stand, before a lane is named or found again. Lanes'
/// Confirm fills the step in too, with each sample in and in its name's
/// group: that is nothing the person said.
fn remember_older(blots: &mut GuidedBlots) {
    if !blots.saved_samples.is_empty() || blots.samples.unit.is_none() {
        return;
    }
    let mut guessed = GuidedBlots {
        membranes: blots.membranes.clone(),
        planned: blots.planned.clone(),
        ..GuidedBlots::default()
    };
    update_samples(&mut guessed);
    let said = |rows: &[ImageSample]| -> BTreeMap<String, (bool, BTreeMap<String, String>)> {
        let each = rows.iter();
        each.map(|r| (r.sample.clone(), (r.keep, r.factors.clone())))
            .collect()
    };
    if said(&guessed.samples.rows) != said(&blots.samples.rows) {
        blots.saved_samples = blots.bench_samples();
    }
}

fn write_sample_groups(project: &Path, blots: &mut GuidedBlots) -> Result<()> {
    let factors: BTreeSet<&String> = blots
        .samples
        .rows
        .iter()
        .flat_map(|r| r.factors.keys())
        .collect();
    let mut headers = vec!["sample", "lanes", "keep"];
    headers.extend(factors.iter().map(|f| f.as_str()));
    let rows = blots
        .samples
        .rows
        .iter()
        .map(|r| {
            let mut row = vec![r.sample.clone(), r.fields.to_string(), r.keep.to_string()];
            row.extend(
                factors
                    .iter()
                    .map(|f| r.factors.get(*f).cloned().unwrap_or_default()),
            );
            row
        })
        .collect();
    write_table(project, BLOTS_SAMPLE_GROUPS, &headers, rows)?;
    blots.samples.table = Some(ImageTable {
        file: BLOTS_SAMPLE_GROUPS.into(),
        sha256: guided::file_sha256(&project.join(BLOTS_SAMPLE_GROUPS))?,
    });
    Ok(())
}

// ---- The calls ---------------------------------------------------------------------

/// The pictures read from `data/` again, and what was worked out from
/// others put out of date.
fn refresh(project: &Path, analysis: &mut GuidedAnalysis) -> Result<()> {
    let another = files_now(project, &mut analysis.inputs);
    let (pictures, aside) = read_pictures(project, analysis)?;
    remember_older(blots_mut(analysis));
    let before = blots_mut(analysis).membranes.clone();
    let again = reread::taken_in(analysis, pictures, aside, &another);
    let blots = blots_mut(analysis);
    for membrane in again {
        let turn = blots.membranes.iter().find(|m| m.membrane == membrane);
        let turn = turn.map_or(0.0, |m| m.turn);
        let found = find_membrane_lanes(project, blots, membrane, None, None, turn);
        blots.membranes.retain(|m| m.membrane != membrane);
        // Continue on Your blots looks for them again, and says so when it
        // can't find them.
        blots.membranes.extend(found);
        blots.membranes.sort_by_key(|m| m.membrane);
    }
    if blots.membranes != before {
        blots.lane_checks = lane_checks(blots);
        write_lanes(project, blots)?;
        write_bands(project, blots)?;
    }
    turned_displays(project, blots)
}

/// Each picture's file as it is now; those that are others than before.
fn files_now(project: &Path, inputs: &mut [GuidedInput]) -> BTreeSet<String> {
    let mut another = BTreeSet::new();
    for input in inputs {
        let file = project.join(&input.file);
        // The reader says which it can't read.
        if input.role == GuidedInputRole::BlotPicture
            && let Ok(sha256) = guided::file_sha256(&file)
            && sha256 != input.sha256
        {
            another.insert(input.file.clone());
            input.sha256 = sha256;
            input.bytes = fs::metadata(&file).ok().map(|m| m.len());
        }
    }
    another
}

#[derive(Deserialize)]
struct DisplayReply {
    pictures: Vec<DisplayItem>,
}

#[derive(Deserialize)]
struct DisplayItem {
    id: String,
    display: HashMap<String, String>,
    display_scale: f64,
}

/// The pictures shown, turned as their membrane's Straighten… turns them
/// before the lanes are found (written once for each turn), so the lanes
/// and boxes drawn on them line up.
fn turned_displays(project: &Path, blots: &mut GuidedBlots) -> Result<()> {
    let turns: HashMap<u32, f64> = blots
        .membranes
        .iter()
        .map(|m| (m.membrane, m.turn))
        .collect();
    let mut wanted = Vec::new();
    for p in &mut blots.pictures {
        let turn = turns.get(&p.membrane).copied().unwrap_or(0.0);
        let key = p.sha256.get(..16).unwrap_or(&p.sha256).to_string();
        let base = if turn == 0.0 {
            key
        } else {
            format!("{key}-turn{turn}")
        };
        let (dark, saved) = (
            format!("{DISPLAY}/{base}-dark.png"),
            format!("{DISPLAY}/{base}-saved.png"),
        );
        if project.join(&dark).is_file() && project.join(&saved).is_file() {
            p.display = Some(dark);
            p.display_saved = Some(saved);
        } else {
            wanted.push(json!({
                "id": p.id,
                "path": project.join(&p.file),
                "page": p.page,
                "turn": turn,
                "display": project.join(DISPLAY).join(&base),
            }));
        }
    }
    if wanted.is_empty() {
        return Ok(());
    }
    let reply: DisplayReply = super::run(&json!({"action": "display", "pictures": wanted}))?;
    let relative = |path: Option<&String>| {
        path.and_then(|p| Path::new(p).strip_prefix(project).ok())
            .and_then(Path::to_str)
            .map(str::to_owned)
    };
    for item in reply.pictures {
        if let Some(p) = blots.pictures.iter_mut().find(|p| p.id == item.id) {
            p.display = relative(item.display.get("dark"));
            p.display_saved = relative(item.display.get("saved"));
            p.display_scale = item.display_scale;
        }
    }
    Ok(())
}

/// Lanes' line: "15 lanes: a marker, 9 samples and 5 steps of the
/// series"; the series counted on its own (phase 5), never as empty.
fn lanes_sentence(blots: &GuidedBlots) -> String {
    let lanes: Vec<&BlotLane> = blots.membranes.iter().flat_map(|m| &m.lanes).collect();
    let count = |holds: BlotLaneHolds| lanes.iter().filter(|l| l.holds == holds).count();
    let (samples_n, markers, series) = (
        count(BlotLaneHolds::Sample),
        count(BlotLaneHolds::Marker),
        count(BlotLaneHolds::Series),
    );
    let empty = lanes.len() - samples_n - markers - series;
    let mut parts = Vec::new();
    if markers > 0 {
        parts.push(if markers == 1 {
            "a marker".to_string()
        } else {
            format!("{markers} markers")
        });
    }
    parts.push(format!(
        "{samples_n} {}",
        if samples_n == 1 { "sample" } else { "samples" }
    ));
    if series > 0 {
        parts.push(format!(
            "{series} {} of the series",
            if series == 1 { "step" } else { "steps" }
        ));
    }
    if empty > 0 {
        parts.push(format!("{empty} empty"));
    }
    format!("{} lanes: {}", lanes.len(), and_list(&parts))
}

/// Your blots' Add Pictures…: the pictures in `folder` linked into
/// `data/` beside the others (a name already used goes under the folder's
/// own name), a picture already there by its SHA-256 skipped, then all of
/// them read again.
pub(crate) fn add_pictures(project: &Path, expected: u64, folder: &Path) -> Result<GuidedBlots> {
    let _guard = guided::record_lock(project)?;
    let mut analysis = read_analysis(project)?;
    revision(&analysis, expected)?;
    if project.join(sandhill_proto::LOADING_ORDER).is_file() {
        blots_mut(&mut analysis).planned = plan::read_loading_order(project);
    }
    let found = super::find(folder)?;
    let base = folder
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("more")
        .to_string();
    let mut known: BTreeSet<String> = analysis.inputs.iter().map(|i| i.sha256.clone()).collect();
    let mut added = 0;
    for picture in &found.pictures {
        let source = Path::new(&picture.source);
        let sha = guided::file_sha256(source)?;
        if !known.insert(sha.clone()) {
            continue;
        }
        let mut relative = picture.relative.clone();
        let mut n = 1;
        while fs::symlink_metadata(project.join("data").join(&relative)).is_ok() {
            n += 1;
            let under = if n == 2 {
                base.clone()
            } else {
                format!("{base}-{n}")
            };
            relative = format!("{under}/{}", picture.relative);
        }
        let link = project.join("data").join(&relative);
        if let Some(parent) = link.parent() {
            fs::create_dir_all(parent)?;
        }
        std::os::unix::fs::symlink(source, &link)
            .with_context(|| format!("cannot link {} into the analysis", source.display()))?;
        analysis.inputs.push(sandhill_proto::GuidedInput {
            role: sandhill_proto::GuidedInputRole::BlotPicture,
            file: format!("data/{relative}"),
            sha256: sha,
            source: picture.source.clone(),
            bytes: Some(picture.bytes),
            downloaded: None,
            sample: None,
        });
        let blots = blots_mut(&mut analysis);
        blots.sources.push(sandhill_proto::BlotCandidate {
            source: picture.source.clone(),
            relative,
            bytes: picture.bytes,
        });
        added += 1;
    }
    ensure!(
        added > 0,
        "No new pictures in {}: every picture there is already in this analysis, or none is a picture Sandhill reads.",
        folder.display()
    );
    let blots = blots_mut(&mut analysis);
    for aside in found.aside {
        if !blots.aside.iter().any(|a| a.file == aside.file) {
            blots.aside.push(aside);
        }
    }
    refresh(project, &mut analysis)?;
    let blots = blots_mut(&mut analysis);
    blots.picture_checks = picture_checks(blots);
    write_pictures(project, blots)?;
    let at = index(&analysis, GuidedStepId::Blots)?;
    if analysis.steps[at].status != GuidedStatus::NotRun {
        analysis.steps[at].status = GuidedStatus::OutOfDate;
        downstream(&mut analysis, at);
    }
    advance(project, analysis)
}

/// The membrane's lanes changed: its bands and total protein were
/// measured on the old ones, so they go until Find the Bands Again; when
/// the lanes are new (found again, or one added or taken away) the hand
/// fixes go too, as each names a lane by its place. The bands asked for
/// stay: their lane is only where the search starts.
pub(super) fn lanes_changed(blots: &mut GuidedBlots, membrane: u32, new_lanes: bool) {
    let on: BTreeSet<String> = blots
        .pictures
        .iter()
        .filter(|p| p.membrane == membrane)
        .map(|p| p.id.clone())
        .collect();
    blots.bands.retain(|b| !on.contains(&b.picture));
    blots.totals.retain(|t| !on.contains(&t.picture));
    if new_lanes {
        blots.fixes.retain(|f| !on.contains(&f.picture));
    }
    blots.band_checks = band_checks(blots);
}

/// Lanes for every membrane that has none yet.
fn lanes_where_missing(project: &Path, blots: &mut GuidedBlots) -> Result<()> {
    let membranes: BTreeSet<u32> = blots
        .pictures
        .iter()
        .filter(|p| measured(blots, p))
        .map(|p| p.membrane)
        .collect();
    blots.membranes.retain(|m| membranes.contains(&m.membrane));
    for m in membranes {
        if blots.membranes.iter().any(|x| x.membrane == m) {
            continue;
        }
        let found = find_membrane_lanes(project, blots, m, None, None, 0.0)?;
        blots.membranes.push(found);
    }
    blots.membranes.sort_by_key(|m| m.membrane);
    Ok(())
}

/// Read Again: the pictures read from `data/`, with the person's changes.
pub(crate) fn read_project(project: &Path) -> Result<GuidedBlots> {
    let _guard = guided::record_lock(project)?;
    let mut analysis = read_analysis(project)?;
    if project.join(sandhill_proto::LOADING_ORDER).is_file() {
        blots_mut(&mut analysis).planned = plan::read_loading_order(project);
    }
    refresh(project, &mut analysis)?;
    let blots = blots_mut(&mut analysis);
    blots.picture_checks = picture_checks(blots);
    write_pictures(project, blots)?;
    let at = index(&analysis, GuidedStepId::Blots)?;
    let step = &mut analysis.steps[at];
    step.outputs = vec![BLOTS_PICTURES.into()];
    advance(project, analysis)
}

/// Your blots: what each picture shows, the only-picture tick, the
/// antibodies; Continue finds the lanes of each membrane.
pub(crate) fn save_blots(
    project: &Path,
    expected: u64,
    mut edits: BlotEdits,
    confirm: bool,
) -> Result<GuidedBlots> {
    let _guard = guided::record_lock(project)?;
    let mut analysis = read_analysis(project)?;
    revision(&analysis, expected)?;
    let at = index(&analysis, GuidedStepId::Blots)?;
    let blots = blots_mut(&mut analysis);
    remember_older(blots);
    proteins::remember(blots, &mut edits);
    let changed = blots.edits != edits;
    blots.edits = edits;
    apply(blots);
    proteins::follow(blots);
    if confirm {
        ensure!(
            blots.pictures.iter().any(|p| measured(blots, p)),
            "No picture is measured: tick \"This is the only picture I have\", or say what a picture shows."
        );
        lanes_where_missing(project, blots)?;
        // Lanes named from the loading order bring their samples' groups
        // with them (phase 5's real run showed "–" until Lanes was
        // confirmed).
        update_samples(blots);
        blots.lane_checks = lane_checks(blots);
        write_lanes(project, blots)?;
    }
    blots.picture_checks = picture_checks(blots);
    write_pictures(project, blots)?;
    let warned = blots
        .picture_checks
        .iter()
        .any(|c| c.outcome == GuidedOutcome::Warning);
    let summary = picture_summary(blots);
    let step = &mut analysis.steps[at];
    step.outputs = vec![BLOTS_PICTURES.into()];
    step.checks = analysis
        .blots
        .as_ref()
        .map(|b| b.picture_checks.clone())
        .unwrap_or_default();
    step.sentence = Some(summary);
    if confirm {
        step.status = if warned {
            GuidedStatus::Warning
        } else {
            GuidedStatus::Done
        };
        downstream(&mut analysis, at);
    } else if changed && step.status != GuidedStatus::NotRun {
        step.status = GuidedStatus::OutOfDate;
        downstream(&mut analysis, at);
    }
    advance(project, analysis)
}

/// "4 pictures of 1 membrane, 16-bit".
pub(crate) fn picture_summary(blots: &GuidedBlots) -> String {
    let used: Vec<&BlotPicture> = blots
        .pictures
        .iter()
        .filter(|p| measured(blots, p))
        .collect();
    let membranes: BTreeSet<u32> = used.iter().map(|p| p.membrane).collect();
    let depth: BTreeSet<String> = used
        .iter()
        .map(|p| {
            if p.float {
                "floating-point".to_string()
            } else {
                format!("{}-bit", p.stored_bits)
            }
        })
        .collect();
    format!(
        "{} {} of {} {}, {}",
        used.len(),
        if used.len() == 1 {
            "picture"
        } else {
            "pictures"
        },
        membranes.len(),
        if membranes.len() == 1 {
            "membrane"
        } else {
            "membranes"
        },
        and_list(&depth.into_iter().collect::<Vec<_>>())
    )
}

/// Lanes: Find the Lanes Again, "How many lanes?" or Straighten….
pub(crate) fn find_lanes(
    project: &Path,
    expected: u64,
    membrane: u32,
    count: Option<u32>,
    ends: Option<(f64, f64)>,
    turn: Option<f64>,
) -> Result<GuidedBlots> {
    let _guard = guided::record_lock(project)?;
    let mut analysis = read_analysis(project)?;
    revision(&analysis, expected)?;
    ensure!(
        done(&analysis, GuidedStepId::Blots),
        "Continue Your blots first."
    );
    let at = index(&analysis, GuidedStepId::Lanes)?;
    let blots = blots_mut(&mut analysis);
    remember_older(blots);
    let turn = turn.unwrap_or_else(|| {
        blots
            .membranes
            .iter()
            .find(|m| m.membrane == membrane)
            .map_or(0.0, |m| m.turn)
    });
    ensure!(
        turn.abs() <= 20.0,
        "Turn the picture by at most 20 degrees."
    );
    let found = find_membrane_lanes(project, blots, membrane, count, ends, turn)?;
    blots.membranes.retain(|m| m.membrane != membrane);
    blots.membranes.push(found);
    blots.membranes.sort_by_key(|m| m.membrane);
    turned_displays(project, blots)?;
    lanes_changed(blots, membrane, true);
    write_bands(project, blots)?;
    update_samples(blots);
    blots.lane_checks = lane_checks(blots);
    write_lanes(project, blots)?;
    let step = &mut analysis.steps[at];
    if step.status != GuidedStatus::NotRun {
        step.status = GuidedStatus::OutOfDate;
        downstream(&mut analysis, at);
    }
    advance(project, analysis)
}

/// Lanes: the edges moved by hand, what each lane holds, the marker's
/// sizes; Confirm.
pub(crate) fn save_lanes(
    project: &Path,
    expected: u64,
    membrane: u32,
    lanes: Vec<BlotLane>,
    marker_sizes: Vec<f64>,
    confirm: bool,
) -> Result<GuidedBlots> {
    let _guard = guided::record_lock(project)?;
    let mut analysis = read_analysis(project)?;
    revision(&analysis, expected)?;
    ensure!(
        done(&analysis, GuidedStepId::Blots),
        "Continue Your blots first."
    );
    let at = index(&analysis, GuidedStepId::Lanes)?;
    ensure!(!lanes.is_empty(), "Keep at least one lane.");
    for (i, l) in lanes.iter().enumerate() {
        ensure!(
            l.right > l.left,
            "Lane {}'s right edge must be right of its left edge.",
            i + 1
        );
        if let Some(next) = lanes.get(i + 1) {
            ensure!(
                next.left >= l.left,
                "The lanes must run from left to right."
            );
        }
    }
    ensure!(
        marker_sizes.iter().all(|s| *s > 0.0) && marker_sizes.windows(2).all(|w| w[0] > w[1]),
        "Type the marker's sizes from the top, largest first."
    );
    let blots = blots_mut(&mut analysis);
    remember_older(blots);
    let m = blots
        .membranes
        .iter_mut()
        .find(|m| m.membrane == membrane)
        .context("No such membrane.")?;
    let counted = m.lanes.len() != lanes.len();
    let moved = counted
        || m.lanes
            .iter()
            .zip(&lanes)
            .any(|(a, b)| (a.left - b.left).abs() > 0.5 || (a.right - b.right).abs() > 0.5);
    // The bands were measured on these lanes: an edge or what a lane holds
    // changed (a name alone doesn't).
    let measured_on = counted
        || m.lanes
            .iter()
            .zip(&lanes)
            .any(|(a, b)| a.left != b.left || a.right != b.right || a.holds != b.holds);
    let changed = m.lanes != lanes || m.marker_sizes != marker_sizes;
    if moved {
        m.by_hand = true;
    }
    m.lanes = lanes;
    m.marker_sizes = marker_sizes;
    if confirm {
        ensure!(
            !m.lanes
                .iter()
                .any(|l| l.holds == BlotLaneHolds::Sample && l.sample.trim().is_empty()),
            "Name the sample in every lane that holds one, or say it holds nothing."
        );
        m.confirmed = true;
    } else if changed {
        m.confirmed = false;
    }
    if measured_on {
        lanes_changed(blots, membrane, counted);
        write_bands(project, blots)?;
    }
    update_samples(blots);
    blots.lane_checks = lane_checks(blots);
    write_lanes(project, blots)?;
    let all = blots.membranes.iter().all(|m| m.confirmed);
    let sentence = lanes_sentence(blots);
    let checks = blots.lane_checks.clone();
    let step = &mut analysis.steps[at];
    step.outputs = vec![BLOTS_LANES.into()];
    step.checks = checks.clone();
    step.sentence = Some(sentence);
    if confirm && all {
        step.status = if checks.iter().any(|c| c.outcome == GuidedOutcome::Warning) {
            GuidedStatus::Warning
        } else {
            GuidedStatus::Done
        };
        downstream(&mut analysis, at);
        let samples = index(&analysis, GuidedStepId::Samples)?;
        let blots = blots_mut(&mut analysis);
        if blots.samples.unit.is_none() {
            blots.samples.unit = Some(ImageSampleUnit::IndependentExperiment);
        }
        // Samples that aren't as the person left them wait for the person.
        if blots.samples.checks.is_empty() {
            settle_samples(project, &mut analysis, samples)?;
        }
    } else if changed && step.status != GuidedStatus::NotRun {
        step.status = GuidedStatus::OutOfDate;
        downstream(&mut analysis, at);
    }
    advance(project, analysis)
}

/// Your samples.
pub(crate) fn save_samples(
    project: &Path,
    expected: u64,
    mut samples: ImageSamples,
) -> Result<GuidedBlots> {
    let _guard = guided::record_lock(project)?;
    let mut analysis = read_analysis(project)?;
    revision(&analysis, expected)?;
    ensure!(
        done(&analysis, GuidedStepId::Lanes),
        "Confirm the lanes first."
    );
    let at = index(&analysis, GuidedStepId::Samples)?;
    let blots = analysis.blots.as_mut().expect("read Western blot analysis");
    let wanted: BTreeSet<&String> = blots.samples.rows.iter().map(|r| &r.sample).collect();
    let supplied: BTreeSet<&String> = samples.rows.iter().map(|r| &r.sample).collect();
    ensure!(
        wanted == supplied && supplied.len() == samples.rows.len(),
        "Use one row for each sample."
    );
    ensure!(samples.unit.is_some(), "Choose what one sample is.");
    samples.table = None;
    blots.samples = samples;
    let now = blots.bench_samples();
    if let Some(colours) = analysis.figure_colours.as_mut() {
        (blots.coloured).follow(&blots.saved_samples, &now, colours);
    }
    blots.saved_samples = remembered(&blots.saved_samples, now);
    settle_samples(project, &mut analysis, at)?;
    advance(project, analysis)
}

/// Your samples written and done: from Your samples, or from Lanes'
/// "Confirm the Lanes and Samples", where one experiment is one sample
/// until the person says otherwise.
fn settle_samples(project: &Path, analysis: &mut GuidedAnalysis, at: usize) -> Result<()> {
    let blots = blots_mut(analysis);
    update_samples(blots);
    write_sample_groups(project, blots)?;
    let kept = blots.samples.rows.iter().filter(|r| r.keep).count();
    let groups: BTreeSet<&String> = blots
        .samples
        .rows
        .iter()
        .filter(|r| r.keep)
        .filter_map(|r| r.factors.get("group"))
        .collect();
    let experiments: BTreeSet<&String> = blots
        .samples
        .rows
        .iter()
        .filter(|r| r.keep)
        .filter_map(|r| r.factors.get("experiment"))
        .collect();
    let left_out: Vec<GuidedLeftOut> = blots
        .samples
        .rows
        .iter()
        .filter(|r| !r.keep)
        .map(|r| GuidedLeftOut {
            sample: r.sample.clone(),
            reason: "Left out in Your samples.".into(),
        })
        .collect();
    let mut sentence = format!(
        "{} {}",
        groups.len(),
        if groups.len() == 1 { "group" } else { "groups" }
    );
    if !experiments.is_empty() {
        sentence.push_str(&format!(
            ", {} {}",
            experiments.len(),
            if experiments.len() == 1 {
                "experiment"
            } else {
                "experiments"
            }
        ));
    } else {
        sentence = format!("{kept} samples, {sentence}");
    }
    let step = &mut analysis.steps[at];
    step.outputs = vec![BLOTS_SAMPLE_GROUPS.into()];
    step.sentence = Some(sentence);
    step.left_out = left_out;
    step.status = GuidedStatus::Done;
    downstream(analysis, at);
    Ok(())
}

/// A band's size in kDa from the marker's bands, the sizes typed top to
/// bottom: log-linear between the marker's bands, and along the end
/// stretches beyond them.
fn kda(rows: &[f64], sizes: &[f64], row: f64) -> Option<f64> {
    let n = rows.len().min(sizes.len());
    if n < 2 {
        return None;
    }
    let mut pairs: Vec<(f64, f64)> = rows[..n]
        .iter()
        .copied()
        .zip(sizes[..n].iter().map(|s| s.log10()))
        .collect();
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let i = pairs
        .windows(2)
        .position(|w| row <= w[1].0)
        .unwrap_or(n - 2);
    let (a, b) = (pairs[i], pairs[i + 1]);
    if b.0 == a.0 {
        return None;
    }
    let t = (row - a.0) / (b.0 - a.0);
    Some(10f64.powf(a.1 + t * (b.1 - a.1)))
}

/// Bands: the bands asked for, measured in every sample lane of their
/// picture, with the hand fixes and the background chosen; Continue.
pub(crate) fn measure_bands(
    project: &Path,
    expected: u64,
    asks: Vec<BlotAsk>,
    fixes: Vec<BlotFix>,
    background: BlotBackground,
    confirm: bool,
) -> Result<GuidedBlots> {
    let _guard = guided::record_lock(project)?;
    let mut analysis = read_analysis(project)?;
    revision(&analysis, expected)?;
    ensure!(
        done(&analysis, GuidedStepId::Samples),
        "Save Your samples first."
    );
    let at = index(&analysis, GuidedStepId::Bands)?;
    let blots = blots_mut(&mut analysis);
    for a in &asks {
        ensure!(
            blots
                .pictures
                .iter()
                .any(|p| p.id == a.picture && measured(blots, p)),
            "No measured picture {}.",
            a.picture
        );
    }
    for f in &fixes {
        ensure!(f.bottom > f.top, "A band's box must run down the picture.");
    }
    let mut bands = Vec::new();
    let mut totals = Vec::new();
    let mut profiles = serde_json::Map::new();
    let mut radius: Option<f64> = None;
    let scratch = tempfile::tempdir()?;
    for m in blots.membranes.clone() {
        let pictures: Vec<&BlotPicture> = blots
            .pictures
            .iter()
            .filter(|p| p.membrane == m.membrane && measured(blots, p))
            .collect();
        if pictures.is_empty() {
            continue;
        }
        let items: Vec<Value> = pictures
            .iter()
            .map(|p| {
                json!({"id": p.id, "path": project.join(&p.file), "page": p.page,
                       "total": p.role == BlotRole::LoadingTotal})
            })
            .collect();
        let lanes: Vec<Value> = m
            .lanes
            .iter()
            .map(|l| {
                json!({"left": l.left, "right": l.right, "holds": match l.holds {
                    BlotLaneHolds::Sample => "sample",
                    BlotLaneHolds::Marker => "marker",
                    BlotLaneHolds::Empty => "empty",
                    BlotLaneHolds::NotUsed => "not-used",
                    BlotLaneHolds::Series => "series",
                }})
            })
            .collect();
        let ids: BTreeSet<&str> = pictures.iter().map(|p| p.id.as_str()).collect();
        let profile_file = scratch.path().join(format!("membrane-{}.json", m.membrane));
        let request = json!({
            "action": "bands",
            "pictures": items,
            "lanes": lanes,
            "slant": m.slant,
            "turn": m.turn,
            "asks": asks.iter().filter(|a| ids.contains(a.picture.as_str())).collect::<Vec<_>>(),
            "fixes": fixes.iter().filter(|f| ids.contains(f.picture.as_str())).collect::<Vec<_>>(),
            "background": match background { BlotBackground::UnderProfile => "profile", BlotBackground::AroundBox => "box" },
            "profiles": profile_file,
        });
        let reply: BandsReply = super::run(&request)?;
        for b in reply.bands {
            bands.push(BlotBand {
                kda: kda(&m.marker_rows, &m.marker_sizes, b.peak),
                picture: b.picture,
                band: b.band,
                lane: b.lane,
                top: b.top,
                bottom: b.bottom,
                peak: b.peak,
                volume: b.volume,
                raw: b.raw,
                background: b.background,
                pixels: b.pixels,
                saturated: b.saturated,
                faint: b.faint,
                below_noise: b.below_noise,
                below_tenth: b.below_tenth,
                fixed: b.fixed,
                joined_above: b.joined_above,
                joined_below: b.joined_below,
            });
        }
        totals.extend(reply.totals.into_iter().map(|t| BlotTotal {
            picture: t.picture,
            lane: t.lane,
            volume: t.volume,
        }));
        if let Ok(text) = fs::read_to_string(&profile_file)
            && let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&text)
        {
            for (picture, lanes) in map {
                if let Some(r) = lanes
                    .as_object()
                    .and_then(|l| l.values().next())
                    .and_then(|l| l["radius"].as_f64())
                {
                    radius = Some(radius.map_or(r, |x: f64| x.max(r)));
                }
                profiles.insert(picture, lanes);
            }
        }
    }
    let path = project.join(BLOTS_PROFILES);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    crate::files::write_atomic(
        &path,
        serde_json::to_string(&Value::Object(profiles))?.as_bytes(),
    )?;
    let changed = blots.asks != asks || blots.fixes != fixes || blots.background != background;
    blots.asks = asks;
    blots.fixes = fixes;
    blots.background = background;
    blots.bands = bands;
    blots.totals = totals;
    blots.radius = radius;
    blots.band_checks = band_checks(blots);
    write_bands(project, blots)?;
    let checks = blots.band_checks.clone();
    let proteins: BTreeSet<String> = blots
        .pictures
        .iter()
        .filter(|p| p.role != BlotRole::LoadingTotal)
        .flat_map(|p| sandhill_proto::blot_band_names(blots, &p.id))
        .map(|(_, name)| name)
        .collect();
    let total = blots
        .pictures
        .iter()
        .any(|p| measured(blots, p) && p.role == BlotRole::LoadingTotal);
    let warnings = checks
        .iter()
        .filter(|c| c.outcome == GuidedOutcome::Warning)
        .count();
    let mut sentence = format!(
        "{} {}{}",
        proteins.len(),
        if proteins.len() == 1 {
            "protein"
        } else {
            "proteins"
        },
        if total { " and total protein" } else { "" }
    );
    if warnings > 0 {
        sentence.push_str(&format!(
            ", {warnings} {}",
            if warnings == 1 { "warning" } else { "warnings" }
        ));
    }
    let step = &mut analysis.steps[at];
    step.outputs = vec![BLOTS_BANDS.into(), BLOTS_LANES.into()];
    step.checks = checks.clone();
    step.sentence = Some(sentence);
    if confirm {
        ensure!(
            analysis.blots.as_ref().is_some_and(|b| !b.bands.is_empty()),
            "Click a band to measure first."
        );
        let step = &mut analysis.steps[at];
        step.status = if warnings > 0 {
            GuidedStatus::Warning
        } else {
            GuidedStatus::Done
        };
        downstream(&mut analysis, at);
    } else if changed && analysis.steps[at].status != GuidedStatus::NotRun {
        analysis.steps[at].status = GuidedStatus::OutOfDate;
        downstream(&mut analysis, at);
    }
    advance(project, analysis)
}

/// One lane's profile for the Bands chart.
pub(crate) fn read_profile(project: &Path, picture: &str, lane: u32) -> Result<BlotProfile> {
    let text =
        fs::read_to_string(project.join(BLOTS_PROFILES)).context("Measure the bands first.")?;
    let all: Value = serde_json::from_str(&text)?;
    let entry = &all[picture][lane.to_string()];
    ensure!(entry.is_object(), "No profile for that lane.");
    Ok(BlotProfile {
        profile: serde_json::from_value(entry["profile"].clone())?,
        background: serde_json::from_value(entry["background"].clone())?,
        step: entry["step"].as_u64().unwrap_or(1) as u32,
        radius: entry["radius"].as_f64().unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bands_size_comes_from_the_marker() {
        let rows = [100.0, 200.0, 300.0];
        let sizes = [100.0, 50.0, 25.0];
        assert!((kda(&rows, &sizes, 200.0).unwrap() - 50.0).abs() < 1e-9);
        assert!((kda(&rows, &sizes, 150.0).unwrap() - 70.710678).abs() < 1e-5);
        assert!((kda(&rows, &sizes, 400.0).unwrap() - 12.5).abs() < 1e-9);
        assert!(kda(&rows[..1], &sizes, 150.0).is_none());
    }

    /// Phase 5: a picture without the marker lane (Starost's ChemiDoc
    /// blots) is still named from its loading order, and one empty lane
    /// "holds nothing and isn't measured".
    #[test]
    fn lanes_named_from_the_plan_without_the_marker_say_so() {
        let lane = |holds, sample: &str| BlotLane {
            left: 0.0,
            right: 1.0,
            holds,
            sample: sample.into(),
            load_ug: None,
        };
        let planned = |lane: u32, holds, sample: &str| sandhill_proto::PlannedLane {
            gel: 1,
            lane,
            holds,
            sample: sample.into(),
            group: String::new(),
            experiment: None,
            load_ug: None,
        };
        use sandhill_proto::PlannedHolds as H;
        let blots = GuidedBlots {
            membranes: vec![
                BlotMembrane {
                    membrane: 1,
                    lanes: vec![
                        lane(BlotLaneHolds::Sample, "Veh_1"),
                        lane(BlotLaneHolds::Sample, "R1881_1"),
                    ],
                    found: 2,
                    confirmed: true,
                    ..BlotMembrane::default()
                },
                BlotMembrane {
                    membrane: 2,
                    lanes: vec![
                        lane(BlotLaneHolds::Sample, "Veh_2"),
                        lane(BlotLaneHolds::Empty, ""),
                    ],
                    found: 2,
                    confirmed: true,
                    ..BlotMembrane::default()
                },
            ],
            planned: vec![
                planned(1, H::Marker, ""),
                planned(2, H::Sample, "Veh_1"),
                planned(3, H::Sample, "R1881_1"),
                planned(4, H::Empty, ""),
            ],
            ..GuidedBlots::default()
        };
        let texts: Vec<String> = lane_checks(&blots).into_iter().map(|c| c.text).collect();
        assert!(
            texts.iter().any(|t| t == "Membrane 1: 2 lanes found: the loading order's 2 samples. The marker isn’t on this picture, so lane 1 is the first sample."),
            "{texts:?}"
        );
        assert!(
            texts
                .iter()
                .any(|t| t == "Membrane 2: Lane 2 holds nothing and isn't measured."),
            "{texts:?}"
        );
    }

    /// The real run (Pillai-Kastoori's series): seven series lanes were
    /// said to be empty.
    #[test]
    fn the_lanes_line_counts_the_series_on_its_own() {
        let lane = |holds| BlotLane {
            holds,
            ..BlotLane::default()
        };
        let mut lanes = vec![lane(BlotLaneHolds::Marker), lane(BlotLaneHolds::Empty)];
        lanes.extend((0..7).map(|_| lane(BlotLaneHolds::Series)));
        let blots = GuidedBlots {
            membranes: vec![BlotMembrane {
                membrane: 1,
                lanes,
                ..BlotMembrane::default()
            }],
            ..GuidedBlots::default()
        };
        assert_eq!(
            lanes_sentence(&blots),
            "9 lanes: a marker, 0 samples, 7 steps of the series and 1 empty"
        );
    }

    #[test]
    fn lanes_are_said_as_a_run_or_a_list() {
        assert_eq!(lanes_words(&[4, 5, 6]), "lanes 5 to 7");
        assert_eq!(lanes_words(&[1, 3]), "lanes 2 and 4");
        assert_eq!(lanes_words(&[0]), "lane 1");
    }

    /// A band in each of `n` lanes, joined below in those `joined` says,
    /// faint in those `faint` says.
    fn lanes_of(n: u32, joined: &[u32], faint: &[u32]) -> Vec<BlotBand> {
        (0..n)
            .map(|lane| {
                serde_json::from_value(serde_json::json!({
                    "picture": "data/blot1_AR.tif", "band": 0, "lane": lane,
                    "top": 140.0, "bottom": 160.0, "peak": 150.0,
                    "volume": 1000.0, "raw": 1200.0, "background": 200.0,
                    "pixels": 400, "saturated": 0,
                    "faint": faint.contains(&lane),
                    "joined_below": joined.contains(&lane),
                }))
                .unwrap()
            })
            .collect()
    }

    #[test]
    fn a_second_peak_in_most_lanes_is_said_with_how_many() {
        let said = |n, joined: &[u32], faint: &[u32]| {
            let bands = lanes_of(n, joined, faint);
            let of: Vec<&BlotBand> = bands.iter().collect();
            joined_lanes(&of.iter().collect::<Vec<_>>())
        };
        assert_eq!(
            said(5, &[0, 1, 2, 3, 4], &[]).as_deref(),
            Some("in every lane a second peak sits just below the box")
        );
        assert_eq!(
            said(5, &[0, 2, 4], &[]).as_deref(),
            Some("in 3 of the 5 lanes a second peak sits just below the box")
        );
        assert_eq!(said(5, &[0, 2], &[]), None, "two of five isn't most");
        assert_eq!(said(4, &[0, 1], &[]), None, "half isn't more than half");
        assert_eq!(
            said(5, &[1, 2, 3, 4], &[0]).as_deref(),
            Some("in every lane that isn't faint a second peak sits just below the box")
        );
        assert_eq!(
            said(6, &[1, 2, 3], &[0]).as_deref(),
            Some("in 3 of the 5 lanes that aren't faint a second peak sits just below the box")
        );
        assert_eq!(said(2, &[1], &[0]), None, "one lane that isn't faint");
    }

    #[test]
    fn a_sample_name_gives_its_group_and_experiment() {
        assert_eq!(
            group_and_experiment("Veh_1"),
            ("Veh".into(), Some("1".into()))
        );
        assert_eq!(
            group_and_experiment("R1881-rep2"),
            ("R1881".into(), Some("2".into()))
        );
        assert_eq!(group_and_experiment("Control"), ("Control".into(), None));
    }
}
