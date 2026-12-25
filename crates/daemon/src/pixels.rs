//! How many pixels wide and high a picture in an output is, read from the
//! start of its file without drawing it. A page can then leave the
//! picture's place before the picture itself is there.

/// The width and height of the picture `text` holds in base64: a PNG, a GIF
/// or a JPEG, told by its first bytes; `None` for anything else.
pub fn of(text: &str) -> Option<[u32; 2]> {
    // As much base64 as holds a header's 48 bytes (IRkernel breaks lines).
    let start = text.chars().filter(|c| !c.is_ascii_whitespace());
    let start = sandhill_proto::decode_base64(&start.take(64).collect::<String>()).ok()?;
    let size = png(&start).or_else(|| gif(&start)).or_else(|| {
        // Its size follows what a camera or a program wrote first.
        let whole = start.starts_with(JPEG);
        whole.then(|| jpeg(&sandhill_proto::decode_base64(text).ok()?))?
    })?;
    (size[0] > 0 && size[1] > 0).then_some(size)
}

/// How a JPEG file starts.
const JPEG: &[u8] = b"\xff\xd8";

fn png(bytes: &[u8]) -> Option<[u32; 2]> {
    let header = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    let size = header.get(4..)?.strip_prefix(b"IHDR")?;
    let number = |at: usize| Some(u32::from_be_bytes(size.get(at..at + 4)?.try_into().ok()?));
    Some([number(0)?, number(4)?])
}

fn gif(bytes: &[u8]) -> Option<[u32; 2]> {
    let size = [b"GIF87a", b"GIF89a"]
        .iter()
        .find_map(|start| bytes.strip_prefix(*start))?;
    let number = |at: usize| Some(u16::from_le_bytes(size.get(at..at + 2)?.try_into().ok()?));
    Some([number(0)?.into(), number(2)?.into()])
}

/// A JPEG file is a list of segments, each a marker with its length; the
/// one that starts a frame says its size.
fn jpeg(bytes: &[u8]) -> Option<[u32; 2]> {
    let mut rest = bytes.strip_prefix(JPEG)?;
    loop {
        rest = rest.strip_prefix(b"\xff")?;
        // Any number of fill bytes may stand before a marker.
        while let Some(after) = rest.strip_prefix(b"\xff") {
            rest = after;
        }
        let (&marker, after) = rest.split_first()?;
        let number = |at: usize| Some(u16::from_be_bytes(after.get(at..at + 2)?.try_into().ok()?));
        rest = match marker {
            // Markers of their own, without a length.
            0x01 | 0xd0..=0xd7 => after,
            // The tables of Huffman and arithmetic coding, not frames.
            0xc4 | 0xc8 | 0xcc => after.get(number(0)?.into()..)?,
            0xc0..=0xcf => return Some([number(5)?.into(), number(3)?.into()]),
            // The picture itself, or its end, before any size.
            0xd8..=0xda => return None,
            _ => after.get(number(0)?.into()..)?,
        };
    }
}

#[cfg(test)]
mod tests {
    use base64::Engine;
    use proptest::prelude::*;

    use super::*;

    fn text(bytes: &[u8]) -> String {
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }

    fn png_file(width: u32, height: u32) -> Vec<u8> {
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, width, height);
        encoder.set_color(png::ColorType::Grayscale);
        let mut writer = encoder.write_header().unwrap();
        writer
            .write_image_data(&vec![0; (width * height) as usize])
            .unwrap();
        drop(writer);
        file
    }

    #[test]
    fn a_real_png_says_its_size() {
        let file = text(&png_file(70, 50));
        assert_eq!(of(&file), Some([70, 50]));
        // As IRkernel writes it, in lines.
        let lines: Vec<&str> = file
            .as_bytes()
            .chunks(10)
            .map(|line| std::str::from_utf8(line).unwrap())
            .collect();
        assert_eq!(of(&lines.join("\n")), Some([70, 50]));
        // It has to be whole, and a picture.
        assert_eq!(of(&file[..20]), None);
        assert_eq!(of("not base64!"), None);
    }

    /// The segments before a JPEG's frame: a marker, and what it holds.
    fn segments() -> impl Strategy<Value = Vec<(u8, Vec<u8>, usize)>> {
        let marker = prop_oneof![
            Just(0xc4u8),
            Just(0xcc),
            Just(0xdb),
            Just(0xfe),
            0xe0u8..=0xef,
            Just(0x01),
        ];
        let held = proptest::collection::vec(any::<u8>(), 0..300);
        proptest::collection::vec((marker, held, 0usize..3), 0..5)
    }

    proptest! {
        /// Whatever stands before the size in a file, the size is read.
        #[test]
        fn sizes_are_read(
            width in 1u16..,
            height in 1u16..,
            before in segments(),
            frame in prop_oneof![Just(0xc0u8), Just(0xc2), Just(0xc9)],
        ) {
            let wanted = Some([width.into(), height.into()]);
            let mut file = b"\xff\xd8".to_vec();
            for (marker, held, fill) in before {
                file.extend(vec![0xff; fill + 1]);
                file.push(marker);
                if marker != 0x01 {
                    file.extend((held.len() as u16 + 2).to_be_bytes());
                    file.extend(held);
                }
            }
            file.extend([0xff, frame, 0, 11, 8]);
            file.extend(height.to_be_bytes());
            file.extend(width.to_be_bytes());
            prop_assert_eq!(of(&text(&file)), wanted);

            let mut file = b"GIF89a".to_vec();
            file.extend(width.to_le_bytes());
            file.extend(height.to_le_bytes());
            prop_assert_eq!(of(&text(&file)), wanted);

            let mut file = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
            file.extend(u32::from(width).to_be_bytes());
            file.extend(u32::from(height).to_be_bytes());
            prop_assert_eq!(of(&text(&file)), wanted);
        }

        /// Whatever a kernel calls a picture is read without a panic, and a
        /// size is never nothing.
        #[test]
        fn anything_is_read(
            start in prop_oneof![
                Just(&b""[..]), Just(&b"\xff\xd8\xff"[..]), Just(&b"GIF89a"[..]),
                Just(&b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"[..]),
            ],
            rest in proptest::collection::vec(any::<u8>(), 0..400),
        ) {
            let file = text(&[start, &rest].concat());
            if let Some([width, height]) = of(&file) {
                prop_assert!(width > 0 && height > 0);
            }
        }
    }
}
