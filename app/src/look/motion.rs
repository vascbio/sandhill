//! One motion helper (Juanjose, 2026-11-26; `docs/design/look-refresh-plan.md`,
//! idea E and step 17): small and quick, about 0.2 s, on one soft spring.
//! The picked tab's pill slides to the new tab; Sandhill's menus and
//! popups open with a short fade and a slight grow; cards fade and rise;
//! notices slide up; the agent's steps fold and unfold smoothly. Numbers
//! don't count up, nothing loops but a working spinner, menus the Mac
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

use std::time::Duration;

use nsh_core::animation::{Easing, KeyframeTiming, MotionChannel, MotionSpec};
use nsh_core::element::{Motion, Spring, motion, reduce_motion, set_timeout};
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

/// Whether things move now: not with the Mac's Reduce Motion (read live).
pub fn moves() -> bool {
    !reduce_motion()
}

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
