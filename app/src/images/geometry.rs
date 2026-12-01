//! Where the picture sits and which tiles it needs. The daemon serves a
//! field as 256-pixel tiles at levels: level 0 is full resolution, level
//! L samples every 2^L source pixels (`docs/protocol.md`, Image view).
//! Every tile starts a Python reader there, so the view asks for few: the
//! coarsest level that holds the field in one tile first, then, for the
//! part on screen, the level whose pixels are about a point each at the
//! zoom shown. Zoom is points per source pixel (Actual Size is 1).

/// The coarsest level: the field in one tile (at most `tile` pixels a
/// side).
pub fn coarse_level(width: u32, height: u32, tile: u32) -> u32 {
    let side = width.max(height).max(1);
    let mut level = 0;
    while side.div_ceil(1 << level) > tile.max(1) && level < 30 {
        level += 1;
    }
    level
}

/// How far a level's pixel may grow on screen before the next finer level
/// is fetched: a quarter more than a point keeps Fit to a few tiles (a
/// 1024-pixel field fitted at 59% reads level 1, four tiles a channel)
/// and Actual Size at level 0.
pub const LEVEL_SLACK: f64 = 1.25;

/// The level for `zoom`: the coarsest whose pixels show at most
/// [`LEVEL_SLACK`] points, never coarser than `coarse`.
pub fn level_for(zoom: f64, coarse: u32) -> u32 {
    if !(zoom.is_finite() && zoom > 0.0) {
        return coarse;
    }
    let mut level = 0;
    while level < coarse && zoom * f64::from(1_u32 << (level + 1)) <= LEVEL_SLACK {
        level += 1;
    }
    level
}

/// One tile's place: its level, its column and row, and the source
/// pixels it covers (`x`, `y`, `w`, `h` at full resolution).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TileAt {
    pub level: u32,
    pub tx: u32,
    pub ty: u32,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl TileAt {
    /// Its size in the level's pixels (what the daemon sends).
    pub fn pixels(&self) -> (u32, u32) {
        let scale = 1 << self.level;
        (self.w.div_ceil(scale), self.h.div_ceil(scale))
    }
}

/// The tiles of `level` covering source pixels `x0..x1`, `y0..y1` of a
/// `width` × `height` field.
pub fn tiles_in(
    width: u32,
    height: u32,
    tile: u32,
    level: u32,
    (x0, y0, x1, y1): (f64, f64, f64, f64),
) -> Vec<TileAt> {
    let span = u64::from(tile) << level;
    let span_f = span as f64;
    let (w, h) = (f64::from(width), f64::from(height));
    let x0 = x0.clamp(0.0, w);
    let x1 = x1.clamp(0.0, w);
    let y0 = y0.clamp(0.0, h);
    let y1 = y1.clamp(0.0, h);
    if x1 <= x0 || y1 <= y0 || span == 0 {
        return Vec::new();
    }
    let (c0, c1) = (
        (x0 / span_f).floor() as u32,
        ((x1 / span_f).ceil() as u32).max(1),
    );
    let (r0, r1) = (
        (y0 / span_f).floor() as u32,
        ((y1 / span_f).ceil() as u32).max(1),
    );
    let mut out = Vec::new();
    for ty in r0..r1 {
        for tx in c0..c1 {
            let x = (u64::from(tx) * span).min(u64::from(width)) as u32;
            let y = (u64::from(ty) * span).min(u64::from(height)) as u32;
            if x >= width || y >= height {
                continue;
            }
            out.push(TileAt {
                level,
                tx,
                ty,
                x,
                y,
                w: (u64::from(width - x)).min(span) as u32,
                h: (u64::from(height - y)).min(span) as u32,
            });
        }
    }
    out
}

/// Every tile of `level`.
pub fn all_tiles(width: u32, height: u32, tile: u32, level: u32) -> Vec<TileAt> {
    tiles_in(
        width,
        height,
        tile,
        level,
        (0.0, 0.0, f64::from(width), f64::from(height)),
    )
}

/// Room left around a fitted picture, in points.
pub const FIT_MARGIN: f64 = 12.0;

/// The zoom that fits a `width` × `height` field in a `cw` × `ch` canvas,
/// a margin round it.
pub fn fit_zoom(width: u32, height: u32, (cw, ch): (f64, f64)) -> f64 {
    let (w, h) = (f64::from(width.max(1)), f64::from(height.max(1)));
    let zx = (cw - 2.0 * FIT_MARGIN).max(1.0) / w;
    let zy = (ch - 2.0 * FIT_MARGIN).max(1.0) / h;
    zx.min(zy).max(1e-4)
}

/// The zoom steps of − and +, and their limits.
pub const ZOOM_STEP: f64 = 1.25;
pub const ZOOM_MIN: f64 = 0.02;
pub const ZOOM_MAX: f64 = 16.0;

/// Where the picture's top left corner sits in the canvas, and its size,
/// for a field centred on source point `centre` (none: its middle).
pub fn plane(
    width: u32,
    height: u32,
    zoom: f64,
    (cw, ch): (f64, f64),
    centre: Option<(f64, f64)>,
) -> (f64, f64, f64, f64) {
    let (pw, ph) = (f64::from(width) * zoom, f64::from(height) * zoom);
    let (cx, cy) = clamp_centre(width, height, zoom, (cw, ch), centre);
    (cw / 2.0 - cx * zoom, ch / 2.0 - cy * zoom, pw, ph)
}

/// `centre` kept so the picture never leaves the canvas: centred along a
/// side it is narrower than, its edges never inside the canvas along one
/// it overflows.
pub fn clamp_centre(
    width: u32,
    height: u32,
    zoom: f64,
    (cw, ch): (f64, f64),
    centre: Option<(f64, f64)>,
) -> (f64, f64) {
    let (w, h) = (f64::from(width), f64::from(height));
    let (cx, cy) = centre.unwrap_or((w / 2.0, h / 2.0));
    let along = |c: f64, size: f64, room: f64| {
        let half = room / 2.0 / zoom;
        if size * zoom <= room {
            size / 2.0
        } else {
            c.clamp(half, size - half)
        }
    };
    (along(cx, w, cw), along(cy, h, ch))
}

/// The source pixel under canvas point (`px`, `py`), if the picture is
/// there.
pub fn pixel_at(
    width: u32,
    height: u32,
    (left, top): (f64, f64),
    zoom: f64,
    (px, py): (f64, f64),
) -> Option<(u32, u32)> {
    let x = ((px - left) / zoom).floor();
    let y = ((py - top) / zoom).floor();
    (x >= 0.0 && y >= 0.0 && x < f64::from(width) && y < f64::from(height))
        .then_some((x as u32, y as u32))
}

/// The source pixels on screen: (x0, y0, x1, y1).
pub fn visible(
    (left, top, _, _): (f64, f64, f64, f64),
    zoom: f64,
    (cw, ch): (f64, f64),
) -> (f64, f64, f64, f64) {
    (
        -left / zoom,
        -top / zoom,
        (cw - left) / zoom,
        (ch - top) / zoom,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_coarse_level_holds_the_field_in_one_tile() {
        assert_eq!(coarse_level(1024, 1024, 256), 2);
        assert_eq!(coarse_level(2048, 2048, 256), 3);
        assert_eq!(coarse_level(1000, 600, 256), 2);
        assert_eq!(coarse_level(200, 100, 256), 0);
        assert_eq!(coarse_level(14_336, 9_216, 256), 6);
    }

    #[test]
    fn fit_reads_a_few_tiles_and_actual_size_full_resolution() {
        // The drawings: a 1024 field at 59%, a 2048 field at 21%.
        assert_eq!(level_for(0.59, 2), 1);
        assert_eq!(level_for(0.21, 3), 2);
        assert_eq!(level_for(1.0, 3), 0);
        assert_eq!(level_for(4.0, 3), 0);
        assert_eq!(level_for(0.01, 3), 3);
        let tiles = all_tiles(1024, 1024, 256, 1);
        assert_eq!(tiles.len(), 4);
        assert_eq!(tiles[3].pixels(), (256, 256));
    }

    #[test]
    fn edge_tiles_are_smaller() {
        let tiles = all_tiles(1000, 600, 256, 0);
        assert_eq!(tiles.len(), 4 * 3);
        let last = tiles.last().unwrap();
        assert_eq!((last.x, last.y, last.w, last.h), (768, 512, 232, 88));
        assert_eq!(last.pixels(), (232, 88));
        let coarse = all_tiles(1000, 600, 256, 2);
        assert_eq!(coarse.len(), 1);
        assert_eq!(coarse[0].pixels(), (250, 150));
    }

    #[test]
    fn only_the_tiles_on_screen_are_asked_for() {
        let some = tiles_in(2048, 2048, 256, 0, (300.0, 0.0, 700.0, 200.0));
        assert_eq!(
            some.iter().map(|t| (t.tx, t.ty)).collect::<Vec<_>>(),
            vec![(1, 0), (2, 0)]
        );
        assert!(tiles_in(2048, 2048, 256, 0, (-50.0, -50.0, -1.0, -1.0)).is_empty());
    }

    #[test]
    fn the_picture_fits_centres_and_never_leaves_the_canvas() {
        let z = fit_zoom(1024, 1024, (768.0, 734.0));
        assert!((z - 710.0 / 1024.0).abs() < 1e-9);
        let (left, top, w, h) = plane(1024, 1024, z, (768.0, 734.0), None);
        assert!((left - (768.0 - w) / 2.0).abs() < 1e-9);
        assert!((top - 12.0).abs() < 1e-9 && (h - 710.0).abs() < 1e-9);
        // Zoomed in and pushed past the corner: the corner stays put.
        let (left, top, ..) = plane(1024, 1024, 2.0, (400.0, 300.0), Some((-500.0, -500.0)));
        assert_eq!((left, top), (0.0, 0.0));
        let (left, ..) = plane(1024, 1024, 2.0, (400.0, 300.0), Some((5000.0, 0.0)));
        assert_eq!(left, 400.0 - 2048.0);
        assert_eq!(
            pixel_at(1024, 1024, (10.0, 10.0), 0.5, (216.0, 154.0)),
            Some((412, 288))
        );
        assert_eq!(pixel_at(1024, 1024, (10.0, 10.0), 0.5, (5.0, 20.0)), None);
        let v = visible((-100.0, -50.0, 2048.0, 2048.0), 2.0, (400.0, 300.0));
        assert_eq!(v, (50.0, 25.0, 250.0, 175.0));
    }
}
