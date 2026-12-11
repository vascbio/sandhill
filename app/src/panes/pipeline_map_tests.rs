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
        // The legend in its corner, and the rows under the map.
        assert!(has(&app, "id:metro-legend-list >> text:Not in this run"));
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
    // From the legend's corner, where no station is (the legend lets the
    // pointer through to the map).
    app.drag(
        "id:metro-legend-list",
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
    let was = frame_in(&run, area, 1.0, (0.0, 0.0), (0.0, 0.0)).unwrap();
    let at = (300.0, 200.0);
    // The map's place under `at` before.
    let (u, v) = (
        (at.0 - was.x - MAP_PAD) / was.s,
        (at.1 - was.y - MAP_PAD) / was.s,
    );
    // As MapTab::zoom_about computes it, without a window.
    let next = frame_in(&run, area, 2.0, (0.0, 0.0), (0.0, 0.0)).unwrap();
    let k = next.s / was.s;
    let x = at.0 - (at.0 - (was.x + MAP_PAD)) * k - MAP_PAD;
    let y = at.1 - (at.1 - (was.y + MAP_PAD)) * k - MAP_PAD;
    let moved = frame_in(&run, area, 2.0, (x - next.x, y - next.y), (0.0, 0.0)).unwrap();
    let back = (
        u * moved.s + moved.x + MAP_PAD,
        v * moved.s + moved.y + MAP_PAD,
    );
    assert!(
        (back.0 - at.0).abs() < 1e-6 && (back.1 - at.1).abs() < 1e-6,
        "{back:?}"
    );
}

/// At 1,512 points with the files shown, the CUT&RUN map's Report box ran
/// under the legend in the area's corner (phase 5): a map whose box would
/// is lifted into the room above it, and a map whose corner is clear
/// (ChIP-seq's in a wide area) keeps its place in the middle.
#[test]
fn a_map_is_lifted_clear_of_the_legend() {
    use crate::quick::guided::reads::metro::tests::{chip_map, cut_map};
    // The area and the legend as the picture measured them.
    let (area, legend) = ((1176.0, 520.0), (413.0, 150.0));
    let cut = MapRun::pipeline(&cut_map(&[]), true).unwrap();
    let centred = frame_in(&cut, area, 1.0, (0.0, 0.0), (0.0, 0.0)).unwrap();
    let lifted = frame_in(&cut, area, 1.0, (0.0, 0.0), legend).unwrap();
    assert!(lifted.y < centred.y, "{lifted:?} {centred:?}");
    assert!(lifted.y >= -MAP_PAD);
    let top = area.1 - f64::from(look::GAP_12) - legend.1;
    for sec in &cut.data.sections {
        let (x, _) = cut.data.at(lifted, sec.x, sec.y);
        let (_, bottom) = cut.data.at(lifted, sec.x, sec.y + sec.h);
        if f64::from(x) < f64::from(look::GAP_12) + legend.0 {
            assert!(f64::from(bottom) <= top, "{} under the legend", sec.id);
        }
    }
    // A pan moves the lifted map as it moves any.
    let panned = frame_in(&cut, area, 1.0, (5.0, -7.0), legend).unwrap();
    assert!((panned.x - lifted.x - 5.0).abs() < 1e-9 && (panned.y - lifted.y + 7.0).abs() < 1e-9);
    // ChIP-seq's map in the tab at 2,560 points: its corner is clear.
    let chip = MapRun::pipeline(&chip_map(&[]), true).unwrap();
    let wide = (2300.0, 1000.0);
    assert_eq!(
        frame_in(&chip, wide, 1.0, (0.0, 0.0), legend),
        frame_in(&chip, wide, 1.0, (0.0, 0.0), (0.0, 0.0))
    );
}
