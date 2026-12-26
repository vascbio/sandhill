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
//! view to copy it from, so the output gives nsh its whole text with where
//! each piece lies in it ([`SelectionDocument`], what nsh's `DiffView`
//! copies its lines from), and each piece says which it is.

use std::rc::Rc;
use std::sync::Arc;

use nsh_core::prelude::*;
use nsh_core::selection::{DocumentLine, SelectionDocument};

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

    /// What a selection takes its text from, with views or not: a line of
    /// it is a piece.
    fn document(&self) -> SelectionDocument {
        let bytes = |at: usize| u32::try_from(at).unwrap_or(u32::MAX);
        let lines = (0..self.count()).map(|index| {
            let start = self.starts[index];
            DocumentLine {
                id: bytes(index),
                key: bytes(index),
                source: 0,
                start: bytes(start),
                end: bytes(start + self.piece(index).len()),
            }
        });
        SelectionDocument::new(vec![self.text.clone()], lines.collect())
    }
}

/// `pieces` as the output's text, in `color`.
pub fn shown(pieces: Pieces, color: AdaptiveColor) -> AnyElement {
    let pieces = Rc::new(pieces);
    let count = pieces.count();
    view()
        .selectable(true)
        .__selection_document(Some(pieces.document()))
        .selection_color(look::text_highlight)
        .child(
            list(count, move |at| {
                let pieces = pieces.clone();
                // A text says once which piece it is: a cell showing
                // another piece makes its text again.
                dynamic(move || {
                    let piece = at.index();
                    text(pieces.piece(piece).to_string())
                        .font_family(look::mono_family)
                        .text_size(move || px(look::code()))
                        .line_height(move || px(look::code_line()))
                        .text_color(color)
                        .select_text()
                        .__document_line(u32::try_from(piece).unwrap_or(u32::MAX))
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

    /// A selection takes the pieces from the document, a line end between
    /// two: together they are the text, to the byte.
    #[test]
    fn a_selection_takes_the_text_from_the_pieces() {
        let text = lines(1234).replace("line 7\n", "héé 7\n\n");
        let text = text.trim_end_matches('\n');
        let pieces = Pieces::of(text).expect("long");
        let document = pieces.document();
        assert_eq!(document.len(), pieces.count());
        let all: Vec<&str> = (0..document.len()).map(|i| document.line(i)).collect();
        assert_eq!(all.join("\n"), text);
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
