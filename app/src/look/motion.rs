//! One motion helper (Juanjose, 2026-11-26; `docs/design/look-refresh-plan.md`,
//! idea E and step 17): small and quick, about 0.2 s, on one soft spring.
//! The picked tab's pill slides to the new tab; Sandhill's menus and
//! popups open with a short fade and a slight grow; cards fade and rise;
//! notices slide up; the agent's steps fold and unfold smoothly. Numbers
//! don't count up, nothing loops but a working spinner and the metro map's
//! travelling dot (Juanjose, 2026-12-09, Q1092), menus the Mac
//! draws itself are left alone, and with the Mac's Reduce Motion on
//! everything lands where it ends at once.
//!
//! A failsafe (2026-11-26): whatever becomes of its animation, a view that
//! opens faded, small or offset is fully shown, at full size and in place
//! [`SHOWN_BY_MS`] after it opens (a one-shot timer puts its motion at
//! rest), so a menu can fail to animate but never stay hidden. The steps'
//! content fades in through the same helper; the platform's own fade for
//! what a layout change brings in is not used, since only display frames
//! finish it and nothing can.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use nsh_core::animation::{Easing, KeyframeTiming, MotionChannel, MotionSpec};
use nsh_core::element::{ImageSrc, Motion, Spring, motion, reduce_motion, set_timeout, svg};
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

fn timing(ms: f32) -> KeyframeTiming {
    KeyframeTiming::new(ms).easing(Easing::EaseOut)
}

// ---- The working spinner ------------------------------------------------------

/// The working spinner turns once in this long, at an even speed
/// (Juanjose, 2026-12-07, Q925–Q927, `docs/design/done/running-indicator-plan.md`).
pub const TURN_MS: u128 = 1000;
/// A running time beside a spinner shows after this long while things
/// move, so the many commands that finish in under a second say nothing;
/// with Reduce Motion it shows from the first second.
pub const TIME_AFTER_MS: i64 = 3000;
/// The share of the ring drawn in the full busy colour; the rest is its
/// track.
pub const ARC_SHARE: f32 = 0.25;
/// The track's opacity: the busy colour at 25%.
pub const TRACK_ALPHA: f32 = 0.25;

/// The one clock every spinner turns on: the first time any asked.
fn clock() -> Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    *START.get_or_init(Instant::now)
}

/// Where in its turn a spinner is `elapsed_ms` into the one clock, in
/// degrees clockwise from the top: every spinner shows the same angle at
/// the same moment, whenever it appeared.
pub fn turn_at(elapsed_ms: u128) -> f32 {
    (elapsed_ms % TURN_MS) as f32 * 360.0 / TURN_MS as f32
}

/// The spinner's loop from `from` degrees: a whole turn a second, linear,
/// until the view goes.
pub fn spin(from: f32) -> MotionSpec {
    MotionSpec::new(
        KeyframeTiming::new(TURN_MS as f32)
            .easing(Easing::Linear)
            .infinite(),
    )
    .values(MotionChannel::Rotate, [from, from + 360.0])
}

/// Whether a running time shows `elapsed_ms` in: after
/// [`TIME_AFTER_MS`] while things move (`moving`), at once with Reduce
/// Motion.
pub fn shows_time(elapsed_ms: i64, moving: bool) -> bool {
    !moving || elapsed_ms >= TIME_AFTER_MS
}

/// Whether a run that ended well says how long it took ("took 1m 56s"):
/// only one of [`TIME_AFTER_MS`] or more, the running time's 3 seconds
/// (Juanjose, 2026-12-07, Q932). A failed run always says "failed after
/// 12s", however short.
pub fn shows_took(took_ms: i64) -> bool {
    took_ms >= TIME_AFTER_MS
}

/// A running time in the settled format (`crate::units::duration`), or
/// nothing yet ([`shows_time`]).
pub fn running_time(elapsed_ms: i64, moving: bool) -> Option<String> {
    shows_time(elapsed_ms, moving).then(|| crate::units::duration(elapsed_ms))
}

/// The spinner's ring as SVG, `size` points across: its track in `busy`
/// at [`TRACK_ALPHA`], a quarter of it in full `busy` from the top.
pub fn spinner_svg(size: f32, busy: Hsla) -> String {
    let stroke = (size / 8.0).max(1.25);
    let radius = (size - stroke) / 2.0;
    let c = size / 2.0;
    let rgb = busy.to_rgb();
    let colour = format!(
        "#{:02x}{:02x}{:02x}",
        (rgb.r * 255.0).round() as u8,
        (rgb.g * 255.0).round() as u8,
        (rgb.b * 255.0).round() as u8
    );
    let round = std::f32::consts::TAU * radius;
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{size}\" height=\"{size}\" viewBox=\"0 0 {size} {size}\">\
         <circle cx=\"{c}\" cy=\"{c}\" r=\"{radius}\" fill=\"none\" stroke=\"{colour}\" stroke-opacity=\"{track}\" stroke-width=\"{stroke}\"/>\
         <circle cx=\"{c}\" cy=\"{c}\" r=\"{radius}\" fill=\"none\" stroke=\"{colour}\" stroke-opacity=\"{alpha}\" stroke-width=\"{stroke}\" stroke-linecap=\"round\" stroke-dasharray=\"{arc} {round}\" transform=\"rotate(-90 {c} {c})\"/>\
         </svg>",
        track = TRACK_ALPHA * busy.a,
        alpha = busy.a,
        arc = round * ARC_SHARE,
    )
}

/// The working spinner (Juanjose, 2026-12-07, Q925–Q927): a ring `size`
/// points across (`look::icon_small`, or `look::icon_prompt` in the
/// Console's prompt mark) turning once a second on the one clock, so
/// every spinner on screen moves together; still with Reduce Motion. The
/// one loop the motion rule allows. It stands wherever something is
/// working now, in place of the still busy dot.
pub fn spinner(size: impl Fn() -> f32 + Copy + 'static) -> View {
    let busy = super::palette().busy;
    let ring = view()
        .size(move || px(size()))
        .flex_none()
        .test_id("spinner")
        .child(
            svg(move || {
                let colour = if nsh_core::element::dark() {
                    busy.dark
                } else {
                    busy.light
                };
                ImageSrc::svg_markup(&spinner_svg(size(), colour))
            })
            .size(move || px(size())),
        );
    if !moves() {
        return ring;
    }
    let from = turn_at(clock().elapsed().as_millis());
    let m = motion();
    m.value(MotionChannel::Rotate).set(from);
    drop(m.play(spin(from)));
    ring.bind_motion(&m)
}

// ---- The metro map's travelling dot -------------------------------------------

/// A dot's trip along its stretch into a working station (Juanjose,
/// 2026-12-09, Q1092: the one loop beside the spinner;
/// `docs/design/metro-map-plan.md`).
pub const DOT_TRIP_MS: u128 = 1600;
/// The dot asks for this many frames a second: Sandhill's own share stays
/// under 2% of one core with eight dots (Q1154, phase 0's second cost
/// check: 1.6%).
pub const DOT_FRAMES: f32 = 30.0;
/// Where a dot stands still with Reduce Motion: this share of its trip.
pub const DOT_STILL_AT: f32 = 0.6;
/// The dot's size, in points.
pub const DOT_SIZE: f32 = 7.5;

/// Where in its trip every dot is now, 0 to 1, on the one clock the
/// spinners turn on: a dot drawn again (the page rebuilt by a new state)
/// goes on where it was.
pub fn dot_phase() -> f32 {
    (clock().elapsed().as_millis() % DOT_TRIP_MS) as f32 / DOT_TRIP_MS as f32
}

/// The point `share` (0 to 1) of the way along `points`, which are spread
/// evenly along the stretch.
pub fn along(points: &[(f32, f32)], share: f32) -> (f32, f32) {
    let n = points.len();
    if n < 2 {
        return points.first().copied().unwrap_or_default();
    }
    let at = share.clamp(0.0, 1.0) * (n - 1) as f32;
    let i = (at.floor() as usize).min(n - 2);
    let f = at - i as f32;
    let (a, b) = (points[i], points[i + 1]);
    (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f)
}

/// The keyframes of one trip along `values` (spread evenly along the
/// stretch), starting `phase` of the way in: on to the end, back to the
/// start at once, and on to where it began.
pub fn trip_frames(values: &[f32], phase: f32) -> Vec<nsh_core::animation::Keyframe> {
    use nsh_core::animation::Keyframe;
    let n = values.len();
    if n < 2 {
        return values.iter().map(|v| Keyframe::at(0.0, *v)).collect();
    }
    let value_at = |share: f32| {
        let at = share * (n - 1) as f32;
        let i = (at.floor() as usize).min(n - 2);
        values[i] + (values[i + 1] - values[i]) * (at - i as f32)
    };
    let share = |k: usize| k as f32 / (n - 1) as f32;
    let phase = phase.clamp(0.0, 0.999);
    let mut frames = vec![Keyframe::at(0.0, value_at(phase))];
    frames.extend(
        (0..n)
            .filter(|k| share(*k) > phase)
            .map(|k| Keyframe::at(share(k) - phase, values[k])),
    );
    if phase > 0.0 {
        let back = (1.0 - phase + 0.0005).min(1.0);
        frames.push(Keyframe::at(back, values[0]));
        frames.extend(
            (1..n)
                .filter(|k| share(*k) < phase)
                .map(|k| Keyframe::at(share(k) + 1.0 - phase, values[k])),
        );
        frames.push(Keyframe::at(1.0, value_at(phase)));
    }
    frames
}

/// The travelling dot (Q1092, Q1154): a small ring in the busy colour,
/// white inside, going along `points` (in its layer's points, spread
/// evenly along the stretch) once every [`DOT_TRIP_MS`], on the one clock,
/// asking for [`DOT_FRAMES`] frames a second. With Reduce Motion it stands
/// still [`DOT_STILL_AT`] of the way along.
pub fn travelling_dot(points: &[(f32, f32)]) -> View {
    let p = super::palette();
    let half = DOT_SIZE / 2.0;
    let ring = view()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size(px(DOT_SIZE))
        .rounded_full()
        .bg(p.busy)
        .items_center()
        .justify_center()
        .pointer_events(PointerEvents::None)
        .test_id("metro-dot")
        .child(
            view()
                .size(px(DOT_SIZE - 3.5))
                .rounded_full()
                .bg(AdaptiveColor::rgb(0xFFFFFF, 0xFFFFFF)),
        );
    let m = motion();
    if !moves() {
        let (x, y) = along(points, DOT_STILL_AT);
        m.value(MotionChannel::TranslateX).set(x - half);
        m.value(MotionChannel::TranslateY).set(y - half);
        return ring.bind_motion(&m);
    }
    let xs: Vec<f32> = points.iter().map(|q| q.0 - half).collect();
    let ys: Vec<f32> = points.iter().map(|q| q.1 - half).collect();
    let phase = dot_phase();
    let (x, y) = along(points, phase);
    m.value(MotionChannel::TranslateX).set(x - half);
    m.value(MotionChannel::TranslateY).set(y - half);
    drop(
        m.play(
            MotionSpec::new(
                KeyframeTiming::new(DOT_TRIP_MS as f32)
                    .easing(Easing::Linear)
                    .infinite()
                    .frame_rate(DOT_FRAMES),
            )
            .track(MotionChannel::TranslateX, trip_frames(&xs, phase))
            .track(MotionChannel::TranslateY, trip_frames(&ys, phase)),
        ),
    );
    ring.bind_motion(&m)
}

/// A running time beside a spinner, counting each second in fixed-width
/// digits: `words` of the time since `started_ms` (milliseconds since the
/// epoch, as `crate::workbench::now_ms` and the daemon's events give
/// them), and nothing while [`running_time`] says not yet or nothing
/// runs. Only this text redraws each second.
pub fn time_since(
    started_ms: impl Fn() -> Option<i64> + 'static,
    words: impl Fn(String) -> String + 'static,
) -> Text {
    let tick = signal(0u64);
    set_interval(Duration::from_secs(1), move || tick.update(|t| *t += 1));
    let moving = moves();
    text(move || {
        tick.get();
        started_ms()
            .and_then(|start| running_time(crate::workbench::now_ms() - start, moving))
            .map(&words)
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

/// The entrances, on any view that appears.
pub trait Moves {
    /// A menu or popup: fades in and grows from 96%.
    fn pops_in(self) -> Self;
    /// A card: fades in and rises 4 points.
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
        self.bind_motion(&entrance(pop()))
    }

    fn rises_in(self) -> Self {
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
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        /// The 3-second rule: a running time shows from 3 s while things
        /// move and at once with Reduce Motion, always in the settled
        /// format.
        #[test]
        fn a_running_time_shows_after_three_seconds(
            elapsed in prop_oneof![any::<i64>(), (0..10_000_i64), (2_900..3_100_i64)],
            moving in any::<bool>(),
        ) {
            let shown = running_time(elapsed, moving);
            prop_assert_eq!(shown.is_none(), moving && elapsed < TIME_AFTER_MS);
            if let Some(words) = shown {
                prop_assert_eq!(words, crate::units::duration(elapsed));
            }
            // The same 3 seconds for "took" once a run ended well (Q932),
            // whatever Reduce Motion says: nothing moves then.
            prop_assert_eq!(shows_took(elapsed), elapsed >= TIME_AFTER_MS);
            prop_assert_eq!(shows_took(elapsed), shows_time(elapsed, true));
        }

        /// One clock: two spinners that appear at any two moments show
        /// the same angle at any later moment.
        #[test]
        fn every_spinner_turns_together(
            first in 0..10_000_000_u128,
            second in 0..10_000_000_u128,
            later in 0..10_000_000_u128,
        ) {
            let angle = |appeared: u128| {
                let at = appeared.max(first).max(second) + later;
                let from = turn_at(appeared);
                // How far it has turned since, a whole turn a second.
                let since = ((at - appeared) % TURN_MS) as f32 * 360.0 / TURN_MS as f32;
                (from + since) % 360.0
            };
            let (a, b) = (angle(first), angle(second));
            let apart = (a - b).abs().min(360.0 - (a - b).abs());
            prop_assert!(apart < 0.01, "{a} {b}");
        }
    }

    /// proptest's shrunk case (2026-12-07): a spinner from 2,963,913 ms
    /// and one from 7,765,384 ms agree, counted in whole turns first (the
    /// test's own sum lost the angle in f32 when it didn't).
    #[test]
    fn spinners_far_apart_still_agree() {
        let (first, second) = (7_765_384_u128, 2_963_913_u128);
        let since = ((first - second) % TURN_MS) as f32 * 360.0 / TURN_MS as f32;
        let late = (turn_at(second) + since) % 360.0;
        assert!((late - turn_at(first)).abs() < 0.01, "{late}");
    }

    #[test]
    fn a_turn_a_second_at_an_even_speed() {
        assert_eq!(turn_at(0), 0.0);
        assert_eq!(turn_at(250), 90.0);
        assert_eq!(turn_at(1_000), 0.0);
        assert_eq!(turn_at(12_750), 270.0);
        let spec = spin(90.0);
        assert_eq!(spec.timing.iterations, None, "it loops until the view goes");
        assert_eq!(spec.timing.duration_ms, TURN_MS as f32);
        assert_eq!(spec.timing.easing, Easing::Linear);
        assert!(spec.spring.is_none());
        let frames = &spec.tracks[0].1;
        assert_eq!(spec.tracks[0].0, MotionChannel::Rotate);
        assert_eq!(
            (frames.first().unwrap().value, frames.last().unwrap().value),
            (90.0, 450.0)
        );
    }

    #[test]
    fn the_ring_is_a_faint_track_with_a_quarter_in_full() {
        let ring = spinner_svg(12.0, super::super::hex(0x0891B2));
        assert_eq!(ring.matches("<circle").count(), 2);
        assert!(ring.contains("stroke-opacity=\"0.25\""), "{ring}");
        assert!(ring.contains("stroke-opacity=\"1\""), "{ring}");
        assert!(ring.contains("#0891b2"), "{ring}");
        assert!(ring.contains("width=\"12\""), "{ring}");
    }

    /// About 0.2 s, never past a quarter second, and no bounce.
    #[test]
    fn the_spring_is_quick_and_soft() {
        let s = spring();
        let settle = s.settle_ms();
        assert!((150.0..=250.0).contains(&settle), "{settle}");
        assert!(s.progress(settle * 2.0) <= 1.0 + 1e-3, "no overshoot");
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
