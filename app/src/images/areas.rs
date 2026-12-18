//! Areas and vessels from the daemon (`read_image_area_overlay`,
//! `docs/protocol.md`, Areas and vessels), drawn over a field: in the
//! Guide's small pictures and in the image view's Areas and vessels
//! section (question 538: a positive area shows as its edge in the
//! marker's colour, never a tint). Each tile is one 32-bit word a pixel:
//! 0 outside, 1 inside the tissue or a positive area, and for vessels and
//! their rings the vessel's number. Tiles are kept by the analysis's
//! revision and the layer, so a new measure is never drawn with old
//! masks. The edges are found here: a pixel inside whose neighbour is
//! outside, or another vessel.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use anyhow::{Result, ensure};
use nsh_core::element::ImageSrc;
use nsh_core::prelude::*;
use sandhill_proto::{
    Call, CellThreshold, CellThresholdMethod, ImageAreaLayer, ImageAreaSettings, ImageTile,
};

use super::geometry::{self, TileAt};
use super::outlines::{SELECTED, decode};
use super::paint::placed;
use crate::workbench::Workbench;

const IN_FLIGHT: usize = 3;
const KEPT: usize = 400;

/// Where a layer's tiles come from.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum AreaSource {
    /// The saved measure (`read_image_area_overlay`).
    #[default]
    Saved,
    /// The tissue pass, before any line (`read_image_tissue_preview_tile`,
    /// at the pass's revision).
    TissuePreview,
    /// A marker's edge at a line not yet saved
    /// (`read_image_area_line_tile`): the daemon sends the outline itself.
    Line {
        value: f64,
        settings: ImageAreaSettings,
    },
}

/// One layer drawn: which mask, in what colour, as an edge or a fill.
#[derive(Clone, Debug, PartialEq)]
pub struct AreaLayer {
    pub layer: ImageAreaLayer,
    pub source: AreaSource,
    pub channel: Option<u32>,
    pub colour: [u8; 3],
    /// A see-through fill (the coverage rings) rather than an edge.
    pub fill: bool,
    /// The tissue's edge is dashed.
    pub dashed: bool,
    /// Rings: the vessels whose ring is covered; the others' rings are
    /// grey.
    pub covered: Option<std::rc::Rc<std::collections::BTreeSet<u32>>>,
}

/// What a small picture asks for: a marker's area edge at a line. It is
/// drawn once the analysis is measured with that line; before, the
/// picture shows the field alone.
#[derive(Clone, Debug, PartialEq)]
pub struct AreaSpec {
    pub channel: u32,
    pub line: Option<f64>,
}

impl AreaSpec {
    pub fn edge(channel: u32, line: Option<f64>) -> Self {
        AreaSpec { channel, line }
    }
}

/// The layers over one field at one revision.
#[derive(Clone, Debug, PartialEq)]
pub struct AreaDraw {
    pub project: String,
    pub field: String,
    pub revision: u64,
    pub layers: Vec<AreaLayer>,
    /// The vessel picked, drawn in the selection's yellow.
    pub picked: Option<u32>,
}

impl AreaDraw {
    fn key(&self, layer: &AreaLayer, at: &TileAt) -> String {
        format!(
            "{}|{}|{}|{:?}|{:?}|{:?}|{}|{}|{}",
            self.project,
            self.field,
            self.revision,
            layer.source,
            layer.layer,
            layer.channel,
            at.level,
            at.tx,
            at.ty
        )
    }

    /// The daemon's call for `layer`'s tile at `at`.
    fn call(&self, layer: &AreaLayer, at: &TileAt) -> Option<Call> {
        let (project, revision, field) = (self.project.clone(), self.revision, self.field.clone());
        let (level, x, y) = (at.level, at.tx, at.ty);
        Some(match &layer.source {
            AreaSource::Saved => Call::ReadImageAreaOverlay {
                project,
                revision,
                field,
                layer: layer.layer,
                channel: layer.channel,
                level,
                x,
                y,
            },
            AreaSource::TissuePreview => Call::ReadImageTissuePreviewTile {
                project,
                revision,
                field,
                level,
                x,
                y,
            },
            AreaSource::Line { value, settings } => Call::ReadImageAreaLineTile {
                project,
                revision,
                field,
                settings: settings.clone(),
                threshold: CellThreshold {
                    channel: layer.channel?,
                    value: *value,
                    // The preview uses the value whatever the method.
                    method: CellThresholdMethod::Manual,
                },
                level,
                x,
                y,
            },
        })
    }
}

pub struct AreaTile {
    pub width: u32,
    pub height: u32,
    pub words: Vec<u32>,
}

impl AreaTile {
    pub fn word_at(&self, x: u32, y: u32) -> Option<u32> {
        if x >= self.width || y >= self.height {
            return None;
        }
        self.words.get((y * self.width + x) as usize).copied()
    }
}

enum Entry {
    Asking,
    Got(Rc<AreaTile>),
    Failed,
}

/// The window's area tiles.
#[derive(Clone)]
pub struct Areas {
    tiles: Rc<RefCell<HashMap<String, Entry>>>,
    in_flight: Rc<Cell<usize>>,
    pub arrived: Signal<u64>,
}

impl Default for Areas {
    fn default() -> Self {
        Self::new()
    }
}

impl Areas {
    pub fn new() -> Self {
        Areas {
            tiles: Rc::default(),
            in_flight: Rc::default(),
            arrived: signal(0),
        }
    }

    pub fn clear(&self) {
        self.tiles.borrow_mut().clear();
    }

    /// The tile at `at` for `layer`, tracked; asked for when missing.
    pub fn get(
        &self,
        wb: &Workbench,
        draw: &AreaDraw,
        layer: &AreaLayer,
        at: &TileAt,
    ) -> Option<Rc<AreaTile>> {
        let _ = self.arrived.get();
        let key = draw.key(layer, at);
        match self.tiles.borrow().get(&key) {
            Some(Entry::Got(t)) => return Some(t.clone()),
            Some(Entry::Asking) | Some(Entry::Failed) => return None,
            None => {}
        }
        if self.in_flight.get() >= IN_FLIGHT {
            return None;
        }
        let daemon = wb.daemon()?;
        let call = draw.call(layer, at)?;
        {
            let mut tiles = self.tiles.borrow_mut();
            if tiles.len() >= KEPT {
                tiles.retain(|_, e| matches!(e, Entry::Asking));
            }
            tiles.insert(key.clone(), Entry::Asking);
        }
        self.in_flight.set(self.in_flight.get() + 1);
        let me = self.clone();
        wb.task(async move {
            let got = fetch(&daemon, call).await;
            me.in_flight.set(me.in_flight.get().saturating_sub(1));
            me.tiles.borrow_mut().insert(
                key,
                match got {
                    Ok(t) => Entry::Got(Rc::new(t)),
                    Err(_) => Entry::Failed,
                },
            );
            me.arrived.update(|n| *n += 1);
        });
        None
    }

    /// The vessel under full-resolution pixel (x, y), from the vessels
    /// layer's tiles at full resolution.
    pub fn vessel_at(&self, draw: &AreaDraw, tile: u32, x: f64, y: f64) -> Option<u32> {
        if x < 0.0 || y < 0.0 {
            return None;
        }
        let layer = draw
            .layers
            .iter()
            .find(|l| l.layer == ImageAreaLayer::Vessels)?;
        let (x, y) = (x as u32, y as u32);
        let at = TileAt {
            level: 0,
            tx: x / tile,
            ty: y / tile,
            x: x / tile * tile,
            y: y / tile * tile,
            w: tile,
            h: tile,
        };
        match self.tiles.borrow().get(&draw.key(layer, &at)) {
            Some(Entry::Got(t)) => t.word_at(x - at.x, y - at.y).filter(|w| *w != 0),
            _ => None,
        }
    }
}

async fn fetch(daemon: &crate::daemon::Daemon, call: Call) -> Result<AreaTile> {
    let tile: ImageTile = daemon.call(call).await?;
    ensure!(
        tile.encoding == "u32le",
        "the daemon sent areas as {}, not u32le",
        tile.encoding
    );
    let expected = u64::from(tile.width) * u64::from(tile.height) * 4;
    let bytes = crate::media::fetch_bytes(daemon, tile.url, expected).await?;
    Ok(AreaTile {
        width: tile.width,
        height: tile.height,
        words: decode(&bytes),
    })
}

/// Whether pixel `i` of a `w` × `h` mask is on its region's edge: inside,
/// with a neighbour outside or in another region (the tile's own border
/// is not an edge, so tiles join without seams).
pub fn is_edge(words: &[u32], w: u32, h: u32, i: usize) -> bool {
    let v = words[i];
    if v == 0 {
        return false;
    }
    let (x, y) = ((i as u32) % w, (i as u32) / w);
    let near = |nx: i64, ny: i64| -> bool {
        if nx < 0 || ny < 0 || nx >= i64::from(w) || ny >= i64::from(h) {
            return false;
        }
        words[(ny as u32 * w + nx as u32) as usize] != v
    };
    let (x, y) = (i64::from(x), i64::from(y));
    near(x - 1, y) || near(x + 1, y) || near(x, y - 1) || near(x, y + 1)
}

/// A tile's layer as RGBA: its edges in the layer's colour (dashed for
/// the tissue), or a see-through fill; the picked vessel yellow. A line
/// not yet saved comes as its outline already.
pub fn rgba(tile: &AreaTile, layer: &AreaLayer, picked: Option<u32>) -> Vec<u8> {
    let (w, h) = (tile.width, tile.height);
    let mut out = vec![0_u8; tile.words.len() * 4];
    let [r, g, b] = layer.colour;
    let outline = matches!(layer.source, AreaSource::Line { .. });
    for (i, v) in tile.words.iter().enumerate() {
        if *v == 0 {
            continue;
        }
        let pick = picked.is_some_and(|p| p == *v) && layer.layer == ImageAreaLayer::Vessels;
        let c = if layer.fill {
            match &layer.covered {
                Some(set) if !set.contains(v) => Some([170, 170, 170, 80]),
                _ => Some([r, g, b, 90]),
            }
        } else if outline || is_edge(&tile.words, w, h, i) {
            let (x, y) = ((i as u32) % w, (i as u32) / w);
            if layer.dashed && ((x + y) / 4) % 2 == 1 {
                None
            } else {
                Some([r, g, b, 255])
            }
        } else {
            None
        };
        let c = match (c, pick) {
            (Some(_), true) => Some([SELECTED[0], SELECTED[1], SELECTED[2], 255]),
            (c, _) => c,
        };
        if let Some(c) = c {
            out[i * 4..i * 4 + 4].copy_from_slice(&c);
        }
    }
    out
}

/// The layers over a picture at (`left`, `top`) and `zoom` in a box
/// `cw` × `ch`, at `level`.
#[allow(clippy::too_many_arguments)]
pub fn overlay(
    wb: &Workbench,
    areas: &Areas,
    draw: &AreaDraw,
    field: (u32, u32),
    tile: u32,
    (left, top, zoom): (f64, f64, f64),
    (cw, ch): (f64, f64),
    level: u32,
) -> View {
    let mut out = view().absolute().top(px(0.0)).left(px(0.0)).size_full();
    let shown = geometry::visible((left, top, 0.0, 0.0), zoom, (cw, ch));
    for layer in &draw.layers {
        for at in geometry::tiles_in(field.0, field.1, tile, level, shown) {
            if let Some(t) = areas.get(wb, draw, layer, &at) {
                let src = ImageSrc::rgba(t.width, t.height, rgba(&t, layer, draw.picked));
                out = out.child(placed(src, &at, left, top, zoom));
            }
        }
    }
    out
}

/// A colour "#3d6dff" as RGB, grey when unreadable.
pub fn rgb(hex: &str) -> [u8; 3] {
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0xaaaaaa);
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_are_found_inside_a_region_next_to_the_outside() {
        // A 4 × 3 mask with a 2 × 2 square of 1s at (1, 0).
        let words = vec![0, 1, 1, 0, 0, 1, 1, 0, 0, 0, 0, 0];
        let edges: Vec<bool> = (0..words.len()).map(|i| is_edge(&words, 4, 3, i)).collect();
        assert!(!edges[0], "outside is never an edge");
        assert!(edges[1] && edges[5], "beside the outside");
        // The tile's own top border is not an edge, so tiles join.
        let words = vec![1, 1, 1, 1, 1, 1, 1, 1, 1];
        assert!(!is_edge(&words, 3, 3, 4));
        assert!(!is_edge(&words, 3, 3, 1));
    }

    #[test]
    fn two_vessels_touching_keep_their_own_edges() {
        let words = vec![3, 3, 4, 4];
        assert!(is_edge(&words, 4, 1, 1));
        assert!(is_edge(&words, 4, 1, 2));
        assert!(!is_edge(&words, 4, 1, 0));
    }

    #[test]
    fn the_picked_vessel_is_yellow_and_rings_fill() {
        let tile = AreaTile {
            width: 3,
            height: 1,
            words: vec![0, 7, 0],
        };
        let vessels = AreaLayer {
            layer: ImageAreaLayer::Vessels,
            source: AreaSource::Saved,
            channel: Some(1),
            colour: [1, 2, 3],
            fill: false,
            dashed: false,
            covered: None,
        };
        let px = rgba(&tile, &vessels, Some(7));
        assert_eq!(&px[4..8], &[SELECTED[0], SELECTED[1], SELECTED[2], 255]);
        let rings = AreaLayer {
            layer: ImageAreaLayer::Rings,
            fill: true,
            ..vessels
        };
        assert_eq!(&rgba(&tile, &rings, None)[4..8], &[1, 2, 3, 90]);
        let uncovered = AreaLayer {
            covered: Some(std::rc::Rc::new(std::collections::BTreeSet::from([9]))),
            ..rings
        };
        assert_eq!(&rgba(&tile, &uncovered, None)[4..8], &[170, 170, 170, 80]);
        assert_eq!(rgb("#3d6dff"), [0x3d, 0x6d, 0xff]);
    }
}
