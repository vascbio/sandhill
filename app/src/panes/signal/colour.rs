//! The groups' colours on the Signal tab: the project's colours
//! (`figure_colours`, Sandhill's D3 groups or Okabe and Ito's) as they are
//! in Light; in Dark each drawn a step lighter so it reads on the dark
//! surface, as the data explorer's colours are
//! (`docs/design/genome-browser-plan.md`, section 5, "The look").

use nsh_core::prelude::*;

use crate::look::hex;

/// The middle column's surface in Dark (`Palette::content`).
const DARK_SURFACE: u32 = 0x1E1E1E;
/// How far a group's colour stands out from the dark surface, at least.
const DARK_CONTRAST: f64 = 4.5;

/// D3's groups and the data explorer's step lighter for each in Dark
/// (`look::data`'s values).
const D3_DARK: [(u32, u32); 10] = [
    (0x1F77B4, 0x59AAEB),
    (0xFF7F0E, 0xFE8321),
    (0x2CA02C, 0x4ABA48),
    (0xD62728, 0xFE7E72),
    (0x9467BD, 0xBE90EA),
    (0x8C564B, 0xD19689),
    (0xE377C2, 0xEC7FCA),
    (0x7F7F7F, 0xA3A3A3),
    (0xBCBD22, 0xBCBD22),
    (0x17BECF, 0x17BECF),
];

/// The colour of a group given as `#RRGGBB` (R's grey names read as
/// grey): itself in Light, a step lighter in Dark.
pub fn group(text: &str) -> AdaptiveColor {
    let light = parse(text).unwrap_or(0x7F7F7F);
    AdaptiveColor::new(hex(light), hex(dark_step(light)))
}

/// `#RRGGBB`, or R's `greyN` / `grayN`.
pub fn parse(text: &str) -> Option<u32> {
    let text = text.trim();
    if let Some(digits) = text.strip_prefix('#') {
        return (digits.len() == 6)
            .then(|| u32::from_str_radix(digits, 16).ok())
            .flatten();
    }
    let level = text
        .strip_prefix("grey")
        .or_else(|| text.strip_prefix("gray"))?
        .parse::<u32>()
        .ok()?;
    let v = (level.min(100) * 255 + 50) / 100;
    Some((v << 16) | (v << 8) | v)
}

/// A step lighter for the dark surface: D3's own step where it is one of
/// D3's, otherwise mixed toward white until it stands out 4.5:1.
pub fn dark_step(rgb: u32) -> u32 {
    if let Some((_, dark)) = D3_DARK.iter().find(|(light, _)| *light == rgb) {
        return *dark;
    }
    let mut mixed = rgb;
    for step in 0..=12 {
        mixed = mix_white(rgb, f64::from(step) * 0.05);
        if contrast(mixed, DARK_SURFACE) >= DARK_CONTRAST {
            break;
        }
    }
    mixed
}

fn mix_white(rgb: u32, share: f64) -> u32 {
    let channel = |shift: u32| {
        let c = f64::from((rgb >> shift) & 0xFF);
        ((c + (255.0 - c) * share).round() as u32).min(255)
    };
    (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

fn luminance(rgb: u32) -> f64 {
    let linear = |shift: u32| {
        let c = f64::from((rgb >> shift) & 0xFF) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(16) + 0.7152 * linear(8) + 0.0722 * linear(0)
}

fn contrast(a: u32, b: u32) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_colours_are_read_and_lightened_for_dark() {
        assert_eq!(parse("#1F77B4"), Some(0x1F77B4));
        assert_eq!(parse("grey70"), Some(0xB3B3B3));
        assert_eq!(parse("red"), None);
        // D3's blue takes the data explorer's step.
        assert_eq!(dark_step(0x1F77B4), 0x59AAEB);
        // Okabe and Ito's blue is lightened until it reads.
        let blue = dark_step(0x0072B2);
        assert!(contrast(blue, DARK_SURFACE) >= DARK_CONTRAST);
        // A colour that already reads stays.
        assert_eq!(dark_step(0xE69F00), 0xE69F00);
    }
}
