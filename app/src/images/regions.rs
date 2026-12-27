//! Regions on the image view (`g-draw`; question 540): named parts of the
//! tissue, such as tumour and stroma, drawn freehand, as a polygon or as a
//! square of exact size, or one name made the rest of the tissue. They are
//! saved under Image quality (`save_image_regions`, the whole list each
//! time) and split every measure; they never move a line. Exclude a
//! Region here saves an excluded region, which removes its pixels from
//! everything. The tools show once Image quality has run, cells or not,
//! so a vessels-only analysis has them too.

use std::cell::Cell;
use std::rc::Rc;

use nsh_core::element::{ImageSrc, svg};
use nsh_core::prelude::*;
use sandhill_proto::{GuidedStepId, ImagePolygon, ImageRegion, ImageSource};

use super::Doc;
use super::outlines::SELECTED;
use super::view as iv;
use crate::look::{self, palette};
use crate::quick::guided::images::area_facts::{self, SavedSquare};
use crate::quick::guided::images::view::{Act, dropdown_with, toggle};
use crate::quick::view::{pill, red_button, small_button};
use crate::welcome::widgets::Kind;
use crate::workbench::Workbench;

/// The name an excluded region is saved under.
pub const EXCLUDED: &str = "Excluded";

/// The region tools: off (Look), Name a Region, Exclude a Region.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Off,
    Name,
    Exclude,
}

/// How a shape is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    /// Dragged around the part.
    #[default]
    Freehand,
    /// Points clicked around it, closed by Return or the first point.
    Polygon,
    /// One click places a square of exact size.
    Square,
}

impl Shape {
    fn label(self) -> &'static str {
        match self {
            Shape::Freehand => "Freehand",
            Shape::Polygon => "Polygon",
            Shape::Square => "Square",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Shape::Freehand => "Drag around the part; letting go closes it.",
            Shape::Polygon => {
                "Click around the part; Return or a click on the first point closes it."
            }
            Shape::Square => "A click places the square, centred where you click.",
        }
    }
}

/// The square's sizes, in µm.
const SQUARES: [f64; 4] = [100.0, 250.0, 500.0, 1000.0];

/// A document's regions: shown or not, the tool, the shape and name, and
/// what is being drawn.
#[derive(Clone)]
pub struct RegionsUi {
    pub on: Signal<bool>,
    pub tool: Signal<Tool>,
    pub shape: Signal<Shape>,
    /// The name the next shape gets; empty: the first name in use, or
    /// Tumour.
    pub name: Signal<String>,
    /// New Name…: typing one.
    pub typing: Signal<bool>,
    pub new_name: Signal<String>,
    pub square_um: Signal<f64>,
    /// The shape being drawn, in full-resolution pixels.
    pub points: Signal<Vec<(f64, f64)>>,
    pub dragging: Rc<Cell<bool>>,
    /// "Remove Tumour here?" asked in its row.
    pub remove_ask: Signal<Option<(String, bool)>>,
    /// Name's Square: this vessel marker's counting squares are placed.
    pub counting: Signal<Option<u32>>,
    /// The counting square picked, to move with the next click.
    pub square_pick: Signal<Option<String>>,
    /// The counting square a row of Positive areas' table zoomed to.
    pub square_shown: Signal<Option<String>>,
    /// Why the last click placed no square.
    pub square_note: Signal<Option<String>>,
    /// "Remove square 2?" asked in its row.
    pub square_ask: Signal<bool>,
}

impl Default for RegionsUi {
    fn default() -> Self {
        Self::new()
    }
}

impl RegionsUi {
    pub fn new() -> Self {
        RegionsUi {
            on: signal(true),
            tool: signal(Tool::Off),
            shape: signal(Shape::Freehand),
            name: signal(String::new()),
            typing: signal(false),
            new_name: signal(String::new()),
            square_um: signal(250.0),
            points: signal(Vec::new()),
            dragging: Rc::new(Cell::new(false)),
            remove_ask: signal(None),
            counting: signal(None),
            square_pick: signal(None),
            square_shown: signal(None),
            square_note: signal(None),
            square_ask: signal(false),
        }
    }

    /// What was being drawn is dropped (another field, Escape, a save).
    pub fn reset(&self) {
        self.dragging.set(false);
        batch(|| {
            if !self.points.with_untracked(Vec::is_empty) {
                self.points.set(Vec::new());
            }
            if self.remove_ask.with_untracked(Option::is_some) {
                self.remove_ask.set(None);
            }
            if self.square_pick.with_untracked(Option::is_some) {
                self.square_pick.set(None);
            }
            if self.square_shown.with_untracked(Option::is_some) {
                self.square_shown.set(None);
            }
            if self.square_note.with_untracked(Option::is_some) {
                self.square_note.set(None);
            }
            if self.square_ask.get_untracked() {
                self.square_ask.set(false);
            }
        });
    }

    fn drawing(&self) -> bool {
        self.tool.get_untracked() != Tool::Off
    }
}

/// What the analysis says about the shown field's regions (tracked).
#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    pub field: String,
    /// Every field's regions: the whole list is saved each time.
    pub regions: Vec<ImageRegion>,
    pub size: (u32, u32),
    /// µm per pixel, when known (Square needs it).
    pub um: Option<f64>,
    pub busy: bool,
    /// The shown field, for the counting squares' frame.
    pub data: sandhill_proto::ImageField,
    /// Your images' settings, for the pixel size.
    pub settings: sandhill_proto::ImageSettings,
    /// The vessel markers chosen in Channels: row, name, their squares,
    /// and whether they were counted by hand.
    pub vessels: Vec<VesselSquares>,
}

/// A vessel marker's counting squares.
#[derive(Clone, Debug, PartialEq)]
pub struct VesselSquares {
    pub channel: u32,
    pub name: String,
    pub squares: Vec<SavedSquare>,
    pub counted: bool,
}

/// The shown field's regions, once Image quality has run.
pub fn known(wb: &Workbench, doc: &Doc) -> Option<Known> {
    let project = doc.project.get()?;
    let field = match doc.source.get()? {
        ImageSource::Analysis { field, .. } => field,
        ImageSource::File { .. } => return None,
    };
    let analysis = wb.with_quick(|q| q.analysis.clone()).flatten()?;
    let imaging = analysis.imaging.as_ref()?;
    imaging.quality.as_ref()?;
    let f = imaging.fields.iter().find(|f| f.id == field)?;
    let (busy, mine) = wb.guide.images.with(|g| {
        (
            g.waiting() || g.running.is_some(),
            g.project.as_deref() == Some(project.as_str()),
        )
    });
    if !mine {
        return None;
    }
    let facts = area_facts::areas(&analysis);
    let vessels = area_facts::area_markers(&analysis)
        .unwrap_or_default()
        .iter()
        .filter(|m| m.vessels)
        .map(|m| VesselSquares {
            channel: m.channel,
            name: imaging
                .channel_map
                .get(m.channel as usize)
                .map(|r| r.marker.trim().to_string())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| format!("Channel {}", m.channel + 1)),
            squares: facts.squares(m.channel).to_vec(),
            counted: facts.hand_counts(m.channel).is_some(),
        })
        .collect();
    Some(Known {
        regions: area_facts::regions(&analysis),
        size: (f.width, f.height),
        um: imaging.settings.pixel_um(f)[0],
        busy,
        data: f.clone(),
        settings: imaging.settings.clone(),
        vessels,
        field,
    })
}

/// Place Squares… from Positive areas: the field shown now gets the
/// tool at once; another opens with it.
pub fn place_squares_next(wb: &Workbench, field: &str, channel: u32) {
    let shown = wb.images.doc.get_untracked().filter(|d| {
        matches!(d.source.get_untracked(), Some(ImageSource::Analysis { field: f, .. }) if f == field)
    });
    match shown {
        Some(doc) => place_squares(&doc, channel),
        None => wb.images.squares_next.set(Some(channel)),
    }
}

/// Name a Region with the marker's Square picked.
pub fn place_squares(doc: &Doc, channel: u32) {
    batch(|| {
        doc.regions.reset();
        doc.regions.tool.set(Tool::Name);
        doc.regions.counting.set(Some(channel));
        doc.regions.on.set(true);
        doc.hand.set(false);
    });
}

/// The square label: its number, with the marker when there are several.
fn square_tag(k: &Known, v: &VesselSquares, i: usize) -> String {
    if k.vessels.len() > 1 {
        format!("{} {}", v.name, i + 1)
    } else {
        format!("{}", i + 1)
    }
}

/// A click while placing squares: on a square, it is picked (to move);
/// elsewhere, the picked square moves there, or a new one is placed.
fn press_square(wb: &Workbench, doc: &Doc, k: &Known, channel: u32, at: (f64, f64)) {
    let ui = &doc.regions;
    if k.busy {
        ui.square_note
            .set(Some("Wait for Sandhill to finish first.".into()));
        return;
    }
    let picked = ui.square_pick.get_untracked();
    let hit = k
        .vessels
        .iter()
        .find(|v| v.channel == channel)
        .and_then(|v| {
            v.squares.iter().find(|s| {
                let [l, t, r, b] = s.bounds;
                s.field == k.field && (l..r).contains(&at.0) && (t..b).contains(&at.1)
            })
        })
        .map(|s| s.id.clone());
    if let Some(id) = hit.filter(|id| picked.as_ref() != Some(id)) {
        batch(|| {
            ui.square_pick.set(Some(id));
            ui.square_note.set(None);
            ui.square_ask.set(false);
        });
        return;
    }
    match wb.images_place_square(channel, &k.field, [at.0, at.1], picked.as_deref()) {
        Ok(()) => ui.reset(),
        Err(why) => ui.square_note.set(Some(why)),
    }
}

impl Known {
    fn here(&self) -> impl Iterator<Item = &ImageRegion> {
        self.regions.iter().filter(|r| r.field == self.field)
    }

    /// The names in use anywhere, in their first order.
    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for r in self.regions.iter().filter(|r| !r.exclude) {
            if !names.contains(&r.name) {
                names.push(r.name.clone());
            }
        }
        names
    }
}

/// The name the next shape gets.
fn name_now(doc: &Doc, k: &Known) -> String {
    let chosen = doc.regions.name.get();
    if !chosen.is_empty() {
        return chosen;
    }
    k.names()
        .into_iter()
        .next()
        .unwrap_or_else(|| "Tumour".into())
}

/// A new region's ID, unique in the analysis.
fn new_id(k: &Known) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let mut n = 0;
    loop {
        let id = format!("drawn-{now}-{n}");
        if !k.regions.iter().any(|r| r.id == id) {
            return id;
        }
        n += 1;
    }
}

/// The list with one more shape: added to the field's region of that
/// name (or its excluded region), else a new region.
pub fn with_shape(
    mut regions: Vec<ImageRegion>,
    field: &str,
    name: &str,
    exclude: bool,
    ring: Vec<[f64; 2]>,
    id: String,
) -> Vec<ImageRegion> {
    let polygon = ImagePolygon { rings: vec![ring] };
    match regions.iter_mut().find(|r| {
        r.field == field
            && r.exclude == exclude
            && !r.polygons.is_empty()
            && (exclude || r.name == name)
    }) {
        Some(r) => r.polygons.push(polygon),
        None => regions.push(ImageRegion {
            id,
            field: field.to_string(),
            name: if exclude {
                EXCLUDED.into()
            } else {
                name.to_string()
            },
            exclude,
            polygons: vec![polygon],
        }),
    }
    regions
}

/// The list with `name` as the rest of the field's tissue: a region with
/// no outline, at most one per field.
pub fn with_rest(
    mut regions: Vec<ImageRegion>,
    field: &str,
    name: &str,
    id: String,
) -> Vec<ImageRegion> {
    regions.retain(|r| !(r.field == field && !r.exclude && r.polygons.is_empty()));
    regions.push(ImageRegion {
        id,
        field: field.to_string(),
        name: name.to_string(),
        exclude: false,
        polygons: Vec::new(),
    });
    regions
}

/// A ring's area in pixels (shoelace).
fn ring_area(ring: &[[f64; 2]]) -> f64 {
    let n = ring.len();
    if n < 3 {
        return 0.0;
    }
    (0..n)
        .map(|i| {
            let ([x1, y1], [x2, y2]) = (ring[i], ring[(i + 1) % n]);
            x1 * y2 - x2 * y1
        })
        .sum::<f64>()
        .abs()
        / 2.0
}

/// A region's area in pixels: exteriors less their holes.
pub fn area_px(r: &ImageRegion) -> f64 {
    r.polygons
        .iter()
        .map(|p| {
            let mut rings = p.rings.iter();
            let outer = rings.next().map_or(0.0, |r| ring_area(r));
            outer - rings.map(|r| ring_area(r)).sum::<f64>()
        })
        .sum()
}

fn save(wb: &Workbench, doc: &Doc, regions: Vec<ImageRegion>) {
    wb.images_save_regions(regions);
    doc.regions.reset();
}

/// The shape drawn so far, closed and saved under the name chosen.
pub fn finish(wb: &Workbench, doc: &Doc) -> bool {
    let ui = &doc.regions;
    if !ui.drawing() {
        return false;
    }
    let Some(k) = untracked(|| known(wb, doc)) else {
        return false;
    };
    let ring: Vec<[f64; 2]> = ui
        .points
        .get_untracked()
        .iter()
        .map(|(x, y)| [*x, *y])
        .collect();
    if ring.len() < 3 || k.busy {
        ui.reset();
        return true;
    }
    let exclude = ui.tool.get_untracked() == Tool::Exclude;
    let name = untracked(|| name_now(doc, &k));
    let id = new_id(&k);
    save(
        wb,
        doc,
        with_shape(k.regions.clone(), &k.field, &name, exclude, ring, id),
    );
    true
}

/// A full-resolution point clamped inside the field.
fn inside(k: &Known, (x, y): (f64, f64)) -> (f64, f64) {
    (
        x.clamp(0.0, f64::from(k.size.0)),
        y.clamp(0.0, f64::from(k.size.1)),
    )
}

/// A click on the picture while a region tool is picked; says whether it
/// was taken (so the cells' tools don't also act on it).
pub fn press(wb: &Workbench, doc: &Doc) -> bool {
    let ui = &doc.regions;
    if !ui.drawing() || doc.hand.get_untracked() {
        return false;
    }
    let Some(k) = untracked(|| known(wb, doc)) else {
        return false;
    };
    let Some((x, y)) = doc.pointer.get_untracked() else {
        return true;
    };
    let at = (f64::from(x) + 0.5, f64::from(y) + 0.5);
    if ui.tool.get_untracked() == Tool::Name
        && let Some(channel) = ui.counting.get_untracked()
    {
        press_square(wb, doc, &k, channel, at);
        return true;
    }
    match ui.shape.get_untracked() {
        // Freehand draws by dragging (`drag_*`).
        Shape::Freehand => {}
        Shape::Polygon => {
            let points = ui.points.get_untracked();
            let zoom = untracked(|| iv::geo(doc)).map_or(1.0, |g| g.zoom);
            if points.len() >= 3 {
                let (fx, fy) = points[0];
                if ((fx - at.0).powi(2) + (fy - at.1).powi(2)).sqrt() * zoom <= 8.0 {
                    finish(wb, doc);
                    return true;
                }
            }
            ui.points.update(|p| p.push(at));
        }
        Shape::Square => {
            let Some(um) = k.um else {
                return true;
            };
            if k.busy {
                return true;
            }
            let half = ui.square_um.get_untracked() / um / 2.0;
            let (x0, y0) = inside(&k, (at.0 - half, at.1 - half));
            let (x1, y1) = inside(&k, (at.0 + half, at.1 + half));
            let ring = vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
            let exclude = ui.tool.get_untracked() == Tool::Exclude;
            let name = untracked(|| name_now(doc, &k));
            let id = new_id(&k);
            save(
                wb,
                doc,
                with_shape(k.regions.clone(), &k.field, &name, exclude, ring, id),
            );
        }
    }
    true
}

/// Where a canvas point falls on the field, in full-resolution pixels.
fn source_point(doc: &Doc, at: (f64, f64)) -> Option<(f64, f64)> {
    let g = untracked(|| iv::geo(doc))?;
    Some(((at.0 - g.left) / g.zoom, (at.1 - g.top) / g.zoom))
}

/// A drag begins: Freehand starts its outline.
pub fn drag_start(wb: &Workbench, doc: &Doc, at: (f64, f64)) -> bool {
    let ui = &doc.regions;
    if !ui.drawing()
        || doc.hand.get_untracked()
        || ui.shape.get_untracked() != Shape::Freehand
        || ui.counting.get_untracked().is_some()
    {
        return false;
    }
    let Some(k) = untracked(|| known(wb, doc)) else {
        return false;
    };
    let Some(p) = source_point(doc, at) else {
        return false;
    };
    ui.dragging.set(true);
    ui.points.set(vec![inside(&k, p)]);
    true
}

/// The drag moves: a point every few screen points.
pub fn drag_move(wb: &Workbench, doc: &Doc, at: (f64, f64)) -> bool {
    let ui = &doc.regions;
    if !ui.dragging.get() {
        return false;
    }
    let (Some(k), Some(p), Some(g)) = (
        untracked(|| known(wb, doc)),
        source_point(doc, at),
        untracked(|| iv::geo(doc)),
    ) else {
        return true;
    };
    let p = inside(&k, p);
    let last = ui.points.with_untracked(|v| v.last().copied());
    let far = last
        .is_none_or(|(lx, ly)| ((lx - p.0).powi(2) + (ly - p.1).powi(2)).sqrt() * g.zoom >= 3.0);
    if far {
        ui.points.update(|v| v.push(p));
    }
    true
}

/// The drag ends: Freehand's outline closed and saved.
pub fn drag_end(wb: &Workbench, doc: &Doc) -> bool {
    if !doc.regions.dragging.replace(false) {
        return false;
    }
    finish(wb, doc);
    true
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// The field's regions over the picture, each named at its middle, and the
/// shape being drawn (tracked).
pub fn overlay(wb: &Workbench, doc: &Doc) -> Option<View> {
    let ui = &doc.regions;
    let k = known(wb, doc)?;
    let g = iv::geo(doc)?;
    let at = |[x, y]: [f64; 2]| (g.left + x * g.zoom, g.top + y * g.zoom);
    let list = |ring: &[[f64; 2]]| {
        ring.iter()
            .map(|p| {
                let (x, y) = at(*p);
                format!("{x:.1},{y:.1}")
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut shapes = String::new();
    let mut tags: Vec<(f64, f64, String)> = Vec::new();
    let mut numbers: Vec<(f64, f64, String)> = Vec::new();
    let mut rest = None;
    let yellow = hex(SELECTED);
    if ui.on.get() {
        // The counting squares, numbered; the one picked, or zoomed to
        // from Positive areas, yellow.
        let picked = ui.square_pick.get();
        let shown = ui.square_shown.get();
        for v in &k.vessels {
            for (i, s) in v.squares.iter().enumerate() {
                if s.field != k.field {
                    continue;
                }
                let [l, t, r, b] = s.bounds;
                let ((x0, y0), (x1, y1)) = (at([l, t]), at([r, b]));
                let stroke = if picked.as_ref() == Some(&s.id) || shown.as_ref() == Some(&s.id) {
                    yellow.as_str()
                } else {
                    "#ffffff"
                };
                shapes.push_str(&format!(
                    r#"<rect x="{x0:.1}" y="{y0:.1}" width="{:.1}" height="{:.1}" fill="none" stroke="{stroke}" stroke-width="1.6"/>"#,
                    x1 - x0,
                    y1 - y0
                ));
                numbers.push((x1 + 3.0, y0, square_tag(&k, v, i)));
            }
        }
        for r in k.here() {
            if r.polygons.is_empty() {
                rest = Some(r.name.clone());
                continue;
            }
            let (stroke, dash) = if r.exclude {
                ("#ff6b6b", r#" stroke-dasharray="6 3""#)
            } else {
                ("#ffffff", "")
            };
            for p in &r.polygons {
                for (i, ring) in p.rings.iter().enumerate() {
                    shapes.push_str(&format!(
                        r#"<polygon points="{}" fill="none" stroke="{stroke}" stroke-opacity="0.92" stroke-width="{}"{dash}/>"#,
                        list(ring),
                        if i == 0 { 1.6 } else { 1.0 }
                    ));
                }
                if let Some(outer) = p.rings.first().filter(|r| !r.is_empty()) {
                    let n = outer.len() as f64;
                    let (cx, cy) = outer
                        .iter()
                        .fold((0.0, 0.0), |(a, b), [x, y]| (a + x / n, b + y / n));
                    let (x, y) = at([cx, cy]);
                    tags.push((x, y, r.name.clone()));
                }
            }
        }
    }
    // The shape being drawn, in the selection's yellow.
    let points = ui.points.get();
    if !points.is_empty() {
        let mut ring: Vec<[f64; 2]> = points.iter().map(|(x, y)| [*x, *y]).collect();
        if !ui.dragging.get()
            && let Some((x, y)) = doc.pointer.get()
        {
            ring.push([f64::from(x) + 0.5, f64::from(y) + 0.5]);
        }
        shapes.push_str(&format!(
            r#"<polyline points="{}" fill="none" stroke="{yellow}" stroke-width="2" stroke-dasharray="5 3"/>"#,
            list(&ring)
        ));
        for p in &points {
            if ui.shape.get() == Shape::Polygon {
                let (x, y) = at([p.0, p.1]);
                shapes.push_str(&format!(
                    r#"<circle cx="{x:.1}" cy="{y:.1}" r="2.6" fill="{yellow}"/>"#
                ));
            }
        }
    }
    // A counting square: where the click would place it, red where the
    // whole square wouldn't fit.
    let counting = ui.counting.get().filter(|_| ui.tool.get() == Tool::Name);
    if counting.is_some()
        && let Some((x, y)) = doc.pointer.get()
        && let Some(frame) = area_facts::square_frame(
            &k.data,
            &k.settings,
            [f64::from(x) + 0.5, f64::from(y) + 0.5],
        )
    {
        let [l, t, r, b] = frame;
        let ((x0, y0), (x1, y1)) = (at([l, t]), at([r, b]));
        let colour = if area_facts::frame_fits(&k.data, frame) {
            yellow.clone()
        } else {
            "#ff6b6b".to_string()
        };
        shapes.push_str(&format!(
            r#"<rect x="{x0:.1}" y="{y0:.1}" width="{:.1}" height="{:.1}" fill="none" stroke="{colour}" stroke-width="1.6" stroke-dasharray="5 3"/>"#,
            x1 - x0,
            y1 - y0
        ));
    }
    // Square: where the click would place it.
    if ui.tool.get() != Tool::Off
        && counting.is_none()
        && ui.shape.get() == Shape::Square
        && let (Some(um), Some((x, y))) = (k.um, doc.pointer.get())
    {
        let half = ui.square_um.get() / um / 2.0;
        let (cx, cy) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
        let (x0, y0) = at([cx - half, cy - half]);
        let side = half * 2.0 * g.zoom;
        shapes.push_str(&format!(
            r#"<rect x="{x0:.1}" y="{y0:.1}" width="{side:.1}" height="{side:.1}" fill="none" stroke="{yellow}" stroke-width="1.6" stroke-dasharray="5 3"/>"#
        ));
    }
    if shapes.is_empty() && tags.is_empty() && rest.is_none() {
        return None;
    }
    let number = |words: String| {
        text(words)
            .text_size(move || px(look::small()))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgba(0xffffffff))
            .px(px(3.0))
            .rounded(px(look::CONTROL_RADIUS))
            .bg(rgba(0x0000008c))
    };
    let (w, h) = (g.cw, g.ch);
    let markup = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w:.0}" height="{h:.0}" viewBox="0 0 {w:.0} {h:.0}">{shapes}</svg>"#
    );
    let tag = |words: String, dim: bool| {
        text(words)
            .text_size(move || px(look::small()))
            .text_color(rgba(if dim { 0xffffffbf } else { 0xfffffff2 }))
            .px(px(5.0))
            .py(px(1.0))
            .rounded(px(look::CONTROL_RADIUS))
            .bg(rgba(0x0000008c))
    };
    let mut v = view()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full()
        .test_id("image-regions-overlay")
        .child(
            svg(ImageSrc::svg_markup(&markup))
                .w(px(w as f32))
                .h(px(h as f32)),
        );
    for (x, y, name) in tags {
        v = v.child(
            view()
                .absolute()
                .left(px((x - 26.0) as f32))
                .top(px((y - 9.0) as f32))
                .child(tag(name, false)),
        );
    }
    for (x, y, n) in numbers {
        v = v.child(
            view()
                .absolute()
                .left(px(x as f32))
                .top(px(y as f32))
                .child(number(n)),
        );
    }
    if let Some(name) = rest {
        v = v.child(
            view()
                .absolute()
                .left(px((g.left.max(0.0) + 10.0) as f32))
                .top(px((g.top.max(0.0) + 12.0) as f32))
                .child(tag(format!("{name}: the rest of the tissue"), true)),
        );
    }
    Some(v)
}

/// The bar's region tools (tracked): with the cells' tools, Name a Region
/// beside them; without cells, Look, Name a Region and Exclude a Region.
pub fn tools(wb: &Workbench, doc: &Doc) -> Option<View> {
    known(wb, doc)?;
    let with_cells = super::cells::known(wb, doc).is_some_and(|k| !k.counting);
    let tool = doc.regions.tool.get();
    let pick = |t: Tool| {
        let doc = doc.clone();
        move || {
            batch(|| {
                doc.regions.reset();
                doc.regions.tool.set(t);
                if t != Tool::Off {
                    doc.cells.reset();
                    doc.cells.tool.set(super::cells::Tool::Look);
                    doc.regions.on.set(true);
                    doc.hand.set(false);
                }
            })
        }
    };
    let mut seg = view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_2))
        .flex_none()
        .test_id("image-region-tools");
    if !with_cells {
        seg = seg
            .child(pill("Look", tool == Tool::Off, pick(Tool::Off)).test_id("image-region-look"));
    }
    seg = seg.child(
        pill("Name a Region", tool == Tool::Name, pick(Tool::Name))
            .tooltip(look::tip(
                "Draw a part of the tissue and give it a name, such as Tumour or Stroma.",
            ))
            .test_id("image-region-name"),
    );
    if !with_cells {
        seg = seg.child(
            pill(
                "Exclude a Region",
                tool == Tool::Exclude,
                pick(Tool::Exclude),
            )
            .tooltip(look::tip(
                "Draw around a part to leave out, a fold or a bubble.",
            ))
            .test_id("image-region-exclude"),
        );
    }
    Some(
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_6))
            .flex_none()
            .child(seg)
            .child(
                view()
                    .w(px(look::HAIRLINE))
                    .h(px(16.0))
                    .bg(palette().line)
                    .flex_none(),
            ),
    )
}

/// The polygon being drawn, over the picture's foot: Cancel and Name the
/// Region (tracked).
pub fn pending(wb: &Workbench, doc: &Doc) -> Option<View> {
    let ui = &doc.regions;
    let tool = ui.tool.get();
    let points = ui.points.get().len();
    if tool == Tool::Off || points == 0 || ui.shape.get() != Shape::Polygon {
        return None;
    }
    let busy = untracked(|| known(wb, doc)).is_none_or(|k| k.busy);
    let words = format!(
        "{} clicked: Return or a click on the first point closes it.",
        crate::quick::guided::images::words::n(points, "point", "points")
    );
    let p = palette();
    let cancel_doc = doc.clone();
    let (finish_wb, finish_doc) = (wb.clone(), doc.clone());
    let b = crate::window::button(
        if tool == Tool::Exclude {
            "Exclude the Region"
        } else {
            "Name the Region"
        },
        true,
    )
    .test_id("image-region-finish");
    Some(
        look::float_surface()
            .absolute()
            .bottom(px(look::GAP_12))
            .left(px(look::GAP_12))
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .px(px(look::GAP_8))
            .py(px(look::GAP_6))
            .test_id("image-region-pending")
            .child(
                text(words)
                    .text_size(move || px(look::small()))
                    .text_color(p.text),
            )
            .child(
                crate::window::button("Cancel", false)
                    .test_id("image-region-cancel")
                    .on_press(move || cancel_doc.regions.reset()),
            )
            .child(if points >= 3 && !busy {
                b.on_press(move || {
                    finish(&finish_wb, &finish_doc);
                })
            } else {
                b.opacity(0.5).disabled(true)
            }),
    )
}

/// The field's regions, one line per name: its shapes and area, or the
/// rest of the tissue.
fn rows_of(k: &Known) -> Vec<(String, bool, String)> {
    let mm2 = |px2: f64| {
        k.um.map(|u| format!(" · {:.3} mm²", px2 * u * u / 1e6))
            .unwrap_or_default()
    };
    let field_px = f64::from(k.size.0) * f64::from(k.size.1);
    let drawn: f64 = k
        .here()
        .filter(|r| !r.polygons.is_empty())
        .map(area_px)
        .sum();
    let mut rows = Vec::new();
    for r in k.here() {
        let shapes = r.polygons.len();
        let what = if r.polygons.is_empty() {
            format!("the rest{}", mm2((field_px - drawn).max(0.0)))
        } else {
            format!(
                "{}{}",
                crate::quick::guided::images::words::n(shapes, "shape", "shapes"),
                mm2(area_px(r))
            )
        };
        rows.push((r.name.clone(), r.exclude, what));
    }
    if !k.here().any(|r| r.exclude) {
        rows.push((EXCLUDED.into(), true, "none here".into()));
    }
    rows
}

/// The Regions section on the right side (tracked).
pub fn section(wb: &Workbench, doc: &Doc) -> Option<View> {
    let k = known(wb, doc)?;
    let ui = doc.regions.clone();
    let on = ui.on.get();
    let p = palette();
    let switch_ui = ui.clone();
    let mut s = iv::section().test_id("image-regions").child(
        view()
            .flex_row()
            .items_center()
            .child(iv::heading("Regions"))
            .child(view().flex_1())
            .child(toggle(
                on,
                "Show the regions",
                "image-regions-on",
                move |v| switch_ui.on.set(v),
            )),
    );
    let label = |s: &str| {
        text(s.to_string())
            .text_size(move || px(look::small()))
            .text_color(palette().text)
    };
    // Shape, and the square's size.
    let shape = ui.shape.get();
    let shape_item = |sh: Shape| -> Option<(String, bool, Act)> {
        let ui = ui.clone();
        let usable = sh != Shape::Square || k.um.is_some();
        usable.then(|| {
            (
                sh.label().to_string(),
                sh == shape,
                Rc::new(move || ui.shape.set(sh)) as Act,
            )
        })
    };
    let name = name_now(doc, &k);
    let rest_act: Act = {
        let (wb, doc, k, name) = (wb.clone(), doc.clone(), k.clone(), name.clone());
        Rc::new(move || {
            if !k.busy {
                let id = new_id(&k);
                save(&wb, &doc, with_rest(k.regions.clone(), &k.field, &name, id));
            }
        })
    };
    let mut shapes: Vec<Option<(String, bool, Act)>> =
        [Shape::Freehand, Shape::Polygon, Shape::Square]
            .into_iter()
            .map(shape_item)
            .filter(Option::is_some)
            .collect();
    shapes.push(None);
    shapes.push(Some((
        format!("{name}: the Rest of the Tissue"),
        false,
        rest_act,
    )));
    let tool = ui.tool.get();
    let counting = ui
        .counting
        .get()
        .filter(|_| tool == Tool::Name)
        .and_then(|c| k.vessels.iter().find(|v| v.channel == c).cloned());
    if counting.is_some() {
        // A counting square's shape and size are fixed.
        s = s.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(label("Shape").w(px(52.0)))
                .child(iv::note("Square, 0.5 × 0.5 mm".into())),
        );
    } else {
        s = s.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(label("Shape").w(px(52.0)))
                .child(dropdown_with(
                    shape.label(),
                    150.0,
                    "image-region-shape",
                    shapes,
                )),
        );
    }
    if shape == Shape::Square && counting.is_none() {
        let size = ui.square_um.get();
        let items = SQUARES
            .iter()
            .map(|um| {
                let ui = ui.clone();
                let um = *um;
                Some((
                    square_label(um),
                    (um - size).abs() < 0.5,
                    Rc::new(move || ui.square_um.set(um)) as Act,
                ))
            })
            .collect();
        s = s.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(label("Size").w(px(52.0)))
                .child(dropdown_with(
                    &square_label(size),
                    150.0,
                    "image-region-size",
                    items,
                )),
        );
    }
    // Name: those in use, New Name…, Exclude, and each vessel marker's
    // counting squares.
    let mut names = k.names();
    for n in ["Tumour", "Stroma"] {
        if !names.iter().any(|x| x == n) && names.len() < 2 {
            names.push(n.to_string());
        }
    }
    if !names.contains(&name) {
        names.insert(0, name.clone());
    }
    let mut items: Vec<Option<(String, bool, Act)>> = names
        .iter()
        .map(|n| {
            let (ui, n2) = (ui.clone(), n.clone());
            Some((
                n.clone(),
                tool != Tool::Exclude && counting.is_none() && *n == name,
                Rc::new(move || {
                    batch(|| {
                        ui.name.set(n2.clone());
                        ui.counting.set(None);
                        ui.square_pick.set(None);
                        if ui.tool.get_untracked() == Tool::Exclude {
                            ui.tool.set(Tool::Name);
                        }
                    })
                }) as Act,
            ))
        })
        .collect();
    items.push(None);
    let typing_ui = ui.clone();
    items.push(Some((
        "New Name…".into(),
        false,
        Rc::new(move || {
            batch(|| {
                typing_ui.new_name.set(String::new());
                typing_ui.typing.set(true);
            })
        }) as Act,
    )));
    let exclude_ui = ui.clone();
    items.push(Some((
        "Exclude".into(),
        tool == Tool::Exclude,
        Rc::new(move || {
            batch(|| {
                exclude_ui.counting.set(None);
                exclude_ui.tool.set(Tool::Exclude);
            })
        }) as Act,
    )));
    if !k.vessels.is_empty() && k.um.is_some() {
        items.push(None);
        for v in &k.vessels {
            let (square_ui, channel) = (ui.clone(), v.channel);
            items.push(Some((
                square_name(&k, v),
                counting.as_ref().is_some_and(|c| c.channel == v.channel),
                Rc::new(move || {
                    batch(|| {
                        square_ui.reset();
                        square_ui.counting.set(Some(channel));
                        square_ui.tool.set(Tool::Name);
                    })
                }) as Act,
            )));
        }
    }
    let shown = match (&counting, tool) {
        (Some(v), _) => square_name(&k, v),
        (None, Tool::Exclude) => EXCLUDED.to_string(),
        (None, _) => name.clone(),
    };
    s = s.child(
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_6))
            .child(label("Name").w(px(52.0)))
            .child(dropdown_with(
                &shown,
                150.0,
                "image-region-name-pick",
                items,
            )),
    );
    if ui.typing.get() {
        let (add_ui, cancel_ui) = (ui.clone(), ui.clone());
        let add = move || {
            let n = add_ui.new_name.get_untracked().trim().to_string();
            if !n.is_empty() {
                batch(|| {
                    add_ui.name.set(n);
                    add_ui.typing.set(false);
                    add_ui.tool.set(Tool::Name);
                });
            }
        };
        s = s.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(
                    crate::quick::view::field(ui.new_name, "A name, such as Necrosis")
                        .flex_1()
                        .test_id("image-region-new-name"),
                )
                .child(
                    crate::window::button("Cancel", false)
                        .test_id("image-region-new-cancel")
                        .on_press(move || cancel_ui.typing.set(false)),
                )
                .child(
                    crate::window::button("Add", true)
                        .test_id("image-region-new-add")
                        .on_press(add),
                ),
        );
    }
    // This field's regions, each removable here.
    let ask = ui.remove_ask.get();
    let mut list = view().gap(px(3.0));
    for (n, exclude, what) in rows_of(&k) {
        let asked = ask.as_ref().is_some_and(|(a, e)| *a == n && *e == exclude);
        let has = k
            .here()
            .any(|r| r.exclude == exclude && (exclude || r.name == n));
        let mut r = view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_6))
            .min_h(px(look::row()))
            .child(
                text(n.clone())
                    .text_size(move || px(look::small()))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text)
                    .w(px(70.0))
                    .flex_none(),
            );
        if asked {
            let (cancel_ui, wb2, doc2, k2) = (ui.clone(), wb.clone(), doc.clone(), k.clone());
            let n2 = n.clone();
            r = r
                .bg(p.ink(look::ROW_HOVER))
                .child(iv::note(format!("Remove {n} from this field?")).flex_1())
                .child(
                    small_button("Cancel", Kind::Plain, true, move || {
                        cancel_ui.remove_ask.set(None)
                    })
                    .test_id("image-region-remove-cancel"),
                )
                .child(
                    red_button("Remove", true, move || {
                        let mut list = k2.regions.clone();
                        list.retain(|r| {
                            !(r.field == k2.field
                                && r.exclude == exclude
                                && (exclude || r.name == n2))
                        });
                        save(&wb2, &doc2, list);
                    })
                    .test_id("image-region-remove"),
                );
        } else {
            r = r.child(iv::note(what).flex_1());
            if has && !k.busy {
                let ask_ui = ui.clone();
                let n2 = n.clone();
                r = r.child(
                    small_button("Remove…", Kind::Plain, true, move || {
                        ask_ui.remove_ask.set(Some((n2.clone(), exclude)))
                    })
                    .test_id("image-region-remove-ask"),
                );
            }
        }
        list = list.child(r);
    }
    s = s.child(list);
    if ask.is_some() {
        let ui2 = ui.clone();
        look::on_escape(move || ui2.remove_ask.set(None));
    }
    s = s.children(squares_rows(wb, doc, &k, counting.as_ref()));
    let hint = match (tool, &counting) {
        (_, Some(_)) => "A click places a square for counting vessels by hand; a click on a square picks it to move.".to_string(),
        (Tool::Off, _) => "One name can be the rest of the tissue, from Shape. Drawn once on a field, a region stays with that field.".to_string(),
        _ => shape.hint().to_string(),
    };
    s = s.child(iv::note(hint));
    if k.um.is_none() {
        s = s.child(iv::note(
            "Square needs the pixel size, which this field doesn’t have.".into(),
        ));
    }
    let bring_wb = wb.clone();
    s = s.child(
        view().flex_row().child(
            crate::window::button("Bring from QuPath…", false)
                .test_id("image-regions-qupath")
                .on_press(move || {
                    bring_wb.select_guide();
                    bring_wb.update_quick(|q| q.step_open = Some(GuidedStepId::ImageQuality));
                    bring_wb.images_qupath_pick();
                }),
        ),
    );
    Some(s)
}

/// The Name menu's entry for a vessel marker's counting squares.
fn square_name(k: &Known, v: &VesselSquares) -> String {
    if k.vessels.len() > 1 {
        format!("{} Square", v.name)
    } else {
        "Square".into()
    }
}

/// The counting squares' lines: how many are placed, the one picked
/// (with Remove… asked in its row), and why a click placed none.
fn squares_rows(
    wb: &Workbench,
    doc: &Doc,
    k: &Known,
    counting: Option<&VesselSquares>,
) -> Vec<View> {
    let ui = &doc.regions;
    let p = palette();
    let mut rows = Vec::new();
    let row_of = |name: String, what: String| {
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_6))
            .min_h(px(look::row()))
            .child(
                text(name)
                    .text_size(move || px(look::small()))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette().text)
                    .w(px(70.0))
                    .flex_none(),
            )
            .child(iv::note(what).flex_1())
    };
    for v in &k.vessels {
        if v.squares.is_empty() && counting.is_none_or(|c| c.channel != v.channel) {
            continue;
        }
        let here = v.squares.iter().filter(|s| s.field == k.field).count();
        let name = if k.vessels.len() > 1 {
            format!("{} squares", v.name)
        } else {
            "Squares".into()
        };
        rows.push(
            row_of(
                name,
                format!(
                    "{} of {} · {} here · 0.25 mm² each",
                    v.squares.len(),
                    area_facts::SQUARES,
                    here
                ),
            )
            .test_id("image-squares"),
        );
    }
    let Some(v) = counting else {
        return rows;
    };
    let picked = ui.square_pick.get();
    if let Some((i, s)) = picked
        .as_ref()
        .and_then(|id| v.squares.iter().enumerate().find(|(_, s)| &s.id == id))
    {
        let n = square_tag(k, v, i);
        if ui.square_ask.get() {
            let (cancel_ui, wb2, doc2, id, channel) =
                (ui.clone(), wb.clone(), doc.clone(), s.id.clone(), v.channel);
            let escape_ui = ui.clone();
            look::on_escape(move || escape_ui.square_ask.set(false));
            rows.push(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_6))
                    .min_h(px(look::row()))
                    .bg(p.ink(look::ROW_HOVER))
                    .child(iv::note(format!("Remove square {n}?")).flex_1())
                    .child(
                        small_button("Cancel", Kind::Plain, true, move || {
                            cancel_ui.square_ask.set(false)
                        })
                        .test_id("image-square-remove-cancel"),
                    )
                    .child(
                        red_button("Remove", !k.busy, move || {
                            wb2.images_remove_square(channel, &id);
                            doc2.regions.reset();
                        })
                        .test_id("image-square-remove"),
                    ),
            );
        } else {
            let ask_ui = ui.clone();
            rows.push(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_6))
                    .min_h(px(look::row()))
                    .child(
                        iv::note(format!(
                            "Square {n} picked: click where it goes, or press Escape."
                        ))
                        .flex_1(),
                    )
                    .child(
                        small_button("Remove…", Kind::Plain, !k.busy, move || {
                            ask_ui.square_ask.set(true)
                        })
                        .test_id("image-square-remove-ask"),
                    ),
            );
        }
        if v.counted {
            rows.push(view().child(iv::note(
                "Moving or removing a square clears its marker’s hand count.".into(),
            )));
        }
    } else if v.squares.len() >= area_facts::SQUARES {
        rows.push(view().child(iv::note(
            "All five are placed: click one to move it.".into(),
        )));
    }
    if let Some(why) = ui.square_note.get() {
        rows.push(
            view().test_id("image-square-note").child(
                text(why)
                    .text_size(move || px(look::small()))
                    .text_color(p.err),
            ),
        );
    }
    rows
}

fn square_label(um: f64) -> String {
    if um >= 1000.0 {
        format!("{} mm", um / 1000.0)
    } else {
        format!("{um:.0} µm")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f64) -> Vec<[f64; 2]> {
        vec![[0.0, 0.0], [x, 0.0], [x, x], [0.0, x]]
    }

    #[test]
    fn a_shape_joins_its_names_region_on_the_field() {
        let list = with_shape(Vec::new(), "f1", "Tumour", false, square(10.0), "a".into());
        let list = with_shape(list, "f1", "Tumour", false, square(4.0), "b".into());
        let list = with_shape(list, "f2", "Tumour", false, square(4.0), "c".into());
        let list = with_shape(list, "f1", "ignored", true, square(2.0), "d".into());
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].polygons.len(), 2);
        assert_eq!(area_px(&list[0]), 116.0);
        assert_eq!(list[2].name, EXCLUDED);
        assert!(list[2].exclude);
    }

    #[test]
    fn one_name_is_the_rest_of_each_field() {
        let list = with_shape(Vec::new(), "f1", "Tumour", false, square(10.0), "a".into());
        let list = with_rest(list, "f1", "Stroma", "r1".into());
        let list = with_rest(list, "f1", "Normal", "r2".into());
        let rest: Vec<_> = list.iter().filter(|r| r.polygons.is_empty()).collect();
        assert_eq!(rest.len(), 1);
        assert_eq!(rest[0].name, "Normal");
    }

    #[test]
    fn a_holed_region_counts_its_ring_less_the_hole() {
        let r = ImageRegion {
            id: "a".into(),
            field: "f".into(),
            name: "Tumour".into(),
            exclude: false,
            polygons: vec![ImagePolygon {
                rings: vec![square(10.0), square(2.0)],
            }],
        };
        assert_eq!(area_px(&r), 96.0);
        assert_eq!(square_label(1000.0), "1 mm");
        assert_eq!(square_label(250.0), "250 µm");
    }
}
