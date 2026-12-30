//! The layouts that a table can be read as, and picking another one. What
//! was chosen and answered in the one that is left stays with the table
//! (`MeasureFacts::layouts`), so that picked again it is as it was, with
//! the same result (Juanjose, 2026-12-27).

use sandhill_proto::{
    CountsFacts, Known, MeasureFacts, NumbersAre, QuickFrom, SurvivalFacts, XyFacts,
};

use super::grid::{Grid, Pos};
use super::{counts, spec, survival, two_way, xy};

/// The layouts as their cards name them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Groups,
    Several,
    TwoWay,
    Xy,
    Survival,
    Counts,
}

/// The layout that the table is read as.
pub fn of(facts: &MeasureFacts) -> Layout {
    if facts.survival.is_some() {
        Layout::Survival
    } else if facts.counts.is_some() {
        Layout::Counts
    } else if facts.xy.is_some() {
        Layout::Xy
    } else if facts.two_way.is_some() {
        Layout::TwoWay
    } else if facts.several.is_some() {
        Layout::Several
    } else {
        Layout::Groups
    }
}

/// Whether nothing is typed yet. Two things varied is laid out with its
/// repeats' names, which are none of its numbers.
pub fn untyped(facts: &MeasureFacts, grid: &Grid) -> bool {
    let first = usize::from(of(facts) == Layout::TwoWay);
    let mut rows = grid.cells.iter().skip(first);
    rows.all(|row| row.iter().all(|c| c.is_empty()))
}

/// Pastes `text` into the grid; false when it changed nothing. Into two
/// things varied with nothing typed yet, a table copied whole with its
/// headings takes the place of the layout's own names.
pub fn paste(facts: &MeasureFacts, grid: &mut Grid, text: &str) -> bool {
    if of(facts) == Layout::TwoWay && untyped(facts, grid) {
        grid.paste_whole(text)
    } else {
        grid.paste(text)
    }
}

/// Whether the table was read as `layout` before another was picked.
pub fn was(facts: &MeasureFacts, layout: Layout) -> bool {
    facts.layouts.iter().any(|f| of(f) == layout)
}

/// Whether the table fits `layout` as read, not as a pick would stretch it.
/// The layout in use always does, and one that it had.
pub fn fits(facts: &MeasureFacts, grid: &Grid, layout: Layout) -> bool {
    of(facts) == layout
        || was(facts, layout)
        || match layout {
            // Two things varied has a column for each repeat, not for each
            // group.
            Layout::Groups => of(facts) != Layout::TwoWay,
            // It is found in the table's shape, never stretched to it.
            Layout::Several => {
                let mut new = MeasureFacts::new(Vec::new(), facts.row_names, facts.typed);
                spec::follow_layout(&mut new, grid);
                of(&new) == Layout::Several
            }
            Layout::TwoWay => {
                let named = |r: usize| !grid.names[r].trim().is_empty();
                two_way::shape(grid) && xy::data_rows(grid).into_iter().all(named)
            }
            Layout::Xy => xy::shape(grid, false).is_some(),
            Layout::Survival => survival::shape(grid, false).is_some(),
            Layout::Counts => counts::shape(grid, false).is_some(),
        }
}

/// The layouts that What we know offers for the table, the one in use too.
/// Two things varied offers those that the table fits, as its cards do; from
/// the others every one but those found in a table's shape can be picked.
pub fn offered(facts: &MeasureFacts, grid: &Grid) -> Vec<Layout> {
    let all = [
        Layout::Groups,
        Layout::Several,
        Layout::TwoWay,
        Layout::Xy,
        Layout::Survival,
        Layout::Counts,
    ];
    let stretched =
        |l: Layout| of(facts) != Layout::TwoWay && !matches!(l, Layout::Several | Layout::TwoWay);
    all.into_iter()
        .filter(|l| stretched(*l) || fits(facts, grid, *l))
        .collect()
}

/// `layout` picked for the table: as it was when it was read so before, if
/// the table still can be; else read so whatever its shape.
pub fn pick(facts: &mut MeasureFacts, grid: &Grid, layout: Layout) {
    let from = of(facts);
    let mut others = std::mem::take(&mut facts.layouts);
    let before = others.iter().position(|f| of(f) == layout);
    let before = before.map(|i| others.remove(i));
    if from != layout {
        others.retain(|f| of(f) != from);
        others.push(left(facts));
    }
    let known = before.is_some();
    if let Some(before) = before {
        *facts = back(before, facts);
    }
    facts.layouts = others;
    // What the numbers are is said by the pick (Q1212).
    let numbers = facts.numbers.as_ref().map(|k| k.from);
    let open = numbers == Some(QuickFrom::Suggested) || !known;
    match layout {
        Layout::Counts if open => facts.numbers = Some(Known::told(NumbersAre::Counts)),
        Layout::Groups if open && numbers.is_some() => {
            facts.numbers = Some(Known::told(NumbersAre::Measurements));
        }
        _ => {}
    }
    if known {
        let mut read = facts.clone();
        spec::follow_layout(&mut read, grid);
        if of(&read) == layout {
            *facts = read;
            return;
        }
    }
    let (xy, survival) = (facts.xy.take(), facts.survival.take());
    let (two_way, counts) = (facts.two_way.take(), facts.counts.take());
    facts.several = None;
    // A table without values yet is read by them once it has some.
    facts.groups_picked = layout == Layout::Groups && !grid.no_values();
    let picked = true;
    match layout {
        Layout::Groups | Layout::Several => {}
        Layout::TwoWay => facts.two_way = Some(two_way.unwrap_or_default()),
        Layout::Xy => {
            let xy = xy.unwrap_or_default();
            facts.xy = Some(XyFacts { picked, ..xy });
        }
        Layout::Survival => {
            let survival = survival.unwrap_or_default();
            facts.survival = Some(SurvivalFacts { picked, ..survival });
        }
        Layout::Counts => {
            let counts = counts.unwrap_or_default();
            facts.counts = Some(CountsFacts { picked, ..counts });
        }
    }
}

/// `facts` as they are kept for the layout that is left: what is the
/// table's own, whatever it is read as, is not kept twice.
fn left(facts: &MeasureFacts) -> MeasureFacts {
    let new = MeasureFacts::new(Vec::new(), facts.row_names, facts.typed);
    back(facts.clone(), &new)
}

/// What was kept for a layout, with what the table's facts say now of
/// everything that is the table's own.
fn back(kept: MeasureFacts, now: &MeasureFacts) -> MeasureFacts {
    let now = now.clone();
    MeasureFacts {
        from_guide: now.from_guide,
        recorded: now.recorded,
        values_name: now.values_name,
        unit: now.unit,
        left_out: now.left_out,
        unnamed: now.unnamed,
        outdated: now.outdated,
        averaged: now.averaged,
        adjusted: now.adjusted,
        judged: now.judged,
        top_is_highest: now.top_is_highest,
        lines_judged: now.lines_judged,
        responses_judged: now.responses_judged,
        saturating_judged: now.saturating_judged,
        directions_judged: now.directions_judged,
        gave_amounts: now.gave_amounts,
        typed: now.typed,
        drawn: now.drawn,
        layouts: now.layouts,
        ..kept
    }
}

/// An empty table laid out to type into.
pub fn start(layout: Layout) -> Grid {
    let laid = |cols: usize, rows: usize, groups: &[&str]| {
        let mut start = Grid::new(cols, rows);
        start.names_head = String::new();
        start.groups = groups.iter().map(|g| g.to_string()).collect();
        start.active = Pos::new(1, 1);
        start
    };
    match layout {
        // Several measures are never typed into an empty table.
        Layout::Groups | Layout::Several => Grid::new(super::NEW_GROUPS, super::NEW_ROWS),
        // X's column and three repeats.
        Layout::Xy => laid(4, 6, &["Dose", "Exp 1", "Exp 2", "Exp 3"]),
        Layout::Survival => laid(3, 6, &["Weeks", "Event", "Group"]),
        Layout::Counts => {
            let mut start = laid(2, 2, &["Yes", "No"]);
            start.names = ["Group A", "Group B"].map(String::from).to_vec();
            start
        }
        // Two column levels of three repeats each, the repeats' names in
        // the first row (`p2-two-way-table`).
        Layout::TwoWay => {
            let mut start = laid(
                6,
                3,
                &[
                    "Group A", "Group A", "Group A", "Group B", "Group B", "Group B",
                ],
            );
            start.names_head = "Columns".into();
            start.names[0] = "Rows".into();
            for (c, cell) in start.cells[0].iter_mut().enumerate() {
                cell.text = format!("Exp {}", c % 3 + 1);
            }
            start.active = Pos::new(2, 0);
            start
        }
    }
}
