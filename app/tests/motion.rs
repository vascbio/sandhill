//! Motion (look refresh steps 8 and 17): one pill behind a strip's tabs
//! follows the picked tab, sliding to the next one on its spring, and the
//! tabs' words' copy for the dark pill lies on the tabs (Juanjose,
//! 2026-12-18, Q1496 B); with the Mac's Reduce Motion the pill is on the
//! new tab at once; what opens faded or small is at rest by the
//! failsafe's deadline even when its animation never runs; a button's
//! words changing to shorter ones keep its width while the old go, then
//! give it up (Q1504 A); and the one loop, the shimmer over "Working for …"
//! (Juanjose, 2026-12-18, Q1508 B), shows only while the work goes on and
//! things move. On nsh's headless driver, in a home of its own.

#![cfg(target_os = "macos")]

use std::time::Duration;

use nsh_core::animation::MotionChannel;
use nsh_core::{platform::Os, prelude::*};
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, windowed_root};
use sandhill::look;

const TABS: [&str; 3] = ["Variables", "Kernels", "Help"];

#[component]
fn Strip() -> impl IntoElement {
    let picked = signal(0usize);
    let refs: Vec<ElementRef> = TABS.iter().map(|_| element_ref()).collect();
    let pill_refs = refs.clone();
    let spots: look::TabSpots<usize> = look::TabSpots::new();
    let mut track = look::capsule(look::tab_track())
        .relative()
        .test_id("track")
        .gap(px(1.0))
        .child(look::tab_pill(
            move || pill_refs.get(picked.get()).copied(),
            || (look::tab_track() - look::tab_h()) / 2.0,
        ));
    for (i, (label, r)) in TABS.iter().zip(refs).enumerate() {
        track = track.child(
            spots.mark(
                i,
                view()
                    .test_id(&format!("tab-{i}"))
                    .element_ref(&r)
                    .on_press(move || picked.set(i))
                    .child(dynamic(move || look::pill_tab(label, picked.get() == i))),
            ),
        );
    }
    track = track.child(spots.words(
        || (0..TABS.len()).collect(),
        |i| look::pill_tab_copy(TABS[*i], None, None).test_id(&format!("copy-{i}")),
        move || Some(picked.get()),
    ));
    view().p(px(20.0)).child(track)
}

/// As the title bar's file tabs: the tabs are rebuilt on every pick, in a
/// row of their own, and the pill outside them keeps one ref per tab.
#[component]
fn Rebuilt() -> impl IntoElement {
    let picked = signal(0usize);
    let owner = Owner::current();
    let refs = std::rc::Rc::new(std::cell::RefCell::new(Vec::<ElementRef>::new()));
    let ref_of = {
        let refs = refs.clone();
        move |i: usize| -> ElementRef {
            let mut refs = refs.borrow_mut();
            while refs.len() <= i {
                refs.push(owner.run(element_ref));
            }
            refs[i]
        }
    };
    let pill_ref = ref_of.clone();
    let spots: look::TabSpots<usize> = look::TabSpots::new();
    view().p(px(20.0)).child(
        view()
            .relative()
            .flex_row()
            .items_center()
            .test_id("row")
            .child(look::tab_pill(move || Some(pill_ref(picked.get())), || 0.0))
            .child(dynamic(move || {
                let now = picked.get();
                let mut row = view()
                    .flex_row()
                    .items_center()
                    .child(look::capsule_divider());
                for (i, label) in TABS.iter().enumerate() {
                    row = row.child(
                        spots.mark(
                            i,
                            look::pill_tab(label, now == i)
                                .test_id(&format!("tab-{i}"))
                                .element_ref(&ref_of(i))
                                .on_press(move || picked.set(i)),
                        ),
                    );
                }
                row
            }))
            .child(spots.words(
                || (0..TABS.len()).collect(),
                |i| look::pill_tab_copy(TABS[*i], None, None).test_id(&format!("copy-{i}")),
                move || Some(picked.get()),
            )),
    )
}

/// A menu shown on a press, as every Sandhill menu opens.
#[component]
fn Menu() -> impl IntoElement {
    let open = signal(false);
    view()
        .p(px(20.0))
        .gap(px(10.0))
        .child(
            view()
                .test_id("open")
                .size(px(20.0))
                .on_press(move || open.set(true)),
        )
        .child(when(
            move || open.get(),
            || look::menu().test_id("menu").child(text("Copy")),
        ))
}

/// A view opened as Sandhill's menus open, but with nothing played: what
/// a menu would be if nsh never ran its animation. Every 10 ms it reads its
/// opacity and scale where they move (not where a test tool lands them),
/// and writes the first reading, and when it was first at rest, counted
/// from when it opened.
#[component]
fn Stuck() -> impl IntoElement {
    let opened = std::time::Instant::now();
    let m = look::motion::opening(&look::motion::pop());
    let first = signal(None::<(f32, f32, u128)>);
    let rest = signal(None::<u128>);
    drop(set_interval(Duration::from_millis(10), move || {
        drop(spawn(async move {
            let opacity = m.value(MotionChannel::Opacity).value().await;
            let scale = m.value(MotionChannel::Scale).value().await;
            let at = opened.elapsed().as_millis();
            if first.get_untracked().is_none() {
                first.set(Some((opacity, scale, at)));
            }
            if rest.get_untracked().is_none() && opacity > 0.999 && (scale - 1.0).abs() < 1e-3 {
                rest.set(Some(at));
            }
        }));
    }));
    view()
        .p(px(20.0))
        .child(view().test_id("stuck").size(px(40.0)).bind_motion(&m))
        .child(dynamic(move || {
            let line = match (first.get(), rest.get()) {
                (Some((o, s, at)), Some(done)) => format!("first {o:.2} {s:.2} {at} rest {done}"),
                _ => "reading".to_string(),
            };
            text(line).test_id("seen")
        }))
}

/// The failsafe, proved without a test tool landing any animation: a view
/// whose animation never runs is first seen faded and small, then fully
/// shown at full size about 0.3 s after it opened, by the timer.
#[test]
fn a_view_whose_animation_never_runs_is_shown_by_the_deadline() {
    let _home = home();
    let mut config = EngineConfig::new(windowed_root::<Stuck>());
    config.environment.os = Os::MacOs;
    config.environment.reduce_motion = false;
    config.viewport = nsh_core::geometry::size(px(300.0), px(200.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_until("the stuck view read at rest", Duration::from_secs(3), |s| {
        s.texts().iter().any(|t| t.starts_with("first "))
    })
    .unwrap();
    let line = app
        .screen()
        .texts()
        .into_iter()
        .find(|t| t.starts_with("first "))
        .unwrap();
    eprintln!("failsafe: {line}");
    let parts: Vec<&str> = line.split_whitespace().collect();
    let (opacity, scale, first_at, rest_at): (f32, f32, u128, u128) = (
        parts[1].parse().unwrap(),
        parts[2].parse().unwrap(),
        parts[3].parse().unwrap(),
        parts[5].parse().unwrap(),
    );
    // Seen stuck first: faded and small, before the deadline.
    assert!(
        opacity < 0.01 && (scale - look::motion::POP_FROM).abs() < 0.01,
        "{line}"
    );
    assert!(first_at < look::motion::SHOWN_BY_MS as u128, "{line}");
    // Then at rest, by the timer: not before the deadline, and soon after.
    let deadline = look::motion::SHOWN_BY_MS as u128;
    assert!(
        rest_at >= deadline - 20 && rest_at <= deadline + 300,
        "{line}"
    );
}

/// "Working for …" while `working`, shimmering, and a button that stops
/// the work (the AI pane makes the line again when its turn's state
/// changes, as this does).
#[component]
fn Working() -> impl IntoElement {
    let working = signal(true);
    view()
        .p(px(20.0))
        .gap(px(10.0))
        .child(
            view()
                .test_id("stop")
                .size(px(20.0))
                .on_press(move || working.set(false)),
        )
        .child(view().flex_row().child(dynamic(move || {
            let words = text("Working for 12s").test_id("words");
            if working.get() {
                look::motion::shimmering(words, look::palette().ai.page)
                    .test_id("line")
                    .into_element()
            } else {
                words.into_element()
            }
        })))
}

fn start_working(reduce_motion: bool) -> Headless {
    let mut config = EngineConfig::new(windowed_root::<Working>());
    config.environment.os = Os::MacOs;
    config.environment.reduce_motion = reduce_motion;
    config.viewport = nsh_core::geometry::size(px(400.0), px(120.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_for_within("id:words", Duration::from_secs(5))
        .unwrap();
    app
}

/// The one loop (Q1508 B): while the work goes on, a band sweeps over the
/// words, inside their own box (the line is the words' size and clips
/// it); it goes when the work stops, and with Reduce Motion there is none.
#[test]
fn the_shimmer_shows_only_while_working_and_moving() {
    let _home = home();
    let wait = Duration::from_secs(3);
    let mut app = start_working(false);
    app.wait_for_within("id:line >> id:shimmer", wait).unwrap();
    {
        let s = app.screen();
        let b = |sel: &str| s.layout(sel).unwrap().unwrap().bounds;
        let (line, words) = (b("id:line"), b("id:words"));
        assert!(
            (line.size.width.0 - words.size.width.0).abs() < 0.5
                && (line.size.height.0 - words.size.height.0).abs() < 0.5,
            "{line:?} {words:?}"
        );
    }
    app.press("id:stop").unwrap();
    app.wait_for_gone("id:shimmer", wait).unwrap();
    assert!(app.screen().matches("id:words").unwrap());
    drop(app);

    let mut app = start_working(true);
    app.wait(Duration::from_millis(200)).unwrap();
    assert!(!app.screen().matches("id:shimmer").unwrap());
    assert!(app.screen().matches("id:words").unwrap());
}

/// "Save and Close" turning "Saving…" when pressed, as the save card's
/// button does.
#[component]
fn Words() -> impl IntoElement {
    let saving = signal(false);
    view()
        .p(px(20.0))
        .gap(px(10.0))
        .child(
            view()
                .test_id("press")
                .size(px(20.0))
                .on_press(move || saving.set(true)),
        )
        .child(
            view().flex_row().child(
                look::changing_words(
                    move || {
                        if saving.get() {
                            "Saving…"
                        } else {
                            "Save and Close"
                        }
                        .to_string()
                    },
                    |t| t,
                )
                .test_id("words"),
            ),
        )
}

fn start_words(reduce_motion: bool) -> Headless {
    let mut config = EngineConfig::new(windowed_root::<Words>());
    config.environment.os = Os::MacOs;
    config.environment.reduce_motion = reduce_motion;
    config.viewport = nsh_core::geometry::size(px(400.0), px(120.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_for_within("text:Save and Close", Duration::from_secs(5))
        .unwrap();
    app
}

fn words_width(screen: &nsh_testing::Screen) -> f32 {
    screen
        .layout("id:words")
        .unwrap()
        .unwrap()
        .bounds
        .size
        .width
        .0
}

/// Words changing to shorter ones (Q1504 A): the box keeps the old words'
/// width while they go, so they leave whole, then takes the new words'
/// width; with Reduce Motion it takes it at once.
#[test]
fn shorter_words_keep_the_width_while_the_old_go() {
    let _home = home();
    let wait = Duration::from_secs(3);
    let mut app = start_words(false);
    let wide = words_width(app.screen());
    app.press("id:press").unwrap();
    app.wait_for_within("text:Saving…", wait).unwrap();
    let kept = words_width(app.screen());
    assert!((kept - wide).abs() < 0.5, "kept {kept} of {wide}");
    app.wait_until("the words' own width", wait, |s| {
        words_width(s) < wide - 5.0
    })
    .unwrap();
    app.wait_for_gone("text:Save and Close", wait).unwrap();
    drop(app);

    let mut app = start_words(true);
    let wide = words_width(app.screen());
    app.press("id:press").unwrap();
    app.wait_for_within("text:Saving…", wait).unwrap();
    let now = words_width(app.screen());
    assert!(now < wide - 5.0, "at once: {now} of {wide}");
    assert!(!app.screen().matches("text:Save and Close").unwrap());
}

fn start_menu(reduce_motion: bool) -> Headless {
    let mut config = EngineConfig::new(windowed_root::<Menu>());
    config.environment.os = Os::MacOs;
    config.environment.reduce_motion = reduce_motion;
    config.viewport = nsh_core::geometry::size(px(300.0), px(200.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_for_within("id:open", Duration::from_secs(5))
        .unwrap();
    app
}

fn shown(screen: &nsh_testing::Screen) -> f32 {
    screen
        .view_style("id:menu")
        .ok()
        .flatten()
        .map_or(0.0, |s| s.effective_opacity)
}

/// A menu opens fully shown: at once with Reduce Motion, within a moment
/// otherwise (it starts faded and small, and the motion runs to its end;
/// the headless driver lands motions at their end, so this guards that a
/// menu is never left hidden, not how it moves).
#[test]
fn a_menu_ends_fully_shown() {
    let _home = home();
    let wait = Duration::from_secs(3);
    let mut app = start_menu(true);
    app.press("id:open").unwrap();
    app.wait_for_within("id:menu", wait).unwrap();
    assert!(
        shown(app.screen()) > 0.99,
        "at once: {}",
        shown(app.screen())
    );
    drop(app);
    let mut app = start_menu(false);
    app.press("id:open").unwrap();
    app.wait_until("the menu fully shown", wait, |s| shown(s) > 0.99)
        .unwrap();
}

fn start_rebuilt() -> Headless {
    let mut config = EngineConfig::new(windowed_root::<Rebuilt>());
    config.environment.os = Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(500.0), px(120.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_for_within("id:tab-0", Duration::from_secs(5))
        .unwrap();
    app
}

fn start(reduce_motion: bool) -> Headless {
    let mut config = EngineConfig::new(windowed_root::<Strip>());
    config.environment.os = Os::MacOs;
    config.environment.reduce_motion = reduce_motion;
    config.viewport = nsh_core::geometry::size(px(500.0), px(120.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_for_within("id:tab-0", Duration::from_secs(5))
        .unwrap();
    app
}

/// The pill's left edge and width, and tab `i`'s.
fn spans(app: &Headless, i: usize) -> ((f32, f32), (f32, f32)) {
    let s = app.screen();
    let at = |sel: &str| {
        let b = s.layout(sel).unwrap().unwrap().bounds;
        (b.origin.x.0, b.size.width.0)
    };
    (at("id:tab-pill"), at(&format!("id:tab-{i}")))
}

fn on(app: &Headless, i: usize) -> bool {
    let ((px_, pw), (tx, tw)) = spans(app, i);
    (px_ - tx).abs() < 0.5 && (pw - tw).abs() < 0.5
}

/// Every tab's copy for the dark pill lies on its tab (so the clip, made
/// from the same frames, is on the picked one), and the copy layer shows.
fn copies_on_tabs(s: &nsh_testing::Screen) -> bool {
    let shown = s
        .layout("id:tab-words")
        .ok()
        .flatten()
        .is_some_and(|l| !l.hidden);
    shown
        && (0..TABS.len()).all(|i| {
            let at = |sel: String| s.layout(&sel).ok().flatten().map(|l| l.bounds);
            match (at(format!("id:tab-{i}")), at(format!("id:copy-{i}"))) {
                (Some(t), Some(c)) => {
                    (t.origin.x.0 - c.origin.x.0).abs() < 0.5
                        && (t.origin.y.0 - c.origin.y.0).abs() < 0.5
                        && (t.size.width.0 - c.size.width.0).abs() < 0.5
                        && (t.size.height.0 - c.size.height.0).abs() < 0.5
                }
                _ => false,
            }
        })
}

fn home() -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    // SAFETY: each test file is its own process, and these run one at a
    // time on the same home layout.
    unsafe {
        std::env::set_var("HOME", home.path());
        std::env::remove_var("SANDHILL_APPEARANCE");
    }
    home
}

#[test]
fn the_pill_follows_the_picked_tab() {
    let _home = home();
    let wait = Duration::from_secs(5);

    // Motion on: the pill starts on the first tab and ends on the one
    // picked, each time.
    let mut app = start(false);
    app.wait_until("the pill on the first tab", wait, |_| true)
        .unwrap();
    assert!(on(&app, 0), "{:?}", spans(&app, 0));
    app.wait_until("the copies on their tabs", wait, copies_on_tabs)
        .unwrap();
    app.press("id:tab-2").unwrap();
    app.wait_until("the pill on Help", wait, |s| {
        let b = |sel: &str| s.layout(sel).unwrap().unwrap().bounds;
        (b("id:tab-pill").origin.x.0 - b("id:tab-2").origin.x.0).abs() < 0.5
    })
    .unwrap();
    assert!(on(&app, 2), "{:?}", spans(&app, 2));
    app.press("id:tab-1").unwrap();
    app.wait_until("the pill on Kernels", wait, |s| {
        let b = |sel: &str| s.layout(sel).unwrap().unwrap().bounds;
        (b("id:tab-pill").origin.x.0 - b("id:tab-1").origin.x.0).abs() < 0.5
    })
    .unwrap();
    assert!(on(&app, 1), "{:?}", spans(&app, 1));
    assert!(copies_on_tabs(app.screen()));
    drop(app);

    // Reduce Motion: the pill is on the new tab at once, in the same frame
    // as the press.
    let mut app = start(true);
    assert!(on(&app, 0), "{:?}", spans(&app, 0));
    app.press("id:tab-2").unwrap();
    app.wait_for_within("id:tab-2", wait).unwrap();
    assert!(on(&app, 2), "at once: {:?}", spans(&app, 2));
    app.wait_until("the copies on their tabs", wait, copies_on_tabs)
        .unwrap();
    drop(app);

    // Tabs rebuilt on each pick, nested in a row of their own: the pill
    // outside them still lands on the picked one.
    let mut app = start_rebuilt();
    assert!(on(&app, 0), "{:?}", spans(&app, 0));
    app.press("id:tab-2").unwrap();
    app.wait_until("the pill on the rebuilt Help", wait, |s| {
        let b = |sel: &str| s.layout(sel).unwrap().unwrap().bounds;
        (b("id:tab-pill").origin.x.0 - b("id:tab-2").origin.x.0).abs() < 0.5
    })
    .unwrap();
    assert!(on(&app, 2), "{:?}", spans(&app, 2));
    // Rebuilt tabs still say where they are: their copies lie on them.
    app.wait_until("the copies on the rebuilt tabs", wait, copies_on_tabs)
        .unwrap();
}
