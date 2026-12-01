//! What the image view draws, worked out without a window: each channel's
//! colour, the channels mixed additively into one picture with their
//! brightness ranges, a channel's histogram, the scale bar's length and
//! how numbers read. Raw values stay as they came from the daemon (`f32`
//! here: whole numbers up to 2^24 stay exact), so a brightness change only
//! mixes again.

use sandhill_proto::{ImageChannel, ImageRange};

/// The reader's suggestion from a dye's wavelength (`readers.py`'s
/// `channel`), for channels whose file gave a wavelength but no colour.
pub fn wavelength_colour(nm: f64) -> &'static str {
    if nm < 490.0 {
        "#596bff"
    } else if nm < 565.0 {
        "#39df69"
    } else if nm < 590.0 {
        "#ffd459"
    } else if nm < 640.0 {
        "#ff5273"
    } else {
        "#db67f5"
    }
}

/// Colours for channels with neither a colour nor a wavelength, in order:
/// green and magenta for two channels, which colour-blind readers can tell
/// apart (`docs/design/immunostaining-plan.md`, section 8); white for one.
fn fallback_colour(index: usize, count: usize) -> &'static str {
    match count {
        1 => "#ffffff",
        2 => ["#39df69", "#db67f5"][index % 2],
        _ => ["#596bff", "#39df69", "#ff5273", "#ffd459", "#db67f5"][index % 5],
    }
}

/// `#rrggbb` (or `#rgb`, `#rrggbbaa`) as red, green and blue from 0 to 1.
pub fn parse_hex(hex: &str) -> Option<[f32; 3]> {
    let digits = hex.trim().strip_prefix('#')?;
    let value = |s: &str| u8::from_str_radix(s, 16).ok().map(|v| f32::from(v) / 255.0);
    match digits.len() {
        3 => {
            let d: Vec<String> = digits.chars().map(|c| format!("{c}{c}")).collect();
            Some([value(&d[0])?, value(&d[1])?, value(&d[2])?])
        }
        6 | 8 => Some([
            value(digits.get(0..2)?)?,
            value(digits.get(2..4)?)?,
            value(digits.get(4..6)?)?,
        ]),
        _ => None,
    }
}

/// A channel's colour: the file's (or the marker's) suggestion, else one
/// from its wavelength, else one by its place. Data colours, never the
/// accent.
pub fn channel_colour(channel: &ImageChannel, index: usize, count: usize) -> [f32; 3] {
    channel
        .colour
        .as_deref()
        .and_then(parse_hex)
        .or_else(|| {
            channel
                .emission_nm
                .or(channel.excitation_nm)
                .and_then(|nm| parse_hex(wavelength_colour(nm)))
        })
        .unwrap_or_else(|| parse_hex(fallback_colour(index, count)).unwrap_or([1.0; 3]))
}

/// The colour as `#rrggbb`, for swatches.
pub fn hex_of(rgb: [f32; 3]) -> String {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}",
        byte(rgb[0]),
        byte(rgb[1]),
        byte(rgb[2])
    )
}

/// The channel's significant bits: what the file says it uses, else what
/// it stores.
pub fn bits(channel: &ImageChannel) -> u8 {
    channel.bit_depth.unwrap_or(channel.stored_bits)
}

/// The top step of a channel's bit depth (4,095 for 12-bit): a value
/// there is saturated. None for floating-point or 32-bit data, which have
/// no top step to sit on.
pub fn top_step(channel: &ImageChannel) -> Option<f64> {
    let bits = bits(channel);
    (1..=24)
        .contains(&bits)
        .then(|| f64::from((1_u32 << bits) - 1))
}

/// How one channel takes part in a mix.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChannelMix {
    pub rgb: [f32; 3],
    pub low: f32,
    pub high: f32,
    pub on: bool,
}

impl ChannelMix {
    pub fn new(rgb: [f32; 3], range: ImageRange, on: bool) -> Self {
        ChannelMix {
            rgb,
            low: range.low as f32,
            high: range.high as f32,
            on,
        }
    }

    /// A raw value's share of the channel's colour: 0 at or below low, 1
    /// at or above high, straight between.
    pub fn level(&self, value: f32) -> f32 {
        if !value.is_finite() {
            return 0.0;
        }
        if self.high <= self.low {
            return if value >= self.high { 1.0 } else { 0.0 };
        }
        ((value - self.low) / (self.high - self.low)).clamp(0.0, 1.0)
    }
}

/// Mixes `planes` (one per channel, `width * height` raw values each, row
/// by row) into straight 8-bit RGBA: each channel switched on adds its
/// colour times its level, the sum clipped at white; black where nothing
/// shines, never transparent.
pub fn mix(width: usize, height: usize, planes: &[&[f32]], channels: &[ChannelMix]) -> Vec<u8> {
    let n = width * height;
    let mut sum = vec![0.0_f32; n * 3];
    for (plane, channel) in planes.iter().zip(channels) {
        if !channel.on || plane.len() < n || channel.rgb == [0.0; 3] {
            continue;
        }
        let [r, g, b] = channel.rgb;
        let (low, high) = (channel.low, channel.high);
        let scale = if high > low { 1.0 / (high - low) } else { 0.0 };
        for (i, &value) in plane[..n].iter().enumerate() {
            let t = if scale > 0.0 {
                ((value - low) * scale).clamp(0.0, 1.0)
            } else if value >= high {
                1.0
            } else {
                0.0
            };
            // NaN clamps to NaN; it adds nothing.
            if t > 0.0 {
                sum[i * 3] += r * t;
                sum[i * 3 + 1] += g * t;
                sum[i * 3 + 2] += b * t;
            }
        }
    }
    let mut out = vec![0_u8; n * 4];
    for i in 0..n {
        for c in 0..3 {
            out[i * 4 + c] = (sum[i * 3 + c].min(1.0) * 255.0).round() as u8;
        }
        out[i * 4 + 3] = 255;
    }
    out
}

/// How many bins a histogram has: one per 4 points of its 240-point width.
pub const HISTOGRAM_BINS: usize = 60;

/// Counts `values` in `bins` equal bins from 0 to `max`; values below 0
/// count in the first, above `max` in the last. Non-numbers are left out.
pub fn histogram(values: &[f32], max: f64, bins: usize) -> Vec<u32> {
    let mut counts = vec![0_u32; bins.max(1)];
    if max <= 0.0 {
        return counts;
    }
    let last = counts.len() - 1;
    let per = counts.len() as f64 / max;
    for &v in values {
        if !v.is_finite() {
            continue;
        }
        let at = (f64::from(v) * per).floor();
        let at = if at < 0.0 { 0 } else { (at as usize).min(last) };
        counts[at] += 1;
    }
    counts
}

/// The histogram's outline from 0 (bottom) to 1 (top): each bin's count
/// on a logarithmic scale, as microscope histograms are read (the
/// background's peak would hide everything else on a straight one).
pub fn histogram_heights(counts: &[u32]) -> Vec<f32> {
    let top = counts
        .iter()
        .map(|&c| (f64::from(c)).ln_1p())
        .fold(0.0, f64::max);
    counts
        .iter()
        .map(|&c| {
            if top > 0.0 {
                ((f64::from(c)).ln_1p() / top) as f32
            } else {
                0.0
            }
        })
        .collect()
}

/// The histogram as SVG markup, `width` × `height`: the counts filled in
/// `fill` (at 55%), what lies outside low..high shaded in `shade` (at
/// 60%), and the two ends as lines in `line`. Colours are `#rrggbb`.
pub fn histogram_svg(
    heights: &[f32],
    range: ImageRange,
    max: f64,
    (width, height): (f32, f32),
    (fill, shade, line): (&str, &str, &str),
) -> String {
    let mut path = format!("M0,{height:.1}");
    let n = heights.len().max(1);
    for (i, h) in heights.iter().enumerate() {
        let x0 = width * i as f32 / n as f32;
        let x1 = width * (i + 1) as f32 / n as f32;
        let y = height - h.clamp(0.0, 1.0) * (height - 2.0);
        path.push_str(&format!(" L{x0:.1},{y:.1} L{x1:.1},{y:.1}"));
    }
    path.push_str(&format!(" L{width:.1},{height:.1} Z"));
    let at = |v: f64| {
        if max > 0.0 {
            ((v / max) as f32).clamp(0.0, 1.0) * width
        } else {
            0.0
        }
    };
    let (a, b) = (at(range.low), at(range.high));
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\" preserveAspectRatio=\"none\">\
<path d=\"{path}\" fill=\"{fill}\" fill-opacity=\"0.55\"/>\
<rect x=\"0\" y=\"0\" width=\"{a:.1}\" height=\"{height}\" fill=\"{shade}\" fill-opacity=\"0.6\"/>\
<rect x=\"{b:.1}\" y=\"0\" width=\"{w2:.1}\" height=\"{height}\" fill=\"{shade}\" fill-opacity=\"0.6\"/>\
<line x1=\"{a:.1}\" y1=\"0\" x2=\"{a:.1}\" y2=\"{height}\" stroke=\"{line}\" stroke-width=\"1.5\"/>\
<line x1=\"{b:.1}\" y1=\"0\" x2=\"{b:.1}\" y2=\"{height}\" stroke=\"{line}\" stroke-width=\"1.5\"/></svg>",
        w2 = (width - b).max(0.0),
    )
}

/// The scale bar for a picture showing `shown_um` micrometres across: a
/// round length (1, 2 or 5 times a power of ten) close to a sixth of it.
pub fn scale_length(shown_um: f64) -> Option<f64> {
    if !(shown_um.is_finite() && shown_um > 0.0) {
        return None;
    }
    let target = shown_um / 6.0;
    let power = 10_f64.powf(target.log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .iter()
        .map(|m| m * power)
        .min_by(|a, b| (a / target).ln().abs().total_cmp(&(b / target).ln().abs()))
}

/// A length in µm as the scale bar names it: "50 µm", "0.5 µm".
pub fn micrometres(um: f64) -> String {
    format!("{} µm", short(um))
}

/// A number with at most one decimal, none when whole: "11", "4.5",
/// "0.31" keeps two below 1.
pub fn short(value: f64) -> String {
    if (value - value.round()).abs() < 1e-9 {
        return format!("{}", value.round() as i64);
    }
    let text = if value.abs() < 1.0 {
        format!("{value:.2}")
    } else {
        format!("{value:.1}")
    };
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// A whole number with thousands separators: "4,095".
pub fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// A raw value as the view shows it: whole numbers grouped ("1,836"),
/// others with three significant decimals ("0.531").
pub fn raw(value: f64) -> String {
    if !value.is_finite() {
        return "–".into();
    }
    if (value - value.round()).abs() < 1e-9 && value.abs() < 1e15 {
        let n = value.round();
        let sign = if n < 0.0 { "-" } else { "" };
        return format!("{sign}{}", grouped(n.abs() as u64));
    }
    let text = format!("{value:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn channel(colour: Option<&str>, emission: Option<f64>) -> ImageChannel {
        ImageChannel {
            name: None,
            dye: None,
            excitation_nm: None,
            emission_nm: emission,
            colour: colour.map(str::to_string),
            bit_depth: Some(12),
            stored_bits: 16,
            settings: BTreeMap::new(),
        }
    }

    #[test]
    fn colours_come_from_the_file_then_the_wavelength_then_the_place() {
        assert_eq!(
            channel_colour(&channel(Some("#ff0000"), Some(461.0)), 0, 3),
            [1.0, 0.0, 0.0]
        );
        // The reader's own table, so the Guide and the view agree.
        assert_eq!(
            hex_of(channel_colour(&channel(None, Some(461.0)), 0, 3)),
            "#596bff"
        );
        assert_eq!(
            hex_of(channel_colour(&channel(None, Some(520.0)), 0, 3)),
            "#39df69"
        );
        assert_eq!(
            hex_of(channel_colour(&channel(None, Some(668.0)), 0, 3)),
            "#db67f5"
        );
        // Two channels without either: green and magenta.
        assert_eq!(
            hex_of(channel_colour(&channel(None, None), 0, 2)),
            "#39df69"
        );
        assert_eq!(
            hex_of(channel_colour(&channel(None, None), 1, 2)),
            "#db67f5"
        );
        assert_eq!(
            hex_of(channel_colour(&channel(None, None), 0, 1)),
            "#ffffff"
        );
        assert_eq!(parse_hex("#abc"), parse_hex("#aabbcc"));
        assert_eq!(parse_hex("red"), None);
    }

    #[test]
    fn the_top_step_follows_the_significant_bits() {
        assert_eq!(top_step(&channel(None, None)), Some(4095.0));
        let mut float = channel(None, None);
        float.bit_depth = None;
        float.stored_bits = 32;
        assert_eq!(top_step(&float), None);
        let mut eight = channel(None, None);
        eight.bit_depth = Some(8);
        assert_eq!(top_step(&eight), Some(255.0));
    }

    fn range(low: f64, high: f64) -> ImageRange {
        ImageRange { low, high }
    }

    #[test]
    fn channels_mix_additively_within_their_ranges() {
        let red = ChannelMix::new([1.0, 0.0, 0.0], range(100.0, 300.0), true);
        let green = ChannelMix::new([0.0, 1.0, 0.0], range(0.0, 10.0), true);
        // Pixel 0: red below low, green at high. Pixel 1: red halfway,
        // green above high (clipped). Pixel 2: red above high.
        let reds = [50.0, 200.0, 900.0];
        let greens = [10.0, 99.0, 0.0];
        let rgba = mix(3, 1, &[&reds, &greens], &[red, green]);
        assert_eq!(&rgba[0..4], &[0, 255, 0, 255]);
        assert_eq!(&rgba[4..8], &[128, 255, 0, 255]);
        assert_eq!(&rgba[8..12], &[255, 0, 0, 255]);
    }

    #[test]
    fn overlapping_colours_clip_at_white_and_a_channel_off_adds_nothing() {
        let a = ChannelMix::new([0.8, 0.8, 0.8], range(0.0, 1.0), true);
        let b = ChannelMix::new([0.8, 0.8, 0.8], range(0.0, 1.0), true);
        let both = mix(1, 1, &[&[1.0], &[1.0]], &[a, b]);
        assert_eq!(both, vec![255, 255, 255, 255]);
        let off = ChannelMix { on: false, ..b };
        let one = mix(1, 1, &[&[1.0], &[1.0]], &[a, off]);
        assert_eq!(one, vec![204, 204, 204, 255]);
        // Nothing on: black, never transparent.
        let none = mix(1, 1, &[&[1.0]], &[ChannelMix { on: false, ..a }]);
        assert_eq!(none, vec![0, 0, 0, 255]);
        // A missing value adds nothing.
        assert_eq!(mix(1, 1, &[&[f32::NAN]], &[a]), vec![0, 0, 0, 255]);
    }

    #[test]
    fn an_empty_range_is_a_threshold() {
        let c = ChannelMix::new([1.0, 1.0, 1.0], range(5.0, 5.0), true);
        assert_eq!(c.level(4.0), 0.0);
        assert_eq!(c.level(5.0), 1.0);
        assert_eq!(mix(2, 1, &[&[4.0, 6.0]], &[c])[4], 255);
    }

    #[test]
    fn the_histogram_counts_from_zero_to_the_top_step() {
        let values = [0.0, 1.0, 2047.0, 2048.0, 4095.0, 9000.0, -3.0, f32::NAN];
        let counts = histogram(&values, 4095.0, 2);
        assert_eq!(counts, vec![4, 3]);
        let heights = histogram_heights(&[0, 1, 100]);
        assert_eq!(heights[0], 0.0);
        assert!(heights[1] > 0.1 && heights[1] < heights[2]);
        assert_eq!(heights[2], 1.0);
        let svg = histogram_svg(
            &heights,
            range(1000.0, 3000.0),
            4000.0,
            (240.0, 30.0),
            ("#888888", "#222222", "#ffffff"),
        );
        assert!(svg.contains("x1=\"60.0\""), "{svg}");
        assert!(svg.contains("x1=\"180.0\""), "{svg}");
    }

    #[test]
    fn the_scale_bar_is_a_round_sixth() {
        // The drawings' 317 µm field: 50 µm.
        assert_eq!(scale_length(317.0), Some(50.0));
        // 676 µm (a 2048-pixel Nikon field at 0.33 µm): 100 µm.
        assert_eq!(scale_length(676.0), Some(100.0));
        assert_eq!(scale_length(240.0), Some(50.0));
        assert_eq!(scale_length(1200.0), Some(200.0));
        assert_eq!(scale_length(3.0), Some(0.5));
        assert_eq!(scale_length(0.0), None);
        assert_eq!(micrometres(50.0), "50 µm");
        assert_eq!(micrometres(0.5), "0.5 µm");
    }

    #[test]
    fn numbers_read_as_the_drawings() {
        assert_eq!(grouped(4095), "4,095");
        assert_eq!(grouped(65535), "65,535");
        assert_eq!(raw(1836.0), "1,836");
        assert_eq!(raw(0.5312), "0.531");
        assert_eq!(raw(-12.0), "-12");
        assert_eq!(short(11.0), "11");
        assert_eq!(short(4.0), "4");
        assert_eq!(short(0.31), "0.31");
        assert_eq!(short(1.25), "1.2");
    }
}
