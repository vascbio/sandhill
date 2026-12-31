//! The metro map of a run (`docs/design/metro-map-plan.md`, phase 1;
//! drawings `run`, `run-wide`, `failed`, `resumed`, `states`, `narrow` in
//! `docs/design/ui/metro-map/`): nf-core/rnaseq's map on the full
//! pipeline's run page, and a small map of Sandhill's own on the quick
//! count's (Q1096), drawn by Sandhill on nsh's canvas in its own colours
//! (Q1091), between the top line and the rows.
//!
//! - A "Map" heading folds it away; the choice is remembered.
//! - The map is as wide as the column, at most 2 points per unit of the
//!   map and 560 points tall (Juanjose, 2026-12-13, Q1311; up to 1,100
//!   points before), its names and box titles growing with it from
//!   `look::small()` to a third larger; under 640 a line says it needs a
//!   wider window, and the rows stay. The quick count's small map runs its
//!   line across the column, at most 1,100 points (Q1312).
//! - This run's line is green, faint ahead of the work and solid behind
//!   it; other routes and the stations this run's settings skip are grey.
//!   A station fills as its samples finish; a working station has a
//!   thicker green outline and, while the run works, a still green ring
//!   around it (Juanjose, 2026-12-13, Q1295: the dot that travelled into it
//!   is gone, `docs/design/static-running-mark-plan.md`), both solid
//!   (Juanjose, 2026-12-18: "地铁图里的药丸也不要用青色" and "地铁的药丸不用虚线";
//!   both were cyan, and only the round running mark is dashed); failed is
//!   red with a ring and its name in red; reused is a paler green. No cyan
//!   is left on a map.
//! - Names are placed failed first, then running, part done, done,
//!   waiting; one that would cover one already placed is left out.
//! - The legend line names the states the run has and the pipeline.
//!
//! The map's places come from the map file the daemon carries too
//! (`crates/daemon/assets/quick/metro/`, made from the pinned release's
//! own map; see its `NOTICE`); the daemon sends each station's state, and
//! the map is drawn only when the file's commit is the state's.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::{LazyLock, OnceLock};

use nsh_core::canvas::{CanvasTextAlign, CanvasTextBaseline, LineCap, LineJoin};
use nsh_core::prelude::*;
use sandhill_proto::{
    PipelineMap, PipelineStation, PipelineStationRoute as Route, PipelineStationState as State,
    PipelineStepState,
};
use serde::Deserialize;

use crate::look::{self, palette};
use crate::quick::view::small_button;
use crate::welcome::widgets::Kind;

#[path = "metro_stations.rs"]
pub(crate) mod stations;
pub(crate) use stations::{MapActs, MapUi, Where};

/// A map's places, in its own units.
#[derive(Debug, Deserialize)]
pub(crate) struct MapData {
    #[serde(default)]
    pub commit: String,
    pub sections: Vec<Section>,
    pub stations: Vec<Station>,
    pub stretches: Vec<Stretch>,
    /// Points per unit at most: 2 for the pipelines' maps (Q1311), 1 for
    /// the quick count's small map, laid out in points.
    #[serde(skip, default = "two")]
    pub max_scale: f64,
    /// Under this many points of room the page shows a line instead.
    #[serde(skip, default = "narrow")]
    pub narrow_below: f64,
    /// The drawn part, worked out once (`MapData::crop`).
    #[serde(skip)]
    pub drawn: OnceLock<(f64, f64, f64, f64)>,
    /// Spread across the room at full size rather than drawn smaller: the
    /// quick count's small map, whose line runs across the column (Q1312).
    #[serde(skip)]
    pub spread: bool,
}

fn two() -> f64 {
    2.0
}

fn narrow() -> f64 {
    640.0
}

#[derive(Debug, Deserialize)]
pub(crate) struct Section {
    pub id: String,
    pub label: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Station {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub section: String,
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub name: Option<Name>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Name {
    pub x: f64,
    pub y: f64,
    pub anchor: String,
    pub baseline: String,
    pub text: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Stretch {
    pub line: String,
    pub start: String,
    pub end: String,
    pub d: String,
}

/// nf-core/rnaseq 3.28.0's map: the file the daemon carries.
pub(crate) static RNASEQ: LazyLock<MapData> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../../../crates/daemon/assets/quick/metro/nf-core-rnaseq.json"
    ))
    .expect("the map file reads")
});

/// nf-core/atacseq 2.2.0dev's map: Sandhill's own, laid out by nf-metro, the
/// file the daemon carries (phase 3).
pub(crate) static ATACSEQ: LazyLock<MapData> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../../../crates/daemon/assets/quick/metro/nf-core-atacseq.json"
    ))
    .expect("the map file reads")
});

/// nf-core/chipseq 2.2.0dev's map: Sandhill's own, laid out by nf-metro, the
/// file the daemon carries (phase 4).
pub(crate) static CHIPSEQ: LazyLock<MapData> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../../../crates/daemon/assets/quick/metro/nf-core-chipseq.json"
    ))
    .expect("the map file reads")
});

/// nf-core/cutandrun 3.3.0dev's map: Sandhill's own, laid out by nf-metro,
/// the file the daemon carries (phase 5). nf-core runs CUT&RUN and CUT&Tag
/// alike, so it is the same map for both.
pub(crate) static CUTANDRUN: LazyLock<MapData> = LazyLock::new(|| {
    let mut map: MapData = serde_json::from_str(include_str!(
        "../../../../../crates/daemon/assets/quick/metro/nf-core-cutandrun.json"
    ))
    .expect("the map file reads");
    // Under 720 points "Correlation" and "bigWig tracks" would meet, and
    // one would be left out: the page says the map needs a wider window.
    map.narrow_below = 720.0;
    map
});

/// The quick count's small map of Sandhill's own (Q1096): the reads,
/// fastp, Salmon, tximport, MultiQC and the report, on one line, placed
/// by hand in points across 1,100 points (Q1312) and spread across a
/// narrower column at full size.
pub(crate) static QUICK: LazyLock<MapData> = LazyLock::new(|| {
    let y = 32.0;
    let (first, last) = (34.0, 1050.0);
    let xs: Vec<f64> = (0..6)
        .map(|i| first + (last - first) * f64::from(i) / 5.0)
        .collect();
    let ids = [
        "fastq_in", "fastp", "salmon", "tximport", "multiqc", "report",
    ];
    let names = ["", "fastp", "Salmon", "tximport", "MultiQC", ""];
    let stations = ids
        .iter()
        .zip(xs.iter().copied())
        .zip(names)
        .enumerate()
        .map(|(i, ((id, x), name))| Station {
            id: (*id).into(),
            x,
            y,
            w: 10.0,
            h: 22.0,
            section: "quick".into(),
            file: match i {
                0 => Some("FASTQ".into()),
                5 => Some("HTML".into()),
                _ => None,
            },
            name: (!name.is_empty()).then(|| Name {
                x,
                y: if i % 2 == 1 { y - 17.0 } else { y + 17.0 },
                anchor: "middle".into(),
                baseline: if i % 2 == 1 { "auto" } else { "hanging" }.into(),
                text: name.into(),
            }),
        })
        .collect();
    let stretches = ids
        .windows(2)
        .zip(xs.windows(2))
        .map(|(pair, at)| Stretch {
            line: "quick".into(),
            start: pair[0].into(),
            end: pair[1].into(),
            d: format!("M{:.1},{y:.1} L{:.1},{y:.1}", at[0], at[1]),
        })
        .collect();
    MapData {
        commit: String::new(),
        sections: vec![Section {
            id: "quick".into(),
            label: "Sandhill's quick count".into(),
            x: 0.0,
            y: 0.0,
            w: 1084.0,
            h: 64.0,
        }],
        stations,
        stretches,
        max_scale: 1.0,
        narrow_below: 360.0,
        drawn: OnceLock::new(),
        spread: true,
    }
});

/// CUT&RUN's and CUT&Tag's legend line: the method (nf-core runs both
/// alike, so it is all that differs), the peak finder this run stops at,
/// and what its controls are: IgG for SEACR, input DNA for MACS2.
fn cut_route(map: &PipelineMap) -> String {
    let stops = |id: &str| {
        map.stations
            .iter()
            .any(|s| s.id == id && s.route == Route::Stop)
    };
    let macs2 = stops("macs2");
    let finder = if macs2 { "MACS2" } else { "SEACR" };
    let controls = match (map.more_lines.iter().any(|l| l == "controls"), macs2) {
        (true, true) => "input DNA in blue",
        (true, false) => "IgG in blue",
        (false, _) => "no control",
    };
    let method = map
        .method
        .map(|m| format!("{} · ", m.label()))
        .unwrap_or_default();
    format!("{method}Bowtie2 and {finder} · {controls}")
}

/// What a map shows of a run: each station's state, the line it takes,
/// the words under it.
#[derive(Clone)]
pub(crate) struct MapRun {
    pub data: &'static MapData,
    /// The lines this run takes, in their own colours: the samples' first,
    /// then a Bulk ATAC-seq run's groups'.
    pub lines: Vec<String>,
    pub stations: Vec<PipelineStation>,
    /// The pipeline and its route: "nf-core/rnaseq 3.28.0 · STAR and Salmon".
    pub caption: String,
    /// Steps with no place on the map, and their state.
    pub unplaced: Vec<(String, PipelineStepState)>,
    /// The run is working now: its working stations are ringed.
    pub running: bool,
    pub test_id: &'static str,
}

/// Two runs are the same map when every part is: the map is not drawn
/// again for a state that changed nothing of it.
impl PartialEq for MapRun {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.data, other.data)
            && self.lines == other.lines
            && self.stations == other.stations
            && self.caption == other.caption
            && self.unplaced == other.unplaced
            && self.running == other.running
            && self.test_id == other.test_id
    }
}

impl MapRun {
    /// The full pipeline's map, when the daemon's stations are of the map
    /// file this app carries.
    pub(crate) fn pipeline(map: &PipelineMap, running: bool) -> Option<Self> {
        let (data, route): (&'static MapData, String) = match map.pipeline.as_str() {
            "nf-core/rnaseq" => (&RNASEQ, "STAR and Salmon".into()),
            "nf-core/atacseq" => (&ATACSEQ, "BWA and MACS3, narrow peaks".into()),
            // Sharp or wide peaks by what the antibody is against; the
            // legend names the second line, drawn for no other map.
            "nf-core/chipseq" => (&CHIPSEQ, "BWA and MACS3 · controls in blue".into()),
            "nf-core/cutandrun" => (&CUTANDRUN, cut_route(map)),
            _ => return None,
        };
        (map.commit == data.commit).then(|| MapRun {
            data,
            lines: std::iter::once(map.line.clone())
                .chain(map.more_lines.iter().cloned())
                .collect(),
            stations: map.stations.clone(),
            caption: format!("{} {} · {route}", map.pipeline, map.release),
            unplaced: map
                .unplaced
                .iter()
                .map(|u| (u.name.clone(), u.state))
                .collect(),
            running,
            test_id: "pipeline-map",
        })
    }

    pub(crate) fn look(&self, id: &str) -> Option<&PipelineStation> {
        self.stations.iter().find(|s| s.id == id)
    }

    fn route(&self, id: &str) -> Route {
        self.look(id).map_or(Route::Off, |s| s.route)
    }

    fn state(&self, id: &str) -> State {
        self.look(id).map_or(State::NotInRun, |s| s.state)
    }

    /// The stretches of `line` into `id` from the stop before it, through
    /// the stations passed between.
    pub(crate) fn stretches_on(&self, line: &str, id: &str) -> Vec<&'static Stretch> {
        let data = self.data;
        let mut out = Vec::new();
        let mut to = id.to_owned();
        for _ in 0..12 {
            let Some(s) = data
                .stretches
                .iter()
                .find(|s| s.line == line && s.end == to && self.route(&s.start) != Route::Off)
            else {
                break;
            };
            out.push(s);
            if self.route(&s.start) == Route::Stop {
                out.reverse();
                return out;
            }
            to.clone_from(&s.start);
        }
        Vec::new()
    }
}

// ---- Places -------------------------------------------------------------------

/// Margin round the map in its box, in points, at its sides and under it.
const PAD: f64 = 8.0;
/// The tallest the page draws a map, in points (Q1311).
const TALLEST: f64 = 560.0;
/// The legend line's height under the map.
pub(crate) const LEGEND_H: f32 = 27.0;

/// How much larger than `look::small()` the map's names and box titles
/// are at `s` points per unit: the same up to one point per unit, then
/// growing with the map to a third larger (16 points at Interface size 14;
/// Juanjose, 2026-12-13, Q1310, Q1311).
pub(crate) fn text_scale(s: f64) -> f64 {
    s.clamp(1.0, 4.0 / 3.0)
}

/// The room above the map's boxes for their titles, in points, at `s`.
pub(crate) fn map_top(s: f64) -> f64 {
    10.0 + f64::from(look::small()) * text_scale(s)
}

/// Every coordinate in a path of M, L and Q, in pairs.
fn path_points(d: &str) -> Vec<(f64, f64)> {
    let numbers: Vec<f64> = d
        .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == 'e'))
        .filter_map(|n| n.parse().ok())
        .collect();
    numbers
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[x, y]| (x, y))
        .collect()
}

impl MapData {
    /// The part of the map drawn, in its units: the boxes and every line,
    /// with a little room round the lines.
    pub(crate) fn crop(&self) -> (f64, f64, f64, f64) {
        *self.drawn.get_or_init(|| {
            let mut c = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
            for s in &self.sections {
                c = (
                    c.0.min(s.x),
                    c.1.min(s.y),
                    c.2.max(s.x + s.w),
                    c.3.max(s.y + s.h),
                );
            }
            for (x, y) in self.stretches.iter().flat_map(|s| path_points(&s.d)) {
                c = (
                    c.0.min(x - 2.0),
                    c.1.min(y - 2.0),
                    c.2.max(x + 2.0),
                    c.3.max(y + 2.0),
                );
            }
            c
        })
    }

    /// The page's map for `room` points across (Q1311): as wide as the
    /// room, at most `max_scale` points per unit and `TALLEST` points tall.
    /// The scale, the map's width and height.
    #[cfg(test)]
    pub(crate) fn fit(&self, room: f64) -> (f64, f64, f64) {
        let (frame, w, h) = self.page_frame(room);
        (frame.s, w, h)
    }

    /// The page's frame for `room` points across, and the map's width and
    /// height: `fit`'s scale, or for a map spread across the room (the quick
    /// count's) its own size with only its places across following the room.
    pub(crate) fn page_frame(&self, room: f64) -> (Frame, f64, f64) {
        let (u, _) = self.extent();
        let across = (room - 2.0 * PAD) / u;
        if self.spread {
            let (s, sx) = (self.max_scale, across.min(self.max_scale));
            let (_, h) = self.size_at(s);
            return (
                Frame {
                    s,
                    sx,
                    x: 0.0,
                    y: 0.0,
                },
                u * sx + 2.0 * PAD,
                h,
            );
        }
        let s = across
            .min(self.max_scale)
            .min(self.scale_for_height(TALLEST));
        let (w, h) = self.size_at(s);
        (Frame::at_scale(s), w, h)
    }

    /// The scale at which the map, its margins in, is `height` points
    /// tall (the titles' room grows with the names, so it is found by
    /// halving).
    pub(crate) fn scale_for_height(&self, height: f64) -> f64 {
        let (mut lo, mut hi) = (0.0, 64.0);
        if self.size_at(hi).1 <= height {
            return hi;
        }
        for _ in 0..60 {
            let mid = (lo + hi) / 2.0;
            if self.size_at(mid).1 <= height {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        lo
    }

    /// A place in map units, in points in `frame`.
    pub(crate) fn at(&self, frame: Frame, x: f64, y: f64) -> (f32, f32) {
        let (x0, y0, ..) = self.crop();
        (
            ((x - x0) * frame.sx + PAD + frame.x) as f32,
            ((y - y0) * frame.s + map_top(frame.s) + frame.y) as f32,
        )
    }

    /// The map unit at a point of `frame` (the inverse of `at`).
    pub(crate) fn unit_at(&self, frame: Frame, x: f64, y: f64) -> (f64, f64) {
        let (x0, y0, ..) = self.crop();
        (
            (x - frame.x - PAD) / frame.sx + x0,
            (y - frame.y - map_top(frame.s)) / frame.s + y0,
        )
    }

    /// The drawn part's size in map units.
    pub(crate) fn extent(&self) -> (f64, f64) {
        let (x0, y0, x1, y1) = self.crop();
        (x1 - x0, y1 - y0)
    }

    /// The map's size in points at `s` points per unit, its margins in.
    pub(crate) fn size_at(&self, s: f64) -> (f64, f64) {
        let (u, v) = self.extent();
        (u * s + 2.0 * PAD, v * s + map_top(s) + PAD)
    }
}

/// Where a map is drawn: points per map unit, and how far its corner is
/// moved, in points (the tab's zoom and drag; none on the page).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Frame {
    pub s: f64,
    /// Points per map unit across: `s`, but for a map spread across the
    /// room (`MapData::spread`), where only its places follow the room.
    pub sx: f64,
    pub x: f64,
    pub y: f64,
}

impl Frame {
    pub(crate) fn at_scale(s: f64) -> Self {
        Frame {
            s,
            sx: s,
            x: 0.0,
            y: 0.0,
        }
    }
}

/// The margin at a map's sides and under it, in points.
pub(crate) const MAP_PAD: f64 = PAD;

// ---- Drawing --------------------------------------------------------------------

fn now(colour: AdaptiveColor) -> Hsla {
    if nsh_core::element::dark() {
        colour.dark
    } else {
        colour.light
    }
}

/// The order names are placed in: failed first, waiting last.
fn name_rank(state: State) -> u8 {
    match state {
        State::Failed => 0,
        State::Running => 1,
        State::PartDone => 2,
        State::Done | State::Reused => 3,
        State::Waiting => 4,
        State::NotInRun => 5,
    }
}

/// The map on its canvas in `frame`; with `every_name` (the tab) the
/// stations this run doesn't take are named too, faintly.
pub(crate) fn draw(run: &MapRun, frame: Frame, every_name: bool) -> Painter {
    let p = palette();
    let data = run.data;
    let s = frame.s;
    let text = now(p.text);
    let muted = now(p.muted);
    let faint = muted.alpha(0.35);
    let hair = now(p.line);
    let ok = now(p.ok);
    let running = now(p.running);
    let err = now(p.err);
    let panel = now(p.panel);
    let green = now(look::METRO_LINE);
    // Names and titles grow with the map from one point per unit (Q1310).
    let small = look::small() * text_scale(s) as f32;
    let lw = (3.0 * s).max(1.6) as f32;
    let mut paint = Painter::new();
    // Sections: dashed where this run stops at none of its stations.
    let section_font = format!("600 {small}px -apple-system");
    paint = paint.font(&section_font);
    // The map's right edge: a title that would run past it ends there.
    let (right, _) = data.at(frame, data.crop().2, 0.0);
    for sec in &data.sections {
        let used = data
            .stations
            .iter()
            .any(|st| st.section == sec.id && run.route(&st.id) == Route::Stop);
        let (x, y) = data.at(frame, sec.x, sec.y);
        let rect = bounds(
            point(px(x), px(y)),
            size(px((sec.w * frame.sx) as f32), px((sec.h * s) as f32)),
        );
        let dash: &[Points] = if used { &[] } else { DASH };
        paint = paint
            .begin_path()
            .round_rect(rect, px(6.0))
            .fill_color(if used {
                muted.alpha(0.06)
            } else {
                panel.alpha(0.0)
            })
            .fill()
            .stroke_color(if used { hair } else { hair.alpha(0.6) })
            .line_width(look::HAIRLINE)
            .line_dash(dash)
            .stroke()
            .line_dash(&[])
            .fill_color(if used { muted } else { faint })
            .text_align(CanvasTextAlign::Left)
            .text_baseline(CanvasTextBaseline::Bottom)
            .fill_text(
                &sec.label,
                title_x(&section_font, &sec.label, x, right),
                y - 3.0,
            );
    }
    // The lines, in the map's units under one transform.
    let (ox, oy) = data.at(frame, 0.0, 0.0);
    paint = paint
        .save()
        .transform([frame.sx as f32, 0.0, 0.0, s as f32, ox, oy])
        .line_cap(LineCap::Round)
        .line_join(LineJoin::Round);
    let stops: Vec<&PipelineStation> = run
        .stations
        .iter()
        .filter(|st| st.route == Route::Stop)
        .collect();
    // Each line of the run in its own colour: the samples' green, the
    // second line (ATAC-seq's groups, ChIP-seq's controls) blue.
    let colours = [green, now(look::METRO_SECOND_LINE)];
    let mine: Vec<(&PipelineStation, Vec<&Stretch>, Hsla)> = run
        .lines
        .iter()
        .enumerate()
        .flat_map(|(i, line)| {
            let colour = colours[i.min(colours.len() - 1)];
            stops
                .iter()
                .map(move |st| (*st, run.stretches_on(line, &st.id), colour))
        })
        .collect();
    let ours = |stretch: &Stretch| {
        mine.iter()
            .any(|(_, chain, _)| chain.iter().any(|x| std::ptr::eq(*x, stretch)))
    };
    for stretch in &data.stretches {
        if !ours(stretch) {
            paint = paint
                .stroke_color(muted.alpha(0.16))
                .line_width((lw * 0.8) / s as f32)
                .stroke_svg(&stretch.d);
        }
    }
    for (st, chain, colour) in &mine {
        let solid = st.done > 0 || matches!(st.state, State::Done | State::Reused | State::Failed);
        for stretch in chain {
            paint = paint
                .stroke_color(if solid { *colour } else { colour.alpha(0.36) })
                .line_width(lw / s as f32)
                .stroke_svg(&stretch.d);
        }
    }
    paint = paint.restore();
    // Stations.
    for st in &data.stations {
        let (cx, cy) = data.at(frame, st.x, st.y);
        let state = run.state(&st.id);
        let look = run.look(&st.id);
        let w = ((st.w * s) as f32).max(6.0);
        let h = ((st.h * s) as f32).max(8.0);
        if let Some(kind) = &st.file {
            paint = file_mark(
                paint, kind, cx, cy, s as f32, state, muted, faint, panel, small,
            );
            continue;
        }
        let rect = bounds(
            point(px(cx - w / 2.0), px(cy - h / 2.0)),
            size(px(w), px(h)),
        );
        let r = px(w.min(h) / 2.0);
        let (stroke, width_) = match state {
            State::NotInRun => (faint, 1.0),
            State::Waiting => (muted, 1.25),
            State::Running => (running, 1.75),
            State::PartDone | State::Done | State::Reused => (ok, 1.25),
            State::Failed => (err, 1.25),
        };
        paint = paint
            .begin_path()
            .round_rect(rect, r)
            .fill_color(panel)
            .fill();
        let share = match (state, look) {
            (State::Done | State::Reused | State::Failed, _) => 1.0,
            (_, Some(l)) if l.total > 0 => l.done as f32 / l.total as f32,
            _ => 0.0,
        };
        if share > 0.0 {
            let fill = match state {
                State::Failed => err,
                State::Reused => ok.alpha(0.45),
                _ => ok,
            };
            let fh = h * share;
            paint = paint
                .save()
                .begin_path()
                .round_rect(rect, r)
                .clip()
                .fill_color(fill)
                .fill_rect(px(cx - w / 2.0), px(cy + h / 2.0 - fh), px(w), px(fh))
                .restore();
        }
        paint = paint
            .begin_path()
            .round_rect(rect, r)
            .stroke_color(stroke)
            .line_width(width_)
            .stroke();
        // A ring 3 points out: red around a failed station, and green around
        // one working now while the run works (Q1295; cyan until Juanjose,
        // 2026-12-18), the still sign of work where a dot travelled in.
        // Solid: a station has no dashes (his "地铁的药丸不用虚线").
        let ring = match state {
            State::Failed => Some(err),
            State::Running if run.running => Some(running),
            _ => None,
        };
        if let Some(colour) = ring {
            let ring = bounds(
                point(px(cx - w / 2.0 - 3.0), px(cy - h / 2.0 - 3.0)),
                size(px(w + 6.0), px(h + 6.0)),
            );
            paint = paint
                .begin_path()
                .round_rect(ring, px(w.min(h) / 2.0 + 3.0))
                .stroke_color(colour.alpha(0.4))
                .line_width(2.0)
                .stroke();
        }
    }
    // Names: failed, running, part done, done, waiting; one that would
    // cover one already placed is left out (the rows still say it).
    let font = format!("500 {small}px -apple-system");
    let mut named: Vec<(&Station, State)> = data
        .stations
        .iter()
        .filter(|st| st.name.is_some())
        .map(|st| (st, run.state(&st.id)))
        .filter(|(_, state)| every_name || *state != State::NotInRun)
        .collect();
    named.sort_by_key(|(_, state)| name_rank(*state));
    let mut placed: Vec<(f32, f32, f32, f32)> = Vec::new();
    for (st, state) in named {
        let Some(name) = &st.name else { continue };
        let count = run
            .look(&st.id)
            .filter(|l| matches!(state, State::Running | State::PartDone) && l.total > 1)
            .map(|l| format!(" {}/{}", l.done, l.total))
            .unwrap_or_default();
        let name_w = nsh_core::element::measure_text(&font, &name.text).0;
        let count_w = if count.is_empty() {
            0.0
        } else {
            nsh_core::element::measure_text(&font, &count).0
        };
        let tw = name_w + count_w;
        let (x, y) = data.at(frame, name.x, name.y);
        let x0 = match name.anchor.as_str() {
            "middle" => x - tw / 2.0,
            "end" => x - tw,
            _ => x,
        };
        let (y0, base) = match name.baseline.as_str() {
            "hanging" => (y, CanvasTextBaseline::Top),
            "central" => (y - small / 2.0, CanvasTextBaseline::Middle),
            _ => (y - small, CanvasTextBaseline::Alphabetic),
        };
        let bx = (x0 - 1.0, y0 - 1.0, x0 + tw + 1.0, y0 + small + 1.0);
        if placed
            .iter()
            .any(|b| bx.0 < b.2 && b.0 < bx.2 && bx.1 < b.3 && b.1 < bx.3)
        {
            continue;
        }
        placed.push(bx);
        let colour = match state {
            State::Failed => err,
            State::Waiting => muted,
            State::NotInRun => faint,
            _ => text,
        };
        paint = paint
            .font(&font)
            .text_align(CanvasTextAlign::Left)
            .text_baseline(base)
            .fill_color(colour)
            .fill_text(&name.text, x0, y);
        if !count.is_empty() {
            paint = paint.fill_color(muted).fill_text(&count, x0 + name_w, y);
        }
    }
    paint
}

/// Where a section's title starts: at its box, or further left so that it
/// ends at the map's right edge (`right`), as "Post-processing" would run
/// past it at the page's widths.
pub(crate) fn title_x(font: &str, label: &str, x: f32, right: f32) -> f32 {
    let width = nsh_core::element::measure_text(font, label).0;
    (x + 2.0).min(right - width - 2.0)
}

/// A section not on this run's route: dashed.
const DASH: &[Points] = &[px(3.0), px(3.0)];

/// The file marks at a line's ends: a small page with FASTQ or HTML.
#[allow(clippy::too_many_arguments)]
fn file_mark(
    paint: Painter,
    kind: &str,
    cx: f32,
    cy: f32,
    s: f32,
    state: State,
    muted: Hsla,
    faint: Hsla,
    panel: Hsla,
    small: f32,
) -> Painter {
    let (w, h) = ((22.0 * s).max(11.0), (28.0 * s).max(14.0));
    let fold = w * 0.3;
    let (x, y) = (cx - w / 2.0, cy - h / 2.0);
    let edge = if state == State::NotInRun {
        faint
    } else {
        muted
    };
    // The label fits the page's width, or is left out when too small to read.
    let label_size = ((w - 4.0) / (kind.len() as f32 * 0.62)).min(small * 0.7);
    let page = paint
        .begin_path()
        .move_to(x, y)
        .line_to(x + w - fold, y)
        .line_to(x + w, y + fold)
        .line_to(x + w, y + h)
        .line_to(x, y + h)
        .close_path()
        .fill_color(panel)
        .fill()
        .stroke_color(edge)
        .line_width(1.0)
        .stroke();
    if label_size < 5.0 {
        return page;
    }
    page.font(&format!("600 {label_size}px -apple-system"))
        .text_align(CanvasTextAlign::Center)
        .text_baseline(CanvasTextBaseline::Middle)
        .fill_color(edge)
        .fill_text(kind, cx, cy + h * 0.1)
}

// ---- The view -------------------------------------------------------------------

thread_local! {
    /// The column's width the last time it was measured, so a page drawn
    /// again for a new state starts at it.
    static ROOM: Cell<f64> = const { Cell::new(0.0) };
}

/// Whether the map is folded away (remembered).
fn folded_saved() -> bool {
    crate::settings::side_preference(FOLD_KEY)
        .as_bool()
        .unwrap_or(false)
}

const FOLD_KEY: &str = "runMapFolded";

/// The legend line's states: the ones the run has, in order.
fn legend(run: &MapRun) -> Vec<(State, &'static str)> {
    let has = |state: State| run.stations.iter().any(|s| s.state == state);
    let mut out = vec![
        (State::Done, "Done"),
        (State::Running, "Running"),
        (State::Waiting, "Waiting"),
    ];
    if has(State::Reused) {
        out.push((State::Reused, "Reused"));
    }
    if has(State::Failed) {
        out.push((State::Failed, "Failed"));
    }
    if run
        .stations
        .iter()
        .any(|s| s.route != Route::Stop || s.state == State::NotInRun)
        || run.data.stations.len() > run.stations.len()
    {
        out.push((State::NotInRun, "Not in this run"));
    }
    out
}

/// A small station in the legend.
pub(crate) fn legend_mark(state: State) -> View {
    let p = palette();
    let base = view()
        .w(px(6.0))
        .h(px(11.0))
        .rounded_full()
        .flex_none()
        .border_1()
        .bg(look::liquid::washed(p.panel));
    match state {
        State::Done => base.bg(p.ok).border_color(p.ok),
        State::Reused => base.bg(p.ok).opacity(0.5).border_color(p.ok),
        // Green and solid, as on the map (Juanjose, 2026-12-18).
        State::Running => base
            .border_color(p.running)
            .child(
                view()
                    .absolute()
                    .bottom(px(0.0))
                    .left(px(0.0))
                    .w_full()
                    .h(px(5.0))
                    .bg(p.ok),
            )
            // The still ring around a working station (Q1295), 3 points out.
            .child(
                view()
                    .absolute()
                    .top(px(-4.0))
                    .left(px(-4.0))
                    .right(px(-4.0))
                    .bottom(px(-4.0))
                    .rounded_full()
                    .border_2()
                    .border_color(p.running)
                    .opacity(0.4)
                    .test_id("metro-legend-ring"),
            ),
        State::Failed => base.bg(p.err).border_color(p.err),
        State::Waiting | State::PartDone => base.border_color(p.muted),
        State::NotInRun => base.border_color(p.muted).opacity(0.4),
    }
}

/// Open the Map: the map's own tab.
fn open_button(open: &Rc<dyn Fn()>) -> View {
    let open = open.clone();
    small_button("Open the Map", Kind::Plain, true, move || open()).test_id("open-the-map")
}

/// What a state means on the map: the tab's legend says it on hover.
pub(crate) fn means(state: State) -> &'static str {
    match state {
        State::Done => "every sample has finished this step",
        State::Running | State::PartDone => {
            "the fill is the share of samples done; a ring around it"
        }
        State::Reused => "kept from the run before; not run again",
        State::Waiting => "not started yet",
        State::Failed => "a sample's step failed here",
        State::NotInRun => "other routes and steps these settings skip",
    }
}

/// The line under the map: the states, the pipeline and its route, and
/// Open the Map. In the tab (`explained`) each state says what it means on
/// hover (Q1310: the line under the map took the corner list's place).
pub(crate) fn legend_line(run: &MapRun, open: Option<&Rc<dyn Fn()>>, explained: bool) -> View {
    let p = palette();
    let mut row = view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_12))
        .h(px(LEGEND_H))
        .px(px(look::GAP_8))
        .text_color(p.muted)
        .test_id("metro-legend");
    if !explained {
        row = row.border_t_1().border_color(p.line);
    }
    for (state, said) in legend(run) {
        // The running mark's ring reaches 3 points out: room for it.
        let mark = if state == State::Running {
            view().px(px(3.0)).child(legend_mark(state))
        } else {
            legend_mark(state)
        };
        let mut item = view()
            .flex_row()
            .items_center()
            .flex_none()
            .gap(px(look::GAP_4))
            .test_id(&format!("metro-legend-{said}"))
            .child(mark)
            .child(
                text(said)
                    .text_size(move || px(look::small()))
                    .number_of_lines(1),
            );
        if explained {
            item = item.tooltip(look::tip(means(state)));
        }
        row = row.child(item);
    }
    row.child(view().flex_1())
        .child(
            text(run.caption.clone())
                .text_size(move || px(look::small()))
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .flex_shrink(1.0)
                .min_w(px(0.0)),
        )
        .children(open.map(open_button))
}

/// What VoiceOver reads for the map: its working and failed stations.
fn spoken(run: &MapRun) -> String {
    let names = |state: State| -> Vec<String> {
        run.data
            .stations
            .iter()
            .filter(|st| run.state(&st.id) == state)
            .filter_map(|st| st.name.as_ref().map(|n| n.text.clone()))
            .collect()
    };
    let mut said = format!("Map of the run, {}", run.caption);
    for (state, word) in [(State::Failed, "failed"), (State::Running, "working")] {
        let list = names(state);
        if !list.is_empty() {
            said.push_str(&format!("; {word}: {}", list.join(", ")));
        }
    }
    said
}

/// The map's part of a run page: its heading and fold, the map in its box
/// with the legend line, or the narrow window's line; and the steps with
/// no place, if any. With `acts` (the full pipeline's map) a station
/// pressed opens its popup, and Open the Map opens the map's tab.
pub(crate) fn section(run: MapRun, acts: Option<MapActs>) -> View {
    let p = palette();
    let folded = signal(folded_saved());
    let fold_ui = acts.as_ref().map(|a| a.ui);
    let heading = view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_2))
        .test_id(&format!("{}-fold", run.test_id))
        .on_press(move || {
            let now = !folded.get_untracked();
            folded.set(now);
            crate::settings::save_side_preference(FOLD_KEY, now.into());
            if let Some(ui) = fold_ui {
                ui.close();
            }
        })
        .child(look::chevron_button(move || !folded.get()))
        .child(
            text("Map")
                .font_weight(FontWeight::SEMIBOLD)
                .number_of_lines(1),
        );
    let room = signal(ROOM.with(Cell::get));
    let shown = run.clone();
    let body = dynamic(move || {
        if folded.get() {
            return None;
        }
        let width = room.get();
        let run = shown.clone();
        if width <= 0.0 {
            return Some(view());
        }
        let open = acts.as_ref().and_then(|a| a.open.clone());
        if width < run.data.narrow_below {
            return Some(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_8))
                    .test_id(&format!("{}-narrow", run.test_id))
                    .child(
                        text("The map needs a wider window to be read here.").text_color(p.muted),
                    )
                    .children(open.as_ref().map(open_button)),
            );
        }
        let (frame, w, h) = run.data.page_frame(width);
        let drawn = run.clone();
        let label = spoken(&run);
        let map_box = view()
            .relative()
            .flex_none()
            .w(px(w as f32))
            .rounded(px(look::CONTROL_RADIUS))
            .border_1()
            .border_color(p.line)
            .bg(look::liquid::washed(p.panel))
            .overflow_hidden()
            .test_id(run.test_id)
            .child(
                view()
                    .relative()
                    .w_full()
                    .h(px(h as f32))
                    .child(
                        canvas(move || draw(&drawn, frame, false))
                            .absolute()
                            .top(px(0.0))
                            .left(px(0.0))
                            .size_full()
                            .accessible(true)
                            .label(label),
                    )
                    .child(stations::hit_layer(
                        &run,
                        frame,
                        acts.as_ref(),
                        // The quick count's small map has its own place.
                        if std::ptr::eq(run.data, &*QUICK) {
                            Where::Quick
                        } else {
                            Where::Page
                        },
                    )),
            )
            .child(legend_line(&run, open.as_ref(), false));
        let unplaced = (!run.unplaced.is_empty()).then(|| {
            let (n, list) = (
                run.unplaced.len(),
                run.unplaced
                    .iter()
                    .map(|(name, state)| format!("{name} · {}", step_said(*state)))
                    .collect::<Vec<_>>()
                    .join(", "),
            );
            text(if n == 1 {
                format!("1 step isn't on the map: {list}")
            } else {
                format!("{n} steps aren't on the map: {list}")
            })
            .text_size(move || px(look::small()))
            .text_color(p.muted)
        });
        Some(
            view()
                .gap(px(look::GAP_4))
                .child(map_box)
                .children(unplaced),
        )
    });
    view()
        .w_full()
        .gap(px(look::GAP_4))
        .test_id(&format!("{}-section", run.test_id))
        .child(heading)
        .child(
            view()
                .w_full()
                .on_layout(move |b: &Bounds<Points>| {
                    let width = f64::from(b.size.width.0);
                    ROOM.with(|r| r.set(width));
                    if (room.get_untracked() - width).abs() > 0.5 {
                        room.set(width);
                    }
                })
                .child(body),
        )
}

fn step_said(state: PipelineStepState) -> &'static str {
    match state {
        PipelineStepState::Waiting => "waiting",
        PipelineStepState::Running => "running",
        PipelineStepState::Done => "done",
        PipelineStepState::Failed => "failed",
    }
}

// ---- The quick count's map --------------------------------------------------------

/// The quick count's stations from its state (Q1096): fastp trims, Salmon
/// counts each sample; tximport adds the counts up, MultiQC makes the
/// report.
pub(crate) fn quick(state: &sandhill_proto::ReadsRunState) -> MapRun {
    use sandhill_proto::{ReadsFailureKind as Kind, ReadsSampleStage as Stage, ReadsStage};
    let samples = state.samples.len() as u32;
    let working = matches!(
        state.stage,
        ReadsStage::CountingSamples | ReadsStage::AddingUpCounts | ReadsStage::MakingReport
    );
    // Where a sample's failure stopped it, by its kind.
    let failed_at = |name: &str| -> Option<&'static str> {
        let f = state
            .failures
            .iter()
            .find(|f| f.sample.as_deref() == Some(name))?;
        Some(match f.kind {
            Kind::DamagedFastq
            | Kind::PairMismatch
            | Kind::NotFastq
            | Kind::MissingFastq
            | Kind::ShortRead
            | Kind::SwappedReads => "fastp",
            Kind::Multiqc => "multiqc",
            _ => "salmon",
        })
    };
    let per_sample = |id: &str, done_when: &[Stage], running_when: &[Stage]| {
        let mut st = station(id, samples);
        for s in &state.samples {
            if s.stage == Stage::Failed && failed_at(&s.name) == Some(id) {
                st.failed.push(s.name.clone());
            } else if done_when.contains(&s.stage) {
                st.done += 1;
            } else if running_when.contains(&s.stage) && working {
                st.running += 1;
            }
        }
        finish(st)
    };
    let fastq = per_sample(
        "fastq_in",
        &[Stage::Trimming, Stage::Counting, Stage::Done],
        &[],
    );
    let fastp = per_sample("fastp", &[Stage::Counting, Stage::Done], &[Stage::Trimming]);
    let salmon = per_sample("salmon", &[Stage::Done], &[Stage::Counting]);
    let study = |id: &str, running_at: ReadsStage, done_after: &[ReadsStage]| {
        let mut st = station(id, 1);
        if done_after.contains(&state.stage) {
            st.done = 1;
        } else if state.stage == running_at {
            st.running = 1;
        }
        if id == "multiqc" && state.failures.iter().any(|f| f.kind == Kind::Multiqc) {
            st.failed.push("the study".into());
        }
        finish(st)
    };
    let tximport = study(
        "tximport",
        ReadsStage::AddingUpCounts,
        &[ReadsStage::MakingReport, ReadsStage::Done],
    );
    let multiqc = study("multiqc", ReadsStage::MakingReport, &[ReadsStage::Done]);
    let mut report = station("report", 1);
    if multiqc.state == State::Done {
        report.done = 1;
    }
    let report = finish(report);
    MapRun {
        data: &QUICK,
        lines: vec!["quick".into()],
        stations: vec![fastq, fastp, salmon, tximport, multiqc, report],
        caption: "Sandhill's quick count · fastp and Salmon".into(),
        unplaced: Vec::new(),
        running: working,
        test_id: "quick-map",
    }
}

fn station(id: &str, total: u32) -> PipelineStation {
    PipelineStation {
        id: id.into(),
        route: Route::Stop,
        state: State::Waiting,
        done: 0,
        total,
        running: 0,
        reused: 0,
        failed: Vec::new(),
        retrying: false,
    }
}

/// A station's state from its counts, in the order that wins.
fn finish(mut st: PipelineStation) -> PipelineStation {
    st.state = if !st.failed.is_empty() {
        State::Failed
    } else if st.running > 0 {
        State::Running
    } else if st.total > 0 && st.done >= st.total {
        State::Done
    } else if st.done > 0 {
        State::PartDone
    } else {
        State::Waiting
    };
    st
}

#[cfg(test)]
#[path = "metro_tests.rs"]
pub(crate) mod tests;
