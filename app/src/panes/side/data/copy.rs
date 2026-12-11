//! The explorer's copy selection and its fast path from the loaded page.

use std::ops::{Range, RangeInclusive};

use nsh_base::DataTableSelection;
use nsh_core::prelude::{batch, set_clipboard_text, set_timeout};
use sandhill_daemon::tables::{MAX_COPY_CELLS, copy_cell_text, copy_text};
use sandhill_proto::{Call, TableCopy, TableCopyLabels};
use serde_json::Value;

use super::{Buffered, Table};
use crate::workbench::Workbench;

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
    pub fn height(&self) -> u64 {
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

/// The cells a copy of `block` holds, the row names counted when they are
/// copied: what the limit checks before anything is read.
fn copied_cells(block: &Block, labels: bool) -> u64 {
    block.cells() + block.height() * u64::from(labels && !block.labels)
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

#[derive(Clone, Copy)]
pub(super) enum Style {
    Values,
    WithNames,
    ColumnTitle,
}

impl Style {
    pub fn titles(self) -> bool {
        !matches!(self, Self::Values)
    }

    pub fn labels(self, block: &Block) -> TableCopyLabels {
        if block.labels {
            TableCopyLabels::Shown
        } else if matches!(self, Self::WithNames) {
            TableCopyLabels::Named
        } else {
            TableCopyLabels::None
        }
    }
}

#[derive(Clone, PartialEq)]
pub(super) enum Note {
    Limit(u64),
    Message(String),
}

pub(super) const CHANGED: &str = "The table changed while copying. Copy again.";
pub(super) const ENDED: &str = "The session has ended, so rows not read yet can't be copied.";

/// The clipboard text from the rows the explorer holds. A missing page
/// cell or a potentially truncated string requires a read in the session.
pub(super) fn from_page(
    page: &Buffered,
    block: &Block,
    titles: Option<&[String]>,
    labels: bool,
) -> Option<anyhow::Result<String>> {
    let mut table = Vec::with_capacity(block.height() as usize + usize::from(titles.is_some()));
    if let Some(titles) = titles {
        // The corner over the row names stays empty, as R's `write.csv`.
        table.push(
            labels
                .then(String::new)
                .into_iter()
                .chain(titles.iter().cloned())
                .collect(),
        );
    }
    if block.height() == 0 {
        return Some(copy_text(&table));
    }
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
    for row in first..end {
        let cells = page.values.get(row)?;
        let mut line = Vec::with_capacity(at.len() + usize::from(labels));
        if labels {
            line.push(page.labels.get(row)?.clone());
        }
        for &i in &at {
            let value = cells.get(i)?;
            if let Value::String(text) = value
                && text.chars().count() >= SHOWN_CHARACTERS
            {
                return None;
            }
            line.push(copy_cell_text(value.clone()));
        }
        table.push(line);
    }
    Some(copy_text(&table))
}

impl Table {
    pub(super) fn copy(&self, wb: &Workbench, style: Style) -> Option<String> {
        self.copy_block(wb, self.block(false)?, style)
    }

    pub(super) fn copy_column(&self, wb: &Workbench, column: u32) {
        let block = Block {
            rows: 0..self.row_count(false),
            columns: vec![column],
            labels: false,
        };
        self.copy_block(wb, block, Style::ColumnTitle);
    }

    /// An immediate copy returns the text for the app's scripted checks.
    /// A kernel copy publishes only if this request still owns the footer.
    fn copy_block(&self, wb: &Workbench, block: Block, style: Style) -> Option<String> {
        let s = &self.0;
        batch(|| {
            self.cancel_copy();
            s.copied.set(None);
            s.copy_note.set(None);
        });
        let copy = s.copies.get();
        let labels = style.labels(&block);
        let show_labels = match labels {
            TableCopyLabels::None => false,
            TableCopyLabels::Shown => true,
            TableCopyLabels::Named => s.named_rows.get_untracked(),
        };
        let width = block.columns.len() as u32 + u32::from(show_labels);
        let cells = copied_cells(&block, show_labels);
        if cells > MAX_COPY_CELLS {
            s.copy_note.set(Some(Note::Limit(cells)));
            return None;
        }
        let text = s.page.with_untracked(|page| {
            let page = page.as_ref()?;
            let titles = style.titles().then(|| {
                s.columns.with_untracked(|all| {
                    block
                        .columns
                        .iter()
                        .map(|&c| {
                            all.get(c as usize)
                                .map(|col| col.name.clone())
                                .unwrap_or_default()
                        })
                        .collect::<Vec<_>>()
                })
            });
            from_page(page, &block, titles.as_deref(), show_labels)
        });
        if let Some(text) = text {
            return match text {
                Ok(text) => {
                    self.finish_copy(copy, cells, text.clone());
                    Some(text)
                }
                Err(error) => {
                    self.copy_message(error.to_string());
                    None
                }
            };
        }

        if s.ended.get_untracked() {
            self.copy_message(ENDED);
            return None;
        }
        if s.page.with_untracked(Option::is_none) {
            self.copy_message(CHANGED);
            return None;
        }
        let Some(daemon) = wb.daemon() else {
            self.copy_message("The connection to the session is unavailable.");
            return None;
        };
        let language = match wb.bottom.console.language_of(&s.session).as_deref() {
            Some("r" | "R") => "R",
            _ => "Python",
        };
        let view = s.view.get_untracked();
        let search = s.search.get_untracked();
        // What the rows are read under, for the runtime check below.
        let shown = (view.sort.clone(), view.filters.clone(), search.clone());
        let limit = block.height() as u32;
        let reply = daemon.call::<TableCopy>(Call::TableCopy {
            session: s.session.clone(),
            path: s.path.clone(),
            sort: view.sort,
            filters: view.filters,
            search,
            offset: block.rows.start.into(),
            limit,
            columns: block.columns,
            titles: style.titles(),
            labels,
        });
        s.copying.set(Some(cells));
        let table = self.clone();
        wb.task(async move {
            let answer = reply.await;
            if table.0.copies.get() != copy {
                return;
            }
            batch(|| {
                table.0.copying.set(None);
                match answer {
                    Ok(answer) if answer.rows == limit && answer.columns == width => {
                        // A change of sort, filter or search cancels a copy
                        // still being read (`invalidate_copy`).
                        sandhill_proto::rule!(
                            "copied rows are the rows shown under the current sort, filters and search",
                            table.0.view.with_untracked(|now| {
                                now.sort == shown.0 && now.filters == shown.1
                            }) && table.0.search.with_untracked(|now| *now == shown.2)
                        );
                        table.finish_copy(copy, cells, answer.text);
                    }
                    Ok(_) => table.copy_message(CHANGED),
                    Err(error) => {
                        let detail = error.to_string();
                        let message = if detail.contains("the session is busy")
                            || detail.contains("the session may be busy")
                        {
                            format!("{language} is running code, so rows not read yet can't be copied now. Copy again when it finishes.")
                        } else if detail.contains("the session has ended") || detail.contains("no running session") {
                            ENDED.into()
                        } else if detail.contains("unknown variant") && detail.contains("table_copy") {
                            "Update Sandhill on that computer to copy rows not loaded yet.".into()
                        } else {
                            format!("Could not copy the table: {detail}")
                        };
                        table.copy_message(message);
                    }
                }
            });
        });
        None
    }

    pub(super) fn cancel_copy(&self) {
        self.0.copies.set(self.0.copies.get() + 1);
        self.0.copying.set(None);
    }

    pub(super) fn invalidate_copy(&self) {
        if self.0.copying.get_untracked().is_some() {
            self.cancel_copy();
            self.copy_message(CHANGED);
        }
    }

    pub(super) fn copy_message(&self, text: impl Into<String>) {
        self.0.copy_note.set(Some(Note::Message(text.into())));
    }

    fn finish_copy(&self, copy: u64, cells: u64, text: String) {
        drop(set_clipboard_text(text));
        self.0.copied.set(Some(cells));
        let table = self.clone();
        set_timeout(std::time::Duration::from_secs(5), move || {
            if table.0.copies.get() == copy {
                table.0.copied.set(None);
            }
        });
    }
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
            from_page(&page, &block, None, false).unwrap().unwrap(),
            "2.31\t3.1e-131\tT cell\n-1.07\t\t\"say \"\"B\"\"\"\nInf\t0.04\t\"tab\there\""
        );
        // The `#` column in the block brings the row names.
        let block = Block {
            rows: 11..13,
            labels: true,
            columns: vec![0],
        };
        assert_eq!(
            from_page(&page, &block, None, true).unwrap().unwrap(),
            "MS4A1\t812\nLYZ\t0.3"
        );
        // With Names: the titles, and the row names in the first column
        // under an empty corner, whether or not the block had them.
        let titles = vec!["baseMean".into()];
        let without = Block {
            labels: false,
            ..block.clone()
        };
        for block in [&block, &without] {
            assert_eq!(
                from_page(&page, block, Some(&titles), true)
                    .unwrap()
                    .unwrap(),
                "\tbaseMean\nMS4A1\t812\nLYZ\t0.3"
            );
        }
        // Row numbers aren't names: only the titles come.
        assert_eq!(
            from_page(&page, &without, Some(&titles), false)
                .unwrap()
                .unwrap(),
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
                false,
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
        assert!(from_page(&long, &block, None, false).is_none());
    }

    mod rectangles {
        //! A copy is exactly the selected rectangle, and the cell limit
        //! counts exactly the cells copied
        //! (`docs/design/property-tests-plan.md`, section 3.6).
        use super::*;
        use proptest::prelude::*;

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

        fn value() -> impl Strategy<Value = Value> {
            prop_oneof![
                Just(Value::Null),
                any::<i32>().prop_map(Value::from),
                (-1e6..1e6f64).prop_map(Value::from),
                "(TP53|GAPDH|\t|\n|\r|\"|é| ){0,5}".prop_map(Value::from),
            ]
        }

        proptest! {
            #[test]
            fn a_copy_is_exactly_the_selected_rectangle(
                offset in 0..4u32,
                held in Just((0..7u32).collect::<Vec<_>>()).prop_shuffle(),
                held_count in 1..7usize,
                shown_count in 1..7usize,
                height in 1..6usize,
                values in prop::collection::vec(prop::collection::vec(value(), 7), 6),
                corner in (any::<prop::sample::Index>(), any::<prop::sample::Index>(),
                           any::<prop::sample::Index>(), any::<prop::sample::Index>()),
                names in any::<bool>(),
                titles in any::<bool>(),
            ) {
                // The page holds some table columns; the grid shows some of them.
                let held: Vec<u32> = held[..held_count].to_vec();
                let shown: Vec<u32> = held[..shown_count.min(held.len())].to_vec();
                let labels: Vec<String> = (0..height).map(|r| format!("GENE{r}\t\"x\"")).collect();
                let rows: Vec<Vec<Value>> = values[..height].iter().map(|r| r[..held.len()].to_vec()).collect();
                let page = super::super::super::buffered(offset, held.clone(), labels.clone(), rows.clone());
                let total = offset + height as u32;
                let grid = shown.len() as u32 + 1;
                let pick = |i: prop::sample::Index, n: u32| i.index(n as usize) as u32;
                let start = (offset + pick(corner.0, height as u32), pick(corner.1, grid));
                let end = (offset + pick(corner.2, height as u32), pick(corner.3, grid));
                let block = block(Some(range(start, end)), &shown, total).unwrap();
                let (r0, r1) = (start.0.min(end.0), start.0.max(end.0));
                let (c0, c1) = (start.1.min(end.1), start.1.max(end.1));
                prop_assert_eq!(block.rows.clone(), r0..r1 + 1);
                prop_assert_eq!(block.labels, c0 == 0);
                let columns: Vec<u32> = (c0.max(1)..=c1).map(|c| shown[c as usize - 1]).collect();
                prop_assert_eq!(&block.columns, &columns);

                let show_labels = names || block.labels;
                let names_of: Vec<String> = block.columns.iter().map(|c| format!("col {c}")).collect();
                let text = from_page(&page, &block, titles.then_some(names_of.as_slice()), show_labels)
                    .unwrap()
                    .unwrap();
                let mut expected: Vec<Vec<String>> = Vec::new();
                if titles {
                    expected.push(show_labels.then(String::new).into_iter().chain(names_of.clone()).collect());
                }
                for row in block.rows.clone() {
                    let i = (row - offset) as usize;
                    let mut line = Vec::new();
                    if show_labels {
                        line.push(labels[i].clone());
                    }
                    for c in &block.columns {
                        let at = held.iter().position(|h| h == c).unwrap();
                        line.push(copy_cell_text(rows[i][at].clone()));
                    }
                    expected.push(line);
                }
                let width = block.columns.len() + usize::from(show_labels);
                // A single cell is its bare text; a block reads back cell by cell.
                if expected.len() == 1 && width == 1 {
                    prop_assert_eq!(&text, &expected[0][0]);
                } else {
                    prop_assert_eq!(read_back(&text), expected);
                }
                prop_assert_eq!(copied_cells(&block, show_labels), block.height() * width as u64);
            }
        }
    }
}
