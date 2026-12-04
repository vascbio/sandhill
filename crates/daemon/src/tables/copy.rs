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
}
