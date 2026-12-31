//! Motion (look refresh steps 8 and 17): one raised white plate behind a
//! strip's tabs follows the picked tab, sliding to the next one on
//! KokonutUI's spring (Juanjose, 2026-12-19, Q1496 A with Q1505 A); with
//! the Mac's Reduce Motion it is on the new tab at once; what opens faded
//! or small is at rest by the failsafe's deadline even when its animation
//! never runs; a button's words changing to shorter ones keep its width
//! while the old go, then give it up (Q1504 A); and the one loop, the
//! shimmer over "Working for …" (Juanjose, 2026-12-18, Q1508 B), shows only
//! while the work goes on and things move. On nsh's headless driver, in a
//! home of its own.

use crate::common;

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
            view()
                .test_id(&format!("tab-{i}"))
                .element_ref(&r)
                .on_press(move || picked.set(i))
                .child(dynamic(move || look::pill_tab(label, picked.get() == i))),
        );
    }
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
                        look::pill_tab(label, now == i)
                            .test_id(&format!("tab-{i}"))
                            .element_ref(&ref_of(i))
                            .on_press(move || picked.set(i)),
                    );
                }
                row
            })),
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
    let Some(_home) = home() else { return };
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
                look::motion::shimmering(
                    words,
                    |under| text("Working for 12s").text_color(under).into_element(),
                    look::palette().sidebar,
                )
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
    config.clock = nsh_core::time::Clock::manual(std::time::SystemTime::UNIX_EPOCH);
    let mut app = Headless::start(config).unwrap();
    app.wait_for_within("id:words", Duration::from_secs(5))
        .unwrap();
    app
}

/// Whether the band shows at any moment of the next round of its sweep.
fn shimmers(app: &mut Headless) -> bool {
    let step = Duration::from_millis(50);
    (0..=(look::motion::SHIMMER_MS as u128 / step.as_millis())).any(|_| {
        app.wait(step).unwrap();
        app.screen().matches("id:shimmer").unwrap()
    })
}

/// The one loop (Q1508 B): while the work goes on, a band sweeps over the
/// words, inside their own box (the line is the words' size and clips
/// it); it goes when the work stops, and with Reduce Motion there is none.
/// The band is the words again in slices, each laid where the words are,
/// so only the letters change (Juanjose, 2026-12-19, the AI pane on the
/// column's glass). Since nsh 0.12.0 its test driver shows only what of the
/// band is over the words at the moment, so this looks through a round of
/// the sweep: the waits move the app's clock a frame at a time.
#[test]
fn the_shimmer_shows_only_while_working_and_moving() {
    let Some(_home) = home() else { return };
    let wait = Duration::from_secs(3);
    let mut app = start_working(false);
    app.wait_until("the whole band over the words", wait, |s| {
        s.count("id:line >> id:shimmer >> id:shimmer-words") == Ok(look::motion::SHIMMER_SLICES)
    })
    .unwrap();
    {
        let s = app.screen();
        let b = |sel: &str| s.layout(sel).unwrap().unwrap().bounds;
        let (line, words) = (b("id:line"), b("id:words"));
        assert!(
            (line.size.width.0 - words.size.width.0).abs() < 0.5
                && (line.size.height.0 - words.size.height.0).abs() < 0.5,
            "{line:?} {words:?}"
        );
        // Each slice's words start where the words do, before the band's
        // and their own moves, which cancel.
        for at in 0..look::motion::SHIMMER_SLICES {
            let copy = s
                .layout(&format!("id:shimmer >> id:shimmer-words >> nth={at}"))
                .unwrap()
                .unwrap()
                .bounds;
            assert!(
                (copy.origin.x.0 - words.origin.x.0).abs() < 0.5
                    && (copy.origin.y.0 - words.origin.y.0).abs() < 0.5,
                "{at}: {copy:?} {words:?}"
            );
        }
    }
    assert!(shimmers(&mut app));
    app.press("id:stop").unwrap();
    app.wait_for_gone("id:line", wait).unwrap();
    assert!(!shimmers(&mut app), "after the work stopped");
    assert!(app.screen().matches("id:words").unwrap());
    drop(app);

    let mut app = start_working(true);
    assert!(!shimmers(&mut app), "with Reduce Motion");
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
    config.clock = nsh_core::time::Clock::manual(std::time::SystemTime::UNIX_EPOCH);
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
/// width; with Reduce Motion it takes it at once. The app's clock stands
/// still while the old words go: on a slow Mac they had gone before the box
/// was measured (GitHub's, 2026-12-26).
#[test]
fn shorter_words_keep_the_width_while_the_old_go() {
    let Some(_home) = home() else { return };
    let wait = Duration::from_secs(3);
    let mut app = start_words(false);
    let wide = words_width(app.screen());
    app.pause_clock().unwrap();
    app.press("id:press").unwrap();
    app.wait_for_within("text:Saving…", wait).unwrap();
    let kept = words_width(app.screen());
    assert!((kept - wide).abs() < 0.5, "kept {kept} of {wide}");
    assert!(app.screen().matches("text:Save and Close").unwrap());
    app.resume_clock().unwrap();
    app.wait_until("the words' own width", wait, |s| {
        words_width(s) < wide - 5.0
    })
    .unwrap();
    app.wait_for_gone("text:Save and Close", wait).unwrap();
    drop(app);

    let mut app = start_words(true);
    let wide = words_width(app.screen());
    app.pause_clock().unwrap();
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
    let Some(_home) = home() else { return };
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

/// `None` once the test has run in a process of its own.
fn home() -> Option<tempfile::TempDir> {
    if common::ran_apart() {
        return None;
    }
    let home = tempfile::tempdir().unwrap();
    // SAFETY: this is the only test in the process and the app has not started.
    unsafe {
        std::env::set_var("HOME", home.path());
        std::env::remove_var("SANDHILL_APPEARANCE");
    }
    Some(home)
}

#[test]
fn the_pill_follows_the_picked_tab() {
    let Some(_home) = home() else { return };
    let wait = Duration::from_secs(5);

    // Motion on: the pill starts on the first tab and ends on the one
    // picked, each time.
    let mut app = start(false);
    app.wait_until("the pill on the first tab", wait, |_| true)
        .unwrap();
    assert!(on(&app, 0), "{:?}", spans(&app, 0));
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
    drop(app);

    // Reduce Motion: the pill is on the new tab at once, in the same frame
    // as the press.
    let mut app = start(true);
    assert!(on(&app, 0), "{:?}", spans(&app, 0));
    app.press("id:tab-2").unwrap();
    app.wait_for_within("id:tab-2", wait).unwrap();
    assert!(on(&app, 2), "at once: {:?}", spans(&app, 2));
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
}
