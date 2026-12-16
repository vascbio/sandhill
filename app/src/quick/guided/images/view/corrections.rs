//! Image quality's phase 3 parts (drawn as `q3-page`, `q3-flat`,
//! `q3-flat-own`, `q3-bleed`, `q3-fixed`, `q3-regions`; questions 534 to
//! 536 and 540): Correct All Fields the Same Way, one flat-field per
//! channel estimated from the fields (the lab's own pictures under
//! Change…); bleed-through from the single-stained controls, offered, off
//! at first, its share shown on the control and suggested above 5%; and
//! the Regions box, where parts of the tissue are named before anything
//! is measured.

use std::collections::BTreeMap;

use nsh_core::prelude::*;
use sandhill_proto::{
    GuidedStatus, GuidedStepId, ImageCalibration, ImageChannelUse, ImageCheck, ImageCheckStatus,
    ImageRole,
};

use super::super::area_facts::{self, Calibration};
use super::super::areas::Correction;
use super::super::words;
use super::lines::pct;
use super::{Actions, Mark, Page, WIDE, cell, mark_line, muted, number_cell, swatch};
use crate::look;
use crate::quick::guided::reads::view::{ok_line, scrolling_table, table_box, table_row};
use crate::quick::guided::view::{bold, column, row, t};
use crate::quick::view::{gp, line, pill, small_button};
use crate::welcome::widgets::Kind;

/// The corrections asked for so far.
pub fn calibration(page: &Page) -> Option<Calibration> {
    area_facts::calibration(page.analysis)
}

/// How many corrections are on (the drawings' "corrections" tile).
pub fn corrections_on(page: &Page) -> usize {
    calibration(page).map_or(0, |c| {
        usize::from(c.settings.flat_field) + usize::from(c.settings.unmix)
    })
}

/// The settings now, with one change.
fn with(page: &Page, f: impl FnOnce(&mut ImageCalibration)) -> ImageCalibration {
    let mut s = calibration(page).map(|c| c.settings).unwrap_or_default();
    // The controls as chosen on the bleed-through card.
    for (field, channel) in &page.g.areas.stains {
        s.single_stains.insert(field.clone(), *channel);
    }
    s.single_stains.retain(|field, _| {
        page.imaging
            .fields
            .iter()
            .any(|f| f.id == *field && f.role == ImageRole::SingleStained && f.exclusion.is_none())
    });
    f(&mut s);
    s
}

/// What a card's button sends: `flat` (Correct All Fields, with the lab's
/// own pictures when chosen), `bleed` (Measure) or `unmix` (Correct
/// Bleed-Through). The check aid's `images-calibrate` sends the same.
pub fn card_settings(page: &Page, what: &str) -> Option<ImageCalibration> {
    match what {
        "flat" => {
            let refs = if page.g.areas.own_flat {
                references(page)
            } else {
                BTreeMap::new()
            };
            Some(with(page, move |s| {
                s.flat_field = true;
                s.flat_references = refs;
            }))
        }
        "bleed" => {
            let stains = stains(page);
            Some(with(page, |s| {
                for (f, c) in &stains {
                    if let Some(c) = c {
                        s.single_stains.insert(f.clone(), *c);
                    }
                }
                s.unmix = false;
            }))
        }
        "unmix" => Some(with(page, |s| s.unmix = true)),
        _ => None,
    }
}

/// The regions (field, ID) whose latest change came from QuPath: QuPath's
/// own object IDs are kept for the round trip, so the record's fixes say
/// which these are.
fn qupath_regions(page: &Page) -> std::collections::BTreeSet<(String, String)> {
    let mut last = BTreeMap::new();
    for fix in area_facts::qupath_region_fixes(page.analysis) {
        let after = &fix["after"];
        let region = if after.is_null() {
            &fix["before"]
        } else {
            after
        };
        if let (Some(field), Some(id)) = (region["field"].as_str(), region["id"].as_str()) {
            let from_qupath = !after.is_null() && fix["source"] == "in QuPath";
            last.insert((field.to_string(), id.to_string()), from_qupath);
        }
    }
    last.into_iter()
        .filter(|(_, q)| *q)
        .map(|(k, _)| k)
        .collect()
}

/// Where one name's regions came from, as drawn: "QuPath: Tumor",
/// "QuPath: Ignore*; 1 drawn", "Drawn in Sandhill" or "The rest of the
/// tissue".
fn region_source(
    of: &[&sandhill_proto::ImageRegion],
    from_qupath: &std::collections::BTreeSet<(String, String)>,
) -> String {
    let mut names: Vec<&str> = Vec::new();
    let (mut drawn, mut rest) = (0, 0);
    for r in of {
        if from_qupath.contains(&(r.field.clone(), r.id.clone())) {
            if !names.contains(&r.name.as_str()) {
                names.push(&r.name);
            }
        } else if r.polygons.is_empty() {
            rest += 1;
        } else {
            drawn += 1;
        }
    }
    let mut parts = Vec::new();
    if !names.is_empty() {
        parts.push(format!("QuPath: {}", names.join(", ")));
    }
    match (parts.is_empty(), drawn, rest) {
        (true, _, 0) => return "Drawn in Sandhill".into(),
        (true, 0, _) => return "The rest of the tissue".into(),
        _ => {}
    }
    if drawn > 0 {
        parts.push(format!("{drawn} drawn"));
    }
    if rest > 0 {
        parts.push(format!("the rest of the tissue in {rest}"));
    }
    parts.join("; ")
}

/// The sample fields corrected (all of them, every field the same way).
fn sample_fields(page: &Page) -> usize {
    page.imaging
        .fields
        .iter()
        .filter(|f| f.exclusion.is_none() && !f.display_only)
        .count()
}

/// The single-stained control fields in use.
fn controls<'a>(page: &Page<'a>) -> Vec<&'a sandhill_proto::ImageField> {
    page.imaging
        .fields
        .iter()
        .filter(|f| f.role == ImageRole::SingleStained && f.exclusion.is_none())
        .collect()
}

fn key(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

/// The marker a single-stained control carries, guessed from its sample's
/// name ("CD31_only" carries CD31; "SMA_only" carries αSMA).
pub fn stain_guess(page: &Page, sample: &str) -> Option<u32> {
    let s = key(sample);
    page.imaging
        .channel_map
        .iter()
        .enumerate()
        .filter(|(_, m)| m.use_as == ImageChannelUse::Marker)
        .filter_map(|(i, m)| {
            let k = key(&m.marker);
            let short = m
                .marker
                .trim()
                .strip_prefix('α')
                .map(key)
                .filter(|k| !k.is_empty());
            (!k.is_empty() && s.contains(&k) || short.is_some_and(|k| s.contains(&k)))
                .then_some((i as u32, k.len()))
        })
        .max_by_key(|(_, len)| *len)
        .map(|(i, _)| i)
}

/// Each control field's stained marker: chosen on the card, saved, or
/// guessed from its name.
pub fn stains(page: &Page) -> BTreeMap<String, Option<u32>> {
    let saved = calibration(page)
        .map(|c| c.settings.single_stains)
        .unwrap_or_default();
    controls(page)
        .into_iter()
        .map(|f| {
            let c = page
                .g
                .areas
                .stains
                .get(&f.id)
                .or(saved.get(&f.id))
                .copied()
                .or_else(|| stain_guess(page, &f.sample));
            (f.id.clone(), c)
        })
        .collect()
}

fn label(page: &Page, channel: u32) -> String {
    page.imaging
        .channel_map
        .get(channel as usize)
        .map(|m| m.marker.trim().to_string())
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| format!("Channel {}", channel + 1))
}

fn colour(page: &Page, channel: u32) -> AdaptiveColor {
    let ix = channel as usize;
    let chosen = page
        .imaging
        .channel_map
        .get(ix)
        .and_then(|m| m.colour.clone());
    let ch = page.imaging.fields.first().and_then(|f| f.channels.get(ix));
    super::data_colour(&super::channel_colour(ch, chosen.as_deref(), ix))
        .unwrap_or_else(|| look::both(0x9a9a9a, 0x9a9a9a))
}

/// A row as it shows once corrected: uneven light and bleed-through say
/// what was done (the drawings' `unevenDone` and `bleedDone`).
pub fn shown(page: &Page, check: &ImageCheck) -> ImageCheck {
    let mut c = check.clone();
    if let Some(offer) = bleed_offer(page, check) {
        c.status = ImageCheckStatus::Note;
        c.text = offer;
    }
    let Some(cal) = calibration(page) else {
        return c;
    };
    match check.id.as_str() {
        "uneven_light" if cal.settings.flat_field => {
            c.status = ImageCheckStatus::Passed;
            c.text = format!(
                "Corrected: every field divided by its channel’s flat-field, estimated from all {} fields.",
                count(sample_fields(page))
            );
        }
        "single_stained_bleed" if cal.settings.unmix => {
            c.status = ImageCheckStatus::Passed;
            let pairs: Vec<String> = cal
                .model
                .pairs
                .iter()
                .filter(|p| p.suggested())
                .map(|p| {
                    format!(
                        "{} of each pixel’s {} brightness taken out of its {} channel",
                        pct(p.fraction.unwrap_or_default()),
                        p.markers.first().cloned().unwrap_or_default(),
                        p.markers.get(1).cloned().unwrap_or_default()
                    )
                })
                .collect();
            c.text = if pairs.is_empty() {
                "Corrected in every field, from the single-stained controls.".into()
            } else {
                format!(
                    "Corrected: {} in every field, from the single-stained controls.",
                    words::and_list(&pairs.iter().map(String::as_str).collect::<Vec<_>>())
                )
            };
        }
        _ => {}
    }
    c
}

/// The checks as the page shows them: the record's, with the corrections
/// done and the placeholder bleed-through row gone. The rail, the tiles and
/// the footer all count these, so a corrected warning is no longer one.
pub fn shown_quality(page: &Page) -> Option<sandhill_proto::ImageQuality> {
    let mut q = page.imaging.quality.clone()?;
    q.checks = q
        .checks
        .iter()
        .filter(|c| !hidden(page, c))
        .map(|c| shown(page, c))
        .collect();
    Some(q)
}

/// The bleed-through row placed by the record (`bleed_through`, later)
/// gives way to the controls' own (`single_stained_bleed`) once measured.
pub fn hidden(page: &Page, check: &ImageCheck) -> bool {
    check.id == "bleed_through"
        && page
            .imaging
            .quality
            .as_ref()
            .is_some_and(|q| q.checks.iter().any(|c| c.id == "single_stained_bleed"))
}

fn count(n: usize) -> String {
    crate::quick::guided::count(n as u64)
}

/// Phase 3's buttons in a row, by its check; `None` leaves phase 1's.
pub fn buttons(page: &Page, a: &Actions, check: &ImageCheck) -> Option<Vec<View>> {
    let busy = page.sending() || page.g.running.is_some();
    let cal = calibration(page);
    let first = check
        .findings
        .first()
        .map(|f| f.field.clone())
        .or_else(|| check.fields.first().cloned());
    let show = |id: Option<String>, tid: &str| {
        id.map(|id| {
            let open = a.open_field.clone();
            small_button("Show", Kind::Plain, true, move || open(id.clone())).test_id(tid)
        })
    };
    let card_button = |label: &str, c: Correction, tid: &str| {
        let open = a.cells.act(move |wb| wb.images_area_card(Some(c)));
        small_button(label, Kind::Plain, !busy, move || open()).test_id(tid)
    };
    let undo = |c: Correction, tid: &str| {
        let ask = a.cells.act(move |wb| wb.images_area_undo_ask(Some(c)));
        small_button("Undo the Correction", Kind::Plain, !busy, move || ask()).test_id(tid)
    };
    match check.id.as_str() {
        "uneven_light" if cal.as_ref().is_some_and(|c| c.settings.flat_field) => Some(vec![
            card_button(
                "Show the Flat-Fields",
                Correction::FlatField,
                "quality-show-flat",
            ),
            undo(Correction::FlatField, "quality-undo-flat"),
        ]),
        "uneven_light" if check.status == ImageCheckStatus::Warning => {
            let mut v: Vec<View> = show(first, "quality-show-uneven_light")
                .into_iter()
                .collect();
            v.push(card_button(
                "Correct All Fields the Same Way…",
                Correction::FlatField,
                "quality-correct-flat",
            ));
            Some(v)
        }
        "single_stained_bleed" if cal.as_ref().is_some_and(|c| c.settings.unmix) => {
            let mut v: Vec<View> = show(first, "quality-show-bleed").into_iter().collect();
            v.push(undo(Correction::Bleed, "quality-undo-bleed"));
            Some(v)
        }
        "single_stained_bleed" => {
            let mut v: Vec<View> = show(first, "quality-show-bleed").into_iter().collect();
            v.push(card_button(
                "Correct Bleed-Through…",
                Correction::Bleed,
                "quality-correct-bleed",
            ));
            Some(v)
        }
        "bleed_through" if !controls(page).is_empty() => Some(vec![card_button(
            "Measure Bleed-Through…",
            Correction::Bleed,
            "quality-measure-bleed",
        )]),
        _ => None,
    }
}

/// The bleed-through row's words before the controls are measured, when
/// there are single-stained controls (question 536: offered, off at
/// first).
pub fn bleed_offer(page: &Page, check: &ImageCheck) -> Option<String> {
    let n = controls(page).len();
    (check.id == "bleed_through" && n > 0).then(|| {
        format!(
            "{} single-stained control {}: Measure Bleed-Through shows how much of each dye reaches the other channels. Nothing is corrected unless you ask.",
            count(n),
            if n == 1 { "field" } else { "fields" }
        )
    })
}

/// "Undo the correction?" in its row, with Cancel before the red Undo.
pub fn undo_row(page: &Page, a: &Actions, c: Correction) -> View {
    let p = gp();
    let cancel = a.cells.act(|wb| wb.images_area_undo_ask(None));
    let settings = with(page, |s| match c {
        Correction::FlatField => s.flat_field = false,
        Correction::Bleed => s.unmix = false,
    });
    let undo = a.cells.act(move |wb| wb.images_calibrate(settings.clone()));
    look::on_escape({
        let cancel = cancel.clone();
        move || cancel()
    });
    row()
        .px(px(look::GAP_8 + 2.0))
        .py(px(look::GAP_6))
        .bg(p.ink(look::ROW_HOVER))
        .child(t(match c {
            Correction::FlatField => "Undo the flat-field correction?",
            Correction::Bleed => "Undo the bleed-through correction?",
        }))
        .child(line(
            "Positive cells and the steps after it go out of date.",
            p.muted,
        ))
        .child(view().flex_1())
        .child(
            small_button("Cancel", Kind::Plain, true, move || cancel())
                .test_id("quality-undo-cancel"),
        )
        .child(
            small_button("Undo", Kind::Danger, true, move || undo())
                .test_id("quality-undo-confirm"),
        )
}

/// The note once corrected: what went out of date and what stayed.
pub fn corrected_note(page: &Page) -> Option<View> {
    if corrections_on(page) == 0
        || page.status(GuidedStepId::PositiveCells) != GuidedStatus::OutOfDate
    {
        return None;
    }
    let fixes = super::super::facts::check(page.analysis).fixes();
    let kept = if fixes > 0 {
        format!(", with their {}", words::n(fixes, "fix", "fixes"))
    } else {
        String::new()
    };
    Some(mark_line(
        Mark::Note,
        format!(
            "Corrected after the lines were set: Positive cells and the steps after it are out of date. Find the cells and Check the cells stay as they were{kept}."
        ),
        false,
    ))
}

/// The card a row's button opened, under the rows.
pub fn card_for(page: &Page, a: &Actions) -> Option<View> {
    match page.g.areas.card? {
        Correction::FlatField => Some(flat_card(page, a)),
        Correction::Bleed => Some(bleed_card(page, a)),
    }
}

pub(super) fn card_head(title: &str, lede: String, a: &Actions) -> View {
    let close = a.cells.act(|wb| wb.images_area_card(None));
    column()
        .gap(px(look::GAP_4))
        .child(
            row()
                .child(bold(title.to_string()))
                .child(view().flex_1())
                .child(
                    small_button("Close", Kind::Plain, true, move || close())
                        .test_id("quality-card-close"),
                ),
        )
        .child(muted(lede))
}

/// One flat-field map: the 16 × 16 grid drawn grey, the middle 100% and
/// its darkest corner's share.
fn flat_map(grid: &serde_json::Value, size: f32) -> Option<(View, f64)> {
    let rows: Vec<Vec<f64>> = grid
        .as_array()?
        .iter()
        .map(|r| {
            r.as_array()
                .map(|r| r.iter().filter_map(|v| v.as_f64()).collect())
                .unwrap_or_default()
        })
        .collect();
    let h = rows.len();
    let w = rows.first().map_or(0, Vec::len);
    if h == 0 || w == 0 {
        return None;
    }
    let top = rows
        .iter()
        .flatten()
        .copied()
        .fold(f64::MIN, f64::max)
        .max(1e-9);
    let mut px_ = Vec::with_capacity(w * h * 4);
    for r in &rows {
        for v in r {
            let g = ((v / top).clamp(0.0, 1.0) * 255.0) as u8;
            px_.extend_from_slice(&[g, g, g, 255]);
        }
    }
    let corners = [
        rows[0][0],
        rows[0][w - 1],
        rows[h - 1][0],
        rows[h - 1][w - 1],
    ];
    let worst = corners.iter().copied().fold(f64::MAX, f64::min) / top;
    let src = nsh_core::element::ImageSrc::rgba(w as u32, h as u32, px_);
    Some((
        view()
            .size(px(size))
            .rounded(px(look::CODE_RADIUS))
            .overflow_hidden()
            .child(image(src).size_full().object_fit(ResizeMode::Stretch)),
        worst,
    ))
}

/// Correct All Fields the Same Way (question 534), its source (question
/// 535), and once corrected, each channel's flat-field.
fn flat_card(page: &Page, a: &Actions) -> View {
    let p = gp();
    let cal = calibration(page);
    let on = cal.as_ref().is_some_and(|c| c.settings.flat_field);
    let n = sample_fields(page);
    let mut v = column().gap(px(look::GAP_8)).child(card_head(
        "Correct All Fields the Same Way",
        format!(
            "One flat-field per channel, estimated from all {} fields together, divides every field of that channel. Every field is changed the same way, so none is brightened more than another.",
            count(n)
        ),
        a,
    ));
    // The source: estimated, or the lab's own pictures (Change…).
    let own = page.g.areas.own_flat;
    let pick = a.cells.with(|wb, own: bool| wb.images_area_own_flat(own));
    let pick2 = pick.clone();
    v = v.child(
        row()
            .child(t("Flat-field from"))
            .child(
                pill("Estimated from your fields", !own, move || pick(false))
                    .test_id("quality-flat-estimated"),
            )
            .child(
                pill("My own flat-field pictures", own, move || pick2(true))
                    .test_id("quality-flat-own"),
            ),
    );
    if own {
        v = v
            .child(muted(
                "Pictures of an evenly fluorescent slide, one per channel, taken with the same objective and settings as your fields, and a dark picture taken with the light off, which is subtracted first. A channel without its pictures uses the estimate from your fields.",
            ))
            .child(own_pictures(page, a));
    }
    if let Some(cal) = cal.as_ref().filter(|_| on) {
        let mut maps = view().flex_row().flex_wrap().gap(px(look::GAP_8));
        for (channel, grid) in &cal.model.flat {
            let Ok(c) = channel.parse::<u32>() else {
                continue;
            };
            if let Some((map, worst)) = flat_map(grid, 104.0) {
                maps = maps.child(
                    column().gap(px(look::GAP_2)).child(map).child(
                        row()
                            .gap(px(look::GAP_4))
                            .child(swatch(colour(page, c)))
                            .child(t(label(page, c)))
                            .child(line(format!("corner {:.0}%", worst * 100.0), p.muted)),
                    ),
                );
            }
        }
        v = v.child(maps).child(muted(
            "The middle of each map is 100%; darker is dimmer light. Each field was divided by its channel’s map.",
        ));
    } else if let Some(f) = page
        .imaging
        .quality
        .as_ref()
        .and_then(|q| q.checks.iter().find(|c| c.id == "uneven_light"))
        .and_then(|c| c.findings.first())
    {
        let before = (a.picture)(f.field.clone(), 112.0, None);
        v = v.child(
            row()
                .items_start()
                .child(
                    column()
                        .gap(px(look::GAP_2))
                        .child(before)
                        .child(t(words::field_place(page.imaging, &f.field))),
                )
                .child(
                    t(match f.value {
                        Some(v) => format!(
                            "{}: its darkest corner is {:.0}% of the middle’s brightness.",
                            words::field_place(page.imaging, &f.field),
                            v * 100.0
                        ),
                        None => words::field_place(page.imaging, &f.field),
                    })
                    .max_w(px(420.0)),
                ),
        );
    }
    v = v
        .child(muted(
            "Estimated from the darkest tenth of each field’s tissue, smoothed and averaged over all fields, so no single field’s tissue shapes it. It needs at least 10 fields per channel.",
        ))
        .child(muted(
            "Brightness, positive areas and vessels use the corrected pictures. The cells stay as found, with their fixes. The microscope files are never changed, and the methods say how it was done.",
        ));
    if !on {
        let cancel = a.cells.act(|wb| wb.images_area_card(None));
        let settings = card_settings(page, "flat").unwrap_or_default();
        let go = a.cells.act(move |wb| wb.images_calibrate(settings.clone()));
        let busy = page.sending() || page.g.running.is_some();
        v = v.child(ask_row(
            format!("Correct all {} fields the same way?", count(n)),
            "Positive cells, Positive areas, Compare groups and the Report go out of date.",
            vec![
                small_button("Cancel", Kind::Plain, true, move || cancel())
                    .test_id("quality-flat-cancel"),
                small_button("Correct All Fields", Kind::Primary, !busy, move || go())
                    .test_id("quality-flat-confirm"),
            ],
        ));
    }
    panel(v)
}

/// The lab's own pictures chosen so far, as `calibrate_images` takes them:
/// only channels with both a bright and a dark picture.
fn references(page: &Page) -> BTreeMap<String, sandhill_proto::ImageFlatReference> {
    page.g
        .areas
        .flat_refs
        .iter()
        .filter_map(|(c, p)| {
            Some((
                c.to_string(),
                sandhill_proto::ImageFlatReference {
                    bright: p.bright.clone()?,
                    dark: p.dark.clone()?,
                },
            ))
        })
        .collect()
}

/// Each channel's bright and dark pictures, each chosen on the analysis's
/// device (question 535).
fn own_pictures(page: &Page, a: &Actions) -> View {
    let p = gp();
    const CHANNEL: f32 = 130.0;
    const PICTURE: f32 = 230.0;
    let heading = |s: &str| t(s.to_string()).font_weight(FontWeight::SEMIBOLD);
    let mut b = table_box().child(
        table_row(true, false)
            .child(cell(Some(CHANNEL), heading("Channel")))
            .child(cell(Some(PICTURE), heading("Bright slide")))
            .child(cell(Some(PICTURE), heading("Dark picture"))),
    );
    let name = |path: &Option<String>| -> Option<String> {
        path.as_deref()
            .map(|p| p.rsplit('/').next().unwrap_or(p).to_string())
    };
    for (i, m) in page.imaging.channel_map.iter().enumerate() {
        if m.use_as == sandhill_proto::ImageChannelUse::NotUsed {
            continue;
        }
        let c = i as u32;
        let chosen = page.g.areas.flat_refs.get(&c).cloned().unwrap_or_default();
        let picture = |path: Option<String>, bright: bool| -> View {
            let pick = a.cells.act(move |wb| wb.images_area_flat_pick(c, bright));
            let label = if path.is_some() {
                "Change…"
            } else {
                "Choose…"
            };
            row()
                .child(
                    line(path.unwrap_or_else(|| "Estimated".into()), p.muted)
                        .flex_1()
                        .min_w(px(0.0)),
                )
                .child(
                    small_button(label, Kind::Plain, true, move || pick())
                        .select_none()
                        .test_id(if bright {
                            "quality-flat-bright"
                        } else {
                            "quality-flat-dark"
                        }),
                )
        };
        b = b.child(
            table_row(false, i % 2 == 1)
                .child(cell(
                    Some(CHANNEL),
                    row()
                        .gap(px(look::GAP_4))
                        .child(swatch(colour(page, c)))
                        .child(t(label(page, c))),
                ))
                .child(cell(Some(PICTURE), picture(name(&chosen.bright), true)))
                .child(cell(Some(PICTURE), picture(name(&chosen.dark), false))),
        );
    }
    let half: Vec<String> = page
        .g
        .areas
        .flat_refs
        .iter()
        .filter(|(_, p)| p.bright.is_some() != p.dark.is_some())
        .map(|(c, _)| label(page, *c))
        .collect();
    let mut v = column()
        .gap(px(look::GAP_4))
        .child(scrolling_table(b, CHANNEL + 2.0 * PICTURE));
    if !half.is_empty() {
        v = v.child(mark_line(
            Mark::Warn,
            format!(
                "{} needs both pictures; until then it uses the estimate.",
                words::and_list(&half.iter().map(String::as_str).collect::<Vec<_>>())
            ),
            false,
        ));
    }
    v
}

/// A question asked in a card's own row, its buttons at the end.
pub(super) fn ask_row(question: String, detail: &str, buttons: Vec<View>) -> View {
    let p = gp();
    let mut r = row()
        .px(px(look::GAP_8))
        .py(px(look::GAP_6))
        .rounded(px(look::CONTROL_RADIUS))
        .bg(p.ink(look::ROW_HOVER))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .child(bold(question))
                .child(line(detail.to_string(), p.muted)),
        );
    for b in buttons {
        r = r.child(b);
    }
    r
}

/// Bleed-through from the single-stained controls (question 536): each
/// control's stained marker, what its other channels show, and Correct.
/// The bleed card's two pictures' width.
const PICTURE: f32 = 160.0;

fn bleed_card(page: &Page, a: &Actions) -> View {
    let p = gp();
    let cal = calibration(page);
    let measured = cal
        .as_ref()
        .is_some_and(|c| !c.settings.single_stains.is_empty() && !c.model.pairs.is_empty());
    let markers: Vec<u32> = page
        .imaging
        .channel_map
        .iter()
        .enumerate()
        .filter(|(_, m)| m.use_as == ImageChannelUse::Marker)
        .map(|(i, _)| i as u32)
        .collect();
    let mut v = column().gap(px(look::GAP_8)).child(card_head(
        "Bleed-through, from the single-stained controls",
        "A single-stained control carries one marker alone: whatever its other channels show came from that marker’s dye.".into(),
        a,
    ));
    // Control | Its marker | Seen in each other marker's channel.
    const CONTROL: f32 = 200.0;
    const DYE: f32 = 130.0;
    const SEEN: f32 = 130.0;
    let head = |s: String| t(s).font_weight(FontWeight::SEMIBOLD);
    let mut header = table_row(true, false)
        .child(cell(Some(CONTROL), head("Control".into())))
        .child(cell(Some(DYE), head("Its marker".into())));
    for m in &markers {
        header = header.child(number_cell(SEEN, format!("Seen in {}’s", label(page, *m))));
    }
    let mut b = table_box().child(header);
    let stains = stains(page);
    let pairs = cal
        .as_ref()
        .map(|c| c.model.pairs.clone())
        .unwrap_or_default();
    for (i, (field, stained)) in stains.iter().enumerate() {
        let place = words::field_place(page.imaging, field);
        let choices: Vec<(String, bool, super::Act)> = markers
            .iter()
            .map(|m| {
                let (m, field) = (*m, field.clone());
                let set = a
                    .cells
                    .act(move |wb| wb.images_area_stain(field.clone(), m));
                (
                    label(page, m),
                    *stained == Some(m),
                    std::rc::Rc::new(move || set()) as super::Act,
                )
            })
            .collect();
        let mut r = table_row(false, i % 2 == 1)
            .child(cell(Some(CONTROL), super::cell_text(place)))
            .child(cell(
                Some(DYE),
                super::dropdown(
                    &stained
                        .map(|s| label(page, s))
                        .unwrap_or_else(|| "Choose".into()),
                    116.0,
                    &format!("quality-stain-{i}"),
                    choices,
                ),
            ));
        for m in &markers {
            let seen = if Some(*m) == *stained {
                "—".to_string()
            } else {
                pairs
                    .iter()
                    .find(|p| {
                        p.channels.first() == stained.as_ref()
                            && p.channels.get(1) == Some(m)
                            && p.fields.contains(field)
                    })
                    .and_then(|p| p.fraction)
                    .map(pct)
                    .unwrap_or_else(|| "—".into())
            };
            r = r.child(number_cell(SEEN, seen));
        }
        b = b.child(r);
    }
    v = v.child(scrolling_table(
        b,
        CONTROL + DYE + SEEN * markers.len() as f32,
    ));
    let flagged: Vec<_> = pairs.iter().filter(|p| p.suggested()).collect();
    for pr in &flagged {
        v = v.child(mark_line(
            Mark::Warn,
            format!(
                "{} of {}’s dye shows in {}’s channel, above the 5% mark: {} looks brighter wherever {} is bright.",
                pct(pr.fraction.unwrap_or_default()),
                pr.markers.first().cloned().unwrap_or_default(),
                pr.markers.get(1).cloned().unwrap_or_default(),
                pr.markers.get(1).cloned().unwrap_or_default(),
                pr.markers.first().cloned().unwrap_or_default(),
            ),
            true,
        ));
    }
    if measured && flagged.is_empty() {
        v = v.child(ok_line(
            "Every dye pair is under the 5% mark: nothing needs correcting.",
        ));
    }
    if let Some(sc) = page
        .g
        .areas
        .bleed_scatter
        .as_ref()
        .filter(|s| !s.pixels.is_empty())
    {
        let from = sc.markers.first().cloned().unwrap_or_default();
        let into = sc.markers.get(1).cloned().unwrap_or_default();
        let mut pictures = row().items_start().gap(px(look::GAP_12));
        pictures = pictures.child(bleed_scatter_view(sc));
        if let (Some(field), Some(from), Some(channel)) =
            (sc.field.clone(), sc.channels.first(), sc.channels.get(1))
        {
            let labelled = |picture: View, label: String| {
                column()
                    .gap(px(look::GAP_2))
                    .flex_none()
                    .child(picture)
                    .child(line(label, p.muted).max_w(px(PICTURE)))
            };
            pictures = pictures
                .child(labelled(
                    a.cells.channel_picture(field.clone(), PICTURE, *channel),
                    format!(
                        "{} · {into}’s channel",
                        words::field_place(page.imaging, &field)
                    ),
                ))
                .child(
                    labelled(
                        a.cells.corrected_picture(
                            field.clone(),
                            PICTURE,
                            *from,
                            *channel,
                            page.imaging.revision,
                        ),
                        "Corrected".into(),
                    )
                    .test_id("quality-bleed-corrected"),
                );
        }
        v = v.child(pictures).child(muted(format!(
            "Each pixel of the control’s tissue, its {from} channel against its {into} channel. The dashed line’s slope is the share of {from}’s light that reaches {into}’s channel."
        )));
    }
    v = v.child(muted(
        "Correct Bleed-Through takes each measured share out of the channel it reaches, in every field, before anything is measured. A share under 5% is left alone. Without single-stained controls, Check the cells still compares the cells, as before.",
    ));
    let busy = page.sending() || page.g.running.is_some();
    let cancel = a.cells.act(|wb| wb.images_area_card(None));
    let all_chosen = stains.values().all(Option::is_some) && !stains.is_empty();
    if !measured {
        let settings = card_settings(page, "bleed").unwrap_or_default();
        let go = a.cells.act(move |wb| wb.images_calibrate(settings.clone()));
        v = v.child(ask_row(
            format!(
                "Measure bleed-through from {}?",
                words::n(stains.len(), "control field", "control fields")
            ),
            "Nothing is corrected yet: the shares show here and in Image quality.",
            vec![
                small_button("Cancel", Kind::Plain, true, move || cancel())
                    .test_id("quality-bleed-cancel"),
                small_button("Measure", Kind::Primary, !busy && all_chosen, move || go())
                    .test_id("quality-bleed-measure"),
            ],
        ));
    } else if cal.as_ref().is_some_and(|c| !c.settings.unmix) {
        let covered: Vec<u32> = stains.values().flatten().copied().collect();
        let every = markers.iter().all(|m| covered.contains(m));
        let settings = card_settings(page, "unmix").unwrap_or_default();
        let go = a.cells.act(move |wb| wb.images_calibrate(settings.clone()));
        if !every {
            v = v.child(mark_line(
                Mark::Note,
                "Correcting needs a single-stained control for every marker.",
                false,
            ));
        }
        v = v.child(ask_row(
            format!(
                "Correct bleed-through in all {} fields?",
                count(sample_fields(page))
            ),
            "Positive cells and the steps after it go out of date; the cells stay.",
            vec![
                small_button("Cancel", Kind::Plain, true, move || cancel())
                    .test_id("quality-bleed-cancel"),
                small_button("Correct", Kind::Primary, !busy && every, move || go())
                    .test_id("quality-bleed-confirm"),
            ],
        ));
    }
    let _ = p;
    panel(v)
}

// ---- Regions (question 540) ----------------------------------------------------

/// The Regions box under the rows: name parts of the tissue before
/// anything is measured, drawn in Sandhill or brought from QuPath.
pub fn regions_box(page: &Page, a: &Actions) -> View {
    let p = gp();
    let regions = &area_facts::regions(page.analysis);
    let busy = page.sending() || page.g.running.is_some();
    let first = page
        .imaging
        .fields
        .iter()
        .find(|f| f.role == ImageRole::Sample && f.exclusion.is_none())
        .map(|f| f.id.clone());
    let name = a.cells.act(move |wb| {
        if let Some(f) = first.clone() {
            wb.images_name_region(f);
        }
    });
    let bring = a.cells.act(|wb| wb.images_qupath_pick());
    let mut v = column().gap(px(look::GAP_6)).max_w(px(WIDE + 160.0)).child(
        row()
            .child(t("Regions").font_weight(FontWeight::MEDIUM))
            .child(
                line(
                    if regions.is_empty() {
                        "Name parts of the tissue, such as tumour and stroma: every measure is then given for each, and for the whole tissue."
                    } else {
                        "Each is measured on its own, and the whole tissue too."
                    },
                    p.muted,
                )
                .flex_1()
                .min_w(px(0.0)),
            )
            .child(
                small_button("Name a Region…", Kind::Plain, !busy, move || name())
                    .test_id("quality-name-region"),
            )
            .child(
                small_button("Bring from QuPath…", Kind::Plain, !busy, move || bring())
                    .test_id("quality-bring-qupath"),
            ),
    );
    if let Some(card) = super::qupath::import_card(page, a) {
        v = v.child(card);
    }
    if regions.is_empty() {
        return v.child(muted("None yet."));
    }
    let from_qupath = qupath_regions(page);
    // By name: the fields it is in, its tissue once measured, and where
    // it came from.
    let mut names: Vec<(String, bool)> = Vec::new();
    for r in regions {
        let k = (
            if r.exclude {
                "Excluded".to_string()
            } else {
                r.name.clone()
            },
            r.exclude,
        );
        if !names.contains(&k) {
            names.push(k);
        }
    }
    let tissue = match &page.g.areas.tables {
        Some((_, Ok(t))) => Some(t),
        _ => None,
    };
    const NAME: f32 = 150.0;
    const WHERE: f32 = 150.0;
    const TISSUE: f32 = 100.0;
    const FROM: f32 = 200.0;
    let head = |s: &str| t(s.to_string()).font_weight(FontWeight::SEMIBOLD);
    let mut b = table_box().child(
        table_row(true, false)
            .child(cell(Some(NAME), head("Region")))
            .child(cell(Some(WHERE), head("Where")))
            .child(number_cell(TISSUE, "Tissue"))
            .child(cell(Some(FROM), head("From"))),
    );
    for (i, (n, exclude)) in names.iter().enumerate() {
        let of: Vec<_> = regions
            .iter()
            .filter(|r| r.exclude == *exclude && (*exclude || r.name == *n))
            .collect();
        let fields = of
            .iter()
            .map(|r| r.field.as_str())
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        let from = region_source(&of, &from_qupath);
        let mm2 = tissue
            .and_then(|t| t.by_region.iter().find(|(name, _)| name == n))
            .map(|(_, s)| format!("{} mm²", words::number(s.tissue_um2 / 1e6, 2)))
            .unwrap_or_else(|| "—".into());
        b = b.child(
            table_row(false, i % 2 == 1)
                .child(cell(Some(NAME), bold(n.clone())))
                .child(cell(
                    Some(WHERE),
                    super::cell_text(words::n(fields, "field", "fields")),
                ))
                .child(number_cell(TISSUE, mm2))
                .child(cell(Some(FROM), line(from, p.muted))),
        );
    }
    v.child(scrolling_table(b, NAME + WHERE + TISSUE + FROM))
        .child(muted(
            "Regions only split the numbers; they never move a line. Changing one puts the numbers for each region out of date, not the lines.",
        ))
        .children(super::qupath::region_fixes(page, a))
}

/// A card on the floating surface, as wide as the rows.
pub fn panel(content: View) -> View {
    use crate::look::Floats;
    view()
        .max_w(px(WIDE + 160.0))
        .p(px(look::GAP_12))
        .on_float()
        .child(content)
}

// ---- The bleed-through scatter ---------------------------------------------------

/// A round step for an axis reaching `top` in about four steps.
fn round_step(top: f64) -> f64 {
    if top <= 0.0 || !top.is_finite() {
        return 1.0;
    }
    let raw = top / 4.0;
    let ten = 10_f64.powf(raw.log10().floor());
    [1.0, 2.0, 2.5, 5.0, 10.0]
        .into_iter()
        .map(|k| k * ten)
        .find(|s| *s >= raw)
        .unwrap_or(10.0 * ten)
}

/// A colour as SVG wants it in the appearance now: "#rrggbb" and its
/// opacity.
fn svg_colour(c: AdaptiveColor) -> (String, f32) {
    let c = if nsh_core::element::dark() {
        c.dark
    } else {
        c.light
    };
    let rgb = c.to_rgb();
    (
        format!(
            "#{:02x}{:02x}{:02x}",
            (rgb.r * 255.0).round() as u8,
            (rgb.g * 255.0).round() as u8,
            (rgb.b * 255.0).round() as u8
        ),
        c.a,
    )
}

/// The control's tissue pixels, its stained channel against the channel
/// its dye reaches, with the share as a dashed line through zero (as
/// drawn: `bleedPx`). The words are views; the SVG draws only marks.
pub fn bleed_scatter_view(s: &area_facts::BleedScatter) -> View {
    const W: f32 = 300.0;
    const H: f32 = 230.0;
    let (x0, x1, y0, y1) = (44.0_f32, W - 18.0, 26.0_f32, H - 32.0);
    let p = gp();
    let from = s.markers.first().cloned().unwrap_or_default();
    let into = s.markers.get(1).cloned().unwrap_or_default();
    let top = |i: usize| {
        s.pixels
            .iter()
            .map(|px| px[i])
            .filter(|v| v.is_finite())
            .fold(0.0_f64, f64::max)
    };
    let (sx, sy) = (round_step(top(0)), round_step(top(1)));
    let (mx, my) = (
        (top(0) / sx).ceil().max(1.0) * sx,
        (top(1) / sy).ceil().max(1.0) * sy,
    );
    let x_of = move |v: f64| x0 + (v / mx).clamp(0.0, 1.0) as f32 * (x1 - x0);
    let y_of = move |v: f64| y1 - (v / my).clamp(0.0, 1.0) as f32 * (y1 - y0);
    // At most 2,000 dots, spread evenly over the sample.
    let every = (s.pixels.len() / 2000).max(1);
    let dots: Vec<(f32, f32)> = s
        .pixels
        .iter()
        .step_by(every)
        .filter(|px| px[0].is_finite() && px[1].is_finite())
        .map(|px| (x_of(px[0]), y_of(px[1].max(0.0))))
        .collect();
    let fraction = s.fraction.unwrap_or(0.0).max(0.0);
    // The dashed line from zero, to the right edge or the top.
    let end = if fraction * mx > my {
        my / fraction.max(1e-9)
    } else {
        mx
    };
    let line_end = (x_of(end), y_of(fraction * end));
    let (muted, text_c) = (p.muted, p.text);
    let line_c = p.line;
    let markup = move || {
        let (dot, dot_a) = svg_colour(muted);
        let (ink, ink_a) = svg_colour(text_c);
        let (axis, axis_a) = svg_colour(line_c);
        let mut m = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">"#
        );
        for (x, y) in &dots {
            m.push_str(&format!(
                r#"<circle cx="{x:.1}" cy="{y:.1}" r="1.3" fill="{dot}" fill-opacity="{:.2}"/>"#,
                dot_a * 0.55
            ));
        }
        m.push_str(&format!(
            r#"<line x1="{x0}" y1="{y1}" x2="{x1}" y2="{y1}" stroke="{axis}" stroke-opacity="{axis_a}"/>"#
        ));
        m.push_str(&format!(
            r#"<line x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}" stroke="{ink}" stroke-opacity="{ink_a}" stroke-width="1.4" stroke-dasharray="5 3"/>"#,
            x_of(0.0),
            y_of(0.0),
            line_end.0,
            line_end.1
        ));
        m.push_str("</svg>");
        nsh_core::element::ImageSrc::svg_markup(&m)
    };
    let small = |words: String| {
        line(words, p.muted)
            .text_size(move || px(look::small()))
            .number_of_lines(1)
    };
    let at = |x: f32, y: f32, w: f32, child: Text| {
        view()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(w))
            .child(child)
    };
    let mut v = view()
        .relative()
        .w(px(W))
        .h(px(H))
        .flex_none()
        .test_id("quality-bleed-scatter")
        .child(nsh_core::element::svg(markup).w(px(W)).h(px(H)));
    for k in 0..=((mx / sx).round() as i64) {
        let value = k as f64 * sx;
        v = v.child(at(
            x_of(value) - 30.0,
            y1 + 3.0,
            60.0,
            small(count(value.round() as usize)).w_full().text_center(),
        ));
    }
    for k in 0..=((my / sy).round() as i64) {
        let value = k as f64 * sy;
        v = v.child(at(
            0.0,
            y_of(value) - 8.0,
            x0 - 6.0,
            small(count(value.round() as usize)).w_full().text_right(),
        ));
    }
    v.child(at(
        x0,
        y1 + 17.0,
        x1 - x0,
        small(format!("{from} channel")).w_full().text_center(),
    ))
    .child(at(0.0, 2.0, W, small(format!("{into} channel"))))
    .child(at(
        x0 + 8.0,
        y0,
        x1 - x0 - 8.0,
        t(format!("{} of {from}’s light", pct(fraction))).font_weight(FontWeight::SEMIBOLD),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_compare_by_their_letters_and_digits() {
        assert_eq!(key("CD31_only"), "cd31only");
        assert_eq!(key("α-SMA"), "sma");
    }

    #[test]
    fn a_regions_source_reads_as_drawn() {
        use sandhill_proto::{ImagePolygon, ImageRegion};
        let region = |id: &str, field: &str, name: &str, drawn: bool| ImageRegion {
            id: id.into(),
            field: field.into(),
            name: name.into(),
            exclude: false,
            polygons: if drawn {
                vec![ImagePolygon {
                    rings: vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]],
                }]
            } else {
                Vec::new()
            },
        };
        let from_qupath: std::collections::BTreeSet<_> =
            [("f2".to_string(), "a1".to_string())].into();
        let tumour = [
            region("r1", "f1", "Tumour", true),
            region("a1", "f2", "Tumour", true),
        ];
        let stroma = [region("r2", "f1", "Stroma", false)];
        let source =
            |of: &[ImageRegion]| region_source(&of.iter().collect::<Vec<_>>(), &from_qupath);
        assert_eq!(source(&tumour), "QuPath: Tumour; 1 drawn");
        assert_eq!(source(&tumour[..1]), "Drawn in Sandhill");
        assert_eq!(source(&tumour[1..]), "QuPath: Tumour");
        assert_eq!(source(&stroma), "The rest of the tissue");
    }
}
