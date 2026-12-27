//! Time to an event (phase 4, `p4-survival-table`, Q1191, Q1194–Q1196):
//! one row a person (the time, whether the event happened, the group), or
//! Prism's layout (the time, then a column for each group holding 1 or 0
//! in its people's rows) read as one row a person (Q1195).
//!
//! The grid holds it as the file is written: column 0 of the file is the
//! rows' names (a patient's name, or the time itself when the table has no
//! names), then the grid's columns. This module finds the layout and which
//! column is which, guesses which value of the event column means it
//! happened (it waits until said, Q1194), the words the sentence uses, and
//! what the request sends.

use sandhill_proto::{
    CompareAs, CompareFigure, CompareSpec, CompareWith, Known, MeasureFacts, OneRowIs, QuickFrom,
    SurvivalFacts, SurvivalLayout, SurvivalSpec, SurvivalTest,
};

use super::grid::{Grid, Pos};
use super::spec::{Waiting, stem};

/// A column of the table file: 0 is the rows' names, then the grid's.
pub type FileCol = usize;

/// The table's layout, as read.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub layout: SurvivalLayout,
    pub time: FileCol,
    /// One row a person: the event's column. Prism's: none (each
    /// group's own column holds it).
    pub event: Option<FileCol>,
    /// One row a person: the groups' column, if any.
    pub group: Option<FileCol>,
    /// Prism's: the groups' columns.
    pub groups: Vec<FileCol>,
}

/// Words a time's heading holds ("Weeks", "Time (days)", "OS months").
const TIME_WORDS: [&str; 17] = [
    "time", "times", "week", "weeks", "day", "days", "month", "months", "year", "years",
    "survival", "followup", "follow", "os", "pfs", "dfs", "efs",
];

/// Words an event's heading holds ("Relapsed", "Status", "Died").
const EVENT_WORDS: [&str; 21] = [
    "event",
    "status",
    "relapse",
    "relapsed",
    "died",
    "dead",
    "death",
    "deceased",
    "censor",
    "censored",
    "progressed",
    "progression",
    "recurrence",
    "recurred",
    "outcome",
    "vital",
    "failure",
    "failed",
    "relapses",
    "deaths",
    "events",
];

/// Words a group's heading holds when the groups are treatments: "People
/// on placebo" (`p4-survival-curves`).
const TREATMENT_WORDS: [&str; 6] = ["treatment", "drug", "arm", "therapy", "regimen", "treated"];
/// A column that says the pair or block the people were matched in
/// (Q1213).
const STRATA_WORDS: [&str; 12] = [
    "pair", "pairs", "block", "blocks", "hospital", "centre", "center", "site", "stratum",
    "strata", "matched", "litter",
];

fn words_of(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

fn says(text: &str, list: &[&str]) -> bool {
    words_of(text).iter().any(|w| list.contains(&w.as_str()))
}

fn number(text: &str) -> Option<f64> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    t.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// A cell's text in file column `col` of grid row `r`.
pub fn text(grid: &Grid, col: FileCol, r: usize) -> String {
    if col == 0 {
        grid.names[r].trim().to_string()
    } else {
        grid.cells[r]
            .get(col - 1)
            .map(|c| c.text.trim().to_string())
            .unwrap_or_default()
    }
}

/// A file column's heading: the top-left cell for the rows' names.
pub fn heading(grid: &Grid, col: FileCol) -> String {
    if col == 0 {
        grid.names_head.trim().to_string()
    } else {
        grid.groups
            .get(col - 1)
            .map(|g| g.trim().to_string())
            .unwrap_or_default()
    }
}

/// The rows that hold anything.
pub fn data_rows(grid: &Grid) -> Vec<usize> {
    (0..grid.rows())
        .filter(|&r| {
            !grid.names[r].trim().is_empty()
                || grid.cells[r].iter().any(|c| !c.text.trim().is_empty())
        })
        .collect()
}

/// A column's filled values, in the rows' order, and its distinct ones in
/// the order they come.
fn column(grid: &Grid, rows: &[usize], col: FileCol) -> (Vec<String>, Vec<String>) {
    let filled: Vec<String> = rows
        .iter()
        .map(|&r| text(grid, col, r))
        .filter(|t| !t.is_empty())
        .collect();
    let mut distinct: Vec<String> = Vec::new();
    for v in &filled {
        if !distinct.contains(v) {
            distinct.push(v.clone());
        }
    }
    (filled, distinct)
}

/// The table read as time to an event, if it is one: a column of times
/// (0 or more) and a column holding two values, one of them named for a
/// time or an event, at least 4 rows (3 when the layout was picked); or
/// Prism's layout, the times in the rows' names and a column for each
/// group holding 1 or 0, one filled in each row.
pub fn shape(grid: &Grid, picked: bool) -> Option<Shape> {
    let rows = data_rows(grid);
    if rows.len() < if picked { 3 } else { 4 } {
        return None;
    }
    let cols = grid.cols();
    // Prism's layout: the times first (the rows' names, or the first
    // column when a paste left the names empty), then the groups.
    let time_col = |c: FileCol| {
        rows.iter()
            .all(|&r| number(&text(grid, c, r)).is_some_and(|v| v >= 0.0))
    };
    let first = if time_col(0) {
        Some(0)
    } else if cols >= 2 && rows.iter().all(|&r| grid.names[r].trim().is_empty()) && time_col(1) {
        Some(1)
    } else {
        None
    };
    if let Some(tcol) = first {
        let group_cols: Vec<FileCol> = (1..=cols)
            .filter(|&c| {
                c != tcol
                    && !heading(grid, c).is_empty()
                    && rows.iter().any(|&r| !text(grid, c, r).is_empty())
            })
            .collect();
        let one_each = rows.iter().all(|&r| {
            group_cols
                .iter()
                .filter(|&&c| !text(grid, c, r).is_empty())
                .count()
                == 1
        });
        let zero_one = group_cols.iter().all(|&c| {
            rows.iter()
                .map(|&r| text(grid, c, r))
                .all(|t| t.is_empty() || t == "0" || t == "1")
        });
        if one_each
            && zero_one
            && !group_cols.is_empty()
            && (group_cols.len() >= 2 || picked || says(&heading(grid, tcol), &TIME_WORDS))
        {
            return Some(Shape {
                layout: SurvivalLayout::Prism,
                time: tcol,
                event: None,
                group: None,
                groups: group_cols,
            });
        }
    }
    // One row a person.
    let info: Vec<(FileCol, Vec<String>, Vec<String>)> = (0..=cols)
        .map(|c| {
            let (filled, distinct) = column(grid, &rows, c);
            (c, filled, distinct)
        })
        .collect();
    // A column of numbers of 0 or more; a few cells of text among them (a
    // typo, "n.d.") wait to be fixed or left out (at most 1 in 5).
    let numeric = |filled: &[String]| {
        let numbers = filled.iter().filter(|t| number(t).is_some()).count();
        !filled.is_empty()
            && 2 * filled.len() >= rows.len()
            && numbers >= 3
            && 5 * numbers >= 4 * filled.len()
            && filled.iter().filter_map(|t| number(t)).all(|v| v >= 0.0)
    };
    let time = info
        .iter()
        .filter(|(_, f, d)| numeric(f) && d.len() > 2)
        .find(|(c, _, _)| says(&heading(grid, *c), &TIME_WORDS))
        .or_else(|| info.iter().find(|(_, f, d)| numeric(f) && d.len() > 2))
        .map(|(c, _, _)| *c)?;
    let event_said = info
        .iter()
        .filter(|(c, f, d)| *c != time && !f.is_empty() && (1..=2).contains(&d.len()))
        .find(|(c, _, _)| says(&heading(grid, *c), &EVENT_WORDS));
    let zero_one = |d: &[String]| d.iter().all(|v| v == "0" || v == "1");
    let event = event_said
        .or_else(|| {
            info.iter()
                .find(|(c, f, d)| *c != time && !f.is_empty() && d.len() == 2 && zero_one(d))
        })
        .map(|(c, _, _)| *c)?;
    let time_said = says(&heading(grid, time), &TIME_WORDS);
    if !(picked || event_said.is_some() || time_said) {
        return None;
    }
    // A time named as one, with an event column not named: only 1 and 0
    // (an X and Y table's series is not an event).
    if !picked && event_said.is_none() && !zero_one(&info[event].2) {
        return None;
    }
    // The groups: a column of words with a few values, else a column of
    // numbers with 2 to 6 values (survival's lung: sex 1 and 2). The rows'
    // names are a group only when they repeat.
    let group = info
        .iter()
        .filter(|(c, f, _)| *c != time && *c != event && !f.is_empty())
        .find(|(c, f, d)| {
            let words = f.iter().any(|t| number(t).is_none());
            words && d.len() <= 12 && (*c != 0 || d.len() < f.len())
        })
        .or_else(|| {
            info.iter().find(|(c, f, d)| {
                *c != time && *c != event && *c != 0 && numeric(f) && (2..=6).contains(&d.len())
            })
        })
        .map(|(c, _, _)| *c);
    Some(Shape {
        layout: SurvivalLayout::Rows,
        time,
        event: Some(event),
        group,
        groups: Vec::new(),
    })
}

/// The event column's values (Prism's: 1 and 0).
pub fn event_values(grid: &Grid, shape: &Shape) -> Vec<String> {
    match shape.event {
        Some(c) => column(grid, &data_rows(grid), c).1,
        None => vec!["1".into(), "0".into()],
    }
}

/// The groups, in the order they come.
pub fn groups(grid: &Grid, shape: &Shape) -> Vec<String> {
    match (shape.layout, shape.group) {
        (SurvivalLayout::Prism, _) => shape.groups.iter().map(|&c| heading(grid, c)).collect(),
        (_, Some(g)) => column(grid, &data_rows(grid), g).1,
        _ => Vec::new(),
    }
}

/// Which value means the event happened, guessed: 1 of 1 and 0 (0 when
/// the column is named for being censored); 2 of 1 and 2 (as R's survival
/// reads it); a word for the event (Dead, Yes, Relapsed); else the second.
pub fn guess_event(values: &[String], name: &str) -> String {
    let mut sorted: Vec<String> = values.to_vec();
    sorted.sort();
    let censor = says(name, &["censor", "censored", "censoring"]);
    match sorted
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["0", "1"] => return if censor { "0" } else { "1" }.into(),
        ["1", "2"] => return "2".into(),
        [one] => return (*one).to_string(),
        _ => {}
    }
    const HAPPENED: [&str; 12] = [
        "dead",
        "died",
        "death",
        "deceased",
        "yes",
        "y",
        "true",
        "event",
        "relapsed",
        "relapse",
        "progressed",
        "recurred",
    ];
    values
        .iter()
        .find(|v| HAPPENED.contains(&v.to_lowercase().as_str()))
        .or_else(|| values.get(1))
        .cloned()
        .unwrap_or_else(|| "1".into())
}

/// The value that is not the event.
pub fn other_value(values: &[String], event: &str) -> String {
    values
        .iter()
        .find(|v| v.as_str() != event)
        .cloned()
        .unwrap_or_else(|| if event == "1" { "0" } else { "1" }.into())
}

/// The words the sentence uses, from the event's heading: what happened
/// ("relapsed"), a tick ("were still in remission"), the events
/// ("relapses") and the figure's axis ("Still in remission").
pub struct EventWords {
    pub happened: String,
    pub without: String,
    pub events: String,
    pub y_name: String,
}

pub fn event_words(name: &str) -> EventWords {
    let w = words_of(name);
    let has = |list: &[&str]| w.iter().any(|x| list.contains(&x.as_str()));
    let make = |happened: &str, without: &str, events: &str, y: &str| EventWords {
        happened: happened.into(),
        without: without.into(),
        events: events.into(),
        y_name: y.into(),
    };
    if has(&["relapse", "relapsed", "relapses"]) {
        make(
            "relapsed",
            "were still in remission",
            "relapses",
            "Still in remission",
        )
    } else if has(&["died", "dead", "death", "deaths", "deceased", "vital"]) {
        make("died", "were still alive", "deaths", "Alive")
    } else if has(&["progressed", "progression"]) {
        make(
            "progressed",
            "had not yet progressed",
            "progressions",
            "Free of progression",
        )
    } else if has(&["recurred", "recurrence"]) {
        make(
            "recurred",
            "had not yet recurred",
            "recurrences",
            "Free of recurrence",
        )
    } else {
        make(
            "had the event",
            "had not had the event",
            "events",
            "Without the event",
        )
    }
}

/// The time's unit for the words ("weeks"): its heading's unit, or the
/// heading itself when it names one ("Weeks").
pub fn time_unit(name: &str, unit: &str) -> String {
    if !unit.is_empty() {
        return unit.to_string();
    }
    let lower = name.trim().to_lowercase();
    for u in ["weeks", "days", "months", "years", "hours"] {
        if lower == u || lower.ends_with(&format!(" {u}")) || lower.starts_with(&format!("{u} ")) {
            return u.to_string();
        }
    }
    String::new()
}

/// What we know for a time-to-an-event table, after a change. True when
/// the facts changed.
pub fn follow(facts: &mut MeasureFacts, grid: &Grid) -> bool {
    let was = facts.clone();
    let mut s = facts.survival.clone().unwrap_or_default();
    let Some(shape) = shape(grid, s.picked) else {
        return false;
    };
    s.layout = shape.layout;
    s.time_column = shape.time;
    s.event_column = shape.event.unwrap_or(0);
    s.group_column = shape.group;
    let (name, unit) = super::xy::heading(&heading(grid, shape.time));
    s.time_name = if name.is_empty() { "Time".into() } else { name };
    s.time_unit = time_unit(&s.time_name, &unit);
    s.event_name = match shape.event {
        Some(c) if !heading(grid, c).is_empty() => heading(grid, c),
        _ => "Event".into(),
    };
    let values = event_values(grid, &shape);
    let keep = s
        .event_value
        .as_ref()
        .is_some_and(|k| k.from == QuickFrom::Told && values.contains(&k.value));
    if !keep {
        s.event_value = Some(Known {
            value: guess_event(&values, &s.event_name),
            from: QuickFrom::Suggested,
        });
    }
    // Matched by (Q1213): found unless picked; when it comes or goes, the
    // test suggested follows it (stratified by it, or not).
    let told = s.strata_told
        && s.strata_column
            .is_none_or(|c| shape.group.is_some_and(|g| c != g && matches(grid, c, g)));
    if !told {
        s.strata_told = false;
        let found = find_strata(grid, &shape);
        if found != s.strata_column {
            match (found, s.test) {
                (Some(_), SurvivalTest::Logrank) => s.test = SurvivalTest::Stratified,
                (None, SurvivalTest::Stratified) => s.test = SurvivalTest::Logrank,
                _ => {}
            }
            s.strata_column = found;
        }
    }
    if s.strata_column.is_none() && s.test == SurvivalTest::Stratified {
        s.test = SurvivalTest::Logrank;
    }
    let names = groups(grid, &shape);
    if facts.groups.value != names {
        facts.groups = Known::found(names);
    }
    facts.row_names = true;
    facts.one_row_is = Some(Known::found(OneRowIs::Sample));
    facts.two_way = None;
    facts.several = None;
    facts.xy = None;
    facts.counts = None;
    facts.survival = Some(s);
    *facts != was
}

/// Matched by (Q1213): a column named for a pair or block (Pair, Block,
/// Hospital, Centre…) other than the time, the event and the groups, of
/// at least two values, each holding people of more than one group.
pub fn find_strata(grid: &Grid, shape: &Shape) -> Option<FileCol> {
    let (Some(event), Some(group)) = (shape.event, shape.group) else {
        return None;
    };
    (0..=grid.cols())
        .filter(|&c| c != shape.time && c != event && c != group)
        .find(|&c| says(&heading(grid, c), &STRATA_WORDS) && matches(grid, c, group))
}

/// Whether every value of column `c` holds people of more than one group.
pub fn matches(grid: &Grid, c: FileCol, group: FileCol) -> bool {
    let mut blocks: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> =
        Default::default();
    for r in data_rows(grid) {
        let (b, g) = (text(grid, c, r), text(grid, group, r));
        if b.is_empty() || g.is_empty() {
            return false;
        }
        blocks.entry(b).or_default().insert(g);
    }
    blocks.len() >= 2 && blocks.values().all(|g| g.len() >= 2)
}

/// How many pairs or blocks, and whether each is one person of each of
/// two groups (pairs).
pub fn strata_count(grid: &Grid, c: FileCol, group: FileCol) -> (usize, bool) {
    let mut blocks: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for r in data_rows(grid) {
        blocks
            .entry(text(grid, c, r))
            .or_default()
            .push(text(grid, group, r));
    }
    let pairs = blocks.values().all(|g| g.len() == 2 && g[0] != g[1]);
    (blocks.len(), pairs)
}

/// The rows' names are names when none repeats (a Pair column first is
/// not).
fn unique_names(grid: &Grid) -> bool {
    let rows = data_rows(grid);
    let names: std::collections::BTreeSet<&str> =
        rows.iter().map(|&r| grid.names[r].trim()).collect();
    names.len() == rows.len() && !names.contains("")
}

/// A row as the engine names it: its name when the time is in a column
/// of its own and the names don't repeat, else "Row 3" by its place among
/// the rows with anything in them.
pub fn row_label(grid: &Grid, shape: &Shape, r: usize) -> String {
    if shape.time != 0 && unique_names(grid) {
        return grid.names[r].trim().to_string();
    }
    let k = data_rows(grid).iter().position(|&x| x == r).unwrap_or(r);
    format!("Row {}", k + 1)
}

/// Every row's name, as [`row_label`] gives each.
pub(super) fn row_labels(grid: &Grid, shape: &Shape) -> Vec<String> {
    if shape.time != 0 && unique_names(grid) {
        return grid.names.iter().map(|n| n.trim().to_string()).collect();
    }
    let rows = data_rows(grid);
    let mut lines = rows.iter().enumerate().peekable();
    (0..grid.rows())
        .map(|r| match lines.next_if(|(_, x)| **x == r) {
            Some((k, _)) => format!("Row {}", k + 1),
            None => format!("Row {}", r + 1),
        })
        .collect()
}

/// Whether the rows' names are a column of names the engine reads.
fn names_column(grid: &Grid, shape: &Shape) -> bool {
    shape.layout == SurvivalLayout::Rows
        && shape.time != 0
        && grid.names_in_file
        && unique_names(grid)
}

/// Times that are not numbers, in rows not left out.
pub fn open_marks(grid: &Grid, facts: &MeasureFacts) -> usize {
    let Some(s) = facts.survival.as_ref() else {
        return 0;
    };
    let Some(shape) = shape(grid, s.picked) else {
        return 0;
    };
    data_rows(grid)
        .into_iter()
        .filter(|&r| !grid.row_left_out(r))
        .filter(|&r| {
            let t = text(grid, shape.time, r);
            !t.is_empty() && number(&t).is_none_or(|v| v < 0.0)
        })
        .count()
}

/// The first time that is not a number (or below 0), in a row not left
/// out: where Leave Out… points.
pub fn open_time_cell(grid: &Grid, facts: &MeasureFacts) -> Option<Pos> {
    let s = facts.survival.as_ref()?;
    let shape = shape(grid, s.picked)?;
    data_rows(grid)
        .into_iter()
        .filter(|&r| !grid.row_left_out(r))
        .find(|&r| {
            let t = text(grid, shape.time, r);
            !t.is_empty() && number(&t).is_none_or(|v| v < 0.0)
        })
        .map(|r| Pos::new(r + 1, shape.time))
}

/// The told value of the event, if said.
pub fn event_value(facts: &MeasureFacts) -> Option<String> {
    facts
        .survival
        .as_ref()?
        .event_value
        .as_ref()
        .and_then(Known::usable)
        .cloned()
}

pub fn waiting(facts: &MeasureFacts, grid: &Grid) -> Option<Waiting> {
    let s = facts.survival.as_ref()?;
    let Some(shape) = shape(grid, s.picked) else {
        return Some(Waiting::Empty);
    };
    let marks = open_marks(grid, facts);
    if marks > 0 {
        return Some(Waiting::Marks(marks));
    }
    let values = event_values(grid, &shape);
    if values.len() > 2 {
        return Some(Waiting::EventValues(s.event_name.clone()));
    }
    if !s
        .event_value
        .as_ref()
        .is_some_and(|k| k.from == QuickFrom::Told)
    {
        return Some(Waiting::EventValue(s.event_name.clone()));
    }
    // A row with a time but no event, or no group.
    let label = |r: usize| row_label(grid, &shape, r);
    for r in data_rows(grid) {
        if grid.row_left_out(r) || text(grid, shape.time, r).is_empty() {
            continue;
        }
        if let Some(e) = shape.event
            && text(grid, e, r).is_empty()
        {
            return Some(Waiting::Missing(label(r), s.event_name.clone()));
        }
        if let Some(g) = shape.group
            && text(grid, g, r).is_empty()
        {
            return Some(Waiting::Missing(label(r), heading(grid, g)));
        }
    }
    None
}

/// The people without a time, and those with one but no group.
pub fn missing(grid: &Grid, shape: &Shape) -> (usize, usize) {
    let rows = || {
        data_rows(grid)
            .into_iter()
            .filter(|&r| !grid.row_left_out(r))
    };
    let timed = |r: &usize| !text(grid, shape.time, *r).is_empty();
    let no_group = |r: &usize| shape.group.is_some_and(|g| text(grid, g, *r).is_empty());
    let untimed = rows().filter(|r| !timed(r)).count();
    (untimed, rows().filter(|r| timed(r) && no_group(r)).count())
}

/// The counts the header and footer say: people, groups and events.
pub struct Counts {
    pub people: usize,
    pub groups: usize,
    pub events: usize,
}

pub fn counts(grid: &Grid, facts: &MeasureFacts) -> Option<Counts> {
    let s = facts.survival.as_ref()?;
    let shape = shape(grid, s.picked)?;
    let value = s.event_value.as_ref().map(|k| k.value.clone())?;
    let rows = data_rows(grid);
    let (people, events) = match shape.layout {
        SurvivalLayout::Prism => {
            let cells: Vec<String> = rows
                .iter()
                .flat_map(|&r| shape.groups.iter().map(move |&c| (r, c)))
                .map(|(r, c)| text(grid, c, r))
                .filter(|t| !t.is_empty())
                .collect();
            (cells.len(), cells.iter().filter(|t| **t == value).count())
        }
        SurvivalLayout::Rows => {
            let e = shape.event.unwrap_or(0);
            let timed: Vec<usize> = rows
                .into_iter()
                .filter(|&r| !text(grid, shape.time, r).is_empty())
                .collect();
            let events = timed.iter().filter(|&&r| text(grid, e, r) == value).count();
            (timed.len(), events)
        }
    };
    Some(Counts {
        people,
        groups: groups(grid, &shape).len().max(1),
        events,
    })
}

/// The Guide header's words: "42 people, 2 groups, 30 relapses" (the
/// events once the event's value is said).
pub fn header(grid: &Grid, facts: &MeasureFacts) -> String {
    let Some(c) = counts(grid, facts) else {
        return String::new();
    };
    let s = facts.survival.as_ref();
    let mut out = vec![super::words::plural(c.people, "person", "people")];
    if c.groups > 1 {
        out.push(super::words::plural(c.groups, "group", "groups"));
    }
    if s.and_then(|s| s.event_value.as_ref())
        .is_some_and(|k| k.from == QuickFrom::Told)
    {
        let w = event_words(&s.map(|s| s.event_name.clone()).unwrap_or_default());
        let one = w.events.strip_suffix('s').unwrap_or(&w.events).to_string();
        out.push(super::words::plural(c.events, &one, &w.events));
    }
    out.join(", ")
}

/// The figure's name under it: "Still in remission by treatment".
pub fn figure_label(facts: &MeasureFacts, grid: Option<&Grid>) -> String {
    let Some(s) = facts.survival.as_ref() else {
        return "Survival".into();
    };
    let y = event_words(&s.event_name).y_name;
    let group = grid
        .and_then(|g| Some(heading(g, s.group_column?)))
        .filter(|h| !h.is_empty());
    match group {
        Some(g) => format!("{y} by {}", g.to_lowercase()),
        None if facts.groups.value.len() > 1 => format!("{y} by group"),
        None => y,
    }
}

/// The request Compare Survival sends, once nothing waits.
pub fn compare_spec(
    file: &str,
    facts: &MeasureFacts,
    grid: &Grid,
    sandhill: &str,
) -> Option<CompareSpec> {
    let s = facts.survival.as_ref()?;
    if waiting(facts, grid).is_some() {
        return None;
    }
    let shape = shape(grid, s.picked)?;
    let value = event_value(facts)?;
    let w = event_words(&s.event_name);
    let group_name = shape
        .group
        .map(|g| heading(grid, g))
        .filter(|h| !h.is_empty());
    let groups = groups(grid, &shape);
    let stem = stem(file);
    let label = figure_label(facts, Some(grid));
    Some(CompareSpec {
        table: file.to_string(),
        groups: groups.clone(),
        row_names: true,
        one_row_is: OneRowIs::Sample,
        compare: CompareWith::Control,
        control: None,
        pairs: Vec::new(),
        correction: None,
        compare_as: CompareAs::Differences,
        test: None,
        left_out: super::kept::asked(facts, grid),
        values_name: None,
        unit: None,
        options: facts.options.clone(),
        output: None,
        figure: Some(CompareFigure {
            file: format!("results/figures/{stem}-survival.png"),
            format: "png".into(),
            width: 5.0,
            height: 4.4,
            dpi: 200,
            label,
            relative: String::new(),
        }),
        sandhill: Some(sandhill.to_string()),
        measures: Vec::new(),
        group_column: None,
        block_column: None,
        repeat_is: None,
        inside: None,
        rows: Vec::new(),
        row_name: None,
        column_name: None,
        xy: None,
        survival: Some(SurvivalSpec {
            layout: shape.layout,
            time_column: grid.file_column(shape.time),
            event_column: grid.file_column(shape.event.unwrap_or(0)),
            event_value: value,
            group_column: shape.group.map(|c| grid.file_column(c)),
            names_column: names_column(grid, &shape).then_some(0),
            groups,
            test: s.test,
            hazard: s.hazard,
            three: s.three.clone(),
            strata_column: s.strata_column.map(|c| grid.file_column(c)),
            strata_name: s.strata_column.map(|c| heading(grid, c)),
            time_name: Some(s.time_name.clone()),
            time_unit: (!s.time_unit.is_empty()).then(|| s.time_unit.clone()),
            event_name: Some(s.event_name.clone()),
            event_word: Some(w.happened),
            without_word: Some(w.without),
            events_word: Some(w.events),
            person_word: Some("person".into()),
            people_word: Some("people".into()),
            on_words: group_name
                .as_deref()
                .is_some_and(|g| says(g, &TREATMENT_WORDS)),
            group_name,
            y_name: Some(w.y_name),
        }),
        counts: None,
        as_groups: None,
    })
}

/// Time to an event picked in New Table… or the layout cards.
pub fn picked() -> SurvivalFacts {
    SurvivalFacts {
        picked: true,
        ..SurvivalFacts::default()
    }
}

#[cfg(test)]
mod tests {
    use super::super::kept;
    use super::*;

    fn grid(text: &str) -> Grid {
        let mut g = Grid::new(3, 5);
        g.paste(text);
        g
    }

    const REMISSION: &str = "\tWeeks\tRelapsed\tTreatment\nPatient 1\t6\t1\t6-MP\nPatient 2\t6\t1\t6-MP\nPatient 3\t6\t0\t6-MP\nPatient 4\t1\t1\tPlacebo\nPatient 5\t22\t1\tPlacebo\nPatient 6\t3\t1\tPlacebo\n";

    #[test]
    fn one_row_a_person_is_read_and_its_event_waits() {
        let g = grid(REMISSION);
        let s = shape(&g, false).expect("time to an event");
        assert_eq!((s.time, s.event, s.group), (1, Some(2), Some(3)));
        let mut f = MeasureFacts::new(Vec::new(), true, true);
        assert!(follow(&mut f, &g));
        let sv = f.survival.as_ref().unwrap();
        assert_eq!(
            (sv.time_name.as_str(), sv.time_unit.as_str()),
            ("Weeks", "weeks")
        );
        assert_eq!(sv.event_value.as_ref().unwrap().value, "1");
        assert_eq!(
            waiting(&f, &g),
            Some(Waiting::EventValue("Relapsed".into()))
        );
        f.survival.as_mut().unwrap().event_value = Some(Known::told("1".into()));
        assert_eq!(waiting(&f, &g), None);
        let spec = compare_spec("tables/remission.tsv", &f, &g, "0.1.0").unwrap();
        let sv = spec.survival.unwrap();
        assert_eq!(sv.groups, vec!["6-MP".to_string(), "Placebo".into()]);
        assert_eq!(sv.names_column, Some(0));
        assert!(sv.on_words);
        assert_eq!(sv.without_word.as_deref(), Some("were still in remission"));
    }

    #[test]
    fn a_table_without_names_and_prisms_layout_are_read() {
        // survival's lung: no names, status 1 and 2. Pasted, its columns
        // start after the rows' names; read from its file, the time is the
        // rows' names.
        let lung = "time\tstatus\tsex\n306\t2\t1\n455\t2\t1\n1010\t1\t1\n210\t2\t2\n883\t2\t1\n";
        let s = shape(&grid(lung), false).unwrap();
        assert_eq!((s.time, s.event, s.group), (1, Some(2), Some(3)));
        let g = Grid::from_tsv(lung);
        let s = shape(&g, false).unwrap();
        assert_eq!((s.time, s.event, s.group), (0, Some(1), Some(2)));
        assert_eq!(guess_event(&event_values(&g, &s), "status"), "2");
        // Prism: the weeks, then a column for each group holding 1 or 0.
        let g = grid("Weeks\t6-MP\tPlacebo\n6\t1\t\n6\t0\t\n1\t\t1\n22\t\t1\n");
        let s = shape(&g, false).unwrap();
        assert_eq!(s.layout, SurvivalLayout::Prism);
        assert_eq!(groups(&g, &s), vec!["6-MP".to_string(), "Placebo".into()]);
    }

    #[test]
    fn groups_and_curves_are_not_taken_for_survival() {
        // Groups side by side, and an X and Y table with a time.
        assert!(shape(&grid("\tVehicle\tR1881\nExp 1\t5.2\t39.0\nExp 2\t2.3\t17.8\nExp 3\t3.3\t30.3\nExp 4\t3.1\t22.9\n"), false).is_none());
        assert!(shape(&grid("Minutes\tExp 1\tExp 2\n0\t100\t100\n15\t61.6\t64.4\n30\t41.9\t45.5\n45\t28.8\t32.1\n"), false).is_none());
        assert!(
            shape(
                &grid("Time (h)\tExp 1\tExp 2\n0\t100\t100\n2\t80\t81\n4\t60\t64\n8\t30\t31\n"),
                false
            )
            .is_none()
        );
    }

    #[test]
    fn leave_out_points_at_the_time_that_is_not_a_number() {
        let mut g = grid(&REMISSION.replace("Patient 5\t22", "Patient 5\tn.d."));
        let mut f = MeasureFacts::new(Vec::new(), true, true);
        follow(&mut f, &g);
        assert_eq!(open_marks(&g, &f), 1);
        assert_eq!(open_time_cell(&g, &f), Some(Pos::new(5, 1)));
        // Any cell of the row is the whole person.
        assert!(kept::leave_out(
            &mut f,
            &mut g,
            Pos::new(5, 3),
            "Not recorded".into()
        ));
        assert_eq!(kept::asked(&f, &g)[0].row, "Patient 5");
        assert_eq!(open_marks(&g, &f), 0);
        assert!(g.row_left_out(4) && !g.row_left_out(0));
        assert_eq!(open_time_cell(&g, &f), None);
    }
}
