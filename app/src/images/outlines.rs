//! Cell outlines from the daemon (`read_image_outlines`, `docs/protocol.md`,
//! Outlines), drawn over a field: in the Guide's small pictures and in the
//! image view. Each tile is one 32-bit word a pixel: the cell's ID in the
//! high 28 bits, bit 3 for an outline pixel, and the low bits its class
//! (1 found or negative, 2 positive or the first marker, 3 the second
//! marker, 5 both, 4 left out, 0 no measurement). Tiles are kept by the
//! analysis's revision, the trial choice, the layer (cells or their
//! nuclei, `read_image_nucleus_outlines`) and the lines, so a fix or a new
//! line is never drawn with old outlines. A cell's area and brightness
//! (`read_image_cell_details`) are kept the same way.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use anyhow::{Result, ensure};
use nsh_core::element::ImageSrc;
use nsh_core::prelude::*;
use sandhill_proto::{Call, CellThreshold, ImageCellDetails, ImageTile};

use super::geometry::{self, TileAt};
use super::paint::placed;
use crate::workbench::Workbench;

/// Outline tiles asked of the daemon at once.
const IN_FLIGHT: usize = 3;
/// Tiles kept before the oldest are forgotten.
const KEPT: usize = 400;

/// Which outlines show, and how.
#[derive(Clone, Debug, PartialEq)]
pub struct OutlineSpec {
    pub project: String,
    pub field: String,
    /// The analysis's revision: a fix or a new run draws new outlines.
    pub revision: u64,
    pub trial: bool,
    /// The classical way's outlines from an InstanSeg trial.
    pub classical: bool,
    pub manual: bool,
    /// Outlines by one marker's line, or (with `second`) by two.
    pub threshold: Option<CellThreshold>,
    pub second: Option<CellThreshold>,
    /// The markers' colours (first, second), as RGB.
    pub colours: [[u8; 3]; 2],
    /// Cells drawn in the selection's yellow.
    pub selected: Vec<u32>,
    /// The nuclei's outlines rather than the cells' (the same IDs).
    pub nucleus: bool,
}

impl OutlineSpec {
    pub fn new(project: String, field: String, revision: u64) -> Self {
        OutlineSpec {
            project,
            field,
            revision,
            trial: false,
            classical: false,
            manual: false,
            threshold: None,
            second: None,
            colours: [[0x2b, 0xff, 0x4f], [0xff, 0x2b, 0xd6]],
            selected: Vec::new(),
            nucleus: false,
        }
    }

    /// The tile's key: what decides its words (not the colours).
    fn key(&self, at: &TileAt) -> String {
        let line = |t: &Option<CellThreshold>| {
            t.as_ref()
                .map(|t| format!("{}:{}", t.channel, t.value))
                .unwrap_or_default()
        };
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.project,
            self.field,
            self.revision,
            self.trial,
            self.classical,
            if self.nucleus { "nucleus" } else { "cell" },
            line(&self.threshold),
            line(&self.second),
            at.level,
            at.tx,
            at.ty
        )
    }
}

/// One tile of outline words.
pub struct OutlineTile {
    pub width: u32,
    pub height: u32,
    pub words: Vec<u32>,
}

impl OutlineTile {
    /// The cell under (x, y) in this tile's pixels, if any.
    pub fn cell_at(&self, x: u32, y: u32) -> Option<u32> {
        self.word_at(x, y).map(|w| w >> 4)
    }

    /// The word under (x, y) when a cell is there: its ID in the high 28
    /// bits, its class in the low 3.
    pub fn word_at(&self, x: u32, y: u32) -> Option<u32> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let w = *self.words.get((y * self.width + x) as usize)?;
        (w >> 4 != 0).then_some(w)
    }
}

enum Entry {
    Asking,
    Got(Rc<OutlineTile>),
    Failed,
}

enum Details {
    Asking,
    Got(Option<ImageCellDetails>),
    Failed,
}

/// The window's outline tiles, and the cells' details read so far.
#[derive(Clone)]
pub struct Outlines {
    tiles: Rc<RefCell<HashMap<String, Entry>>>,
    details: Rc<RefCell<HashMap<String, Details>>>,
    in_flight: Rc<Cell<usize>>,
    /// Bumped as a tile arrives.
    pub arrived: Signal<u64>,
}

impl Default for Outlines {
    fn default() -> Self {
        Self::new()
    }
}

impl Outlines {
    pub fn new() -> Self {
        Outlines {
            tiles: Rc::default(),
            details: Rc::default(),
            in_flight: Rc::default(),
            arrived: signal(0),
        }
    }

    pub fn clear(&self) {
        self.tiles.borrow_mut().clear();
        self.details.borrow_mut().clear();
    }

    /// Cell `cell`'s area and brightness in `spec`'s field at its revision
    /// and run, tracked: `None` until read, then the daemon's answer (none
    /// for the background or an unknown ID).
    pub fn details(
        &self,
        wb: &Workbench,
        spec: &OutlineSpec,
        cell: u32,
    ) -> Option<Option<ImageCellDetails>> {
        let _ = self.arrived.get();
        let key = format!(
            "{}|{}|{}|{}|{}|{cell}",
            spec.project, spec.field, spec.revision, spec.trial, spec.classical
        );
        match self.details.borrow().get(&key) {
            Some(Details::Got(d)) => return Some(d.clone()),
            Some(Details::Asking) | Some(Details::Failed) => return None,
            None => {}
        }
        let daemon = wb.daemon()?;
        {
            let mut details = self.details.borrow_mut();
            if details.len() >= KEPT {
                details.retain(|_, d| matches!(d, Details::Asking));
            }
            details.insert(key.clone(), Details::Asking);
        }
        let call = Call::ReadImageCellDetails {
            project: spec.project.clone(),
            revision: spec.revision,
            field: spec.field.clone(),
            cell,
            trial: spec.trial,
            classical_trial: spec.classical,
        };
        let me = self.clone();
        wb.task(async move {
            let got = daemon.call::<Option<ImageCellDetails>>(call).await;
            me.details.borrow_mut().insert(
                key,
                match got {
                    Ok(d) => Details::Got(d),
                    Err(_) => Details::Failed,
                },
            );
            me.arrived.update(|n| *n += 1);
        });
        None
    }

    /// The tile at `at`, tracked; asked for when missing.
    pub fn get(&self, wb: &Workbench, spec: &OutlineSpec, at: &TileAt) -> Option<Rc<OutlineTile>> {
        let _ = self.arrived.get();
        let key = spec.key(at);
        match self.tiles.borrow().get(&key) {
            Some(Entry::Got(t)) => return Some(t.clone()),
            Some(Entry::Asking) | Some(Entry::Failed) => return None,
            None => {}
        }
        if self.in_flight.get() >= IN_FLIGHT {
            // Asked again when one arrives (the view reads `arrived`).
            return None;
        }
        let daemon = wb.daemon()?;
        {
            let mut tiles = self.tiles.borrow_mut();
            if tiles.len() >= KEPT {
                tiles.retain(|_, e| matches!(e, Entry::Asking));
            }
            tiles.insert(key.clone(), Entry::Asking);
        }
        self.in_flight.set(self.in_flight.get() + 1);
        let call = if spec.nucleus {
            Call::ReadImageNucleusOutlines {
                project: spec.project.clone(),
                field: spec.field.clone(),
                trial: spec.trial,
                level: at.level,
                x: at.tx,
                y: at.ty,
                threshold: spec.threshold.clone(),
                second_threshold: spec.second.clone(),
                classical_trial: spec.classical,
            }
        } else {
            Call::ReadImageOutlines {
                project: spec.project.clone(),
                field: spec.field.clone(),
                trial: spec.trial,
                level: at.level,
                x: at.tx,
                y: at.ty,
                threshold: spec.threshold.clone(),
                second_threshold: spec.second.clone(),
                classical_trial: spec.classical,
            }
        };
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

    /// The cell under full-resolution pixel (x, y) of `spec`'s field, from
    /// the tiles fetched at full resolution.
    pub fn cell_at(&self, spec: &OutlineSpec, tile: u32, x: f64, y: f64) -> Option<u32> {
        if x < 0.0 || y < 0.0 {
            return None;
        }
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
        match self.tiles.borrow().get(&spec.key(&at)) {
            Some(Entry::Got(t)) => t.cell_at(x - at.x, y - at.y),
            _ => None,
        }
    }
}

async fn fetch(daemon: &crate::daemon::Daemon, call: Call) -> Result<OutlineTile> {
    let tile: ImageTile = daemon.call(call).await?;
    ensure!(
        tile.encoding == "u32le",
        "the daemon sent outlines as {}, not u32le",
        tile.encoding
    );
    let expected = u64::from(tile.width) * u64::from(tile.height) * 4;
    let bytes = crate::media::fetch_bytes(daemon, tile.url, expected).await?;
    Ok(OutlineTile {
        width: tile.width,
        height: tile.height,
        words: decode(&bytes),
    })
}

/// Little-endian 32-bit words.
pub fn decode(bytes: &[u8]) -> Vec<u32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| u32::from_le_bytes(*b))
        .collect()
}

/// The selection's yellow.
pub const SELECTED: [u8; 3] = [0xff, 0xd8, 0x4d];

/// One outline pixel's colour and opacity, by its word.
pub fn colour(word: u32, spec: &OutlineSpec) -> Option<[u8; 4]> {
    if word & 8 == 0 {
        return None;
    }
    let id = word >> 4;
    if spec.selected.contains(&id) {
        let [r, g, b] = SELECTED;
        return Some([r, g, b, 255]);
    }
    if spec.manual {
        return Some(match word & 7 {
            1 => [70, 202, 255, 255],
            2 => [255, 220, 0, 255],
            3 => [255, 132, 15, 255],
            5 => [239, 43, 98, 255],
            4 => [150, 150, 150, 160],
            _ => [0, 255, 145, 255],
        });
    }
    let lines = spec.threshold.is_some();
    let [first, second] = spec.colours;
    Some(match word & 7 {
        1 if lines => [160, 160, 160, 200],
        1 => [255, 255, 255, 215],
        2 if lines => [first[0], first[1], first[2], 255],
        2 => [255, 255, 255, 215],
        3 => [second[0], second[1], second[2], 255],
        5 => [255, 255, 255, 255],
        4 => [255, 255, 255, 110],
        _ => [160, 160, 160, 150],
    })
}

/// A tile's outline pixels as RGBA, clear elsewhere.
pub fn rgba(tile: &OutlineTile, spec: &OutlineSpec) -> Vec<u8> {
    let mut out = vec![0_u8; tile.words.len() * 4];
    for (i, w) in tile.words.iter().enumerate() {
        if let Some(c) = colour(*w, spec) {
            out[i * 4..i * 4 + 4].copy_from_slice(&c);
        }
    }
    out
}

/// The outlines over a picture at (`left`, `top`) and `zoom` in a box
/// `cw` × `ch`, at `level` (full resolution draws them sharp).
#[allow(clippy::too_many_arguments)]
pub fn overlay(
    wb: &Workbench,
    outlines: &Outlines,
    spec: &OutlineSpec,
    field: (u32, u32),
    tile: u32,
    (left, top, zoom): (f64, f64, f64),
    (cw, ch): (f64, f64),
    level: u32,
) -> View {
    let mut out = view().absolute().top(px(0.0)).left(px(0.0)).size_full();
    let shown = geometry::visible((left, top, 0.0, 0.0), zoom, (cw, ch));
    for at in geometry::tiles_in(field.0, field.1, tile, level, shown) {
        if let Some(t) = outlines.get(wb, spec, &at) {
            let src = ImageSrc::rgba(t.width, t.height, rgba(&t, spec));
            out = out.child(placed(src, &at, left, top, zoom));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nuclei_are_kept_apart_from_the_cells() {
        let at = TileAt {
            level: 0,
            tx: 1,
            ty: 2,
            x: 256,
            y: 512,
            w: 256,
            h: 256,
        };
        let cells = OutlineSpec::new("/p".into(), "f1".into(), 7);
        let nuclei = OutlineSpec {
            nucleus: true,
            ..cells.clone()
        };
        assert_ne!(cells.key(&at), nuclei.key(&at));
        let tile = OutlineTile {
            width: 2,
            height: 1,
            words: vec![0, (9 << 4) | 8 | 2],
        };
        assert_eq!(tile.word_at(0, 0), None);
        assert_eq!(tile.word_at(1, 0), Some((9 << 4) | 8 | 2));
        assert_eq!(tile.cell_at(1, 0), Some(9));
        assert_eq!(tile.word_at(2, 0), None);
    }

    fn spec() -> OutlineSpec {
        OutlineSpec::new("/p".into(), "f".into(), 3)
    }

    #[test]
    fn words_read_little_endian_and_name_their_cell() {
        let words = [(7_u32 << 4) | 8 | 1, 0];
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        let tile = OutlineTile {
            width: 2,
            height: 1,
            words: decode(&bytes),
        };
        assert_eq!(tile.cell_at(0, 0), Some(7));
        assert_eq!(tile.cell_at(1, 0), None);
        assert_eq!(tile.cell_at(2, 0), None);
    }

    #[test]
    fn outline_pixels_take_their_class_colour() {
        let mut s = spec();
        // Inside a cell, not on its outline: clear.
        assert_eq!(colour((5 << 4) | 1, &s), None);
        // Found cells white; left out faint.
        assert_eq!(colour((5 << 4) | 8 | 1, &s), Some([255, 255, 255, 215]));
        assert_eq!(colour((5 << 4) | 8 | 4, &s).unwrap()[3], 110);
        // By a line: positive in the marker's colour, negative grey, both
        // white.
        s.threshold = Some(CellThreshold {
            channel: 1,
            value: 400.0,
            method: Default::default(),
        });
        assert_eq!(colour((5 << 4) | 8 | 2, &s), Some([0x2b, 0xff, 0x4f, 255]));
        assert_eq!(colour((5 << 4) | 8 | 1, &s), Some([160, 160, 160, 200]));
        assert_eq!(colour((5 << 4) | 8 | 5, &s), Some([255, 255, 255, 255]));
        // A selected cell is yellow whatever its class.
        s.selected = vec![5];
        assert_eq!(colour((5 << 4) | 8 | 2, &s), Some([0xff, 0xd8, 0x4d, 255]));
    }

    #[test]
    fn a_new_revision_or_line_is_a_new_tile() {
        let at = TileAt {
            level: 0,
            tx: 1,
            ty: 2,
            x: 256,
            y: 512,
            w: 256,
            h: 256,
        };
        let a = spec();
        let mut b = spec();
        b.revision = 4;
        assert_ne!(a.key(&at), b.key(&at));
        let mut c = spec();
        c.selected = vec![9];
        c.colours = [[0, 0, 0], [1, 1, 1]];
        assert_eq!(
            a.key(&at),
            c.key(&at),
            "colours and the selection redraw, not refetch"
        );
    }
}
