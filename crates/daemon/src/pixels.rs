//! How many pixels wide and high a picture is, read from the start of its
//! file without drawing it: one in an output, or a file of the project
//! (`stat_files`). A page can then leave the picture's place before the
//! picture itself is there.

use std::io::{BufReader, Cursor, Read, Seek};

/// The width and height of the picture `text` holds in base64: a PNG, a GIF
/// or a JPEG, told by its first bytes; `None` for anything else.
pub fn of(text: &str) -> Option<[u32; 2]> {
    // As much base64 as holds a header's 48 bytes (IRkernel breaks lines).
    let start = text.chars().filter(|c| !c.is_ascii_whitespace());
    let start = sandhill_proto::decode_base64(&start.take(64).collect::<String>()).ok()?;
    if start.starts_with(JPEG) {
        // Its size follows what a camera or a program wrote first.
        return of_file(Cursor::new(sandhill_proto::decode_base64(text).ok()?));
    }
    of_file(Cursor::new(start))
}

/// As [`of`], for an open file of any length: only what stands before its
/// size is read.
pub fn of_file(file: impl Read + Seek) -> Option<[u32; 2]> {
    let mut file = BufReader::with_capacity(4096, file);
    let mut start = Vec::new();
    file.by_ref().take(48).read_to_end(&mut start).ok()?;
    let size = png(&start).or_else(|| gif(&start)).or_else(|| {
        let rest = start.starts_with(JPEG).then_some(2 - start.len() as i64)?;
        file.seek_relative(rest).ok()?;
        jpeg(&mut file)
    })?;
    (size[0] > 0 && size[1] > 0).then_some(size)
}

/// How a JPEG file starts.
const JPEG: &[u8] = b"\xff\xd8";

/// The most segments read before a JPEG's size: a phone's photo has fewer
/// than a hundred.
const MOST_SEGMENTS: usize = 2000;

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
/// one that starts a frame says its size. `file` stands after [`JPEG`].
fn jpeg(file: &mut BufReader<impl Read + Seek>) -> Option<[u32; 2]> {
    let mut turned = None;
    for _ in 0..MOST_SEGMENTS {
        if byte(file)? != 0xff {
            return None;
        }
        // Any number of fill bytes may stand before a marker.
        let marker = file.by_ref().take(4096).bytes();
        let marker = marker.map_while(Result::ok).find(|byte| *byte != 0xff)?;
        match marker {
            // Markers of their own, without a length.
            0x01 | 0xd0..=0xd7 => continue,
            // The picture itself, or its end, before any size.
            0xd8..=0xda => return None,
            _ => {}
        }
        let length = usize::from(u16::from_be_bytes([byte(file)?, byte(file)?]));
        let held = length.checked_sub(2)?;
        // The tables of Huffman and arithmetic coding are no frames.
        let frame = matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc);
        if !frame && (marker != 0xe1 || turned.is_some()) {
            file.seek_relative(held as i64).ok()?;
            continue;
        }
        let mut segment = Vec::new();
        file.by_ref()
            .take(held as u64)
            .read_to_end(&mut segment)
            .ok()?;
        if !frame {
            turned = quarter_turned(&segment);
            continue;
        }
        let number = |at: usize| {
            Some(u16::from_be_bytes(
                segment.get(at..at + 2)?.try_into().ok()?,
            ))
        };
        let (height, width) = (number(1)?.into(), number(3)?.into());
        return Some(match turned {
            Some(true) => [height, width],
            _ => [width, height],
        });
    }
    None
}

fn byte(file: &mut impl Read) -> Option<u8> {
    let mut byte = [0];
    file.read_exact(&mut byte).ok()?;
    Some(byte[0])
}

/// Whether a photo is shown a quarter turned, as a camera held upright says
/// in the photo's EXIF `segment` (orientations 5 to 8); `None` when it is
/// another segment or says nothing.
fn quarter_turned(segment: &[u8]) -> Option<bool> {
    let tiff = segment.strip_prefix(b"Exif\0\0")?;
    let little = match tiff.get(..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let short = |at: usize| {
        let two = tiff.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if little {
            u16::from_le_bytes(two)
        } else {
            u16::from_be_bytes(two)
        })
    };
    let (high, low) = (usize::from(short(4)?), usize::from(short(6)?));
    let list = if little {
        high | low << 16
    } else {
        high << 16 | low
    };
    // Twelve bytes each: a tag, its type, how many, and the value.
    let tags = (0..usize::from(short(list)?)).map(|n| list + 2 + n * 12);
    let orientation = tags
        .map_while(|at| Some((short(at)?, short(at + 8)?)))
        .find(|(tag, _)| *tag == 0x0112)?;
    Some((5..=8).contains(&orientation.1))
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
        assert_eq!(of_file(Cursor::new(png_file(70, 50))), Some([70, 50]));
        // It has to be whole, and a picture.
        assert_eq!(of(&file[..20]), None);
        assert_eq!(of("not base64!"), None);
    }

    /// An EXIF segment whose tags are `orientation`'s and one before it.
    fn exif(little: bool, orientation: u16) -> Vec<u8> {
        let short = |n: u16| {
            if little {
                n.to_le_bytes()
            } else {
                n.to_be_bytes()
            }
        };
        let long = |n: u32| {
            if little {
                n.to_le_bytes()
            } else {
                n.to_be_bytes()
            }
        };
        let mut held = b"Exif\0\0".to_vec();
        held.extend(if little { b"II" } else { b"MM" });
        held.extend(short(42));
        held.extend(long(8));
        held.extend(short(2));
        for (tag, value) in [(0x0100, 6), (0x0112, orientation)] {
            held.extend(short(tag));
            held.extend(short(3));
            held.extend(long(1));
            held.extend(short(value));
            held.extend([0, 0]);
        }
        held
    }

    /// A file that says how much of it was read.
    struct Counted(Cursor<Vec<u8>>, std::rc::Rc<std::cell::Cell<usize>>);

    impl Read for Counted {
        fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
            let read = self.0.read(into)?;
            self.1.set(self.1.get() + read);
            Ok(read)
        }
    }

    impl Seek for Counted {
        fn seek(&mut self, to: std::io::SeekFrom) -> std::io::Result<u64> {
            self.0.seek(to)
        }
    }

    #[test]
    fn a_long_file_is_not_read_whole() {
        let read = std::rc::Rc::new(std::cell::Cell::new(0));
        let size = |file: Vec<u8>| {
            read.set(0);
            let size = of_file(Counted(Cursor::new(file), read.clone()));
            (size, read.get() < 200_000)
        };
        let mut photo = b"\xff\xd8".to_vec();
        for _ in 0..30 {
            photo.extend(b"\xff\xe2\xff\xff");
            photo.extend(vec![0; 0xfffd]);
        }
        photo.extend(b"\xff\xc0\x00\x0b\x08\x00\x32\x00\x46");
        photo.extend(vec![0; 5_000_000]);
        assert_eq!(size(photo), (Some([70, 50]), true));
        let mut plot = png_file(70, 50);
        plot.extend(vec![0; 5_000_000]);
        assert_eq!(size(plot), (Some([70, 50]), true));
        // Segments without end, and fill bytes without end.
        let mut none = b"\xff\xd8".to_vec();
        none.extend(b"\xff\xe2\x00\x02".repeat(1_000_000));
        assert_eq!(size(none), (None, true));
        let mut none = b"\xff\xd8".to_vec();
        none.extend(vec![0xff; 5_000_000]);
        assert_eq!(size(none), (None, true));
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
            turn in proptest::option::of((any::<bool>(), 1u16..=8)),
            frame in prop_oneof![Just(0xc0u8), Just(0xc2), Just(0xc9)],
        ) {
            let wanted = Some([width.into(), height.into()]);
            let mut file = b"\xff\xd8".to_vec();
            if let Some((little, orientation)) = turn {
                let held = exif(little, orientation);
                file.extend([0xff, 0xe1]);
                file.extend((held.len() as u16 + 2).to_be_bytes());
                file.extend(held);
            }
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
            // A photo of a camera held upright is as high as it says wide.
            let upright = turn.is_some_and(|(_, orientation)| orientation > 4);
            let turned = Some([height.into(), width.into()]);
            let seen = if upright { turned } else { wanted };
            prop_assert_eq!(of(&text(&file)), seen);
            prop_assert_eq!(of_file(Cursor::new(file)), seen);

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
                Just(&b"\xff\xd8\xff\xe1\x01\x00Exif\0\0II"[..]),
                Just(&b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"[..]),
            ],
            rest in proptest::collection::vec(any::<u8>(), 0..400),
        ) {
            let file = [start, &rest].concat();
            let read = of(&text(&file));
            prop_assert_eq!(of_file(Cursor::new(file)), read);
            if let Some([width, height]) = read {
                prop_assert!(width > 0 && height > 0);
            }
        }
    }
}
