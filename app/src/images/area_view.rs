//! Areas and vessels on the image view (`v-view`; phase 3): the layers
//! Positive areas measured, over the picture (the tissue's edge dashed,
//! each marker's positive area as an edge in its colour, the vessels, and
//! the coverage rings filled, covered or not); an Areas and vessels
//! section on the right with a tick per layer, the legend and this
//! field's counts; and a click on a vessel picks it.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{Call, ImageAreaLayer, ImageSource};

use super::areas::{AreaDraw, AreaLayer, AreaSource, rgb};
use super::geometry;
use super::view as iv;
use super::{Doc, Opened};
use crate::look::{self, palette};
use crate::quick::guided::images::area_facts::{self, AreaSum, AreaTables, SquareCount, Vessel};
use crate::quick::guided::images::view::toggle;
use crate::quick::guided::images::words;
use crate::workbench::Workbench;

/// A document's areas: shown or not, the layers hidden, the vessel picked.
#[derive(Clone)]
pub struct AreasUi {
    pub on: Signal<bool>,
    /// Layers unticked, by key; none yet: the vessel markers' own positive
    /// area is unticked (the vessels show it).
    pub hidden: Signal<Option<BTreeSet<String>>>,
    pub picked: Signal<Option<u32>>,
}

impl Default for AreasUi {
    fn default() -> Self {
        Self::new()
    }
}

impl AreasUi {
    pub fn new() -> Self {
        AreasUi {
            on: signal(true),
            hidden: signal(None),
            picked: signal(None),
        }
    }
}

/// One layer the section lists.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub key: String,
    pub label: String,
    pub layer: AreaLayer,
    /// Shown unless ticked otherwise.
    pub shown_first: bool,
}

/// What Positive areas measured for the shown field (tracked).
#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    pub project: String,
    pub field: String,
    pub revision: u64,
    pub layers: Vec<Listed>,
    /// Markers by Channels row: name and colour.
    pub markers: Vec<(u32, String, [u8; 3])>,
    /// The vessel markers and their coverage marker.
    pub vessels: Vec<(u32, Option<u32>)>,
    pub sum: Option<AreaSum>,
    pub field_vessels: Vec<Vessel>,
    /// Vessels left out at the counting edges, by vessel marker.
    pub left_out: Vec<(u32, u64)>,
    /// Before measuring: the tissue pass's line for this field, shown in
    /// place of the counts.
    pub preview: Option<String>,
    /// The counting squares on this field.
    pub squares: Vec<SquareHere>,
    /// Counting vessels by hand now: Sandhill's vessels and counts stay
    /// hidden.
    pub counting: bool,
}

/// A counting square on the shown field.
#[derive(Clone, Debug, PartialEq)]
pub struct SquareHere {
    pub channel: u32,
    pub id: String,
    /// "Square 2", or "CD31 square 2" with several vessel markers.
    pub label: String,
    /// Its marker's five squares are counted by hand and confirmed.
    pub counted: bool,
}

/// One vessel marker's squares' counts, or why they couldn't be read.
type CountsRead = Result<Rc<Vec<SquareCount>>, String>;
/// A project, its revision and a vessel marker.
type CountsKey = (String, u64, u32);

/// Each square's automatic counts (`read_image_vessel_square_counts`), by
/// project, revision and vessel marker: asked for once (none while asked).
#[derive(Clone)]
pub struct SquareCounts {
    kept: Rc<RefCell<HashMap<CountsKey, Option<CountsRead>>>>,
    arrived: Signal<u64>,
}

impl Default for SquareCounts {
    fn default() -> Self {
        Self::new()
    }
}

impl SquareCounts {
    pub fn new() -> Self {
        SquareCounts {
            kept: Rc::default(),
            arrived: signal(0),
        }
    }

    /// `channel`'s squares' counts (tracked); none while the daemon is
    /// asked.
    pub fn read(
        &self,
        wb: &Workbench,
        project: &str,
        revision: u64,
        channel: u32,
    ) -> Option<CountsRead> {
        let _ = self.arrived.get();
        let key = (project.to_string(), revision, channel);
        if let Some(kept) = self.kept.borrow().get(&key) {
            return kept.clone();
        }
        let daemon = wb.daemon()?;
        self.kept.borrow_mut().insert(key.clone(), None);
        let me = self.clone();
        wb.task(async move {
            let read = daemon
                .call::<Vec<SquareCount>>(Call::ReadImageVesselSquareCounts {
                    project: key.0.clone(),
                    revision: key.1,
                    channel: key.2,
                })
                .await
                .map(Rc::new)
                .map_err(|err| format!("{err:#}"));
            me.kept.borrow_mut().insert(key, Some(read));
            me.arrived.update(|n| *n += 1);
        });
        None
    }
}

/// The shown field's areas, once Positive areas has measured.
pub fn known(wb: &Workbench, doc: &Doc) -> Option<Known> {
    let project = doc.project.get()?;
    let field = match doc.source.get()? {
        ImageSource::Analysis { field, .. } => field,
        ImageSource::File { .. } => return None,
    };
    let analysis = wb.with_quick(|q| q.analysis.clone()).flatten()?;
    let imaging = analysis.imaging.as_ref()?;
    let facts = area_facts::areas(&analysis);
    let mine = wb
        .guide
        .images
        .with(|g| g.project.as_deref() == Some(project.as_str()));
    // Measured with the lines now, as Positive areas' page counts it; an
    // out-of-date measure shows the tissue pass instead.
    let finished = analysis
        .steps
        .iter()
        .find(|s| s.id == sandhill_proto::GuidedStepId::PositiveAreas)
        .is_some_and(|s| crate::quick::guided::finished(s.status));
    if !finished || !facts.measured() || facts.thresholds.is_empty() {
        return mine
            .then(|| tissue_known(&analysis, project, field))
            .flatten();
    }
    let (tables, counting) = wb.guide.images.with(|g| {
        (
            match &g.areas.tables {
                Some((r, Ok(t))) if *r == imaging.revision => Some(t.clone()),
                _ => None,
            },
            g.areas.vessel_hand.is_some(),
        )
    });
    if !mine {
        return None;
    }
    let colour = |c: u32| {
        rgb(&crate::quick::guided::images::areas_run::colour_hex(
            imaging, c,
        ))
    };
    let name = |c: u32| {
        facts
            .thresholds
            .iter()
            .find(|t| t.channel == c)
            .map(|t| t.marker.clone())
            .or_else(|| {
                imaging
                    .channel_map
                    .get(c as usize)
                    .map(|m| m.marker.clone())
            })
            .unwrap_or_else(|| format!("Channel {}", c + 1))
    };
    let chosen = area_facts::area_markers(&analysis).unwrap_or_default();
    let markers: Vec<(u32, String, [u8; 3])> = facts
        .thresholds
        .iter()
        .map(|t| (t.channel, name(t.channel), colour(t.channel)))
        .collect();
    let vessels: Vec<(u32, Option<u32>)> = chosen
        .iter()
        .filter(|m| m.vessels)
        .map(|m| (m.channel, m.coverage))
        .collect();
    let field_vessels: Vec<Vessel> = tables
        .as_ref()
        .map(|t| {
            t.vessels
                .iter()
                .filter(|v| v.field == field)
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let mut layers = vec![Listed {
        key: "tissue".into(),
        label: "Tissue edge".into(),
        layer: AreaLayer {
            layer: ImageAreaLayer::Tissue,
            source: AreaSource::Saved,
            channel: None,
            colour: [200, 200, 200],
            fill: false,
            dashed: true,
            covered: None,
        },
        shown_first: true,
    }];
    for (c, n, col) in &markers {
        let is_vessel = vessels.iter().any(|(v, _)| v == c);
        layers.push(Listed {
            key: format!("positive:{c}"),
            label: format!("{n}+ area"),
            layer: AreaLayer {
                layer: ImageAreaLayer::Positive,
                source: AreaSource::Saved,
                channel: Some(*c),
                colour: *col,
                fill: false,
                dashed: false,
                covered: None,
            },
            shown_first: !is_vessel,
        });
    }
    let several = vessels.len() > 1;
    for (c, cover) in &vessels {
        let col = colour(*c);
        layers.push(Listed {
            key: format!("vessels:{c}"),
            label: if several {
                format!("{} vessels", name(*c))
            } else {
                "Vessels".into()
            },
            layer: AreaLayer {
                layer: ImageAreaLayer::Vessels,
                source: AreaSource::Saved,
                channel: Some(*c),
                colour: col,
                fill: false,
                dashed: false,
                covered: None,
            },
            shown_first: true,
        });
        if let Some(cc) = cover {
            let covered: BTreeSet<u32> = field_vessels
                .iter()
                .filter(|v| v.channel == *c && v.covered == Some(true))
                .map(|v| v.vessel)
                .collect();
            layers.push(Listed {
                key: format!("rings:{c}"),
                label: if several {
                    format!("{} coverage rings", name(*c))
                } else {
                    "Coverage rings".into()
                },
                layer: AreaLayer {
                    layer: ImageAreaLayer::Rings,
                    source: AreaSource::Saved,
                    channel: Some(*c),
                    colour: colour(*cc),
                    fill: true,
                    dashed: false,
                    covered: Some(Rc::new(covered)),
                },
                shown_first: true,
            });
        }
    }
    let mut squares = Vec::new();
    for (c, _) in &vessels {
        let counted = facts.hand_counts(*c).is_some();
        for (i, sq) in facts.squares(*c).iter().enumerate() {
            if sq.field != field {
                continue;
            }
            squares.push(SquareHere {
                channel: *c,
                id: sq.id.clone(),
                label: if several {
                    format!("{} square {}", name(*c), i + 1)
                } else {
                    format!("Square {}", i + 1)
                },
                counted,
            });
        }
    }
    // Counting vessels by hand: Sandhill's vessels stay hidden until all
    // five squares are in.
    if counting {
        layers.retain(|l| {
            !matches!(
                l.layer.layer,
                ImageAreaLayer::Vessels | ImageAreaLayer::Rings
            )
        });
    }
    Some(Known {
        sum: tables.as_ref().and_then(|t| field_sum(t, &field)),
        left_out: vessels
            .iter()
            .map(|(c, _)| (*c, facts.edge_left_out(*c, Some(&field))))
            .collect(),
        project,
        field,
        revision: imaging.revision,
        layers,
        markers,
        vessels,
        field_vessels,
        preview: None,
        squares,
        counting,
    })
}

/// Before measuring: the tissue pass's edge alone, dashed, while it is
/// current (Positive areas' Show the Tissue on Every Field).
fn tissue_known(
    analysis: &sandhill_proto::GuidedAnalysis,
    project: String,
    field: String,
) -> Option<Known> {
    let preview = area_facts::tissue_preview(analysis)?;
    let found = preview.fields.get(&field)?;
    let f = analysis
        .imaging
        .as_ref()?
        .fields
        .iter()
        .find(|f| f.id == field)?;
    let um2 = f.pixel_x_um.unwrap_or(1.0) * f.pixel_y_um.or(f.pixel_x_um).unwrap_or(1.0);
    let all = f64::from(f.width) * f64::from(f.height) * um2;
    let share = if all > 0.0 {
        format!(", {} of the field", pct(found.tissue_um2 / all))
    } else {
        String::new()
    };
    Some(Known {
        project,
        field,
        revision: preview.revision,
        layers: vec![Listed {
            key: "tissue".into(),
            label: "Tissue edge".into(),
            layer: AreaLayer {
                layer: ImageAreaLayer::Tissue,
                source: AreaSource::TissuePreview,
                channel: None,
                colour: [200, 200, 200],
                fill: false,
                dashed: true,
                covered: None,
            },
            shown_first: true,
        }],
        markers: Vec::new(),
        vessels: Vec::new(),
        sum: None,
        field_vessels: Vec::new(),
        left_out: Vec::new(),
        preview: Some(format!(
            "{:.3} mm² of tissue{share}, found before any line.",
            found.tissue_um2 / 1e6
        )),
        squares: Vec::new(),
        counting: false,
    })
}

fn field_sum(t: &AreaTables, field: &str) -> Option<AreaSum> {
    t.by_field
        .iter()
        .find(|(f, _)| f == field)
        .map(|(_, s)| s.clone())
}

/// The layers ticked, in order.
fn shown(doc: &Doc, k: &Known) -> Vec<AreaLayer> {
    let hidden = doc.areas.hidden.get();
    k.layers
        .iter()
        .filter(|l| match &hidden {
            Some(h) => !h.contains(&l.key),
            None => l.shown_first,
        })
        .map(|l| l.layer.clone())
        .collect()
}

fn draw_of(doc: &Doc, k: &Known) -> AreaDraw {
    AreaDraw {
        project: k.project.clone(),
        field: k.field.clone(),
        revision: k.revision,
        layers: shown(doc, k),
        picked: doc.areas.picked.get(),
    }
}

/// The layers over the picture (tracked).
pub fn overlay(wb: &Workbench, doc: &Doc) -> Option<View> {
    if !doc.areas.on.get() {
        return None;
    }
    let k = known(wb, doc)?;
    let opened: Rc<Opened> = doc.opened.get()?;
    let g = iv::geo(doc)?;
    let draw = draw_of(doc, &k);
    if draw.layers.is_empty() {
        return None;
    }
    let level = geometry::level_for(g.zoom, opened.coarse());
    Some(super::areas::overlay(
        wb,
        &wb.images.areas,
        &draw,
        (opened.field.width, opened.field.height),
        opened.tile,
        (g.left, g.top, g.zoom),
        (g.cw, g.ch),
        level,
    ))
}

/// A click with no tool picked: the vessel under it, picked (or none).
pub fn press(wb: &Workbench, doc: &Doc) {
    if doc.hand.get_untracked() || !doc.areas.on.get_untracked() {
        return;
    }
    let Some(k) = untracked(|| known(wb, doc)) else {
        return;
    };
    let (Some((x, y)), Some(opened)) = (doc.pointer.get_untracked(), doc.opened.get_untracked())
    else {
        return;
    };
    let draw = untracked(|| draw_of(doc, &k));
    let vessel =
        wb.images
            .areas
            .vessel_at(&draw, opened.tile, f64::from(x) + 0.5, f64::from(y) + 0.5);
    doc.areas.picked.set(vessel);
}

fn pct(share: f64) -> String {
    if share > 0.0 && share < 0.001 {
        "<0.1%".into()
    } else {
        format!("{:.1}%", share * 100.0)
    }
}

/// "27 vessels in this field · 6 covered · CD31+ 6.1% · αSMA+ 3.2% of
/// 0.098 mm² of tissue".
pub fn counts_line(k: &Known) -> String {
    let mut parts = Vec::new();
    for (c, cover) in &k.vessels {
        let here: Vec<&Vessel> = k
            .field_vessels
            .iter()
            .filter(|v| v.channel == *c && v.counted != Some(false))
            .collect();
        let several = k.vessels.len() > 1;
        let name = k
            .markers
            .iter()
            .find(|m| m.0 == *c)
            .map(|m| m.1.clone())
            .unwrap_or_default();
        parts.push(format!(
            "{}{} in this field",
            if several {
                format!("{name} ")
            } else {
                String::new()
            },
            crate::quick::guided::images::words::n(here.len(), "vessel", "vessels")
        ));
        if cover.is_some() {
            parts.push(format!(
                "{} covered",
                here.iter().filter(|v| v.covered == Some(true)).count()
            ));
        }
    }
    if let Some(sum) = &k.sum {
        for (c, n, _) in &k.markers {
            if let Some(p) = sum.positive_um2.get(c)
                && sum.tissue_um2 > 0.0
            {
                parts.push(format!("{n}+ {}", pct(p / sum.tissue_um2)));
            }
        }
        let last = parts.pop().unwrap_or_default();
        parts.push(format!(
            "{last} of {:.3} mm² of tissue",
            sum.tissue_um2 / 1e6
        ));
    }
    parts.join(" · ")
}

/// The vessel picked, as the drawing's tip says it.
fn picked_line(k: &Known, vessel: u32) -> Option<String> {
    let v = k.field_vessels.iter().find(|v| v.vessel == vessel)?;
    let mut s = format!("Vessel {vessel}");
    if let Some(a) = v.area_um2 {
        s.push_str(&format!(" · {a:.0} µm²"));
    }
    if let Some(d) = v.diameter_um {
        s.push_str(&format!(" · {d:.0} µm across"));
    }
    if let Some(l) = v.lumen_um2 {
        s.push_str(&format!(" · lumen {l:.0} µm²"));
    }
    if let Some(f) = v.ring_fraction {
        let cover = k
            .vessels
            .iter()
            .find(|(c, _)| *c == v.channel)
            .and_then(|(_, cc)| *cc)
            .and_then(|cc| k.markers.iter().find(|m| m.0 == cc))
            .map(|m| m.1.clone())
            .unwrap_or_default();
        s.push_str(&format!(" · ring {:.0}% {cover}+", f * 100.0));
        if v.covered == Some(true) {
            s.push_str(" · covered");
        }
    }
    if v.counted == Some(false) {
        s.push_str(" · touches the bottom or right edge, not counted");
    }
    Some(s)
}

/// A legend line: a chip in the layer's colour, as on the picture.
/// The counting squares' lines on this field: the square zoomed to, else
/// each one here, as "Square 2 · 49 vessels · 11 covered". Sandhill's
/// counts stay hidden until the marker's hand count is confirmed, so
/// counting by hand stays blind.
pub fn square_lines(
    k: &Known,
    zoomed: Option<&str>,
    counts: impl Fn(u32) -> Option<Result<Rc<Vec<SquareCount>>, String>>,
) -> Vec<String> {
    let here: Vec<&SquareHere> = match zoomed.and_then(|id| k.squares.iter().find(|s| s.id == id)) {
        Some(one) => vec![one],
        None => k.squares.iter().collect(),
    };
    let mut lines = Vec::new();
    let mut hidden: Vec<&SquareHere> = Vec::new();
    for sq in here {
        if k.counting || !sq.counted {
            hidden.push(sq);
            continue;
        }
        lines.push(match counts(sq.channel) {
            Some(Ok(rows)) => match rows.iter().find(|r| r.square.id == sq.id) {
                Some(r) => square_line(&sq.label, r),
                None => format!("{}: no count yet.", sq.label),
            },
            Some(Err(why)) => format!("{}: the count couldn’t be read. {why}", sq.label),
            None => format!("{} · counting…", sq.label),
        });
    }
    match hidden.as_slice() {
        [] => {}
        [one] => lines.push(format!(
            "{}: Sandhill’s count shows once the squares are counted by hand.",
            one.label
        )),
        many => lines.push(format!(
            "{} here: Sandhill’s counts show once they are counted by hand.",
            words::n(many.len(), "square", "squares")
        )),
    }
    lines
}

/// "Square 2 · 49 vessels · 11 covered" (no coverage without its marker).
pub fn square_line(label: &str, r: &SquareCount) -> String {
    let mut s = format!(
        "{label} · {}",
        words::n(r.vessels as usize, "vessel", "vessels")
    );
    if let Some(c) = r.covered {
        s.push_str(&format!(" · {} covered", crate::quick::guided::count(c)));
    }
    s
}

fn legend_item(colour: [u8; 3], fill: bool, label: &str) -> View {
    let [r, g, b] = colour;
    let c = rgb_colour(r, g, b);
    let chip = view().w(px(14.0)).h(px(10.0)).rounded(px(2.0)).flex_none();
    let chip = if fill {
        chip.bg(c.opacity(0.45))
    } else {
        chip.border(px(2.0)).border_color(c)
    };
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .child(
            view()
                .p(px(2.0))
                .rounded(px(3.0))
                .bg(rgb_colour(0, 0, 0))
                .child(chip),
        )
        .child(
            text(label.to_string())
                .text_size(move || px(look::small()))
                .text_color(palette().text),
        )
}

fn rgb_colour(r: u8, g: u8, b: u8) -> nsh_core::color::Rgba {
    rgba((u32::from(r) << 24) | (u32::from(g) << 16) | (u32::from(b) << 8) | 0xff)
}

/// The Areas and vessels section on the right side (tracked).
pub fn section(wb: &Workbench, doc: &Doc) -> Option<View> {
    let k = known(wb, doc)?;
    let ui = doc.areas.clone();
    let on = ui.on.get();
    let switch_ui = ui.clone();
    let mut s = iv::section().test_id("image-areas").child(
        view()
            .flex_row()
            .items_center()
            .child(iv::heading("Areas and vessels"))
            .child(view().flex_1())
            .child(toggle(
                on,
                "Show the areas and vessels",
                "image-areas-on",
                move |v| switch_ui.on.set(v),
            )),
    );
    let summary = k.preview.clone().unwrap_or_else(|| counts_line(&k));
    if !on {
        return Some(s.child(iv::note(summary)));
    }
    let hidden = ui.hidden.get().unwrap_or_else(|| {
        k.layers
            .iter()
            .filter(|l| !l.shown_first)
            .map(|l| l.key.clone())
            .collect()
    });
    let mut ticks = view().gap(px(3.0));
    for l in &k.layers {
        let ticked = !hidden.contains(&l.key);
        let (ui, key, all) = (ui.clone(), l.key.clone(), hidden.clone());
        ticks = ticks.child(
            crate::welcome::widgets::checkbox(ticked, &l.label, move |v| {
                let mut h = all.clone();
                if v {
                    h.remove(&key);
                } else {
                    h.insert(key.clone());
                }
                ui.hidden.set(Some(h));
            })
            .test_id("image-areas-layer"),
        );
    }
    s = s.child(ticks);
    if k.preview.is_some() {
        return Some(s.child(iv::note(summary)));
    }
    let mut legend = view().gap(px(3.0));
    for (c, cover) in &k.vessels {
        let col = k
            .markers
            .iter()
            .find(|m| m.0 == *c)
            .map_or([200; 3], |m| m.2);
        legend = legend.child(legend_item(col, false, "Vessel edge"));
        if let Some(cc) = cover {
            let cc = k
                .markers
                .iter()
                .find(|m| m.0 == *cc)
                .map_or([200; 3], |m| m.2);
            legend = legend
                .child(legend_item(cc, true, "Ring, covered"))
                .child(legend_item([170, 170, 170], true, "Ring, not covered"));
        }
    }
    for (c, n, col) in &k.markers {
        if !k.vessels.iter().any(|(v, _)| v == c) {
            legend = legend.child(legend_item(*col, false, &format!("{n}+ area")));
        }
    }
    legend = legend.child(legend_item(super::outlines::SELECTED, false, "Picked"));
    s = s.child(legend).child(iv::note(summary));
    let left: u64 = k.left_out.iter().map(|(_, n)| n).sum();
    if left > 0 {
        s = s.child(iv::note(format!(
            "{} touching the bottom or right edge left out of the count; those touching the top or left count.",
            crate::quick::guided::images::words::n(left as usize, "vessel", "vessels")
        )));
    }
    let zoomed = doc.regions.square_shown.get();
    for line in square_lines(&k, zoomed.as_deref(), |c| {
        wb.images.square_counts.read(wb, &k.project, k.revision, c)
    }) {
        s = s.child(iv::note(line).test_id("image-square-count"));
    }
    if let Some(v) = ui.picked.get()
        && let Some(line) = picked_line(&k, v)
    {
        s = s.child(
            text(line)
                .text_size(move || px(look::small()))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette().text)
                .test_id("image-areas-picked"),
        );
    } else if !k.vessels.is_empty() {
        s = s.child(iv::note("Click a vessel to see its size and ring.".into()));
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vessel(n: u32, covered: bool, counted: bool) -> Vessel {
        Vessel {
            field: "f".into(),
            sample: "P01_T".into(),
            region: String::new(),
            channel: 1,
            vessel: n,
            area_um2: Some(612.0),
            diameter_um: Some(28.0),
            longest_um: Some(40.0),
            lumen_um2: Some(210.0),
            ring_fraction: Some(0.46),
            covered: Some(covered),
            counted: Some(counted),
        }
    }

    #[test]
    fn a_square_shows_its_count_only_once_counted_by_hand() {
        let here = |id: &str, label: &str, counted: bool| SquareHere {
            channel: 1,
            id: id.into(),
            label: label.into(),
            counted,
        };
        let mut k = Known {
            project: "/p".into(),
            field: "f".into(),
            revision: 3,
            layers: Vec::new(),
            markers: Vec::new(),
            vessels: vec![(1, Some(2))],
            sum: None,
            field_vessels: Vec::new(),
            left_out: Vec::new(),
            preview: None,
            squares: vec![here("a", "Square 1", false), here("b", "Square 2", false)],
            counting: false,
        };
        let row = |id: &str, vessels: u64, covered: Option<u64>| SquareCount {
            square: area_facts::SavedSquare {
                id: id.into(),
                ..Default::default()
            },
            vessels,
            covered,
            ..Default::default()
        };
        let rows = Rc::new(vec![row("a", 1, Some(0)), row("b", 49, Some(11))]);
        let counts = |_| Some(Ok(rows.clone()));
        // Not counted by hand yet: no number shows.
        assert_eq!(
            square_lines(&k, None, counts),
            ["2 squares here: Sandhill’s counts show once they are counted by hand."]
        );
        assert_eq!(
            square_lines(&k, Some("b"), counts),
            ["Square 2: Sandhill’s count shows once the squares are counted by hand."]
        );
        // Confirmed: the zoomed square's line, or each one's.
        for sq in &mut k.squares {
            sq.counted = true;
        }
        assert_eq!(
            square_lines(&k, Some("b"), counts),
            ["Square 2 · 49 vessels · 11 covered"]
        );
        assert_eq!(
            square_lines(&k, None, counts),
            [
                "Square 1 · 1 vessel · 0 covered",
                "Square 2 · 49 vessels · 11 covered"
            ]
        );
        // Counting again: hidden while it lasts.
        k.counting = true;
        assert_eq!(square_lines(&k, Some("a"), counts).len(), 1);
        assert!(!square_lines(&k, Some("a"), counts)[0].contains("vessel"));
        // Without coverage asked for, no covered count.
        assert_eq!(
            square_line("Square 3", &row("c", 7, None)),
            "Square 3 · 7 vessels"
        );
    }

    #[test]
    fn the_counts_leave_out_vessels_at_the_bottom_and_right_edges() {
        let mut sum = AreaSum {
            tissue_um2: 98_000.0,
            ..AreaSum::default()
        };
        sum.positive_um2.insert(1, 5_978.0);
        sum.positive_um2.insert(2, 3_136.0);
        let k = Known {
            project: "/p".into(),
            field: "f".into(),
            revision: 3,
            layers: Vec::new(),
            markers: vec![
                (1, "CD31".into(), [0, 200, 0]),
                (2, "αSMA".into(), [200, 0, 200]),
            ],
            vessels: vec![(1, Some(2))],
            sum: Some(sum),
            field_vessels: vec![
                vessel(14, true, true),
                vessel(15, false, true),
                vessel(16, true, false),
            ],
            left_out: vec![(1, 1)],
            preview: None,
            squares: Vec::new(),
            counting: false,
        };
        assert_eq!(
            counts_line(&k),
            "2 vessels in this field · 1 covered · CD31+ 6.1% · αSMA+ 3.2% of 0.098 mm² of tissue"
        );
        assert_eq!(
            picked_line(&k, 14).unwrap(),
            "Vessel 14 · 612 µm² · 28 µm across · lumen 210 µm² · ring 46% αSMA+ · covered"
        );
    }
}
