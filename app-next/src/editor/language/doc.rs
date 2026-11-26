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
            line += source.bytes().filter(|b| *b == b'\n').count() as u32;
            text.push_str(&source);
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

pub fn byte_position(text: &str, byte: usize) -> Position {
    let byte = text.floor_char_boundary(byte.min(text.len()));
    let prefix = &text[..byte];
    let line = prefix.bytes().filter(|b| *b == b'\n').count() as u32;
    Position::new(
        line,
        prefix
            .rsplit('\n')
            .next()
            .unwrap_or("")
            .encode_utf16()
            .count() as u32,
    )
}

pub fn position_byte(text: &str, position: Position) -> usize {
    let start = text
        .split_inclusive('\n')
        .take(position.line as usize)
        .map(str::len)
        .sum::<usize>();
    let row = text[start..].split('\n').next().unwrap_or("");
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
    let mut uri = String::from("file://");
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~:".contains(&byte) {
            uri.push(byte as char);
        } else {
            use std::fmt::Write;
            let _ = write!(uri, "%{byte:02X}");
        }
    }
    uri
}

pub fn uri_path(uri: &str) -> Option<String> {
    let raw = uri.strip_prefix("file://")?;
    if !raw.starts_with('/') {
        return None;
    }
    let mut bytes = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw.as_bytes()[i] == b'%' {
            bytes.push(u8::from_str_radix(raw.get(i + 1..i + 3)?, 16).ok()?);
            i += 3;
        } else {
            bytes.push(raw.as_bytes()[i]);
            i += 1;
        }
    }
    String::from_utf8(bytes).ok()
}
