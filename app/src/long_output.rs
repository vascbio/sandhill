//! A long text output drawn in pieces, of which only those near the screen
//! are laid out (`docs/design/performance-plan.md`, phase 3; Juanjose,
//! 2026-12-13, Q1281).
//!
//! An output was one text, and macOS measured all of it at once: 39,377
//! printed lines held the window for 0.3 s and took about 100 MB, and more
//! lines took longer in step. A long output is now a list of pieces of
//! [`PIECE_LINES`] lines each, lying at its full length in the scroll view
//! around it (the cell's output box, the Console's transcript), and nsh
//! makes only the pieces near that view's window. It looks as it did: the
//! pieces are cut at line ends and stack without a gap.
//!
//! The pieces select together, as one text did. What is off screen has no
//! view, so macOS can't copy it from the views: the output's whole text is
//! kept for the copy under its number ([`nsh_platform_macos::long_text`]),
//! and each piece's view says which piece of which output it is.

use std::rc::Rc;
use std::sync::Arc;

use nsh_core::prelude::*;

use crate::look;

/// An output with more lines than this is drawn in pieces. Shorter ones
/// stay one text, which costs under 10 ms to lay out.
pub const LONG_LINES: usize = 500;
/// The lines in one piece: about two of the output box's heights, so a
/// few pieces cover the screen and the room around it. A piece is longer
/// when its last line would be empty: a text's last line end draws no
/// line, so the piece goes on to the next line that has something in it.
pub const PIECE_LINES: usize = 50;

/// A long output's text and where each piece starts in it.
pub struct Pieces {
    text: Arc<str>,
    /// Each piece's first byte, and the text's length last.
    starts: Vec<usize>,
}

impl Pieces {
    /// `text` in pieces, when it has more than [`LONG_LINES`] lines.
    pub fn of(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        let mut starts = vec![0];
        let (mut lines, mut in_piece) = (0, 0);
        for (at, _) in text.match_indices('\n') {
            lines += 1;
            in_piece += 1;
            if in_piece >= PIECE_LINES && at + 1 < text.len() && at > 0 && bytes[at - 1] != b'\n' {
                starts.push(at + 1);
                in_piece = 0;
            }
        }
        if lines < LONG_LINES {
            return None;
        }
        starts.push(text.len());
        Some(Self {
            text: text.into(),
            starts,
        })
    }

    pub fn count(&self) -> usize {
        self.starts.len() - 1
    }

    /// Piece `index` without the line end that parts it from the next.
    pub fn piece(&self, index: usize) -> &str {
        let Some(range) = self.starts.get(index..index + 2) else {
            return "";
        };
        let piece = &self.text[range[0]..range[1]];
        piece.strip_suffix('\n').unwrap_or(piece)
    }
}

/// `pieces` as the output's text, in `color`.
pub fn shown(pieces: Pieces, color: AdaptiveColor) -> AnyElement {
    let pieces = Rc::new(pieces);
    let count = pieces.count();
    // The whole text, for copies that reach past the pieces on screen.
    let copies =
        nsh_platform_macos::long_text::register(pieces.text.clone(), pieces.starts.clone());
    cleanup(move || nsh_platform_macos::long_text::forget(copies));
    view()
        .selectable(true)
        .selection_color(look::text_highlight)
        .child(
            list(count, move |at| {
                let pieces = pieces.clone();
                // A view's name can't change, and each piece's says which
                // piece it is: a cell showing another piece makes its text
                // again.
                dynamic(move || {
                    let piece = at.index();
                    text(pieces.piece(piece).to_string())
                        .test_id(&nsh_platform_macos::long_text::piece_id(copies, piece))
                        .font_family(look::mono_family)
                        .text_size(move || px(look::code()))
                        .line_height(move || px(look::code_line()))
                        .text_color(color)
                        .select_text()
                })
            })
            .viewport(ListViewport::Parent)
            .estimated_item_size(move || px(PIECE_LINES as f32 * look::code_line())),
        )
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(n: usize) -> String {
        (0..n).map(|i| format!("line {i}\n")).collect()
    }

    #[test]
    fn a_short_output_stays_one_text() {
        assert!(Pieces::of(&lines(LONG_LINES - 1)).is_none());
        assert!(Pieces::of("").is_none());
    }

    #[test]
    fn the_pieces_put_together_are_the_text() {
        for (n, end) in [
            (501, ""),
            (502, ""),
            (1234, "\n"),
            (39_377, ""),
            (550, "last"),
        ] {
            let text = format!("{}{end}", lines(n));
            let text = text.trim_end_matches('\n');
            let pieces = Pieces::of(text).expect("long");
            let joined = (0..pieces.count())
                .map(|i| pieces.piece(i))
                .collect::<Vec<_>>()
                .join("\n");
            assert_eq!(joined, text, "{n} lines");
            // Every piece but the last has exactly PIECE_LINES lines.
            for i in 0..pieces.count() - 1 {
                assert_eq!(pieces.piece(i).lines().count(), PIECE_LINES, "piece {i}");
            }
            assert!(pieces.piece(pieces.count() - 1).lines().count() <= PIECE_LINES);
            assert!(!pieces.piece(pieces.count() - 1).is_empty());
            assert_eq!(pieces.piece(pieces.count()), "");
        }
    }

    /// The copy's side, in Sandhill's copy of nsh's macOS layer: what a
    /// selection from one piece to another takes from the whole text.
    #[test]
    fn a_copy_between_two_pieces_takes_what_is_between_them() {
        use nsh_platform_macos::long_text::{between, forget, register, whole};
        // Three pieces: "ab\ncd", "éf\ngh", "ij".
        let text: Arc<str> = "ab\ncd\néf\ngh\nij".into();
        let id = register(text.clone(), vec![0, 6, 13, 15]);
        assert_eq!(
            between(id, (0, 1), (2, 1)).as_deref(),
            Some("b\ncd\néf\ngh\ni")
        );
        // Backward, and inside one piece; offsets count UTF-16 units.
        assert_eq!(between(id, (1, 2), (0, 3)).as_deref(), Some("cd\néf"));
        assert_eq!(between(id, (1, 1), (1, 4)).as_deref(), Some("f\ng"));
        // A piece's end is before the line end that parts it from the next.
        assert_eq!(between(id, (0, 5), (1, 0)).as_deref(), Some("\n"));
        assert_eq!(between(id, (0, 99), (0, 0)).as_deref(), Some("ab\ncd"));
        // To the text's end, from anywhere.
        assert_eq!(
            between(id, (1, 3), (usize::MAX, u32::MAX)).as_deref(),
            Some("gh\nij")
        );
        assert_eq!(whole(id).as_deref(), Some(&*text));
        forget(id);
        assert_eq!(between(id, (0, 0), (0, 1)), None);
        assert_eq!(whole(id), None);
    }

    /// The pieces as the copy's side is given them: the same starts.
    #[test]
    fn the_pieces_starts_are_what_the_copy_is_given() {
        use nsh_platform_macos::long_text::{between, forget, register};
        let text = lines(1234);
        let text = text.trim_end_matches('\n');
        let pieces = Pieces::of(text).expect("long");
        let id = register(pieces.text.clone(), pieces.starts.clone());
        for piece in [0, 7, pieces.count() - 1] {
            assert_eq!(
                between(id, (piece, 0), (piece, u32::MAX)).as_deref(),
                Some(pieces.piece(piece)),
                "piece {piece}"
            );
        }
        forget(id);
    }

    /// A text's last line end draws no line: a piece that ended with an
    /// empty line would lose it on screen.
    #[test]
    fn no_piece_ends_with_an_empty_line() {
        let text: String = (0..2000)
            .map(|i| match i {
                49 | 50 | 99 | 300..=420 => "\n".to_string(),
                _ => format!("line {i}\n"),
            })
            .collect();
        let text = format!("\n\n{}", text.trim_end_matches('\n'));
        let pieces = Pieces::of(&text).expect("long");
        let all: Vec<&str> = (0..pieces.count()).map(|i| pieces.piece(i)).collect();
        assert_eq!(all.join("\n"), text);
        for piece in &all {
            assert!(!piece.is_empty() && !piece.ends_with('\n'), "{piece:?}");
        }
        // The run of 121 empty lines stays in one piece.
        assert!(all.iter().any(|piece| piece.lines().count() > 121));
    }
}
