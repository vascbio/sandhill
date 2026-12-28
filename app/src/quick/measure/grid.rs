//! The grid a table of measurements is typed or pasted into
//! (`docs/design/stats-graphs-plan.md`, section 2 and phase 1's `p1-typing`
//! and `p1-paste`): the group names over the columns, the rows' names
//! before them, the numbers between, and a spare column and row to grow
//! into. Pure: the screen (`view::grid`) draws it and sends it keys.
//!
//! Places are counted as the screen shows them: row 0 holds the group
//! names and column 0 the rows' names, so the first number is at (1, 1).
//! The row after the last and the column after the last are the spare
//! ones. Every change is one step on Sandhill's own undo list, a whole
//! paste included.
//!
//! A number is kept as written when R reads it as written (`39.0`), else
//! as its value with a dot (`4,2` from a paste that agrees on decimal
//! commas is kept as `4.2`, `12%` as `12`). Text where a number belongs is
//! kept as it is, with the paste reader's reason (`<0.5`, `n.d.`, a date
//! Excel made), and never turned into a number.
//!
//! A value left out is marked in its own cell: the mark goes by the row
//! and the column themselves ([`Line`]), not by their names, which can be
//! changed, emptied or used twice, nor by their places, which a paste
//! moves (`moved` finds them again).

use std::collections::BTreeMap;

use sandhill_daemon::quick::paste::{self, Decimals, Kind, Reason};
use sandhill_proto::CellPlace;

/// The most changes kept to undo.
const UNDO_LIMIT: usize = 200;

/// Why a cell that should hold a number does not.
#[derive(Debug, Clone, PartialEq)]
pub enum Mark {
    /// It looks like a number gone wrong: a limit, "n.d.", a date Excel
    /// made, two numbers, a comma that reads two ways.
    Reason(Reason),
    /// Words where a number belongs.
    Text,
}

/// A cell between the names: a number, text with its mark, or nothing (a
/// missing value).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Cell {
    pub text: String,
    pub mark: Option<Mark>,
}

impl Cell {
    /// The cell's number, when it holds one.
    pub fn number(&self) -> Option<f64> {
        if self.mark.is_some() || self.text.is_empty() {
            return None;
        }
        self.text.parse::<f64>().ok().filter(|v| v.is_finite())
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// A cell from what a paste reader made of `text`.
    fn read(text: &str, kind: &Kind) -> Cell {
        match kind {
            Kind::Empty => Cell::default(),
            Kind::Number { value, .. } => Cell {
                text: number_text(text.trim(), *value),
                mark: None,
            },
            Kind::Text { reason } => Cell {
                text: clean(text),
                mark: Some(reason.clone().map_or(Mark::Text, Mark::Reason)),
            },
        }
    }
}

/// A place in the grid: row 0 names the groups, column 0 names the rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Pos {
    pub row: usize,
    pub col: usize,
}

impl Pos {
    pub const fn new(row: usize, col: usize) -> Self {
        Pos { row, col }
    }
}

/// A row or a column itself, whatever its name and place are now. The
/// column of the rows' names is [`NAMES`].
pub type Line = u32;
pub(super) const NAMES: Line = 0;

/// What the grid held before a change, to undo it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Snapshot {
    pub(super) names_head: String,
    pub(super) groups: Vec<String>,
    pub(super) names: Vec<String>,
    pub(super) cells: Vec<Vec<Cell>>,
    pub(super) row_ids: Vec<Line>,
    pub(super) col_ids: Vec<Line>,
    pub(super) numbers: Line,
    active: Pos,
}

/// A table of measurements by group, as typed or pasted.
#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    /// The name over the rows' names (the top left cell): empty in a
    /// table typed in groups side by side; a table of several measures
    /// keeps its first column's (Experiment).
    pub names_head: String,
    /// The groups' names, left to right (the top row).
    pub groups: Vec<String>,
    /// The rows' names, top to bottom (the first column); empty when the
    /// row has none.
    pub names: Vec<String>,
    /// The values: one row for each name, one cell for each group.
    pub cells: Vec<Vec<Cell>>,
    /// The cell picked, where typing goes.
    pub active: Pos,
    /// The numbers came from a paste.
    pub pasted: bool,
    /// The decimal mark the last paste used.
    pub decimals: Decimals,
    /// The table's file holds the rows' names before the values, as
    /// Sandhill writes it; a file read as it is may have no such column.
    pub names_in_file: bool,
    /// The file has names over its columns: one read as it is may begin
    /// with values, which R would take for them.
    pub headings_in_file: bool,
    pub(super) row_ids: Vec<Line>,
    pub(super) col_ids: Vec<Line>,
    /// Another one after a paste that holds none of the numbers there were:
    /// the names are those of another table, not new names of this one's.
    pub(super) numbers: Line,
    /// The last [`Line`] given.
    last_id: Line,
    /// The values left out, by row and column, with the reason. Undo and
    /// redo leave them as they are: one whose row is undone away is here
    /// when the row comes back.
    left: BTreeMap<(Line, Line), String>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
}

impl Default for Grid {
    fn default() -> Self {
        Grid::new(3, 5)
    }
}

/// A name or a cell's text as the table file can hold it: one line, no
/// tabs, no spaces at the ends.
pub fn clean(text: &str) -> String {
    text.replace(['\t', '\r', '\n'], " ").trim().to_string()
}

/// A number's text as R reads it: kept as written when it is plain
/// digits with a dot, else the value.
fn number_text(written: &str, value: f64) -> String {
    let plain = {
        let digits = written.strip_prefix('-').unwrap_or(written);
        let mut parts = digits.splitn(2, '.');
        let whole = parts.next().unwrap_or("");
        let decimals = parts.next();
        !whole.is_empty()
            && whole.bytes().all(|b| b.is_ascii_digit())
            && decimals.is_none_or(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
    };
    if plain && written.parse::<f64>().ok() == Some(value) {
        written.to_string()
    } else {
        format!("{value}")
    }
}

impl Grid {
    /// An empty table: `groups` columns named Group 1, Group 2…, and
    /// `rows` rows without names; the first number's cell picked.
    pub fn new(groups: usize, rows: usize) -> Self {
        let mut grid = Grid {
            names_head: String::new(),
            groups: (1..=groups).map(|n| format!("Group {n}")).collect(),
            names: vec![String::new(); rows],
            cells: vec![vec![Cell::default(); groups]; rows],
            active: Pos::new(1, 1),
            pasted: false,
            decimals: Decimals::Unsettled,
            names_in_file: true,
            headings_in_file: true,
            row_ids: Vec::new(),
            col_ids: Vec::new(),
            numbers: NAMES,
            last_id: NAMES,
            left: BTreeMap::new(),
            undo: Vec::new(),
            redo: Vec::new(),
        };
        grid.name_lines();
        grid
    }

    pub(super) fn new_line(&mut self) -> Line {
        self.last_id += 1;
        self.last_id
    }

    /// Gives each row and column that has none its [`Line`].
    fn name_lines(&mut self) {
        self.row_ids.truncate(self.names.len());
        self.col_ids.truncate(self.groups.len());
        while self.row_ids.len() < self.names.len() {
            let id = self.new_line();
            self.row_ids.push(id);
        }
        while self.col_ids.len() < self.groups.len() {
            let id = self.new_line();
            self.col_ids.push(id);
        }
    }

    // ---- What is left out ----

    /// The row and column themselves at `pos` (column 0: the rows' names).
    fn lines_at(&self, pos: Pos) -> Option<(Line, Line)> {
        let row = *self.row_ids.get(pos.row.checked_sub(1)?)?;
        let col = match pos.col.checked_sub(1) {
            Some(c) => *self.col_ids.get(c)?,
            None => NAMES,
        };
        Some((row, col))
    }

    /// Leaves out the value at `pos` (or, with its time, a whole row: see
    /// [`Self::row_left_out`]); false when no value can be there.
    pub fn leave_out(&mut self, pos: Pos, reason: String) -> bool {
        self.name_lines();
        let Some(at) = self.lines_at(pos) else {
            return false;
        };
        self.left.insert(at, reason);
        true
    }

    /// The value at `pos` is used again.
    pub fn put_back(&mut self, pos: Pos) {
        if let Some(at) = self.lines_at(pos) {
            self.left.remove(&at);
        }
    }

    /// Why the value at `pos` is left out, if it is.
    pub fn left_out(&self, pos: Pos) -> Option<&str> {
        self.left.get(&self.lines_at(pos)?).map(String::as_str)
    }

    /// Whether anything in the row (from 0) is left out: where a row is one
    /// person, the person.
    pub fn row_left_out(&self, row: usize) -> bool {
        self.row_ids
            .get(row)
            .is_some_and(|id| self.left.range((*id, NAMES)..=(*id, Line::MAX)).count() > 0)
    }

    /// The cells left out, row by row, with why.
    pub fn left_cells(&self) -> Vec<(Pos, &str)> {
        if self.left.is_empty() {
            return Vec::new();
        }
        let cols = std::iter::once(NAMES).chain(self.col_ids.iter().copied());
        let cols: Vec<Line> = cols.collect();
        let mut out = Vec::new();
        for (r, row) in self.row_ids.iter().enumerate() {
            for (c, col) in cols.iter().enumerate() {
                if let Some(why) = self.left.get(&(*row, *col)) {
                    out.push((Pos::new(r + 1, c), why.as_str()));
                }
            }
        }
        out
    }

    /// The rows and columns of everything left out.
    pub(super) fn left_lines(&self) -> impl Iterator<Item = (Line, Line)> + '_ {
        self.left.keys().copied()
    }

    /// Leaves out in a new row (or column) what is left out in every one of
    /// `was`, those that held the same.
    pub(super) fn leave_out_alike(&mut self, new: Line, was: &[Line], row: bool) {
        let of = |id: Line| -> BTreeMap<Line, String> {
            self.left
                .iter()
                .filter(|((r, c), _)| if row { *r == id } else { *c == id })
                .map(|((r, c), why)| (if row { *c } else { *r }, why.clone()))
                .collect()
        };
        let Some((first, others)) = was.split_first() else {
            return;
        };
        let mut alike = of(*first);
        for id in others {
            let these = of(*id);
            alike.retain(|other, _| these.contains_key(other));
        }
        for (other, why) in alike {
            let at = if row { (new, other) } else { (other, new) };
            self.left.insert(at, why);
        }
    }

    /// Whether the row and the column at `pos` of `other`, this table as it
    /// was, are still in it.
    pub(super) fn has_line_of(&self, other: &Grid, pos: Pos) -> bool {
        self.same_place(other, pos).is_some()
    }

    /// Where they cross now.
    pub(super) fn same_place(&self, other: &Grid, pos: Pos) -> Option<Pos> {
        let (row, col) = other.lines_at(pos)?;
        let at = |all: &[Line], line: Line| Some(all.iter().position(|l| *l == line)? + 1);
        let col = match col {
            NAMES => 0,
            _ => at(&self.col_ids, col)?,
        };
        Some(Pos::new(at(&self.row_ids, row)?, col))
    }

    /// Whether the value at `pos` of `other`, this table as it was, may be
    /// in this one: something is where its row and its column cross, each
    /// the same as before or one that wasn't there.
    pub(super) fn may_have(&self, other: &Grid, pos: Pos) -> bool {
        let Some((row, col)) = other.lines_at(pos) else {
            return false;
        };
        let places = |now: &[Line], was: &[Line], line: Line| -> Vec<usize> {
            let same = now.iter().position(|l| *l == line);
            same.map_or_else(
                || (0..now.len()).filter(|&i| !was.contains(&now[i])).collect(),
                |i| vec![i],
            )
        };
        let cols = match col {
            NAMES => vec![0],
            _ => places(&self.col_ids, &other.col_ids, col)
                .into_iter()
                .map(|c| c + 1)
                .collect(),
        };
        places(&self.row_ids, &other.row_ids, row)
            .into_iter()
            .any(|r| {
                cols.iter()
                    .any(|&c| !self.text(Pos::new(r + 1, c)).is_empty())
            })
    }

    // ---- Places in the table's file ----

    /// Column `col` as shown (0: the rows' names), in the table's file.
    pub fn file_column(&self, col: usize) -> usize {
        if self.names_in_file {
            col
        } else {
            col.saturating_sub(1)
        }
    }

    /// The file's line (from 1, after the names) of a row (from 0).
    pub fn line(&self, row: usize) -> Option<usize> {
        Some(self.used_rows().iter().position(|&r| r == row)? + 1)
    }

    /// Where `pos` is in the table's file, and what it holds there; none
    /// in a row that the file doesn't have.
    pub fn file_place(&self, pos: Pos) -> Option<CellPlace> {
        let row = pos.row.checked_sub(1)?;
        Some(CellPlace {
            line: self.line(row)?,
            column: self.file_column(pos.col),
            text: clean(self.text(pos)),
        })
    }

    /// The cell at a place in the table's file.
    pub fn at_place(&self, place: &CellPlace) -> Option<Pos> {
        let row = *self.used_rows().get(place.line.checked_sub(1)?)?;
        let col = place.column + usize::from(!self.names_in_file);
        (col <= self.cols()).then(|| Pos::new(row + 1, col))
    }

    /// Rows of values (the spare one not counted).
    pub fn rows(&self) -> usize {
        self.names.len()
    }

    /// Columns of values (the spare one not counted).
    pub fn cols(&self) -> usize {
        self.groups.len()
    }

    /// The spare row's place, after the last.
    pub fn spare_row(&self) -> usize {
        self.rows() + 1
    }

    /// The spare column's place, after the last.
    pub fn spare_col(&self) -> usize {
        self.cols() + 1
    }

    /// The text shown at `pos` (none in the corner and the spares).
    pub fn text(&self, pos: Pos) -> &str {
        match (pos.row, pos.col) {
            (0, 0) => "",
            (0, c) => self.groups.get(c - 1).map_or("", String::as_str),
            (r, 0) => self.names.get(r - 1).map_or("", String::as_str),
            (r, c) => self
                .cells
                .get(r - 1)
                .and_then(|row| row.get(c - 1))
                .map_or("", |cell| cell.text.as_str()),
        }
    }

    /// The value cell at `pos`, when there is one there.
    pub fn cell(&self, pos: Pos) -> Option<&Cell> {
        if pos.row == 0 || pos.col == 0 {
            return None;
        }
        self.cells.get(pos.row - 1)?.get(pos.col - 1)
    }

    /// No value and no name typed anywhere.
    pub fn is_empty(&self) -> bool {
        self.cells.iter().flatten().all(Cell::is_empty) && self.names.iter().all(String::is_empty)
    }

    /// No value typed (names may be).
    pub fn no_values(&self) -> bool {
        self.cells.iter().flatten().all(Cell::is_empty)
    }

    /// The row's name as the table file gives it: its own, else its
    /// number, so that two unnamed rows are never one experiment.
    pub fn row_name(&self, row: usize) -> String {
        match self.names.get(row) {
            Some(name) if !name.is_empty() => name.clone(),
            _ => (row + 1).to_string(),
        }
    }

    /// The rows that hold a value or a name: those the table file has.
    pub fn used_rows(&self) -> Vec<usize> {
        (0..self.rows())
            .filter(|&r| !self.names[r].is_empty() || self.cells[r].iter().any(|c| !c.is_empty()))
            .collect()
    }

    /// The groups with a name, by column (from 0), in order.
    pub fn named_groups(&self) -> Vec<(usize, String)> {
        self.groups
            .iter()
            .enumerate()
            .filter(|(_, g)| !g.is_empty())
            .map(|(c, g)| (c, g.clone()))
            .collect()
    }

    /// Moves the picked cell to `pos`, kept inside the grid and its spares.
    pub fn go(&mut self, pos: Pos) {
        self.active = Pos::new(pos.row.min(self.spare_row()), pos.col.min(self.spare_col()));
    }

    /// Moves the picked cell by `rows` down and `cols` right (negative:
    /// up and left), stopping at the edges.
    pub fn step(&mut self, rows: isize, cols: isize) {
        let row = self.active.row.saturating_add_signed(rows);
        let col = self.active.col.saturating_add_signed(cols);
        self.go(Pos::new(row, col));
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            names_head: self.names_head.clone(),
            groups: self.groups.clone(),
            names: self.names.clone(),
            cells: self.cells.clone(),
            row_ids: self.row_ids.clone(),
            col_ids: self.col_ids.clone(),
            numbers: self.numbers,
            active: self.active,
        }
    }

    fn restore(&mut self, s: Snapshot) {
        self.names_head = s.names_head;
        self.groups = s.groups;
        self.names = s.names;
        self.cells = s.cells;
        self.row_ids = s.row_ids;
        self.col_ids = s.col_ids;
        self.numbers = s.numbers;
        self.active = s.active;
    }

    fn remember(&mut self, before: Snapshot) {
        self.undo.push(before);
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Undoes the last change (a whole paste at once); false when there
    /// is none. The cell it changed is picked again.
    pub fn undo(&mut self) -> bool {
        let Some(before) = self.undo.pop() else {
            return false;
        };
        let now = self.snapshot();
        self.restore(before);
        self.redo.push(now);
        true
    }

    /// Does again what was undone; false when nothing was.
    pub fn redo(&mut self) -> bool {
        let Some(after) = self.redo.pop() else {
            return false;
        };
        let now = self.snapshot();
        self.restore(after);
        self.undo.push(now);
        true
    }

    /// Makes room for `pos`: rows and columns up to it, the new groups
    /// named Group 4, Group 5… unless a name is typed there.
    fn grow_to(&mut self, pos: Pos) {
        while self.rows() < pos.row {
            self.names.push(String::new());
            self.cells.push(vec![Cell::default(); self.cols()]);
        }
        while self.cols() < pos.col {
            let mut n = self.cols() + 1;
            let mut name = format!("Group {n}");
            while self.groups.contains(&name) {
                n += 1;
                name = format!("Group {n}");
            }
            self.groups.push(name);
            for row in &mut self.cells {
                row.push(Cell::default());
            }
        }
        self.name_lines();
    }

    /// The numbers already in the table, as text, for reading a new cell
    /// the way the table reads its decimals.
    fn number_texts(&self) -> Vec<String> {
        self.cells
            .iter()
            .flatten()
            .filter(|c| c.mark.is_none() && !c.is_empty())
            .map(|c| c.text.clone())
            .collect()
    }

    /// What `text` typed at a value cell becomes, read beside the table's
    /// numbers (a lone `4,2` among numbers with dots is marked, not read as
    /// 4.2).
    fn typed_cell(&self, text: &str) -> Cell {
        let mut context = self.number_texts();
        context.push(text.to_string());
        let read = paste::read(&paste::to_paste(&[context]));
        match read.rows.first().and_then(|row| row.last()) {
            Some(cell) => Cell::read(text, &cell.kind),
            None => Cell::default(),
        }
    }

    /// Writes `text` at `pos` without remembering it: a name, a group's
    /// name or a value, growing the grid when it is a spare's.
    fn put(&mut self, pos: Pos, text: &str, cell: Option<Cell>) {
        let blank = text.trim().is_empty();
        if blank && (pos.row > self.rows() || pos.col > self.cols()) {
            return;
        }
        match (pos.row, pos.col) {
            (0, 0) => self.names_head = clean(text),
            (0, c) => {
                self.grow_to(Pos::new(0, c));
                self.groups[c - 1] = clean(text);
            }
            (r, 0) => {
                self.grow_to(Pos::new(r, 0));
                self.names[r - 1] = clean(text);
            }
            (r, c) => {
                let cell = cell.unwrap_or_else(|| self.typed_cell(text));
                self.grow_to(Pos::new(r, c));
                self.cells[r - 1][c - 1] = cell;
            }
        }
    }

    /// Types `text` at `pos`: one change, or none when it already holds
    /// it. False when nothing changed.
    pub fn set(&mut self, pos: Pos, text: &str) -> bool {
        let pos = Pos::new(pos.row.min(self.spare_row()), pos.col.min(self.spare_col()));
        if (pos.row, pos.col) == (0, 0) || clean(text) == self.text(pos) {
            return false;
        }
        let before = self.snapshot();
        self.put(pos, text, None);
        if self.snapshot() == before {
            return false;
        }
        self.remember(before);
        true
    }

    /// Types `text` in the picked cell.
    pub fn enter(&mut self, text: &str) -> bool {
        let at = self.active;
        self.set(at, text)
    }

    /// Spreads a paste (Excel's text: tabs and line breaks) from the
    /// picked cell, rows down and columns right, growing the table: one
    /// change. Into a table with no values yet, a paste whose first row
    /// holds no number starts at the group names, and one whose first
    /// column holds no number starts at the rows' names, so a table
    /// copied whole lands whole. False when it held nothing.
    pub fn paste(&mut self, text: &str) -> bool {
        let read = paste::read(text);
        if read.rows.iter().flatten().all(|c| c.kind == Kind::Empty) {
            return false;
        }
        let mut origin = self.active;
        if self.no_values() {
            let words = |cells: &mut dyn Iterator<Item = &paste::Cell>| {
                let cells: Vec<&paste::Cell> = cells.collect();
                cells.iter().all(|c| !matches!(c.kind, Kind::Number { .. }))
                    && cells
                        .iter()
                        .any(|c| matches!(c.kind, Kind::Text { reason: None }))
            };
            let header = read
                .rows
                .first()
                .is_some_and(|row| words(&mut row.iter().skip(1)));
            let names = read.rows.len() > 1
                && words(&mut read.rows.iter().skip(1).filter_map(|row| row.first()));
            if header {
                origin.row = 0;
            }
            if names {
                origin.col = 0;
            }
            if header && !names && origin.col == 0 {
                origin.col = 1;
            }
        }
        let before = self.snapshot();
        for (i, row) in read.rows.iter().enumerate() {
            for (j, cell) in row.iter().enumerate() {
                let pos = Pos::new(origin.row + i, origin.col + j);
                if pos.row == 0 || pos.col == 0 {
                    self.put(pos, &cell.text, None);
                } else {
                    self.put(pos, &cell.text, Some(Cell::read(&cell.text, &cell.kind)));
                }
            }
        }
        if self.snapshot() == before {
            return false;
        }
        let size = (
            read.rows.len(),
            read.rows.iter().map(Vec::len).max().unwrap_or(0),
        );
        super::moved::follow_paste(self, &before, origin, size);
        self.pasted = true;
        self.decimals = read.decimals;
        self.remember(before);
        true
    }

    /// [`Self::paste`] into the empty grid of two things varied, which holds
    /// names of its own. A table copied whole, with its headings, takes the
    /// place of all of them, whatever cell is picked; one that is several
    /// measures lands as it is. Anything else goes where it always did.
    pub(super) fn paste_whole(&mut self, text: &str) -> bool {
        let read = paste::read(text);
        let (groups, repeats) = (super::two_way::groups(self), super::two_way::repeats(self));
        let Some(whole) = super::whole::whole(&read.rows, &groups, &repeats) else {
            return self.paste(text);
        };
        let before = self.snapshot();
        let mut measures = Grid::new(0, 0);
        measures.paste(text);
        if super::several::shape(&measures).is_some() {
            self.names_head = measures.names_head;
            self.groups = measures.groups;
            self.names = measures.names;
            self.cells = measures.cells;
        } else {
            // Without a name of its own, the layout's.
            let rows_head = self.names.first().cloned().unwrap_or_default();
            let named = |name: String, own: String| if name.is_empty() { own } else { name };
            self.names_head = named(whole.columns_head, std::mem::take(&mut self.names_head));
            let typed = std::mem::take(&mut self.names);
            self.names = vec![named(whole.rows_head, rows_head)];
            let repeat = |text: String| Cell {
                text,
                ..Cell::default()
            };
            self.cells = vec![whole.repeats.into_iter().map(repeat).collect()];
            self.groups = whole.groups;
            for (name, cells) in whole.rows {
                let typed = typed.get(self.names.len()).cloned();
                self.names.push(name.or(typed).unwrap_or_default());
                let cells = cells.iter().map(|c| Cell::read(&c.text, &c.kind));
                self.cells.push(cells.collect());
            }
        }
        self.active = Pos::new(
            self.active.row.min(self.spare_row()),
            self.active.col.min(self.spare_col()),
        );
        // Another table: none of its rows or columns was here before.
        self.row_ids.clear();
        self.col_ids.clear();
        self.name_lines();
        self.numbers = self.new_line();
        self.pasted = true;
        self.decimals = read.decimals;
        self.remember(before);
        true
    }

    /// The table as Sandhill saves it (`tables/<name>.tsv`): the first
    /// header cell the rows' names' own (empty but in a table of several
    /// measures), then the groups' names; each row its name (its
    /// number when it has none) and its cells. Rows with nothing in them
    /// are left out, and so are the columns after the last with a name or
    /// a value: one without a name before it keeps its place, as places
    /// are how the values are found. R reads the rest as typed.
    pub fn tsv(&self) -> String {
        let cols = (0..self.cols())
            .rfind(|&c| {
                !self.groups[c].is_empty() || self.cells.iter().any(|row| !row[c].is_empty())
            })
            .map_or(0, |c| c + 1);
        let mut out = clean(&self.names_head);
        for g in &self.groups[..cols] {
            out.push('\t');
            out.push_str(&clean(g));
        }
        out.push('\n');
        for r in self.used_rows() {
            out.push_str(&clean(&self.row_name(r)));
            for cell in &self.cells[r][..cols] {
                out.push('\t');
                out.push_str(&clean(&cell.text));
            }
            out.push('\n');
        }
        out
    }

    /// The table as a table of its own, written by Sandhill: its values,
    /// names and what is left out, without what came before.
    pub fn copy(&self) -> Grid {
        Grid {
            names_in_file: true,
            headings_in_file: true,
            active: Pos::new(1, 1),
            undo: Vec::new(),
            redo: Vec::new(),
            ..self.clone()
        }
    }

    /// A table read back from its file (as [`Grid::tsv`] writes it): the
    /// first row the groups, the first column the rows' names.
    pub fn from_tsv(text: &str) -> Grid {
        let read = paste::read(text);
        let mut rows = read.rows.into_iter();
        let Some(header) = rows.next() else {
            return Grid::new(3, 5);
        };
        let groups: Vec<String> = header.iter().skip(1).map(|c| clean(&c.text)).collect();
        let mut grid = Grid {
            names_head: header.first().map(|c| clean(&c.text)).unwrap_or_default(),
            groups,
            decimals: read.decimals,
            ..Grid::new(0, 0)
        };
        for row in rows {
            let mut cells: Vec<Cell> = row
                .iter()
                .skip(1)
                .map(|c| Cell::read(&c.text, &c.kind))
                .collect();
            cells.resize(grid.cols(), Cell::default());
            grid.names
                .push(row.first().map(|c| clean(&c.text)).unwrap_or_default());
            grid.cells.push(cells);
        }
        if grid.cols() == 0 {
            return Grid::new(3, 5);
        }
        grid.name_lines();
        grid
    }

    /// The value cells that hold text instead of a number: place, text
    /// and why.
    pub fn marks(&self) -> Vec<(Pos, &str, &Mark)> {
        let mut out = Vec::new();
        for (r, row) in self.cells.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                if let Some(mark) = &cell.mark {
                    out.push((Pos::new(r + 1, c + 1), cell.text.as_str(), mark));
                }
            }
        }
        out
    }

    /// The cells that hold numbers.
    pub fn numbers(&self) -> usize {
        self.cells
            .iter()
            .flatten()
            .filter(|c| c.number().is_some())
            .count()
    }

    /// The cells with anything typed in them.
    pub fn filled(&self) -> usize {
        self.cells
            .iter()
            .flatten()
            .filter(|c| !c.is_empty())
            .count()
    }

    /// Each named group's numbers, with the rows they are in (from 0).
    pub fn values(&self) -> Vec<(String, Vec<(usize, f64)>)> {
        self.named_groups()
            .into_iter()
            .map(|(c, g)| {
                let values = (0..self.rows())
                    .filter_map(|r| self.cells[r][c].number().map(|v| (r, v)))
                    .collect();
                (g, values)
            })
            .collect()
    }

    /// A name used by two groups, if one is.
    pub fn same_group_name(&self) -> Option<String> {
        let named = self.named_groups();
        named
            .iter()
            .enumerate()
            .find(|(i, (_, g))| named[..*i].iter().any(|(_, h)| h == g))
            .map(|(_, (_, g))| g.clone())
    }

    /// A name used by two rows, if one is.
    pub fn same_row_name(&self) -> Option<String> {
        let names: Vec<String> = self.used_rows().iter().map(|&r| self.row_name(r)).collect();
        names
            .iter()
            .enumerate()
            .find(|(i, n)| names[..*i].contains(n))
            .map(|(_, n)| n.clone())
    }

    /// A column with values but no name over it (from 1, as shown).
    pub fn unnamed_group(&self) -> Option<usize> {
        (0..self.cols())
            .find(|&c| self.groups[c].is_empty() && self.cells.iter().any(|row| !row[c].is_empty()))
            .map(|c| c + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The drawings' made-up table: PSA in the medium of LNCaP cells.
    pub(crate) const PSA: &str = "\tVehicle\tR1881\tR1881 + Enza\r\n\
Exp 1\t5.2\t39.0\t12.4\r\n\
Exp 2\t2.3\t17.8\t5.9\r\n\
Exp 3\t3.3\t30.3\t9.0\r\n\
Exp 4\t3.1\t22.9\t10.0\r\n\
Exp 5\t4.4\t30.2\t10.1\r\n";

    fn psa() -> Grid {
        let mut g = Grid::new(3, 5);
        assert!(g.paste(PSA));
        g
    }

    #[test]
    fn a_new_table_has_three_named_groups_and_five_empty_rows() {
        let g = Grid::new(3, 5);
        assert_eq!(g.groups, ["Group 1", "Group 2", "Group 3"]);
        assert_eq!(g.rows(), 5);
        assert_eq!(g.active, Pos::new(1, 1));
        assert!(g.is_empty());
        assert_eq!(g.tsv(), "\tGroup 1\tGroup 2\tGroup 3\n");
    }

    #[test]
    fn typing_keeps_a_number_and_return_moves_down() {
        let mut g = Grid::new(3, 5);
        assert!(g.enter("5.2"));
        g.step(1, 0);
        assert!(g.enter("2.3"));
        g.step(1, 0);
        assert_eq!(g.active, Pos::new(3, 1));
        assert_eq!(g.text(Pos::new(1, 1)), "5.2");
        assert_eq!(g.cell(Pos::new(2, 1)).unwrap().number(), Some(2.3));
        // The same text again is no change.
        g.go(Pos::new(1, 1));
        assert!(!g.enter("5.2"));
    }

    #[test]
    fn tab_and_the_arrows_move_and_stop_at_the_spares() {
        let mut g = Grid::new(3, 5);
        g.step(0, 1);
        assert_eq!(g.active, Pos::new(1, 2));
        for _ in 0..10 {
            g.step(0, 1);
        }
        assert_eq!(g.active, Pos::new(1, 4), "the spare column is the last");
        for _ in 0..10 {
            g.step(-1, -1);
        }
        assert_eq!(g.active, Pos::new(0, 0));
        for _ in 0..10 {
            g.step(1, 0);
        }
        assert_eq!(g.active, Pos::new(6, 0), "the spare row is the last");
    }

    #[test]
    fn typing_into_the_spare_row_and_column_grows_the_table() {
        let mut g = Grid::new(3, 5);
        assert!(g.set(Pos::new(6, 1), "4.4"));
        assert_eq!(g.rows(), 6);
        assert!(g.set(Pos::new(1, 4), "7"));
        assert_eq!(g.groups[3], "Group 4");
        assert!(g.set(Pos::new(0, 5), "DMSO"));
        assert_eq!(g.cols(), 5);
        assert_eq!(g.groups[4], "DMSO");
        // Nothing typed in a spare is nothing.
        assert!(!g.set(Pos::new(8, 1), "  "));
        assert_eq!(g.rows(), 6);
    }

    #[test]
    fn escape_is_the_screens_and_undo_puts_back_a_typed_value() {
        let mut g = Grid::new(3, 5);
        g.enter("5.2");
        g.step(1, 0);
        g.enter("2.3");
        assert!(g.undo());
        assert_eq!(g.text(Pos::new(2, 1)), "");
        assert_eq!(g.active, Pos::new(2, 1), "the undone cell is picked again");
        assert!(g.redo());
        assert_eq!(g.text(Pos::new(2, 1)), "2.3");
        assert!(g.undo() && g.undo());
        assert!(!g.undo());
        assert!(g.is_empty());
    }

    #[test]
    fn a_paste_of_a_whole_table_lands_on_the_names_and_is_one_change() {
        let mut g = psa();
        assert_eq!(g.groups, ["Vehicle", "R1881", "R1881 + Enza"]);
        assert_eq!(g.names, ["Exp 1", "Exp 2", "Exp 3", "Exp 4", "Exp 5"]);
        assert_eq!(g.text(Pos::new(1, 2)), "39.0");
        assert_eq!(g.numbers(), 15);
        assert!(g.pasted);
        assert!(g.marks().is_empty());
        assert!(g.undo());
        assert!(g.no_values(), "one undo takes the whole paste");
        assert_eq!(g.groups, ["Group 1", "Group 2", "Group 3"]);
    }

    #[test]
    fn a_paste_spreads_from_the_picked_cell_and_grows_the_table() {
        let mut g = psa();
        g.go(Pos::new(5, 3));
        assert!(g.paste("11.1\t1\r\n12.2\t2\r\n13.3\t3\r\n"));
        assert_eq!(g.rows(), 7);
        assert_eq!(g.cols(), 4);
        assert_eq!(g.groups[3], "Group 4");
        assert_eq!(g.text(Pos::new(7, 3)), "13.3");
        assert_eq!(g.text(Pos::new(6, 4)), "2");
        // Numbers pasted into a table that has some start where picked,
        // whatever the first row holds.
        assert_eq!(g.text(Pos::new(1, 1)), "5.2");
    }

    #[test]
    fn cells_the_reader_will_not_guess_are_marked_not_read() {
        let mut g = Grid::new(3, 5);
        let pasted = PSA
            .replace("Exp 2\t2.3", "Exp 2\t<0.5")
            .replace("Exp 3\t3.3\t30.3\t9.0", "Exp 3\t3.3\t30.3\tn.d.")
            .replace("Exp 4\t3.1\t22.9\t10.0", "Exp 4\t3.1\t22.9\t10-Mar")
            .replace("Exp 5\t4.4\t30.2", "Exp 5\t4.4\t30.2 / 29.8");
        assert!(g.paste(&pasted));
        let marks = g.marks();
        assert_eq!(marks.len(), 4);
        assert_eq!(g.numbers(), 11);
        assert!(matches!(
            marks[0],
            (
                Pos { row: 2, col: 1 },
                "<0.5",
                Mark::Reason(Reason::Limit { .. })
            )
        ));
        assert!(matches!(
            g.cell(Pos::new(3, 3)).unwrap().mark,
            Some(Mark::Reason(Reason::NotDetermined))
        ));
        assert!(matches!(
            g.cell(Pos::new(4, 3)).unwrap().mark,
            Some(Mark::Reason(Reason::Date {
                day: Some(10),
                month: Some(3)
            }))
        ));
        assert!(matches!(
            g.cell(Pos::new(5, 2)).unwrap().mark,
            Some(Mark::Reason(Reason::SeveralNumbers(_)))
        ));
        // Typing a number over a marked cell takes the mark away.
        g.go(Pos::new(3, 3));
        assert!(g.enter("9.0"));
        assert_eq!(g.marks().len(), 3);
        // Words typed where a number belongs are marked too.
        g.go(Pos::new(1, 1));
        assert!(g.enter("high"));
        assert_eq!(g.cell(Pos::new(1, 1)).unwrap().mark, Some(Mark::Text));
    }

    #[test]
    fn numbers_are_kept_as_r_reads_them() {
        let mut g = Grid::new(2, 3);
        assert!(g.paste("4,2\t12,5\r\n3,1\t1.250,5\r\n"));
        assert_eq!(g.text(Pos::new(1, 1)), "4.2");
        assert_eq!(g.text(Pos::new(2, 2)), "1250.5");
        let mut g = Grid::new(2, 3);
        g.enter("39.0");
        g.step(1, 0);
        g.enter("12%");
        assert_eq!(g.text(Pos::new(1, 1)), "39.0");
        assert_eq!(g.text(Pos::new(2, 1)), "12");
        // A lone comma among numbers with dots reads two ways: marked.
        g.step(1, 0);
        g.enter("4,2");
        assert!(matches!(
            g.cell(Pos::new(3, 1)).unwrap().mark,
            Some(Mark::Reason(Reason::DecimalMark { .. }))
        ));
    }

    #[test]
    fn renaming_a_group_is_typing_in_the_top_row() {
        let mut g = psa();
        assert!(g.set(Pos::new(0, 1), "DMSO"));
        assert_eq!(g.groups[0], "DMSO");
        assert!(g.undo());
        assert_eq!(g.groups[0], "Vehicle");
        assert!(g.set(Pos::new(0, 2), "Vehicle"));
        assert_eq!(g.same_group_name().as_deref(), Some("Vehicle"));
        assert!(!g.set(Pos::new(0, 0), "corner"));
    }

    #[test]
    fn the_file_holds_what_r_reads_and_reads_back_the_same() {
        let mut g = psa();
        g.go(Pos::new(3, 3));
        g.enter("n.d.");
        let tsv = g.tsv();
        assert!(tsv.starts_with("\tVehicle\tR1881\tR1881 + Enza\n"));
        assert!(tsv.contains("Exp 3\t3.3\t30.3\tn.d.\n"));
        let back = Grid::from_tsv(&tsv);
        assert_eq!(back.groups, g.groups);
        assert_eq!(back.names, g.names);
        assert_eq!(back.cells, g.cells);
        // Unnamed rows are named by their number; empty rows are left out.
        let mut g = Grid::new(2, 4);
        g.set(Pos::new(1, 1), "1");
        g.set(Pos::new(3, 2), "2");
        assert_eq!(g.tsv(), "\tGroup 1\tGroup 2\n1\t1\t\n3\t\t2\n");
        assert_eq!(g.same_row_name(), None);
        // Tabs and line breaks never reach the file.
        g.set(Pos::new(0, 1), "a\tb");
        assert!(g.tsv().starts_with("\ta b\t"));
    }
}
