//! The image view (immunofluorescence phase 1; `docs/decisions/files.md`,
//! Microscope files, and `docs/design/ui/immunofluorescence/screens-page.html`,
//! section 6, approved on 2026-12-01): microscope pictures drawn here from
//! the daemon's tiles, in a file tab of their own.
//!
//! - From Files, `.czi`, `.lif`, `.nd2`, `.oir`, `.oib`, `.oif`, `.ims`,
//!   `.vsi`, OME-TIFF and TIFF ask the daemon first (`open_image`): a
//!   readable one shows here, a plain picture keeps today's preview,
//!   without `sandhill-imaging` the tab offers to make it (its review in
//!   the same tab), and a file no reader opens says why and how to export
//!   it (questions 477, 490 and 491).
//! - From the Guide, [`open_field`] opens an analysis's field as a tab
//!   after the Guide, the strip and the arrow keys moving between the
//!   analysis's fields in that tab; [`small_view`] is the step pages'
//!   small picture (question 488).
//!
//! The channels are mixed here, each in its colour with its brightness
//! range, from raw values kept in the app, so a brightness change never
//! asks the daemon again (questions 471 and 489).

pub mod area_view;
pub mod areas;
pub mod bar;
pub mod cells;
pub mod checks;
pub mod files;
pub mod geometry;
pub mod mix;
pub mod outlines;
pub mod paint;
pub mod pyramid;
pub mod regions;
pub mod review_hook;
pub mod small;
pub mod strip;
pub mod thumbs;
pub mod tiles;
pub mod view;
pub mod words;

#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Deref;
use std::rc::Rc;

use nsh_core::element::ImageSrc;
use nsh_core::prelude::*;
use sandhill_proto::{
    Call, GuidedAnalysis, GuidedImaging, ImageChannelUse, ImageField, ImageOpen, ImageProjection,
    ImageRange, ImageSource,
};

pub use small::small_view;
pub use strip::{Filter, Strip};
use tiles::Tiles;
pub use view::image_view;

use crate::workbench::Workbench;

/// What an image tab shows.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Asking the daemon.
    Opening,
    /// The picture.
    Ready,
    /// `sandhill-imaging` isn't on the device (`v-missing`).
    NeedsImaging,
    /// Its review, in the tab (`v-review`).
    Review,
    /// No reader opens the file: why, and how to export it.
    Unsupported { reason: String, export: String },
    /// The daemon couldn't answer.
    Failed(String),
}

/// A field as the daemon opened it (`ImageOpen::Ready`): the field, its
/// channels in the view's order with their colours, and the ranges.
#[derive(Clone, Debug, PartialEq)]
pub struct Opened {
    pub source: ImageSource,
    /// The source as a tile key.
    pub key: Rc<str>,
    /// What else decides the pixels ([`Opened::version_of`]), in the
    /// tile keys.
    pub version: u64,
    pub field: ImageField,
    /// The ranges the view starts from: the analysis's shared ranges, or
    /// a file's own.
    pub shared: Vec<ImageRange>,
    pub group: Option<String>,
    pub projection: ImageProjection,
    pub tile: u32,
    pub colours: Vec<[f32; 3]>,
    /// Each channel's histogram end ("of 0 to 4,095").
    pub tops: Vec<f64>,
    /// From Files: the file's readable series.
    pub series: Vec<ImageField>,
}

impl Opened {
    /// The view's form of a ready reply for `source`.
    pub fn from_reply(source: ImageSource, reply: ImageOpen) -> Option<Opened> {
        let ImageOpen::Ready {
            fields,
            ranges,
            projection,
            group,
            tile_size,
        } = reply
        else {
            return None;
        };
        let field = match &source {
            ImageSource::File { series, .. } => fields
                .iter()
                .find(|f| f.planes.first().is_some_and(|p| p.series == *series))
                .or(fields.first()),
            ImageSource::Analysis { .. } => fields.first(),
        }?
        .clone();
        let n = field.channels.len();
        let colours = field
            .channels
            .iter()
            .enumerate()
            .map(|(i, c)| mix::channel_colour(c, i, n))
            .collect();
        let tops = field
            .channels
            .iter()
            .enumerate()
            .map(|(i, c)| {
                mix::top_step(c).unwrap_or_else(|| {
                    let high = ranges
                        .get(i)
                        .or(field.ranges.get(i))
                        .map_or(1.0, |r| r.high);
                    (high * 1.25).max(1.0)
                })
            })
            .collect();
        let series = match source {
            ImageSource::File { .. } => fields,
            ImageSource::Analysis { .. } => Vec::new(),
        };
        Some(Opened {
            key: tiles::source_key(&source).into(),
            version: Opened::version_of(&field, projection),
            source,
            field,
            shared: ranges,
            group,
            projection,
            tile: tile_size.max(1),
            colours,
            tops,
            series,
        })
    }

    /// What decides a field's tiles besides its source: the projection,
    /// the sharpest slice and the slices summed (Your images' z-stack
    /// card), its size, and which file, series and channel each of the
    /// view's channels is (Channels can reorder them).
    pub fn version_of(field: &ImageField, projection: ImageProjection) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (projection == ImageProjection::Sharpest).hash(&mut h);
        (field.sharpest, field.sum_first, field.sum_count).hash(&mut h);
        (field.width, field.height, field.slices).hash(&mut h);
        for p in &field.planes {
            (&p.file, p.series, p.channel, &p.sha256).hash(&mut h);
        }
        h.finish()
    }

    /// The layer a slice shows: the finding layer, or slice `z`.
    pub fn layer(slice: Option<u32>) -> sandhill_proto::ImageLayer {
        match slice {
            Some(z) => sandhill_proto::ImageLayer::Slice { z },
            None => sandhill_proto::ImageLayer::Finding,
        }
    }

    /// The level holding the field in one tile.
    pub fn coarse(&self) -> u32 {
        geometry::coarse_level(self.field.width, self.field.height, self.tile)
    }

    /// What each channel is for in `record`'s analysis (Channels' "Use"):
    /// the marker whose name the daemon gave the channel, else, when every
    /// marker matched a channel, the marker in its place. None from Files.
    pub fn uses(&self, record: Option<&GuidedImaging>) -> Vec<Option<ImageChannelUse>> {
        let n = self.field.channels.len();
        let Some(record) = record else {
            return vec![None; n];
        };
        let map = &record.channel_map;
        self.field
            .channels
            .iter()
            .enumerate()
            .map(|(k, channel)| {
                channel
                    .name
                    .as_deref()
                    .filter(|name| !name.is_empty())
                    .and_then(|name| map.iter().find(|m| m.marker == name))
                    .or_else(|| (map.len() == n).then(|| map.get(k)).flatten())
                    .map(|m| m.use_as)
            })
            .collect()
    }

    /// Which channels start switched on: every one but those the analysis
    /// marks Not used (a transmitted-light channel would wash the picture).
    pub fn starts_on(&self, record: Option<&GuidedImaging>) -> Vec<bool> {
        self.uses(record)
            .into_iter()
            .map(|u| u != Some(ImageChannelUse::NotUsed))
            .collect()
    }
}

/// One image tab's document, kept while its tab is open (parked while
/// another tab shows).
#[derive(Clone)]
pub struct Doc(Rc<DocInner>);

impl PartialEq for Doc {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Deref for Doc {
    type Target = DocInner;
    fn deref(&self) -> &DocInner {
        &self.0
    }
}

pub struct DocInner {
    /// Its tab: the file's path in the project.
    pub rel: Signal<String>,
    /// The file's full path on its device.
    pub path: Signal<String>,
    /// The analysis it belongs to, if any (its project's path).
    pub project: Signal<Option<String>>,
    pub state: Signal<State>,
    pub source: Signal<Option<ImageSource>>,
    pub opened: Signal<Option<Rc<Opened>>>,
    /// Each channel's shown range, in raw units.
    pub ranges: Signal<Vec<ImageRange>>,
    /// Each channel switched on.
    pub on: Signal<Vec<bool>>,
    /// In an analysis: the same range for every field (question 489).
    pub same: Signal<bool>,
    /// With many channels, those not used are listed too (Show Other
    /// Channels…).
    pub others: Signal<bool>,
    /// The slice shown (zero-based); none: the projection.
    pub slice: Signal<Option<u32>>,
    /// Points per source pixel; none fits the picture.
    pub zoom: Signal<Option<f64>>,
    /// The source point at the canvas's middle; none: the field's.
    pub centre: Signal<Option<(f64, f64)>>,
    /// The hand tool: dragging moves the picture.
    pub hand: Signal<bool>,
    /// The canvas's size in points.
    pub canvas: Signal<(f64, f64)>,
    /// The source pixel under the pointer.
    pub pointer: Signal<Option<(u32, u32)>>,
    /// The raw values at a pixel, in the channels' order.
    pub values: Signal<Option<Reading>>,
    /// The analysis record, in an analysis.
    pub record: Signal<Option<Rc<GuidedImaging>>>,
    pub strip: Signal<Option<Rc<Strip>>>,
    pub filter: Signal<Filter>,
    /// Cells over the picture: shown, by what, the fixing tool.
    pub cells: cells::CellsUi,
    /// Regions over the picture: shown, the tool, the shape and name.
    pub regions: regions::RegionsUi,
    /// Areas and vessels over the picture: shown, the layers, the vessel.
    pub areas: area_view::AreasUi,
    /// Display copies for a large file's channels in use.
    pub pyramid: pyramid::PyramidUi,
    /// The view's root, for the keyboard.
    pub root: ElementRef,
    /// The right side's scroller (`image panel Y` in the check commands).
    pub side: ElementRef,
    /// Counts the opens: an older one's answer is dropped.
    load: Cell<u64>,
}

impl Doc {
    fn new(wb: &Workbench, rel: &str, path: &str) -> Doc {
        wb.in_window(|| {
            Doc(Rc::new(DocInner {
                rel: signal(rel.to_string()),
                path: signal(path.to_string()),
                project: signal(None),
                state: signal(State::Opening),
                source: signal(None),
                opened: signal_with(None, SignalEquals::Never),
                ranges: signal(Vec::new()),
                on: signal(Vec::new()),
                same: signal(true),
                others: signal(false),
                slice: signal(None),
                zoom: signal(None),
                centre: signal(None),
                hand: signal(false),
                canvas: signal((0.0, 0.0)),
                pointer: signal(None),
                values: signal(None),
                record: signal_with(None, SignalEquals::Never),
                strip: signal_with(None, SignalEquals::Never),
                filter: signal(Filter::All),
                cells: cells::CellsUi::new(),
                regions: regions::RegionsUi::new(),
                areas: area_view::AreasUi::new(),
                pyramid: pyramid::PyramidUi::new(),
                root: element_ref(),
                side: element_ref(),
                load: Cell::new(0),
            }))
        })
    }

    /// Whether it is an analysis's field.
    pub fn in_analysis(&self) -> bool {
        self.project.with(Option::is_some)
    }

    /// The analysis field shown, if any.
    pub fn field_id(&self) -> Option<String> {
        match self.source.get_untracked()? {
            ImageSource::Analysis { field, .. } => Some(field),
            ImageSource::File { .. } => None,
        }
    }

    /// The layer shown.
    pub fn layer(&self) -> sandhill_proto::ImageLayer {
        Opened::layer(self.slice.get())
    }

    /// Takes the analysis record: the strip follows it, without the
    /// warnings a correction has dealt with ([`corrected_checks`]).
    fn set_record(&self, imaging: Option<GuidedImaging>, done: &[&str]) {
        let strip = imaging.as_ref().map(|i| Rc::new(Strip::corrected(i, done)));
        let on = self.opened.get_untracked().and_then(|opened| {
            let before = self.record.with_untracked(|r| opened.uses(r.as_deref()));
            follow_uses(
                self.on.get_untracked(),
                &before,
                &opened.uses(imaging.as_ref()),
            )
        });
        batch(|| {
            self.record.set(imaging.map(Rc::new));
            self.strip.set(strip);
            if let Some(on) = on {
                self.on.set(on);
            }
        });
    }
}

/// The ticks after Channels changed what the channels are for: one newly
/// marked Not used goes off, and one taken back into use comes on; ticks
/// set by hand stay otherwise. None when nothing changes.
pub(crate) fn follow_uses(
    mut on: Vec<bool>,
    before: &[Option<ImageChannelUse>],
    after: &[Option<ImageChannelUse>],
) -> Option<Vec<bool>> {
    if on.len() != before.len() || before.len() != after.len() || before == after {
        return None;
    }
    let not_used = |u: &Option<ImageChannelUse>| *u == Some(ImageChannelUse::NotUsed);
    let mut changed = false;
    for (i, (b, a)) in before.iter().zip(after).enumerate() {
        let to = match (not_used(b), not_used(a)) {
            (false, true) => false,
            (true, false) => true,
            _ => continue,
        };
        changed |= on[i] != to;
        on[i] = to;
    }
    changed.then_some(on)
}

/// A mixed tile's key: the source, layer and place.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct MixKey {
    pub source: Rc<str>,
    pub version: u64,
    pub layer: i64,
    pub at: geometry::TileAt,
    /// Thumbnails mix a smaller copy.
    pub small: bool,
    /// One channel alone in grey (the Report's pictures for the paper),
    /// kept apart from the merge of the same tile.
    pub grey: Option<usize>,
}

/// The raw values at a full-resolution pixel, in the channels' order.
pub type Reading = ((u32, u32), Vec<f64>);

/// An `open_image` reply kept for a source.
#[derive(Default)]
struct Reply {
    /// The last answer, kept while a newer one is asked for.
    opened: Option<Rc<Opened>>,
    /// Asked, not answered yet.
    asking: bool,
    /// The analysis changed since: asked again when next wanted.
    stale: bool,
}

/// `open_image` replies by source key.
type Replies = HashMap<Rc<str>, Reply>;

/// An analysis's record kept for the small views, by project.
#[derive(Default)]
struct Record {
    record: Option<Rc<GuidedImaging>>,
    asking: bool,
    stale: bool,
}

/// A sample's stand-in name while names are hidden (`names`, from
/// `images_hidden_names`). The daemon gives letters to the samples of the
/// sample table only; the no-primary control is "Control", as Positive
/// cells calls it.
pub fn hidden_name(names: &std::collections::BTreeMap<String, String>, sample: &str) -> String {
    names
        .get(sample)
        .cloned()
        .unwrap_or_else(|| "Control".to_string())
}

/// The window's image tabs and what they share.
#[derive(Clone)]
pub struct Images {
    /// The image tab shown in the editor, if any.
    pub doc: Signal<Option<Doc>>,
    parked: Rc<RefCell<HashMap<String, Doc>>>,
    pub tiles: Tiles,
    /// `open_image` replies by source (the strip's thumbnails and the
    /// Guide's small views need each field's channels and ranges).
    opens: Rc<RefCell<Replies>>,
    /// The analyses' records for the small views (which channels are Not
    /// used), by project.
    records: Rc<RefCell<HashMap<String, Record>>>,
    /// Bumped as a reply or record arrives.
    pub opened: Signal<u64>,
    /// Mixed tiles, by place, with the mix they were made for.
    pub(crate) mixed: Rc<RefCell<HashMap<MixKey, (u64, ImageSrc)>>>,
    /// Cell outlines from Find the cells (phase 2).
    pub outlines: outlines::Outlines,
    /// Areas and vessels from Positive areas (phase 3).
    pub areas: areas::Areas,
    /// Name a Region… in Image quality: the next field shown opens with
    /// Name a Region picked.
    pub region_next: Rc<Cell<bool>>,
    /// The analysis field shown last, as (project, field): Save for
    /// QuPath's This field.
    pub last_field: Rc<RefCell<Option<(String, String)>>>,
    /// Place Squares…: the next field shown opens with this vessel
    /// marker's counting squares to place.
    pub squares_next: Rc<Cell<Option<u32>>>,
    /// A row of Positive areas' squares table: the counting square the
    /// view zooms to once its field is open.
    pub square_next: Signal<Option<SquareAsk>>,
    /// Each square's automatic counts, for the Areas and vessels section.
    pub square_counts: area_view::SquareCounts,
}

/// A counting square to show, from a row of Positive areas' squares
/// table.
#[derive(Clone, Debug, PartialEq)]
pub struct SquareAsk {
    pub field: String,
    pub id: String,
    /// Left, top, right and bottom, in full-resolution pixels.
    pub bounds: [f64; 4],
}

impl Default for Images {
    fn default() -> Self {
        Self::new()
    }
}

impl Images {
    pub fn new() -> Self {
        Images {
            doc: signal_with(None, SignalEquals::Never),
            parked: Rc::default(),
            tiles: Tiles::new(),
            opens: Rc::default(),
            records: Rc::default(),
            opened: signal(0),
            mixed: Rc::default(),
            outlines: outlines::Outlines::new(),
            areas: areas::Areas::new(),
            region_next: Rc::new(Cell::new(false)),
            squares_next: Rc::new(Cell::new(None)),
            square_next: signal_with(None, SignalEquals::Never),
            square_counts: area_view::SquareCounts::new(),
            last_field: Rc::default(),
        }
    }

    /// An analysis field's tab name while the samples' names are hidden
    /// (`names`, from `images_hidden_names`): the sample's stand-in name and
    /// the field's number in it.
    pub fn hidden_tab_name(
        &self,
        rel: &str,
        names: &std::collections::BTreeMap<String, String>,
    ) -> Option<String> {
        let doc = self
            .doc
            .get_untracked()
            .filter(|d| d.rel.get_untracked() == rel)
            .or_else(|| self.parked.borrow().get(rel).cloned())?;
        let field = doc.field_id()?;
        let strip = doc.strip.get_untracked()?;
        let sample = &strip.field(&field)?.sample;
        let (index, _) = strip.in_sample(&field).unwrap_or((0, 1));
        Some(format!(
            "{} · field {}",
            hidden_name(names, sample),
            index + 1
        ))
    }

    /// Whether an image tab shows.
    pub fn shown(&self) -> bool {
        self.doc.with(Option::is_some)
    }

    /// Everything forgotten, as the window empties or another project (or
    /// connection) takes it.
    pub fn reset(&self) {
        self.parked.borrow_mut().clear();
        self.opens.borrow_mut().clear();
        self.records.borrow_mut().clear();
        self.mixed.borrow_mut().clear();
        self.tiles.clear();
        self.outlines.clear();
        self.areas.clear();
    }

    /// The shown document emptied from the editor (`close_notebook`): kept
    /// for its tab while the tab stays open.
    pub fn close(&self, wb: &Workbench) {
        let doc = self.doc.get_untracked();
        if doc.is_some() {
            self.doc.set(None);
        }
        let tabs = wb.tabs.get_untracked();
        let mut parked = self.parked.borrow_mut();
        if let Some(doc) = doc {
            let rel = doc.rel.get_untracked();
            if tabs.contains(&rel) {
                parked.insert(rel, doc);
            }
        }
        parked.retain(|rel, _| tabs.contains(rel));
        drop(parked);
        // Keep the mixed tiles' memory to what can show soon.
        let mut mixed = self.mixed.borrow_mut();
        if mixed.len() > 512 {
            mixed.clear();
        }
    }

    /// The reply for `source`, if asked for and answered (tracked by
    /// [`Self::opened`]).
    pub fn opened_for(&self, source: &ImageSource) -> Option<Rc<Opened>> {
        let _ = self.opened.get();
        let key: Rc<str> = tiles::source_key(source).into();
        self.opens.borrow().get(&key).and_then(|r| r.opened.clone())
    }

    /// Asks the daemon to open `source` unless it has answered since the
    /// analysis last changed (no reader runs for an analysis's field; it
    /// takes one of the daemon's reader permits). The last answer stays
    /// until the new one comes.
    pub fn ensure_open(&self, wb: &Workbench, source: &ImageSource) {
        let key: Rc<str> = tiles::source_key(source).into();
        let ask = self
            .opens
            .borrow()
            .get(&key)
            .is_none_or(|r| r.stale && !r.asking);
        if !ask {
            return;
        }
        let Some(daemon) = wb.daemon() else {
            return;
        };
        self.opens
            .borrow_mut()
            .entry(key.clone())
            .or_default()
            .asking = true;
        let images = self.clone();
        let source = source.clone();
        wb.task(async move {
            let reply = daemon
                .call::<ImageOpen>(Call::OpenImage {
                    source: source.clone(),
                })
                .await;
            let opened = reply.ok().and_then(|r| Opened::from_reply(source, r));
            // Not readable: the last answer (or none: a black thumbnail)
            // stays, and it is not asked again until the analysis changes,
            // so views waiting on it never ask in a loop.
            let mut opens = images.opens.borrow_mut();
            let entry = opens.entry(key).or_default();
            entry.asking = false;
            entry.stale = false;
            let changed = opened.is_some();
            if let Some(opened) = opened {
                entry.opened = Some(Rc::new(opened));
            }
            drop(opens);
            if changed {
                images.opened.update(|n| *n += 1);
            }
        });
    }

    /// Asks again for `source` when next wanted, its last answer kept
    /// until then (a small view built again).
    pub fn refresh(&self, source: &ImageSource) {
        let key: Rc<str> = tiles::source_key(source).into();
        if let Some(entry) = self.opens.borrow_mut().get_mut(&key) {
            entry.stale = true;
        }
    }

    /// Puts a reply in the cache (an open's answer; tests fill it).
    pub fn remember(&self, opened: Rc<Opened>) {
        let mut opens = self.opens.borrow_mut();
        let entry = opens.entry(opened.key.clone()).or_default();
        entry.opened = Some(opened);
        entry.stale = false;
        drop(opens);
        self.opened.update(|n| *n += 1);
    }

    /// Marks every reply of `project`'s analysis, and its record, to be
    /// asked again.
    fn stale_in(&self, project: &str) {
        let project = project.trim_end_matches('/');
        for (key, entry) in self.opens.borrow_mut().iter_mut() {
            if let Ok(ImageSource::Analysis { project: p, .. }) =
                serde_json::from_str::<ImageSource>(key)
                && p.trim_end_matches('/') == project
            {
                entry.stale = true;
            }
        }
        if let Some(entry) = self.records.borrow_mut().get_mut(project) {
            entry.stale = true;
        }
    }

    /// `project`'s analysis record, if read (tracked by [`Self::opened`]).
    pub fn record_for(&self, project: &str) -> Option<Rc<GuidedImaging>> {
        let _ = self.opened.get();
        self.records
            .borrow()
            .get(project.trim_end_matches('/'))
            .and_then(|r| r.record.clone())
    }

    /// Reads `project`'s analysis record unless read since it last
    /// changed; the last one stays until the new one comes.
    pub fn ensure_record(&self, wb: &Workbench, project: &str) {
        let project = project.trim_end_matches('/').to_string();
        let ask = self
            .records
            .borrow()
            .get(&project)
            .is_none_or(|r| r.stale && !r.asking);
        if !ask {
            return;
        }
        let Some(daemon) = wb.daemon() else {
            return;
        };
        self.records
            .borrow_mut()
            .entry(project.clone())
            .or_default()
            .asking = true;
        let images = self.clone();
        wb.task(async move {
            let read = daemon
                .call::<GuidedAnalysis>(Call::GuidedRead {
                    project: project.clone(),
                })
                .await;
            let imaging = read.ok().and_then(|a| a.imaging).map(|b| Rc::new(*b));
            let mut records = images.records.borrow_mut();
            let entry = records.entry(project).or_default();
            entry.asking = false;
            entry.stale = false;
            let changed = imaging.is_some();
            if imaging.is_some() {
                entry.record = imaging;
            }
            drop(records);
            if changed {
                images.opened.update(|n| *n += 1);
            }
        });
    }

    /// Keeps `project`'s record as a tab read it (tests fill it too).
    pub fn remember_record(&self, project: &str, record: Rc<GuidedImaging>) {
        let mut records = self.records.borrow_mut();
        let entry = records
            .entry(project.trim_end_matches('/').to_string())
            .or_default();
        entry.record = Some(record);
        entry.stale = false;
        drop(records);
        self.opened.update(|n| *n += 1);
    }
}

/// The analysis at `project` changed (the Guide saved Your images,
/// Channels or Image quality, or a reader or quality job ended): its
/// fields' replies are asked for again as they show, the open tab of one
/// of its fields reads its record and picture again, and a parked one
/// does as it shows. Pictures stay until the new ones come.
pub fn analysis_changed(wb: &Workbench, project: &str) {
    wb.images.stale_in(project);
    wb.images.opened.update(|n| *n += 1);
    let Some(doc) = wb.images.doc.get_untracked() else {
        return;
    };
    let Some(own) = doc.project.get_untracked() else {
        return;
    };
    if own.trim_end_matches('/') == project.trim_end_matches('/') {
        reread(wb, &doc);
    }
}

/// An analysis tab's record and reply read again.
fn reread(wb: &Workbench, doc: &Doc) {
    let Some(project) = doc.project.get_untracked() else {
        return;
    };
    refresh_record(wb, doc, project);
    if let Some(source) = doc.source.get_untracked() {
        open_source(wb, doc, source);
    }
}

/// Called first by `open_file_now`: opens `rel` (`path` on the device)
/// when it is an image tab put aside or a microscope file, and says so.
pub fn open_from_files(wb: &Workbench, rel: &str, path: &str) -> bool {
    let parked = wb.images.parked.borrow_mut().remove(rel);
    if let Some(doc) = parked {
        show_doc(wb, doc);
        return true;
    }
    if !files::is_microscope(rel) {
        return false;
    }
    let doc = Doc::new(wb, rel, path);
    batch(|| {
        wb.begin_document(rel);
        wb.images.doc.set(Some(doc.clone()));
    });
    start(wb, &doc, None);
    true
}

/// A parked document shown again; an analysis's reads its record and
/// reply again (the Guide may have changed them while it was parked).
fn show_doc(wb: &Workbench, doc: Doc) {
    let rel = doc.rel.get_untracked();
    batch(|| {
        wb.begin_document(&rel);
        wb.images.doc.set(Some(doc.clone()));
    });
    reread(wb, &doc);
    focus(&doc);
}

/// Opens the field of a counting square (as [`open_field`]); the view
/// zooms to the square once the field is there.
pub fn open_square(wb: &Workbench, project: String, ask: SquareAsk) {
    let field = ask.field.clone();
    wb.images.square_next.set(Some(ask));
    open_field(wb, project, field);
}

/// Opens the analysis's `field` as a tab after the Guide (from the
/// Guide's pages): the tab is named after the field's first plane file,
/// and the strip and keys move between the analysis's fields in it.
pub fn open_field(wb: &Workbench, project: String, field: String) {
    let Some(daemon) = wb.daemon() else {
        return;
    };
    let wb2 = wb.clone();
    wb.task(async move {
        let read = daemon
            .call::<GuidedAnalysis>(Call::GuidedRead {
                project: project.clone(),
            })
            .await;
        let (imaging, done) = match read {
            Ok(analysis) => (
                analysis.imaging.as_deref().cloned(),
                corrected_checks(&analysis),
            ),
            Err(err) => {
                wb2.notice
                    .problem(format!("The field couldn’t be opened: {err:#}"));
                return;
            }
        };
        let Some(imaging) = imaging else {
            wb2.notice
                .problem("This project has no immunofluorescence analysis.".to_string());
            return;
        };
        let Some(file) = imaging
            .fields
            .iter()
            .find(|f| f.id == field)
            .and_then(|f| f.planes.first())
            .map(|p| p.file.clone())
        else {
            wb2.notice
                .problem("This field isn’t in the analysis.".to_string());
            return;
        };
        let rel = tab_rel(&wb2, &project, &file);
        let path = format!("{}/{}", project.trim_end_matches('/'), file);
        wb2.layout.reveal_middle();
        // Its tab, if open (from the Guide or from Files), moves to the
        // field; else a new tab.
        let shown = wb2
            .images
            .doc
            .get_untracked()
            .filter(|d| d.rel.get_untracked() == rel);
        let parked = wb2.images.parked.borrow_mut().remove(&rel);
        if let Some(doc) = shown.or(parked) {
            if wb2.images.doc.get_untracked().as_ref() != Some(&doc) {
                show_doc(&wb2, doc.clone());
            }
            // Its tab comes in front of the Guide, as a press on it does.
            wb2.guide.selected.set(false);
            doc.project.set(Some(project.clone()));
            doc.set_record(Some(imaging), &done);
            go_field(&wb2, &doc, &field);
            return;
        }
        let doc = Doc::new(&wb2, &rel, &path);
        batch(|| {
            wb2.begin_document(&rel);
            wb2.images.doc.set(Some(doc.clone()));
        });
        doc.project.set(Some(project.clone()));
        doc.set_record(Some(imaging), &done);
        start(
            &wb2,
            &doc,
            Some(ImageSource::Analysis {
                project,
                field: field.clone(),
            }),
        );
    });
}

/// The tab's path for an analysis file: relative to the open project
/// when the analysis is it.
fn tab_rel(wb: &Workbench, project: &str, file: &str) -> String {
    match wb.project_path() {
        Some(open) if open.trim_end_matches('/') == project.trim_end_matches('/') => {
            file.to_string()
        }
        _ => format!("{}/{}", project.trim_end_matches('/'), file),
    }
}

/// Opens the document's picture: `source`, else (from Files) its
/// analysis field when the project's analysis has the file, else the file
/// itself.
fn start(wb: &Workbench, doc: &Doc, source: Option<ImageSource>) {
    let Some(daemon) = wb.daemon() else {
        return;
    };
    let wb2 = wb.clone();
    let doc2 = doc.clone();
    wb.task(async move {
        let source = match source {
            Some(source) => source,
            None => {
                let rel = doc2.rel.get_untracked();
                let path = doc2.path.get_untracked();
                let mut found = None;
                if let Some(project) = wb2.project_path()
                    && let Ok(analysis) = daemon
                        .call::<GuidedAnalysis>(Call::GuidedRead {
                            project: project.clone(),
                        })
                        .await
                    && let Some(imaging) = analysis.imaging.as_deref()
                    && let Some(field) = imaging
                        .fields
                        .iter()
                        .find(|f| f.planes.first().is_some_and(|p| p.file == rel))
                {
                    found = Some(ImageSource::Analysis {
                        project: project.clone(),
                        field: field.id.clone(),
                    });
                    doc2.project.set(Some(project));
                    doc2.set_record(Some(imaging.clone()), &corrected_checks(&analysis));
                }
                if found.is_none() {
                    files::read_folder(&wb2, &rel);
                }
                found.unwrap_or(ImageSource::File { path, series: 0 })
            }
        };
        open_source(&wb2, &doc2, source);
    });
}

/// Asks the daemon for `source` and shows what it answers.
pub fn open_source(wb: &Workbench, doc: &Doc, source: ImageSource) {
    if let ImageSource::Analysis { project, field } = &source {
        wb.images
            .last_field
            .replace(Some((project.clone(), field.clone())));
    }
    let Some(daemon) = wb.daemon() else {
        return;
    };
    let load = doc.load.get() + 1;
    doc.load.set(load);
    wb.images.tiles.forget_failures(&tiles::source_key(&source));
    if doc.opened.with_untracked(Option::is_none) {
        doc.state.set(State::Opening);
    }
    let wb2 = wb.clone();
    let doc2 = doc.clone();
    wb.task(async move {
        let reply = daemon
            .call::<ImageOpen>(Call::OpenImage {
                source: source.clone(),
            })
            .await;
        if doc2.load.get() != load {
            return;
        }
        answer(&wb2, &doc2, source, reply.map_err(|e| format!("{e:#}")));
    });
}

/// What the daemon answered for the document's `source`.
pub fn answer(wb: &Workbench, doc: &Doc, source: ImageSource, reply: Result<ImageOpen, String>) {
    let rel = doc.rel.get_untracked();
    let choice = match &reply {
        Ok(reply) => files::after_open(&rel, reply),
        // A picture already shown stays, with a notice; else a file says
        // what went wrong, or a TIFF goes to today's preview.
        Err(err) if doc.opened.with_untracked(Option::is_some) => {
            wb.notice
                .problem(format!("This field couldn’t be opened: {err}"));
            return;
        }
        Err(err) => files::after_failure(&rel, err.clone()),
    };
    match choice {
        files::AfterOpen::Failed(err) => doc.state.set(State::Failed(err)),
        files::AfterOpen::Preview => {
            // Today's preview: the tab becomes a picture's.
            let path = doc.path.get_untracked();
            if wb.images.doc.get_untracked().as_ref() == Some(doc) {
                wb.images.doc.set(None);
            }
            wb.open_media_now(rel, path);
        }
        files::AfterOpen::Missing => doc.state.set(State::NeedsImaging),
        files::AfterOpen::Unsupported { reason, export } => {
            doc.state.set(State::Unsupported { reason, export })
        }
        files::AfterOpen::Show => {
            let Some(opened) = reply
                .ok()
                .and_then(|reply| Opened::from_reply(source.clone(), reply))
            else {
                doc.state
                    .set(State::Failed("There is no readable image here.".into()));
                return;
            };
            let opened = Rc::new(opened);
            wb.images.remember(opened.clone());
            take(doc, opened);
        }
    }
}

/// The document shows `opened`: ranges carried over while the same range
/// is kept for every field, else the field's own.
fn take(doc: &Doc, opened: Rc<Opened>) {
    let n = opened.field.channels.len();
    let analysis = doc.in_analysis_untracked();
    let carried = doc.ranges.get_untracked();
    let same = doc.same.get_untracked();
    let ranges: Vec<ImageRange> = (0..n)
        .map(|i| {
            let own = opened.field.ranges.get(i).copied().unwrap_or_default();
            let shared = opened
                .shared
                .get(i)
                .copied()
                .filter(|r| r.high > r.low)
                .unwrap_or(own);
            if !analysis {
                return shared;
            }
            if same {
                carried
                    .get(i)
                    .copied()
                    .filter(|_| carried.len() == n)
                    .unwrap_or(shared)
            } else {
                own
            }
        })
        .collect();
    // Kept from field to field; at first, every channel but those Not
    // used.
    let on = doc.on.get_untracked();
    let on = if on.len() == n {
        on
    } else {
        doc.record
            .with_untracked(|r| opened.starts_on(r.as_deref()))
    };
    let slice = doc
        .slice
        .get_untracked()
        .filter(|z| *z < opened.field.slices);
    batch(|| {
        doc.source.set(Some(opened.source.clone()));
        doc.ranges.set(ranges);
        doc.on.set(on);
        doc.slice.set(slice);
        doc.values.set(None);
        doc.opened.set(Some(opened));
        doc.state.set(State::Ready);
    });
}

impl DocInner {
    fn in_analysis_untracked(&self) -> bool {
        self.project.with_untracked(Option::is_some)
    }
}

/// Image quality's checks a correction has dealt with, so the strip flags
/// none of their fields: uneven light once every field is flat-field
/// corrected (Image quality counts them the same way).
fn corrected_checks(analysis: &GuidedAnalysis) -> Vec<&'static str> {
    let flat = crate::quick::guided::images::area_facts::calibration(analysis)
        .is_some_and(|c| c.settings.flat_field);
    if flat {
        vec!["uneven_light"]
    } else {
        Vec::new()
    }
}

/// Reads the analysis record again for the strip.
fn refresh_record(wb: &Workbench, doc: &Doc, project: String) {
    let Some(daemon) = wb.daemon() else {
        return;
    };
    let doc = doc.clone();
    wb.task(async move {
        if let Ok(analysis) = daemon
            .call::<GuidedAnalysis>(Call::GuidedRead { project })
            .await
            && let Some(imaging) = analysis.imaging.as_deref()
        {
            doc.set_record(Some(imaging.clone()), &corrected_checks(&analysis));
        }
    });
}

/// Moves an analysis tab to `field`: the tab takes the field's file name,
/// and the picture follows.
pub fn go_field(wb: &Workbench, doc: &Doc, field: &str) {
    let Some(project) = doc.project.get_untracked() else {
        return;
    };
    let file = doc.strip.with_untracked(|s| {
        s.as_ref()
            .and_then(|s| s.field(field))
            .map(|f| f.file.clone())
    });
    if let Some(file) = file {
        let rel = tab_rel(wb, &project, &file);
        retab(wb, doc, &rel);
        doc.path
            .set(format!("{}/{}", project.trim_end_matches('/'), file));
    }
    let source = ImageSource::Analysis {
        project,
        field: field.to_string(),
    };
    // The bar and the strip's ring move at once; the picture when the
    // daemon answers.
    doc.source.set(Some(source.clone()));
    open_source(wb, doc, source);
}

/// The shown document's tab renamed to `rel` in place, unless another tab
/// already has that name.
fn retab(wb: &Workbench, doc: &Doc, rel: &str) {
    let old = doc.rel.get_untracked();
    if old == rel || wb.tabs.with_untracked(|t| t.iter().any(|r| r == rel)) {
        return;
    }
    batch(|| {
        wb.tabs.update(|tabs| {
            if let Some(t) = tabs.iter_mut().find(|t| **t == old) {
                *t = rel.to_string();
            }
        });
        doc.rel.set(rel.to_string());
        if wb
            .open_file
            .with_untracked(|f| f.as_deref() == Some(old.as_str()))
        {
            wb.open_file.set(Some(rel.to_string()));
        }
    });
}

/// From Files: the next or previous microscope file of the same folder,
/// in this tab (or its own tab, when open).
pub fn go_file(wb: &Workbench, doc: &Doc, delta: i32) {
    let rel = doc.rel.get_untracked();
    let Some((at, list)) = files::folder_files(wb, &rel) else {
        return;
    };
    let to = at as i64 + i64::from(delta);
    if to < 0 || to >= list.len() as i64 {
        return;
    }
    let next = list[to as usize].clone();
    if wb.tabs.with_untracked(|t| t.contains(&next)) {
        wb.open_file(next);
        return;
    }
    let Some(path) = wb.join(&next) else {
        return;
    };
    let fresh = Doc::new(wb, &next, &path);
    retab(wb, doc, &next);
    batch(|| {
        wb.images.doc.set(Some(fresh.clone()));
    });
    start(wb, &fresh, None);
    focus(&fresh);
}

/// From Files: another series of the file.
pub fn go_series(wb: &Workbench, doc: &Doc, series: u32) {
    let path = doc.path.get_untracked();
    open_source(wb, doc, ImageSource::File { path, series });
}

/// The arrow keys' steps: ← → a field (from Files, a file), ↑ ↓ a sample
/// (from Files, a series).
pub fn step(wb: &Workbench, doc: &Doc, across: i32, down: i32) {
    if doc.in_analysis_untracked() {
        let Some(current) = doc.field_id() else {
            return;
        };
        let filter = doc.filter.get_untracked();
        let next = doc.strip.with_untracked(|s| {
            let s = s.as_ref()?;
            if across != 0 {
                s.step(&filter, &current, across)
            } else {
                s.step_sample(&filter, &current, down)
            }
        });
        if let Some(next) = next {
            go_field(wb, doc, &next);
        }
        return;
    }
    if across != 0 {
        go_file(wb, doc, across);
        return;
    }
    let Some(opened) = doc.opened.get_untracked() else {
        return;
    };
    let now = opened.field.planes.first().map_or(0, |p| p.series);
    let list: Vec<u32> = opened
        .series
        .iter()
        .filter_map(|f| f.planes.first().map(|p| p.series))
        .collect();
    let Some(at) = list.iter().position(|s| *s == now) else {
        return;
    };
    let to = at as i64 + i64::from(down);
    if to >= 0 && (to as usize) < list.len() {
        go_series(wb, doc, list[to as usize]);
    }
}

/// Next Flagged: the next field Image quality flagged.
pub fn next_flagged(wb: &Workbench, doc: &Doc) {
    let Some(current) = doc.field_id() else {
        return;
    };
    let next = doc
        .strip
        .with_untracked(|s| s.as_ref().and_then(|s| s.next_flagged(&current)));
    if let Some(next) = next {
        go_field(wb, doc, &next);
    }
}

/// Auto: this field's own range for every channel (and, in an analysis,
/// no longer the same for every field).
pub fn auto(doc: &Doc) {
    let Some(opened) = doc.opened.get_untracked() else {
        return;
    };
    let n = opened.field.channels.len();
    let own: Vec<ImageRange> = (0..n)
        .map(|i| opened.field.ranges.get(i).copied().unwrap_or_default())
        .collect();
    batch(|| {
        doc.ranges.set(own);
        if doc.in_analysis_untracked() {
            doc.same.set(false);
        }
    });
}

/// "Same for every field" ticked or not: the analysis's shared ranges, or
/// this field's own.
pub fn set_same(doc: &Doc, same: bool) {
    let Some(opened) = doc.opened.get_untracked() else {
        doc.same.set(same);
        return;
    };
    let n = opened.field.channels.len();
    let ranges: Vec<ImageRange> = (0..n)
        .map(|i| {
            let own = opened.field.ranges.get(i).copied().unwrap_or_default();
            if same {
                opened
                    .shared
                    .get(i)
                    .copied()
                    .filter(|r| r.high > r.low)
                    .unwrap_or(own)
            } else {
                own
            }
        })
        .collect();
    batch(|| {
        doc.same.set(same);
        doc.ranges.set(ranges);
    });
}

/// One end of a channel's range moved (the histogram's lines).
pub fn set_range(doc: &Doc, channel: usize, range: ImageRange) {
    doc.ranges.update(|r| {
        if let Some(slot) = r.get_mut(channel) {
            *slot = range;
        }
    });
}

/// A channel switched on or off.
pub fn set_on(doc: &Doc, channel: usize, on: bool) {
    doc.on.update(|o| {
        if let Some(slot) = o.get_mut(channel) {
            *slot = on;
        }
    });
}

/// The view takes the keyboard (for the arrow keys).
pub fn focus(doc: &Doc) {
    let root = doc.root;
    request_animation_frame(move |_| root.focus());
}

/// "Make sandhill-imaging…": the review, in the tab.
pub fn make(doc: &Doc) {
    if doc.state.get_untracked() == State::NeedsImaging {
        doc.state.set(State::Review);
    }
}

/// The review's Cancel: back to the missing state.
pub fn cancel_review(doc: &Doc) {
    if doc.state.get_untracked() == State::Review {
        doc.state.set(State::NeedsImaging);
    }
}

/// The environment is made: the file is opened again.
pub fn made(wb: &Workbench, doc: &Doc) {
    doc.state.set(State::Opening);
    let source = doc
        .source
        .get_untracked()
        .unwrap_or_else(|| ImageSource::File {
            path: doc.path.get_untracked(),
            series: 0,
        });
    open_source(wb, doc, source);
}

/// Open in the Default App (a server's file is downloaded first).
pub fn open_elsewhere(wb: &Workbench, doc: &Doc) {
    crate::panes::files::open_external(wb, doc.path.get_untracked());
}
