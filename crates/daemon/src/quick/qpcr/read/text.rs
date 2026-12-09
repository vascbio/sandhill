//! Exports as grids of cells: a spreadsheet's sheets as calamine reads
//! them, or a text file decoded and split as phase 0 found real files
//! written (UTF-16, a byte-order mark, a lone CR at each line's end, `;`
//! between columns with a comma before the decimals).

use std::path::Path;

use anyhow::{Context, Result, bail};
use calamine::{Data, Reader, open_workbook_auto};

/// Text files larger than this aren't exports (a plate's is under 10 MB).
const MAX_TEXT: u64 = 64 * 1024 * 1024;

/// One cell, as the file holds it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Cell {
    Empty,
    Text(String),
    /// A spreadsheet's number, exactly as stored.
    Number(f64),
}

impl Cell {
    /// The cell as the file shows it: a number in its shortest form.
    pub(crate) fn text(&self) -> String {
        match self {
            Cell::Empty => String::new(),
            Cell::Text(text) => text.clone(),
            Cell::Number(value) => number_text(*value),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        match self {
            Cell::Empty => true,
            Cell::Text(text) => text.trim().is_empty(),
            Cell::Number(_) => false,
        }
    }
}

/// A number in its shortest form: `3`, `21.84121322631836`.
pub(crate) fn number_text(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// A sheet of a workbook, or a whole text file.
#[derive(Debug, Clone, Default)]
pub(crate) struct Sheet {
    /// The sheet's name in a workbook; none for a text file.
    pub(crate) name: Option<String>,
    pub(crate) rows: Vec<Vec<Cell>>,
    /// A text file whose numbers have a comma before the decimals.
    pub(crate) comma: bool,
    /// How the text was read, in plain words.
    pub(crate) notes: Vec<String>,
}

impl Sheet {
    pub(crate) fn cell(&self, row: usize, col: usize) -> &Cell {
        self.rows
            .get(row)
            .and_then(|r| r.get(col))
            .unwrap_or(&Cell::Empty)
    }
}

pub(crate) fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

pub(crate) fn is_workbook(path: &Path) -> bool {
    matches!(
        extension(path).as_str(),
        "xlsx" | "xls" | "xlsm" | "xlsb" | "ods"
    )
}

pub(crate) fn is_text(path: &Path) -> bool {
    matches!(extension(path).as_str(), "csv" | "tsv" | "txt" | "text")
}

/// Every sheet of a workbook, or the text file as one sheet.
pub(crate) fn sheets(path: &Path) -> Result<Vec<Sheet>> {
    if is_workbook(path) {
        return workbook(path);
    }
    let size = std::fs::metadata(path)?.len();
    if size > MAX_TEXT {
        bail!("This file is too large to be a PCR machine's export.");
    }
    let bytes = std::fs::read(path)?;
    Ok(vec![text_sheet(&bytes)])
}

fn workbook(path: &Path) -> Result<Vec<Sheet>> {
    // calamine reads Kerwin's CFX files, whose zipped parts are named with
    // backslashes, as they are. A reader's panic on a broken file is an
    // unreadable file, never a crash.
    let path = path.to_path_buf();
    let read = std::panic::catch_unwind(move || -> Result<Vec<Sheet>> {
        let mut book = open_workbook_auto(&path).context("Could not read the workbook.")?;
        let mut out = Vec::new();
        for name in book.sheet_names() {
            let Ok(range) = book.worksheet_range(&name) else {
                continue;
            };
            // Rows and columns from the sheet's first cell, as in the file.
            let (top, left) = range
                .start()
                .map(|(row, col)| (row as usize, col as usize))
                .unwrap_or((0, 0));
            let mut rows: Vec<Vec<Cell>> = (0..top).map(|_| Vec::new()).collect();
            for row in range.rows() {
                let mut cells: Vec<Cell> = (0..left).map(|_| Cell::Empty).collect();
                cells.extend(row.iter().map(cell_of));
                rows.push(cells);
            }
            out.push(Sheet {
                name: Some(name),
                rows,
                comma: false,
                notes: Vec::new(),
            });
        }
        Ok(out)
    });
    match read {
        Ok(sheets) => sheets,
        Err(_) => bail!("Could not read the workbook."),
    }
}

fn cell_of(data: &Data) -> Cell {
    match data {
        Data::Empty | Data::Error(_) => Cell::Empty,
        Data::Float(value) => Cell::Number(*value),
        Data::Int(value) => Cell::Number(*value as f64),
        Data::Bool(value) => Cell::Text(if *value { "TRUE" } else { "FALSE" }.into()),
        Data::String(text) => {
            let text = text.trim();
            if text.is_empty() {
                Cell::Empty
            } else {
                Cell::Text(text.to_string())
            }
        }
        other => Cell::Text(other.to_string()),
    }
}

/// Bytes decoded: UTF-8 with or without a byte-order mark, UTF-16 either
/// way round (a mark, or every other byte zero), else Latin-1.
pub(crate) fn decode(bytes: &[u8]) -> (String, Vec<String>) {
    let mut notes = Vec::new();
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        notes.push("a byte-order mark".into());
        return (String::from_utf8_lossy(rest).into_owned(), notes);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        notes.push("UTF-16 text".into());
        return (utf16(rest, true), notes);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        notes.push("UTF-16 text".into());
        return (utf16(rest, false), notes);
    }
    if let Some(little) = utf16_without_mark(bytes) {
        notes.push("UTF-16 text".into());
        return (utf16(bytes, little), notes);
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => (text.to_string(), notes),
        Err(_) => {
            notes.push("Latin-1 text".into());
            (bytes.iter().map(|&b| char::from(b)).collect(), notes)
        }
    }
}

/// UTF-16 with no mark: most of the first bytes' high halves are zero.
fn utf16_without_mark(bytes: &[u8]) -> Option<bool> {
    let head = &bytes[..bytes.len().min(400) & !1];
    if head.len() < 4 {
        return None;
    }
    let pairs = head.len() / 2;
    let even = head.iter().step_by(2).filter(|&&b| b == 0).count();
    let odd = head.iter().skip(1).step_by(2).filter(|&&b| b == 0).count();
    if odd * 10 >= pairs * 7 && even * 10 < pairs {
        Some(true)
    } else if even * 10 >= pairs * 7 && odd * 10 < pairs {
        Some(false)
    } else {
        None
    }
}

fn utf16(bytes: &[u8], little: bool) -> String {
    let units = bytes.as_chunks::<2>().0.iter().map(|&pair| {
        if little {
            u16::from_le_bytes(pair)
        } else {
            u16::from_be_bytes(pair)
        }
    });
    char::decode_utf16(units)
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

/// Lines ended by CR LF, LF or a lone CR; says when only CR was used.
pub(crate) fn lines(text: &str) -> (Vec<&str>, bool) {
    let mut out = Vec::new();
    let mut start = 0;
    let bytes = text.as_bytes();
    let (mut cr, mut lf) = (false, false);
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\r' => {
                cr = true;
                out.push(&text[start..i]);
                if bytes.get(i + 1) == Some(&b'\n') {
                    lf = true;
                    i += 1;
                }
                start = i + 1;
            }
            b'\n' => {
                lf = true;
                out.push(&text[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    (out, cr && !lf)
}

/// The column separator: tabs, else semicolons, else commas, by the share
/// of lines that hold them.
pub(crate) fn delimiter(lines: &[&str]) -> char {
    let sample: Vec<&&str> = lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .take(200)
        .collect();
    let share = |c: char| sample.iter().filter(|line| line.contains(c)).count();
    let n = sample.len().max(1);
    if share('\t') * 3 >= n && share('\t') > 0 {
        '\t'
    } else if share(';') * 3 >= n && share(';') > 0 {
        ';'
    } else {
        ','
    }
}

/// One line split at `sep`, with double quotes around a field kept
/// together and `""` inside them a quote.
pub(crate) fn split(line: &str, sep: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    let mut at_start = true;
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        if c == '"' && at_start {
            quoted = true;
            at_start = false;
            continue;
        }
        if c == sep {
            out.push(std::mem::take(&mut field));
            at_start = true;
            continue;
        }
        at_start = false;
        field.push(c);
    }
    out.push(field);
    out
}

/// A text file as one sheet: decoded, split into lines and columns, its
/// decimal mark found from its numbers.
pub(crate) fn text_sheet(bytes: &[u8]) -> Sheet {
    let (text, mut notes) = decode(bytes);
    let (lines, cr_only) = lines(&text);
    if cr_only {
        notes.push("an old Mac's line ends (a lone CR)".into());
    }
    let sep = delimiter(&lines);
    notes.insert(
        0,
        match sep {
            '\t' => "tab-separated",
            ';' => "separated by semicolons",
            _ => "comma-separated",
        }
        .into(),
    );
    let rows: Vec<Vec<Cell>> = lines
        .iter()
        .map(|line| {
            split(line, sep)
                .into_iter()
                .map(|field| {
                    let field = field.trim().to_string();
                    if field.is_empty() {
                        Cell::Empty
                    } else {
                        Cell::Text(field)
                    }
                })
                .collect()
        })
        .collect();
    let comma = sep != ',' && comma_decimals(&rows);
    if comma {
        notes.push("a comma before the decimals".into());
    }
    Sheet {
        name: None,
        rows,
        comma,
        notes,
    }
}

/// More cells read like `23,45` than like `23.45`.
fn comma_decimals(rows: &[Vec<Cell>]) -> bool {
    let (mut comma, mut point) = (0usize, 0usize);
    for cell in rows.iter().flatten() {
        if let Cell::Text(text) = cell {
            let t = text.strip_prefix('-').unwrap_or(text);
            if let Some((a, b)) = t.split_once(',')
                && digits(a)
                && digits(b)
            {
                comma += 1;
            } else if let Some((a, b)) = t.split_once('.')
                && digits(a)
                && digits(b)
            {
                point += 1;
            }
        }
    }
    comma > point
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}
