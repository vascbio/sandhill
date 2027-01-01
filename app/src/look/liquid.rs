//! Liquid Glass (Juanjose, 2026-12-31, Q1727–Q1730;
//! `docs/design/liquid-glass-plan.md`): Apple's own glass, an
//! `NSGlassEffectView`, in Sandhill's colours. Everything on it is asked for
//! here, so no page draws glass of its own.
//!
//! macOS 26 brought it. On a Mac without it, and with General's Glass off,
//! [`on`] is false, nothing here draws, and Sandhill looks as it did before.
//!
//! No glass lies on glass: what stands on a sheet is a see-through wash
//! ([`washed`]).
//!
//! **How deep a tint is** is set by its grey words, not by eye. macOS mixes a
//! tint its own way (measured on macOS 27.3, 2026-12-31): in Light, clear
//! glass is #999999 over a black desktop and white over a white one, and a
//! tint only makes it lighter; in Dark it is #9F9F9F over a white desktop,
//! and a tint only makes it darker. The tests below hold every tint, at its
//! default and at its clearest, to the contrast that comes of it.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use nsh_core::GlassEffect;
use nsh_core::element::StyleRefinement;
use nsh_core::prelude::*;

use super::{both, both_a, clear, palette};
pub use crate::settings::Sheet;
use crate::settings::{SEE_THROUGH_DEFAULT, SEE_THROUGH_MOST, SheetGlass};
pub use parts::{
    Part, bared, button, code_block, field, field_fill, floating, group, inset, main_action,
    on_glass, plate, pointed, rail, round, skin,
};

pub mod parts;

// ---- Whether there is any ------------------------------------------------

/// Set by the app itself as it starts (`crate::run`). A test's app has no
/// Liquid Glass unless the test asks for it, so none depends on the Mac it
/// runs on.
static ASK_THE_MAC: AtomicBool = AtomicBool::new(false);

/// The app is the real one: it may use what this Mac has.
pub fn ask_the_mac() {
    ASK_THE_MAC.store(true, Ordering::Relaxed);
}

/// Whether this Mac has Liquid Glass. A check can say so instead:
/// `SANDHILL_LIQUID=0` is a Mac without it. macOS is asked for the glass
/// itself and not for its version, as nsh does before drawing one.
pub fn here() -> bool {
    static HERE: OnceLock<bool> = OnceLock::new();
    *HERE.get_or_init(|| match std::env::var("SANDHILL_LIQUID").as_deref() {
        Ok("0" | "off") => false,
        Ok(_) => true,
        Err(_) => {
            ASK_THE_MAC.load(Ordering::Relaxed)
                && objc2::runtime::AnyClass::get(c"NSGlassEffectView").is_some()
        }
    })
}

/// Whether Sandhill draws on Liquid Glass now: this Mac has it and General's
/// Glass is on (tracked).
pub fn on() -> bool {
    here() && super::glass_on()
}

// ---- The window in use ---------------------------------------------------

/// Whether the window a view is in is the one in use.
#[derive(Clone, Copy)]
struct InFront(Memo<bool>);

/// Tells what is drawn below whether its window is the one in use. Called at
/// each window's root.
pub fn follow_window(this: Option<nsh_core::element::desktop::WindowRef>) {
    provide_context(InFront(computed(move || {
        this.as_ref()
            .and_then(|w| w.state())
            .is_none_or(|s| s.focused)
    })));
}

/// Whether the window that is being built is in use, to be read later
/// (tracked); it is while nobody has said ([`follow_window`]).
pub fn in_front() -> impl Fn() -> bool + Copy + 'static {
    let window = use_context::<InFront>();
    move || window.is_none_or(|w| w.0.get())
}

// ---- Tints ---------------------------------------------------------------

/// A colour laid into the glass, and how much of it for Light and for Dark:
/// at the slider's mark, and at its clear end.
#[derive(Clone, Copy, Debug)]
struct Tint {
    color: AdaptiveColor,
    usual: (f32, f32),
    clearest: (f32, f32),
}

impl Tint {
    /// The tint at `level` of a slider: its own at the mark, solid at 0, its
    /// thinnest at the clear end.
    fn at(&self, level: u8) -> AdaptiveColor {
        AdaptiveColor::new(
            self.color
                .light
                .alpha(depth(level, self.usual.0, self.clearest.0)),
            self.color
                .dark
                .alpha(depth(level, self.usual.1, self.clearest.1)),
        )
    }
}

/// How much of a tint there is at `level`, 0 solid to 100 clear.
fn depth(level: u8, usual: f32, clearest: f32) -> f32 {
    let (level, mark) = (f32::from(level), f32::from(SEE_THROUGH_DEFAULT));
    let most = f32::from(SEE_THROUGH_MOST);
    let toward = |to: f32, t: f32| usual * (1.0 - t) + to * t;
    if level <= mark {
        toward(1.0, (mark - level) / mark)
    } else {
        toward(clearest, (level - mark) / (most - mark))
    }
}

/// The colour laid on a glass whose window isn't in use: macOS takes the tint
/// out of it there, and words in Dark were lost. A little deeper than the
/// tint, as it only covers.
fn laid(tint: AdaptiveColor) -> AdaptiveColor {
    tint.map(|c| c.alpha(c.a + c.a * (1.0 - c.a) * 0.6))
}

// ---- The columns ---------------------------------------------------------

/// The left column's shade over its glass, in Light: over a white desktop
/// every glass is white whatever its tint, so this is what sets the column
/// apart from the middle there. White less this is Finder's sidebar,
/// #F6F6F6, today's opaque one.
const LEFT_SHADE: f32 = 9.0 / 255.0;

fn sheet_tint(sheet: Sheet) -> Tint {
    let p = palette();
    match sheet {
        Sheet::Left => Tint {
            color: p.sidebar,
            usual: (0.56, 0.84),
            clearest: (0.25, 0.70),
        },
        Sheet::Middle => Tint {
            color: p.content,
            usual: (0.64, 0.84),
            clearest: (0.25, 0.56),
        },
    }
}

/// A sheet as General has it now, its slider where it is while it moves
/// (tracked).
pub fn sheet_now(sheet: Sheet) -> SheetGlass {
    let saved = super::sheet_saved(sheet);
    SheetGlass {
        level: MOVING
            .with(|m| m[sheet as usize].get())
            .unwrap_or(saved.level),
        ..saved
    }
}

thread_local! {
    /// Each sheet's slider while it moves, before the level is saved where
    /// the move ends, as See-through's (`look::see_through_moving`).
    static MOVING: [Signal<Option<u8>>; 2] =
        Owner::detached().run(|| [signal(None), signal(None)]);
}

/// A sheet's slider moving through `level` (`None` once the level it ended
/// at is saved).
pub fn sheet_moving(sheet: Sheet, level: Option<u8>) {
    MOVING.with(|m| m[sheet as usize].set(level));
}

/// Whether `sheet` is see-through now: Liquid Glass drawn, the sheet
/// switched on and its slider not at Solid (tracked).
pub fn sheet_on(sheet: Sheet) -> bool {
    if !on() {
        return false;
    }
    let now = sheet_now(sheet);
    now.on && now.level > 0
}

/// `sheet`'s ground, a view of its own with nothing in it, to lie under the
/// columns: what clips or scrolls is never handed to AppKit's glass.
/// Switched off or at Solid it is the column's opaque colour. Nothing
/// without Liquid Glass, where the columns have their own grounds
/// (`look::pane`, `look::side_pane`).
pub fn ground(sheet: Sheet) -> View {
    let front = in_front();
    view()
        .pointer_events(PointerEvents::None)
        .test_id(match sheet {
            Sheet::Left => "glass-left",
            Sheet::Middle => "glass-middle",
        })
        .style_with(move |s| {
            if !on() {
                return s.hidden();
            }
            let p = palette();
            if !sheet_on(sheet) {
                return s.bg(match sheet {
                    Sheet::Middle => p.content,
                    Sheet::Left if front() => p.sidebar,
                    Sheet::Left => p.sidebar_behind,
                });
            }
            let tint = sheet_tint(sheet).at(sheet_now(sheet).level);
            let over = if !front() {
                laid(tint)
            } else if sheet == Sheet::Left {
                both_a(0x000000, LEFT_SHADE, 0x000000, 0.0)
            } else {
                clear()
            };
            s.bg(over)
                .glass_effect(GlassEffect::Regular)
                .glass_tint_color(Some(tint))
        })
}

// ---- What stands on the columns -------------------------------------------

/// The middle column's own colour, for what has it (a pane, a bar): none on
/// Liquid Glass (tracked).
pub fn content() -> AdaptiveColor {
    on_sheet(palette().content)
}

/// `usual`, the ground of what a sheet lies under: none on Liquid Glass,
/// where the sheet is what shows (tracked).
pub fn on_sheet(usual: AdaptiveColor) -> AdaptiveColor {
    if on() { clear() } else { usual }
}

/// A strip's or a box's fill on the middle column: on glass the same step off
/// it as `usual` is off the column's own colour in Light, and a faint light
/// wash in Dark, so the glass shows through it. Never under what scrolls
/// beneath it: words would show through words.
pub fn washed(usual: AdaptiveColor) -> impl Fn() -> AdaptiveColor + Copy + 'static {
    move || {
        if !sheet_on(Sheet::Middle) {
            return usual;
        }
        let step = 1.0 - super::over(usual.light, palette().content.light).l;
        both_a(0x000000, step, 0xFFFFFF, 0.05)
    }
}

// ---- What slides under the bars --------------------------------------------

/// How far the columns reach up behind the title bar: its height on Liquid
/// Glass, none otherwise, where they begin under it (tracked).
pub fn title_over() -> f32 {
    if on() { super::TITLE_AREA } else { 0.0 }
}

/// What stands first in a column keeps clear of the title bar the column
/// reaches up behind ([`title_over`]).
pub fn below_title(s: StyleRefinement) -> StyleRefinement {
    if on() { s.pt(px(super::TITLE_AREA)) } else { s }
}

/// No line under a bar on Liquid Glass: what passes under it fades instead
/// ([`scroll_edge`]).
pub fn no_line(s: StyleRefinement) -> StyleRefinement {
    if on() { s.border_b_color(clear()) } else { s }
}

/// How far a bar's edge reaches past it as it fades out.
const EDGE_FADE: f32 = 14.0;

/// How much of the middle column's colour lies under a bar there: what
/// passes under it stays a hint, and the bar's words read over it.
const EDGE_SHADE: f32 = 0.74;

/// Where a [`scroll_edge`] lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    /// Under a bar of the left column: it only blurs. A colour would lie on
    /// the column's glass as a pale band.
    Side,
    /// Under a side pane's own row, which the bar's own edge meets.
    SideRow,
    /// Under a bar of the middle column, whose colour it has too.
    Middle,
    /// Under what stands at a pane's foot, the AI's message box, with the
    /// same colour: words would show again below the box.
    Foot,
}

/// What lies between a bar and the content that slides under it while
/// `shown`, as macOS's own scroll edge: a blur that fades out past it. It is
/// no glass: the capsules on the bar are, and no glass lies on glass. The
/// bar's first child, in a view that clips nothing; nothing without Liquid
/// Glass (tracked).
pub fn scroll_edge(shown: impl Fn() -> bool + 'static, edge: Edge) -> View {
    let shown = std::rc::Rc::new(shown);
    let shaded = shown.clone();
    let (above, below) = match edge {
        Edge::Side | Edge::Middle => (0.0, EDGE_FADE),
        Edge::SideRow => (EDGE_FADE, EDGE_FADE),
        Edge::Foot => (EDGE_FADE, 0.0),
    };
    let strip = move || {
        view()
            .absolute()
            .top(px(-above))
            .left(px(0.0))
            .right(px(0.0))
            .bottom(px(-below))
            .pointer_events(PointerEvents::None)
    };
    let stop = |a: f32, at: f32| nsh_core::ColorStop {
        color: super::hex(0x000000).alpha(a).into(),
        position: Some(percentage(at).into()),
    };
    // Which way it fades out, and how far from there it is whole.
    let (toward, whole) = match edge {
        Edge::Foot => (deg(0.0), 0.8),
        _ => (deg(180.0), 0.7),
    };
    view()
        .absolute()
        .inset_0()
        .pointer_events(PointerEvents::None)
        .child(strip().style_with(move |s| {
            if !on() || !shown() {
                return s;
            }
            s.backdrop_blur(px(10.0)).mask_linear(
                toward,
                vec![stop(1.0, 0.0), stop(1.0, whole), stop(0.0, 1.0)],
            )
        }))
        .child(strip().style_with(move |s| {
            if !on() || !shaded() || !matches!(edge, Edge::Middle | Edge::Foot) {
                return s;
            }
            let ground = palette().content;
            let at = |a: f32| ground.map(|c| c.alpha(EDGE_SHADE * a));
            let s = if edge == Edge::Foot {
                s.bg_linear_to_t()
            } else {
                s.bg_linear_to_b()
            };
            s.gradient_from(at(1.0))
                .gradient_via(at(0.8))
                .gradient_to(at(0.0))
        }))
}

/// The grey of secondary words on Liquid Glass. Light's is a step darker than
/// elsewhere: a glass that shows anything of a dark desktop is a light grey
/// there, on which the usual #737373 falls under 4.5:1.
pub(super) fn muted(usual: AdaptiveColor) -> AdaptiveColor {
    AdaptiveColor::new(both(0x666666, 0).light, usual.dark)
}

#[cfg(test)]
mod tests {
    use super::super::contrast::contrast;
    use super::*;
    use nsh_core::Hsla;

    fn grey(level: f32) -> Hsla {
        let level = level.clamp(0.0, 255.0).round() as u32;
        super::super::hex(level << 16 | level << 8 | level)
    }

    fn level(c: Hsla) -> f32 {
        (super::super::rgb_hex(c) & 0xFF) as f32
    }

    /// What a tint comes to over the desktop that is worst for its words:
    /// a black one in Light, a white one in Dark. A line through what
    /// macOS 27.3 drew (2026-12-31), within four levels of every tint from
    /// #1E1E1E to #383838 at half or deeper, and from #E2E2E2 to white.
    fn worst(tint: AdaptiveColor, dark: bool) -> Hsla {
        if dark {
            let c = level(tint.dark.alpha(1.0));
            grey(159.0 - tint.dark.a * (171.3 - 1.35 * c))
        } else {
            let c = level(tint.light.alpha(1.0));
            grey(153.0 + tint.light.a * (c - 130.0))
        }
    }

    #[test]
    fn the_line_through_macos_glass_is_near_what_it_drew() {
        for (tint, a, drew, dark) in [
            (0xFFFFFF, 0.0, 0x99, false),
            (0xFFFFFF, 0.64, 0xE9, false),
            (0xF6F6F6, 0.56, 0xDB, false),
            (0xE4E4E4, 0.6, 0xD5, false),
            (0x1E1E1E, 0.0, 0x9F, true),
            (0x1E1E1E, 0.5, 0x62, true),
            (0x1E1E1E, 0.84, 0x31, true),
            (0x383838, 0.7, 0x5D, true),
            (0x383838, 0.8, 0x52, true),
            (0x2C2C2C, 0.92, 0x36, true),
        ] {
            let got = level(worst(both_a(tint, a, tint, a), dark));
            assert!((got - drew as f32).abs() <= 4.0, "{tint:06X} {a}: {got}");
        }
    }

    /// The plan's rule (section 3): on the middle column grey words keep
    /// 4.5:1 over any desktop; on the left one they read no worse than on
    /// Finder's sidebar, which had 3:1 in Light and 3.2:1 in Dark there; and
    /// at the clear end no worse than See-through's allowed, 2.5:1.
    #[test]
    fn grey_words_read_on_every_sheet_over_any_desktop() {
        let words = muted(palette().muted);
        let read = |sheet: Sheet, level: u8| {
            let tint = sheet_tint(sheet).at(level);
            let mut light = worst(tint, false);
            if sheet == Sheet::Left {
                light = super::super::over(grey(0.0).alpha(LEFT_SHADE), light);
            }
            [
                contrast(words.light, light),
                contrast(words.dark, worst(tint, true)),
            ]
        };
        for (sheet, level, least) in [
            (Sheet::Middle, 50, [4.5, 4.5]),
            (Sheet::Left, 50, [3.0, 3.2]),
            (Sheet::Middle, 100, [2.5, 2.5]),
            (Sheet::Left, 100, [2.5, 2.5]),
        ] {
            let got = read(sheet, level);
            assert!(
                got[0] >= least[0] && got[1] >= least[1],
                "{sheet:?} at {level}: {got:.2?}"
            );
        }
    }

    /// In Dark the faintest words (sizes, dates, shortcuts) keep 3:1 over any
    /// desktop, 2.5:1 on a picked row and at the clear end, and stay a step
    /// behind secondary words (Juanjose, 2026-12-31, Q1739). On the grounds
    /// that a real window had over a white desktop, the worst one, as macOS
    /// 27.3 drew them that day; [`worst`] makes them lighter still.
    #[test]
    fn the_faintest_words_read_in_dark_and_stay_behind_the_others() {
        let p = palette();
        for (place, ground, least) in [
            ("the left column", 0x404040, 2.95),
            ("a picked row there", 0x515761, 2.45),
            ("the middle column", 0x282828, 2.95),
            ("a menu", 0x2C2C2C, 2.95),
            ("the left column, clear", 0x484848, 2.45),
            ("the middle column, clear", 0x414141, 2.45),
            ("the left column, Glass off", 0x141414, 2.95),
            ("the middle column, Glass off", 0x1E1E1E, 2.95),
        ] {
            let ground = super::super::hex(ground);
            let [faint, muted, text] = [p.faint, muted(p.muted), p.text]
                .map(|words| contrast(super::super::over(words.dark, ground), ground));
            assert!(
                faint >= least && muted >= faint * 1.1 && text >= muted * 1.1,
                "{place}: {faint:.2}, {muted:.2}, {text:.2}"
            );
        }
    }

    #[test]
    fn a_slider_goes_from_solid_through_its_own_tint_to_the_thinnest() {
        for sheet in Sheet::ALL {
            let t = sheet_tint(sheet);
            assert_eq!(t.at(0), t.color, "{sheet:?}: solid, and nothing else");
            let at = |level| (t.at(level).light.a, t.at(level).dark.a);
            assert_eq!(at(50), t.usual, "{sheet:?}");
            assert_eq!(at(100), t.clearest, "{sheet:?}");
            for level in 0..100 {
                assert!(
                    at(level).0 > at(level + 1).0 && at(level).1 > at(level + 1).1,
                    "{sheet:?} at {level}"
                );
            }
        }
    }

    /// A test's app draws today's look, whatever Mac it runs on.
    #[test]
    fn a_test_has_no_liquid_glass_unless_it_asks() {
        assert!(!here());
        assert_eq!(content(), palette().content);
        assert_eq!(washed(palette().chrome)(), palette().chrome);
    }
}
