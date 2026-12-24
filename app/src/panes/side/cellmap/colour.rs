//! The cell map's colours (`docs/design/done/cell-map-plan.md`, 5.3): a
//! category takes the object's own colours when it has them, moved only as
//! far as they need to read on the map's background, else the plot style's
//! group colours adjusted for contrast, then the plot style's further
//! colours past twenty. A number runs from a faint grey to
//! the single-cell teal of the file colours.
//!
//! Colours here are `[r, g, b, a]`, sRGB from 0 to 1, as the renderer takes
//! them.

use nsh_core::prelude::*;

use crate::look::data;

pub type Colour = [f32; 4];

/// The map's background: the editor's, white in Light and `#1E1E1E` in
/// Dark (`look::palette().content`).
pub fn background(dark: bool) -> Colour {
    if dark { rgb(0x1E1E1E) } else { rgb(0xFFFFFF) }
}

/// A category's colours read at least this well against the background,
/// as the data explorer's values do against its panel.
const READS: f64 = 3.0;

/// The single-cell teal of the file colours (`docs/design/ui/icons/build.py`,
/// "matrices and single-cell"): light, dark.
const TEAL: (u32, u32) = (0x008171, 0x5FC6B3);

/// The number scale's faint grey for its low end: light, dark.
const FAINT: (u32, u32) = (0xD4D4D4, 0x404040);

/// A missing value: a fainter grey still, half see-through.
const MISSING: (u32, u32) = (0xC8C8C8, 0x3A3A3A);
const MISSING_ALPHA: f32 = 0.6;
/// On a number scale it lies halfway between the low end's grey and the
/// background: a cell without a value must not pass for one with nothing.
const MISSING_NUMBER_ALPHA: (f32, f32) = (0.35, 0.6);

/// What a cell that isn't of the legend's value under the pointer keeps of
/// its opacity.
pub const DIM: f32 = 0.12;

/// How much of its colour a cell keeps that isn't among those picked; the
/// rest is the background's. It is no less opaque: thousands of
/// see-through dots on each other would be as strong as the picked ones.
pub const UNPICKED: f32 = 0.2;

pub fn rgb(hex: u32) -> Colour {
    [
        ((hex >> 16) & 255) as f32 / 255.0,
        ((hex >> 8) & 255) as f32 / 255.0,
        (hex & 255) as f32 / 255.0,
        1.0,
    ]
}

fn pick(pair: (u32, u32), dark: bool) -> Colour {
    rgb(if dark { pair.1 } else { pair.0 })
}

/// `#rrggbb` or `#rrggbbaa` (scanpy's `uns["…_colors"]`); `None` for
/// anything else, such as an R colour name.
pub fn parse(text: &str) -> Option<Colour> {
    let hex = text.trim().strip_prefix('#')?;
    let value = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some(rgb(value)),
        8 => {
            let mut c = rgb(value >> 8);
            c[3] = (value & 255) as f32 / 255.0;
            Some(c)
        }
        _ => None,
    }
}

/// The colours of a category's `labels` (and one more, last, for a missing
/// value), for the appearance `dark`: the object's own `given` when it has
/// one for each label, else the plot style's.
pub fn categories(labels: usize, given: Option<&[String]>, dark: bool) -> Vec<Colour> {
    let given: Option<Vec<Colour>> = given
        .filter(|g| g.len() >= labels)
        .and_then(|g| g.iter().take(labels).map(|c| parse(c)).collect());
    let mut colours: Vec<Colour> = match given {
        Some(own) => own
            .into_iter()
            .map(|c| readable(c, background(dark)))
            .collect(),
        None => (0..labels).map(|i| plot_style(i, labels, dark)).collect(),
    };
    let mut missing = pick(MISSING, dark);
    missing[3] = MISSING_ALPHA;
    colours.push(missing);
    colours
}

/// The first ten D3 colours adjusted for the light and dark backgrounds.
/// Used when the map has more than ten categories.
const D3_VALUES: [(u32, u32); 10] = [
    (0x1F77B4, 0x59AAEB),
    (0xB65802, 0xFE8321),
    (0x03850C, 0x4ABA48),
    (0xD62728, 0xFE7E72),
    (0x8B5EB3, 0xBE90EA),
    (0x8C564B, 0xD19689),
    (0xB44C96, 0xEC7FCA),
    (0x737373, 0xA3A3A3),
    (0x767603, 0xBCBD22),
    (0x027E8A, 0x17BECF),
];

/// NPG through ten categories, D3 category20 past ten, then Dark 3 additions.
fn plot_style(i: usize, n: usize, dark: bool) -> Colour {
    if n > D3_VALUES.len()
        && let Some(&pair) = D3_VALUES.get(i)
    {
        return pick(pair, dark);
    }
    if let Some(c) = data::value_colour(i) {
        let c = Rgba::from(if dark { c.dark } else { c.light });
        return [c.r, c.g, c.b, 1.0];
    }
    let further = n.saturating_sub(data::MOST_VALUES).max(1);
    let k = (i - data::MOST_VALUES) as f64;
    // Qualitative: hues from 0 around the circle, chroma 80, luminance 60.
    let hue = 360.0 * k / further as f64;
    readable(hcl(hue, 80.0, 60.0), background(dark))
}

/// `colour` moved only as far as it needs to read at [`READS`]:1 on
/// `against`: darker on a light background and lighter on a dark one, its
/// hue and chroma kept (in OKLab).
pub fn readable(colour: Colour, against: Colour) -> Colour {
    if contrast(colour, against) >= READS {
        return colour;
    }
    let darker = luminance(against) > 0.5;
    let [l, a, b] = oklab(colour);
    let mut l = l;
    for _ in 0..200 {
        l += if darker { -0.005 } else { 0.005 };
        let moved = from_oklab([l.clamp(0.0, 1.0), a, b], colour[3]);
        if contrast(moved, against) >= READS || !(0.0..=1.0).contains(&l) {
            return moved;
        }
    }
    from_oklab([l.clamp(0.0, 1.0), a, b], colour[3])
}

/// The number scale's `steps` colours from its low end to its high end,
/// and one more, last, for a missing value: a faint grey to the
/// single-cell teal, darker with more in Light and lighter with more in
/// Dark, mixed in OKLab so the middle doesn't go muddy.
pub fn scale(steps: u32, dark: bool) -> Vec<Colour> {
    let (from, to) = (oklab(pick(FAINT, dark)), oklab(pick(TEAL, dark)));
    let last = steps.saturating_sub(1);
    let mut colours: Vec<Colour> = (0..steps)
        .map(|i| {
            // The ends exactly as named, not as they come back from OKLab.
            if i == 0 || i == last {
                return pick(if i == 0 { FAINT } else { TEAL }, dark);
            }
            let t = f64::from(i) / f64::from(steps.saturating_sub(1).max(1));
            let mixed = [0, 1, 2].map(|k| from[k] + (to[k] - from[k]) * t);
            from_oklab(mixed, 1.0)
        })
        .collect();
    let mut missing = pick(MISSING, dark);
    let (light_alpha, dark_alpha) = MISSING_NUMBER_ALPHA;
    missing[3] = if dark { dark_alpha } else { light_alpha };
    colours.push(missing);
    colours
}

/// The colour of the scale at `t` (0 to 1), for the colour bar.
pub fn scale_at(t: f64, dark: bool) -> Colour {
    let (from, to) = (oklab(pick(FAINT, dark)), oklab(pick(TEAL, dark)));
    let t = t.clamp(0.0, 1.0);
    from_oklab([0, 1, 2].map(|k| from[k] + (to[k] - from[k]) * t), 1.0)
}

/// The scale's colours in Light that a figure writes out, each with where
/// it is (0 to 1). Straight lines in sRGB between them, as matplotlib draws
/// them, stay within two shades of 255 of [`scale_at`]; they are closer
/// together at the high end, where the red runs out.
pub fn steps() -> Vec<(f64, String)> {
    [0.0, 0.25, 0.5, 0.75, 0.9, 0.95, 0.98, 1.0]
        .map(|t| (t, on_paper(scale_at(t, false))))
        .to_vec()
}

/// `#RRGGBB`: how the colour looks on white paper, see-through or not.
pub fn on_paper(c: Colour) -> String {
    let [r, g, b] = [0, 1, 2].map(|k| {
        let on = c[k] * c[3] + (1.0 - c[3]);
        (on.clamp(0.0, 1.0) * 255.0).round() as u8
    });
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// A colour for each appearance, for nsh's views (the legend's dots).
pub fn adaptive(light: Colour, dark: Colour) -> AdaptiveColor {
    AdaptiveColor::new(hsla(light), hsla(dark))
}

/// A colour for nsh's views.
pub fn hsla(c: Colour) -> Hsla {
    Rgba {
        r: c[0],
        g: c[1],
        b: c[2],
        a: c[3],
    }
    .into()
}

fn linear(v: f32) -> f64 {
    let v = f64::from(v);
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn gamma(v: f64) -> f32 {
    let v = v.clamp(0.0, 1.0);
    (if v <= 0.003_130_8 {
        12.92 * v
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }) as f32
}

pub fn luminance(c: Colour) -> f64 {
    0.2126 * linear(c[0]) + 0.7152 * linear(c[1]) + 0.0722 * linear(c[2])
}

/// WCAG's contrast between two opaque colours.
pub fn contrast(a: Colour, b: Colour) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

fn oklab(c: Colour) -> [f64; 3] {
    let (r, g, b) = (linear(c[0]), linear(c[1]), linear(c[2]));
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    [
        0.210_454_255_3 * l + 0.793_617_785 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766 * s,
    ]
}

fn from_oklab([l, a, b]: [f64; 3], alpha: f32) -> Colour {
    let l_ = (l + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
    let m_ = (l - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
    let s_ = (l - 0.089_484_177_5 * a - 1.291_485_548 * b).powi(3);
    [
        gamma(4.076_741_662_1 * l_ - 3.307_711_591_3 * m_ + 0.230_969_929_2 * s_),
        gamma(-1.268_438_004_6 * l_ + 2.609_757_401_1 * m_ - 0.341_319_396_5 * s_),
        gamma(-0.004_196_086_3 * l_ - 0.703_418_614_7 * m_ + 1.707_614_701 * s_),
        alpha,
    ]
}

/// R's `hcl(h, c, l)`: polar CIE-LUV under D65, clipped into sRGB.
fn hcl(hue: f64, chroma: f64, lum: f64) -> Colour {
    let (sin, cos) = hue.to_radians().sin_cos();
    let (u, v) = (chroma * cos, chroma * sin);
    let y = if lum > 8.0 {
        ((lum + 16.0) / 116.0).powi(3)
    } else {
        lum / 903.3
    };
    let (un, vn) = (0.197_839_8, 0.468_336_3);
    let (up, vp) = (u / (13.0 * lum) + un, v / (13.0 * lum) + vn);
    let x = y * 9.0 * up / (4.0 * vp);
    let z = y * (12.0 - 3.0 * up - 20.0 * vp) / (4.0 * vp);
    [
        gamma(3.240_479 * x - 1.537_150 * y - 0.498_535 * z),
        gamma(-0.969_256 * x + 1.875_992 * y + 0.041_556 * z),
        gamma(0.055_648 * x - 0.204_043 * y + 1.057_311 * z),
        1.0,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same colour, but for the last bit of a float.
    fn same(a: Colour, b: Colour) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5)
    }

    #[test]
    fn a_figures_steps_make_the_maps_scale() {
        let steps = steps();
        for i in 0..=1000 {
            let t = f64::from(i) / 1000.0;
            let k = steps.iter().rposition(|(at, _)| *at <= t).unwrap();
            let k = k.min(steps.len() - 2);
            let ((from, a), (to, b)) = (&steps[k], &steps[k + 1]);
            let share = ((t - from) / (to - from)) as f32;
            let (a, b) = (parse(a).unwrap(), parse(b).unwrap());
            let map = scale_at(t, false);
            for c in 0..3 {
                let drawn = a[c] + (b[c] - a[c]) * share;
                assert!((drawn - map[c]).abs() * 255.0 < 2.0, "{t}");
            }
        }
        assert_eq!(on_paper(rgb(0x3C5488)), "#3C5488");
        // A missing value is as faint on paper as on the map.
        assert_eq!(on_paper(categories(1, None, false)[1]), "#DEDEDE");
        assert_eq!(on_paper(scale(8, false)[8]), "#ECECEC");
    }

    #[test]
    fn the_objects_own_colours_are_kept_when_they_read() {
        let given = vec!["#1f77b4".to_string(), "#ffbb78".to_string()];
        let light = categories(2, Some(&given), false);
        assert_eq!(light.len(), 3, "one more for a missing value");
        assert_eq!(
            light[0],
            rgb(0x1F77B4),
            "a colour that reads stays as it is"
        );
        assert_ne!(light[1], rgb(0xFFBB78), "a pale one is darkened on white");
        assert!(contrast(light[1], background(false)) >= READS - 0.01);
        let dark = categories(2, Some(&given), true);
        assert!(contrast(dark[0], background(true)) >= READS - 0.01);
        // The hue is kept: still orange.
        assert!(light[1][0] > light[1][2]);
    }

    #[test]
    fn without_colours_of_its_own_a_category_takes_the_plot_style() {
        let colours = categories(25, None, false);
        assert_eq!(colours.len(), 26);
        assert!(
            same(colours[0], rgb(0x1F77B4)),
            "category20 starts with the original D3 blue"
        );
        // Past twenty, the further colours differ and read.
        for c in &colours[20..25] {
            assert!(contrast(*c, background(false)) >= READS - 0.01);
        }
        assert_ne!(colours[20], colours[21]);
        let few = categories(10, None, false);
        assert!(same(few[0], rgb(0xE64B35)));
        assert!(same(few[2], rgb(0x00A087)));
        // Colours given for too few labels, or not as hex, are not used.
        let short = vec!["#ff0000".to_string()];
        assert!(same(categories(2, Some(&short), false)[0], rgb(0xE64B35)));
        let names = vec!["red".to_string(), "blue".to_string()];
        assert!(same(categories(2, Some(&names), false)[0], rgb(0xE64B35)));
    }

    #[test]
    fn the_number_scale_runs_from_faint_grey_to_teal() {
        let light = scale(256, false);
        assert_eq!(light.len(), 257);
        assert_eq!(light[255], rgb(TEAL.0));
        // Darker with more in Light, lighter with more in Dark.
        assert!(luminance(light[0]) > luminance(light[255]));
        let dark = scale(256, true);
        assert!(luminance(dark[0]) < luminance(dark[255]));
        // Each step a little further along.
        assert!(luminance(light[100]) > luminance(light[200]));
        assert!(contrast(light[255], background(false)) >= 4.5);
        assert!(contrast(dark[255], background(true)) >= 4.5);
    }

    #[test]
    fn the_number_scale_reads_in_order_for_every_eye() {
        /// How colours look without one kind of cone (Machado, Oliveira and
        /// Fernandes 2009, severity 1), in linear RGB.
        const EYES: [(&str, [[f64; 3]; 3]); 4] = [
            (
                "all cones",
                [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            ),
            (
                "protanopia",
                [
                    [0.152286, 1.052583, -0.204868],
                    [0.114503, 0.786281, 0.099216],
                    [-0.003882, -0.048116, 1.051998],
                ],
            ),
            (
                "deuteranopia",
                [
                    [0.367322, 0.860646, -0.227968],
                    [0.280085, 0.672501, 0.047413],
                    [-0.011820, 0.042940, 0.968881],
                ],
            ),
            (
                "tritanopia",
                [
                    [1.255528, -0.076749, -0.178779],
                    [-0.078411, 0.930809, 0.147602],
                    [0.004733, 0.691367, 0.303900],
                ],
            ),
        ];
        for dark in [false, true] {
            for (eye, seen) in EYES {
                let lightness = |c: Colour| {
                    let c = [linear(c[0]), linear(c[1]), linear(c[2])];
                    let [r, g, b] = seen.map(|row| gamma((0..3).map(|k| row[k] * c[k]).sum()));
                    oklab([r, g, b, 1.0])[0] * if dark { 1.0 } else { -1.0 }
                };
                let all: Vec<f64> = scale(256, dark)[..256]
                    .iter()
                    .map(|c| lightness(*c))
                    .collect();
                assert!(
                    all.windows(2).all(|w| w[0] < w[1]),
                    "{eye}, dark {dark}: more is always further from the background"
                );
                // Evenly: each eighth of the scale is as clear a step.
                let steps: Vec<f64> = (0..8)
                    .map(|k| scale_at(f64::from(k + 1) / 8.0, dark))
                    .zip((0..8).map(|k| scale_at(f64::from(k) / 8.0, dark)))
                    .map(|(b, a)| lightness(b) - lightness(a))
                    .collect();
                assert!(
                    steps.iter().all(|s| (0.03..0.06).contains(s)),
                    "{eye}, dark {dark}: {steps:?}"
                );
            }
            // A missing value is a step away from nothing, and from the map.
            let colours = scale(256, dark);
            let (ground, missing) = (background(dark), colours[256]);
            let over = |k: usize| missing[k] * missing[3] + ground[k] * (1.0 - missing[3]);
            let missing = oklab([over(0), over(1), over(2), 1.0])[0];
            for other in [colours[0], ground] {
                assert!(
                    (oklab(other)[0] - missing).abs() > 0.055,
                    "dark {dark}: {missing}"
                );
            }
        }
    }

    #[test]
    fn oklab_goes_there_and_back() {
        for hex in [0x1F77B4, 0xFF7F0E, 0x000000, 0xFFFFFF, 0x5FC6B3] {
            let c = rgb(hex);
            let back = from_oklab(oklab(c), 1.0);
            for k in 0..3 {
                assert!((back[k] - c[k]).abs() < 1e-4, "{hex:06x}");
            }
        }
        assert_eq!(parse("#ff000080").map(|c| c[3]), Some(128.0 / 255.0));
        assert_eq!(parse("red"), None);
    }
}
