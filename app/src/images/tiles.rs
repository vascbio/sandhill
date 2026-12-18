//! The daemon's tiles, fetched and kept in the app. Every
//! `read_image_tile` starts a Python reader on the daemon (behind a few
//! permits), so tiles are asked for only while a view wants them, at most
//! [`IN_FLIGHT`] at once, the open picture's first and thumbnails in at
//! most [`THUMBS_IN_FLIGHT`] of those places; a queued tile no view wants
//! any more is never fetched. Each tile is one channel of raw values
//! (`f64le` from the daemon, kept as `f32`: whole numbers up to 2^24 stay
//! exact), cached by source, layer, channel, level and place, within
//! [`BUDGET_VALUES`].

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use anyhow::{Result, ensure};
use nsh_core::prelude::*;
use sandhill_proto::{Call, ImageLayer, ImageSource, ImageTile};

use super::geometry::TileAt;
use crate::workbench::Workbench;

/// Tiles asked of the daemon at once.
pub const IN_FLIGHT: usize = 4;
/// Of those, thumbnails' at most.
pub const THUMBS_IN_FLIGHT: usize = 2;
/// The raw values kept: 48 million (192 MB), about three 2048-pixel
/// fields of four channels at full resolution.
pub const BUDGET_VALUES: usize = 48 * 1024 * 1024;

/// Who wants a tile, in the order they are served.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Priority {
    /// The open picture.
    Main,
    /// A small view in the Guide.
    Small,
    /// A thumbnail in the strip.
    Thumb,
}

/// A layer as a key: the finding layer, the brightness layer, or slice z.
pub fn layer_key(layer: ImageLayer) -> i64 {
    match layer {
        ImageLayer::Finding => -1,
        ImageLayer::Brightness => -2,
        ImageLayer::Slice { z } => i64::from(z),
    }
}

fn layer_of(key: i64) -> ImageLayer {
    match key {
        -1 => ImageLayer::Finding,
        -2 => ImageLayer::Brightness,
        z => ImageLayer::Slice { z: z as u32 },
    }
}

/// A source as a key (its JSON, as the protocol writes it).
pub fn source_key(source: &ImageSource) -> String {
    serde_json::to_string(source).unwrap_or_default()
}

/// Tiles that aren't a source's own: the bleed card's control with its
/// bleed-through taken out (`read_image_bleed_preview_tile`), the tile
/// key's channel being the channel it reaches. Keyed by its JSON, as a
/// source is.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BleedPreview {
    pub project: String,
    pub revision: u64,
    pub field: String,
    pub source_channel: u32,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Keyed {
    bleed_preview: BleedPreview,
}

impl BleedPreview {
    /// Its tiles' key, in place of a source's.
    pub fn key(&self) -> String {
        serde_json::to_string(&Keyed {
            bleed_preview: self.clone(),
        })
        .unwrap_or_default()
    }
}

/// One tile of one channel.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TileKey {
    /// The source, as [`source_key`] writes it.
    pub source: Rc<str>,
    /// What else decides the tile's values ([`super::Opened::version`]):
    /// the projection, the sharpest slice, the slices summed and which
    /// plane each channel is, so a tile from before the Guide changed one
    /// of them is never shown.
    pub version: u64,
    pub layer: i64,
    pub channel: u32,
    pub at: TileAt,
}

impl TileKey {
    pub fn new(opened: &super::Opened, layer: ImageLayer, channel: u32, at: TileAt) -> Self {
        TileKey {
            source: opened.key.clone(),
            version: opened.version,
            layer: layer_key(layer),
            channel,
            at,
        }
    }
}

/// A tile's raw values, row by row.
#[derive(Debug, PartialEq)]
pub struct Tile {
    pub width: u32,
    pub height: u32,
    pub values: Arc<[f32]>,
}

impl Tile {
    /// The value at level pixel (`x`, `y`).
    pub fn at(&self, x: u32, y: u32) -> Option<f32> {
        (x < self.width && y < self.height).then(|| self.values[(y * self.width + x) as usize])
    }
}

/// Little-endian 64-bit floats as `f32`s.
pub fn decode(bytes: &[u8]) -> Vec<f32> {
    bytes
        .as_chunks::<8>()
        .0
        .iter()
        .map(|b| f64::from_le_bytes(*b) as f32)
        .collect()
}

/// What a view wants, while it shows.
struct Want {
    priority: Priority,
    keys: Vec<TileKey>,
}

struct Kept {
    tile: Rc<Tile>,
    used: u64,
}

#[derive(Default)]
struct Inner {
    cache: RefCell<HashMap<TileKey, Kept>>,
    values: Cell<usize>,
    clock: Cell<u64>,
    failed: RefCell<HashMap<TileKey, String>>,
    in_flight: RefCell<HashMap<TileKey, Priority>>,
    wants: RefCell<HashMap<u64, Want>>,
    next_want: Cell<u64>,
    /// Tiles fetched since the window opened (for the check aid).
    fetched: Cell<u64>,
}

/// The window's tiles. Cheap to clone.
#[derive(Clone)]
pub struct Tiles {
    inner: Rc<Inner>,
    /// Bumped as a tile arrives or fails: views waiting for tiles read it.
    pub arrived: Signal<u64>,
}

/// A view's want, given up when dropped.
pub struct WantHandle {
    tiles: Tiles,
    id: u64,
}

impl Drop for WantHandle {
    fn drop(&mut self) {
        self.tiles.inner.wants.borrow_mut().remove(&self.id);
    }
}

impl Tiles {
    pub fn new() -> Self {
        Tiles {
            inner: Rc::default(),
            arrived: signal(0),
        }
    }

    /// The tile, if fetched (tracked by [`Self::arrived`]).
    pub fn get(&self, key: &TileKey) -> Option<Rc<Tile>> {
        let _ = self.arrived.get();
        self.peek(key)
    }

    /// The tile, if fetched, untracked.
    pub fn peek(&self, key: &TileKey) -> Option<Rc<Tile>> {
        let mut cache = self.inner.cache.borrow_mut();
        let kept = cache.get_mut(key)?;
        let now = self.inner.clock.get() + 1;
        self.inner.clock.set(now);
        kept.used = now;
        Some(kept.tile.clone())
    }

    /// Why the tile couldn't be fetched (tracked).
    pub fn failure(&self, key: &TileKey) -> Option<String> {
        let _ = self.arrived.get();
        self.inner.failed.borrow().get(key).cloned()
    }

    /// Forgets every tile and failure (tiles on their way still land).
    pub fn clear(&self) {
        self.inner.cache.borrow_mut().clear();
        self.inner.failed.borrow_mut().clear();
        self.inner.values.set(0);
    }

    /// Forgets the failures for `source`, to try again.
    pub fn forget_failures(&self, source: &str) {
        self.inner
            .failed
            .borrow_mut()
            .retain(|k, _| &*k.source != source);
    }

    /// Tiles fetched from the daemon since the window opened.
    pub fn fetched(&self) -> u64 {
        self.inner.fetched.get()
    }

    /// Tiles being fetched now.
    pub fn in_flight(&self) -> usize {
        self.inner.in_flight.borrow().len()
    }

    /// Asks for `keys` while the returned handle lives; fetches start at
    /// once if there is room.
    pub fn want(&self, wb: &Workbench, priority: Priority, keys: Vec<TileKey>) -> WantHandle {
        let id = self.inner.next_want.get() + 1;
        self.inner.next_want.set(id);
        self.inner
            .wants
            .borrow_mut()
            .insert(id, Want { priority, keys });
        self.pump(wb);
        WantHandle {
            tiles: self.clone(),
            id,
        }
    }

    /// Puts a tile in the cache (the fetch's end; tests fill it directly).
    pub fn insert(&self, key: TileKey, tile: Tile) {
        let n = tile.values.len();
        let now = self.inner.clock.get() + 1;
        self.inner.clock.set(now);
        let old = self.inner.cache.borrow_mut().insert(
            key,
            Kept {
                tile: Rc::new(tile),
                used: now,
            },
        );
        let values = self.inner.values.get() + n - old.map_or(0, |k| k.tile.values.len());
        self.inner.values.set(values);
        self.trim();
        self.arrived.update(|n| *n += 1);
    }

    /// Drops the least recently used tiles no view wants until the cache
    /// is within its budget.
    fn trim(&self) {
        if self.inner.values.get() <= BUDGET_VALUES {
            return;
        }
        let wanted: HashSet<TileKey> = self
            .inner
            .wants
            .borrow()
            .values()
            .flat_map(|w| w.keys.iter().cloned())
            .collect();
        let mut cache = self.inner.cache.borrow_mut();
        let mut old: Vec<(u64, TileKey)> = cache
            .iter()
            .filter(|(k, _)| !wanted.contains(*k))
            .map(|(k, v)| (v.used, k.clone()))
            .collect();
        old.sort_by_key(|(used, _)| *used);
        let mut values = self.inner.values.get();
        for (_, key) in old {
            if values <= BUDGET_VALUES * 3 / 4 {
                break;
            }
            if let Some(kept) = cache.remove(&key) {
                values -= kept.tile.values.len();
            }
        }
        self.inner.values.set(values);
    }

    /// The next tile to fetch: the first wanted one not fetched, failed or
    /// on its way, by priority, then the newest want first.
    fn next(&self) -> Option<(TileKey, Priority)> {
        let in_flight = self.inner.in_flight.borrow();
        let thumbs = in_flight
            .values()
            .filter(|p| **p == Priority::Thumb)
            .count();
        let wants = self.inner.wants.borrow();
        let mut order: Vec<(&u64, &Want)> = wants.iter().collect();
        order.sort_by(|(a, wa), (b, wb)| wa.priority.cmp(&wb.priority).then(b.cmp(a)));
        let cache = self.inner.cache.borrow();
        let failed = self.inner.failed.borrow();
        for (_, want) in order {
            if want.priority == Priority::Thumb && thumbs >= THUMBS_IN_FLIGHT {
                continue;
            }
            for key in &want.keys {
                if !cache.contains_key(key)
                    && !failed.contains_key(key)
                    && !in_flight.contains_key(key)
                {
                    return Some((key.clone(), want.priority));
                }
            }
        }
        None
    }

    /// Starts fetches while there is room.
    pub fn pump(&self, wb: &Workbench) {
        let Some(daemon) = wb.daemon() else {
            return;
        };
        while self.inner.in_flight.borrow().len() < IN_FLIGHT {
            let Some((key, priority)) = self.next() else {
                break;
            };
            self.inner
                .in_flight
                .borrow_mut()
                .insert(key.clone(), priority);
            let tiles = self.clone();
            let again = wb.clone();
            let daemon = daemon.clone();
            wb.task(async move {
                let result = fetch(&daemon, &key).await;
                tiles.inner.in_flight.borrow_mut().remove(&key);
                match result {
                    Ok(tile) => {
                        tiles.inner.fetched.set(tiles.inner.fetched.get() + 1);
                        tiles.insert(key, tile);
                    }
                    Err(err) => {
                        tiles
                            .inner
                            .failed
                            .borrow_mut()
                            .insert(key, format!("{err:#}"));
                        tiles.arrived.update(|n| *n += 1);
                    }
                }
                tiles.pump(&again);
            });
        }
    }
}

impl Default for Tiles {
    fn default() -> Self {
        Self::new()
    }
}

/// The daemon's call for a tile: a source's own, or a bleed preview's.
fn tile_call(key: &TileKey) -> Result<Call> {
    let (level, x, y) = (key.at.level, key.at.tx, key.at.ty);
    if let Ok(source) = serde_json::from_str::<ImageSource>(&key.source) {
        return Ok(Call::ReadImageTile {
            source,
            layer: layer_of(key.layer),
            channel: key.channel,
            level,
            x,
            y,
        });
    }
    let Keyed { bleed_preview: p } = serde_json::from_str(&key.source)?;
    Ok(Call::ReadImageBleedPreviewTile {
        project: p.project,
        revision: p.revision,
        field: p.field,
        source_channel: p.source_channel,
        receiving_channel: key.channel,
        level,
        x,
        y,
    })
}

/// Asks the daemon for one tile, then reads its values through the page
/// server.
async fn fetch(daemon: &crate::daemon::Daemon, key: &TileKey) -> Result<Tile> {
    let tile: ImageTile = daemon.call(tile_call(key)?).await?;
    ensure!(
        tile.encoding == "f64le",
        "the daemon sent a tile as {}, not f64le",
        tile.encoding
    );
    let expected = u64::from(tile.width) * u64::from(tile.height) * 8;
    let bytes = crate::media::fetch_bytes(daemon, tile.url, expected).await?;
    Ok(Tile {
        width: tile.width,
        height: tile.height,
        values: decode(&bytes).into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_decode_little_endian_doubles() {
        let mut bytes = Vec::new();
        for v in [0.0_f64, 4095.0, 1.5, -2.0] {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        assert_eq!(decode(&bytes), vec![0.0, 4095.0, 1.5, -2.0]);
    }

    #[test]
    fn a_bleed_preview_asks_for_its_corrected_tile() {
        let preview = BleedPreview {
            project: "/p".into(),
            revision: 7,
            field: "f1".into(),
            source_channel: 1,
        };
        let key = TileKey {
            source: preview.key().into(),
            version: 0,
            layer: layer_key(ImageLayer::Finding),
            channel: 2,
            at: TileAt {
                level: 1,
                tx: 3,
                ty: 4,
                x: 0,
                y: 0,
                w: 0,
                h: 0,
            },
        };
        let call = serde_json::to_value(tile_call(&key).unwrap()).unwrap();
        assert_eq!(call["method"], "read_image_bleed_preview_tile");
        let p = &call["params"];
        assert_eq!(
            [
                &p["source_channel"],
                &p["receiving_channel"],
                &p["revision"],
                &p["level"],
                &p["x"],
                &p["y"]
            ],
            [1, 2, 7, 1, 3, 4].map(serde_json::Value::from).each_ref()
        );
        // A source's own tile still asks for itself.
        let own = TileKey {
            source: source_key(&ImageSource::Analysis {
                project: "/p".into(),
                field: "f1".into(),
            })
            .into(),
            ..key
        };
        let call = serde_json::to_value(tile_call(&own).unwrap()).unwrap();
        assert_eq!(call["method"], "read_image_tile");
    }

    #[test]
    fn layers_and_sources_key_as_the_protocol_writes_them() {
        for layer in [
            ImageLayer::Finding,
            ImageLayer::Brightness,
            ImageLayer::Slice { z: 4 },
        ] {
            assert_eq!(layer_of(layer_key(layer)), layer);
        }
        assert_eq!(
            source_key(&ImageSource::File {
                path: "/d/a.nd2".into(),
                series: 0
            }),
            r#"{"kind":"file","path":"/d/a.nd2","series":0}"#
        );
    }
}
