//! What is left out, between the table, What we know and the request.
//!
//! The table (`grid`) holds what is left out in its own cells, by the row
//! and the column themselves. What we know keeps a copy for the session's
//! file: the value's names, for a reader, and its place in the table's
//! file, by which R finds it. When the table is opened again each is put
//! back into its cell ([`open`]).
//!
//! Before 26 December 2026 What we know held the names alone. One of those
//! that fits a single value is that one; one that fits none (it had been
//! renamed) or several (repeats that share a name) is never guessed: it is
//! kept without a place, the page says that the result counts it, and the
//! person answers.

use sandhill_proto::{
    CompareSpec, CurveModel, CurveWeights, Gone, GroupResult, Known, LeftOut, MeasureFacts,
    OneRowIs, QuickFrom, SeveralMeasures, SurvivalFacts, XyKind,
};

use super::grid::{Grid, Pos};
use super::layouts::{self, Layout as Read};
use super::spec::{self, Turn};
use super::{moved, several, survival, two_way, xy};

/// Whether a person is left out whole, with their row.
pub fn whole_rows(facts: &MeasureFacts, grid: &Grid) -> bool {
    facts.survival.is_some() || spec::turn(facts, grid) == Turn::Times
}

/// The values of a table by the names that the engine and the page know
/// them by, as its layout has them.
struct Values<'a> {
    grid: &'a Grid,
    layout: Layout<'a>,
}

enum Layout<'a> {
    /// Counts: every box is used.
    None,
    /// A column for each group, as typed.
    Columns,
    /// One person a row, left out whole: the time's column, each row's name,
    /// and whether there is a person in it.
    People(usize, Vec<String>, Vec<bool>),
    Xy(xy::Shape),
    Several(&'a SeveralMeasures, Vec<String>),
    /// Two things varied: each column's level and repeat.
    TwoWay(Vec<(String, String)>),
    /// An X and Y table read as groups, each row one.
    Turned(xy::Shape),
}

impl<'a> Values<'a> {
    fn of(facts: &'a MeasureFacts, grid: &'a Grid) -> Self {
        let layout = |shape: Option<survival::Shape>, engine: bool| {
            shape.map_or(Layout::None, |shape| {
                if engine {
                    let (names, people) = (
                        survival::row_labels(grid, &shape),
                        survival::people(grid, &shape),
                    );
                    return Layout::People(shape.time, names, people);
                }
                let rows = 0..grid.rows();
                let names = rows.clone().map(|r| grid.row_name(r)).collect();
                let timed = |r| !survival::text(grid, shape.time, r).is_empty();
                Layout::People(shape.time, names, rows.map(timed).collect())
            })
        };
        let layout = if facts.counts.is_some() {
            Layout::None
        } else if let Some(s) = &facts.survival {
            layout(survival::shape(grid, s.picked), true)
        } else if let Some(x) = &facts.xy {
            xy::read(grid, x).map_or(Layout::None, Layout::Xy)
        } else if let Some(s) = &facts.several {
            Layout::Several(s, several::group_column(grid, s))
        } else if facts.two_way.is_some() {
            Layout::TwoWay(two_way::columns(grid))
        } else {
            match spec::turn(facts, grid) {
                Turn::Columns => Layout::Columns,
                Turn::Times => layout(survival::shape(grid, false), false),
                Turn::Rows => spec::turned(facts, grid).map_or(Layout::None, Layout::Turned),
            }
        };
        Values { grid, layout }
    }

    /// The cell that stands for the value at `pos`: a person's, their time.
    fn cell(&self, pos: Pos) -> Pos {
        match &self.layout {
            Layout::People(time, ..) => Pos::new(pos.row, *time),
            _ => pos,
        }
    }

    /// Whether the row at `pos` is known by its number only: the same name
    /// may be another row's once one is gone.
    fn by_number(&self, pos: Pos) -> bool {
        match &self.layout {
            Layout::Several(..) => true,
            Layout::Xy(_) | Layout::Turned(_) => false,
            _ => self.grid.names[pos.row - 1].is_empty(),
        }
    }

    /// The cells whose value has the names of `l`.
    fn named(&self, l: &LeftOut) -> Vec<Pos> {
        let fits = |pos: &Pos| {
            self.at(*pos).is_some_and(|n| same_names(&n, l))
                || self.once(*pos).iter().any(|n| same_names(n, l))
        };
        self.cells().into_iter().filter(fits).collect()
    }

    /// Every cell that holds something, once each.
    fn cells(&self) -> Vec<Pos> {
        let cols = match &self.layout {
            Layout::People(time, ..) => *time..=*time,
            _ => 1..=self.grid.cols(),
        };
        (1..=self.grid.rows())
            .flat_map(|row| cols.clone().map(move |col| Pos::new(row, col)))
            .filter(|pos| self.holds(*pos))
            .collect()
    }

    /// Whether there is a value at `pos`, or a person in its row: one may
    /// lack the time.
    fn holds(&self, pos: Pos) -> bool {
        match &self.layout {
            Layout::People(_, _, people) => people.get(pos.row - 1) == Some(&true),
            _ => !self.grid.text(pos).is_empty(),
        }
    }

    /// The names of the value at `pos`; none where the layout has none.
    fn at(&self, pos: Pos) -> Option<LeftOut> {
        let row = pos.row.checked_sub(1).filter(|r| *r < self.grid.rows())?;
        let of = |row: String, group: String| {
            Some(LeftOut {
                row,
                group,
                ..LeftOut::default()
            })
        };
        if let Layout::People(_, names, _) = &self.layout {
            return of(names[row].clone(), String::new());
        }
        let col = pos.col.checked_sub(1).filter(|c| *c < self.grid.cols())?;
        match &self.layout {
            Layout::None | Layout::People(..) => None,
            Layout::Columns => of(self.grid.row_name(row), self.grid.groups[col].clone()),
            Layout::Xy(shape) => {
                let (row, group) = xy::names_at(self.grid, shape, row, col)?;
                of(row, group)
            }
            Layout::TwoWay(columns) => {
                let (group, repeat) = &columns[col];
                (row > 0).then_some(())?;
                of(
                    self.grid.names[row].trim().to_string(),
                    two_way::place(group, repeat),
                )
            }
            Layout::Several(s, groups) => {
                let measure = &self.grid.groups[col];
                s.measures.contains(measure).then(|| LeftOut {
                    row: self.grid.line(row).unwrap_or(0).to_string(),
                    group: groups[row].clone(),
                    measure: Some(measure.clone()),
                    ..LeftOut::default()
                })
            }
            Layout::Turned(shape) => {
                let group = xy::row_label(self.grid, shape, row);
                let sample = shape.series.first()?.cols.contains(&col);
                (sample && !group.is_empty()).then_some(())?;
                of(self.grid.groups[col].trim().to_string(), group)
            }
        }
    }

    /// The names it had before places were kept: the row's, and what is
    /// over the column, whatever the layout. A person's was their row's,
    /// or "Row 2" once the rows' names had come back as numbers.
    fn once(&self, pos: Pos) -> Vec<LeftOut> {
        let row = pos.row - 1;
        let names = |row: String, group: &str| LeftOut {
            row,
            group: group.to_string(),
            ..LeftOut::default()
        };
        let mut out = vec![names(
            self.grid.row_name(row),
            self.grid.text(Pos::new(0, pos.col)),
        )];
        if let Layout::People(..) = &self.layout {
            out.push(names(self.grid.row_name(row), ""));
            if let Some(line) = self.grid.line(row) {
                out.push(names(format!("Row {line}"), ""));
            }
        }
        out
    }
}

/// Whether the layout has a value at `pos` that can be left out.
pub fn can_leave_out(facts: &MeasureFacts, grid: &Grid, pos: Pos) -> bool {
    let values = Values::of(facts, grid);
    values.at(values.cell(pos)).is_some()
}

/// What the page calls the value at `pos`, where the layout has one.
pub fn name_at(facts: &MeasureFacts, grid: &Grid, pos: Pos) -> Option<String> {
    let values = Values::of(facts, grid);
    let pos = values.cell(pos);
    let name = super::words::value_name(&values.at(pos)?);
    Some(format!("{} ({name})", grid.text(pos)))
}

/// A value left out: its cell, its names, reason and place, and whether
/// the layout has a value there (a table read another way since may have
/// X, or a repeat's name).
#[derive(Debug, Clone, PartialEq)]
pub struct Left {
    pub pos: Pos,
    pub said: LeftOut,
    pub applies: bool,
}

/// Everything left out in the table, row by row.
pub fn left(facts: &MeasureFacts, grid: &Grid) -> Vec<Left> {
    let cells = grid.left_cells();
    if cells.is_empty() {
        return Vec::new();
    }
    let values = Values::of(facts, grid);
    let mut out: Vec<Left> = Vec::new();
    for (pos, reason) in cells {
        let pos = values.cell(pos);
        if out.iter().any(|l| l.pos == pos) {
            continue;
        }
        let named = values.at(pos);
        let applies = named.is_some();
        let mut said = named.unwrap_or_else(|| LeftOut {
            row: grid.row_name(pos.row - 1),
            group: grid.text(Pos::new(0, pos.col)).to_string(),
            ..LeftOut::default()
        });
        said.reason = reason.to_string();
        said.at = grid.file_place(pos);
        out.push(Left { pos, said, applies });
    }
    out
}

/// What the request leaves out: the values themselves, each by its place.
pub fn asked(facts: &MeasureFacts, grid: &Grid) -> Vec<LeftOut> {
    let values = Values::of(facts, grid);
    left(facts, grid)
        .into_iter()
        .filter(|l| l.applies && values.holds(l.pos))
        .map(|l| l.said)
        .collect()
}

/// What is left out in the table and counted all the same, as the layout
/// reads something else there (counts use every box). An X in words is not:
/// its row is not used, which the page says already.
pub fn not_applied(facts: &MeasureFacts, grid: &Grid) -> Vec<Left> {
    let shape = facts.xy.as_ref().and_then(|x| xy::read(grid, x));
    let no_x = |pos: Pos| {
        shape.as_ref().is_some_and(|s| {
            !s.x_in_names && pos.col == 1 && xy::x_at(grid, s, pos.row - 1).is_none()
        })
    };
    left(facts, grid)
        .into_iter()
        .filter(|l| !l.applies && !grid.text(l.pos).is_empty() && !no_x(l.pos))
        .collect()
}

/// Whether `l` is left out in a cell of the table.
fn held(l: &LeftOut) -> bool {
    l.at.is_some() && l.gone.is_none()
}

/// Whether the page asks where `l` is.
pub fn waits(l: &LeftOut) -> bool {
    l.at.is_none() || l.gone == Some(Gone::Back)
}

/// The cell where `l` may be back.
pub fn back_at(l: &LeftOut, grid: &Grid) -> Option<Pos> {
    let at = l.at.as_ref().filter(|_| l.gone == Some(Gone::Back))?;
    grid.at_place(at)
}

/// What was left out once and is in no cell known now, so the result counts
/// it: by its number in What we know, with what is known of it. Not one that
/// left the table with its row or column.
pub fn unsettled(facts: &MeasureFacts) -> Vec<(usize, &LeftOut)> {
    facts
        .left_out
        .iter()
        .enumerate()
        .filter(|(_, l)| waits(l))
        .collect()
}

/// How many values have the names of `l` now.
pub fn fitting(l: &LeftOut, facts: &MeasureFacts, grid: &Grid) -> usize {
    Values::of(facts, grid).named(l).len()
}

/// What becomes of `l`, which left the table with its row or column, when
/// the table (`before` as it was) changes. A cell that may be it is asked
/// about until the person answers, whatever its name and its number become.
/// None once it is left out in a cell again.
fn follow_gone(l: &LeftOut, facts: &MeasureFacts, before: &Grid, grid: &Grid) -> Option<LeftOut> {
    let values = Values::of(facts, grid);
    let known = back_at(l, before);
    if let Some(was) = known.filter(|was| !grid.has_line_of(before, *was))
        && !grid.can_redo()
        && grid.may_have(before, was)
    {
        let (at, gone) = (None, None);
        return Some(LeftOut {
            at,
            gone,
            ..l.clone()
        });
    }
    let same = known.and_then(|was| grid.same_place(before, was));
    let same = same.filter(|pos| !grid.text(*pos).is_empty());
    let Some(pos) = same.or_else(|| came(l, &values, before)) else {
        let gone = Some(Gone::Away);
        return Some(LeftOut { gone, ..l.clone() });
    };
    if grid.left_out(pos).is_some() {
        return None;
    }
    let mut now = values.at(pos).unwrap_or_else(|| l.clone());
    now.reason.clone_from(&l.reason);
    now.at = grid.file_place(pos);
    now.gone = Some(Gone::Back);
    Some(now)
}

/// The cell that this change filled with what may be `l`: the same number in
/// its row, its group or its measure, or another one where there was none,
/// under both its names.
fn came(l: &LeftOut, values: &Values, before: &Grid) -> Option<Pos> {
    let grid = values.grid;
    let number = l.at.as_ref().map_or("", |at| &at.text);
    let may_be = |pos: &Pos| {
        let was = before.same_place(grid, *pos).map(|was| before.text(was));
        if was == Some(grid.text(*pos)) {
            return false;
        }
        let names = values.at(*pos);
        // A row known by its number only tells nothing, nor do the names of
        // a table read another way.
        let shares = |n: &LeftOut| match (&n.measure, &l.measure) {
            (None, None) => n.row == l.row || n.group == l.group || values.by_number(*pos),
            (Some(now), Some(was)) => now == was || (n.row == l.row && n.group == l.group),
            _ => true,
        };
        let both = |n: &LeftOut| same_names(n, l) && !values.by_number(*pos);
        match same_text(grid.text(*pos), number) {
            true => names.as_ref().is_none_or(shares),
            false => was.is_none_or(str::is_empty) && names.as_ref().is_some_and(both),
        }
    };
    values.cells().into_iter().find(may_be)
}

fn same_names(a: &LeftOut, b: &LeftOut) -> bool {
    a.row == b.row && a.group == b.group && a.measure == b.measure
}

/// Leave Out…: the value at `pos` stays in the table, struck through, with
/// its reason. One that waited to be found under these names is answered.
/// False when the layout has no value there.
pub fn leave_out(facts: &mut MeasureFacts, grid: &mut Grid, pos: Pos, reason: String) -> bool {
    let values = Values::of(facts, grid);
    let pos = values.cell(pos);
    let Some(names) = values.at(pos) else {
        return false;
    };
    let once = values.once(pos);
    if !grid.leave_out(pos, reason) {
        return false;
    }
    // It answers the page's question about this cell, or about these names.
    let place = grid.file_place(pos);
    facts.left_out.retain(|l| match &l.at {
        Some(at) => l.gone != Some(Gone::Back) || Some(at) != place.as_ref(),
        None => !(same_names(l, &names) || once.iter().any(|n| same_names(l, n))),
    });
    true
}

/// Put Back: the value at `pos` is used again.
pub fn put_back(facts: &MeasureFacts, grid: &mut Grid, pos: Pos) {
    if whole_rows(facts, grid) {
        for col in 0..=grid.cols() {
            grid.put_back(Pos::new(pos.row, col));
        }
    } else {
        grid.put_back(pos);
    }
}

/// What we know follows what the table (`before` as it was) leaves out,
/// and which of its lines have no name of their own.
pub fn follow(facts: &mut MeasureFacts, before: &Grid, grid: &Grid) {
    if facts.unnamed.is_some() {
        facts.unnamed = Some(unnamed_lines(grid));
    }
    // A paste that took one out of the table: said until it is answered,
    // when it may be there under another name.
    let gone: Vec<LeftOut> = moved::gone(before, grid)
        .into_iter()
        .filter_map(|(pos, may_be_here)| {
            let place = before.file_place(pos);
            let was = facts.left_out.iter().find(|l| held(l) && l.at == place)?;
            Some(LeftOut {
                at: was.at.clone().filter(|_| !may_be_here),
                gone: (!may_be_here).then_some(Gone::Away),
                ..was.clone()
            })
        })
        .collect();
    let mut now: Vec<LeftOut> = left(facts, grid)
        .into_iter()
        .map(|l| l.said)
        .filter(|l| l.at.is_some())
        .collect();
    let waiting = std::mem::take(&mut facts.left_out)
        .into_iter()
        .filter(|l| !held(l))
        .chain(gone);
    for l in waiting {
        // Only opened again, it stays as it was.
        let l = match l.gone.is_some() && before.rows() > 0 {
            true => follow_gone(&l, facts, before, grid),
            false => Some(l),
        };
        let Some(l) = l else { continue };
        // By its names alone, it may be one that is left out again.
        let mut again = now.iter().filter(|n| held(n));
        if l.gone.is_some() || !again.any(|n| same_names(n, &l) && n.reason == l.reason) {
            now.push(l);
        }
    }
    facts.left_out = now;
}

/// The file's lines whose row has no name: the file has its number there.
fn unnamed_lines(grid: &Grid) -> Vec<usize> {
    grid.used_rows()
        .iter()
        .enumerate()
        .filter(|(_, r)| grid.names[**r].is_empty())
        .map(|(i, _)| i + 1)
        .collect()
}

// ---- A table opened again --------------------------------------------------

fn number(text: &str) -> Option<f64> {
    text.trim().parse::<f64>().ok()
}

fn same_text(a: &str, b: &str) -> bool {
    a.trim() == b.trim() || number(a).is_some_and(|a| number(b) == Some(a))
}

/// The one cell that `l` leaves out, if there is one. `read` is the table
/// with the names that its file has, `values` with those that were typed.
fn find(l: &LeftOut, read: &Values, values: &Values) -> Option<Pos> {
    let grid = values.grid;
    let fits = |pos: &Pos| {
        [read, values].iter().any(|v| {
            v.at(*pos).is_some_and(|n| same_names(&n, l))
                || (l.at.is_none() && v.once(*pos).iter().any(|n| same_names(n, l)))
        })
    };
    let found: Vec<Pos> = values.cells().into_iter().filter(fits).collect();
    let only = |found: &[Pos]| (found.len() == 1).then(|| found[0]);
    if l.gone.is_some() {
        return None;
    }
    let Some(at) = &l.at else {
        return only(&found);
    };
    let same = |pos: &Pos| same_text(grid.text(*pos), &at.text);
    let place = grid.at_place(at).map(|pos| values.cell(pos)).filter(same);
    if place.is_some_and(|pos| found.contains(&pos)) {
        return place;
    }
    // The file was changed outside Sandhill: the value under the same
    // names, moved with them or corrected; or in the same place with
    // another name. A row known by its number only may be another one.
    let moved: Vec<Pos> = found.iter().copied().filter(same).collect();
    if !moved.is_empty() {
        return only(&moved);
    }
    match found.iter().any(|pos| !values.by_number(*pos)) {
        true => only(&found),
        false => place,
    }
}

/// A table opened from its file, with what What we know says of it: the
/// rows that were typed without a name have none again, and what is left
/// out is in its cells. A result made before by names alone, when those
/// weren't the values left out now, or against another control than the one
/// picked, is out of date (`facts.outdated`), and so is one that counted an
/// experiment's values in one place each on its own, gave the p of several
/// curves' comparisons without their adjustment, or read samples off a
/// standard curve without asking how well it knows them, or had the top of a
/// dose curve that rises at its lowest doses. A standard curve of
/// fluorescence or luminescence from before its wells could be weighted
/// stays as it was made, and the page says so (`xy::weighs_as_before`).
pub fn open(facts: &mut MeasureFacts, grid: &mut Grid) {
    let older = facts.unnamed.is_none();
    let compared = older.then(|| compared_with(facts)).flatten();
    if older {
        take_pick(facts, grid);
    }
    let read = grid.clone();
    if facts.typed {
        own_names(facts, grid);
    } else if older {
        facts.unnamed = Some(Vec::new());
    }
    let was = std::mem::take(&mut facts.left_out);
    // Until 27 December 2026 a row without an X made any table a standard
    // curve, its row a sample.
    let standard = |kind: XyKind| kind == XyKind::Standard;
    if facts.xy.as_ref().is_some_and(|x| {
        standard(x.kind) && !xy::read(grid, x).is_some_and(|shape| standard(shape.kind))
    }) {
        let result = facts.drawn.is_some() || facts.recorded;
        let told = xy::curve_told(facts);
        // One with an X in words, told by the steps of the others until
        // 1 January 2027, stays as it was drawn or picked.
        if (result || told) && xy::as_before(grid).is_some() {
            facts.xy.as_mut().expect("a standard curve").stays = true;
        } else {
            if result {
                facts.outdated = Some(super::words::NO_SAMPLES.into());
            }
            spec::follow(facts, &Grid::new(0, 0), grid);
        }
    }
    // And a time below 0 made another column the time.
    let columns = |s: &SurvivalFacts| (s.layout, s.time_column, s.event_column, s.group_column);
    if let Some(s) = facts.survival.clone()
        && survival::shape(grid, s.picked).is_some()
    {
        let mut now = facts.clone();
        survival::follow(&mut now, grid);
        if now.survival.as_ref().map(columns) != Some(columns(&s)) {
            if facts.drawn.is_some() || facts.recorded {
                facts.outdated = Some(super::words::OTHER_COLUMNS.into());
            }
            spec::follow(facts, &Grid::new(0, 0), grid);
        }
    }
    // A result from before Sandhill kept its request went by these names.
    let used = match &facts.drawn {
        Some(drawn) => Some(drawn.left_out.clone()),
        None => facts.recorded.then(|| was.clone()),
    };
    let found: Vec<Option<Pos>> = {
        let (read, values) = (Values::of(facts, &read), Values::of(facts, grid));
        was.iter().map(|l| find(l, &read, &values)).collect()
    };
    let mut waiting = Vec::new();
    for (l, pos) in was.into_iter().zip(found) {
        match pos {
            Some(pos) => {
                grid.leave_out(pos, l.reason);
            }
            None if l.gone.is_some() => waiting.push(l),
            None => waiting.push(LeftOut { at: None, ..l }),
        }
    }
    facts.left_out = waiting;
    // One X that was no number made them all a group, or the rows' names
    // (Q1665). Left out with a reason, it is the group's value still.
    let picked = facts.groups_picked || facts.counts.as_ref().is_some_and(|c| c.picked);
    let by_its_shape = [Read::Groups, Read::Counts].contains(&layouts::of(facts));
    if by_its_shape
        && !picked
        && xy::shape(grid, false).is_some_and(|x| xy::not_x(grid, &x).is_some())
    {
        spec::follow(facts, &Grid::new(0, 0), grid);
        if facts.xy.is_some() && (facts.drawn.is_some() || facts.recorded) {
            facts.outdated = Some(super::words::X_A_GROUP.into());
        }
    }
    if older && facts.unnamed.is_some() && facts.outdated.is_none() {
        facts.outdated = used.and_then(|used| used_others(facts, &used, &read, grid));
    }
    follow(facts, &Grid::new(0, 0), grid);
    if older && facts.unnamed.is_some() && facts.outdated.is_none() {
        facts.outdated = compared.and_then(|was| other_control(facts, &was, grid));
    }
    if !facts.averaged && facts.outdated.is_none() {
        facts.outdated = counted_each(facts, grid);
    }
    if !facts.adjusted && facts.outdated.is_none() && not_adjusted(facts) {
        facts.outdated = Some(super::words::NOT_ADJUSTED.into());
    }
    if not_weighed(facts, grid)
        && let Some(x) = facts.xy.as_mut()
    {
        x.weights = Some(Known::found(CurveWeights::Equal));
    }
    let as_before = facts.xy.as_ref().is_some_and(xy::weighs_as_before);
    if !facts.judged && !as_before && facts.outdated.is_none() && not_judged(facts) {
        facts.outdated = Some(super::words::NOT_JUDGED.into());
    }
    if !facts.top_is_highest && facts.outdated.is_none() && upside_down(facts, grid) {
        facts.outdated = Some(super::words::UPSIDE_DOWN.into());
    }
}

/// Keeps what a new result was asked for, and that this Sandhill made it. A
/// table that is opened again is worked out again by itself: where the
/// result before gave amounts, an IC50, a half-life or a half-maximal X, and this
/// one withholds them, the page says so (`facts.gave_amounts`), as long as
/// they are withheld.
pub fn made(facts: &mut MeasureFacts, drawn: CompareSpec, result: &GroupResult) {
    let withheld = result.xy.as_ref().map_or("", |xy| &xy.withheld);
    let without = result.xy.as_ref().map_or(&[][..], |xy| &xy.no_response);
    let one_way = without.iter().any(|n| n.why == "one wrong way");
    // A saturating curve was judged later than the others, and one experiment that
    // goes the other way later still.
    let saturates = |xy: &sandhill_proto::XySpec| xy.model == Some(CurveModel::Saturating);
    let kind = |spec: &CompareSpec| spec.xy.as_ref().map(|xy| (xy.kind, saturates(xy)));
    let before = facts.drawn.as_deref().and_then(kind);
    let curve_judged = if drawn.xy.as_ref().is_some_and(saturates) {
        facts.saturating_judged
    } else if one_way {
        facts.directions_judged
    } else {
        facts.responses_judged
    };
    // Whether the Sandhill that made the one before gave amounts from them.
    let gave = match withheld {
        "many curves" | "no order" => Some(facts.judged && !facts.top_is_highest),
        "little change" => Some(facts.judged && !facts.lines_judged),
        _ if !without.is_empty() => Some(before == kind(&drawn) && !curve_judged),
        _ => None,
    };
    let still = facts.gave_amounts && before == kind(&drawn);
    facts.gave_amounts = gave.is_some_and(|gave| gave || still);
    facts.drawn = Some(Box::new(drawn));
    facts.outdated = None;
    facts.averaged = facts.two_way.is_some() || facts.several.is_some();
    let xy = facts.xy.is_some();
    (facts.adjusted, facts.judged) = (xy, xy);
    (facts.top_is_highest, facts.lines_judged) = (xy, xy);
    (facts.responses_judged, facts.saturating_judged) = (xy, xy);
    facts.directions_judged = xy;
}

/// Whether a result made before 29 December 2026 is a dose curve's that
/// rises: its top and bottom could be the wrong way round, or mixed. Five
/// numbers are worked out as they were.
fn upside_down(facts: &MeasureFacts, grid: &Grid) -> bool {
    let drawn = facts.drawn.as_ref().and_then(|d| d.xy.as_ref());
    let four = [Some(CurveModel::Dose4), Some(CurveModel::Dose3)];
    let curve = facts.xy.as_ref().is_some_and(|x| x.kind == XyKind::Curve);
    curve && drawn.is_some_and(|xy| four.contains(&xy.model)) && xy::rises(grid, facts)
}

/// Whether a result is a four-number standard curve's of readings above
/// absorbance, from before its wells could be weighted (29 December 2026).
fn not_weighed(facts: &MeasureFacts, grid: &Grid) -> bool {
    let drawn = facts.drawn.as_ref().and_then(|d| d.xy.as_ref());
    drawn.is_some_and(|xy| xy.model == Some(CurveModel::Standard4) && xy.weights.is_none())
        && (facts.xy.as_ref()).is_some_and(|x| x.weights.is_none() && xy::above_absorbance(grid, x))
}

/// Whether a result made before 29 December 2026 is a standard curve's: it
/// gave amounts whatever the standards told.
fn not_judged(facts: &MeasureFacts) -> bool {
    let drawn = facts.drawn.as_ref().and_then(|d| d.xy.as_ref());
    facts.xy.is_some() && drawn.is_some_and(|xy| xy.kind == XyKind::Standard)
}

/// Whether a result of X and Y made before 27 December 2026 compared its
/// curves by several tests: it gave each p as if it were the only one.
fn not_adjusted(facts: &MeasureFacts) -> bool {
    let drawn = facts.drawn.as_ref().and_then(|d| d.xy.as_ref());
    facts.xy.is_some() && drawn.is_some_and(|xy| super::xy::tests_made(xy) > 1)
}

/// Why a result made before 27 December 2026 is out of date: it compared
/// inside each experiment (or subject), as it still does, and counted each
/// of several values of one in a place (Q1849).
fn counted_each(facts: &MeasureFacts, grid: &Grid) -> Option<String> {
    let drawn = facts.drawn.as_ref()?;
    let (one, again, unnamed) = if let Some(each) = drawn.repeat_is {
        let one = two_way::one_of(each).filter(|_| two_way::repeat_is(facts) == Some(each))?;
        let n = two_way::counted(grid);
        (one, n.again, n.unnamed.is_some())
    } else {
        let s = facts.several.as_ref()?;
        if drawn.one_row_is != OneRowIs::Experiment || !several::inside(facts) {
            return None;
        }
        let twice = |unnamed| several::twice(grid, s, unnamed).is_some();
        ("experiment", twice(false), twice(true))
    };
    match (unnamed, again) {
        (true, _) => Some(super::words::counted_unnamed(one)),
        (false, true) => Some(super::words::counted_each(one)),
        _ => None,
    }
}

/// The control picked for a table of counts: before 26 December 2026 it was
/// kept as that of a table of measurements, and R never had it. One of the
/// columns' names is left from the table read as measurements.
fn take_pick(facts: &mut MeasureFacts, grid: &Grid) {
    let picked = facts.control.as_ref();
    let picked = picked.filter(|c| c.from == QuickFrom::Told && !grid.groups.contains(&c.value));
    if picked.is_some()
        && let Some(c) = &mut facts.counts
        && c.control.as_ref().is_none_or(|c| c.from != QuickFrom::Told)
    {
        c.control = facts.control.take();
    }
}

/// The control of the result made before.
fn compared_with(facts: &MeasureFacts) -> Option<String> {
    let said = |c: &Known<String>| c.value.clone();
    match (&facts.drawn, &facts.counts) {
        (Some(drawn), _) => match &drawn.counts {
            Some(c) => c.control.clone(),
            None => drawn.control.clone(),
        },
        (None, Some(c)) if facts.recorded => c.control.as_ref().map(said),
        _ => None,
    }
}

/// Why an older result against `was` is out of date: another group was
/// picked, and the result stayed as it was.
fn other_control(facts: &MeasureFacts, was: &String, grid: &Grid) -> Option<String> {
    let groups = spec::group_names(facts, grid);
    let now = spec::control(facts, &groups).filter(|_| spec::has_control(facts, &groups))?;
    (now != *was && groups.contains(was)).then(|| super::words::other_control(was, &now))
}

/// The rows' names as they were typed: a row without one has its number in
/// the file. Before 26 December 2026 What we know didn't say which those
/// are; then the layout it read tells whether numbers there are names.
/// When it can't, `facts.unnamed` stays empty and the page asks
/// ([`which_x`]).
fn own_names(facts: &mut MeasureFacts, grid: &mut Grid) {
    if let Some(lines) = facts.unnamed.clone() {
        for line in lines {
            if let Some(name) = line.checked_sub(1).and_then(|r| grid.names.get_mut(r))
                && name.parse::<usize>().is_ok()
            {
                name.clear();
            }
        }
        return;
    }
    if which_x(facts, grid).is_some() {
        return;
    }
    let mut bare = grid.clone();
    bare.names.iter_mut().for_each(String::clear);
    let rows_only = facts.left_out.iter().any(|l| l.row.starts_with("Row "));
    let typed = !numbered(grid)
        || if reads_as_known(facts, grid) {
            !(facts.survival.is_some() && rows_only)
        } else {
            !reads_as_known(facts, &bare)
        };
    if !typed {
        *grid = bare;
    }
    facts.unnamed = Some(unnamed_lines(grid));
}

/// Whether the rows' names could be their numbers: 1, 2, 3…, one or two
/// missing where a row was empty.
fn numbered(grid: &Grid) -> bool {
    let names: Vec<usize> = grid
        .used_rows()
        .iter()
        .map_while(|&r| grid.names[r].parse::<usize>().ok())
        .collect();
    let rows = grid.used_rows().len();
    rows > 0
        && names.len() == rows
        && names.iter().enumerate().all(|(i, n)| *n > i)
        && names.windows(2).all(|w| w[0] < w[1])
        && names.last().is_some_and(|last| *last <= rows + 2)
}

/// Whether `grid` is read as What we know says.
fn reads_as_known(facts: &MeasureFacts, grid: &Grid) -> bool {
    let layout = |f: &MeasureFacts| {
        (
            f.xy.as_ref().map(|x| (x.x_in_names, x.kind)),
            f.survival
                .as_ref()
                .map(|s| (s.layout, s.time_column, s.event_column, s.group_column)),
            f.several.clone(),
            f.two_way.is_some(),
            f.counts.is_some(),
            f.groups.value.clone(),
        )
    };
    let mut now = facts.clone();
    spec::follow(&mut now, grid, grid);
    layout(&now) == layout(facts)
}

/// What the rows' names, 1, 2, 3…, may hide in a table that an older
/// Sandhill wrote and took them as X in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrElse {
    /// X in the first column, by its heading.
    FirstColumn(String),
    /// A table with no X: groups side by side, or another layout.
    NoX,
}

/// Whether nobody can tell from the file if the rows' names are X: an
/// older Sandhill gave rows without a name their numbers, and took those
/// as X once the table was opened again and changed.
pub fn which_x(facts: &MeasureFacts, grid: &Grid) -> Option<OrElse> {
    if !facts.typed
        || facts.unnamed.is_some()
        || !facts.xy.as_ref().is_some_and(|x| x.x_in_names)
        || !numbered(grid)
    {
        return None;
    }
    let mut bare = grid.clone();
    bare.names.iter_mut().for_each(String::clear);
    Some(match xy::shape(&bare, false) {
        Some(shape) if shape.kind == XyKind::Curve => OrElse::FirstColumn(shape.x_heading),
        _ => OrElse::NoX,
    })
}

/// The answer to [`which_x`]: the rows' names are X, or only the rows'
/// numbers.
pub fn answer_x(facts: &mut MeasureFacts, grid: &mut Grid, names_are_x: bool) {
    if !names_are_x {
        grid.names.iter_mut().for_each(String::clear);
        if let Some(x) = facts.xy.as_mut() {
            x.x_is = None;
            x.curve = None;
        }
        if facts.drawn.is_some() {
            facts.outdated = Some(X_WAS_NUMBERS.to_string());
        }
    }
    facts.unnamed = Some(unnamed_lines(grid));
}

const X_WAS_NUMBERS: &str = "The result made before took the rows’ numbers as X.";

/// Whether an older result of a file whose first column holds values took
/// its X, or its times, from the column after them.
fn other_columns(facts: &MeasureFacts, drawn: Option<&CompareSpec>, grid: &Grid) -> bool {
    let Some(drawn) = drawn else {
        return false;
    };
    let mut answered = facts.clone();
    answered.left_out.clear();
    let Some(now) = spec::compare_spec(&drawn.table, &answered, grid, "") else {
        return drawn.xy.is_some() || drawn.survival.is_some();
    };
    let columns = |s: &CompareSpec| {
        (
            s.xy.as_ref().map(|x| x.x_column),
            s.survival.as_ref().map(|x| x.time_column),
        )
    };
    columns(drawn) != columns(&now)
}

/// What an older result, which left out `used`, used other than the table
/// leaves out now: one line, or none when it used the same values. It went
/// by names alone, so it counted what it didn't find and left out every
/// value of a name.
fn used_others(facts: &MeasureFacts, used: &[LeftOut], read: &Grid, grid: &Grid) -> Option<String> {
    let drawn = facts.drawn.as_deref();
    if !facts.typed && !grid.names_in_file && other_columns(facts, drawn, grid) {
        return Some("The result made before read the wrong columns of the file.".into());
    }
    let x_column = drawn.and_then(|d| Some(d.xy.as_ref()?.x_column));
    if let (true, Some(0), Some(now)) = (facts.typed, x_column, &facts.xy)
        && !xy::read(grid, now)?.x_in_names
    {
        return Some(X_WAS_NUMBERS.to_string());
    }
    // The names as the file had them when it was drawn.
    let then = Values::of(facts, if x_column.is_some() { grid } else { read });
    let by_number = drawn
        .and_then(|d| d.survival.as_ref())
        .is_some_and(|s| s.names_column.is_none());
    let dropped = |pos: Pos| {
        let Some(mut names) = then.at(pos) else {
            return false;
        };
        if by_number {
            names.row = format!("Row {}", then.grid.line(pos.row - 1).unwrap_or(0));
        }
        used.iter().any(|l| match &l.at {
            Some(at) => grid.at_place(at) == Some(pos),
            None => same_names(l, &names),
        })
    };
    let now: Vec<Pos> = left(facts, grid).iter().map(|l| l.pos).collect();
    let values = Values::of(facts, grid);
    let (mut counted, mut over) = (Vec::new(), Vec::new());
    for pos in values.cells() {
        let Some(names) = values.at(pos) else {
            continue;
        };
        match (now.contains(&pos), dropped(pos)) {
            (true, false) => counted.push(super::words::value_name(&names)),
            (false, true) => over.push(super::words::value_name(&names)),
            _ => {}
        }
    }
    super::words::outdated(&counted, &over)
}
