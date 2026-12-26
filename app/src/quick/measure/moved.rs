//! Which row and which column is which after a paste over the table: one
//! may come before others, be gone, have moved or have another name. What
//! is left out goes by the row and the column themselves (`grid`), so each
//! of them is found again here: by all it holds, else by its name, else by
//! what it holds in the rows or columns found by then, else by its place
//! while it holds something it held and what was left out there is still the
//! same. A row or column that is found nowhere is a new one,
//! and nothing in it is left out or was chosen.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::grid::{Cell, Grid, Line, Pos, Snapshot};

/// The rows' or the columns' identities being found: what each had before
/// (`was`) and has now (`now`, none until found).
struct Found {
    was: Vec<Line>,
    now: Vec<Option<Line>>,
    /// Those that are one of before a second time: a shorter table pasted
    /// over a longer one leaves its last rows, which it holds too.
    again: Vec<(usize, Vec<Line>)>,
}

/// How [`Found::by`] matches.
#[derive(Clone, Copy, PartialEq)]
enum Match {
    /// A key that one had before and one has now.
    One,
    /// The same contents: in order, whatever their number.
    InOrder,
}

impl Found {
    fn new(was: &[Line], now: usize) -> Self {
        Found {
            was: was.to_vec(),
            now: vec![None; now],
            again: Vec::new(),
        }
    }

    /// Each is where it was.
    fn stay(&mut self) {
        for (now, was) in self.now.iter_mut().zip(&self.was) {
            *now = Some(*was);
        }
    }

    fn taken(&self, id: Line) -> bool {
        self.now.contains(&Some(id))
    }

    /// Matches those not found yet whose keys are the same; one with no key
    /// matches nothing.
    fn by<K: std::hash::Hash + Eq>(
        &mut self,
        how: Match,
        before: impl Fn(usize) -> Option<K>,
        after: impl Fn(usize) -> Option<K>,
    ) {
        let mut old: HashMap<K, Vec<Line>> = HashMap::new();
        for (i, id) in self.was.iter().enumerate() {
            if !self.taken(*id)
                && let Some(k) = before(i)
            {
                old.entry(k).or_default().push(*id);
            }
        }
        let mut new: HashMap<K, Vec<usize>> = HashMap::new();
        for i in (0..self.now.len()).filter(|&i| self.now[i].is_none()) {
            if let Some(k) = after(i) {
                new.entry(k).or_default().push(i);
            }
        }
        for (k, places) in new {
            let Some(from) = old.get(&k) else { continue };
            if how == Match::One && (from.len(), places.len()) != (1, 1) {
                continue;
            }
            for (n, &j) in places.iter().enumerate() {
                match from.get(n) {
                    Some(id) => self.now[j] = Some(*id),
                    None => self.again.push((j, from.clone())),
                }
            }
        }
    }

    /// Where each identity found is now.
    fn places(&self) -> BTreeMap<Line, usize> {
        self.now
            .iter()
            .enumerate()
            .filter_map(|(i, id)| id.map(|id| (id, i)))
            .collect()
    }
}

/// A name, or none when it is empty.
fn said(name: &str) -> Option<String> {
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// The columns' names, one over only the first of its repeats carrying on
/// over the next (a merged cell, as `two_way::columns` reads it). The
/// grid's own "Group 3" over the third column names nothing.
fn heads(groups: &[String]) -> Vec<Option<String>> {
    let mut last = None;
    groups
        .iter()
        .enumerate()
        .map(|(c, name)| {
            let own = name.trim() == format!("Group {}", c + 1);
            if !own && let Some(name) = said(name) {
                last = Some(name);
            }
            last.clone()
        })
        .collect()
}

/// What a row (or column) holds, for telling it by; none when nothing.
fn held<'a>(cells: impl Iterator<Item = &'a Cell>) -> Option<Vec<String>> {
    let held: Vec<String> = cells.map(|c| c.text.trim().to_string()).collect();
    held.iter().any(|t| !t.is_empty()).then_some(held)
}

/// After a paste into `grid` from `origin`, `rows` by `cols` cells, over
/// what was `before`: its rows and columns get back the identities they
/// had. A paste over part of the rows' values moves no row, and one over
/// part of the columns' no column.
pub(super) fn follow_paste(
    grid: &mut Grid,
    before: &Snapshot,
    origin: Pos,
    (tall, wide): (usize, usize),
) {
    let filled = |r: usize, c: usize| !before.cells[r][c].is_empty();
    let last_row =
        (0..before.names.len()).rfind(|&r| (0..before.groups.len()).any(|c| filled(r, c)));
    let last_col =
        (0..before.groups.len()).rfind(|&c| (0..before.names.len()).any(|r| filled(r, c)));
    let left: HashSet<(Line, Line)> = grid.left_lines().collect();
    let (Some(last_row), Some(last_col)) = (last_row, last_col) else {
        // Into an empty table: what was left out of it isn't what comes to
        // its place.
        for r in 0..grid.row_ids.len() {
            if left.iter().any(|(row, _)| *row == grid.row_ids[r]) {
                grid.row_ids[r] = grid.new_line();
            }
        }
        return;
    };
    // Over most of them, as one or a few may be gone from what is pasted.
    let most = |from: usize, size: usize, last: usize| from <= 1 && 2 * (from + size - 1) > last;
    let rows_move = most(origin.col, wide, last_col + 1);
    let cols_move = most(origin.row, tall, last_row + 1);
    let mut cols = Found::new(&before.col_ids, grid.cols());
    let mut rows = Found::new(&before.row_ids, grid.rows());
    if !cols_move {
        cols.stay();
    }
    if !rows_move {
        rows.stay();
    }

    // One that holds the very same values, whatever its name and in whatever
    // order: its numbers are those that were left out, not its name.
    let all = |cells: &mut dyn Iterator<Item = &Cell>| {
        let mut held = held(cells)?;
        held.retain(|t| !t.is_empty());
        held.sort();
        Some(held)
    };
    cols.by(
        Match::One,
        |c| all(&mut before.cells.iter().map(|row| &row[c])),
        |c| all(&mut grid.cells.iter().map(|row| &row[c])),
    );
    rows.by(
        Match::One,
        |r| all(&mut before.cells[r].iter()),
        |r| all(&mut grid.cells[r].iter()),
    );

    // The columns: by their names, or their names and first cells (two
    // things varied, X and Y: the repeats' names).
    let (was, now) = (heads(&before.groups), heads(&grid.groups));
    cols.by(Match::One, |c| was[c].clone(), |c| now[c].clone());
    let first = |cells: &[Vec<Cell>], c: usize| {
        cells
            .first()
            .map(|row| row[c].text.trim().to_string())
            .filter(|t| !t.is_empty())
    };
    cols.by(
        Match::One,
        |c| Some((was[c].clone(), first(&before.cells, c)?)),
        |c| Some((now[c].clone(), first(&grid.cells, c)?)),
    );

    // The rows: by their names; those that share one, or have none, by
    // what they hold in the columns known by now.
    let name = |names: &[String], r: usize| said(&names[r]);
    rows.by(
        Match::One,
        |r| name(&before.names, r),
        |r| name(&grid.names, r),
    );
    let known: Vec<(usize, usize)> = {
        let now = cols.places();
        before
            .col_ids
            .iter()
            .enumerate()
            .filter_map(|(i, id)| now.get(id).map(|&j| (i, j)))
            .collect()
    };
    rows.by(
        Match::InOrder,
        |r| {
            let held = held(known.iter().map(|&(i, _)| &before.cells[r][i]))?;
            Some((name(&before.names, r), held))
        },
        |r| {
            let held = held(known.iter().map(|&(_, j)| &grid.cells[r][j]))?;
            Some((name(&grid.names, r), held))
        },
    );

    // The columns left, by what they hold in the rows known by now.
    let known: Vec<(usize, usize)> = {
        let now = rows.places();
        before
            .row_ids
            .iter()
            .enumerate()
            .filter_map(|(i, id)| now.get(id).map(|&j| (i, j)))
            .collect()
    };
    cols.by(
        Match::InOrder,
        |c| held(known.iter().map(|&(i, _)| &before.cells[i][c])),
        |c| held(known.iter().map(|&(_, j)| &grid.cells[j][c])),
    );

    // The rest by their places, unless something left out there is not the
    // same any more.
    let text = |cells: &[Vec<Cell>], r: usize, c: usize| cells[r][c].text.trim().to_string();
    for c in 0..grid.cols().min(before.groups.len()) {
        let id = before.col_ids[c];
        if cols.now[c].is_some() || cols.taken(id) {
            continue;
        }
        let same_name = said(&before.groups[c]).is_some() && before.groups[c] == grid.groups[c];
        let was = |r: usize| text(&before.cells, r, c);
        let same = |r: usize, j: usize| !was(r).is_empty() && was(r) == text(&grid.cells, j, c);
        let holds = (0..before.names.len()).any(|r| {
            let place = |j: usize| rows.now[j].map_or(j == r, |found| found == before.row_ids[r]);
            (0..grid.rows()).filter(|&j| place(j)).any(|j| same(r, j))
        }) || (0..before.names.len()).all(|r| was(r).is_empty());
        let kept = before.row_ids.iter().enumerate().all(|(r, row)| {
            !left.contains(&(*row, id))
                || (0..grid.rows())
                    .filter(|&j| rows.now[j].map_or(j == r, |found| found == *row))
                    .any(|j| text(&before.cells, r, c) == text(&grid.cells, j, c))
        });
        if same_name || (kept && holds) {
            cols.now[c] = Some(id);
        }
    }
    let at = cols.places();
    for r in 0..grid.rows().min(before.names.len()) {
        let id = before.row_ids[r];
        if rows.now[r].is_some() || rows.taken(id) {
            continue;
        }
        let same_name = said(&before.names[r]).is_some() && before.names[r] == grid.names[r];
        let kept = before.col_ids.iter().enumerate().all(|(c, col)| {
            !left.contains(&(id, *col))
                || at
                    .get(col)
                    .is_some_and(|&j| text(&before.cells, r, c) == text(&grid.cells, r, j))
        });
        let was = |c: usize| text(&before.cells, r, c);
        let holds = before.col_ids.iter().enumerate().any(|(c, col)| {
            let now = at.get(col).map(|&j| text(&grid.cells, r, j));
            !was(c).is_empty() && now == Some(was(c))
        }) || (0..before.groups.len()).all(|c| was(c).is_empty());
        if same_name || (kept && holds) {
            rows.now[r] = Some(id);
        }
    }

    // None of the numbers there were: another table's.
    let (cols_at, rows_at) = (cols.places(), rows.places());
    let same = before.row_ids.iter().enumerate().any(|(r, row)| {
        let now = |c: &Line| Some(&grid.cells[*rows_at.get(row)?][*cols_at.get(c)?]);
        let mut cells = before.cells[r].iter().zip(&before.col_ids);
        cells.any(|(was, col)| was.number().is_some() && now(col) == Some(was))
    });
    if !same {
        grid.numbers = grid.new_line();
    }

    for (r, id) in rows.now.iter().enumerate() {
        grid.row_ids[r] = id.unwrap_or_else(|| grid.new_line());
    }
    for (c, id) in cols.now.iter().enumerate() {
        grid.col_ids[c] = id.unwrap_or_else(|| grid.new_line());
    }
    // What is left out in one that is here twice is left out in both.
    for (r, was) in rows.again.iter().filter(|(r, _)| rows.now[*r].is_none()) {
        grid.leave_out_alike(grid.row_ids[*r], was, true);
    }
    for (c, was) in cols.again.iter().filter(|(c, _)| cols.now[*c].is_none()) {
        grid.leave_out_alike(grid.col_ids[*c], was, false);
    }
}

/// The values left out in `before` that aren't in their cell any more, as it
/// is empty or its row or column isn't in the table: their places as they
/// were there, and whether one may still be here, in a row or a column that a
/// paste brought.
pub fn gone(before: &Grid, grid: &Grid) -> Vec<(Pos, bool)> {
    // Undone, the rows are those that there were.
    let pasted = !grid.can_redo();
    let there = |pos| {
        let now = grid.same_place(before, pos);
        now.is_some_and(|now| !grid.text(now).is_empty())
    };
    before
        .left_cells()
        .into_iter()
        .map(|(pos, _)| pos)
        .filter(|pos| !before.text(*pos).is_empty() && !there(*pos))
        .map(|pos| (pos, pasted && grid.may_have(before, pos)))
        .collect()
}
