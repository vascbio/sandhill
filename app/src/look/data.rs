//! The Data Explorer's colours (Juanjose, 2026-11-26;
//! `docs/design/look-refresh-plan.md`, "Data Explorer colours";
//! `docs/design/ui/look-refresh/data-colours-page.html`): a colour per type
//! on the badge, the little chart and the folded histogram, and the plot
//! style's group colours for a category's values.

use nsh_core::prelude::*;

use super::hex;

/// A column's type, as its badge says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataType {
    Num,
    Int,
    Str,
    Cat,
    Bool,
    Date,
    Other,
}

/// Each type's colour, light and dark: the file colours' teal, lavender,
/// pink and amber and their grey (int a paler num, bool a paler cat).
const TYPES: [(u32, u32); 7] = [
    (0x008171, 0x5FC6B3),
    (0x497970, 0x8BBDB2),
    (0x746AAB, 0xAAA0E6),
    (0x82456F, 0xF0ABD9),
    (0x735167, 0xDEB7CF),
    (0x8D671D, 0xD3AA64),
    (0x525252, 0xA4A4A4),
];

/// The badge's word in light, darkened where needed to reach 4.5:1 on its
/// tint (in dark it is the type's colour).
const BADGE_LIGHT: [u32; 7] = [
    0x037465, 0x407067, 0x695E9E, 0x82456F, 0x735167, 0x876115, 0x525252,
];

/// The badge's tint: the type's colour at 12% in light, 14% in dark.
pub const TINT_LIGHT: f32 = 0.12;
pub const TINT_DARK: f32 = 0.14;

impl DataType {
    pub const ALL: [DataType; 7] = [
        DataType::Num,
        DataType::Int,
        DataType::Str,
        DataType::Cat,
        DataType::Bool,
        DataType::Date,
        DataType::Other,
    ];

    /// The badge's word.
    pub fn word(self) -> &'static str {
        match self {
            DataType::Num => "num",
            DataType::Int => "int",
            DataType::Str => "str",
            DataType::Cat => "cat",
            DataType::Bool => "bool",
            DataType::Date => "date",
            DataType::Other => "other",
        }
    }

    fn at(self) -> usize {
        self as usize
    }

    /// The type's colour: the little chart, the folded histogram, and a
    /// value's bar when its column has no value colours.
    pub fn colour(self) -> AdaptiveColor {
        let (light, dark) = TYPES[self.at()];
        AdaptiveColor::new(hex(light), hex(dark))
    }

    /// The badge's word.
    pub fn badge_text(self) -> AdaptiveColor {
        AdaptiveColor::new(hex(BADGE_LIGHT[self.at()]), hex(TYPES[self.at()].1))
    }

    /// The badge's background: a tint of the type's colour.
    pub fn tint(self) -> AdaptiveColor {
        let (light, dark) = TYPES[self.at()];
        AdaptiveColor::new(hex(light).alpha(TINT_LIGHT), hex(dark).alpha(TINT_DARK))
    }

    /// Whether its values can take value colours: categories, text and
    /// yes or no (numbers and dates never).
    pub fn has_values(self) -> bool {
        matches!(self, DataType::Str | DataType::Cat | DataType::Bool)
    }
}

/// A hidden column's badge and chart are at 40% (its name muted).
pub const HIDDEN: f32 = 0.4;

/// The most values a column colours; past it the chart and bars keep the
/// type's colour.
pub const MOST_VALUES: usize = 20;

/// NPG for the first ten values, then D3 category20's paler ten.
/// The colours are adjusted for contrast against the light and dark panes.
const VALUES: [(u32, u32); MOST_VALUES] = [
    (0xE64B35, 0xE64B35),
    (0x269DB6, 0x4DBBD5),
    (0x00A087, 0x00A087),
    (0x3C5488, 0x4B6499),
    (0xCD795F, 0xF39B7F),
    (0x838FB2, 0x8491B4),
    (0x5C9B8D, 0x91D1C2),
    (0xDC0000, 0xDC0000),
    (0x7E6148, 0x7E6148),
    (0xA08D76, 0xB09C85),
    (0x7C93B2, 0xAEC7E8),
    (0xC3823F, 0xFFBB78),
    (0x5CA04E, 0x98DF8A),
    (0xD77473, 0xFFA9A6),
    (0x9E89AD, 0xCDB7DD),
    (0xAF8880, 0xDEB5AD),
    (0xBB7E99, 0xF7B6D2),
    (0x909090, 0xC7C7C7),
    (0x949347, 0xDBDB8D),
    (0x609AA5, 0x9EDAE5),
];

/// The colour of a category's value at `index` in its plot order (a
/// factor's levels, text A to Z, FALSE before TRUE); none past twenty.
pub fn value_colour(index: usize) -> Option<AdaptiveColor> {
    VALUES
        .get(index)
        .map(|(light, dark)| AdaptiveColor::new(hex(*light), hex(*dark)))
}

/// The colour of `value` in a column whose plot order is `levels` (the
/// daemon sends them only for columns that take value colours): none for a
/// value not among them, such as a missing one.
pub fn colour_of(levels: &[String], value: &str) -> Option<AdaptiveColor> {
    if levels.len() > MOST_VALUES {
        return None;
    }
    levels
        .iter()
        .position(|l| l == value)
        .and_then(value_colour)
}

/// What is selected in the table takes the accent (Juanjose, 2026-11-14;
/// the ink since 2026-12-18, Q1500 A, at the same strengths): a cell or a
/// block of cells at 15% in light and 25% in dark, a whole row a little
/// lighter, a whole column lighter still. Shares of the accent, light and
/// dark.
pub const SELECTED: (f32, f32) = (0.15, 0.25);
pub const ROW_SELECTED: (f32, f32) = (0.12, 0.20);
pub const COLUMN_SELECTED: (f32, f32) = (0.08, 0.15);

/// A block's outline, in points, in the accent (2026-12-04,
/// `docs/design/explorer-copy-plan.md`).
pub const OUTLINE: f32 = 1.0;

/// The table's classes for a fill of the accent at `share` (light, dark),
/// as it is now: the table takes them in a closure, so a new theme colour
/// reaches it.
pub fn accent_fill(share: (f32, f32)) -> String {
    let a = super::accent();
    let (light, dark) = (super::rgb_hex(a.light), super::rgb_hex(a.dark));
    let alpha = |s: f32| (s * 255.0).round() as u8;
    format!(
        "bg-[#{light:06x}{:02x}] dark:bg-[#{dark:06x}{:02x}]",
        alpha(share.0),
        alpha(share.1)
    )
}

/// The table's classes for a block's outline.
pub fn accent_outline() -> String {
    let a = super::accent_mark();
    let (light, dark) = (super::rgb_hex(a.light), super::rgb_hex(a.dark));
    format!("border-[{OUTLINE}px] border-[#{light:06x}] dark:border-[#{dark:06x}]")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The drawing's side pane: `#f9f9f9` in light, `#181818` in dark.
    const PANE: (u32, u32) = (0xF9F9F9, 0x181818);

    fn rgb(c: u32) -> [f64; 3] {
        [(c >> 16) & 255, (c >> 8) & 255, c & 255].map(|v| v as f64 / 255.0)
    }

    fn luminance(c: [f64; 3]) -> f64 {
        let lin = |v: f64| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
    }

    fn contrast(a: [f64; 3], b: [f64; 3]) -> f64 {
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    fn over(top: u32, alpha: f64, under: u32) -> [f64; 3] {
        let (t, u) = (rgb(top), rgb(under));
        [0, 1, 2].map(|i| t[i] * alpha + u[i] * (1.0 - alpha))
    }

    /// Every type's colour reaches 4.5:1 on the side pane, and its badge's
    /// word 4.5:1 on its tint, in both themes.
    #[test]
    fn type_colours_read_on_the_pane_and_their_tint() {
        for (i, (light, dark)) in TYPES.iter().enumerate() {
            let on_light = contrast(rgb(*light), rgb(PANE.0));
            let on_dark = contrast(rgb(*dark), rgb(PANE.1));
            assert!(
                on_light >= 4.5 && on_dark >= 4.5,
                "{i}: {on_light} {on_dark}"
            );
            let tint_light = over(*light, TINT_LIGHT as f64, PANE.0);
            let tint_dark = over(*dark, TINT_DARK as f64, PANE.1);
            let word_light = contrast(rgb(BADGE_LIGHT[i]), tint_light);
            let word_dark = contrast(rgb(*dark), tint_dark);
            assert!(
                word_light >= 4.5 && word_dark >= 4.5,
                "{i}: {word_light} {word_dark}"
            );
        }
    }

    /// The value colours reach 3:1 on the pane (the paler ten in light 2:1,
    /// being paler by design). NPG colours that already read stay exact.
    #[test]
    fn value_colours_are_npg_then_d3_moved_only_to_read() {
        for (i, (light, dark)) in VALUES.iter().enumerate() {
            let floor = if i < 10 { 3.0 } else { 2.0 };
            let on_light = contrast(rgb(*light), rgb(PANE.0));
            let on_dark = contrast(rgb(*dark), rgb(PANE.1));
            assert!(on_light >= floor, "{i}: {on_light}");
            assert!(on_dark >= 3.0, "{i}: {on_dark}");
        }
        for (i, code) in sandhill_proto::NPG_GROUPS.iter().enumerate() {
            let base = sandhill_proto::parse_colour(code).unwrap().as_u32();
            for (pane, actual) in [(PANE.0, VALUES[i].0), (PANE.1, VALUES[i].1)] {
                if contrast(rgb(base), rgb(pane)) >= 3.0 {
                    assert_eq!(actual, base);
                }
            }
        }
        assert_eq!(VALUES[10], (0x7C93B2, 0xAEC7E8));
    }

    /// A value's colour is its place in the plot order; none past twenty,
    /// none for a value not in the order (a missing one).
    #[test]
    fn a_value_takes_its_place_in_the_order() {
        let levels: Vec<String> = ["b", "a", "c"].map(String::from).to_vec();
        assert_eq!(colour_of(&levels, "b"), value_colour(0));
        assert_eq!(colour_of(&levels, "c"), value_colour(2));
        assert_eq!(colour_of(&levels, "NA"), None);
        assert!(value_colour(MOST_VALUES - 1).is_some());
        assert!(value_colour(MOST_VALUES).is_none());
        let many: Vec<String> = (0..=MOST_VALUES).map(|i| i.to_string()).collect();
        assert_eq!(colour_of(&many, "0"), None);
        assert_eq!(value_colour(0).unwrap().light, hex(0xE64B35));
        assert_eq!(value_colour(0).unwrap().dark, hex(0xE64B35));
    }

    /// The selection's tints keep 2026-11-14's strengths in the ink
    /// (Juanjose, 2026-12-18, Q1500 A: `#17171726` and `#ffffff40` for a
    /// cell, navy's `#14284426` and `#8dacd540` until then), and the
    /// outline is a point of the ink.
    #[test]
    fn selection_tints_keep_their_values() {
        assert_eq!(accent_fill(SELECTED), "bg-[#17171726] dark:bg-[#ffffff40]");
        assert_eq!(
            accent_fill(ROW_SELECTED),
            "bg-[#1717171f] dark:bg-[#ffffff33]"
        );
        assert_eq!(
            accent_fill(COLUMN_SELECTED),
            "bg-[#17171714] dark:bg-[#ffffff26]"
        );
        assert_eq!(
            accent_outline(),
            "border-[1px] border-[#171717] dark:border-[#ffffff]"
        );
    }

    /// Only categories, text and yes or no take value colours; each type's
    /// word is its badge's.
    #[test]
    fn which_types_take_value_colours() {
        let words: Vec<_> = DataType::ALL.iter().map(|t| t.word()).collect();
        assert_eq!(words, ["num", "int", "str", "cat", "bool", "date", "other"]);
        let with: Vec<_> = DataType::ALL
            .iter()
            .filter(|t| t.has_values())
            .map(|t| t.word())
            .collect();
        assert_eq!(with, ["str", "cat", "bool"]);
    }
}
