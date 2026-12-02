//! Cells on the image view (`checkView`, `k-fixes`, `p-view`; questions
//! 507, 508, 509 and 514): the outlines Find the cells drew, over the
//! picture; a Cells section on the right with Outlines by, the legend and
//! this field's counts; and the fixing tools in the bar: Look, Remove,
//! Merge, Split, Draw and Exclude a Region. Every fix goes to the daemon
//! (`edit_image_cells`) and comes back with a new revision, so the
//! outlines are fetched again. Draw and Exclude a Region share one way to
//! draw: points clicked around, closed by Return or a click on the first.

use nsh_core::element::{ImageSrc, svg};
use nsh_core::prelude::*;
use sandhill_proto::{CellCorrection, CellThreshold, ImageSource};

use super::geometry::{self, TileAt};
use super::outlines::{self, OutlineSpec, SELECTED};
use super::view as iv;
use super::{Doc, Opened};
use crate::look::{self, palette};
use crate::quick::guided::images::view::{Act, dropdown_with, toggle};
use crate::quick::guided::images::{Work, facts};
use crate::quick::view::pill;
use crate::workbench::Workbench;

/// The fixing tools, in the bar's order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Look,
    Remove,
    Merge,
    Split,
    Draw,
    Exclude,
}

impl Tool {
    pub const ALL: [Tool; 6] = [
        Tool::Look,
        Tool::Remove,
        Tool::Merge,
        Tool::Split,
        Tool::Draw,
        Tool::Exclude,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tool::Look => "Look",
            Tool::Remove => "Remove",
            Tool::Merge => "Merge",
            Tool::Split => "Split",
            Tool::Draw => "Draw",
            Tool::Exclude => "Exclude a Region",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Tool::Look => "image-tool-look",
            Tool::Remove => "image-tool-remove",
            Tool::Merge => "image-tool-merge",
            Tool::Split => "image-tool-split",
            Tool::Draw => "image-tool-draw",
            Tool::Exclude => "image-tool-exclude",
        }
    }

    /// What a click does.
    pub fn hint(self) -> &'static str {
        match self {
            Tool::Look => "A click picks a cell and shows its number.",
            Tool::Remove => {
                "A click on a cell that isn’t one, a speck or a fold’s edge, takes it out of every count."
            }
            Tool::Merge => "Click two outlines that are one cell cut in two, then Return.",
            Tool::Split => {
                "Click on each side of a cell that is two: each side keeps the part of the nucleus it holds."
            }
            Tool::Draw => {
                "Click around a cell that was missed; Return or a click on the first point closes it."
            }
            Tool::Exclude => {
                "Click around a part to leave out, a fold or a bubble; Return or a click on the first point closes it."
            }
        }
    }

    fn draws(self) -> bool {
        matches!(self, Tool::Draw | Tool::Exclude)
    }
}

/// Outlines by (question 514): every found cell, one marker's line, or
/// both, double-positive cells in white.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum By {
    #[default]
    Found,
    First,
    Second,
    Both,
}

/// A document's cells: shown or not, by what, the tool and what it has
/// picked or drawn.
#[derive(Clone)]
pub struct CellsUi {
    pub on: Signal<bool>,
    pub by: Signal<By>,
    pub tool: Signal<Tool>,
    /// Cells picked (Look, Merge, Split's cell), drawn in yellow.
    pub picked: Signal<Vec<u32>>,
    /// Split's line or Draw's points, in full-resolution pixels.
    pub points: Signal<Vec<(f64, f64)>>,
    /// The pointer is over the picture. The pointer keeps the last pixel
    /// it was over, so a click on the black around the picture checks
    /// this and does nothing.
    pub over: std::rc::Rc<std::cell::Cell<bool>>,
}

impl Default for CellsUi {
    fn default() -> Self {
        Self::new()
    }
}

impl CellsUi {
    pub fn new() -> Self {
        CellsUi {
            on: signal(true),
            by: signal(By::Found),
            tool: signal(Tool::Look),
            picked: signal(Vec::new()),
            points: signal(Vec::new()),
            over: std::rc::Rc::new(std::cell::Cell::new(false)),
        }
    }

    /// What was picked or drawn is dropped (another field, another tool,
    /// Escape, a fix sent).
    pub fn reset(&self) {
        batch(|| {
            if !self.picked.with_untracked(Vec::is_empty) {
                self.picked.set(Vec::new());
            }
            if !self.points.with_untracked(Vec::is_empty) {
                self.points.set(Vec::new());
            }
        });
    }
}

/// What the analysis says about the shown field's cells (tracked).
#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    pub project: String,
    pub field: String,
    pub revision: u64,
    /// The saved lines, with their markers' names.
    pub lines: Vec<(String, CellThreshold)>,
    /// This field's cells, fixes and excluded regions.
    pub cells: Option<u32>,
    pub fixes: usize,
    pub regions: usize,
    /// A fix anywhere in the analysis (Undo takes back the last).
    pub any_fixes: bool,
    /// A find job runs, or a save is on its way.
    pub busy: bool,
    /// Count a Few by Hand is open: the outlines stay hidden (question 509).
    pub counting: bool,
}

/// The shown field's cells, once Find the cells has a whole run.
pub fn known(wb: &Workbench, doc: &Doc) -> Option<Known> {
    let project = doc.project.get()?;
    let field = match doc.source.get()? {
        ImageSource::Analysis { field, .. } => field,
        ImageSource::File { .. } => return None,
    };
    let analysis = wb.with_quick(|q| q.analysis.clone()).flatten()?;
    let revision = analysis.imaging.as_ref()?.revision;
    let run = facts::find(&analysis).full?;
    let check = facts::check(&analysis);
    let positive = facts::positive(&analysis);
    let (busy, counting, mine) = wb.guide.images.with(|g| {
        (
            g.sending || g.running(Work::Find),
            g.cells.hand.is_some(),
            g.project.as_deref() == Some(project.as_str()),
        )
    });
    if !mine {
        return None;
    }
    Some(Known {
        revision,
        lines: positive
            .thresholds
            .iter()
            .map(|l| {
                (
                    l.marker.clone(),
                    CellThreshold {
                        channel: l.channel,
                        value: l.value,
                        method: l.method,
                    },
                )
            })
            .collect(),
        cells: run
            .fields
            .iter()
            .find(|f| f.field == field)
            .map(|f| f.cells),
        fixes: check.corrections.get(&field).map_or(0, Vec::len),
        regions: check.excluded_regions.get(&field).map_or(0, Vec::len),
        any_fixes: check.fixes() > 0,
        busy,
        counting,
        project,
        field,
    })
}

/// Outlines by, as far as the saved lines allow.
fn by_now(k: &Known, by: By) -> By {
    match (by, k.lines.len()) {
        (By::First, n) if n >= 1 => By::First,
        (By::Second | By::Both, n) if n >= 2 => by,
        _ => By::Found,
    }
}

/// A marker's colour in the picture, as RGB bytes.
fn marker_rgb(opened: &Opened, channel: u32) -> Option<[u8; 3]> {
    let k = opened
        .field
        .planes
        .iter()
        .position(|p| p.channel == channel)
        .unwrap_or(channel as usize);
    let c = opened.colours.get(k)?;
    Some(c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8))
}

/// The outlines asked for: the field at its revision, by the lines chosen.
fn spec(k: &Known, by: By, opened: &Opened, selected: Vec<u32>) -> OutlineSpec {
    let mut s = OutlineSpec::new(k.project.clone(), k.field.clone(), k.revision);
    let line = |i: usize| k.lines.get(i).map(|l| l.1.clone());
    let colour = |i: usize, or: [u8; 3]| {
        k.lines
            .get(i)
            .and_then(|l| marker_rgb(opened, l.1.channel))
            .unwrap_or(or)
    };
    let [a, b] = s.colours;
    match by_now(k, by) {
        By::Found => {}
        By::First => {
            s.threshold = line(0);
            s.colours = [colour(0, a), b];
        }
        By::Second => {
            s.threshold = line(1);
            s.colours = [colour(1, a), b];
        }
        By::Both => {
            s.threshold = line(0);
            s.second = line(1);
            s.colours = [colour(0, a), colour(1, b)];
        }
    }
    s.selected = selected;
    s
}

/// The outlines over the picture (tracked), hidden while counting by hand.
pub fn overlay(wb: &Workbench, doc: &Doc) -> Option<View> {
    let ui = &doc.cells;
    if !ui.on.get() {
        return None;
    }
    let k = known(wb, doc)?;
    if k.counting {
        return None;
    }
    let opened = doc.opened.get()?;
    let g = iv::geo(doc)?;
    let spec = spec(&k, ui.by.get(), &opened, ui.picked.get());
    let level = geometry::level_for(g.zoom, opened.coarse());
    Some(outlines::overlay(
        wb,
        &wb.images.outlines,
        &spec,
        (opened.field.width, opened.field.height),
        opened.tile,
        (g.left, g.top, g.zoom),
        (g.cw, g.ch),
        level,
    ))
}

/// The cell at full-resolution point (x, y), from its full-resolution
/// outline tile (asked for when missing; tracked).
fn cell_at(wb: &Workbench, doc: &Doc, (x, y): (f64, f64)) -> Option<u32> {
    if x < 0.0 || y < 0.0 {
        return None;
    }
    let k = known(wb, doc)?;
    let opened = doc.opened.get()?;
    let s = spec(&k, doc.cells.by.get(), &opened, Vec::new());
    let tile = opened.tile.max(1);
    let (px_, py_) = (x as u32, y as u32);
    if px_ >= opened.field.width || py_ >= opened.field.height {
        return None;
    }
    let at = TileAt {
        level: 0,
        tx: px_ / tile,
        ty: py_ / tile,
        x: px_ / tile * tile,
        y: py_ / tile * tile,
        w: tile,
        h: tile,
    };
    let t = wb.images.outlines.get(wb, &s, &at)?;
    t.cell_at(px_ - at.x, py_ - at.y)
}

/// The cell under the pointer (tracked).
pub fn cell_under(wb: &Workbench, doc: &Doc) -> Option<u32> {
    if !doc.cells.on.get() {
        return None;
    }
    let (x, y) = doc.pointer.get()?;
    cell_at(wb, doc, (f64::from(x) + 0.5, f64::from(y) + 0.5))
}

fn send(wb: &Workbench, doc: &Doc, k: &Known, fix: CellCorrection) {
    if k.busy {
        return;
    }
    wb.images_edit_cells(k.field.clone(), vec![fix]);
    doc.cells.reset();
}

/// A click on the picture, by the tool.
pub fn press(wb: &Workbench, doc: &Doc) {
    if doc.hand.get_untracked() {
        return;
    }
    let Some(k) = untracked(|| known(wb, doc)) else {
        return;
    };
    if k.counting || !doc.cells.on.get_untracked() || !doc.cells.over.get() {
        return;
    }
    let Some((x, y)) = doc.pointer.get_untracked() else {
        return;
    };
    let ui = &doc.cells;
    let at = (f64::from(x) + 0.5, f64::from(y) + 0.5);
    let cell = untracked(|| cell_at(wb, doc, at));
    match ui.tool.get_untracked() {
        Tool::Look => ui.picked.set(cell.into_iter().collect()),
        Tool::Remove => {
            if let Some(cell) = cell {
                send(wb, doc, &k, CellCorrection::Remove { cell });
            }
        }
        Tool::Merge => {
            if let Some(cell) = cell {
                ui.picked
                    .update(|p| match p.iter().position(|c| *c == cell) {
                        Some(i) => {
                            p.remove(i);
                        }
                        None => {
                            if p.len() >= 2 {
                                p.remove(0);
                            }
                            p.push(cell);
                        }
                    });
            }
        }
        Tool::Split => {
            let mut points = ui.points.get_untracked();
            points.push(at);
            if points.len() < 2 {
                ui.points.set(points);
                return;
            }
            let (a, b) = (points[0], points[1]);
            let mid = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
            let target = untracked(|| {
                cell_at(wb, doc, mid)
                    .or_else(|| cell_at(wb, doc, a))
                    .or_else(|| cell_at(wb, doc, b))
            });
            match target {
                Some(cell) => send(
                    wb,
                    doc,
                    &k,
                    CellCorrection::Split {
                        cell,
                        line: [[a.0, a.1], [b.0, b.1]],
                    },
                ),
                None => ui.reset(),
            }
        }
        Tool::Draw | Tool::Exclude => {
            let points = ui.points.get_untracked();
            let zoom = untracked(|| iv::geo(doc)).map_or(1.0, |g| g.zoom);
            // A click within a few points of the first closes the outline.
            if points.len() >= 3 {
                let (fx, fy) = points[0];
                if ((fx - at.0).powi(2) + (fy - at.1).powi(2)).sqrt() * zoom <= 8.0 {
                    finish(wb, doc);
                    return;
                }
            }
            ui.points.update(|p| p.push(at));
        }
    }
}

/// Return: Merge's two cells, or Draw's outline closed.
pub fn finish(wb: &Workbench, doc: &Doc) {
    let Some(k) = untracked(|| known(wb, doc)) else {
        return;
    };
    let ui = &doc.cells;
    match ui.tool.get_untracked() {
        Tool::Merge => {
            let p = ui.picked.get_untracked();
            if let [a, b] = p[..] {
                send(wb, doc, &k, CellCorrection::Merge { cells: [a, b] });
            }
        }
        t if t.draws() => {
            let outline: Vec<[f64; 2]> = ui
                .points
                .get_untracked()
                .iter()
                .map(|(x, y)| [*x, *y])
                .collect();
            if outline.len() < 3 {
                return;
            }
            let fix = if t == Tool::Draw {
                CellCorrection::Draw {
                    outline,
                    nucleus: None,
                }
            } else {
                CellCorrection::ExcludeRegion { outline }
            };
            send(wb, doc, &k, fix);
        }
        _ => {}
    }
}

/// ⌘Z in the picture (Q522): Undo the Last Fix, when its button is shown
/// and can be pressed. Says whether it did.
pub fn undo(wb: &Workbench, doc: &Doc) -> bool {
    // Only while the picture shows: its tab stays built behind the Guide,
    // a diff or a folded editor, and ⌘Z there must not take a fix back.
    let shown = untracked(|| {
        !wb.guide_active()
            && !wb.git.diff_shown.get()
            && wb.layout.visible(crate::layout::Panel::Editor)
    });
    if !shown {
        return false;
    }
    let Some(k) = untracked(|| known(wb, doc)) else {
        return false;
    };
    if !can_undo(&k) {
        return false;
    }
    wb.images_undo_fix();
    true
}

/// Undo the Last Fix can be pressed: a fix to take back, nothing being
/// found or saved, and not while counting by hand (the section is hidden).
fn can_undo(k: &Known) -> bool {
    k.any_fixes && !k.busy && !k.counting
}

/// Split's line or Draw's points, in the selection's yellow, with the
/// pointer's next point (tracked).
pub fn marks(doc: &Doc) -> Option<View> {
    let points = doc.cells.points.get();
    if points.is_empty() {
        return None;
    }
    let g = iv::geo(doc)?;
    let tool = doc.cells.tool.get();
    let at = |(x, y): (f64, f64)| (g.left + x * g.zoom, g.top + y * g.zoom);
    let mut placed: Vec<(f64, f64)> = points.iter().map(|p| at(*p)).collect();
    if let Some((x, y)) = doc.pointer.get() {
        placed.push(at((f64::from(x) + 0.5, f64::from(y) + 0.5)));
    }
    let [r, gr, b] = SELECTED;
    let yellow = format!("#{r:02x}{gr:02x}{b:02x}");
    let list = placed
        .iter()
        .map(|(x, y)| format!("{x:.1},{y:.1}"))
        .collect::<Vec<_>>()
        .join(" ");
    let shape = if tool.draws() && placed.len() >= 3 {
        format!(
            r#"<polygon points="{list}" fill="{yellow}" fill-opacity="0.12" stroke="{yellow}" stroke-width="1.6"/>"#
        )
    } else {
        let dash = if tool == Tool::Split {
            r#" stroke-dasharray="5 3""#
        } else {
            ""
        };
        format!(
            r#"<polyline points="{list}" fill="none" stroke="{yellow}" stroke-width="2"{dash}/>"#
        )
    };
    let dots: String = points
        .iter()
        .map(|p| {
            let (x, y) = at(*p);
            format!(r#"<circle cx="{x:.1}" cy="{y:.1}" r="2.6" fill="{yellow}"/>"#)
        })
        .collect();
    let (w, h) = (g.cw, g.ch);
    let markup = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w:.0}" height="{h:.0}" viewBox="0 0 {w:.0} {h:.0}">{shape}{dots}</svg>"#
    );
    Some(
        view()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size_full()
            .child(
                svg(ImageSrc::svg_markup(&markup))
                    .w(px(w as f32))
                    .h(px(h as f32)),
            ),
    )
}

/// The bar's tools, once the field has cells (tracked).
pub fn tools(wb: &Workbench, doc: &Doc) -> Option<View> {
    let k = known(wb, doc)?;
    if k.counting {
        return None;
    }
    let tool = doc.cells.tool.get();
    let mut seg = view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_2))
        .flex_none()
        .test_id("image-tools");
    for t in Tool::ALL {
        let doc = doc.clone();
        seg = seg.child(
            pill(t.label(), t == tool, move || {
                let ui = &doc.cells;
                batch(|| {
                    ui.reset();
                    ui.tool.set(t);
                    if t != Tool::Look {
                        ui.on.set(true);
                        doc.hand.set(false);
                    }
                });
            })
            .tooltip(look::tip(t.hint()))
            .test_id(t.id()),
        );
    }
    Some(
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_6))
            .flex_none()
            .child(seg)
            .child(view().w(px(1.0)).h(px(16.0)).bg(palette().line).flex_none()),
    )
}

/// What the tool is doing, over the picture's foot: Merge's two cells,
/// Split's second point, Draw's outline, with Cancel and the fix's
/// button (tracked).
pub fn pending(wb: &Workbench, doc: &Doc) -> Option<View> {
    let tool = doc.cells.tool.get();
    let picked = doc.cells.picked.get().len();
    let points = doc.cells.points.get().len();
    let (words, finish_label, ready) = match tool {
        Tool::Merge if picked > 0 => (
            if picked == 1 {
                "1 cell picked: click the other half.".to_string()
            } else {
                "2 cells picked: Return merges them.".to_string()
            },
            Some("Merge 2 Cells"),
            picked == 2,
        ),
        Tool::Split if points == 1 => (
            "Now click on the other side of the cell.".to_string(),
            None,
            false,
        ),
        Tool::Draw | Tool::Exclude if points > 0 => (
            format!(
                "{} clicked: Return or a click on the first point closes it.",
                crate::quick::guided::images::words::n(points, "point", "points")
            ),
            Some(if tool == Tool::Draw {
                "Draw the Cell"
            } else {
                "Exclude the Region"
            }),
            points >= 3,
        ),
        _ => return None,
    };
    let busy = untracked(|| known(wb, doc)).is_none_or(|k| k.busy);
    let p = palette();
    let cancel_doc = doc.clone();
    let mut bar = look::float_surface()
        .absolute()
        .bottom(px(look::GAP_12))
        .left(px(look::GAP_12))
        .flex_row()
        .items_center()
        .gap(px(look::GAP_8))
        .px(px(look::GAP_8))
        .py(px(look::GAP_6))
        .test_id("image-cells-pending")
        .child(
            text(words)
                .text_size(move || px(look::small()))
                .text_color(p.text),
        )
        .child(
            crate::window::button("Cancel", false)
                .test_id("image-cells-cancel")
                .on_press(move || cancel_doc.cells.reset()),
        );
    if let Some(label) = finish_label {
        let (wb, doc) = (wb.clone(), doc.clone());
        let b = crate::window::button(label, true).test_id("image-cells-finish");
        bar = bar.child(if ready && !busy {
            b.on_press(move || finish(&wb, &doc))
        } else {
            b.opacity(0.5).disabled(true)
        });
    }
    Some(bar)
}

/// A legend line: the outline's colour on a black chip, as on the picture.
fn legend_item(colour: AdaptiveColor, label: String) -> View {
    let p = palette();
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_4))
        .child(
            view()
                .w(px(18.0))
                .h(px(10.0))
                .flex_none()
                .rounded(px(2.0))
                .bg(super::paint::black())
                .items_center()
                .justify_center()
                .child(view().w(px(12.0)).h(px(2.0)).bg(colour)),
        )
        .child(
            text(label)
                .text_size(move || px(look::small()))
                .text_color(p.text),
        )
}

fn rgb_colour([r, g, b]: [u8; 3], alpha: f32) -> AdaptiveColor {
    let hex = (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b);
    look::both_a(hex, alpha, hex, alpha)
}

/// The legend for Outlines by.
fn legend(k: &Known, by: By, opened: &Opened) -> View {
    let s = spec(k, by, opened, Vec::new());
    let name = |i: usize| k.lines.get(i).map(|l| l.0.clone()).unwrap_or_default();
    let white = rgb_colour([255, 255, 255], 0.85);
    let grey = rgb_colour([160, 160, 160], 0.8);
    let faint = rgb_colour([255, 255, 255], 0.45);
    let picked = rgb_colour(SELECTED, 1.0);
    let items: Vec<(AdaptiveColor, String)> = match by_now(k, by) {
        By::Found => vec![
            (white, "Found".into()),
            (faint, "Removed or left out".into()),
            (picked, "Picked".into()),
        ],
        By::First | By::Second => {
            let i = usize::from(by_now(k, by) == By::Second);
            vec![
                (
                    rgb_colour(s.colours[0], 1.0),
                    format!("{} positive", name(i)),
                ),
                (grey, "Negative".into()),
                (faint, "Left out".into()),
            ]
        }
        By::Both => vec![
            (rgb_colour(s.colours[0], 1.0), format!("{} only", name(0))),
            (rgb_colour(s.colours[1], 1.0), format!("{} only", name(1))),
            (white, "Both".into()),
            (grey, "Neither".into()),
        ],
    };
    let mut v = view()
        .flex_row()
        .flex_wrap()
        .gap(px(look::GAP_6))
        .test_id("image-cells-legend");
    for (c, label) in items {
        v = v.child(legend_item(c, label));
    }
    v
}

/// "612 cells found in this field · 3 fixes · 1 region excluded".
fn counts_line(k: &Known) -> String {
    use crate::quick::guided::images::words::n;
    let mut parts = Vec::new();
    if let Some(cells) = k.cells {
        parts.push(format!(
            "{} found in this field",
            n(cells as usize, "cell", "cells")
        ));
    }
    if k.fixes > 0 {
        parts.push(n(k.fixes, "fix", "fixes"));
    }
    if k.regions > 0 {
        parts.push(format!("{} excluded", n(k.regions, "region", "regions")));
    }
    parts.join(" · ")
}

/// The right side's Cells section (tracked).
pub fn section(wb: &Workbench, doc: &Doc) -> Option<View> {
    let k = known(wb, doc)?;
    let opened = doc.opened.get()?;
    let ui = doc.cells.clone();
    let on = ui.on.get();
    let by = by_now(&k, ui.by.get());
    let switch_ui = ui.clone();
    let mut s = iv::section().test_id("image-cells").child(
        view()
            .flex_row()
            .items_center()
            .child(iv::heading("Cells"))
            .child(view().flex_1())
            .children((!k.counting).then(|| {
                toggle(
                    on,
                    "Show the cells’ outlines",
                    "image-cells-on",
                    move |v| switch_ui.on.set(v),
                )
            })),
    );
    if k.counting {
        return Some(s.child(iv::note(
            "Hidden while you count a few by hand, so they can’t lead your eye.".into(),
        )));
    }
    if !on {
        return Some(s.child(iv::note(counts_line(&k))));
    }
    if !k.lines.is_empty() {
        let item = |label: String, value: By| -> Option<(String, bool, Act)> {
            let ui = ui.clone();
            Some((
                label,
                by == value,
                std::rc::Rc::new(move || ui.by.set(value)) as Act,
            ))
        };
        let name = |i: usize| k.lines.get(i).map(|l| l.0.clone()).unwrap_or_default();
        let mut items = vec![item("Found cells".into(), By::Found), None];
        items.push(item(name(0), By::First));
        if k.lines.len() >= 2 {
            items.push(item(name(1), By::Second));
            items.push(item(format!("{} and {}", name(0), name(1)), By::Both));
        }
        let value = match by {
            By::Found => "Found cells".to_string(),
            By::First => name(0),
            By::Second => name(1),
            By::Both => format!("{} and {}", name(0), name(1)),
        };
        s = s.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(
                    text("Outlines by")
                        .text_size(move || px(look::small()))
                        .text_color(palette().text),
                )
                .child(view().flex_1())
                .child(dropdown_with(&value, 150.0, "image-cells-by", items)),
        );
    }
    s = s
        .child(legend(&k, by, &opened))
        .child(iv::note(counts_line(&k)));
    let picked = ui.picked.get();
    if ui.tool.get() == Tool::Look
        && let [cell] = picked[..]
    {
        s = s.child(
            text(format!(
                "Cell {}",
                crate::quick::guided::count(u64::from(cell))
            ))
            .text_size(move || px(look::small()))
            .font_weight(FontWeight::MEDIUM)
            .text_color(palette().text)
            .test_id("image-cells-picked"),
        );
    }
    s = s.child(iv::note(ui.tool.get().hint().into()));
    if k.any_fixes {
        let wb = wb.clone();
        let b = crate::window::button("Undo the Last Fix", false)
            .tooltip(look::tip("Undo the Last Fix (⌘Z)"))
            .test_id("image-cells-undo");
        s = s.child(view().flex_row().child(if can_undo(&k) {
            b.on_press(move || wb.images_undo_fix())
        } else {
            b.opacity(0.5).disabled(true)
        }));
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(lines: usize) -> Known {
        let line = |c: u32| {
            (
                format!("M{c}"),
                CellThreshold {
                    channel: c,
                    value: 100.0,
                    method: Default::default(),
                },
            )
        };
        Known {
            project: "/p".into(),
            field: "f".into(),
            revision: 4,
            lines: (1..=lines as u32).map(line).collect(),
            cells: Some(612),
            fixes: 3,
            regions: 1,
            any_fixes: true,
            busy: false,
            counting: false,
        }
    }

    #[test]
    fn outlines_by_falls_back_to_found_cells_without_lines() {
        assert_eq!(by_now(&known(0), By::Both), By::Found);
        assert_eq!(by_now(&known(1), By::Second), By::Found);
        assert_eq!(by_now(&known(1), By::First), By::First);
        assert_eq!(by_now(&known(2), By::Both), By::Both);
    }

    #[test]
    fn command_z_undoes_only_when_the_button_can() {
        let mut k = known(0);
        assert!(can_undo(&k));
        k.busy = true;
        assert!(!can_undo(&k));
        k.busy = false;
        k.counting = true;
        assert!(!can_undo(&k));
        k.counting = false;
        k.any_fixes = false;
        assert!(!can_undo(&k));
    }

    #[test]
    fn the_counts_line_names_fixes_and_regions() {
        assert_eq!(
            counts_line(&known(0)),
            "612 cells found in this field · 3 fixes · 1 region excluded"
        );
    }
}
