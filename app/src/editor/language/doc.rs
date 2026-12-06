//! A document as a language server sees it: a script, or the cells of one
//! language of a notebook joined into one text (`app/src/editor/language/
//! virtual_doc.rs`). Cells hold UTF-8 bytes; the server and nsh's editor
//! both count UTF-16 columns, so a cell's own positions ("component" ones in
//! today's app, which counted characters) are UTF-16 here too.
use lsp_types::{Position, Range};
use std::sync::{Arc, atomic::AtomicBool};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellSource {
    pub cell: usize,
    pub text: String,
    pub line: u32,
}

#[derive(Clone, Debug)]
pub struct Document {
    pub path: String,
    pub uri: String,
    pub language: String,
    pub kind: &'static str,
    pub session: Option<String>,
    pub text: String,
    pub cells: Vec<CellSource>,
    pub alive: Arc<AtomicBool>,
    pub revision: u64,
}

impl Document {
    pub fn text_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        self.text.hash(&mut hash);
        hash.finish()
    }

    pub fn new(
        path: &str,
        language: &str,
        script: bool,
        session: Option<String>,
        sources: impl IntoIterator<Item = (usize, String)>,
    ) -> Self {
        let virtual_path = if script {
            path.to_string()
        } else {
            format!(
                "{path}.sandhill.{language}.{}",
                if language == "r" { "R" } else { "py" }
            )
        };
        let mut text = String::new();
        let mut cells = Vec::new();
        let mut line = 0;
        for (cell, source) in sources {
            if !cells.is_empty() {
                text.push_str("\n\n");
                line += 2;
            }
            let start_line = line;
            // The server receives LF, matching the editor's visible
            // lines. Keep the original bytes for range conversions.
            for (index, (row, _)) in rows(&source).enumerate() {
                if index != 0 {
                    text.push('\n');
                    line += 1;
                }
                text.push_str(row);
            }
            cells.push(CellSource {
                cell,
                text: source,
                line: start_line,
            });
        }
        Self {
            path: path.into(),
            uri: file_uri(&virtual_path),
            language: language.into(),
            kind: if script { "script" } else { "notebook" },
            session,
            text,
            cells,
            alive: Arc::new(AtomicBool::new(true)),
            revision: 0,
        }
    }

    pub fn position(&self, cell: usize, byte: usize) -> Option<Position> {
        let source = self.cells.iter().find(|source| source.cell == cell)?;
        let mut position = byte_position(&source.text, byte);
        position.line += source.line;
        Some(position)
    }

    pub fn local(&self, position: Position) -> Option<(usize, usize)> {
        self.cells.iter().find_map(|source| {
            let end = byte_position(&source.text, source.text.len());
            let local = Position::new(position.line.checked_sub(source.line)?, position.character);
            (local <= end).then(|| (source.cell, position_byte(&source.text, local)))
        })
    }

    /// Split server ranges at cell boundaries, never painting prose or separators.
    pub fn split_range(&self, range: Range) -> Vec<(usize, Range)> {
        self.cells
            .iter()
            .filter_map(|source| {
                let start = Position::new(source.line, 0);
                let mut end = byte_position(&source.text, source.text.len());
                end.line += source.line;
                let first = range.start.max(start);
                let last = range.end.min(end);
                if first > last || (first == last && range.start != range.end) {
                    return None;
                }
                let local = |p: Position| {
                    let p = Position::new(p.line - source.line, p.character);
                    component_position(&source.text, position_byte(&source.text, p))
                };
                Some((source.cell, Range::new(local(first), local(last))))
            })
            .collect()
    }

    pub fn component_range(&self, cell: usize, range: Range) -> Option<Range> {
        let (first, start) = self.local(range.start)?;
        let (last, end) = self.local(range.end)?;
        if first != cell || last != cell {
            return None;
        }
        let source = self.cells.iter().find(|source| source.cell == cell)?;
        Some(Range::new(
            component_position(&source.text, start),
            component_position(&source.text, end),
        ))
    }
}

/// The content and start byte of every line, including a final empty line.
fn rows(text: &str) -> impl Iterator<Item = (&str, usize)> {
    let mut next = Some(0);
    std::iter::from_fn(move || {
        let start = next?;
        let rest = &text[start..];
        let Some(end) = rest.find(['\r', '\n']) else {
            next = None;
            return Some((rest, start));
        };
        let ending = if rest[end..].starts_with("\r\n") {
            2
        } else {
            1
        };
        next = Some(start + end + ending);
        Some((&rest[..end], start))
    })
}

pub fn byte_position(text: &str, byte: usize) -> Position {
    let byte = text.floor_char_boundary(byte.min(text.len()));
    let (line, (row, start)) = rows(text)
        .enumerate()
        .take_while(|&(_, (_, start))| start <= byte)
        .last()
        .unwrap_or_default();
    Position::new(
        line as u32,
        row[..(byte - start).min(row.len())].encode_utf16().count() as u32,
    )
}

pub fn position_byte(text: &str, position: Position) -> usize {
    let Some((row, start)) = rows(text).nth(position.line as usize) else {
        return text.len();
    };
    let mut units = 0;
    for (byte, ch) in row.char_indices() {
        if units + ch.len_utf16() > position.character as usize {
            return start + byte;
        }
        units += ch.len_utf16();
    }
    start + row.len()
}

/// A cell's own position (UTF-16 columns, as nsh's editor counts them)
/// of byte `byte`.
pub fn component_position(text: &str, byte: usize) -> Position {
    byte_position(text, byte)
}

pub fn file_uri(path: &str) -> String {
    const FILE_URI: &percent_encoding::AsciiSet = &sandhill_daemon::url::URL_PATH.remove(b':');
    format!(
        "file://{}",
        percent_encoding::utf8_percent_encode(path, FILE_URI)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn server_positions_count_all_editor_line_endings(
            endings in prop::collection::vec(prop::sample::select(vec!["\n", "\r\n", "\r"]), 1..10),
        ) {
            let mut text = String::new();
            for ending in &endings {
                text.push_str("TP53 <- \"😀\"");
                text.push_str(ending);
            }
            let at = text.len();
            text.push_str("GAPDH <- mean(");
            let doc = Document::new("/data/genes.ipynb", "r", false, None,
                [(0, text), (1, "ACTB <- 1".into())]);
            let line = endings.len() as u32;
            let pos = Position::new(line, 0);
            prop_assert_eq!(doc.position(0, at), Some(pos));
            prop_assert_eq!(doc.local(pos), Some((0, at)));
            prop_assert_eq!(doc.position(1, 0), Some(Position::new(line + 2, 0)));
            prop_assert_eq!(doc.component_range(0, Range::new(pos, Position::new(line, 5))),
                Some(Range::new(pos, Position::new(line, 5))));
        }
    }

    #[test]
    fn a_lone_carriage_return_before_gapdh_starts_a_new_server_line() {
        let text = "TP53 <- \"😀\"\rGAPDH <- mean(";
        let at = text.find("GAPDH").unwrap();
        let doc = Document::new("/data/genes.R", "r", true, None, [(0, text.into())]);
        assert_eq!(doc.position(0, at), Some(Position::new(1, 0)));
        assert_eq!(doc.local(Position::new(1, 0)), Some((0, at)));
        assert_eq!(doc.text, text.replace('\r', "\n"));
    }

    #[test]
    fn percent_encoding_editor_file_uris() {
        assert_eq!(file_uri("/a: b+%Z~/ä.R"), "file:///a:%20b%2B%25Z~/%C3%A4.R");
    }

    /// Code a cell can hold: every kind of line ending (a lone carriage
    /// return included), characters of one to four bytes and two UTF-16
    /// units, combining marks, and no final line break or several.
    fn cell_text() -> impl Strategy<Value = String> {
        prop::collection::vec(
            prop_oneof![
                4 => prop::sample::select(vec!["TP53", "GAPDH", " <- ", "mean(", ")", "x"]),
                2 => prop::sample::select(vec!["\n", "\r\n", "\r"]),
                1 => prop::sample::select(vec!["é", "µ", "→", "😀", "🧬", "e\u{301}", "\u{1F1EF}\u{1F1F5}"]),
            ],
            0..12,
        )
        .prop_map(|pieces| pieces.concat())
    }

    /// The lines of `text` as the server counts them: split at `\r\n`,
    /// `\n` or a lone `\r`.
    fn server_lines(text: &str) -> Vec<String> {
        text.replace("\r\n", "\n")
            .replace('\r', "\n")
            .split('\n')
            .map(str::to_string)
            .collect()
    }

    /// Where `byte` lands back: the same byte, except inside a line ending
    /// (between `\r` and `\n`), which counts as the end of its line.
    fn landing(text: &str, byte: usize) -> usize {
        let byte = text.floor_char_boundary(byte.min(text.len()));
        if byte > 0 && text[..byte].ends_with('\r') && text[byte..].starts_with('\n') {
            byte - 1
        } else {
            byte
        }
    }

    proptest! {
        /// Turning a byte offset into a language server's position and back
        /// gives the same offset, always on a character boundary; and every
        /// position, even one past its line or inside a character of two
        /// UTF-16 units, turns into a character boundary.
        #[test]
        fn byte_offsets_and_server_positions_turn_into_each_other(
            text in cell_text(),
            byte in 0..80usize,
            line in 0..8u32,
            character in 0..20u32,
        ) {
            let back = position_byte(&text, byte_position(&text, byte));
            prop_assert_eq!(back, landing(&text, byte));
            prop_assert!(text.is_char_boundary(back));
            let lines = server_lines(&text);
            let position = Position::new(line, character);
            let at = position_byte(&text, position);
            prop_assert!(text.is_char_boundary(at));
            if let Some(row) = lines.get(line as usize) {
                let units = row.encode_utf16().count() as u32;
                // A position on a character boundary comes back as it was.
                let on_boundary = character <= units
                    && row.char_indices().map(|(b, _)| row[..b].encode_utf16().count() as u32)
                        .chain([units])
                        .any(|u| u == character);
                if on_boundary {
                    prop_assert_eq!(byte_position(&text, at), position);
                }
            }
        }

        /// A notebook's cells are joined by one blank line for the language
        /// server, and each server position maps to at most one cell: the
        /// cell whose lines hold it, none on the blank lines between cells;
        /// and a cell's own byte offset comes back from the server's
        /// position to the same cell.
        #[test]
        fn notebook_cells_join_with_one_blank_line_and_positions_map_to_one_cell(
            cells in prop::collection::vec(cell_text(), 1..5),
            line in 0..30u32,
            character in 0..20u32,
            byte in 0..80usize,
            which in any::<prop::sample::Index>(),
        ) {
            let doc = Document::new(
                "/data/TP53.ipynb",
                "r",
                false,
                None,
                cells.iter().cloned().enumerate().map(|(i, text)| (i * 2, text)),
            );
            let joined: Vec<String> = cells.iter().map(|c| server_lines(c).join("\n")).collect();
            prop_assert_eq!(&doc.text, &joined.join("\n\n"));
            // The server lines each cell holds.
            let mut spans = Vec::new();
            let mut first = 0u32;
            for text in &cells {
                let rows = server_lines(text);
                let last = first + rows.len() as u32 - 1;
                let width = rows.last().unwrap().encode_utf16().count() as u32;
                spans.push((first, last, width));
                first = last + 2;
            }
            let position = Position::new(line, character);
            let holders: Vec<usize> = spans
                .iter()
                .enumerate()
                .filter(|(_, (first, last, width))| {
                    *first <= line && (line < *last || (line == *last && character <= *width))
                })
                .map(|(i, _)| i * 2)
                .collect();
            prop_assert!(holders.len() <= 1);
            let found = doc.local(position).map(|(cell, _)| cell);
            prop_assert_eq!(found, holders.first().copied());

            let i = which.index(cells.len());
            let server = doc.position(i * 2, byte).unwrap();
            let text = &cells[i];
            prop_assert_eq!(doc.local(server), Some((i * 2, landing(text, byte))));
        }
    }
}
