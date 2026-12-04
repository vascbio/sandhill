//! Copying a block of the data explorer's cells
//! (`docs/design/explorer-copy-plan.md`, step 1): the block a selection
//! covers, and its text for the clipboard from the rows the explorer holds.
//! Rows it hasn't read yet come in step 2, with the daemon's `table_copy`
//! (and this text function moves into the daemon crate, so both copies give
//! the same text).

use std::ops::{Range, RangeInclusive};

use nsh_base::DataTableSelection;
use serde_json::Value;

use super::Buffered;

/// What a block that needs rows the explorer hasn't read says, and copies
/// nothing (step 1).
pub(super) const NOT_LOADED: &str = "Copying rows the explorer hasn't read yet comes in step 2.";

/// The explorer cuts a text cell at this many characters for showing: a
/// cell that long may be cut, so it isn't copied from the page.
const SHOWN_CHARACTERS: usize = 500;

/// A block of cells: its rows as shown (after the sort, filters and
/// search), whether the `#` column (row names, or row numbers) is in it,
/// and its other columns as positions in the table, in the order shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Block {
    pub rows: Range<u32>,
    pub labels: bool,
    pub columns: Vec<u32>,
}

impl Block {
    fn height(&self) -> u64 {
        u64::from(self.rows.end.saturating_sub(self.rows.start))
    }

    /// Its columns, the `#` column counted.
    fn width(&self) -> u64 {
        self.columns.len() as u64 + u64::from(self.labels)
    }

    pub fn cells(&self) -> u64 {
        self.height() * self.width()
    }

    /// "6 rows × 3 columns", for the footer.
    pub fn size(&self) -> String {
        let count = |n: u64, one: &str, many: &str| {
            format!(
                "{} {}",
                crate::images::mix::grouped(n),
                if n == 1 { one } else { many }
            )
        };
        format!(
            "{} × {}",
            count(self.height(), "row", "rows"),
            count(self.width(), "column", "columns")
        )
    }
}

/// A cell of the grid: its row as shown, and its column's index among the
/// grid's columns (0 is the `#` column).
pub(super) type At = (u32, u32);

/// The cell where `selection` began and its far corner, in a grid of
/// `columns` columns (the `#` column counted) and `rows` rows: a whole
/// row runs across every column, a whole column down every row. `None`
/// for nothing, or a selection past the grid.
pub(super) fn corners(
    selection: Option<DataTableSelection>,
    columns: u32,
    rows: u32,
) -> Option<(At, At)> {
    let selection = selection?;
    let last_row = rows.checked_sub(1)?;
    let last_column = columns.checked_sub(1)?;
    let (start, end) = if let Some(range) = selection.range {
        (
            (range.start.row, range.start.column),
            (range.end.row, range.end.column),
        )
    } else {
        match (selection.row, selection.column) {
            (Some(row), Some(column)) => ((row, column), (row, column)),
            (Some(row), None) => ((row, 0), (row, last_column)),
            (None, Some(column)) => ((0, column), (last_row, column)),
            (None, None) => return None,
        }
    };
    let inside = |(row, column): At| row <= last_row && column <= last_column;
    (inside(start) && inside(end)).then_some((start, end))
}

/// The rows and the grid's columns between two corners.
pub(super) fn spans((start, end): (At, At)) -> (RangeInclusive<u32>, RangeInclusive<u32>) {
    (span(start.0, end.0), span(start.1, end.1))
}

fn span(a: u32, b: u32) -> RangeInclusive<u32> {
    a.min(b)..=a.max(b)
}

/// The block `selection` covers. The grid's columns are the `#` column,
/// then `shown` (positions in the table) in the order shown: the grid's
/// column `i + 1` is `shown[i]`. Sandhill gives the grid its columns in
/// that order, fixed ones (the `#` column and the pinned) first, and
/// columns don't move by dragging, so a column's index among the grid's
/// columns is its place on screen. `rows` is how many rows are shown.
pub(super) fn block(
    selection: Option<DataTableSelection>,
    shown: &[u32],
    rows: u32,
) -> Option<Block> {
    let corners = corners(selection, shown.len() as u32 + 1, rows)?;
    let (rows, columns) = spans(corners);
    Some(Block {
        rows: *rows.start()..*rows.end() + 1,
        labels: *columns.start() == 0,
        columns: columns
            .filter_map(|c| c.checked_sub(1))
            .map(|c| shown[c as usize])
            .collect(),
    })
}

/// A Shift-arrow's move of a block's far corner: a cell (the arrows), a
/// page (Shift-Page Up and Down), or to the table's edge (⌘⇧ and an
/// arrow).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Top,
    Bottom,
    First,
    Last,
}

/// Where `step` takes the corner `at`, within a grid of `columns` columns
/// and `rows` rows, `page` rows to a page.
pub(super) fn stepped((row, column): At, step: Step, columns: u32, rows: u32, page: u32) -> At {
    let last_row = rows.saturating_sub(1);
    let last_column = columns.saturating_sub(1);
    match step {
        Step::Up => (row.saturating_sub(1), column),
        Step::Down => ((row + 1).min(last_row), column),
        Step::Left => (row, column.saturating_sub(1)),
        Step::Right => (row, (column + 1).min(last_column)),
        Step::PageUp => (row.saturating_sub(page.max(1)), column),
        Step::PageDown => (row.saturating_add(page.max(1)).min(last_row), column),
        Step::Top => (0, column),
        Step::Bottom => (last_row, column),
        Step::First => (row, 0),
        Step::Last => (row, last_column),
    }
}

/// A rectangle of cells from `start` to `end`, `start` its active cell.
pub(super) fn range(start: At, end: At) -> DataTableSelection {
    use nsh_base::{DataTableCellPosition, DataTableCellRange};
    let mut selection = DataTableSelection::default();
    selection.range = Some(DataTableCellRange::new(
        DataTableCellPosition::new(start.0, start.1),
        DataTableCellPosition::new(end.0, end.1),
    ));
    selection
}

/// What Copy with Names adds: the titles of the block's columns, and
/// whether the table's labels are row names (genes, barcodes) rather than
/// row numbers.
pub(super) struct Names {
    pub titles: Vec<String>,
    pub named_rows: bool,
}

/// Whether the labels the explorer read are row names. Until the daemon
/// says so (step 2's `named_rows`), labels that are all whole numbers are
/// taken for row numbers: R's rows without names and pandas' 0, 1, 2…
pub(super) fn named_rows(labels: &[String]) -> bool {
    labels.iter().any(|label| label.parse::<i64>().is_err())
}

/// The text of `block` from the rows the explorer holds, with the titles
/// and row names when `names` (Copy with Names); `None` when the page
/// lacks a row or column of it or a text cell may have been cut for
/// showing.
pub(super) fn from_page(page: &Buffered, block: &Block, names: Option<&Names>) -> Option<String> {
    let first = block.rows.start.checked_sub(page.offset)? as usize;
    let end = first + block.height() as usize;
    if end > page.values.len() {
        return None;
    }
    let at: Vec<usize> = block
        .columns
        .iter()
        .map(|col| page.columns.iter().position(|c| c == col))
        .collect::<Option<_>>()?;
    let labels = block.labels || names.is_some_and(|n| n.named_rows);
    let mut table = Vec::with_capacity(end - first + 1);
    if let Some(names) = names {
        // The corner over the row names stays empty, as R's `write.csv`.
        let corner = labels.then(String::new);
        table.push(corner.into_iter().chain(names.titles.clone()).collect());
    }
    for row in first..end {
        let cells = page.values.get(row)?;
        let mut line = Vec::with_capacity(at.len() + 1);
        if labels {
            line.push(page.labels.get(row).cloned().unwrap_or_default());
        }
        for &i in &at {
            line.push(value_text(cells.get(i)?)?);
        }
        table.push(line);
    }
    Some(copy_text(&table))
}

/// A cell as copied: as shown, but a missing value is an empty cell (the
/// screen's `NA` would paste as a word); `None` for text that may have
/// been cut for showing.
fn value_text(value: &Value) -> Option<String> {
    Some(match value {
        Value::Null => String::new(),
        Value::String(s) if s.chars().count() >= SHOWN_CHARACTERS => return None,
        Value::String(s) => s.clone(),
        other => other.to_string(),
    })
}

/// Rows of cells as the clipboard's text: a tab between cells and a line
/// break between rows, as Excel, Numbers, Prism and Google Sheets paste
/// them. A cell with a tab, a line break or a double quote is put in
/// double quotes with its quotes doubled (the GPUI app's `encode_tsv`); a
/// single cell is its bare text.
pub(super) fn copy_text(rows: &[Vec<String>]) -> String {
    if let [row] = rows
        && let [cell] = &row[..]
    {
        return cell.clone();
    }
    let mut text = String::new();
    for (r, row) in rows.iter().enumerate() {
        if r > 0 {
            text.push('\n');
        }
        for (c, cell) in row.iter().enumerate() {
            if c > 0 {
                text.push('\t');
            }
            if cell.contains(['\t', '\n', '\r', '"']) {
                text.push('"');
                text.push_str(&cell.replace('"', "\"\""));
                text.push('"');
            } else {
                text.push_str(cell);
            }
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn rect(r0: u32, c0: u32, r1: u32, c1: u32) -> Option<DataTableSelection> {
        Some(range((r0, c0), (r1, c1)))
    }

    #[test]
    fn shift_arrows_move_the_far_corner() {
        let (columns, rows, page) = (4, 100, 20);
        let step = |at, s| stepped(at, s, columns, rows, page);
        assert_eq!(step((5, 1), Step::Down), (6, 1));
        assert_eq!(step((0, 1), Step::Up), (0, 1));
        assert_eq!(step((5, 0), Step::Left), (5, 0));
        assert_eq!(step((5, 3), Step::Right), (5, 3));
        assert_eq!(step((5, 1), Step::PageUp), (0, 1));
        assert_eq!(step((90, 1), Step::PageDown), (99, 1));
        assert_eq!(step((5, 2), Step::Top), (0, 2));
        assert_eq!(step((5, 2), Step::Bottom), (99, 2));
        assert_eq!(step((5, 2), Step::First), (5, 0));
        assert_eq!(step((5, 1), Step::Last), (5, 3));
        // A whole column's corners run down every row, a whole row's
        // across every column, `#` included.
        let mut column = DataTableSelection::default();
        column.column = Some(2);
        assert_eq!(
            corners(Some(column), columns, rows),
            Some(((0, 2), (99, 2)))
        );
        let mut row = DataTableSelection::default();
        row.row = Some(9);
        assert_eq!(corners(Some(row), columns, rows), Some(((9, 0), (9, 3))));
        assert_eq!(
            spans(corners(rect(8, 3, 2, 1), columns, rows).unwrap()),
            (2..=8, 1..=3)
        );
    }

    fn page() -> Buffered {
        // Rows 10 to 12 of a DESeq2-like result, its genes as row names;
        // the page holds table columns 0, 1, 2 and 5.
        super::super::buffered(
            10,
            vec![0, 1, 2, 5],
            vec!["CD3E".into(), "MS4A1".into(), "LYZ".into()],
            vec![
                vec![json!(1523.4), json!(2.31), json!(3.1e-131), json!("T cell")],
                vec![json!(812), json!(-1.07), Value::Null, json!("say \"B\"")],
                vec![json!(0.3), json!("Inf"), json!(0.04), json!("tab\there")],
            ],
        )
    }

    #[test]
    fn quoting_and_a_single_cell() {
        assert_eq!(
            copy_text(&[
                vec!["plain".into(), "with\ttab".into(), "with\nline".into()],
                vec!["with\rcarriage".into(), "say \"hi\"".into(), String::new()],
            ]),
            "plain\t\"with\ttab\"\t\"with\nline\"\n\"with\rcarriage\"\t\"say \"\"hi\"\"\"\t"
        );
        // One cell is copied as its bare text, quotes and all.
        assert_eq!(
            copy_text(&[vec!["say \"hi\"\tnow".into()]]),
            "say \"hi\"\tnow"
        );
        assert_eq!(copy_text(&[]), "");
    }

    #[test]
    fn a_block_from_a_selection() {
        // The `#` column, then table columns 4 (pinned), 0 and 2 (1 hidden).
        let shown = [4, 0, 2];
        assert_eq!(
            block(rect(5, 3, 2, 1), &shown, 100),
            Some(Block {
                rows: 2..6,
                labels: false,
                columns: vec![4, 0, 2],
            })
        );
        let with_names = block(rect(0, 0, 1, 2), &shown, 100).unwrap();
        assert_eq!(
            with_names,
            Block {
                rows: 0..2,
                labels: true,
                columns: vec![4, 0],
            }
        );
        assert_eq!(with_names.size(), "2 rows × 3 columns");
        // A cell, a whole row, a whole column.
        let mut cell = DataTableSelection::default();
        cell.row = Some(7);
        cell.column = Some(2);
        assert_eq!(
            block(Some(cell), &shown, 100).unwrap().size(),
            "1 row × 1 column"
        );
        let mut row = DataTableSelection::default();
        row.row = Some(7);
        let whole_row = block(Some(row), &shown, 100).unwrap();
        assert!(whole_row.labels);
        assert_eq!(whole_row.columns, vec![4, 0, 2]);
        let mut column = DataTableSelection::default();
        column.column = Some(3);
        let whole = block(Some(column), &shown, 19_842).unwrap();
        assert_eq!(whole.size(), "19,842 rows × 1 column");
        assert_eq!(whole.cells(), 19_842);
        // Nothing, or past the table.
        assert_eq!(
            block(Some(DataTableSelection::default()), &shown, 100),
            None
        );
        assert_eq!(block(None, &shown, 100), None);
        assert_eq!(block(rect(0, 0, 100, 1), &shown, 100), None);
        assert_eq!(block(rect(0, 0, 1, 4), &shown, 100), None);
        assert_eq!(block(rect(0, 0, 0, 0), &shown, 0), None);
    }

    #[test]
    fn a_loaded_block_copies_as_shown() {
        let page = page();
        // Values only: numbers as shown, a missing value empty, quotes.
        let block = Block {
            rows: 10..13,
            labels: false,
            columns: vec![1, 2, 5],
        };
        assert_eq!(
            from_page(&page, &block, None).unwrap(),
            "2.31\t3.1e-131\tT cell\n-1.07\t\t\"say \"\"B\"\"\"\nInf\t0.04\t\"tab\there\""
        );
        // The `#` column in the block brings the row names.
        let block = Block {
            rows: 11..13,
            labels: true,
            columns: vec![0],
        };
        assert_eq!(
            from_page(&page, &block, None).unwrap(),
            "MS4A1\t812\nLYZ\t0.3"
        );
        // With Names: the titles, and the row names in the first column
        // under an empty corner, whether or not the block had them.
        let names = Names {
            titles: vec!["baseMean".into()],
            named_rows: true,
        };
        let without = Block {
            labels: false,
            ..block.clone()
        };
        for block in [&block, &without] {
            assert_eq!(
                from_page(&page, block, Some(&names)).unwrap(),
                "\tbaseMean\nMS4A1\t812\nLYZ\t0.3"
            );
        }
        // Row numbers aren't names: only the titles come.
        let numbers = Names {
            named_rows: false,
            ..names
        };
        assert_eq!(
            from_page(&page, &without, Some(&numbers)).unwrap(),
            "baseMean\n812\n0.3"
        );
    }

    #[test]
    fn when_the_page_is_enough() {
        let page = page();
        let fits = |rows: Range<u32>, columns: Vec<u32>| {
            from_page(
                &page,
                &Block {
                    rows,
                    labels: false,
                    columns,
                },
                None,
            )
            .is_some()
        };
        assert!(fits(10..13, vec![5, 0]));
        assert!(!fits(9..12, vec![0]), "a row before the page");
        assert!(!fits(12..14, vec![0]), "a row after it");
        assert!(!fits(10..11, vec![3]), "a column it lacks");
        // A text cell as long as the explorer shows may have been cut.
        let long = super::super::buffered(
            0,
            vec![0],
            vec!["1".into()],
            vec![vec![json!("A".repeat(SHOWN_CHARACTERS))]],
        );
        let block = Block {
            rows: 0..1,
            labels: false,
            columns: vec![0],
        };
        assert_eq!(from_page(&long, &block, None), None);
    }

    #[test]
    fn whole_numbers_are_row_numbers() {
        let labels = |all: &[&str]| all.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(!named_rows(&labels(&["1", "2", "3"])));
        assert!(!named_rows(&labels(&["0", "1"])));
        assert!(named_rows(&labels(&["CD3E", "MS4A1"])));
        assert!(named_rows(&labels(&["AAACATACAACCAC-1"])));
        assert!(!named_rows(&[]));
    }
}
