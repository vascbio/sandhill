//! Save's TIFF (`docs/design/stats-graphs-plan.md`, Q1076 and Q1104): the
//! kernel draws the figure as a PNG at the size and resolution asked for,
//! and the daemon writes it again as a TIFF, compressed without loss (LZW),
//! 8 bits a colour in RGB, with the resolution in dots per inch, which
//! journals read. R is never asked for a TIFF: its `tiff()` is missing from
//! some builds of R (Homebrew's among them).

use std::fs::{self, File};
use std::io::{BufWriter, Cursor, Seek, Write};
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};
use png::{BitDepth, ColorType, Transformations};
use tiff::encoder::{Compression, Rational, TiffEncoder, colortype::RGB8};
use tiff::tags::{ExtraSamples, ResolutionUnit};

/// What the kernel draws for a figure saved as `format`: a TIFF as a PNG,
/// anything else as asked.
pub fn drawn_format(format: &str) -> &str {
    if format == "tiff" { "png" } else { format }
}

/// Writes the PNG at `png` again as a TIFF at `tiff`, at `dpi` dots per
/// inch. Nothing is left at `tiff` when it fails.
pub fn convert(png: &Path, tiff: &Path, dpi: u32) -> Result<()> {
    let drawn = fs::read(png).context("The drawn figure couldn't be read.")?;
    let file = File::create(tiff).with_context(|| format!("Could not save {}.", tiff.display()))?;
    let mut out = BufWriter::new(file);
    let written = encode(&drawn, dpi, &mut out).and_then(|()| Ok(out.flush()?));
    if written.is_err() {
        drop(out);
        let _ = fs::remove_file(tiff);
    }
    written.with_context(|| format!("Could not save {} as a TIFF.", tiff.display()))
}

/// The PNG `png` as a TIFF into `out`: LZW, 8-bit RGB, with its alpha only
/// when something in it is see-through (R's and matplotlib's figures on
/// white have none), and `dpi` as its resolution.
pub fn encode(png: &[u8], dpi: u32, out: impl Write + Seek) -> Result<()> {
    ensure!(dpi > 0, "A TIFF needs a resolution.");
    // The picture was just drawn at the size asked for; only its pixels
    // are held, so the decoder's own limit on extra chunks can go.
    let mut decoder =
        png::Decoder::new_with_limits(Cursor::new(png), png::Limits { bytes: usize::MAX });
    // Palettes and fewer than 8 bits widened, 16 bits narrowed: always
    // 8-bit grey or RGB, with or without alpha.
    decoder.set_transformations(Transformations::EXPAND | Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .context("The drawn figure isn't a PNG.")?;
    let mut pixels = vec![
        0;
        reader
            .output_buffer_size()
            .context("The drawn figure is too large.")?
    ];
    let frame = reader
        .next_frame(&mut pixels)
        .context("The drawn figure couldn't be read.")?;
    pixels.truncate(frame.buffer_size());
    ensure!(
        frame.bit_depth == BitDepth::Eight,
        "The drawn figure has {:?} bits a colour.",
        frame.bit_depth
    );
    // RGB, or RGBA when `with_alpha`.
    let (mut pixels, with_alpha) = match frame.color_type {
        ColorType::Rgb => (pixels, false),
        ColorType::Rgba => (pixels, true),
        ColorType::Grayscale => (pixels.iter().flat_map(|&g| [g, g, g]).collect(), false),
        ColorType::GrayscaleAlpha => (
            pixels
                .as_chunks::<2>()
                .0
                .iter()
                .flat_map(|&[grey, alpha]| [grey, grey, grey, alpha])
                .collect(),
            true,
        ),
        ColorType::Indexed => bail!("The drawn figure's palette wasn't widened."),
    };
    let alpha = with_alpha && pixels.as_chunks::<4>().0.iter().any(|p| p[3] != u8::MAX);
    if with_alpha && !alpha {
        // Opaque: its alpha says nothing, so RGB alone.
        let count = pixels.len() / 4;
        for at in 0..count {
            pixels.copy_within(at * 4..at * 4 + 3, at * 3);
        }
        pixels.truncate(count * 3);
    }
    let mut tiff = TiffEncoder::new(out)?.with_compression(Compression::Lzw);
    let mut image = tiff.new_image::<RGB8>(frame.width, frame.height)?;
    if alpha {
        image.extra_samples(&[ExtraSamples::UnassociatedAlpha])?;
    }
    image.resolution(ResolutionUnit::Inch, Rational { n: dpi, d: 1 });
    image.write_data(&pixels)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiff::decoder::{Decoder, DecodingResult, ifd::Value};
    use tiff::tags::{CompressionMethod, Tag};

    /// `pixels` (`color`, 8 bits) as a PNG.
    fn png(width: u32, height: u32, color: ColorType, pixels: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(color);
        encoder.set_depth(BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(pixels).unwrap();
        writer.finish().unwrap();
        bytes
    }

    /// What a TIFF holds: its size, colours, pixels, resolution (dots per
    /// inch, and whether in inches) and compression.
    struct Read {
        size: (u32, u32),
        color: tiff::ColorType,
        pixels: Vec<u8>,
        dpi: (Value, Value),
        inches: bool,
        lzw: bool,
    }

    fn read(bytes: &[u8]) -> Read {
        let mut tiff = Decoder::new(Cursor::new(bytes)).unwrap();
        let size = tiff.dimensions().unwrap();
        let color = tiff.colortype().unwrap();
        let dpi = (
            tiff.get_tag(Tag::XResolution).unwrap(),
            tiff.get_tag(Tag::YResolution).unwrap(),
        );
        let inches = tiff.get_tag_u32(Tag::ResolutionUnit).unwrap() == 2;
        let lzw = tiff.get_tag_u32(Tag::Compression).unwrap()
            == u32::from(CompressionMethod::LZW.to_u16());
        let DecodingResult::U8(pixels) = tiff.read_image().unwrap() else {
            panic!("not 8 bits a colour");
        };
        Read {
            size,
            color,
            pixels,
            dpi,
            inches,
            lzw,
        }
    }

    fn tiff_of(png: &[u8], dpi: u32) -> Read {
        let mut out = Cursor::new(Vec::new());
        encode(png, dpi, &mut out).unwrap();
        read(out.get_ref())
    }

    /// A small figure's worth of pixels: a gradient with lines across it.
    fn rgb(width: u32, height: u32) -> Vec<u8> {
        (0..width * height)
            .flat_map(|i| {
                let (x, y) = (i % width, i / width);
                if y % 7 == 0 {
                    [20, 30, 40]
                } else {
                    [(x * 255 / width) as u8, (y * 255 / height) as u8, 200]
                }
            })
            .collect()
    }

    #[test]
    fn a_png_comes_back_as_the_same_pixels_at_its_resolution() {
        let (w, h) = (97, 61);
        let pixels = rgb(w, h);
        let back = tiff_of(&png(w, h, ColorType::Rgb, &pixels), 600);
        assert_eq!(back.size, (w, h));
        assert_eq!(back.color, tiff::ColorType::RGB(8));
        assert_eq!(back.pixels, pixels);
        assert_eq!(back.dpi, (Value::Rational(600, 1), Value::Rational(600, 1)));
        assert!(back.inches, "the resolution is in inches");
        assert!(back.lzw, "compressed without loss");
    }

    #[test]
    fn an_opaque_alpha_is_dropped_and_a_see_through_one_kept() {
        let (w, h) = (40, 30);
        let opaque: Vec<u8> = rgb(w, h)
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&[r, g, b]| [r, g, b, 255])
            .collect();
        // matplotlib's figures: RGBA, every pixel opaque.
        let back = tiff_of(&png(w, h, ColorType::Rgba, &opaque), 300);
        assert_eq!(back.color, tiff::ColorType::RGB(8));
        assert_eq!(back.pixels, rgb(w, h));
        assert_eq!(back.dpi.0, Value::Rational(300, 1));
        // A see-through background keeps its alpha.
        let mut clear = opaque.clone();
        clear[3] = 0;
        let back = tiff_of(&png(w, h, ColorType::Rgba, &clear), 300);
        assert_eq!(back.color, tiff::ColorType::RGBA(8));
        assert_eq!(back.pixels, clear);
    }

    #[test]
    fn grey_and_palettes_become_rgb() {
        let (w, h) = (16, 9);
        let grey: Vec<u8> = (0..w * h).map(|i| (i * 7 % 256) as u8).collect();
        let back = tiff_of(&png(w, h, ColorType::Grayscale, &grey), 1200);
        assert_eq!(back.color, tiff::ColorType::RGB(8));
        let widened: Vec<u8> = grey.iter().flat_map(|&g| [g, g, g]).collect();
        assert_eq!(back.pixels, widened);
        assert_eq!(back.dpi.1, Value::Rational(1200, 1));
        // R's cairo device writes a palette when a figure has few colours.
        let palette = [255, 255, 255, 230, 75, 53, 77, 187, 213];
        let index: Vec<u8> = (0..w * h).map(|i| (i % 3) as u8).collect();
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, w, h);
            encoder.set_color(ColorType::Indexed);
            encoder.set_depth(BitDepth::Eight);
            encoder.set_palette(&palette[..]);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&index).unwrap();
            writer.finish().unwrap();
        }
        let back = tiff_of(&bytes, 300);
        assert_eq!(back.color, tiff::ColorType::RGB(8));
        let expected: Vec<u8> = index
            .iter()
            .flat_map(|&i| palette[usize::from(i) * 3..usize::from(i) * 3 + 3].to_vec())
            .collect();
        assert_eq!(back.pixels, expected);
    }

    #[test]
    fn a_failed_conversion_leaves_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let drawn = dir.path().join("drawn.png");
        let tiff = dir.path().join("figure.tiff");
        fs::write(&drawn, b"not a png").unwrap();
        assert!(convert(&drawn, &tiff, 600).is_err());
        assert!(!tiff.exists());
        let (w, h) = (20, 10);
        fs::write(&drawn, png(w, h, ColorType::Rgb, &rgb(w, h))).unwrap();
        convert(&drawn, &tiff, 600).unwrap();
        let back = read(&fs::read(&tiff).unwrap());
        assert_eq!((back.size, back.pixels), ((w, h), rgb(w, h)));
    }

    #[test]
    fn only_a_tiff_is_drawn_as_something_else() {
        assert_eq!(drawn_format("tiff"), "png");
        for format in ["png", "svg", "pdf"] {
            assert_eq!(drawn_format(format), format);
        }
    }
}
