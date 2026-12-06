//! Clipboard text shared by the daemon and the explorer's loaded page.

use std::io::BufRead;

use anyhow::{Context, Result, bail};
use sandhill_proto::TableCopy;
use serde_json::Value;

use super::{cell, unescape};

pub const MAX_COPY_CELLS: u64 = 1_000_000;
pub(super) const MAX_COPY_BYTES: usize = 64 * 1024 * 1024;
const TOO_MUCH_TEXT: &str =
    "Copy takes at most 64 MB of text. Select fewer cells, or save the table as CSV.";

pub fn copy_cell_text(value: Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text,
        other => other.to_string(),
    }
}

/// A single cell is its bare text. In a block, tabs, line ends and
/// quotes require quoting, with the quotes inside a cell doubled.
pub fn copy_text(rows: &[Vec<String>]) -> Result<String> {
    let mut output = CopyText::new(matches!(rows, [row] if row.len() == 1));
    for row in rows {
        output.row(row)?;
    }
    Ok(output.text)
}

struct CopyText {
    bare: bool,
    first: bool,
    text: String,
}

impl CopyText {
    fn new(bare: bool) -> Self {
        Self {
            bare,
            first: true,
            text: String::new(),
        }
    }

    fn row(&mut self, cells: impl IntoIterator<Item = impl AsRef<str>>) -> Result<()> {
        if !self.first {
            self.text.push('\n');
        }
        self.first = false;
        for (i, value) in cells.into_iter().enumerate() {
            if i > 0 {
                self.text.push('\t');
            }
            let cell = value.as_ref();
            let quoted = !self.bare && cell.contains(['\t', '\n', '\r', '"']);
            let extra = if quoted {
                2 + cell.bytes().filter(|&b| b == b'"').count()
            } else {
                0
            };
            if self.text.len() + cell.len() + extra > MAX_COPY_BYTES {
                bail!("{TOO_MUCH_TEXT}");
            }
            if quoted {
                self.text.push('"');
                for part in cell.split_inclusive('"') {
                    self.text.push_str(part);
                    if part.ends_with('"') {
                        self.text.push('"');
                    }
                }
                self.text.push('"');
            } else {
                self.text.push_str(cell);
            }
        }
        Ok(())
    }
}

/// Reads a successful kernel copy, one escaped row at a time. The
/// dimensions come from the kernel's completion marker on stdout.
pub(crate) fn read_copy(data: impl BufRead, printed: &str, titles: bool) -> Result<TableCopy> {
    let dimensions = printed
        .lines()
        .find_map(|line| line.strip_prefix("SANDHILL_COPY\t"));
    let (rows, columns) = dimensions
        .and_then(|line| line.split_once('\t'))
        .context("could not copy the table: the kernel did not finish writing it")?;
    let (rows, columns): (u32, u32) = (rows.parse()?, columns.parse()?);
    if columns == 0 {
        return Ok(TableCopy {
            text: String::new(),
            rows,
            columns,
        });
    }
    let mut lines = data.lines();
    let kinds = lines.next().context("missing copied column types")??;
    let kinds = kinds.split('\t').collect::<Vec<_>>();
    let height = rows + u32::from(titles);
    let mut output = CopyText::new(height == 1 && columns == 1);
    if kinds.len() != columns as usize {
        bail!("could not copy the table: the column count changed");
    }
    for i in 0..height {
        let line = lines.next().context("missing copied row")??;
        let fields = line.split('\t');
        if fields.clone().count() != kinds.len() {
            bail!("could not copy the table: the column count changed");
        }
        if titles && i == 0 {
            output.row(fields.map(unescape))?;
        } else {
            output.row(
                fields
                    .zip(&kinds)
                    .map(|(text, kind)| copy_cell_text(cell(text, kind))),
            )?;
        }
    }
    if lines.next().is_some() {
        bail!("could not copy the table: the row count changed");
    }
    Ok(TableCopy {
        text: output.text,
        rows,
        columns,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Case {
        name: String,
        rows: Vec<Vec<String>>,
        text: String,
    }

    #[test]
    fn clipboard_text_fixtures() {
        let cases: Vec<Case> =
            serde_json::from_str(include_str!("../../../../tests/fixtures/table_copy.json"))
                .unwrap();
        for case in cases {
            assert_eq!(copy_text(&case.rows).unwrap(), case.text, "{}", case.name);
        }
    }

    /// Tab-separated text read back as a spreadsheet reads it: quoted
    /// cells may hold tabs, line ends and doubled quotes.
    fn read_back(text: &str) -> Vec<Vec<String>> {
        let (mut rows, mut row, mut cell) = (Vec::new(), Vec::new(), String::new());
        let mut chars = text.chars().peekable();
        let mut quoted = false;
        while let Some(c) = chars.next() {
            match c {
                '"' if quoted && chars.peek() == Some(&'"') => {
                    chars.next();
                    cell.push('"');
                }
                '"' if quoted => quoted = false,
                '"' if cell.is_empty() => quoted = true,
                '\t' if !quoted => row.push(std::mem::take(&mut cell)),
                '\n' if !quoted => {
                    row.push(std::mem::take(&mut cell));
                    rows.push(std::mem::take(&mut row));
                }
                c => cell.push(c),
            }
        }
        row.push(cell);
        rows.push(row);
        rows
    }

    proptest::proptest! {
        /// A copied block, read back as tab-separated text, gives the same
        /// cells; a single cell is its bare text (`copy_text`;
        /// `docs/design/property-tests-plan.md`, section 3.6).
        #[test]
        fn a_copied_block_reads_back_as_the_same_cells(
            width in 1..5usize,
            cells in proptest::collection::vec("(TP53|GAPDH|\t|\n|\r|\r\n|\"|é|😀| ){0,6}", 1..20),
        ) {
            let rows: Vec<Vec<String>> = cells.chunks(width).map(|row| {
                let mut row = row.to_vec();
                row.resize(width, String::new());
                row
            }).collect();
            let text = copy_text(&rows).unwrap();
            if rows.len() == 1 && width == 1 {
                proptest::prop_assert_eq!(&text, &rows[0][0]);
            } else {
                proptest::prop_assert_eq!(read_back(&text), rows);
            }
        }
    }
}
