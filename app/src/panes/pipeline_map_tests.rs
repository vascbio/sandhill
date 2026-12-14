//! The pipeline map's tab on screen at the two widths Juanjose's displays
//! give it (`docs/design/metro-map-plan.md`, phase 2: 1512 and 2560
//! points): Fit shows every station whole, the bar has the pipeline and
//! the run's top line, the legend and the rows are there; + zooms about
//! the middle, a drag moves the map, Fit brings it back; a station pressed
//! opens its popup.

use std::rc::Rc;
use std::time::Duration;

use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use sandhill_proto::{PipelineRunState, PipelineStationDetail, PipelineStationState as State};

use super::*;
use crate::quick::guided::reads::metro::RNASEQ;
use crate::quick::guided::reads::metro::tests::map;
use crate::quick::guided::reads::pipeline::words::tests::running_state;

const LIMIT: Duration = Duration::from_secs(10);

fn state() -> PipelineRunState {
    PipelineRunState {
        map: Some(map(&[
            ("fastq_in", State::Done, 8, 8),
            ("fastqc_raw", State::Done, 8, 8),
            ("trimgalore", State::Done, 8, 8),
            ("infer_strandedness", State::Done, 8, 8),
            ("star", State::Running, 5, 8),
        ])),
        ..running_state()
    }
}

#[component]
fn Tab() -> impl IntoElement {
    let tab = MapTab::new();
    let ui = tab.ui;
    let acts = MapActs {
        ui,
        open: None,
        ask: Rc::new(move |id: String| {
            ui.detail.set(Some(Ok(PipelineStationDetail {
                id,
                rows: Vec::new(),
                logs_gone: true,
            })))
        }),
        log: Rc::new(|_| {}),
    };
    let now = state();
    let run_now = now.clone();
    let run: Rc<dyn Fn() -> Option<MapRun>> = Rc::new(move || run_of(&run_now));
    view()
        .size_full()
        .test_id("tab")
        .child(tab_body(
            tab,
            Rc::new(move || Some(now.clone())),
            acts.clone(),
        ))
        .child(stations::popup(run, acts, Where::Tab))
}

fn headless(width: f32, height: f32) -> Headless {
    let mut config = EngineConfig::new(nsh_testing::windowed_root::<Tab>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(width), px(height));
    Headless::start(config).unwrap()
}

fn has(app: &Headless, query: &str) -> bool {
    app.screen().matches(query).unwrap()
}

/// A station's middle on screen (none while the map is drawn again).
fn middle(screen: &nsh_testing::Screen, id: &str) -> Option<(f32, f32)> {
    let b = screen.layout(&format!("id:station-{id}")).ok()??.bounds;
    Some((
        b.origin.x.0 + b.size.width.0 / 2.0,
        b.origin.y.0 + b.size.height.0 / 2.0,
    ))
}

/// How far apart two stations near the map's middle are on screen (the
/// ends leave the area as it zooms in).
fn apart(screen: &nsh_testing::Screen) -> Option<f32> {
    let (a, b) = (middle(screen, "star")?, middle(screen, "tximport_ga")?);
    Some((b.0 - a.0).hypot(b.1 - a.1))
}

#[test]
fn the_tab_fits_the_whole_map_at_1512_and_2560_points() {
    // The window's room for the tab at each width: the title bar, the
    // Console's strip and the side columns' share taken off.
    for (width, height) in [(1512.0, 860.0), (2560.0, 1340.0)] {
        let mut app = headless(width, height);
        app.wait_for_within("id:station-star", LIMIT).unwrap();
        let area = app
            .screen()
            .layout("id:pipeline-map-area")
            .unwrap()
            .unwrap()
            .bounds;
        // At Fit, every station is whole inside the map's area.
        for st in &RNASEQ.stations {
            let at = app
                .screen()
                .layout(&format!("id:station-{}", st.id))
                .unwrap()
                .unwrap_or_else(|| panic!("{} at {width}", st.id));
            assert!(!at.clipped, "{} is cut off at {width}", st.id);
            let b = at.bounds;
            assert!(
                b.origin.x.0 >= area.origin.x.0
                    && b.origin.y.0 >= area.origin.y.0
                    && b.origin.x.0 + b.size.width.0 <= area.origin.x.0 + area.size.width.0
                    && b.origin.y.0 + b.size.height.0 <= area.origin.y.0 + area.size.height.0,
                "{} outside the area at {width}: {b:?} in {area:?}",
                st.id
            );
        }
        // The bar: the pipeline, its route and settings, the top line.
        for words in [
            "nf-core/rnaseq 3.28.0",
            "STAR and Salmon · nf-core's default settings",
        ] {
            assert!(
                has(&app, &format!("id:pipeline-map-bar >> text:{words}")),
                "{words} at {width}"
            );
        }
        assert!(has(&app, "id:pipeline-map-top-line"));
        // The legend's line, and the rows under the map.
        assert!(has(&app, "id:metro-legend >> text:Not in this run"));
        assert!(has(&app, "id:pipeline-map-body >> text:WT_1"));
        // + zooms about the middle; Fit brings the whole map back.
        let fitted = apart(app.screen()).expect("both stations on screen");
        app.press("id:pipeline-map-zoom-in").unwrap();
        app.wait_until("+ zooms in by a quarter", LIMIT, |s| {
            apart(s).is_some_and(|now| (now / fitted - 1.25).abs() < 0.02)
        })
        .unwrap();
        app.press("id:pipeline-map-fit").unwrap();
        app.wait_until("Fit shows the whole map again", LIMIT, |s| {
            apart(s).is_some_and(|now| (now - fitted).abs() < 0.5)
        })
        .unwrap();
        // A station pressed opens its popup in the tab too.
        app.press("id:station-star").unwrap();
        app.wait_for_within(
            "id:station-popup >> text:The steps' logs went with the work folder.",
            LIMIT,
        )
        .unwrap();
        app.press_key("escape").unwrap();
        app.wait_for_gone("id:station-popup", LIMIT).unwrap();
    }
}

/// The Bulk ATAC-seq map in the tab (phase 3): its own shape.
#[component]
fn AtacTab() -> impl IntoElement {
    let tab = MapTab::new();
    let ui = tab.ui;
    let acts = MapActs {
        ui,
        open: None,
        ask: Rc::new(|_| {}),
        log: Rc::new(|_| {}),
    };
    let now = PipelineRunState {
        map: Some(crate::quick::guided::reads::metro::tests::atac_map(&[(
            "macs3",
            State::Running,
            4,
            6,
        )])),
        ..running_state()
    };
    view()
        .size_full()
        .child(tab_body(tab, Rc::new(move || Some(now.clone())), acts))
}

#[test]
fn the_atac_tab_fits_its_whole_map_at_1512_and_2560_points() {
    for (width, height) in [(1512.0, 860.0), (2560.0, 1340.0)] {
        let mut config = EngineConfig::new(nsh_testing::windowed_root::<AtacTab>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(width), px(height));
        let mut app = Headless::start(config).unwrap();
        app.wait_for_within("id:station-merge_groups", LIMIT)
            .unwrap();
        let area = app
            .screen()
            .layout("id:pipeline-map-area")
            .unwrap()
            .unwrap()
            .bounds;
        for st in &crate::quick::guided::reads::metro::ATACSEQ.stations {
            let at = app
                .screen()
                .layout(&format!("id:station-{}", st.id))
                .unwrap()
                .unwrap_or_else(|| panic!("{} at {width}", st.id));
            assert!(!at.clipped, "{} is cut off at {width}", st.id);
            let b = at.bounds;
            assert!(
                b.origin.x.0 >= area.origin.x.0
                    && b.origin.x.0 + b.size.width.0 <= area.origin.x.0 + area.size.width.0
                    && b.origin.y.0 + b.size.height.0 <= area.origin.y.0 + area.size.height.0,
                "{} outside the area at {width}",
                st.id
            );
        }
        assert!(has(
            &app,
            "id:pipeline-map-bar >> text:nf-core/atacseq 2.2.0dev"
        ));
    }
}

/// The ChIP-seq map in the tab (phase 4): its own shape.
#[component]
fn ChipTab() -> impl IntoElement {
    let tab = MapTab::new();
    let ui = tab.ui;
    let acts = MapActs {
        ui,
        open: None,
        ask: Rc::new(|_| {}),
        log: Rc::new(|_| {}),
    };
    let now = PipelineRunState {
        map: Some(crate::quick::guided::reads::metro::tests::chip_map(&[(
            "macs3",
            State::Running,
            2,
            4,
        )])),
        ..running_state()
    };
    view()
        .size_full()
        .child(tab_body(tab, Rc::new(move || Some(now.clone())), acts))
}

#[test]
fn the_chip_tab_fits_its_whole_map_at_1512_and_2560_points() {
    for (width, height) in [(1512.0, 860.0), (2560.0, 1340.0)] {
        let mut config = EngineConfig::new(nsh_testing::windowed_root::<ChipTab>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(width), px(height));
        let mut app = Headless::start(config).unwrap();
        app.wait_for_within("id:station-crosscorrelation", LIMIT)
            .unwrap();
        let area = app
            .screen()
            .layout("id:pipeline-map-area")
            .unwrap()
            .unwrap()
            .bounds;
        for st in &crate::quick::guided::reads::metro::CHIPSEQ.stations {
            let at = app
                .screen()
                .layout(&format!("id:station-{}", st.id))
                .unwrap()
                .unwrap_or_else(|| panic!("{} at {width}", st.id));
            assert!(!at.clipped, "{} is cut off at {width}", st.id);
            let b = at.bounds;
            assert!(
                b.origin.x.0 >= area.origin.x.0
                    && b.origin.x.0 + b.size.width.0 <= area.origin.x.0 + area.size.width.0
                    && b.origin.y.0 + b.size.height.0 <= area.origin.y.0 + area.size.height.0,
                "{} outside the area at {width}",
                st.id
            );
        }
        assert!(has(
            &app,
            "id:pipeline-map-bar >> text:nf-core/chipseq 2.2.0dev"
        ));
    }
}

/// The CUT&RUN and CUT&Tag map in the tab (phase 5): its own shape.
#[component]
fn CutTab() -> impl IntoElement {
    let tab = MapTab::new();
    let ui = tab.ui;
    let acts = MapActs {
        ui,
        open: None,
        ask: Rc::new(|_| {}),
        log: Rc::new(|_| {}),
    };
    let now = PipelineRunState {
        map: Some(crate::quick::guided::reads::metro::tests::cut_map(&[(
            "seacr",
            State::Running,
            1,
            2,
        )])),
        ..running_state()
    };
    view()
        .size_full()
        .child(tab_body(tab, Rc::new(move || Some(now.clone())), acts))
}

#[test]
fn the_cut_tab_fits_its_whole_map_at_1512_and_2560_points() {
    for (width, height) in [(1512.0, 860.0), (2560.0, 1340.0)] {
        let mut config = EngineConfig::new(nsh_testing::windowed_root::<CutTab>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(width), px(height));
        let mut app = Headless::start(config).unwrap();
        app.wait_for_within("id:station-seacr", LIMIT).unwrap();
        let area = app
            .screen()
            .layout("id:pipeline-map-area")
            .unwrap()
            .unwrap()
            .bounds;
        for st in &crate::quick::guided::reads::metro::CUTANDRUN.stations {
            let at = app
                .screen()
                .layout(&format!("id:station-{}", st.id))
                .unwrap()
                .unwrap_or_else(|| panic!("{} at {width}", st.id));
            assert!(!at.clipped, "{} is cut off at {width}", st.id);
            let b = at.bounds;
            assert!(
                b.origin.x.0 >= area.origin.x.0
                    && b.origin.x.0 + b.size.width.0 <= area.origin.x.0 + area.size.width.0
                    && b.origin.y.0 + b.size.height.0 <= area.origin.y.0 + area.size.height.0,
                "{} outside the area at {width}",
                st.id
            );
        }
        assert!(has(
            &app,
            "id:pipeline-map-bar >> text:nf-core/cutandrun 3.3.0dev"
        ));
    }
}

#[test]
fn a_drag_moves_the_map() {
    let mut app = headless(1512.0, 860.0);
    app.wait_for_within("id:station-star", LIMIT).unwrap();
    let before = middle(app.screen(), "star").expect("STAR on screen");
    // From the map's area (a station pressed and dragged moves it too).
    app.drag(
        "id:pipeline-map-area",
        point(px(-120.0), px(-40.0)),
        Default::default(),
    )
    .unwrap();
    app.wait_until("the map moved with the pointer", LIMIT, |s| {
        middle(s, "star").is_some_and(|after| {
            (after.0 - before.0 + 120.0).abs() < 12.0 && (after.1 - before.1 + 40.0).abs() < 12.0
        })
    })
    .unwrap();
}

#[test]
fn a_drag_that_starts_on_a_station_moves_the_map_and_opens_nothing() {
    let mut app = headless(1512.0, 860.0);
    app.wait_for_within("id:station-star", LIMIT).unwrap();
    let before = middle(app.screen(), "salmon_quant").expect("Salmon on screen");
    app.drag(
        "id:station-star",
        point(px(150.0), px(60.0)),
        Default::default(),
    )
    .unwrap();
    app.wait_until("the map moved with the pointer", LIMIT, |s| {
        middle(s, "salmon_quant").is_some_and(|after| {
            (after.0 - before.0 - 150.0).abs() < 12.0 && (after.1 - before.1 - 60.0).abs() < 12.0
        })
    })
    .unwrap();
    assert!(
        !has(&app, "id:station-popup"),
        "a drag from a station opened its popup"
    );
}

#[test]
fn a_zoom_about_a_point_keeps_that_place_under_it() {
    let run = run_of(&state()).unwrap();
    let area = (1400.0, 700.0);
    let was = frame_in(&run, area, 1.0, (0.0, 0.0)).unwrap();
    let at = (300.0, 200.0);
    // The map's place under `at` before, and back again.
    let (u, v) = run.data.unit_at(was, at.0, at.1);
    let (x, y) = run.data.at(was, u, v);
    assert!((f64::from(x) - at.0).abs() < 1e-3 && (f64::from(y) - at.1).abs() < 1e-3);
    // As MapTab::zoom_about computes it, without a window.
    let base = frame_in(&run, area, 2.0, (0.0, 0.0)).unwrap();
    assert!((base.s / was.s - 2.0).abs() < 1e-9);
    let (bx, by) = run.data.at(base, u, v);
    let moved = frame_in(
        &run,
        area,
        2.0,
        (at.0 - f64::from(bx), at.1 - f64::from(by)),
    )
    .unwrap();
    let back = run.data.at(moved, u, v);
    assert!(
        (f64::from(back.0) - at.0).abs() < 1e-3 && (f64::from(back.1) - at.1).abs() < 1e-3,
        "{back:?}"
    );
}

/// The tab since Juanjose's answer to Q1310: the map across the top, as
/// wide as the area at most 2 points per unit (its corner the area's, where
/// it sat in the middle before), its legend's line right under it and the
/// rows under that; what is left of the tab is under the rows.
#[test]
fn the_map_runs_across_the_top_with_its_legend_and_the_rows_under_it() {
    for (width, height) in [(1512.0, 860.0), (2560.0, 1340.0)] {
        let mut config = EngineConfig::new(nsh_testing::windowed_root::<CutTab>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(width), px(height));
        let mut app = Headless::start(config).unwrap();
        app.wait_for_within("id:station-seacr", LIMIT).unwrap();
        let bounds = |q: &str| app.screen().layout(q).unwrap().unwrap().bounds;
        let (bar, area, legend) = (
            bounds("id:pipeline-map-bar"),
            bounds("id:pipeline-map-area"),
            bounds("id:metro-legend"),
        );
        let bottom = |b: Bounds<Points>| b.origin.y.0 + b.size.height.0;
        assert!(
            (area.origin.y.0 - bottom(bar)).abs() < 1.5,
            "{area:?} under {bar:?}"
        );
        assert!(
            (legend.origin.y.0 - bottom(area)).abs() < 1.5,
            "{legend:?} under {area:?}"
        );
        // The map as wide as its area: its right box near the area's edge,
        // at most 2 points per unit.
        let s = fit_scale(
            &crate::quick::guided::reads::metro::CUTANDRUN,
            (f64::from(area.size.width.0), 1e9),
        );
        let (map_w, map_h) = crate::quick::guided::reads::metro::CUTANDRUN.size_at(s);
        assert!(s <= 2.0 + 1e-9);
        assert!(
            map_w <= f64::from(area.size.width.0) + 0.5
                && (s == 2.0 || map_w > f64::from(area.size.width.0) - 1.0),
            "{map_w} in {area:?}"
        );
        assert!(
            (f64::from(area.size.height.0) - map_h).abs() < 1.0,
            "{map_h} {area:?}"
        );
        // The rows under the legend.
        let rows = app
            .screen()
            .layout("id:pipeline-map-body >> text:WT_1")
            .unwrap()
            .unwrap()
            .bounds;
        assert!(
            rows.origin.y.0 > bottom(legend),
            "{rows:?} under {legend:?}"
        );
    }
}

/// Long rows keep today's room (at most 42% of the tab) and the map fits
/// what is left: ChIP-seq's map with 12 rows at 1,512 points is drawn by
/// its height, smaller than its width would allow.
#[test]
fn long_rows_keep_their_room_and_the_map_fits_what_is_left() {
    use crate::quick::guided::reads::metro::CHIPSEQ;
    let room = (1210.0, 813.0);
    let rows = 0.42 * room.1;
    let h = area_height(&CHIPSEQ, room, rows);
    assert!(h <= room.1 - rows - f64::from(crate::quick::guided::reads::metro::LEGEND_H) + 1e-6);
    let by_height = fit_scale(&CHIPSEQ, (room.0, h));
    let by_width = fit_scale(&CHIPSEQ, (room.0, 1e9));
    assert!(by_height < by_width - 0.05, "{by_height} {by_width}");
    assert!((CHIPSEQ.size_at(by_height).1 - h).abs() < 1e-6);
    // Short rows leave the map its width's size.
    let short = area_height(&CHIPSEQ, room, 60.0);
    assert!((CHIPSEQ.size_at(by_width).1 - short).abs() < 1e-6);
    // However long the rows, the area keeps some room.
    assert!(area_height(&CHIPSEQ, room, room.1) >= AREA_LEAST - 1e-6);
}

/// The bar kept − + and Fit off the window at 1,512 points with CUT&Tag's
/// long top line: now the top line and the route give way, at every width.
#[test]
fn the_bar_keeps_its_buttons_in_view_at_a_narrow_width() {
    for (width, height) in [(1512.0, 860.0), (900.0, 700.0), (700.0, 600.0)] {
        let mut config = EngineConfig::new(nsh_testing::windowed_root::<CutTab>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(width), px(height));
        let mut app = Headless::start(config).unwrap();
        app.wait_for_within("id:pipeline-map-fit", LIMIT).unwrap();
        let bar = app
            .screen()
            .layout("id:pipeline-map-bar")
            .unwrap()
            .unwrap()
            .bounds;
        for id in [
            "pipeline-map-zoom-out",
            "pipeline-map-zoom-in",
            "pipeline-map-fit",
        ] {
            let at = app.screen().layout(&format!("id:{id}")).unwrap().unwrap();
            assert!(!at.clipped, "{id} cut at {width}");
            let b = at.bounds;
            assert!(
                b.origin.x.0 >= bar.origin.x.0
                    && b.origin.x.0 + b.size.width.0 <= bar.origin.x.0 + bar.size.width.0 + 0.5
                    && b.origin.x.0 + b.size.width.0 <= width + 0.5,
                "{id} at {b:?} out of the bar {bar:?} at {width}"
            );
        }
        assert!(has(&app, "id:pipeline-map-top-line"));
    }
}

/// The run's time was cut in a crowded bar (a window 1,512 points wide):
/// now the pipeline and its route give way first, the route before the
/// name, and the run's line stays whole with − + and Fit while any of
/// them shows; only a bar with room for nothing else cuts the run's line,
/// and − + and Fit stay in view even then (Juanjose, 2026-12-14).
#[test]
fn a_crowded_bar_shortens_the_pipeline_first_and_keeps_the_run_time_whole() {
    let width_of = |app: &Headless, id: &str| {
        app.screen()
            .layout(&format!("id:{id}"))
            .unwrap()
            .map_or(0.0, |n| n.bounds.size.width.0)
    };
    let start = |width: f32| {
        let mut config = EngineConfig::new(nsh_testing::windowed_root::<CutTab>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(width), px(700.0));
        let mut app = Headless::start(config).unwrap();
        app.wait_for_within("id:pipeline-map-top-line", LIMIT)
            .unwrap();
        app
    };
    // With room, every part at its own width.
    let wide = start(2560.0);
    let (top, pipeline, route) = (
        width_of(&wide, "pipeline-map-top-line"),
        width_of(&wide, "pipeline-map-pipeline"),
        width_of(&wide, "pipeline-map-route"),
    );
    assert!(top > 100.0 && pipeline > 50.0 && route > 50.0);
    let (mut squeezed, mut route_gone) = (false, false);
    for width in [
        1512.0, 1000.0, 900.0, 800.0, 700.0, 640.0, 560.0, 480.0, 380.0,
    ] {
        let app = start(width);
        let at = |id: &str| {
            app.screen()
                .layout(&format!("id:{id}"))
                .unwrap()
                .unwrap()
                .bounds
        };
        let bar = at("pipeline-map-bar");
        let right = |b: Bounds<Points>| b.origin.x.0 + b.size.width.0;
        for id in [
            "pipeline-map-zoom-out",
            "pipeline-map-zoom-in",
            "pipeline-map-fit",
        ] {
            let b = at(id);
            assert!(
                b.origin.x.0 >= bar.origin.x.0 && right(b) <= right(bar) + 0.5,
                "{id} at {b:?} out of the bar {bar:?} at {width}"
            );
        }
        let line = at("pipeline-map-top-line");
        assert!(
            right(line) <= at("pipeline-map-zoom-out").origin.x.0 + 0.5,
            "the run's line runs under − at {width}"
        );
        let (names_now, route_now) = (
            width_of(&app, "pipeline-map-names"),
            width_of(&app, "pipeline-map-route"),
        );
        // While any of the pipeline's words shows, the run's line is whole;
        // the name is whole while any of the route shows.
        if names_now > 0.5 {
            assert!(
                (line.size.width.0 - top).abs() < 0.5,
                "the run's line cut to {} of {top} at {width}, the pipeline's words {names_now} wide",
                line.size.width.0
            );
        }
        if route_now > 0.5 {
            assert!(
                (width_of(&app, "pipeline-map-pipeline") - pipeline).abs() < 0.5,
                "the name cut while the route shows at {width}"
            );
        }
        squeezed |= names_now > 0.5 && names_now < pipeline + route;
        route_gone |= route_now < 0.5;
    }
    assert!(squeezed, "no width shortened the pipeline's words");
    assert!(route_gone, "no width left the route out");
}

/// The tab's legend line says what each state means on hover (the corner
/// list said it in words before; Q1310).
#[test]
fn the_tabs_legend_says_what_a_state_means_on_hover() {
    let mut config = EngineConfig::new(nsh_testing::windowed_root::<CutTab>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(1512.0), px(860.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_for_within("id:metro-legend-Running", LIMIT)
        .unwrap();
    for (state, means) in [
        (
            "Running",
            "the fill is the share of samples done; a ring around it",
        ),
        ("Waiting", "not started yet"),
        (
            "Not in this run",
            "other routes and steps these settings skip",
        ),
    ] {
        app.hover(&format!("id:metro-legend-{state}")).unwrap();
        app.wait_for_within(&format!("text:{means}"), LIMIT)
            .unwrap_or_else(|e| panic!("{state}: {e}"));
    }
}
