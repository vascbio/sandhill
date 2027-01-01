//! One motion helper (Juanjose, 2026-11-26; `docs/design/look-refresh-plan.md`,
//! idea E and step 17): small and quick, about 0.2 s, on one soft spring.
//! The picked tab's pill slides to the new tab; Sandhill's menus and
//! popups open with a short fade and a slight grow; cards fade and rise;
//! notices slide up; the agent's steps fold and unfold smoothly. Numbers
//! don't count up, nothing loops (Juanjose, 2026-12-13, Q1292–Q1295: the
//! working spinner and the metro map's travelling dot stand still now,
//! `docs/design/static-running-mark-plan.md`), menus the Mac draws itself
//! are left alone, and with the Mac's Reduce Motion on everything lands
//! where it ends at once. What runs shows the still running mark and its
//! time, counted on one clock that ticks once a second ([`spinner`],
//! [`time_since`]). One loop since 2026-12-18 (Juanjose, Q1508 B): the
//! shimmer over the AI pane's "Working for …" while an agent works
//! ([`shimmering`]).
//!
//! A failsafe (2026-11-26): whatever becomes of its animation, a view that
//! opens faded, small or offset is fully shown, at full size and in place
//! [`SHOWN_BY_MS`] after it opens (a one-shot timer puts its motion at
//! rest), so a menu can fail to animate but never stay hidden. The steps'
//! content fades in through the same helper; the platform's own fade for
//! what a layout change brings in is not used, since only display frames
//! finish it and nothing can.

use std::cell::Cell;
use std::time::Duration;

use nsh_core::animation::{Easing, Keyframe, KeyframeTiming, MotionChannel, MotionSpec};
use nsh_core::element::{Motion, Spring, create_root, motion, reduce_motion, set_timeout};
use nsh_core::prelude::*;
use nsh_core::{LayoutAnimation, LayoutCurve, LayoutTransition};

/// About how long a motion lasts; none settles past a quarter second.
pub const DURATION_MS: f32 = 200.0;
/// A menu's or popup's fade in.
pub const POP_MS: f32 = 160.0;
/// What a menu or popup grows from: 96% of its size.
pub const POP_FROM: f32 = 0.96;
/// What changes in place fades across this quickly: the model popup's
/// levels when another model has other levels (Juanjose, 2026-11-27).
pub const SWAP_MS: f32 = 120.0;
/// How far a card rises into place, and a notice slides up.
pub const CARD_RISE: f32 = 4.0;
pub const NOTICE_RISE: f32 = 8.0;
/// The failsafe's deadline: a view that opens faded, small or offset is
/// at rest this long after it opens, whatever becomes of its animation
/// (which settles in about 0.2 s).
pub const SHOWN_BY_MS: u64 = 300;

/// The one soft spring: critically damped (no bounce), settling in about
/// 0.2 s.
pub fn spring() -> Spring {
    Spring::new(140.0)
}

// ---- KokonutUI's timing (Juanjose, 2026-12-18, Q1505 A) -----------------------

/// KokonutUI's house curve, cubic-bezier(0.23, 1, 0.32, 1): a strong ease
/// out, for small controls.
pub const HOUSE: (f32, f32, f32, f32) = (0.23, 1.0, 0.32, 1.0);
/// A press's colour and a box's fill change in 0.15 s.
pub const PRESS_MS: f32 = 150.0;
/// A switch's knob, a tick, a radio's dot, a chevron and a thin bar move
/// in 0.2 s.
pub const CONTROL_MS: f32 = 200.0;
/// A tick going away: 0.1 s.
pub const UNTICK_MS: f32 = 100.0;
/// A menu, popup or card closing: it fades out in 0.1 s (Q1506 A;
/// [`closing_layout`] says why without the plan's shrink to 96%).
pub const CLOSE_MS: f32 = 100.0;
/// How far changing words travel: the old rise this far out, the new rise
/// from this far below.
pub const WORDS_RISE: f32 = 6.0;
/// A to-do ticked off (KokonutUI's, Q1504 A): its disc grows from 90% as it
/// fades in ([`CONTROL_MS`]), its check is uncovered in 0.25 s from 0.08 s
/// on, one ring bursts to twice its size as it fades in 0.55 s, and a line
/// is drawn through its words in 0.3 s.
pub const DISC_FROM: f32 = 0.9;
pub const CHECK_MS: f32 = 250.0;
pub const CHECK_DELAY_MS: f32 = 80.0;
pub const BURST_MS: f32 = 550.0;
pub const BURST_TO: f32 = 2.0;
pub const BURST_FROM_OPACITY: f32 = 0.8;
pub const STRIKE_MS: f32 = 300.0;

/// KokonutUI's house curve as a keyframe easing.
pub fn house() -> Easing {
    let (x1, y1, x2, y2) = HOUSE;
    Easing::Bezier(x1, y1, x2, y2)
}

/// KokonutUI's smooth tab's spring, stiffness 420 and damping 38: a damping
/// ratio of 0.93, so it settles within about 0.05% of its end, with no
/// bounce one can see (Q1505 A): the picked tab's white plate slides on it
/// ([`tab_slide`]).
pub fn tab_spring() -> Spring {
    Spring::from_stiffness(420.0).damping_ratio(38.0 / (2.0 * 420.0_f32.sqrt()))
}

/// Smooth changes of a control's look while things move ([`moves`]), on
/// the house curve: none with Reduce Motion or the check aid's still mode,
/// so the change lands at once.
pub trait Eases: Sized {
    /// Its colours (fill, edge, words) change over `ms`.
    fn eases_colors(self, ms: f32) -> Self;
    /// Its colours, opacity and transform (a knob's slide, a dot's grow)
    /// change over `ms`.
    fn eases(self, ms: f32) -> Self;
    /// Its clip changes over `ms` (a tick uncovered left to right).
    fn eases_clip(self, ms: f32) -> Self;
}

impl Eases for View {
    fn eases_colors(self, ms: f32) -> Self {
        if !moves() {
            return self;
        }
        let (x1, y1, x2, y2) = HOUSE;
        self.transition_colors()
            .duration(ms)
            .ease_bezier(x1, y1, x2, y2)
    }

    fn eases(self, ms: f32) -> Self {
        if !moves() {
            return self;
        }
        let (x1, y1, x2, y2) = HOUSE;
        self.transition().duration(ms).ease_bezier(x1, y1, x2, y2)
    }

    fn eases_clip(self, ms: f32) -> Self {
        if !moves() {
            return self;
        }
        let (x1, y1, x2, y2) = HOUSE;
        self.transition_clip_path()
            .duration(ms)
            .ease_bezier(x1, y1, x2, y2)
    }
}

/// Whether things move now: not with the Mac's Reduce Motion (read live),
/// nor while the check aid pictures it (`reduce-motion on`).
pub fn moves() -> bool {
    !reduce_motion() && !CHECK_STILL.load(std::sync::atomic::Ordering::Relaxed)
}

/// The check aid's stand-in for Reduce Motion, for pictures of what stands
/// still (`reduce-motion on|off` in `src/checks.rs`); off otherwise.
pub static CHECK_STILL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// How the picked tab's pill moves to the new tab (`View::follow`'s
/// transition): on the soft spring, or at once with Reduce Motion.
pub fn slide() -> Option<LayoutTransition> {
    slide_when(moves())
}

/// How the picked tab's raised white plate moves to the new tab: on
/// KokonutUI's spring (Q1505 A; the white plate again since 2026-12-19,
/// Q1496 A), or at once with Reduce Motion or the check aid's still mode.
pub fn tab_slide() -> Option<LayoutTransition> {
    moves().then(|| LayoutTransition::spring(tab_spring()))
}

/// [`slide`] when things move (`moving`).
pub fn slide_when(moving: bool) -> Option<LayoutTransition> {
    moving.then(|| LayoutTransition::spring(spring()))
}

/// A menu's or popup's opening: a short fade and a slight grow on the
/// soft spring.
pub fn pop() -> MotionSpec {
    MotionSpec::new(timing(POP_MS))
        .values(MotionChannel::Opacity, [0.0, 1.0])
        .values(MotionChannel::Scale, [POP_FROM, 1.0])
        .spring(spring())
}

/// A card's opening: it fades and rises into place.
pub fn rise() -> MotionSpec {
    MotionSpec::new(timing(DURATION_MS))
        .values(MotionChannel::Opacity, [0.0, 1.0])
        .values(MotionChannel::TranslateY, [CARD_RISE, 0.0])
        .spring(spring())
}

/// A notice's arrival: it slides up and fades in.
pub fn slide_up() -> MotionSpec {
    MotionSpec::new(timing(DURATION_MS))
        .values(MotionChannel::Opacity, [0.0, 1.0])
        .values(MotionChannel::TranslateY, [NOTICE_RISE, 0.0])
        .spring(spring())
}

/// The steps' content as it unfolds: it fades in.
pub fn fade() -> MotionSpec {
    MotionSpec::new(timing(DURATION_MS))
        .values(MotionChannel::Opacity, [0.0, 1.0])
        .spring(spring())
}

/// What changes in place: it fades in over [`SWAP_MS`], easing out (a
/// fade this short has no spring).
pub fn swap() -> MotionSpec {
    MotionSpec::new(timing(SWAP_MS)).values(MotionChannel::Opacity, [0.0, 1.0])
}

/// A motion where `spec` starts, with the failsafe armed: at rest (fully
/// shown, full size, in place) [`SHOWN_BY_MS`] from now whatever becomes
/// of its animation; the timer goes with the view's owner. Nothing plays
/// yet ([`entrance`] plays it).
pub fn opening(spec: &MotionSpec) -> Motion {
    let m = motion();
    for (channel, start) in spec.start_values() {
        m.value(channel).set(start);
    }
    drop(set_timeout(Duration::from_millis(SHOWN_BY_MS), move || {
        m.stop();
        m.reset();
    }));
    m
}

/// An entrance: from where `spec` starts, played at once (landing at its
/// end with Reduce Motion), and at rest by [`SHOWN_BY_MS`] in any case.
pub fn entrance(spec: MotionSpec) -> Motion {
    let m = opening(&spec);
    drop(m.play(spec));
    m
}

/// A fade-in ([`fade`]) played each time `shown` turns true, for a view
/// kept in place and only hidden in between, which an [`entrance`] would
/// play for once (a picked side tab's name, Juanjose, 2026-12-20: it
/// comes as the plate slides under it). At rest by [`SHOWN_BY_MS`] each
/// time; nothing with Reduce Motion.
pub fn fades_in_when(shown: impl Fn() -> bool + 'static) -> Motion {
    let m = motion();
    let was = Cell::new(untracked(&shown));
    effect(move || {
        let now = shown();
        if now && !was.replace(now) && moves() {
            let spec = fade();
            for (channel, start) in spec.start_values() {
                m.value(channel).set(start);
            }
            drop(m.play(spec));
            drop(set_timeout(Duration::from_millis(SHOWN_BY_MS), move || {
                m.stop();
                m.reset();
            }));
        }
    });
    m
}

fn timing(ms: f32) -> KeyframeTiming {
    KeyframeTiming::new(ms).easing(Easing::EaseOut)
}

// ---- The one loop: the shimmer while an agent works ------------------------------

/// The one loop in Sandhill (Juanjose, 2026-12-18, Q1508 B, chosen knowing
/// that it took Sandhill from about 2.3% to 6% of a core and drew the window
/// 60 times a second for the whole turn): while an agent works, a light
/// band sweeps across the AI pane's "Working for …" words, once every 1.8 s
/// at a steady speed, as KokonutUI's shimmering words do.
pub const SHIMMER_MS: f32 = 1800.0;
/// The band's width, in the words' text size: 70 points at 13 (the trial
/// that was measured).
pub const SHIMMER_BAND: f32 = 70.0 / 13.0;
/// Where the band's left edge sweeps from and to, in the words' text size:
/// 90 points left of the words to 260 right of their start at 13, so it
/// comes in and goes out whole and rests out of sight between sweeps.
pub const SHIMMER_FROM: f32 = -90.0 / 13.0;
pub const SHIMMER_TO: f32 = 260.0 / 13.0;
/// How far the letters fade toward what they lie on in the band's middle:
/// 75%, and none at its ends.
pub const SHIMMER_PEAK: f32 = 0.75;
/// The band's upright slices, each a little more or less faded: 5 points
/// each at 13.
pub const SHIMMER_SLICES: usize = 14;

/// How far slice `at` (from the band's left) fades the letters: the
/// band's even rise to [`SHIMMER_PEAK`] in its middle and fall to none,
/// at the slice's middle.
pub fn shimmer_fade(at: usize) -> f32 {
    let t = (at as f32 + 0.5) / SHIMMER_SLICES as f32;
    SHIMMER_PEAK * (1.0 - (2.0 * t - 1.0).abs())
}

/// One sweep's keyframes for the band's left edge, `from` to `to`, starting
/// at wall-clock time `now_ms`: where the band is is a function of the
/// time, so a view made again (a step arriving) goes on from where the
/// band was, at the same speed. From its place now to `to`, back at once
/// to `from` (out of sight at both), and on to its place now, the round
/// [`SHIMMER_MS`] long, repeated.
pub fn shimmer_frames(now_ms: i64, from: f32, to: f32) -> Vec<Keyframe> {
    let round = SHIMMER_MS as i64;
    let phase = now_ms.rem_euclid(round) as f32 / SHIMMER_MS;
    if phase < 0.001 {
        return vec![Keyframe::at(0.0, from), Keyframe::at(1.0, to)];
    }
    let here = from + phase * (to - from);
    let back = 1.0 - phase;
    vec![
        Keyframe::at(0.0, here),
        Keyframe::at(back, to),
        Keyframe::at(back, from),
        Keyframe::at(1.0, here),
    ]
}

/// `words` with the shimmer over them ([`SHIMMER_MS`]): a band sweeping
/// across them for as long as the view lasts, its loop ending with it, in
/// which the letters fade toward `under`, the colour of what they lie on,
/// most in its middle ([`SHIMMER_PEAK`]). The band is the words again in
/// `under` (`again(under)`, made as `words` are), cut into
/// [`SHIMMER_SLICES`] upright slices each faded a little more or less
/// ([`shimmer_fade`]), and each slice's words moved back as far as the
/// band moves on, so they lie on the letters exactly: only the letters
/// change and nothing is painted between them, as KokonutUI's shimmering
/// words (its gradient clipped to the text). A band of one colour over the
/// words, as it was on the AI pane's plain page, would show on the side
/// column's glass, which has no one colour (Juanjose, 2026-12-19). None
/// while things don't move: Reduce Motion is read live, so turning it on
/// takes the band away at once, and the check aid's still mode applies to
/// what is made after it. The band takes no pointer and VoiceOver passes
/// it by.
pub fn shimmering(
    words: impl IntoElement,
    again: impl Fn(AdaptiveColor) -> AnyElement + 'static,
    under: AdaptiveColor,
) -> View {
    let again: std::rc::Rc<dyn Fn(AdaptiveColor) -> AnyElement> = std::rc::Rc::new(again);
    view()
        .relative()
        .overflow_hidden()
        .child(words)
        .child(when(moves, move || shimmer_band(&*again, under)))
}

fn shimmer_band(again: &dyn Fn(AdaptiveColor) -> AnyElement, under: AdaptiveColor) -> View {
    let size = super::label();
    let frames = shimmer_frames(
        crate::workbench::now_ms(),
        SHIMMER_FROM * size,
        SHIMMER_TO * size,
    );
    let m = motion();
    m.value(MotionChannel::TranslateX).set(frames[0].value);
    drop(
        m.play(
            MotionSpec::new(
                KeyframeTiming::new(SHIMMER_MS)
                    .easing(Easing::Linear)
                    .infinite(),
            )
            .track(MotionChannel::TranslateX, frames),
        ),
    );
    // Each slice's words go back as far as the band goes on.
    let back = m.value(MotionChannel::TranslateX).mul(-1.0);
    let slice = SHIMMER_BAND * size / SHIMMER_SLICES as f32;
    let mut band = view()
        .absolute()
        .top(px(0.0))
        .bottom(px(0.0))
        .left(px(0.0))
        .w(px(SHIMMER_BAND * size))
        .pointer_events(nsh_core::PointerEvents::None)
        .accessibility_elements_hidden(true)
        .test_id("shimmer")
        .bind_motion(&m);
    for at in 0..SHIMMER_SLICES {
        let left = at as f32 * slice;
        band = band.child(
            view()
                .absolute()
                .top(px(0.0))
                .bottom(px(0.0))
                .left(px(left))
                .w(px(slice))
                .overflow_hidden()
                .child(
                    // The words in one line, where the words are.
                    view()
                        .absolute()
                        .top(px(0.0))
                        .left(px(-left))
                        .w(px(SHIMMER_TO * size))
                        .opacity(shimmer_fade(at))
                        .bind_translate_x(&back)
                        .test_id("shimmer-words")
                        .child(again(under)),
                ),
        );
    }
    band
}

// ---- The running mark and its time ----------------------------------------------

/// A running time shows from this far into a run, whatever Reduce Motion
/// says (Juanjose, 2026-12-13, Q1294): the mark alone for the first
/// second, so the many commands that end in under a second show no time,
/// and never a still mark alone for longer.
pub const RUNNING_AFTER_MS: i64 = 1000;
/// A run that ended well says how long it took ("took 1m 56s") only from
/// this long (Juanjose, 2026-12-07, Q932; kept by Q1294). A failed run
/// always says "failed after 12s", however short.
pub const TOOK_AFTER_MS: i64 = 3000;
/// A short wait with no time of its own before (the Signal tab's tracks
/// and figure, Reading what to copy, Explore a Table's working lines)
/// shows how long it has waited from this long: they are usually quick,
/// but a slow server can make them long (Q1294).
pub const WAIT_AFTER_MS: i64 = 3000;

/// Whether a running time shows `elapsed_ms` in: from [`RUNNING_AFTER_MS`].
pub fn shows_time(elapsed_ms: i64) -> bool {
    elapsed_ms >= RUNNING_AFTER_MS
}

/// Whether a run that ended well says how long it took: from
/// [`TOOK_AFTER_MS`].
pub fn shows_took(took_ms: i64) -> bool {
    took_ms >= TOOK_AFTER_MS
}

/// A running time in the settled format (`crate::units::duration`), in
/// whole seconds ([`seconds_counted`]), or nothing yet ([`shows_time`]).
pub fn running_time(elapsed_ms: i64) -> Option<String> {
    shows_time(elapsed_ms).then(|| crate::units::duration(seconds_counted(elapsed_ms)))
}

/// The whole seconds a running time says, `elapsed_ms` cut down to the
/// second: it counts on the clock's whole seconds, and a run starts at any
/// moment, so its tenths would stay the same at every tick ("1.6s, 2.6s")
/// and rounding past 10 seconds would skip one ("9.6s, 11s"). Cut down,
/// it says "1.0s" first and each second once.
pub fn seconds_counted(elapsed_ms: i64) -> i64 {
    elapsed_ms.div_euclid(1000) * 1000
}

/// The running mark (Juanjose, 2026-12-18: "正在运行的青色半圆改成绿色的
/// 空心圆，和上面带钩的已完成图标一样颜色和大小，只不过是空心的，另外用虚线画圆"):
/// the circle of a done or failed step, hollow and dashed (the icon
/// `step.running`), in the done mark's green (`Palette::running`), `size`
/// points across: the done mark's size where one stands beside it
/// (`look::icon` in the Guide's step list, the AI's steps and Jobs,
/// `look::icon_small` in tables and footers), `look::icon_prompt` in the
/// Console's prompt mark, a dot's size where a status dot stood
/// ([`running_dot`]). It never moves (Q1292–Q1295,
/// `docs/design/static-running-mark-plan.md`: it was the busy colour's
/// half-filled circle from 2026-12-13, and the working spinner of
/// 2026-12-07, Q925–Q927, before); the name and the test id `spinner` are
/// kept for its callers. Its sign of life is the time beside it, on the
/// one clock ([`time_since`]).
pub fn spinner(size: impl Fn() -> f32 + Copy + 'static) -> View {
    view()
        .size(move || px(size()))
        .flex_none()
        .test_id("spinner")
        .child(crate::icons::icon(
            "step.running",
            size,
            super::palette().running,
        ))
}

/// The running mark where a status dot stands (`look::BUSY_DOT`, or
/// `size` where the dot is smaller): a session starting, a device
/// connecting, a kernel or an agent at work, where a cyan dot was (Juanjose,
/// 2026-12-18: "其它地方用青色的运行图标也都改了"). A green dot beside it
/// means ready, so it stays hollow and dashed.
pub fn running_dot(size: f32) -> View {
    spinner(move || size).test_id("running-dot")
}

/// The one clock every running time counts on (Q1294): one timer for the
/// app, ticking at each whole second of the wall clock while anything
/// shown reads it, so every time on screen changes at the same moment and
/// the window draws once a second; nothing ticks while no time shows.
struct Clock {
    /// The wall clock's whole second at the last tick, in milliseconds
    /// since the epoch.
    second: Signal<i64>,
    /// When the timer last started: what a time read before its first tick
    /// counts to.
    started: Cell<i64>,
    /// The bindings that read the clock the last time they ran.
    readers: Cell<usize>,
    /// Whether the timer runs.
    ticking: Cell<bool>,
    /// The timer's owner, which lives as long as the app.
    owner: Owner,
}

thread_local! {
    static CLOCK: Clock = Clock {
        second: Owner::detached().run(|| signal(0)),
        started: Cell::new(0),
        readers: Cell::new(0),
        ticking: Cell::new(false),
        owner: create_root(|| ()).0,
    };
}

/// The one clock's time, in milliseconds since the epoch: the wall
/// clock's whole second at its last tick (or when it started, before its
/// first). Read in a binding, that binding draws again at the next tick,
/// and the clock ticks while any binding that read it in its last run
/// lives.
pub fn second() -> i64 {
    CLOCK.with(|c| {
        if Owner::current() != Owner::detached() {
            c.readers.set(c.readers.get() + 1);
            cleanup(|| CLOCK.with(|c| c.readers.set(c.readers.get().saturating_sub(1))));
            if !c.ticking.replace(true) {
                c.started.set(crate::workbench::now_ms());
                let second = c.second;
                c.owner.run(|| drop(spawn(tick(second))));
            }
        }
        c.second.get().max(c.started.get())
    })
}

/// How many bindings read the clock the last time they ran (for tests).
pub fn clock_readers() -> usize {
    CLOCK.with(|c| c.readers.get())
}

/// Whether the clock's timer runs (for tests).
pub fn clock_ticking() -> bool {
    CLOCK.with(|c| c.ticking.get())
}

/// The clock's timer: at each whole second of the wall clock, its time,
/// until a tick finds no binding reading it.
async fn tick(second: Signal<i64>) {
    loop {
        let now = crate::workbench::now_ms();
        timer(Duration::from_millis(next_tick_in(now))).await;
        if CLOCK.with(|c| c.readers.get()) == 0 {
            CLOCK.with(|c| c.ticking.set(false));
            return;
        }
        second.set(whole_second(crate::workbench::now_ms()));
    }
}

/// How long from `now_ms` to the wall clock's next whole second.
pub fn next_tick_in(now_ms: i64) -> u64 {
    (1000 - now_ms.rem_euclid(1000)) as u64
}

/// The whole second nearest `now_ms`: a tick a little late still counts
/// the second it was for, so a time never skips or repeats a second.
pub fn whole_second(now_ms: i64) -> i64 {
    (now_ms + 500).div_euclid(1000) * 1000
}

/// What a time that began at `started_ms` says at `at_ms` on the clock,
/// shown from `after_ms`: `words` of its time in the settled format, or
/// nothing.
pub fn time_words(
    started_ms: i64,
    at_ms: i64,
    after_ms: i64,
    words: impl Fn(String) -> String,
) -> Option<String> {
    let elapsed = at_ms - started_ms;
    (elapsed >= after_ms).then(|| words(crate::units::duration(seconds_counted(elapsed))))
}

/// A running time beside the running mark, counting each second on the one
/// clock in fixed-width digits: `words` of the time since `started_ms`
/// (milliseconds since the epoch, as `crate::workbench::now_ms` and the
/// daemon's events give them), from 1 second ([`RUNNING_AFTER_MS`]), and
/// nothing while nothing runs. Only this text draws again, at each tick.
pub fn time_since(
    started_ms: impl Fn() -> Option<i64> + 'static,
    words: impl Fn(String) -> String + 'static,
) -> Text {
    time_after(RUNNING_AFTER_MS, started_ms, words)
}

/// [`time_since`] for a short wait: from 3 seconds ([`WAIT_AFTER_MS`]).
pub fn wait_time_since(
    started_ms: impl Fn() -> Option<i64> + 'static,
    words: impl Fn(String) -> String + 'static,
) -> Text {
    time_after(WAIT_AFTER_MS, started_ms, words)
}

/// When `busy` last became true, while it stays true (else nothing): the
/// start of a wait for [`wait_time_since`], kept while the view that
/// shows the wait is drawn again for other reasons.
pub fn since_when(busy: impl Fn() -> bool + 'static) -> Signal<Option<i64>> {
    let since = signal(None);
    effect(move || {
        let now = busy();
        let was = since.get_untracked();
        if now && was.is_none() {
            since.set(Some(crate::workbench::now_ms()));
        } else if !now && was.is_some() {
            since.set(None);
        }
    });
    since
}

fn time_after(
    after_ms: i64,
    started_ms: impl Fn() -> Option<i64> + 'static,
    words: impl Fn(String) -> String + 'static,
) -> Text {
    // A time drawn between two ticks counts to when it appeared.
    let born = crate::workbench::now_ms();
    text(move || {
        started_ms()
            .and_then(|start| time_words(start, second().max(born), after_ms, &words))
            .unwrap_or_default()
    })
    .tabular_nums()
    .number_of_lines(1)
    .flex_shrink_0()
}

/// The layout change about to happen (the steps folding or unfolding) moves
/// there smoothly: frames on the soft spring and what goes fading out.
/// What comes in fades in by itself ([`Moves::fades_in`], with the
/// failsafe), not by the platform's fade, which only display frames
/// finish. Nothing with Reduce Motion.
pub fn smoothly() {
    if let Some(animation) = smooth_layout(moves()) {
        nsh_core::element::animate_layout(animation);
    }
}

/// [`smoothly`]'s animation when things move (`moving`).
pub fn smooth_layout(moving: bool) -> Option<LayoutAnimation> {
    moving.then(|| LayoutAnimation {
        create: None,
        update: Some(LayoutTransition::spring(spring())),
        delete: Some(LayoutTransition::new(LayoutCurve::EaseOut, POP_MS)),
    })
}

/// How long after a view is made its change may start: about a frame, the
/// app's next turn, by when its first look has reached the window.
pub const FIRST_DRAWN_MS: u64 = 16;

/// A signal that turns true just after what is made now is first drawn
/// ([`FIRST_DRAWN_MS`]): for a change that must start from how it was first
/// drawn (a rebuilt bar's clip moving on from where it stood, a check
/// uncovered), which asked at once would only be drawn as it ends. Its
/// timer goes with the current owner.
pub fn after_first_draw() -> Signal<bool> {
    let drawn = signal(false);
    drop(set_timeout(
        Duration::from_millis(FIRST_DRAWN_MS),
        move || drawn.set(true),
    ));
    drawn
}

/// A menu, popup or card closing (Juanjose, 2026-12-18, Q1506 A): what
/// the commit removes fades out over [`CLOSE_MS`], speeding up as it goes,
/// drawn by the platform but taking no pointer, and gone from the app at
/// once (so no click lands on a menu on its way out, and the screen tests
/// see it gone as before). nsh 0.12.0's removal fades or shrinks to
/// nothing, one or the other, so it fades without the plan's shrink to
/// 96%. Nothing when things don't move.
pub fn closing_layout(moving: bool) -> Option<LayoutAnimation> {
    moving.then(|| LayoutAnimation {
        create: None,
        update: None,
        delete: Some(LayoutTransition::new(LayoutCurve::EaseIn, CLOSE_MS)),
    })
}

/// What is being made now (a menu, popup or card, by its entrance) fades
/// out when it goes ([`closing_layout`]), asked as its owner goes. The
/// commit's other removals fade with it, and a fold's spring asked in the
/// same commit gives way to it: frames there change at once.
fn fades_out_when_gone() {
    cleanup(|| {
        if let Some(animation) = closing_layout(moves()) {
            nsh_core::element::animate_layout(animation);
        }
    });
}

/// The entrances, on any view that appears.
pub trait Moves {
    /// A menu or popup: fades in and grows from 96%, and fades out as it
    /// goes.
    fn pops_in(self) -> Self;
    /// A card: fades in and rises 4 points, and fades out as it goes.
    fn rises_in(self) -> Self;
    /// A notice: fades in and slides up 8 points.
    fn slides_up(self) -> Self;
    /// The steps' content as it unfolds: fades in.
    fn fades_in(self) -> Self;
    /// What changes in place (the model popup's levels): fades across.
    fn fades_across(self) -> Self;
}

impl Moves for View {
    fn pops_in(self) -> Self {
        fades_out_when_gone();
        self.bind_motion(&entrance(pop()))
    }

    fn rises_in(self) -> Self {
        fades_out_when_gone();
        self.bind_motion(&entrance(rise()))
    }

    fn slides_up(self) -> Self {
        self.bind_motion(&entrance(slide_up()))
    }

    fn fades_in(self) -> Self {
        self.bind_motion(&entrance(fade()))
    }

    fn fades_across(self) -> Self {
        self.bind_motion(&entrance(swap()))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use nsh_core::animation::{AnimationOp, Composite};
    use proptest::prelude::*;

    proptest! {
        /// The 1-second rule (Q1294): a running time shows from 1 s,
        /// whatever Reduce Motion says, always in the settled format;
        /// "took" keeps Q932's 3 seconds, and a short wait's time its 3.
        #[test]
        fn a_running_time_shows_from_one_second(
            elapsed in prop_oneof![any::<i64>(), (0..10_000_i64), (900..1_100_i64), (2_900..3_100_i64)],
            started in 0..2_000_000_000_000_i64,
        ) {
            let shown = running_time(elapsed);
            prop_assert_eq!(shown.is_none(), elapsed < RUNNING_AFTER_MS);
            if let Some(words) = &shown {
                prop_assert_eq!(words, &crate::units::duration(seconds_counted(elapsed)));
            }
            prop_assert_eq!(shows_took(elapsed), elapsed >= TOOK_AFTER_MS);
            // The words a time on the clock says: the same rule, at any
            // start.
            let at = started.saturating_add(elapsed);
            let span = at - started;
            let said = time_words(started, at, RUNNING_AFTER_MS, |t| format!("running {t}"));
            prop_assert_eq!(said, running_time(span).map(|t| format!("running {t}")));
            let waited = time_words(started, at, WAIT_AFTER_MS, |t| t);
            prop_assert_eq!(waited.is_some(), span >= WAIT_AFTER_MS);
        }

        /// One clock: a tick up to 0.4 s late still counts its own whole
        /// second, and whatever moment a time began, the words it shows say
        /// exactly one second more at each tick ("9.0s", "10s", "11s"),
        /// "1.0s" first: no second is skipped or said twice.
        #[test]
        fn a_time_says_one_second_more_at_each_tick(
            started in 0..2_000_000_000_000_i64,
            ticks in 1_i64..3_500,
            late in 0_i64..400,
            later in 0_i64..400,
        ) {
            let tick = (started.div_euclid(1000) + ticks) * 1000;
            let at = whole_second(tick + late);
            let next = whole_second(tick + 1000 + later);
            prop_assert_eq!(at, tick);
            prop_assert_eq!(next - at, 1000);
            let said = |at: i64| time_words(started, at, RUNNING_AFTER_MS, |t| t);
            match (said(at), said(next)) {
                (Some(a), Some(b)) => prop_assert_eq!(seconds_in(&b), seconds_in(&a) + 1, "{} then {}", a, b),
                (None, Some(b)) => prop_assert_eq!(b, "1.0s"),
                (None, None) => prop_assert!(next - started < RUNNING_AFTER_MS),
                (Some(a), None) => prop_assert!(false, "{} went", a),
            }
        }

        /// The timer waits for the wall clock's next whole second.
        #[test]
        fn the_clock_ticks_on_whole_seconds(now in 0..2_000_000_000_000_i64) {
            let wait = next_tick_in(now);
            prop_assert!((1..=1000).contains(&wait));
            prop_assert_eq!((now + wait as i64) % 1000, 0);
        }
    }

    /// The whole seconds a time's words say: "9.0s", "41s", "1m 05s".
    fn seconds_in(words: &str) -> i64 {
        let words = words.strip_suffix('s').expect("seconds");
        match words.split_once("m ") {
            Some((m, s)) => m.parse::<i64>().unwrap() * 60 + s.parse::<i64>().unwrap(),
            None => words.parse::<f64>().unwrap() as i64,
        }
    }

    /// The seconds' words around 10 seconds, where the settled format
    /// changes from tenths to whole seconds: a time begun 0.6 s into a
    /// second said "9.6s" and then "11s" before it counted whole seconds.
    #[test]
    fn a_time_says_ten_seconds_on_its_way_to_eleven() {
        let started = 1_000_600;
        let said: Vec<String> = (10..=13)
            .filter_map(|s| time_words(started, 1_000_000 + s * 1000, RUNNING_AFTER_MS, |t| t))
            .collect();
        assert_eq!(said, ["9.0s", "10s", "11s", "12s"]);
    }

    fn forever(c: &Composite) -> bool {
        match c {
            Composite::Loop {
                iterations: None, ..
            } => true,
            Composite::Loop { child, .. } => forever(child),
            Composite::Sequence(all) | Composite::Parallel { children: all, .. } => {
                all.iter().any(forever)
            }
            _ => false,
        }
    }

    /// Whether `batch` starts a motion that never ends (a loop with no
    /// end): what made the window draw at the screen's rate for as long as
    /// a spinner or a travelling dot showed.
    pub(crate) fn starts_a_loop(batch: &nsh_core::MountBatch) -> bool {
        batch.items.iter().any(|item| {
            matches!(
                item,
                nsh_core::MountItem::Animation(AnimationOp::StartComposite { spec, .. })
                    if forever(spec)
            )
        })
    }

    /// Whether `batch` starts a motion with an end: something comes in.
    pub(crate) fn starts_an_entrance(batch: &nsh_core::MountBatch) -> bool {
        batch.items.iter().any(|item| match item {
            nsh_core::MountItem::Animation(AnimationOp::Start { .. }) => true,
            nsh_core::MountItem::Animation(AnimationOp::StartComposite { spec, .. }) => {
                !forever(spec)
            }
            _ => false,
        })
    }

    /// The views that stood in `app` before `act` and went during it, by
    /// their ids. A closing menu's fade takes along all that goes with it
    /// ([`closing_layout`]), so opening and closing one may take none.
    pub(crate) fn gone_during(
        app: &mut nsh_testing::Headless,
        act: impl FnOnce(&mut nsh_testing::Headless),
    ) -> Vec<nsh_core::NodeId> {
        use std::sync::{Arc, Mutex};
        let seen = Arc::new(Mutex::new((std::collections::HashSet::new(), Vec::new())));
        let noted = seen.clone();
        app.observe(move |_, batch| {
            let (made, gone) = &mut *noted.lock().unwrap();
            for item in &batch.items {
                match item {
                    nsh_core::MountItem::Create { id, .. } => {
                        made.insert(*id);
                    }
                    nsh_core::MountItem::Delete { id } if !made.contains(id) => gone.push(*id),
                    _ => {}
                }
            }
        });
        act(app);
        std::mem::take(&mut seen.lock().unwrap().1)
    }

    /// What a test's window shows once "show" is pressed, so the batches
    /// that draw it are watched from the first ([`watched`]).
    static CASE: std::sync::Mutex<Option<fn() -> View>> = std::sync::Mutex::new(None);
    /// The tests take turns: one case at a time.
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[component]
    fn Gated() -> impl IntoElement {
        let make = CASE.lock().unwrap().take().expect("a case");
        let on = signal(false);
        let said = signal(String::new());
        view()
            .size_full()
            .child(
                view()
                    .test_id("show")
                    .on_press(move || on.set(!on.get_untracked()))
                    .child(text("Show")),
            )
            .child(
                view()
                    .test_id("ask")
                    .on_press(move || {
                        said.set(format!(
                            "readers {} ticking {}",
                            clock_readers(),
                            clock_ticking()
                        ))
                    })
                    .child(text("Ask")),
            )
            .child(text(move || said.get()).test_id("said"))
            .child(dynamic(move || on.get().then(make)))
    }

    /// `make`'s view shown in a window of its own (with the Mac's Reduce
    /// Motion `reduce_motion`), every batch watched for a loop from before
    /// it shows: the app, and whether any batch started one.
    pub(crate) fn watched(
        make: fn() -> View,
        reduce_motion: bool,
    ) -> (
        nsh_testing::Headless,
        std::sync::Arc<std::sync::atomic::AtomicBool>,
        std::sync::MutexGuard<'static, ()>,
    ) {
        let turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        *CASE.lock().unwrap() = Some(make);
        let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Gated>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.environment.reduce_motion = reduce_motion;
        config.viewport = nsh_core::geometry::size(px(1100.0), px(700.0));
        let mut app = nsh_testing::Headless::start(config).unwrap();
        let looped = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let seen = looped.clone();
        app.observe(move |_, batch| {
            if starts_a_loop(batch) {
                seen.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        });
        app.wait_for_within("id:show", Duration::from_secs(10))
            .unwrap();
        app.press("id:show").unwrap();
        (app, looped, turn)
    }

    /// The control: a view that turns as the working spinner did is seen
    /// starting a loop, so the tests that find none see what they look for.
    #[test]
    fn a_turning_view_is_seen_looping() {
        let (mut app, looped, _turn) = watched(
            || {
                let m = motion();
                drop(
                    m.play(
                        MotionSpec::new(
                            KeyframeTiming::new(1000.0)
                                .easing(Easing::Linear)
                                .infinite(),
                        )
                        .values(MotionChannel::Rotate, [0.0, 360.0]),
                    ),
                );
                view().size(px(12.0)).test_id("turning").bind_motion(&m)
            },
            false,
        );
        app.wait_for_within("id:turning", Duration::from_secs(10))
            .unwrap();
        app.wait(Duration::from_millis(300)).unwrap();
        assert!(looped.load(std::sync::atomic::Ordering::SeqCst));
    }

    /// A running time and its mark: still, the time counting once a second
    /// on the one clock (one commit a tick), and the clock stops once no
    /// time shows (Q1294).
    #[test]
    fn a_running_time_draws_once_a_second_and_its_clock_stops() {
        for reduce_motion in [false, true] {
            let (mut app, looped, _turn) = watched(
                || {
                    let started = crate::workbench::now_ms() - 12_000;
                    view()
                        .flex_row()
                        .child(spinner(super::super::icon_small))
                        .child(
                            time_since(move || Some(started), |t| format!("running {t}"))
                                .test_id("time"),
                        )
                },
                reduce_motion,
            );
            app.wait_for_within("id:time", Duration::from_secs(10))
                .unwrap();
            app.wait_for_within("text:/^running 1[23]s$/", Duration::from_secs(10))
                .unwrap();
            assert!(app.screen().matches("id:spinner").unwrap());
            let seconds = |app: &nsh_testing::Headless| {
                app.screen().texts().iter().find_map(|t| {
                    t.strip_prefix("running ")?
                        .strip_suffix('s')?
                        .parse::<i64>()
                        .ok()
                })
            };
            let (first, before) = (seconds(&app), app.work_counts().unwrap().commits);
            app.wait(Duration::from_millis(3_200)).unwrap();
            let ticks = app.work_counts().unwrap().commits - before;
            let then = seconds(&app);
            // About three ticks, each a second more, whatever the load.
            assert!((2..=6).contains(&ticks), "{ticks} commits in 3.2 s");
            let counted = then.zip(first).map(|(b, a)| b - a);
            assert!(
                counted.is_some_and(|n| (2..=4).contains(&n)),
                "{first:?} then {then:?}"
            );
            app.press("id:ask").unwrap();
            app.wait_for_within("text:readers 1 ticking true", Duration::from_secs(5))
                .unwrap();
            // Gone: no binding reads the clock, and the next tick stops it.
            app.press("id:show").unwrap();
            app.wait_for_gone("id:time", Duration::from_secs(5))
                .unwrap();
            app.wait(Duration::from_millis(1_600)).unwrap();
            let before = app.work_counts().unwrap().commits;
            app.wait(Duration::from_millis(2_000)).unwrap();
            assert_eq!(app.work_counts().unwrap().commits, before, "nothing draws");
            app.press("id:ask").unwrap();
            app.wait_for_within("text:readers 0 ticking false", Duration::from_secs(5))
                .unwrap();
            assert!(!looped.load(std::sync::atomic::Ordering::SeqCst));
        }
    }

    /// About 0.2 s, never past a quarter second, and no bounce.
    #[test]
    fn the_spring_is_quick_and_soft() {
        let s = spring();
        let settle = s.settle_ms();
        assert!((150.0..=250.0).contains(&settle), "{settle}");
        assert!(s.progress(settle * 2.0) <= 1.0 + 1e-3, "no overshoot");
    }

    /// The shimmer's band goes on from where it was whenever its view is
    /// made again (Q1508 B): at any moment its keyframes start where the
    /// sweep is then, keep the one steady speed, and end where they start,
    /// so the loop never jumps but out of sight.
    #[test]
    fn the_shimmer_goes_on_from_where_it_was() {
        let (from, to) = (SHIMMER_FROM * 13.0, SHIMMER_TO * 13.0);
        let speed = (to - from) / SHIMMER_MS;
        for now in [0_i64, 1, 450, 900, 1799, 1800, 1_734_000_123_456, -5] {
            let frames = shimmer_frames(now, from, to);
            let phase = now.rem_euclid(SHIMMER_MS as i64) as f32 / SHIMMER_MS;
            let first = frames.first().unwrap();
            let last = frames.last().unwrap();
            assert_eq!(first.offset, Some(0.0), "{now}");
            assert_eq!(last.offset, Some(1.0), "{now}");
            assert!(
                (first.value - (from + phase * (to - from))).abs() < 0.5,
                "{now}"
            );
            // Each moving stretch at the one speed; the one jump, from the
            // far end back to the start, out of sight.
            for pair in frames.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let span = (b.offset.unwrap() - a.offset.unwrap()) * SHIMMER_MS;
                if span > 0.0 {
                    assert!(((b.value - a.value) / span - speed).abs() < 1e-3, "{now}");
                } else {
                    assert_eq!((a.value, b.value), (to, from), "{now}");
                }
            }
            if frames.len() == 4 {
                assert_eq!(first.value, last.value, "{now}");
            }
        }
    }

    /// The band's slices fade the letters as its gradient did (Juanjose,
    /// 2026-12-19): an even rise to the middle and fall, the same on both
    /// sides, nearly none at the ends, never past the peak, and no step
    /// between slices more than a seventh of the peak's fade.
    #[test]
    fn the_shimmer_slices_rise_and_fall_evenly() {
        let fades: Vec<f32> = (0..SHIMMER_SLICES).map(shimmer_fade).collect();
        for (at, &fade) in fades.iter().enumerate() {
            assert!((fade - fades[SHIMMER_SLICES - 1 - at]).abs() < 1e-6, "{at}");
            assert!((0.0..=SHIMMER_PEAK).contains(&fade), "{at}: {fade}");
        }
        assert!(fades[0] < 0.1 * SHIMMER_PEAK, "{}", fades[0]);
        assert!(fades[SHIMMER_SLICES / 2] > 0.9 * SHIMMER_PEAK);
        for pair in fades.windows(2) {
            assert!(
                (pair[1] - pair[0]).abs() <= SHIMMER_PEAK / 7.0 + 1e-6,
                "{pair:?}"
            );
        }
        assert!((SHIMMER_BAND * 13.0 / SHIMMER_SLICES as f32 - 5.0).abs() < 1e-4);
    }

    /// With Reduce Motion nothing moves: no slide, no layout animation.
    #[test]
    fn reduce_motion_gives_the_end_at_once() {
        assert!(slide_when(false).is_none());
        assert!(smooth_layout(false).is_none());
        let slide = slide_when(true).unwrap();
        assert!(slide.run_ms() <= 250.0, "{}", slide.run_ms());
        let layout = smooth_layout(true).unwrap();
        assert!(layout.update.is_some() && layout.delete.is_some());
        // A menu, popup or card closing fades what goes in 0.1 s and moves
        // nothing else (Q1506 A).
        assert!(closing_layout(false).is_none());
        let closing = closing_layout(true).unwrap();
        assert!(closing.create.is_none() && closing.update.is_none());
        let gone = closing.delete.unwrap();
        assert_eq!(gone.duration_ms, CLOSE_MS);
        assert_eq!(gone.property, nsh_core::LayoutProperty::Opacity);
        // Nothing comes in by the platform's fade, which only display
        // frames finish: what unfolds fades in with the failsafe.
        assert!(layout.create.is_none());
    }

    /// The entrances start where the plan's values say and end at rest.
    #[test]
    fn entrances_start_small_and_end_at_rest() {
        let ends = |spec: &MotionSpec, channel: MotionChannel| {
            let frames = &spec.tracks.iter().find(|(c, _)| *c == channel).unwrap().1;
            (frames.first().unwrap().value, frames.last().unwrap().value)
        };
        assert_eq!(ends(&pop(), MotionChannel::Scale), (POP_FROM, 1.0));
        assert_eq!(ends(&pop(), MotionChannel::Opacity), (0.0, 1.0));
        assert_eq!(ends(&rise(), MotionChannel::TranslateY), (CARD_RISE, 0.0));
        assert_eq!(
            ends(&slide_up(), MotionChannel::TranslateY),
            (NOTICE_RISE, 0.0)
        );
        assert_eq!(ends(&fade(), MotionChannel::Opacity), (0.0, 1.0));
        assert_eq!(ends(&swap(), MotionChannel::Opacity), (0.0, 1.0));
        // Quicker than the failsafe's deadline, on no spring.
        assert!(swap().spring.is_none());
        assert!(SWAP_MS < SHOWN_BY_MS as f32);
    }

    /// The running mark (Juanjose, 2026-12-18) is the done mark's green and,
    /// at the done mark's size, the same size; at a status dot's size it
    /// stands in the dot's room, and still nothing loops.
    #[test]
    fn the_running_mark_is_the_done_marks_green_and_size() {
        let p = super::super::palette();
        assert_eq!((p.running.light, p.running.dark), (p.ok.light, p.ok.dark));
        let (mut app, looped, _turn) = watched(
            || {
                let p = super::super::palette();
                view()
                    .flex_row()
                    .items_start()
                    .child(view().test_id("done").child(crate::icons::icon(
                        "step.done",
                        super::super::icon,
                        p.ok,
                    )))
                    .child(view().test_id("step").child(spinner(super::super::icon)))
                    .child(running_dot(super::super::BUSY_DOT))
            },
            false,
        );
        app.wait_for_within("id:running-dot", Duration::from_secs(10))
            .unwrap();
        let bounds = |id: &str| app.screen().layout(id).unwrap().unwrap().bounds;
        let done = bounds("id:done");
        assert_eq!(bounds("id:step >> id:spinner").size, done.size, "{done:?}");
        assert_eq!(
            done.size,
            nsh_core::geometry::size(px(super::super::icon()), px(super::super::icon()))
        );
        assert_eq!(
            bounds("id:running-dot").size,
            nsh_core::geometry::size(px(super::super::BUSY_DOT), px(super::super::BUSY_DOT))
        );
        app.wait(Duration::from_millis(300)).unwrap();
        assert!(!looped.load(std::sync::atomic::Ordering::SeqCst));
    }

    /// The failsafe's deadline comes after the spring settles, and soon:
    /// an animation that runs is never cut short, one that doesn't is
    /// over within a third of a second.
    #[test]
    fn the_failsafe_comes_after_the_spring() {
        let settle = spring().settle_ms();
        let deadline = Duration::from_millis(SHOWN_BY_MS).as_secs_f32() * 1000.0;
        assert!(
            deadline > settle && deadline <= 300.0,
            "{settle} {deadline}"
        );
    }
}
