//! What floats on the columns or stands raised on them, in Liquid Glass
//! (`docs/design/liquid-glass-plan.md`, step 3): one table of parts, which
//! the shared surfaces ask (`look::popup_on`, `look::float_on`,
//! `look::button_look`, `agents::surfaces`…). Nothing else draws glass.
//!
//! One slider in General sets how see-through all of them are. At Solid, and
//! without Liquid Glass, each part is as it was before.

use nsh_core::GlassEffect;
use nsh_core::element::StyleRefinement;
use nsh_core::prelude::*;

use super::super::{ButtonKind, accent, both, both_a, clear, danger_fill, hex, layer, palette};
use super::{Tint, in_front, laid, on};

// ---- How see-through -----------------------------------------------------

thread_local! {
    /// The slider while it moves, as the columns' (`super::sheet_moving`).
    static MOVING: Signal<Option<u8>> = Owner::detached().run(|| signal(None));
}

/// The parts' slider moving through `level` (`None` once the level it ended
/// at is saved).
pub fn moving(level: Option<u8>) {
    MOVING.with(|m| m.set(level));
}

/// The parts' level now, 0 solid to 100 clear (tracked).
fn level() -> u8 {
    MOVING
        .with(|m| m.get())
        .unwrap_or_else(super::super::floats_saved)
}

/// Whether menus, buttons and cards are glass now (tracked).
pub fn floating() -> bool {
    on() && level() > 0
}

// ---- The table -----------------------------------------------------------

/// A part drawn on glass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// A capsule of the title bar, the open file's tab, a white pill: raised
    /// on a column.
    Raised,
    /// A strip of tabs, clearer than the tab picked in it, which stands out
    /// by that.
    Track,
    /// A menu, dropdown or popup.
    Menu,
    /// A dialog, a question's card.
    Dialog,
    /// A notice at the window's foot.
    Notice,
    /// A tooltip.
    Tip,
    /// The small bar over a picture or a cell.
    PictureBar,
    /// The AI's message box.
    Composer,
    /// A card in the AI conversation.
    AiCard,
    /// Your message.
    Bubble,
}

/// What a part is made of: its glass's tint, and how much of the same colour
/// is laid over the glass. macOS makes a dark glass black over a black
/// desktop, darker than the column under it, and a small one light over a
/// white desktop; the colour laid on it holds both within reach of its own.
#[derive(Clone, Copy)]
struct Recipe {
    tint: Tint,
    over: Tint,
    shadows: fn(bool) -> Vec<BoxShadow>,
}

impl Part {
    fn recipe(self) -> Recipe {
        let p = palette();
        // The tint's share at the slider's mark and at its clear end, then
        // the laid colour's: Light, Dark.
        let of = |color: AdaptiveColor, tint: [(f32, f32); 2], over: [(f32, f32); 2], shadows| {
            let [t, o] = [tint, over].map(|[usual, clearest]| Tint {
                color,
                usual,
                clearest,
            });
            Recipe {
                tint: t,
                over: o,
                shadows,
            }
        };
        match self {
            // Deep in Dark for the small ones: under about 100 points a glass
            // is lighter there. A notice has no soft shadow: its stack
            // scrolls, and would cut it square.
            Part::Menu | Part::Dialog | Part::Tip | Part::PictureBar | Part::Notice => of(
                p.float,
                [(0.62, 0.96), (0.30, 0.70)],
                [(0.0, 0.6), (0.0, 0.25)],
                if self == Part::Notice {
                    control_shadows
                } else {
                    floating_shadows
                },
            ),
            Part::Composer | Part::AiCard => of(
                p.ai.card,
                [(0.62, 0.84), (0.30, 0.64)],
                [(0.0, 0.3), (0.0, 0.1)],
                if self == Part::Composer {
                    floating_shadows
                } else {
                    control_shadows
                },
            ),
            // Over a white desktop every glass is white in Light, so the
            // greys of the next two are laid on as well.
            Part::Bubble => of(
                both(0xE2E2E2, RAISED_DARK),
                [(0.60, 0.60), (0.30, 0.40)],
                [(0.5, 0.4), (0.3, 0.2)],
                control_shadows,
            ),
            Part::Track => of(
                both(0xE4E4E4, 0x303030),
                [(0.44, 0.50), (0.25, 0.30)],
                [(0.5, 0.3), (0.3, 0.15)],
                control_shadows,
            ),
            Part::Raised => of(
                both(0xFFFFFF, RAISED_DARK),
                [(0.56, 0.60), (0.30, 0.40)],
                [(0.0, 0.4), (0.0, 0.2)],
                control_shadows,
            ),
        }
    }
}

/// Dark's raised grey as a tint. The palette's own is see-through ink, which
/// would tint the glass with the ink; this is what it comes to on a column.
const RAISED_DARK: u32 = 0x3C3C3C;

/// A main or red button's: its colour is laid nearly whole, as a tint alone
/// comes out pale over a white desktop, too pale for white words.
fn coloured(color: AdaptiveColor) -> Recipe {
    let of = |usual: f32, clearest: f32| Tint {
        color,
        usual: (usual, usual),
        clearest: (clearest, clearest),
    };
    Recipe {
        tint: of(0.82, 0.60),
        over: of(0.92, 0.80),
        shadows: control_shadows,
    }
}

/// `s` on the glass of `r` at the slider's level, in a window in use or not.
fn glass(s: StyleRefinement, r: Recipe, front: bool, interactive: bool) -> StyleRefinement {
    let (tint, over) = (r.tint.at(level()), r.over.at(level()));
    let fill = if front {
        over
    } else {
        // macOS takes the tint out of the glass there: both are laid on.
        let both = |t: nsh_core::Hsla, o: nsh_core::Hsla| t.alpha(1.0 - (1.0 - t.a) * (1.0 - o.a));
        laid(AdaptiveColor::new(
            both(tint.light, over.light),
            both(tint.dark, over.dark),
        ))
    };
    s.bg(fill)
        // The edge keeps its room, so nothing moves; the glass has its own.
        .border_color(clear())
        .glass_effect(if interactive {
            GlassEffect::Regular.interactive()
        } else {
            GlassEffect::Regular.into()
        })
        .glass_tint_color(Some(tint))
        .shadow((r.shadows)(false))
        .dark(|s| s.shadow((r.shadows)(true)))
}

/// Puts a view on `part`'s glass, over its own look: for `.style_with` after
/// the rest of it. Called while the view is built, in its window.
pub fn skin(part: Part) -> impl Fn(StyleRefinement) -> StyleRefinement + Copy + 'static {
    let front = in_front();
    move |s| {
        if floating() {
            glass(s, part.recipe(), front(), false)
        } else {
            s
        }
    }
}

// ---- Hairlines and shadows -------------------------------------------------

/// What floats: a hairline and one soft shadow, and in Dark a light line
/// inside the edge.
fn floating_shadows(dark: bool) -> Vec<BoxShadow> {
    let black = hex(0x000000);
    if dark {
        vec![
            layer(black.alpha(0.48), 0.0, 0.0, 0.5, false),
            layer(black.alpha(0.42), 6.0, 20.0, 0.0, false),
            layer(hex(0xFFFFFF).alpha(0.14), 0.0, 0.0, 0.5, true),
        ]
    } else {
        vec![
            layer(black.alpha(0.16), 0.0, 0.0, 0.5, false),
            layer(black.alpha(0.10), 6.0, 20.0, 0.0, false),
        ]
    }
}

/// What stands on a column: a hairline, as the glass draws a rim of its own.
fn control_shadows(dark: bool) -> Vec<BoxShadow> {
    let edge = hex(0x000000).alpha(if dark { 0.40 } else { 0.14 });
    vec![layer(edge, 0.0, 0.0, 0.5, false)]
}

// ---- Buttons ---------------------------------------------------------------

/// A labelled button's glass (`look::button_look`): the plain one raised, the
/// main one in the accent, a red one red. A ghost button has none.
pub fn button(kind: ButtonKind) -> impl Fn(StyleRefinement) -> StyleRefinement + Copy + 'static {
    let front = in_front();
    move |s| {
        if !floating() {
            return s;
        }
        let recipe = match kind {
            ButtonKind::Ghost => return s,
            ButtonKind::Plain => Part::Raised.recipe(),
            ButtonKind::Primary | ButtonKind::Ink => coloured(accent()),
            ButtonKind::Danger => coloured(danger_fill()),
        };
        glass(s, recipe, front(), true)
    }
}

/// A button's fill pointed at or `pressed` on glass, where `usual` is its
/// fill then without.
pub fn pointed(kind: ButtonKind, pressed: bool, usual: AdaptiveColor) -> AdaptiveColor {
    if !floating() || kind == ButtonKind::Ghost {
        return usual;
    }
    if kind == ButtonKind::Plain {
        return if pressed {
            both_a(0x000000, 0.10, 0x707070, 0.50)
        } else {
            both_a(0x000000, 0.05, 0x5C5C5C, 0.45)
        };
    }
    let over = coloured(usual).over.at(level());
    AdaptiveColor::new(over.light, over.dark)
}

/// Send, a round main button on the message box: the one glass that lies on
/// another. While it can't be pressed it is a faint wash.
pub fn main_action(
    ready: impl Fn() -> bool + 'static,
) -> impl Fn(StyleRefinement) -> StyleRefinement + 'static {
    let button = button(ButtonKind::Ink);
    move |s| {
        if !floating() {
            s
        } else if ready() {
            button(s)
        } else {
            s.bg(palette().ink(8.0)).shadow(Vec::<BoxShadow>::new())
        }
    }
}

/// A round icon button of the title bar: its own circle of glass, under the
/// wash it has while pointed at.
pub fn round() -> impl Fn(StyleRefinement) -> StyleRefinement + Copy + 'static {
    |s| {
        if !floating() {
            return s;
        }
        s.glass_effect(GlassEffect::Regular.interactive())
            .glass_tint_color(Some(Part::Raised.recipe().tint.at(level())))
            .shadow(control_shadows(false))
            .dark(|s| s.shadow(control_shadows(true)))
    }
}

// ---- What lies on them -----------------------------------------------------

/// The raised plate of a picked tab or row: see-through white, as the strip
/// it slides on is glass already.
pub fn plate(usual: AdaptiveColor) -> impl Fn() -> AdaptiveColor + Copy + 'static {
    move || {
        if floating() {
            both_a(0xFFFFFF, 0.72, 0xFFFFFF, 0.17)
        } else {
            usual
        }
    }
}

/// What lies on a glass part and had a fill, an edge and a shadow of its own
/// (the AI's raised card in its tray): nothing, so the one glass shows.
pub fn on_glass(s: StyleRefinement) -> StyleRefinement {
    if !floating() {
        return s;
    }
    s.bg(clear())
        .border_color(clear())
        .shadow(Vec::<BoxShadow>::new())
        .dark(|s| s.shadow(Vec::<BoxShadow>::new()))
}

/// A fill of its own inside a part that is glass: none there.
pub fn bared(usual: AdaptiveColor) -> impl Fn() -> AdaptiveColor + Copy + 'static {
    move || if floating() { clear() } else { usual }
}

/// A box of code or a list inside a part that is glass: a shade of it.
pub fn inset(usual: AdaptiveColor) -> impl Fn() -> AdaptiveColor + Copy + 'static {
    move || {
        if floating() {
            both_a(0x000000, 0.04, 0x000000, 0.22)
        } else {
            usual
        }
    }
}

/// A text field's or a dropdown's own fill: a faint wash, on a column or on
/// a part alike.
pub fn field_fill(usual: AdaptiveColor) -> impl Fn() -> AdaptiveColor + Copy + 'static {
    move || if on() { field_wash() } else { usual }
}

fn field_wash() -> AdaptiveColor {
    both_a(0xFFFFFF, 0.38, 0x000000, 0.22)
}

/// A text field's fill and edge (`look::FieldLook`).
pub fn field(s: StyleRefinement) -> StyleRefinement {
    if !on() {
        return s;
    }
    s.bg(field_wash())
        .border_color(both_a(0x000000, 0.12, 0xFFFFFF, 0.14))
}

/// A page's group of rows: a faint wash inside its hairline.
pub fn group(s: StyleRefinement) -> StyleRefinement {
    if !on() {
        return s;
    }
    s.bg(both_a(0xFFFFFF, 0.34, 0xFFFFFF, 0.03))
}

/// A block of code in the conversation, and a table's head there.
pub fn code_block(usual: AdaptiveColor) -> AdaptiveColor {
    if on() {
        both_a(0xFFFFFF, 0.46, 0x000000, 0.34)
    } else {
        usual
    }
}

/// A switch that is off and a slider's rail: a wash that shows on glass.
pub fn rail(usual: AdaptiveColor) -> AdaptiveColor {
    if on() {
        both_a(0x000000, 0.16, 0xFFFFFF, 0.20)
    } else {
        usual
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::contrast::contrast;
    use super::super::muted;
    use super::*;

    const PARTS: [Part; 10] = [
        Part::Raised,
        Part::Track,
        Part::Menu,
        Part::Dialog,
        Part::Notice,
        Part::Tip,
        Part::PictureBar,
        Part::Composer,
        Part::AiCard,
        Part::Bubble,
    ];

    /// A tint, the share of its colour laid on it, and what macOS drew.
    type Drew = ((u32, f32), f32, (u32, u32));

    fn grey(level: u32) -> nsh_core::Hsla {
        hex(level << 16 | level << 8 | level)
    }

    /// What macOS 27.3 drew (2026-12-31) of a tint and the colour laid on
    /// it, 50 points high, where a glass is thinnest: over a black desktop in
    /// Light and a white one in Dark, and over a column that is itself on
    /// glass over them (#E9E9E9, #313131).
    fn drew(dark: bool, tint: (u32, f32), laid: f32) -> (u32, u32) {
        let known: &[Drew] = if dark {
            &[
                ((0x2C2C2C, 0.96), 0.6, (0x3A, 0x27)),
                ((0x2C2C2C, 0.70), 0.25, (0x5D, 0x29)),
                ((0x171717, 0.84), 0.3, (0x34, 0x10)),
                ((0x171717, 0.64), 0.1, (0x5B, 0x23)),
                ((0x3C3C3C, 0.60), 0.4, (0x6B, 0x40)),
                ((0x3C3C3C, 0.40), 0.2, (0x8A, 0x47)),
                ((0x303030, 0.50), 0.3, (0x71, 0x39)),
                ((0x303030, 0.30), 0.15, (0x92, 0x45)),
            ]
        } else {
            &[
                ((0xFFFFFF, 0.62), 0.0, (0xE7, 0xFF)),
                ((0xFFFFFF, 0.30), 0.0, (0xBF, 0xFD)),
                ((0xFFFFFF, 0.56), 0.0, (0xE0, 0xFF)),
                ((0xE4E4E4, 0.44), 0.5, (0xD6, 0xF3)),
                ((0xE4E4E4, 0.25), 0.3, (0xC2, 0xF5)),
                ((0xE2E2E2, 0.60), 0.5, (0xDB, 0xF1)),
                ((0xE2E2E2, 0.30), 0.3, (0xC5, 0xF6)),
            ]
        };
        known
            .iter()
            .find(|(t, l, _)| *t == tint && *l == laid)
            .unwrap_or_else(|| panic!("{tint:06X?} with {laid} laid on it was never measured"))
            .2
    }

    /// Grey words over `part` at `level`, Light and Dark: over the worst
    /// desktop, then on a column over it.
    fn words(part: Part, level: u8) -> [(f64, f64); 2] {
        let (r, grey_words) = (part.recipe(), muted(palette().muted));
        let (tint, over) = (r.tint.at(level), r.over.at(level));
        [
            (false, grey_words.light, tint.light, over.light),
            (true, grey_words.dark, tint.dark, over.dark),
        ]
        .map(|(dark, words, tint, over)| {
            let colour = super::super::super::rgb_hex(tint.alpha(1.0));
            let (desktop, column) = drew(dark, (colour, tint.a), over.a);
            (
                contrast(words, grey(desktop)),
                contrast(words, grey(column)),
            )
        })
    }

    /// The plan's rule: on what floats, grey words keep 4.5:1 over any
    /// desktop and any page; at the clear end no worse than See-through
    /// allowed, 2.5:1. What only ever stands on a column is held to it
    /// there: a tab and a capsule 4:1, more than on today's (3.7:1).
    #[test]
    fn grey_words_read_on_every_part() {
        for part in PARTS {
            let on_a_column = matches!(part, Part::Raised | Part::Track | Part::Bubble);
            for (level, least) in [(50, if on_a_column { 4.0 } else { 4.5 }), (100, 2.5)] {
                for (desktop, column) in words(part, level) {
                    let got = if on_a_column { column } else { desktop };
                    assert!(got >= least, "{part:?} at {level}: {got:.2}");
                }
            }
        }
    }

    #[test]
    fn every_part_goes_from_solid_to_thinner_all_the_way() {
        for part in PARTS {
            let r = part.recipe();
            for t in [r.tint, r.over] {
                for level in 0..100 {
                    let (now, next) = (t.at(level), t.at(level + 1));
                    assert!(
                        now.light.a >= next.light.a && now.dark.a >= next.dark.a,
                        "{part:?} at {level}"
                    );
                }
            }
        }
    }

    /// A test's app draws today's look, and so does a Mac without Liquid
    /// Glass: no menu is ever left without its own ground. `skin` asks the
    /// same [`floating`] (`window_frame` holds a whole window to it).
    #[test]
    fn without_liquid_glass_every_fill_is_as_it_was() {
        let p = palette();
        assert!(!floating());
        assert_eq!(plate(p.cap_on)(), p.cap_on);
        assert_eq!(bared(p.panel)(), p.panel);
        assert_eq!(inset(p.chunk)(), p.chunk);
        assert_eq!(field_fill(p.bg)(), p.bg);
        assert_eq!(code_block(p.chunk), p.chunk);
        for kind in [ButtonKind::Plain, ButtonKind::Primary, ButtonKind::Danger] {
            assert_eq!(pointed(kind, true, p.chunk), p.chunk);
        }
    }
}
