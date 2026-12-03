//! The small view in the Guide's step pages (question 488; the drawings'
//! `miniView`): a field `width` points wide, its channels mixed at the
//! analysis's ranges, a scale bar, on black; with `crop`, a close-up of
//! those full-resolution pixels.

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{ImageLayer, ImageRange, ImageSource};

use super::Opened;
use super::areas::{self as area_layers, AreaDraw};
use super::geometry;
use super::outlines::{self, OutlineSpec};
use super::paint::{self, black};
use super::tiles::{BleedPreview, Priority, TileKey};
use crate::look;
use crate::workbench::Workbench;

/// Where a small view looks: the part of the field shown (x, y, w, h in
/// full-resolution pixels), its zoom and its height for `width` points.
pub fn frame(field: (u32, u32), width: f32, crop: Option<[u32; 4]>) -> ([f64; 4], f64, f32) {
    let (fw, fh) = (f64::from(field.0.max(1)), f64::from(field.1.max(1)));
    let [x, y, w, h] = match crop {
        // Kept its size, slid inside the field.
        Some([x, y, w, h]) => {
            let w = f64::from(w.max(1)).min(fw);
            let h = f64::from(h.max(1)).min(fh);
            [f64::from(x).min(fw - w), f64::from(y).min(fh - h), w, h]
        }
        None => [0.0, 0.0, fw, fh],
    };
    let zoom = f64::from(width) / w;
    ([x, y, w, h], zoom, (h * zoom) as f32)
}

/// A picture of `source` `width` points wide (see the module's words).
pub fn small_view(wb: &Workbench, source: ImageSource, width: f32, crop: Option<[u32; 4]>) -> View {
    small_view_outlined(wb, source, width, crop, None)
}

/// How a picture for the paper is drawn (the Report): one channel alone
/// in grey, or the merge; at the ranges the report records (by the
/// field's channel); with the scale bar or without.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paper {
    pub grey: Option<u32>,
    pub ranges: Vec<(u32, ImageRange)>,
    pub scale_bar: bool,
}

/// A small view with the cells' outlines over it (phase 2: the trial's
/// fields, the check sheet, Positive cells).
pub fn small_view_outlined(
    wb: &Workbench,
    source: ImageSource,
    width: f32,
    crop: Option<[u32; 4]>,
    outlined: Option<OutlineSpec>,
) -> View {
    small_view_with(wb, source, width, crop, outlined, None, true, None, None)
}

/// A small view with a marker's area edge over it (phase 3: Positive
/// areas' field and the edge at the line in six samples).
pub fn small_view_areas(
    wb: &Workbench,
    source: ImageSource,
    width: f32,
    crop: Option<[u32; 4]>,
    areas: Option<AreaDraw>,
) -> View {
    small_view_with(wb, source, width, crop, None, None, true, areas, None)
}

/// A check sheet patch: outlined, its scale bar alone (the sheet's line
/// names its length, so the label covers no cells).
pub fn patch_view(
    wb: &Workbench,
    source: ImageSource,
    width: f32,
    crop: Option<[u32; 4]>,
    outlined: Option<OutlineSpec>,
) -> View {
    small_view_with(wb, source, width, crop, outlined, None, false, None, None)
}

/// One channel alone in grey, at its own range (the bleed-through card's
/// control, seen in the channel its dye reaches).
pub fn channel_view(
    wb: &Workbench,
    source: ImageSource,
    width: f32,
    crop: Option<[u32; 4]>,
    channel: u32,
) -> View {
    let paper = Paper {
        grey: Some(channel),
        ranges: Vec::new(),
        scale_bar: true,
    };
    small_view_with(wb, source, width, crop, None, Some(paper), true, None, None)
}

/// The bleed card's Corrected picture: the control's `channel` with the
/// bleed-through from `preview`'s source channel taken out, in grey at the
/// same range as [`channel_view`]'s.
pub fn corrected_view(
    wb: &Workbench,
    source: ImageSource,
    width: f32,
    channel: u32,
    preview: &BleedPreview,
) -> View {
    let paper = Paper {
        grey: Some(channel),
        ranges: Vec::new(),
        scale_bar: true,
    };
    let key: Rc<str> = preview.key().into();
    small_view_with(
        wb,
        source,
        width,
        None,
        None,
        Some(paper),
        true,
        None,
        Some(key),
    )
}

/// The field as opened, its tiles asked for under `key` instead of its own
/// (a bleed preview's).
fn retargeted(opened: Rc<Opened>, key: Option<&Rc<str>>) -> Rc<Opened> {
    match key {
        Some(key) => Rc::new(Opened {
            key: key.clone(),
            ..(*opened).clone()
        }),
        None => opened,
    }
}

/// A whole field drawn as a picture for the paper (see [`Paper`]).
pub fn paper_view(
    wb: &Workbench,
    source: ImageSource,
    width: f32,
    paper: Paper,
    areas: Option<AreaDraw>,
) -> View {
    small_view_with(
        wb,
        source,
        width,
        None,
        None,
        Some(paper),
        true,
        areas,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
fn small_view_with(
    wb: &Workbench,
    source: ImageSource,
    width: f32,
    crop: Option<[u32; 4]>,
    outlined: Option<OutlineSpec>,
    paper: Option<Paper>,
    label: bool,
    areas: Option<AreaDraw>,
    key: Option<Rc<str>>,
) -> View {
    let grey = paper.as_ref().and_then(|p| p.grey);
    let images = wb.images.clone();
    let draw_wb = wb.clone();
    // Built again as a step page shows: its field asked for again (the
    // Guide may have changed its channels), the last picture kept until
    // the answer comes.
    images.refresh(&source);
    // An analysis's field waits for its record too: which channels are
    // Not used, and start switched off.
    let project = match &source {
        ImageSource::Analysis { project, .. } => Some(project.clone()),
        ImageSource::File { .. } => None,
    };
    let (want_images, want_source, want_wb) = (images.clone(), source.clone(), wb.clone());
    let want_project = project.clone();
    let want_key = key.clone();
    effect(move || {
        want_images.ensure_open(&want_wb, &want_source);
        if let Some(project) = &want_project {
            want_images.ensure_record(&want_wb, project);
        }
        let Some(opened) = want_images.opened_for(&want_source) else {
            return;
        };
        let opened = retargeted(opened, want_key.as_ref());
        let record = match &want_project {
            Some(project) => match want_images.record_for(project) {
                Some(record) => Some(record),
                None => return,
            },
            None => None,
        };
        // Only the channels drawn: a Not used one costs no reader, and a
        // grey picture reads its channel alone.
        let on = opened.starts_on(record.as_deref());
        let channels: Vec<u32> = match grey {
            Some(g) => vec![g]
                .into_iter()
                .filter(|g| (*g as usize) < on.len())
                .collect(),
            None => (0..on.len() as u32).filter(|c| on[*c as usize]).collect(),
        };
        let f = &opened.field;
        let (part, zoom, _) = frame((f.width, f.height), width, crop);
        let coarse = opened.coarse();
        let level = geometry::level_for(zoom, coarse);
        let shown = (part[0], part[1], part[0] + part[2], part[1] + part[3]);
        let mut keys = Vec::new();
        for at in geometry::all_tiles(f.width, f.height, opened.tile, coarse) {
            for &c in &channels {
                keys.push(TileKey::new(&opened, ImageLayer::Finding, c, at));
            }
        }
        if level < coarse {
            for at in geometry::tiles_in(f.width, f.height, opened.tile, level, shown) {
                for &c in &channels {
                    keys.push(TileKey::new(&opened, ImageLayer::Finding, c, at));
                }
            }
        }
        let handle = want_images.tiles.want(&want_wb, Priority::Small, keys);
        cleanup(move || drop(handle));
    });
    let size_images = images.clone();
    let size_source = source.clone();
    let height = computed(move || {
        let opened = size_images.opened_for(&size_source);
        match (opened, crop) {
            (Some(o), _) => frame((o.field.width, o.field.height), width, crop).2,
            (None, Some([_, _, w, h])) => width * h.max(1) as f32 / w.max(1) as f32,
            (None, None) => width,
        }
    });
    let draw = dynamic(move || {
        let opened = retargeted(images.opened_for(&source)?, key.as_ref());
        let record = match &project {
            Some(project) => Some(images.record_for(project)?),
            None => None,
        };
        let f = &opened.field;
        let (part, zoom, h) = frame((f.width, f.height), width, crop);
        let n = f.channels.len();
        let on = opened.starts_on(record.as_deref());
        let ranges: Vec<_> = (0..n)
            .map(|c| {
                let own = f.ranges.get(c).copied().unwrap_or_default();
                let given = paper.as_ref().and_then(|p| {
                    p.ranges
                        .iter()
                        .find(|(at, _)| *at as usize == c)
                        .map(|(_, r)| *r)
                });
                let usable = |r: &ImageRange| r.high > r.low;
                given
                    .filter(usable)
                    .or_else(|| opened.shared.get(c).copied().filter(usable))
                    .unwrap_or(own)
            })
            .collect();
        let scale = paper.as_ref().is_none_or(|p| p.scale_bar);
        let (left, top) = (-part[0] * zoom, -part[1] * zoom);
        let level = geometry::level_for(zoom, opened.coarse());
        let box_ = (f64::from(width), f64::from(h));
        let pw = f64::from(f.width) * zoom;
        let ph = f64::from(f.height) * zoom;
        // Outlines are drawn sharp: from the level the picture's fine
        // tiles use, at most one step coarser than full resolution.
        let lines = outlined.as_ref().map(|spec| {
            outlines::overlay(
                &draw_wb,
                &images.outlines,
                spec,
                (f.width, f.height),
                opened.tile,
                (left, top, zoom),
                box_,
                level.min(1),
            )
        });
        let edges = areas.as_ref().map(|draw| {
            area_layers::overlay(
                &draw_wb,
                &images.areas,
                draw,
                (f.width, f.height),
                opened.tile,
                (left, top, zoom),
                box_,
                level.min(1),
            )
        });
        Some(
            view()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full()
                .child(paint::tiles_view(
                    &images,
                    &opened,
                    ImageLayer::Finding,
                    &on,
                    &ranges,
                    (left, top, zoom),
                    box_,
                    level,
                    false,
                    grey.map(|g| g as usize),
                ))
                .children(lines)
                .children(edges)
                .children(
                    scale
                        .then(|| {
                            paint::scale_bar(
                                f.pixel_x_um,
                                (left, top, pw, ph),
                                zoom,
                                box_,
                                8.0,
                                label,
                            )
                        })
                        .flatten(),
                ),
        )
    });
    view()
        .relative()
        .w(px(width))
        .h(move || px(height.get()))
        .flex_none()
        .overflow_hidden()
        .rounded(px(look::CODE_RADIUS))
        .bg(black())
        .test_id("image-small")
        .child(draw)
}

#[cfg(test)]
mod tests {
    use super::frame;

    #[test]
    fn a_small_view_fits_its_width_or_a_close_up() {
        let (part, zoom, h) = frame((1024, 768), 236.0, None);
        assert_eq!(part, [0.0, 0.0, 1024.0, 768.0]);
        assert!((zoom - 236.0 / 1024.0).abs() < 1e-9);
        assert_eq!(h, 177.0);
        // A 72-pixel close-up 96 points wide, slid inside the field.
        let (part, zoom, h) = frame((1024, 768), 96.0, Some([1000, 40, 72, 72]));
        assert_eq!(part, [952.0, 40.0, 72.0, 72.0]);
        assert!((zoom - 96.0 / 72.0).abs() < 1e-9);
        assert_eq!(h, 96.0);
    }
}
