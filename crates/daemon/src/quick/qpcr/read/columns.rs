//! A table's heading row and where each column is, by its heading made
//! plain (`values::heading`), so `Sample Name`, `sample name` and
//! `SampleName` are one column.

use super::text::Sheet;
use super::values::heading;

/// A heading row: its index, and each column's plain and original heading.
#[derive(Debug, Clone)]
pub(crate) struct Header {
    pub(crate) row: usize,
    pub(crate) plain: Vec<String>,
    pub(crate) names: Vec<String>,
}

impl Header {
    /// The first row whose plain headings `fits`, within the first 400 rows.
    pub(crate) fn find(sheet: &Sheet, fits: impl Fn(&Header) -> bool) -> Option<Header> {
        sheet
            .rows
            .iter()
            .enumerate()
            .take(400)
            .map(|(row, cells)| {
                let names: Vec<String> = cells.iter().map(|cell| cell.text()).collect();
                Header {
                    row,
                    plain: names.iter().map(|name| heading(name)).collect(),
                    names,
                }
            })
            .find(|header| fits(header))
    }

    /// The first column with one of these plain headings.
    pub(crate) fn col(&self, any: &[&str]) -> Option<usize> {
        any.iter()
            .find_map(|want| self.plain.iter().position(|have| have == want))
    }

    /// The first column whose original heading passes `test`.
    pub(crate) fn col_by(&self, test: impl Fn(&str) -> bool) -> Option<usize> {
        self.names.iter().position(|name| test(name))
    }

    pub(crate) fn has(&self, any: &[&str]) -> bool {
        self.col(any).is_some()
    }

    /// The first non-empty heading's plain form.
    pub(crate) fn first(&self) -> Option<&str> {
        self.plain
            .iter()
            .find(|plain| !plain.is_empty())
            .map(String::as_str)
    }
}
