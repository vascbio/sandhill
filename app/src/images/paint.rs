//! Drawing a field from its tiles: each tile's channels mixed into a
//! picture (made again only when its mix changes), placed on black, and
//! the scale bar. Shared by the image view, the strip's thumbnails and the
//! Guide's small views.

use std::hash::{Hash, Hasher};

use nsh_core::element::{ImageSrc, ResizeMode};
use nsh_core::prelude::*;
use sandhill_proto::{ImageLayer, ImageRange};

use super::geometry::{self, TileAt};
use super::mix::{self, ChannelMix};
use super::tiles::{TileKey, layer_key};
use super::{Images, MixKey, Opened};
use crate::look;

/// The side a thumbnail's tile is mixed at, in pixels.
pub const THUMB_PIXELS: u32 = 96;

/// Black behind the picture, in Light and Dark.
pub fn black() -> AdaptiveColor {
    AdaptiveColor::new(rgb(0x000000).to_hsla(), rgb(0x000000).to_hsla())
}

/// White for the scale bar, in Light and Dark.
fn white() -> AdaptiveColor {
    AdaptiveColor::new(rgb(0xFFFFFF).to_hsla(), rgb(0xFFFFFF).to_hsla())
}

/// A channel's colour as a swatch's.
pub fn data_colour(rgb_: [f32; 3]) -> AdaptiveColor {
    let byte = |v: f32| u32::from((v.clamp(0.0, 1.0) * 255.0).round() as u8);
    let c = rgb((byte(rgb_[0]) << 16) | (byte(rgb_[1]) << 8) | byte(rgb_[2])).to_hsla();
    AdaptiveColor::new(c, c)
}

/// The mix a tile is drawn with; with `grey`, that channel alone in
/// white.
fn mixes(
    opened: &Opened,
    on: &[bool],
    ranges: &[ImageRange],
    grey: Option<usize>,
) -> Vec<ChannelMix> {
    opened
        .colours
        .iter()
        .enumerate()
        .map(|(i, rgb)| {
            let range = ranges.get(i).copied().unwrap_or_default();
            match grey {
                Some(g) => ChannelMix::new([1.0; 3], range, i == g),
                None => ChannelMix::new(*rgb, range, on.get(i).copied().unwrap_or(true)),
            }
        })
        .collect()
}

/// Every `step`-th value of a `w` × `h` plane, for thumbnails.
fn thin(values: &[f32], w: u32, h: u32, step: u32) -> (Vec<f32>, u32, u32) {
    let (nw, nh) = (w.div_ceil(step), h.div_ceil(step));
    let mut out = Vec::with_capacity((nw * nh) as usize);
    for y in 0..nh {
        for x in 0..nw {
            out.push(values[((y * step) * w + x * step) as usize]);
        }
    }
    (out, nw, nh)
}

/// Tile `at` of `opened`'s `layer`, its channels mixed with `on` and
/// `ranges` (or channel `grey` alone, in grey); none until every channel
/// switched on has arrived. Tracks the tiles' arrival.
#[allow(clippy::too_many_arguments)]
pub fn mixed_tile(
    images: &Images,
    opened: &Opened,
    layer: ImageLayer,
    at: TileAt,
    on: &[bool],
    ranges: &[ImageRange],
    small: bool,
    grey: Option<usize>,
) -> Option<ImageSrc> {
    let channels = mixes(opened, on, ranges, grey);
    let mut planes = Vec::with_capacity(channels.len());
    let mut size = None;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for (c, m) in channels.iter().enumerate() {
        if !m.on {
            planes.push(None);
            continue;
        }
        let key = TileKey::new(opened, layer, c as u32, at);
        let tile = images.tiles.get(&key)?;
        size = Some((tile.width, tile.height));
        (std::rc::Rc::as_ptr(&tile) as usize).hash(&mut hasher);
        planes.push(Some(tile));
    }
    for m in &channels {
        m.on.hash(&mut hasher);
        m.low.to_bits().hash(&mut hasher);
        m.high.to_bits().hash(&mut hasher);
        for v in m.rgb {
            v.to_bits().hash(&mut hasher);
        }
    }
    let signature = hasher.finish();
    let key = MixKey {
        source: opened.key.clone(),
        version: opened.version,
        layer: layer_key(layer),
        at,
        small,
        grey,
    };
    if let Some((sig, src)) = images.mixed.borrow().get(&key)
        && *sig == signature
    {
        return Some(src.clone());
    }
    let (w, h) = size.unwrap_or_else(|| at.pixels());
    let (w, h) = (w.max(1), h.max(1));
    let step = if small {
        w.max(h).div_ceil(THUMB_PIXELS).max(1)
    } else {
        1
    };
    let thinned: Vec<Option<(Vec<f32>, u32, u32)>> = planes
        .iter()
        .map(|p| {
            p.as_ref()
                .filter(|_| step > 1)
                .map(|t| thin(&t.values, t.width, t.height, step))
        })
        .collect();
    let (ow, oh) = if step > 1 {
        (w.div_ceil(step), h.div_ceil(step))
    } else {
        (w, h)
    };
    let empty: [f32; 0] = [];
    let slices: Vec<&[f32]> = planes
        .iter()
        .zip(&thinned)
        .map(|(p, t)| match (p, t) {
            (_, Some((values, _, _))) => values.as_slice(),
            (Some(tile), None) => &tile.values[..],
            (None, _) => &empty[..],
        })
        .collect();
    let rgba = mix::mix(ow as usize, oh as usize, &slices, &channels);
    let src = ImageSrc::rgba(ow, oh, rgba);
    keep_mixed(
        &mut images.mixed.borrow_mut(),
        key,
        (signature, src.clone()),
    );
    Some(src)
}

/// Mixed tiles kept (a full-resolution one is 256 KB).
const MIXED_KEPT: usize = 384;

/// Keeps a mixed picture, at most about 100 MB of them: past that, what
/// shows is mixed again as it draws.
fn keep_mixed<K: Hash + Eq, V>(mixed: &mut std::collections::HashMap<K, V>, key: K, value: V) {
    if mixed.len() >= MIXED_KEPT {
        mixed.clear();
    }
    mixed.insert(key, value);
}

/// A length snapped to half a point (a Retina pixel), so neighbouring
/// tiles meet without a seam.
fn snap(v: f64) -> f32 {
    ((v * 2.0).round() / 2.0) as f32
}

/// `src` drawn where tile `at` falls, for a picture whose top left corner
/// is at (`left`, `top`) and `zoom` points per source pixel.
pub fn placed(src: ImageSrc, at: &TileAt, left: f64, top: f64, zoom: f64) -> AnyElement {
    let x0 = snap(left + f64::from(at.x) * zoom);
    let y0 = snap(top + f64::from(at.y) * zoom);
    let x1 = snap(left + f64::from(at.x + at.w) * zoom);
    let y1 = snap(top + f64::from(at.y + at.h) * zoom);
    image(src)
        .absolute()
        .left(px(x0))
        .top(px(y0))
        .w(px((x1 - x0).max(0.5)))
        .h(px((y1 - y0).max(0.5)))
        .object_fit(ResizeMode::Stretch)
        .into_element()
}

/// The tiles of `opened` drawn for a picture at (`left`, `top`) and
/// `zoom` in a box `cw` × `ch`: the whole field at its coarsest level,
/// then, over it, the part on screen at `level` (the finding layer's
/// coarse picture stands in while a slice's arrives).
#[allow(clippy::too_many_arguments)]
pub fn tiles_view(
    images: &Images,
    opened: &Opened,
    layer: ImageLayer,
    on: &[bool],
    ranges: &[ImageRange],
    (left, top, zoom): (f64, f64, f64),
    (cw, ch): (f64, f64),
    level: u32,
    small: bool,
    grey: Option<usize>,
) -> View {
    let f = &opened.field;
    let coarse = opened.coarse();
    let mut out = view().absolute().top(px(0.0)).left(px(0.0)).size_full();
    for at in geometry::all_tiles(f.width, f.height, opened.tile, coarse) {
        let src = mixed_tile(images, opened, layer, at, on, ranges, small, grey).or_else(|| {
            (layer != ImageLayer::Finding)
                .then(|| {
                    mixed_tile(
                        images,
                        opened,
                        ImageLayer::Finding,
                        at,
                        on,
                        ranges,
                        small,
                        grey,
                    )
                })
                .flatten()
        });
        if let Some(src) = src {
            out = out.child(placed(src, &at, left, top, zoom));
        }
    }
    if level < coarse {
        let shown = geometry::visible((left, top, 0.0, 0.0), zoom, (cw, ch));
        for at in geometry::tiles_in(f.width, f.height, opened.tile, level, shown) {
            if let Some(src) = mixed_tile(images, opened, layer, at, on, ranges, false, grey) {
                out = out.child(placed(src, &at, left, top, zoom));
            }
        }
    }
    out
}

/// Pictures narrower than this, in points, get the compact scale bar.
pub const COMPACT_BELOW: f64 = 160.0;

/// The scale bar (`v-tab`): a round length about a sixth of the picture's
/// width on screen, white with a shadow, at the bottom left of the
/// picture's part on screen; none without a pixel size. Without `label`
/// the bar alone: the words beside the picture name its length.
pub fn scale_bar(
    pixel_um: Option<f64>,
    (left, top, pw, ph): (f64, f64, f64, f64),
    zoom: f64,
    (cw, ch): (f64, f64),
    inset: f64,
    label: bool,
) -> Option<View> {
    let um = pixel_um.filter(|u| *u > 0.0)?;
    let x0 = left.max(0.0);
    let x1 = (left + pw).min(cw);
    let shown_pts = x1 - x0;
    if shown_pts <= 0.0 || zoom <= 0.0 {
        return None;
    }
    let length = mix::scale_length(shown_pts / zoom * um)?;
    let bar = (length / um * zoom) as f32;
    // On a small picture (the check sheet's 72-point patches, the Report's
    // pictures for the paper) the bar is thinner and any label the
    // smallest text, so they cover less of the cells.
    let compact = cw < COMPACT_BELOW;
    let inset = if compact {
        inset.min(f64::from(look::GAP_4))
    } else {
        inset
    };
    let bottom = (ch - (top + ph).min(ch)).max(0.0) + inset;
    let white = white();
    Some(
        view()
            .absolute()
            .left(px((x0 + inset) as f32))
            .bottom(px(bottom as f32))
            .items_center()
            .gap(px(look::GAP_2))
            .test_id("image-scale-bar")
            .child(
                view()
                    .w(px(bar))
                    .h(px(if compact { 2.0 } else { 3.0 }))
                    .bg(white)
                    .shadow_sm(),
            )
            .children(label.then(|| {
                text(mix::micrometres(length))
                    .text_size(move || {
                        px(if compact {
                            look::badge()
                        } else {
                            look::small()
                        })
                    })
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(white)
                    .text_shadow_sm()
            })),
    )
}

/// What the scale bar says for a picture `shown_um` wide: for tests and
/// the check aid.
pub fn scale_words(shown_um: f64) -> Option<String> {
    mix::scale_length(shown_um).map(mix::micrometres)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mixed pictures are kept up to a bound, never more (33e32fc1: they
    /// grew without one while fields were browsed).
    #[test]
    fn mixed_pictures_stay_within_their_bound() {
        let mut mixed = std::collections::HashMap::new();
        for n in 0..MIXED_KEPT * 3 {
            keep_mixed(&mut mixed, n, n);
            assert!(mixed.len() <= MIXED_KEPT, "{} kept", mixed.len());
            assert_eq!(mixed.get(&n), Some(&n), "the newest is kept");
        }
    }

    #[test]
    fn thumbnails_take_every_nth_value() {
        let values: Vec<f32> = (0..16).map(|v| v as f32).collect();
        let (out, w, h) = thin(&values, 4, 4, 2);
        assert_eq!((w, h), (2, 2));
        assert_eq!(out, vec![0.0, 2.0, 8.0, 10.0]);
        let (out, w, h) = thin(&values[..12], 4, 3, 2);
        assert_eq!((w, h), (2, 2));
        assert_eq!(out, vec![0.0, 2.0, 8.0, 10.0]);
        assert_eq!(snap(1.26), 1.5);
        assert_eq!(scale_words(317.0).as_deref(), Some("50 µm"));
    }
}
