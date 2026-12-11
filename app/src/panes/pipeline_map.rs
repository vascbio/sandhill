//! The pipeline's map in its own tab (`docs/design/metro-map-plan.md`,
//! section 3, phase 2; drawing `tab`): a "Pipeline map" tab beside the
//! Guide, as the Signal tab is, opened by Open the Map on the run page's
//! legend line or the narrow window's line, and by Show the Map on a
//! finished run.
//!
//! - Every station named; Sandhill's legend in the bottom-left corner
//!   where nf-core's own sits.
//! - − + and Fit in the bar; a drag moves the map, a trackpad's two
//!   fingers too; a pinch, ⌘-scroll or a mouse wheel zooms about the
//!   pointer.
//! - The run's top line stands in the bar; the page's rows are under the
//!   map.
//! - A station pressed opens its popup, as on the page.
//!
//! The run's state is the page's (`wb.guide.reads`), which the page keeps
//! following while the run works. The tab belongs to its project: another
//! project closes it.

use std::cell::RefCell;
use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{PipelineRunState, PipelineStage};

use crate::icons::icon;
use crate::layout::Panel;
use crate::look::{self, palette};
use crate::quick::guided::reads::metro::{
    self, Frame, MAP_PAD, MapActs, MapRun, MapUi, Where, stations,
};
use crate::workbench::Workbench;

/// The tab's zoom bounds, times the fitted scale.
const LEAST: f64 = 0.5;
const MOST: f64 = 8.0;
/// What − and + zoom by.
const STEP: f64 = 1.25;

/// The tab's state, on the workbench.
#[derive(Clone, Copy)]
pub struct MapTab {
    /// The tab is in the title bar.
    pub open: Signal<bool>,
    /// It is in front, in the editor's place.
    pub shown: Signal<bool>,
    /// Times the fitted scale (1 is Fit).
    pub zoom: Signal<f64>,
    /// How far the map is moved from the middle, in points.
    pub pan: Signal<(f64, f64)>,
    /// The map's area: its width and height.
    area: Signal<(f64, f64)>,
    /// The legend's width and height, in the area's bottom-left corner.
    legend: Signal<(f64, f64)>,
    /// The project it belongs to.
    project: Signal<Option<String>>,
    /// What the page's and the tab's maps have open.
    pub(crate) ui: MapUi,
}

impl Default for MapTab {
    fn default() -> Self {
        Self::new()
    }
}

impl MapTab {
    pub fn new() -> Self {
        MapTab {
            open: signal(false),
            shown: signal(false),
            zoom: signal(1.0),
            pan: signal((0.0, 0.0)),
            area: signal((0.0, 0.0)),
            legend: signal((0.0, 0.0)),
            project: signal(None),
            ui: MapUi::new(),
        }
    }

    /// The map's frame in the tab's area at its zoom and place (tracked).
    fn frame(&self, run: &MapRun) -> Option<Frame> {
        let (w, h) = self.area.get();
        frame_in(
            run,
            (w, h),
            self.zoom.get(),
            self.pan.get(),
            self.legend.get(),
        )
    }

    /// Zooms by `by` about `at` (a point of the area), keeping the map's
    /// place under it.
    fn zoom_about(&self, run: &MapRun, by: f64, at: (f64, f64)) {
        let (area, zoom, pan, legend) = (
            self.area.get_untracked(),
            self.zoom.get_untracked(),
            self.pan.get_untracked(),
            self.legend.get_untracked(),
        );
        let next = (zoom * by).clamp(LEAST, MOST);
        if (next - zoom).abs() < 1e-9 {
            return;
        }
        let (Some(was), Some(fit)) = (
            frame_in(run, area, zoom, pan, legend),
            frame_in(run, area, next, (0.0, 0.0), legend),
        ) else {
            return;
        };
        let k = fit.s / was.s;
        // The map's corner, now and after, so `at` keeps its place.
        let corner = |at: f64, c: f64| at - (at - c) * k;
        let x = corner(at.0, was.x + MAP_PAD) - MAP_PAD;
        let y = corner(at.1, was.y + MAP_PAD) - MAP_PAD;
        batch(|| {
            self.zoom.set(next);
            self.pan.set((x - fit.x, y - fit.y));
        });
    }

    fn fit(&self) {
        batch(|| {
            self.zoom.set(1.0);
            self.pan.set((0.0, 0.0));
        });
    }
}

/// The map's frame in an area of `(w, h)` points at `zoom` times its fitted
/// scale, moved by `pan` from the middle; lifted, as far as the room above
/// allows, when a section box would run under the `legend` (its width and
/// height) in the area's bottom-left corner. A wide, short map (CUT&RUN's)
/// left its Report box under the legend at 1,512 points with the files
/// shown (phase 5).
pub(crate) fn frame_in(
    run: &MapRun,
    (w, h): (f64, f64),
    zoom: f64,
    pan: (f64, f64),
    (legend_w, legend_h): (f64, f64),
) -> Option<Frame> {
    if w <= 2.0 * MAP_PAD || h <= 2.0 * MAP_PAD {
        return None;
    }
    let data = run.data;
    let (u, v) = data.extent();
    let fit = ((w - 2.0 * MAP_PAD) / u).min((h - 2.0 * MAP_PAD) / v);
    let s = fit * zoom;
    let mut frame = Frame {
        s,
        x: (w - u * s) / 2.0 - MAP_PAD,
        y: (h - v * s) / 2.0 - MAP_PAD,
    };
    if legend_h > 0.0 {
        let inset = f64::from(look::GAP_12);
        // The legend's top, with a little room above it.
        let top = h - inset - legend_h - f64::from(look::GAP_8);
        let lowest = data
            .sections
            .iter()
            .filter(|sec| f64::from(data.at(frame, sec.x, sec.y).0) < inset + legend_w)
            .map(|sec| f64::from(data.at(frame, sec.x, sec.y + sec.h).1))
            .fold(f64::MIN, f64::max);
        if lowest > top {
            frame.y = (frame.y - (lowest - top)).max(-MAP_PAD).min(frame.y);
        }
    }
    frame.x += pan.0;
    frame.y += pan.1;
    Some(frame)
}

/// The run works now: its dots travel and its bar turns.
fn working(state: &PipelineRunState) -> bool {
    matches!(
        state.stage,
        PipelineStage::Running | PipelineStage::HandingOver
    )
}

/// A run's map, when this app can draw it.
pub(crate) fn run_of(state: &PipelineRunState) -> Option<MapRun> {
    MapRun::pipeline(state.map.as_ref()?, working(state))
}

/// The run's state as the tab reads it (tracked).
pub(crate) type StateOf = Rc<dyn Fn() -> Option<PipelineRunState>>;

impl Workbench {
    /// The full pipeline's map of this project's run, when this app can
    /// draw it (tracked).
    pub(crate) fn pipeline_map_run(&self) -> Option<MapRun> {
        self.guide
            .reads
            .with(|r| r.pipeline.state.as_ref().and_then(run_of))
    }

    /// What a map's stations do: open their popup and ask for their
    /// samples, open a step's log; with `open`, Open the Map.
    pub(crate) fn map_acts(&self, open: bool) -> MapActs {
        let (ask, log, show) = (self.clone(), self.clone(), self.clone());
        MapActs {
            ui: self.pipeline_map.ui,
            open: open.then(|| Rc::new(move || show.show_pipeline_map()) as Rc<dyn Fn()>),
            ask: Rc::new(move |id| ask.pipeline_station(id, true)),
            log: Rc::new(move |path| log.pipeline_step_log(path)),
        }
    }

    /// The quick count's small map's stations: their popups, from the quick
    /// count's own call (Q1181); no tab.
    pub(crate) fn quick_map_acts(&self) -> MapActs {
        let (ask, log) = (self.clone(), self.clone());
        MapActs {
            ui: self.pipeline_map.ui,
            open: None,
            ask: Rc::new(move |id| ask.reads_station(id, true)),
            log: Rc::new(move |path| log.pipeline_step_log(path)),
        }
    }

    /// Open the Map: the tab in front, in the editor's place.
    pub fn show_pipeline_map(&self) {
        let Some(project) = self.project_path() else {
            return;
        };
        let tab = self.pipeline_map;
        let l = self.layout;
        if tab.project.get_untracked().as_deref() != Some(project.as_str()) {
            tab.fit();
        }
        tab.ui.close();
        batch(|| {
            l.show_middle.set(true);
            l.reveal(Panel::Editor);
            self.guide.selected.set(false);
            self.git.diff_shown.set(false);
            self.signal.inner().shown.set(false);
            self.side.data.document();
            tab.project.set(Some(project));
            tab.open.set(true);
            tab.shown.set(true);
        });
    }

    /// The tab's ×, and Close Tab while it is in front.
    pub fn close_pipeline_map(&self) {
        let tab = self.pipeline_map;
        tab.ui.close();
        batch(|| {
            tab.shown.set(false);
            tab.open.set(false);
        });
    }

    /// Wires the tab to the window, once: another body coming up in the
    /// editor puts it behind; another project closes it; a popup closes
    /// when the map it is on goes out of sight.
    pub fn watch_pipeline_map(&self) {
        let tab = self.pipeline_map;
        let bodies_wb = self.clone();
        let bodies = computed(move || {
            let wb = &bodies_wb;
            (
                wb.open_file.get(),
                wb.git.diff_shown.get(),
                wb.guide.selected.get(),
                wb.history.file.with(Option::is_some),
                wb.side.data.shown(),
                wb.signal.inner().shown.get(),
            )
        });
        let before = Rc::new(RefCell::new(bodies.get_untracked()));
        effect(move || {
            let now = bodies.get();
            let was = before.replace(now.clone());
            let came = (now.0.is_some() && now.0 != was.0)
                || (now.1 && !was.1)
                || (now.2 && !was.2)
                || (now.3 && !was.3)
                || (now.4 && !was.4)
                || (now.5 && !was.5);
            if came {
                untracked(|| {
                    tab.ui.close();
                    tab.shown.set(false);
                });
            }
        });
        let project_wb = self.clone();
        effect(move || {
            let project = project_wb
                .project
                .with(|p| p.as_ref().map(|p| p.path.clone()));
            untracked(|| {
                if tab.open.get_untracked() && tab.project.get_untracked() != project {
                    tab.ui.close();
                    batch(|| {
                        tab.shown.set(false);
                        tab.open.set(false);
                        tab.project.set(None);
                    });
                }
            });
        });
        // The tab in front or behind: the other map's popup closes.
        effect(move || {
            let shown = tab.shown.get();
            untracked(|| {
                if let Some((place, _)) = tab.ui.popup.get_untracked()
                    && (place == Where::Tab) != shown
                {
                    tab.ui.close();
                }
            });
        });
    }
}

/// The tab in the title bar, beside the Guide's (`window::document_tabs`).
pub fn tab(wb: &Workbench, picked: bool) -> AnyElement {
    let wb = wb.clone();
    dynamic(move || {
        let t = wb.pipeline_map;
        if !t.open.get() {
            return None;
        }
        let p = palette();
        let on = t.shown.get();
        let lead = icon(
            "pipeline.map",
            look::icon,
            if on { p.text } else { p.muted },
        )
        .into_element();
        let (show, close) = (wb.clone(), wb.clone());
        let tab = if picked {
            look::tab_with_icon("Pipeline map", on, Some(lead))
                .h(move || px(look::title_tab_h()))
                .pr(px(3.0))
                .child(
                    view()
                        .size(px(16.0))
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
                        .focus_visible(|s| look::focus_ring(s).rounded_full())
                        .test_id("pipeline-map-close")
                        .tooltip(look::tip("Close the Pipeline map"))
                        .on_press(move || close.close_pipeline_map())
                        .child(icon("close", look::icon_small, p.muted)),
                )
        } else {
            view().flex_row().items_center().px(px(5.0)).child(lead)
        };
        Some(
            view()
                .flex_row()
                .items_center()
                .child((!picked).then(look::capsule_divider))
                .child(
                    tab.test_id("pipeline-map-tab")
                        .tooltip(look::tip("Pipeline map"))
                        .on_press(move || show.show_pipeline_map()),
                ),
        )
    })
    .into_element()
}

/// The tab's body in the editor's place, while it is in front.
pub fn view_in_editor(wb: &Workbench) -> View {
    let shown = wb.pipeline_map.shown;
    let l = wb.layout;
    let wb = wb.clone();
    look::pane()
        .flex_1()
        .min_h(move || px(look::strip()))
        .test_id("pipeline-map-view")
        .style_when(
            move || !shown.get() || !l.visible(Panel::Editor),
            |s| s.hidden(),
        )
        .child(dynamic(move || {
            shown.get().then(|| {
                let state_wb = wb.clone();
                let state: StateOf =
                    Rc::new(move || state_wb.guide.reads.with(|r| r.pipeline.state.clone()));
                tab_body(wb.pipeline_map, state, wb.map_acts(false))
            })
        }))
}

/// The popups of the page's map, the tab's and the quick count's small
/// map, drawn where they last (`window::middle_column`).
pub fn popups(wb: &Workbench) -> View {
    let run_wb = wb.clone();
    let run_of: Rc<dyn Fn() -> Option<MapRun>> = Rc::new(move || run_wb.pipeline_map_run());
    let quick_wb = wb.clone();
    let quick_of: Rc<dyn Fn() -> Option<MapRun>> = Rc::new(move || {
        quick_wb.guide.reads.with(|r| {
            r.state
                .as_ref()
                .map(crate::quick::guided::reads::metro::quick)
        })
    });
    view()
        .absolute()
        .child(stations::popup(
            run_of.clone(),
            wb.map_acts(false),
            Where::Page,
        ))
        .child(stations::popup(run_of, wb.map_acts(false), Where::Tab))
        .child(stations::popup(quick_of, wb.quick_map_acts(), Where::Quick))
}

/// The bar, the map, the rows: the run's `state` as it is now, `acts` for
/// its stations.
pub(crate) fn tab_body(tab: MapTab, state: StateOf, acts: MapActs) -> View {
    let p = palette();
    let (bar_state, rows_state, map_state) = (state.clone(), state.clone(), state);
    let bar = dynamic(move || {
        let now = bar_state();
        let run = now.as_ref().and_then(run_of);
        let top = now
            .as_ref()
            .map(crate::quick::guided::reads::pipeline::view::map_top_line);
        let running = now.as_ref().is_some_and(working);
        let zoom_run = run.clone();
        let (minus_run, plus_run) = (zoom_run.clone(), zoom_run.clone());
        let centre = move || {
            let (w, h) = tab.area.get_untracked();
            (w / 2.0, h / 2.0)
        };
        let (pipeline, route) = run.as_ref().map_or_else(
            || ("nf-core/rnaseq".to_owned(), String::new()),
            |r| {
                let mut parts = r.caption.splitn(2, " · ");
                (
                    parts.next().unwrap_or_default().to_owned(),
                    parts.next().unwrap_or_default().to_owned(),
                )
            },
        );
        Some(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .h(move || px(look::strip()))
                .flex_none()
                .px(px(look::PANE_PAD_X))
                .border_b(px(look::HAIRLINE))
                .border_b_color(p.line)
                .test_id("pipeline-map-bar")
                .child(
                    text(pipeline)
                        .font_weight(FontWeight::SEMIBOLD)
                        .number_of_lines(1)
                        .flex_none(),
                )
                .child(
                    text(if route.is_empty() {
                        String::new()
                    } else {
                        format!("{route} · nf-core's default settings")
                    })
                    .text_color(p.muted)
                    .number_of_lines(1)
                    .text_overflow(nsh_core::EllipsizeMode::Tail)
                    .min_w(px(0.0)),
                )
                .child(view().flex_1())
                .children(running.then(|| look::motion::spinner(look::icon_small)))
                .children(top.map(|t| {
                    text(t)
                        .number_of_lines(1)
                        .text_overflow(nsh_core::EllipsizeMode::Tail)
                        .min_w(px(0.0))
                        .test_id("pipeline-map-top-line")
                }))
                .child(
                    crate::window::button("−", false)
                        .test_id("pipeline-map-zoom-out")
                        .tooltip(look::tip("Zoom Out"))
                        .on_press(move || {
                            if let Some(run) = &minus_run {
                                tab.zoom_about(run, 1.0 / STEP, centre());
                            }
                        }),
                )
                .child(
                    crate::window::button("+", false)
                        .test_id("pipeline-map-zoom-in")
                        .tooltip(look::tip("Zoom In"))
                        .on_press(move || {
                            if let Some(run) = &plus_run {
                                tab.zoom_about(run, STEP, centre());
                            }
                        }),
                )
                .child(
                    crate::window::button("Fit", false)
                        .test_id("pipeline-map-fit")
                        .tooltip(look::tip("Fit the whole map"))
                        .on_press(move || tab.fit()),
                ),
        )
    });
    let rows = dynamic(move || {
        let state = rows_state()?;
        let stopped = matches!(state.stage, PipelineStage::Stopped | PipelineStage::Failed);
        Some(
            scroll()
                .w_full()
                .flex_none()
                .max_h(relative(0.42))
                .border_t(px(look::HAIRLINE))
                .border_t_color(p.line)
                .child(view().px(px(look::PANE_PAD_X)).py(px(look::GAP_8)).child(
                    crate::quick::guided::reads::pipeline::view::rows(
                        &state,
                        stopped,
                        state.atac.is_some(),
                    ),
                )),
        )
    });
    let run_state = map_state.clone();
    let run: Rc<dyn Fn() -> Option<MapRun>> =
        Rc::new(move || run_state().as_ref().and_then(run_of));
    view()
        .flex_1()
        .min_h(px(0.0))
        .test_id("pipeline-map-body")
        .child(bar)
        .child(map_area(tab, run, acts))
        .child(rows)
}

/// The map in its area: drawn in the tab's frame, the dots and stations
/// over it, the legend in its corner; a drag moves it, a pinch or
/// ⌘-scroll zooms.
fn map_area(tab: MapTab, run_of: Rc<dyn Fn() -> Option<MapRun>>, acts: MapActs) -> View {
    let p = palette();
    let window = nsh_core::element::desktop::current_window();
    let run = computed(move || run_of());
    let start = Rc::new(std::cell::Cell::new(None::<(f64, f64)>));
    let (grant, drag) = (start.clone(), start);
    view()
        .relative()
        .flex_1()
        .min_h(px(240.0))
        .w_full()
        .overflow_hidden()
        .bg(p.panel)
        .test_id("pipeline-map-area")
        .on_layout(move |b: &Bounds<Points>| {
            let now = (f64::from(b.size.width.0), f64::from(b.size.height.0));
            let was = tab.area.get_untracked();
            if (now.0 - was.0).abs() > 0.5 || (now.1 - was.1).abs() > 0.5 {
                tab.area.set(now);
            }
        })
        // A trackpad's two fingers move the map, as Apple's Maps does; a
        // mouse wheel and ⌘-scroll zoom about the pointer.
        .on_wheel(move |e: &WheelEvent| {
            let Some(run) = run.get_untracked() else {
                return;
            };
            let at = (f64::from(e.position.x.0), f64::from(e.position.y.0));
            match e.delta {
                WheelDelta::Points(d) if !e.modifiers.cmd && !e.modifiers.ctrl => {
                    let (x, y) = tab.pan.get_untracked();
                    tab.pan.set((x - f64::from(d.x.0), y - f64::from(d.y.0)));
                }
                delta => {
                    let dy = f64::from(delta.points(px(16.0)).y.0);
                    tab.zoom_about(&run, (-dy / 200.0).exp(), at);
                }
            }
        })
        .on_pinch(move |e: &PinchEvent| {
            if let Some(run) = run.get_untracked() {
                let at = (f64::from(e.position.x.0), f64::from(e.position.y.0));
                tab.zoom_about(&run, 1.0 + f64::from(e.delta.0), at);
            }
        })
        // A drag moves the map, once the pointer moves.
        .claim_touches(TouchClaim::on_move())
        .keep_touches(true)
        .on_responder_grant(move |_: &ResponderEvent| grant.set(Some(tab.pan.get_untracked())))
        .on_responder_move(move |e: &ResponderEvent| {
            if let Some((x, y)) = drag.get() {
                tab.pan.set((
                    x + f64::from(e.gesture.delta.x.0),
                    y + f64::from(e.gesture.delta.y.0),
                ));
            }
        })
        .child(dynamic(move || {
            let Some(run) = run.get() else {
                return Some(
                    view()
                        .p(px(look::PANE_PAD_X))
                        .child(text("The map shows once the pipeline runs.").text_color(p.muted)),
                );
            };
            let frame = tab.frame(&run)?;
            let (drawn, label) = (run.clone(), format!("Map of the run, {}", run.caption));
            Some(
                view()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .size_full()
                    .child(
                        canvas(move || metro::draw(&drawn, frame, true))
                            .absolute()
                            .top(px(0.0))
                            .left(px(0.0))
                            .size_full()
                            .accessible(true)
                            .label(label),
                    )
                    .child(dynamic(metro::dots(run.clone(), frame, window.clone())))
                    .child(stations::hit_layer(&run, frame, Some(&acts), Where::Tab)),
            )
        }))
        .child(
            view()
                .absolute()
                .left(px(look::GAP_12))
                .bottom(px(look::GAP_12))
                .pointer_events(PointerEvents::None)
                .on_layout(move |b: &Bounds<Points>| {
                    let now = (f64::from(b.size.width.0), f64::from(b.size.height.0));
                    let was = tab.legend.get_untracked();
                    if (now.0 - was.0).abs() > 0.5 || (now.1 - was.1).abs() > 0.5 {
                        tab.legend.set(now);
                    }
                })
                .child(metro::legend_list()),
        )
}

#[cfg(test)]
#[path = "pipeline_map_tests.rs"]
mod tests;
