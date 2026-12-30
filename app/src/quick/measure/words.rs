//! Every sentence the pages of a table of measurements show, from plain
//! data (the words of `docs/design/ui/stats-graphs/build.py` and
//! `phase1.py`, which Juanjose approved).

use sandhill_daemon::quick::paste::{Bound, Reason};
use sandhill_proto::{
    CompareAs, CompareSpec, CompareWith, GroupComparison, GroupTest, Inside, LeftOut, MeasureFacts,
    OneRowIs,
};

use super::Outcome;
use super::grid::{Grid, Mark, Pos};
use super::guess;
use super::spec::{Used, Waiting};
pub use super::written::{fixed, num, p_value, p_words, per_cent, sig, sig_kept};

/// A number in words up to ten ("three groups"), else in digits.
pub fn number_word(n: usize) -> String {
    const WORDS: [&str; 11] = [
        "no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    ];
    WORDS
        .get(n)
        .map_or_else(|| n.to_string(), |w| (*w).to_string())
}

/// [`number_word`] starting a sentence.
pub fn number_word_cap(n: usize) -> String {
    capital(&number_word(n))
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(first) => first.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// `1 value`, `2 values`.
pub fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The numbers a table holds and its empty cells: "18 numbers read, 2
/// missing", "18 numbers read, none missing".
pub fn read_and_missing(numbers: usize, missing: usize) -> String {
    let read = plural(numbers, "number", "numbers");
    match missing {
        0 => format!("{read} read, none missing"),
        n => format!("{read} read, {n} missing"),
    }
}

/// Why a result of a standard curve that was none is out of date.
pub const NO_SAMPLES: &str = "The result made before read this table as a standard curve, and each row with no number in its first column as a sample. That number is only missing.";

/// Why a result of groups side by side is out of date: one of the doses is
/// no number, so all of them were a group or the rows' names.
pub const X_A_GROUP: &str = "The result made before did not read the first column as X, because one of its cells is not a number. The table is now read by the numbers in that column, and that row is not used.";

/// Why a result of times to an event is out of date: a time below 0, or one
/// missing, had made another column the time.
pub const OTHER_COLUMNS: &str = "The result made before read the times, the events or the groups from the wrong columns, because of a time that was below 0 or missing.";

/// How many rows a note beside a table names, as `stats.R` does.
pub const MOST_ROWS: usize = 12;

/// The rows by their names, `most` of them at most: "Patient 3, Patient 9
/// and 4 more".
pub fn rows_named(rows: &[String], most: usize) -> String {
    if rows.len() <= most {
        return list(rows);
    }
    let named = rows[..most - 1].join(", ");
    format!("{named} and {} more", rows.len() - most + 1)
}

/// Who can't be counted in a table of times to an event, and why, `most`
/// of each named.
pub fn lacks(l: &super::survival::Lacks, most: usize) -> String {
    let said = |rows: &[String], what: String| {
        let has = if rows.len() == 1 { "has" } else { "have" };
        (!rows.is_empty()).then(|| format!("{} {has} {what}.", rows_named(rows, most)))
    };
    let (event, no_event) = match &l.event_name {
        Some(name) => (
            format!("a value under {name}"),
            format!("nothing under {name}"),
        ),
        None => ("a 1 or 0".into(), "no 1 or 0".to_string()),
    };
    let parts = [
        said(&l.time, format!("{event} but no time")),
        said(&l.below, "a time below 0".into()),
        said(&l.event, format!("a time but {no_event}")),
        said(
            &l.group,
            format!("a time but nothing under {}", l.group_name),
        ),
    ];
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    let type_ = if l.below.len() == l.rows.len() {
        "Correct"
    } else {
        "Type"
    };
    let (it, row) = if l.rows.len() == 1 {
        ("it", "row")
    } else {
        ("them", "rows")
    };
    format!("{} {type_} {it}, or leave the {row} out.", parts.join(" "))
}

/// The rows with neither a time nor an event; none when there are none.
pub fn uncounted(rows: &[String], event: Option<&str>) -> Option<String> {
    let has = if rows.len() == 1 { "has" } else { "have" };
    let nothing = event.map_or("no 1 or 0".into(), |e| format!("nothing under {e}"));
    let who = rows_named(rows, MOST_ROWS);
    (!rows.is_empty()).then(|| format!("{who} {has} no time and {nothing}: not counted."))
}

/// What a time of 0 does; none when nobody has one.
pub fn at_zero(rows: &[String]) -> Option<String> {
    let who = rows_named(rows, MOST_ROWS);
    (!rows.is_empty()).then(|| {
        format!("A time of 0 counts ({who}): an event then lowers the curve at its start, and a person last seen then is followed no further. Leave out any whose 0 stands for a time that is not known.")
    })
}

/// The rows that have values and no X: their values count for nothing. A
/// standard without one is read off as if it were a sample.
pub fn no_x(rows: &[String], standards: bool) -> Option<String> {
    if rows.is_empty() {
        return None;
    }
    let (who, one) = (rows_named(rows, MOST_ROWS), rows.len() == 1);
    Some(match (standards, one) {
        (false, true) => format!("{who} has no X: its values are not used."),
        (false, false) => format!("{who} have no X: their values are not used."),
        (true, true) => {
            format!("{who} has no X: it is read off as a sample, not used as a standard.")
        }
        (true, false) => {
            format!("{who} have no X: they are read off as samples, not used as standards.")
        }
    })
}

/// The rows whose X is no number, each with what stands there (Q1665): they
/// are not used, a standard curve's samples neither.
pub fn not_x(rows: &[(String, String)], standards: bool) -> Option<String> {
    let sample = match standards {
        true => " A sample has no X at all.",
        false => "",
    };
    let said = match rows {
        [] => return None,
        [(row, x)] => {
            format!("{row} has “{x}” for X, which is not a number: its values are not used.")
        }
        _ => {
            let each: Vec<String> = rows.iter().map(|(r, x)| format!("{r} (“{x}”)")).collect();
            let who = rows_named(&each, MOST_ROWS);
            format!("{who} have an X that is not a number: their values are not used.")
        }
    };
    Some(said + sample)
}

/// The same where every cell was looked at for a date or text.
pub fn read_as_numbers(numbers: usize, missing: usize) -> String {
    let and = if missing == 0 { "," } else { ";" };
    let read = read_and_missing(numbers, missing);
    format!("{read}{and} none turned into a date or text.")
}

/// R's words as the screen writes them: curly apostrophes and the
/// en dashes of two people's names.
pub fn typographic(text: &str) -> String {
    text.replace('\'', "’")
        .replace("Kruskal-Wallis", "Kruskal–Wallis")
        .replace("Mann-Whitney", "Mann–Whitney")
        .replace("Games-Howell", "Games–Howell")
        .replace("Tukey-Kramer", "Tukey–Kramer")
        .replace("Hodges-Lehmann", "Hodges–Lehmann")
}

/// A result's sentence as the page shows it: no line ends inside
/// "p < 0.0001", "F(2, 8) = 54.6" or "95% interval", as under the figure
/// (Juanjose, 2026-12-28). Only for the screen: what is copied or saved keeps
/// its ordinary spaces.
pub fn sentence(text: &str) -> String {
    let words = typographic(text);
    let words: Vec<&str> = words.split(' ').collect();
    let mut out = String::new();
    for (i, word) in words.iter().enumerate() {
        let next = words.get(i + 1).copied().unwrap_or_default();
        let sign = |w: &str| matches!(w, "=" | "<" | ">" | "≤" | "≥");
        let whole =
            sign(word) || sign(next) || (word.ends_with('%') && next.starts_with("interval"));
        out.push_str(word);
        if i + 1 < words.len() {
            out.push(if whole { '\u{a0}' } else { ' ' });
        }
    }
    out
}

/// "Exp 1", "Exp 1 and Exp 2", "Exp 1 to Exp 5".
/// A thing's name as a plural in a sentence: "Cell line" → "cell lines".
pub fn lower_plural(name: &str) -> String {
    let lower = name.trim().to_lowercase();
    if lower.ends_with('s') {
        lower
    } else {
        format!("{lower}s")
    }
}

/// All of a table's curves, by what they are of: "both cell lines", "every
/// cell line".
pub fn every_series(n: usize, thing: &str) -> String {
    match (n, thing.trim()) {
        (2, "") => "both series".into(),
        (2, thing) => format!("both {}", lower_plural(thing)),
        (_, "") => "every series".into(),
        (_, thing) => format!("every {}", thing.to_lowercase()),
    }
}

pub fn span(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [a, b] => format!("{a} and {b}"),
        [a, .., z] => format!("{a} to {z}"),
    }
}

/// "a, b and c".
pub fn list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// A cell named as the notes name it: "Exp 2, Vehicle".
pub fn cell_name(grid: &Grid, pos: Pos) -> String {
    let group = grid
        .groups
        .get(pos.col.wrapping_sub(1))
        .cloned()
        .unwrap_or_default();
    format!("{}, {group}", grid.row_name(pos.row - 1))
}

/// A value left out by its names: "Exp 2, Vehicle"; a person, "Patient 3".
pub fn value_name(l: &LeftOut) -> String {
    let numbered = l.row.bytes().all(|b| b.is_ascii_digit());
    let row = if numbered && (l.measure.is_some() || l.group.is_empty()) {
        format!("Row {}", l.row)
    } else {
        l.row.clone()
    };
    [row.as_str(), &l.group, l.measure.as_deref().unwrap_or("")]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

/// What the test does with several values of one experiment (or subject) in
/// a group or a place, as `stats.R` says it beside the result.
pub fn averaged(one: &str, place: &str) -> String {
    format!(
        "The values of one {one} in a {place} are averaged first, so each {one} counts once, not each value."
    )
}

/// Why a result made before 27 December 2026 is out of date: it counted
/// them each on its own (`kept::counted_each`).
pub fn counted_each(one: &str) -> String {
    format!(
        "The result made before counted each value of one {one} on its own, so its p can be too small: they are averaged first now."
    )
}

/// The same, for several values in a place without a name.
pub fn counted_unnamed(one: &str) -> String {
    format!(
        "The result made before counted each value without a name on its own, so its p can be too small: name the {one} each is from."
    )
}

/// Why a result made before 27 December 2026 is out of date: the methods
/// named Holm's adjustment, and neither the first sentence nor the table
/// had it (`kept::not_adjusted`).
pub const NOT_ADJUSTED: &str = "The result made before gave the p of several comparisons without Holm’s adjustment, so they can be too small: they are adjusted now.";

/// Why a result made before 29 December 2026 is out of date: it gave amounts
/// off a standard curve that couldn't tell them, without a word
/// (`kept::not_judged`).
pub const NOT_JUDGED: &str = "The result made before gave the samples’ amounts without checking how well the standard curve knows them. Look at any that you copied again: now an amount that may be more than 20% off has its range beside it, and standards that can’t tell a low amount from a high one give none.";

/// Over a standard curve that an older Sandhill read samples off and this
/// one doesn't (`kept::made`).
pub const GAVE_AMOUNTS: &str = "An older Sandhill read the samples off these standards. Now none is, for the reason below: look at any amount that you copied again.";

/// "an IC50", "a half-life".
pub fn an(name: &str) -> &'static str {
    if name == "IC50" { "an" } else { "a" }
}

/// Over curves that an older Sandhill gave an IC50 or a half-life, and this one
/// doesn't (`kept::made`): `name`, "IC50" or "half-life"; `none`, the series
/// without one; `others`, whether some have theirs; `compared`, whether
/// those are compared.
pub fn gave_number(name: &str, none: &[String], others: bool, compared: bool) -> (String, String) {
    let an = an(name);
    let whose = if others {
        format!(" for {}", list(none))
    } else {
        String::new()
    };
    let mut why = format!(
        "An older Sandhill gave {an} {name}{whose}. Now there is none, for the reason below: look at any that you copied again."
    );
    if others {
        why.push_str(" The others are the ones from before");
        why.push_str(if compared {
            ", but their p after Holm’s adjustment can be smaller: fewer are compared."
        } else {
            "."
        });
    }
    (format!("The result made before gave {an} {name}"), why)
}

/// Why a result made before 29 December 2026 is out of date: a dose curve that
/// rises could be written upside down (`kept::upside_down`).
pub const UPSIDE_DOWN: &str = "These values rise with the dose, and the result made before could have such a curve upside down: “falls” for “rises”, its top and bottom swapped or mixed, or an end called a guess that isn’t. Look at any of these that you copied again. The IC50 stays as it was, unless an end was fixed: then it can differ. Values that change by little more than they differ by chance have none now.";

/// Over a standard curve that reads above absorbance and was made before 29
/// December 2026, when its wells could not be weighted
/// (`xy::weighs_as_before`).
pub const WEIGHS_AS_BEFORE: &str = "Every well weighs the same, so the amounts are the ones you had. These standards read above 10, as fluorescence or luminescence does: the high readings then decide the curve, and a low amount can be far off. Look at any low one that you copied. Weighted by 1/Y², low amounts are read better, and some will change.";

/// The same where these standards give no amount any more.
pub const WEIGHS_AS_BEFORE_NONE: &str = "Every well weighs the same, as in the result that you had. That one gave amounts, but these standards can’t tell a low amount from a high one: don’t trust any that you copied. They read above 10, as fluorescence or luminescence does, which is better weighted by 1/Y².";

/// Why a result made before is out of date: it was against `was`.
pub fn other_control(was: &str, now: &str) -> String {
    format!("The result made before compared with {was}, not {now}.")
}

/// Why a result made before is out of date: the values it counted that are
/// left out, and those it left out that are not.
pub fn outdated(counted: &[String], over: &[String]) -> Option<String> {
    // Values that share a name are named once.
    let list = |values: &[String]| {
        let mut names: Vec<(&String, usize)> = Vec::new();
        for value in values {
            match names.iter_mut().find(|(name, _)| *name == value) {
                Some((_, n)) => *n += 1,
                None => names.push((value, 1)),
            }
        }
        let more = if names.len() > 3 {
            names.split_off(2).len()
        } else {
            0
        };
        let mut said: Vec<String> = names
            .into_iter()
            .map(|(name, n)| match n {
                1 => name.clone(),
                n => format!("{name} ({n} values)"),
            })
            .collect();
        if more > 0 {
            said.push(format!("and {more} more"));
        }
        said.join("; ")
    };
    let is = |names: &[String]| if names.len() == 1 { "is" } else { "are" };
    let what = match (counted, over) {
        ([], []) => return None,
        (counted, []) => format!("counted {}, which {} left out", list(counted), is(counted)),
        ([], over) => format!(
            "left out {}, which {} not left out here",
            list(over),
            is(over)
        ),
        (counted, over) => format!(
            "counted {}, which {} left out, and left out {}",
            list(counted),
            is(counted),
            list(over)
        ),
    };
    Some(format!("The result made before {what}."))
}

/// A value (`name`) that may be one left out that went with its row or
/// column, and was pasted back.
pub fn back(name: &str, reason: &str) -> String {
    format!(
        "{name} may be a value that was left out ({reason}) and is back in the table: a result counts it until you answer. Leave it out again, or count it."
    )
}

/// A value left out by names that fit `fitting` values now, not one.
pub fn unsettled(l: &LeftOut, fitting: usize) -> String {
    let (now, counts) = match fitting {
        0 => ("no value has that name now".to_string(), "it"),
        1 => ("one value has that name".to_string(), "it"),
        n => (format!("{n} values have that name"), "them all"),
    };
    format!(
        "{} was left out ({}), and {now}: a result counts {counts} until you answer.",
        value_name(l),
        l.reason
    )
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// What a marked cell's note says, with what to do (`p1-paste`).
pub fn mark_note(at: &str, text: &str, mark: &Mark) -> String {
    let not = format!("{at}: “{text}” is not a number.");
    match mark {
        Mark::Text => format!("{not} Type one, or Leave Out… with the reason."),
        Mark::Reason(Reason::NotDetermined) => {
            format!("{not} Type one, or Leave Out… with the reason.")
        }
        Mark::Reason(Reason::Limit { bound, .. }) => {
            let side = match bound {
                Bound::Below | Bound::AtMost => "below",
                Bound::Above | Bound::AtLeast => "above",
            };
            format!(
                "{not} It may mean {side} what the kit can measure. Type the value to use, or Leave Out… with the reason."
            )
        }
        Mark::Reason(Reason::Date { day, month }) => match (day, month) {
            (Some(d), Some(m)) if (1..=12).contains(m) => format!(
                "{at}: Excel turned this into a date ({d} {}). If it was {d}.{m}, type {d}.{m}.",
                MONTHS[usize::from(*m) - 1]
            ),
            _ => format!("{at}: Excel turned this into a date. Type the number it was."),
        },
        Mark::Reason(Reason::SeveralNumbers(values)) => {
            let shown: Vec<String> = values.iter().map(|v| num_as_written(*v)).collect();
            format!(
                "{at}: {} numbers in one cell ({}). If they are repeats of one sample, type their mean; if they are {} experiments, give each a row.",
                number_word(values.len()),
                list(&shown),
                number_word(values.len())
            )
        }
        Mark::Reason(Reason::DecimalMark {
            with_comma,
            with_point: Some(point),
        }) => format!(
            "{at}: “{text}” could be {} or {}. Type the number it is.",
            num_as_written(*point),
            num_as_written(*with_comma)
        ),
        Mark::Reason(Reason::DecimalMark { with_comma, .. }) => format!(
            "{at}: “{text}” has a comma for decimals where the rest of the table has a dot. If it is {}, type {}.",
            num_as_written(*with_comma),
            num_as_written(*with_comma)
        ),
    }
}

/// A number as typed, without rounding: 30.2, 1250, 1.25.
fn num_as_written(v: f64) -> String {
    format!("{v}")
}

/// Why a group is the control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlFrom {
    Told,
    /// Its name says so, though it isn't the first.
    Named,
    First,
    /// Not the one Sandhill would take now: a result compared with it when
    /// it was, and it stays the one.
    Before,
}

pub fn control_is(facts: &MeasureFacts, groups: &[String]) -> Option<(String, ControlFrom)> {
    let control = super::spec::control(facts, groups)?;
    let (said, guess) = match &facts.counts {
        Some(c) => (&c.control, super::counts::guess_control(groups)),
        None => (&facts.control, guess::control(groups).map(|(g, _)| g)),
    };
    let told = |c: &sandhill_proto::Known<String>| {
        c.from == sandhill_proto::QuickFrom::Told && c.value == control
    };
    let from = if said.as_ref().is_some_and(told) {
        ControlFrom::Told
    } else if guess.as_ref() != Some(&control) {
        ControlFrom::Before
    } else if groups.first() == Some(&control) {
        ControlFrom::First
    } else {
        ControlFrom::Named
    };
    Some((control, from))
}

/// What is compared where no group is the control: "Every pair of
/// treatments", "R1881 + Enza with R1881". Nothing with a control, or of
/// pairs that the table has no more.
pub fn compared(facts: &MeasureFacts, groups: &[String]) -> Option<String> {
    if super::spec::needs_control(facts) {
        return None;
    }
    if facts.compare == CompareWith::Pairs {
        let pairs = super::spec::pairs(facts, groups);
        let said: Vec<String> = pairs.iter().map(|[a, b]| format!("{b} with {a}")).collect();
        return (!said.is_empty()).then(|| list(&said));
    }
    Some(match &facts.two_way {
        Some(t) if t.inside == Inside::Cells => "Every place with every other".into(),
        Some(t) => format!("Every pair of {}", lower_plural(&t.column_name)),
        None => "Every pair of groups".into(),
    })
}

/// The same for the notes, where they would say who the control is.
pub fn compared_note(facts: &MeasureFacts, groups: &[String]) -> Option<String> {
    let what = compared(facts, groups)?;
    let places = |t: &sandhill_proto::TwoWay| t.inside == Inside::Cells;
    Some(match facts.compare {
        CompareWith::Pairs => format!("Only the pairs you chose are compared: {what}."),
        _ if facts.two_way.as_ref().is_some_and(places) => {
            "Every place is compared with every other: none is the control.".into()
        }
        _ => format!("{what} is compared: none is the control."),
    })
}

/// Who the control is and why, for the notes, or what is compared without
/// one.
pub fn control_note(facts: &MeasureFacts, groups: &[String], with_change: bool) -> Option<String> {
    if !super::spec::needs_control(facts) {
        return compared_note(facts, groups);
    }
    let (control, from) = control_is(facts, groups)?;
    let why = match from {
        ControlFrom::Told => "you said so",
        ControlFrom::Named => "its name says so",
        ControlFrom::First => "it is the first column",
        ControlFrom::Before => "the result before compared with it",
    };
    let told = from == ControlFrom::Told;
    let verb = if told { "is" } else { "is taken as" };
    Some(format!(
        "{control} {verb} the group the others are compared with: {why}.{}",
        if with_change && !told {
            " Change it in What we know."
        } else {
            ""
        }
    ))
}

/// What the card says the control's origin is: "found in the table: the
/// first column", "found in the table: its name", "you said".
pub fn control_from(facts: &MeasureFacts, groups: &[String]) -> &'static str {
    match control_is(facts, groups) {
        Some((_, ControlFrom::Told)) => "you said",
        Some((_, ControlFrom::Named)) => "found in the table: its name",
        Some((_, ControlFrom::Before)) => "the result before compared with it",
        _ => "found in the table: the first column",
    }
}

/// The control that the person said is in the table no more.
pub fn control_gone(gone: &str, now: &str) -> String {
    format!(
        "{gone} is not in the table any more: the others are compared with {now} until you choose another in What we know."
    )
}

/// The same of pairs chosen: "R1881 with Vehicle can’t be compared any
/// more…". Change… is beside a result: `compared` once there is one.
pub fn pairs_gone(pairs: &[[String; 2]], compared: bool) -> String {
    let said: Vec<String> = pairs.iter().map(|[a, b]| format!("{b} with {a}")).collect();
    let then = if compared {
        "Choose the pairs again in Change…."
    } else {
        "Compare every pair: Change… is beside the result."
    };
    format!(
        "{} can’t be compared any more: the table has only one of the two groups, or neither. {then}",
        list(&said)
    )
}

/// The first line of Your numbers.
pub fn numbers_prose(facts: &MeasureFacts, grid: &Grid, marks: usize) -> String {
    // A table picked as groups another way is said as read (phase 5).
    let logic = super::spec::groups_grid(facts, grid);
    let grid = &*logic;
    let used = Used::of(facts, grid);
    let k = used.groups.len();
    let rows = grid.used_rows();
    let names: Vec<String> = rows
        .iter()
        .filter(|&&r| !grid.names[r].is_empty())
        .map(|&r| grid.names[r].clone())
        .collect();
    let pasted = if !facts.typed {
        " read from its file"
    } else if grid.pasted {
        " pasted from Excel"
    } else {
        ""
    };
    let columns = format!("{} with a name over each", plural(k, "column", "columns"));
    let row_words = if names.len() == rows.len() && !rows.is_empty() {
        if guess::one_row(&grid.names) == OneRowIs::Repeat {
            format!(
                "{} named {}",
                plural(rows.len(), "row", "rows"),
                span(&names)
            )
        } else {
            format!(
                "{} with a name before each",
                plural(rows.len(), "row", "rows")
            )
        }
    } else {
        plural(rows.len(), "row", "rows")
    };
    if marks > 0 {
        let numbers = grid.numbers();
        return format!(
            "{} cells{pasted}: {columns}, {row_words}. {numbers} {} numbers; {marks} {} not, and Sandhill does not guess what they mean. Each is marked here and said in the notes.",
            grid.filled(),
            if numbers == 1 { "is" } else { "are" },
            if marks == 1 { "is" } else { "are" },
        );
    }
    let experiments = facts
        .one_row_is
        .as_ref()
        .is_some_and(|k| k.usable() == Some(&OneRowIs::Experiment));
    let gaps = used.gaps(grid);
    if experiments && !gaps.is_empty() {
        let said: Vec<String> = gaps
            .iter()
            .map(|(r, lacks)| format!("{} has none for {}", grid.row_name(*r), list(lacks)))
            .collect();
        return format!("{} numbers: {}.", used.count(), said.join("; "));
    }
    let tail = if !facts.typed {
        " The file stays where it is: Edit a Copy to change a number."
    } else if guess::one_row(&grid.names) == OneRowIs::Repeat {
        ""
    } else {
        " Click a cell to change it; every change can be undone."
    };
    format!(
        "{}{pasted}: {columns}, {row_words}.{tail}",
        plural(grid.numbers(), "number", "numbers")
    )
}

/// How many values each group has: "Every group has 5 values" or "The
/// groups have 5, 4 and 5 values".
pub fn sizes(used: &Used) -> String {
    let n: Vec<usize> = used.groups.iter().map(|(_, _, v)| v.len()).collect();
    match n.first() {
        Some(&first) if n.iter().all(|&x| x == first) => {
            format!("Every group has {}", plural(first, "value", "values"))
        }
        _ => format!(
            "The groups have {} values",
            list(&n.iter().map(usize::to_string).collect::<Vec<_>>())
        ),
    }
}

/// The footer's line while Compare Groups waits.
pub fn waiting_footer(w: &Waiting) -> String {
    match w {
        Waiting::Empty => "Nothing to test yet: the table is empty.".into(),
        Waiting::NoHeadings => {
            "The file has no names over its columns: Edit a Copy, and name them there.".into()
        }
        Waiting::Unnamed(col) => format!("Name the group over column {col}."),
        Waiting::SameName(name) => format!("Two groups are named {name}: give each its own name."),
        Waiting::OneGroup => "Compare Groups needs numbers in two groups or more.".into(),
        Waiting::WhichX(_) => "Waiting for one answer: which column is X.".into(),
        Waiting::Marks(1) => "1 cell is not a number yet. Compare Groups waits for it.".into(),
        Waiting::Marks(n) => {
            format!("{n} cells are not numbers yet. Compare Groups waits for them.")
        }
        Waiting::OneRow => "Waiting for one answer: what one row is.".into(),
        Waiting::Numbers => "Waiting for one answer: what the numbers are.".into(),
        Waiting::EachRepeat | Waiting::XyRepeat => "Waiting for one answer: what each repeat is.".into(),
        Waiting::XyRows => "Each row must be a separate person or sample: the same one twice would count twice. Put each one in one row.".into(),
        Waiting::XyPlates => "Each plate needs its own standards: make a table for each plate.".into(),
        Waiting::Repeats(n) => {
            format!("Can’t test: each group is one sample measured {n} times.")
        }
        Waiting::NoName(one, place) => format!(
            "Two values in {place} have no name: name the {one} each is from. Those of one {one} are averaged first."
        ),
        Waiting::SameRow(name) => {
            format!("Two rows are named {name}: give each experiment its own name.")
        }
        Waiting::NotPositive(row, group, v) => format!(
            "Ratios need every value above zero: {row}, {group} is {}.",
            num(*v)
        ),
        Waiting::Few(group) => {
            format!("{group} has fewer than two values: a group needs two to be tested.")
        }
        Waiting::NoValue(place) => {
            format!("{place} has no value: each place needs one to be compared.")
        }
        Waiting::EventValue(name) => format!("Waiting for one answer: what {name} says."),
        Waiting::EventValues(name) => format!(
            "{name} holds more than two values: it must say only whether the event happened (1 and 0, or two words)."
        ),
        Waiting::Lacks(l) => lacks(l, 4),
        Waiting::NoPairs => {
            "The pairs chosen are not in the table any more: choose others.".into()
        }
        Waiting::EachCount => "Waiting for one answer: what each count is.".into(),
        Waiting::Cells => "Counts of cells from a few samples are tested as the samples’ shares, in a table of their own.".into(),
        Waiting::NotCount(row, col, text) => {
            format!("{row}, {col}: “{text}” is not a count. Type a whole number of 0 or more.")
        }
    }
}

/// The question "What is one row?": each answer's words, for a table of
/// `values` values in `rows` rows, `picked` the answer picked or guessed.
pub fn one_row_answer(
    answer: OneRowIs,
    groups: &[String],
    names: &[String],
    values: usize,
    rows: usize,
    picked: bool,
    told: bool,
) -> (&'static str, String) {
    match answer {
        OneRowIs::Well => {
            let distinct = distinct_names(names);
            let each = names.len() / distinct.len().max(1);
            (
                "A well of an experiment; the names say which",
                format!(
                    "{}, {} wells each, every group in each: the wells are averaged, then the {} experiments compared inside each.",
                    span(&distinct),
                    each,
                    distinct.len()
                ),
            )
        }
        OneRowIs::Sample => (
            "A separate sample each time",
            format!(
                "Row 1 of {} has nothing to do with row 1 of {}: different animals, people or cultures. {}.",
                groups.first().map_or("one group", String::as_str),
                groups.get(1).map_or("another", String::as_str),
                plural(values, "sample", "samples")
            ),
        ),
        OneRowIs::Experiment => (
            "One experiment, with every group in it",
            format!(
                "Each row was done together on one day, or comes from one person.{} {}.",
                if picked && !told {
                    " The test then compares the groups inside each row."
                } else {
                    ""
                },
                plural(rows, "experiment", "experiments")
            ),
        ),
        OneRowIs::Repeat => (
            "Repeats of one sample",
            if picked && told {
                "The rows are wells or fields of the same culture. They are averaged first and count as one value.".into()
            } else {
                "The rows are wells or fields of the same culture. They are averaged first and count as one value; more experiments are needed before any test.".into()
            },
        ),
    }
}

/// The rows' names, each once, in order.
fn distinct_names(names: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for n in names.iter().map(|n| n.trim()).filter(|n| !n.is_empty()) {
        if !out.iter().any(|o| o == n) {
            out.push(n.to_string());
        }
    }
    out
}

/// Why Sandhill guessed what it did, under the question.
pub fn one_row_why(guess: OneRowIs, names: &[String]) -> String {
    let named: Vec<String> = names.iter().filter(|n| !n.is_empty()).cloned().collect();
    match guess {
        OneRowIs::Well => format!(
            "Sandhill guesses the fourth because each name comes {} times, and each experiment holds every group.",
            named.len() / distinct_names(&named).len().max(1)
        ),
        OneRowIs::Experiment => format!(
            "Sandhill guesses the second because the rows are named {}.",
            span(&named)
        ),
        OneRowIs::Repeat => format!(
            "Sandhill guesses the third because the rows are named {}.",
            span(&named)
        ),
        OneRowIs::Sample => {
            "Sandhill guesses the first because nothing in the rows’ names says otherwise.".into()
        }
    }
}

/// The stop under the question when the rows are only repeats.
pub fn repeats_stop(n: usize) -> (&'static str, String) {
    (
        "Nothing can be tested",
        format!(
            "Each group is then one sample measured {n} times: there is no second sample to tell a difference between groups from a difference between cultures. More experiments are needed (other days, other cultures), each as a row of its own, not another test."
        ),
    )
}

/// The warning that the rows are repeats only.
pub fn repeats_warning(n: usize, names: &[String]) -> String {
    format!(
        "Each group is one sample: its {n} {} are averaged into one value, and one value in a group cannot be tested.",
        guess::repeats_word(names)
    )
}

/// What to look at when the rows are repeats only.
pub fn repeats_look(names: &[String], guessed: bool) -> String {
    let named: Vec<String> = names.iter().filter(|n| !n.is_empty()).cloned().collect();
    let word = guess::repeats_word(names);
    if guessed {
        format!(
            "the rows’ names. Sandhill guessed repeats because they are named {}. If the {word} came from different days or cultures, they are experiments: pick the second answer.",
            span(&named)
        )
    } else {
        format!(
            "the rows’ names. If the {word} came from different days or cultures, they are experiments: pick the second answer."
        )
    }
}

/// The gap's box and warning (`p1-gap`): the row, what it lacks, and how
/// many experiments are tested of how many.
pub fn gap_box(row: &str, lacks: &[String], tested: usize) -> (String, String) {
    (
        format!("{row} lacks {}", list(lacks)),
        format!(
            "With the Statistics kit in R, a mixed model keeps every value, so {row}’s other values still count. Without it, the test uses the {tested} experiments that have every group; {row} still shows in the figure, and the methods say why it was left out."
        ),
    )
}

pub fn gap_warning(row: &str, lacks: &[String], tested: usize, all: usize) -> String {
    format!(
        "{row} has no value for {}. With the Statistics kit in R the mixed model keeps its other values; without it, {tested} experiments are tested, not {all}. Type the value if it exists.",
        list(lacks)
    )
}

/// The value's name and unit, as the card shows them.
pub fn values_label(facts: &MeasureFacts) -> Option<String> {
    let name = facts.values_name.as_ref()?.value.clone();
    Some(match facts.unit.as_deref().filter(|u| !u.is_empty()) {
        Some(unit) => format!("{name}, {unit}"),
        None => name,
    })
}

// ---- The result ---------------------------------------------------------------

/// The result's first line: what is compared, and what a group is.
pub fn result_prose(spec: &CompareSpec, outcome: &Outcome) -> String {
    let what = match spec.compare {
        CompareWith::Control => format!(
            "Each group with {}",
            spec.control
                .as_deref()
                .or(spec.groups.first().map(String::as_str))
                .unwrap_or("the first")
        ),
        CompareWith::EveryPair => "Every pair of groups".into(),
        CompareWith::Pairs => "The chosen pairs".into(),
    };
    let n: Vec<usize> = outcome.groups.iter().map(|g| g.n).collect();
    let size = match n.first() {
        Some(&first) if n.iter().all(|&x| x == first) => {
            format!("a group is {}", plural(first, "value", "values"))
        }
        _ => format!(
            "the groups have {} values",
            list(&n.iter().map(usize::to_string).collect::<Vec<_>>())
        ),
    };
    match spec.one_row_is {
        OneRowIs::Experiment => {
            format!("{what}, inside each experiment. One row is one experiment, so {size}.")
        }
        OneRowIs::Well => format!(
            "{what}, inside each experiment. An experiment’s wells are averaged first, so {size}, not the wells."
        ),
        OneRowIs::Sample => format!("{what}. One row is a separate sample, so {size}."),
        OneRowIs::Repeat => {
            format!("{what}. The repeats of each sample are averaged first, so {size}.")
        }
    }
}

/// The test line's word after the test's name.
pub fn values_as(spec: &CompareSpec) -> &'static str {
    match spec.compare_as {
        CompareAs::Differences => "on the values as measured",
        CompareAs::Ratios => "on the values as ratios (doublings)",
    }
}

/// A correction's name in the comparisons table's p column.
pub fn correction_short(correction: &str) -> Option<&'static str> {
    Some(match correction {
        "dunnett" => "Dunnett’s",
        "tukey" => "Tukey’s",
        "holm" => "Holm’s",
        "bonferroni" => "Bonferroni’s",
        "sidak" => "Šidák’s",
        "games_howell" => "Games–Howell",
        "dunnett_t3" => "Dunnett’s T3",
        _ => return None,
    })
}

/// The chosen pairs' test in a test's name. One pair has nothing to adjust;
/// Tukey's (a Guide's) counts every pair, however few are chosen.
pub fn chosen_pairs_test(pairs: usize, correction: Option<&str>) -> String {
    match correction.unwrap_or("holm") {
        "tukey" if pairs == 1 => "Tukey’s test of the chosen pair".into(),
        "tukey" => "Tukey’s test of the chosen pairs".into(),
        _ if pairs == 1 => "the chosen pair".into(),
        other => format!(
            "the chosen pairs with {} adjustment",
            correction_short(other).unwrap_or("Holm’s")
        ),
    }
}

/// A correction's name starting a sentence.
pub fn correction_long(correction: &str) -> Option<&'static str> {
    Some(match correction {
        "dunnett" => "Dunnett’s test",
        "tukey" => "Tukey’s test",
        "holm" => "Holm’s adjustment",
        "bonferroni" => "Bonferroni’s adjustment",
        "sidak" => "Šidák’s adjustment",
        "games_howell" => "The Games–Howell test",
        "dunnett_t3" => "Dunnett’s T3 test",
        _ => return None,
    })
}

/// Whether R adjusted p-values together: more than one in a measure, or in a
/// row of two things varied.
pub fn several_together(made: &[GroupComparison]) -> bool {
    made.iter().enumerate().any(|(i, c)| {
        let with = |d: &GroupComparison| d.measure == c.measure && d.row == c.row && d.p.is_some();
        c.p.is_some() && made[..i].iter().any(with)
    })
}

/// The test or the adjustment that made the comparisons' p: none when an
/// adjustment had one p to work on, which it leaves as it is.
pub fn made_by(made: &[GroupComparison]) -> Option<&str> {
    let by = made.first()?.correction.as_str();
    let adjusts = matches!(by, "holm" | "bonferroni" | "sidak");
    (!adjusts || several_together(made)).then_some(by)
}

/// "Tukey’s test keeps the chance of a false alarm at 5% inside a measure;
/// Holm’s adjustment keeps it at 5% across the 3 measures": what keeps it
/// inside each `place`, when anything does, then `across` them all.
pub fn kept_at_5(made: &[GroupComparison], place: &str, across: &str, all: &str) -> String {
    match made_by(made).and_then(correction_long) {
        Some(within) => format!(
            "{within} keeps the chance of a false alarm at 5% inside {place}; {across} adjustment keeps it at 5% across {all}"
        ),
        None => {
            format!("{across} adjustment keeps the chance of a false alarm at 5% across {all}")
        }
    }
}

/// The comparisons table's headers.
pub fn comparison_headers(spec: &CompareSpec, outcome: &Outcome) -> [String; 4] {
    let ranks = outcome
        .result
        .comparisons
        .iter()
        .any(|c| matches!(c.test.as_str(), "Dunn's z" | "rank sums within experiments"));
    let estimate = if ranks {
        "Difference in mean rank".to_string()
    } else if spec.compare_as == CompareAs::Ratios {
        "Ratio".to_string()
    } else {
        match spec.unit.as_deref().filter(|u| !u.is_empty()) {
            Some(unit) => format!("Difference ({unit})"),
            None => "Difference".to_string(),
        }
    };
    let p = made_by(&outcome.result.comparisons)
        .and_then(correction_short)
        .map_or("p".to_string(), |c| format!("p ({c})"));
    ["Comparison".into(), estimate, "95% interval".into(), p]
}

/// One row of the comparisons table.
pub fn comparison_row(spec: &CompareSpec, c: &GroupComparison) -> [String; 4] {
    let ratios = spec.compare_as == CompareAs::Ratios;
    let estimate = match c.estimate {
        Some(e) if ratios => format!("{} times", num(e)),
        Some(e) if e > 0.0 => format!("+{}", num(e)),
        Some(e) => num(e),
        None => "—".into(),
    };
    let interval = match (c.ci_low, c.ci_high) {
        (Some(lo), Some(hi)) => format!("{} to {}", num(lo), num(hi)),
        _ => "—".into(),
    };
    let p = c.p_adjusted.or(c.p).map_or("—".into(), p_value);
    [
        format!("{} with {}", c.group, c.against),
        estimate,
        interval,
        p,
    ]
}

/// The line over the comparisons: the overall test, "Among the three groups…".
pub fn overall(outcome: &Outcome) -> String {
    let k = outcome.groups.len();
    typographic(&outcome.result.overall).replace(
        &format!("Among the {k} groups:"),
        &format!("Among the {} groups:", number_word(k)),
    )
}

/// A warning's text as the notes show it: the spread warning written out
/// with the unit and, when every value is above zero, what ratios would
/// do (`p1-results`); the others as R says them.
pub fn warning_text(
    kind: &str,
    text: &str,
    spec: &CompareSpec,
    outcome: &Outcome,
    ratios_alike: Option<&[f64]>,
) -> String {
    match (kind, &outcome.result.spread) {
        ("spread", Some(s)) => {
            let sd = |g: &str| {
                outcome
                    .groups
                    .iter()
                    .find(|x| x.group == g)
                    .and_then(|x| x.sd)
                    .unwrap_or(f64::NAN)
            };
            let unit = match (spec.compare_as, spec.unit.as_deref()) {
                (CompareAs::Ratios, _) => " doublings".to_string(),
                (_, Some(u)) if !u.is_empty() => format!(" {u}"),
                _ => String::new(),
            };
            let n: Vec<usize> = outcome
                .groups
                .iter()
                .filter(|g| g.sd.is_some_and(|sd| sd > 0.0))
                .map(|g| g.n)
                .collect();
            let who = match n.first() {
                Some(&first) if n.iter().all(|&x| x == first) => {
                    format!("{} groups of {first}", number_word_cap(n.len()))
                }
                _ => "Groups of these sizes".into(),
            };
            let mut out = format!(
                "The groups do not vary alike: {}’s values spread {:.1} times wider than {}’s (SD {} against {}{unit}). {who} that truly vary alike spread more than {:.1} times apart only 1 time in 20, and this test assumes one spread for all.",
                s.largest,
                s.sd_ratio,
                s.smallest,
                sig(sd(&s.largest), 2),
                sig(sd(&s.smallest), 2),
                s.sd_limit
            );
            if let Some(doublings) = ratios_alike {
                let each: Vec<String> = doublings.iter().map(|d| format!("{d:.2}")).collect();
                out.push_str(&format!(
                    " Values that differ by multiplying do this: as ratios the {} spreads are alike ({} doublings).",
                    number_word(each.len()),
                    list(&each)
                ));
            }
            out
        }
        ("gap", _) => typographic(text).replace(": so ", ", so "),
        _ => typographic(text),
    }
}

/// A warning's few words for the footer.
pub fn warning_short(kind: &str, outcome: &Outcome) -> String {
    match kind {
        "spread" => "the groups do not vary alike".into(),
        "gap" => {
            let tested = outcome.groups.first().map_or(0, |g| g.n);
            match outcome.left_out_blocks.as_slice() {
                [one] => format!(
                    "{} lacks a value, so {tested} experiments are tested",
                    one.block
                ),
                _ => format!("some experiments lack a value, so {tested} are tested"),
            }
        }
        "two" => "a group has only two values".into(),
        "flat" => "a group has no spread".into(),
        "far" => "a value is far from the rest".into(),
        "copies" if matches!(outcome.spec.one_row_is, OneRowIs::Sample | OneRowIs::Repeat) => {
            "samples that read the same".into()
        }
        "copies" => "experiments that read the same".into(),
        _ => "see the notes".into(),
    }
}

/// The footer of a result: the comparisons, then the warnings in short.
pub fn result_footer(
    spec: &CompareSpec,
    outcome: &Outcome,
    warnings: &[(String, String)],
) -> String {
    let m = outcome.result.comparisons.len();
    let what = match (spec.compare, outcome.result.comparisons.as_slice()) {
        (_, [one]) => format!("1 comparison: {} with {}.", one.group, one.against),
        (CompareWith::Control, _) => format!(
            "{} with {}.",
            plural(m, "comparison", "comparisons"),
            spec.control.as_deref().unwrap_or("the control")
        ),
        (CompareWith::EveryPair, _) => {
            format!("{}: every pair.", plural(m, "comparison", "comparisons"))
        }
        (CompareWith::Pairs, _) => format!(
            "{}: the chosen pairs.",
            plural(m, "comparison", "comparisons")
        ),
    };
    if warnings.is_empty() {
        return what;
    }
    let shorts: Vec<String> = warnings.iter().map(|(_, short)| short.clone()).collect();
    format!(
        "{what} {}: {}.",
        plural(warnings.len(), "warning", "warnings"),
        shorts.join("; ")
    )
}

/// The checks that passed, in the notes under the warnings (`p1-results`).
pub fn result_ok_lines(spec: &CompareSpec, outcome: &Outcome, left_out: &[String]) -> Vec<String> {
    let mut lines = Vec::new();
    let n_most = outcome.groups.iter().map(|g| g.n).max().unwrap_or(0);
    // A gap the mixed model covered (Q1152): R's own line says whose
    // values still count, and that it was worked out with nlme.
    let gap_mixed: Vec<&str> = outcome
        .result
        .checks
        .iter()
        .filter(|c| c.kind == "gap_mixed")
        .map(|c| c.text.as_str())
        .collect();
    match spec.one_row_is {
        OneRowIs::Experiment if !gap_mixed.is_empty() => {
            lines.extend(gap_mixed.into_iter().map(String::from));
            lines.push(same_when_whole(outcome.groups.len()));
        }
        OneRowIs::Experiment => {
            let tested = outcome.groups.first().map_or(0, |g| g.n);
            lines.push(if outcome.left_out_blocks.is_empty() {
                format!(
                    "{tested} experiments, every group in each: the test compares the groups inside each experiment, so a high day and a low day do not count as noise."
                )
            } else {
                format!(
                    "{tested} experiments with every group: the test compares the groups inside each experiment, so a high day and a low day do not count as noise."
                )
            });
        }
        OneRowIs::Well => {
            let experiments = outcome.groups.first().map_or(0, |g| g.n);
            lines.push(format!(
                "Each experiment’s wells are averaged first, so the test uses {} a group, not every well. Wells show how steady the measuring is; experiments show whether the effect comes back.",
                plural(experiments, "value", "values")
            ));
            if gap_mixed.is_empty() {
                lines.push(
                    if outcome.left_out_blocks.is_empty() {
                        "Each experiment has every group, so the groups are compared inside each experiment."
                    } else {
                        "The groups are compared inside each experiment that has every group."
                    }
                    .into(),
                );
            } else {
                lines.extend(gap_mixed.into_iter().map(String::from));
                lines.push(same_when_whole(outcome.groups.len()));
            }
        }
        OneRowIs::Sample | OneRowIs::Repeat => {
            let total: usize = outcome.groups.iter().map(|g| g.n).sum();
            lines.push(format!(
                "{total} values, each a separate sample: the groups share nothing, so each counts once."
            ));
        }
    }
    let m = outcome.result.comparisons.len();
    let correction = outcome
        .result
        .comparisons
        .first()
        .and_then(|c| correction_long(&c.correction));
    match (m, correction) {
        (1, _) => lines.extend(outcome.result.comparisons.first().map(|c| {
            let pair = format!("{} with {}", c.group, c.against);
            // A Guide's Tukey's counts every pair, however few are chosen.
            if c.correction == "tukey" {
                let k = number_word(outcome.groups.len());
                format!("1 comparison: {pair}. Tukey’s test, made for every pair of the {k} groups, keeps the chance of any false alarm at 5%.")
            } else {
                format!("1 comparison: {pair}, so no correction is needed.")
            }
        })),
        (m, Some(correction)) if m > 1 => {
            let whom = match spec.compare {
                CompareWith::Control => format!(
                    "{} with {}",
                    if m == 2 { "both" } else { "all" },
                    spec.control.as_deref().unwrap_or("the control")
                ),
                CompareWith::EveryPair => "every pair".into(),
                CompareWith::Pairs => "the chosen pairs".into(),
            };
            lines.push(format!(
                "{m} comparisons, {whom}. {correction} keeps the chance of any false alarm at 5% across the {}.",
                number_word(m)
            ));
        }
        _ => {}
    }
    if n_most < 8 {
        let (facts, grid) = &*outcome.read;
        let (_, looked) = far_values(&Used::of(facts, grid), grid);
        lines.push(few_values(n_most, looked));
    } else {
        lines.push(format!(
            "{n_most} values in a group: look at the dots for their shape. Sandhill does not pick the test by a test of shape."
        ));
    }
    lines.push(match left_out {
        [] => "No value left out.".into(),
        list_ => format!(
            "{} left out: {}.",
            plural(list_.len(), "value", "values"),
            list_.join("; ")
        ),
    });
    lines
}

/// What the mixed model's answer is beside the test of a table without a
/// gap, for `k` groups.
fn same_when_whole(k: usize) -> String {
    let classic = suggested_first(k, true);
    format!(
        "With every value there, the mixed model gives the same answer as {}{classic}.",
        if k == 2 { "" } else { "the " }
    )
}

/// What to look at in a result.
pub fn result_look(spec: &CompareSpec, outcome: &Outcome, warned: bool) -> String {
    if spec.one_row_is == OneRowIs::Experiment && spec.options.join {
        // A comparison every experiment agrees on that the test does not.
        let (facts, grid) = &*outcome.read;
        let used = Used::of(facts, grid);
        let values = |group: &String| used.groups.iter().find(|(_, g, _)| g == group);
        for c in &outcome.result.comparisons {
            let p = c.p_adjusted.or(c.p).unwrap_or(0.0);
            if p < 0.05 {
                continue;
            }
            let (Some((_, _, of)), Some((_, _, against))) = (values(&c.group), values(&c.against))
            else {
                continue;
            };
            let pairs: Vec<(f64, f64)> = of
                .iter()
                .filter_map(|(r, v)| Some((*v, against.iter().find(|(a, _)| a == r)?.1)))
                .collect();
            if pairs.len() < 2 {
                continue;
            }
            let above = pairs.iter().all(|(g, a)| g > a);
            let below = pairs.iter().all(|(g, a)| g < a);
            if above || below {
                return format!(
                    "the grey lines. Each joins one experiment: {} is {} {} in all {}, yet p is {}. When every experiment agrees and the test does not, {}",
                    c.group,
                    if above { "above" } else { "below" },
                    c.against,
                    number_word(pairs.len()),
                    p_value(p),
                    if warned {
                        "look at the warning above."
                    } else {
                        "the experiments are too few, or vary too much, for the test to tell."
                    }
                );
            }
        }
        return "the grey lines. Each joins one experiment: lines that run the same way in every experiment are what this test looks for.".into();
    }
    let bar = match spec.options.bar.as_str() {
        "sd" => "the SD",
        "sem" => "the SEM",
        _ => "its 95% interval",
    };
    format!("the dots. Each is one value; the line is the mean and the bar {bar}.")
}

/// Whether the groups were looked through for values far from the rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Looked {
    /// All of them, and none has one.
    None,
    /// One was found, which its own line names.
    Found,
    /// Not in every group: some have too few values, or half of them alike.
    NotAll,
    Not,
}

/// Small groups: what their number of values can't tell.
pub fn few_values(n: usize, looked: Looked) -> String {
    let far = match looked {
        Looked::None => "; the dots show no value far from the rest.",
        Looked::Found => ".",
        Looked::NotAll => {
            ". Values far from the rest were not looked for in every group: look at the dots."
        }
        Looked::Not => ". Values far from the rest were not looked for: look at the dots.",
    };
    format!("{n} values in a group are too few for a test of their shape to tell anything{far}")
}

/// A value far from the rest of its group, for the notes: more than 3.5
/// times the group's median distance (scaled as an SD) from its median.
/// Pointed at, never left out by Sandhill. And whether every group was
/// looked through: one of 3 values or fewer has no rest to be far from.
pub fn far_values(used: &Used, grid: &Grid) -> (Vec<String>, Looked) {
    let median = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        let n = v.len();
        if n % 2 == 1 {
            v[n / 2]
        } else {
            (v[n / 2 - 1] + v[n / 2]) / 2.0
        }
    };
    let mut out = Vec::new();
    let mut passed = 0;
    for (_, g, values) in &used.groups {
        if values.len() < 4 {
            passed += 1;
            continue;
        }
        let m = median(values.iter().map(|(_, v)| *v).collect());
        let mad = 1.4826 * median(values.iter().map(|(_, v)| (v - m).abs()).collect());
        if mad <= 0.0 {
            passed += usize::from(values.iter().any(|(_, v)| *v != m));
            continue;
        }
        for (r, v) in values {
            if (v - m).abs() > 3.5 * mad {
                out.push(format!(
                    "{}, {g} ({}) is far from the rest of its group. Check it in the table; a value is left out only with a reason (Leave Out…).",
                    grid.row_name(*r),
                    num(*v)
                ));
            }
        }
    }
    let looked = match passed {
        _ if !out.is_empty() => Looked::Found,
        0 => Looked::None,
        n if n == used.groups.len() => Looked::Not,
        _ => Looked::NotAll,
    };
    (out, looked)
}

// ---- Change… -----------------------------------------------------------------

/// A test offered in Change…: what it is called and when to use it.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    /// The test chosen with it (none: the design's own).
    pub test: Option<GroupTest>,
    /// The chosen pairs' adjustment picked with it (none: Holm's).
    pub correction: Option<&'static str>,
    pub title: String,
    pub detail: String,
}

/// The normal distribution's upper tail.
fn upper_tail(z: f64) -> f64 {
    // Abramowitz and Stegun 7.1.26 for erfc, to about 1e-7.
    let x = z / std::f64::consts::SQRT_2;
    let t = 1.0 / (1.0 + 0.327_591_1 * x.abs());
    let poly = t
        * (0.254_829_592
            + t * (-0.284_496_736
                + t * (1.421_413_741 + t * (-1.453_152_027 + t * 1.061_405_429))));
    let erfc = poly * (-x * x).exp();
    let erfc = if x >= 0.0 { erfc } else { 2.0 - erfc };
    erfc / 2.0
}

/// The smallest p Friedman's rank sums can give a comparison with
/// `blocks` experiments and `k` groups, after Holm's for `m` comparisons.
pub fn friedman_smallest(blocks: usize, k: usize, m: usize) -> f64 {
    if blocks == 0 || k < 2 {
        return 1.0;
    }
    let se = ((k * (k + 1)) as f64 / (6.0 * blocks as f64)).sqrt();
    let z = (k - 1) as f64 / se;
    (2.0 * upper_tail(z) * m.max(1) as f64).min(1.0)
}

/// The smallest two-sided p of Mann–Whitney's test, `a` against `b` values.
pub fn mann_whitney_smallest(a: usize, b: usize) -> f64 {
    let mut ways = 1f64;
    for i in 0..a.min(b) {
        ways = ways * (a + b - i) as f64 / (i + 1) as f64;
    }
    (2.0 / ways).min(1.0)
}

/// An experiment that lacks a group, and what Compare Groups then runs in
/// the suggested test's place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gap {
    /// Every experiment has every group.
    None,
    /// The mixed model, which keeps every value.
    Mixed,
    /// The suggested test on the experiments with every group: R lacks the
    /// Statistics kit.
    Complete,
    /// One of the two: no result has shown yet what this R has.
    Unsure,
}

impl From<bool> for Gap {
    fn from(gap: bool) -> Self {
        if gap { Gap::Unsure } else { Gap::None }
    }
}

impl Gap {
    /// What runs for a table with a gap when `compare` is asked, as far as
    /// the last result shows what R has: the model needs nlme, and
    /// Dunnett's test after it can need mvtnorm too.
    pub fn runs(last: Option<&Outcome>, compare: CompareWith) -> Gap {
        let Some(last) = last else {
            return Gap::Unsure;
        };
        let has = |package: &str| last.result.versions.contains_key(package);
        let alike = last.spec.compare == compare;
        let control = CompareWith::Control;
        if has("nlme") && (alike || compare != control || has("mvtnorm")) {
            Gap::Mixed
        } else if last.spec.test.is_none()
            && !last.left_out_blocks.is_empty()
            && (alike || last.spec.compare != control)
        {
            Gap::Complete
        } else {
            Gap::Unsure
        }
    }
}

/// The suggested test of `k` groups before what follows it.
fn suggested_first(k: usize, matched: bool) -> &'static str {
    match (k, matched) {
        (2, true) => "the paired t-test",
        (2, false) => "Welch’s t-test",
        (_, true) => "ANOVA with the experiment as a block",
        (_, false) => "one-way ANOVA",
    }
}

/// What Change… shows for a design: the suggested test's name and its
/// reasons, the other tests that fit, and those that do not with why.
pub struct Choices {
    pub suggested: String,
    pub reasons: Vec<String>,
    pub fit: Vec<Offer>,
    pub misfit: Vec<Offer>,
}

/// Change…'s tests for `k` groups of the table, the rows' design, the
/// comparisons and the scale asked for (`p1-choose`). With a `gap`, the
/// suggested test is the one that Compare Groups runs then.
#[allow(clippy::too_many_arguments)]
pub fn choices(
    k: usize,
    one_row: OneRowIs,
    compare: CompareWith,
    pairs: usize,
    compare_as: CompareAs,
    control: &str,
    values: usize,
    rows: usize,
    sizes: (usize, usize),
    gap: impl Into<Gap>,
) -> Choices {
    let matched = matches!(one_row, OneRowIs::Experiment | OneRowIs::Well);
    let gap = if matched { gap.into() } else { Gap::None };
    let wells = one_row == OneRowIs::Well;
    let every = compare == CompareWith::EveryPair;
    let chosen = compare == CompareWith::Pairs;
    let m = if every {
        k * (k - 1) / 2
    } else if chosen {
        pairs
    } else {
        k.saturating_sub(1)
    };
    let classic = suggested_first(k, matched);
    let mixed = "A mixed model with each experiment’s own level";
    let first = match gap {
        Gap::Mixed => mixed.to_string(),
        Gap::Unsure => format!("{mixed} (without the Statistics kit in R, {classic})"),
        Gap::None | Gap::Complete => capital(classic),
    };
    // The experiments with every group only, where the model doesn't run.
    let model = matches!(gap, Gap::Mixed | Gap::Unsure);
    let mut reasons = Vec::new();
    let suggested;
    if k == 2 {
        suggested = first.clone();
        reasons.push(if model {
            "Two groups, so one comparison.".to_string()
        } else {
            "Two groups, so one t-test.".to_string()
        });
        reasons.push(if model {
            "One row is one experiment, so each group is compared inside its experiment.".to_string()
        } else if matched {
            "One row is one experiment, so each group is compared inside its experiment (the pairs).".to_string()
        } else {
            "One row is a separate sample, so the two groups share nothing. Welch’s t-test does not assume they spread alike.".to_string()
        });
    } else {
        let chosen_pairs = chosen_pairs_test(pairs, None);
        suggested = format!(
            "{first}, then {}",
            if every {
                "Tukey’s test"
            } else if chosen {
                chosen_pairs.as_str()
            } else {
                "Dunnett’s test"
            }
        );
        let anova = if model { "" } else { " (ANOVA)" };
        reasons.push(if chosen && m <= 1 {
            format!(
                "{} groups, so one test of all {} first{anova}.",
                number_word_cap(k),
                number_word(k)
            )
        } else {
            format!(
                "{} groups, so one test of all {} first{anova}, not {} t-tests.",
                number_word_cap(k),
                number_word(k),
                number_word(m)
            )
        });
        reasons.push(if model {
            "One row is one experiment, so each group is compared inside its experiment.".to_string()
        } else if matched {
            "One row is one experiment, so each group is compared inside its experiment (the block).".to_string()
        } else {
            "One row is a separate sample, so the groups share nothing.".to_string()
        });
        reasons.push(if every {
            "Every pair: Tukey’s test (Tukey–Kramer when the groups differ in size), made for comparing every pair.".to_string()
        } else if chosen {
            match pairs {
                0 => "The chosen pairs: tick at least one above.".to_string(),
                1 => "One chosen pair: a t-test on the spread of every group, so no adjustment is needed.".to_string(),
                m => format!(
                    "The chosen pairs: each a t-test on the spread of every group; Holm’s adjustment keeps the chance of any false alarm at 5% across the {}.",
                    number_word(m)
                ),
            }
        } else {
            format!(
                "Each group with {control}: Dunnett’s test, made for comparing with one control. Its p is {}the same on every run.",
                // After the model it can come from mvtnorm, by a fixed seed.
                if model { "" } else { "worked out exactly: " }
            )
        });
    }
    let place = if k == 2 { "t-test" } else { "ANOVA" };
    reasons.extend(match gap {
        Gap::None => None,
        Gap::Mixed => Some(format!("An experiment lacks a group: a mixed model runs in the {place}’s place and keeps its other values.")),
        Gap::Complete => Some(format!("An experiment lacks a group, so only the experiments with every group are tested. With the Statistics kit in R, a mixed model runs in the {place}’s place and keeps its other values.")),
        Gap::Unsure => Some(format!("An experiment lacks a group: with the Statistics kit in R, a mixed model runs in the {place}’s place and keeps its other values; without it, only the experiments with every group are tested.")),
    });
    reasons.push(match compare_as {
        CompareAs::Ratios => format!(
            "As ratios: the values are compared as doublings (log2), and the answer is said as “times {control}”."
        ),
        CompareAs::Differences => {
            "As measured: the answer is said as how much higher or lower a group is.".to_string()
        }
    });
    let whom = if every {
        "every pair".to_string()
    } else if chosen {
        "the chosen pairs".to_string()
    } else {
        format!("each group with {control}")
    };
    let mut fit = Vec::new();
    let mut misfit = Vec::new();
    if k == 2 {
        if matched {
            fit.push(Offer {
                test: Some(GroupTest::Wilcoxon),
                correction: None,
                title: "Wilcoxon’s signed-rank test".into(),
                detail: format!(
                    "Uses only the signs and the order of the differences inside each experiment. It sees less: with {} the smallest p it can give is {}.",
                    plural(rows, "experiment", "experiments"),
                    p_value((2.0f64).powi(1 - rows as i32).min(1.0))
                ),
            });
        } else {
            fit.push(Offer {
                test: Some(GroupTest::Student),
                correction: None,
                title: "Student’s t-test".into(),
                detail: "Assumes the two groups spread alike. For groups measured the same way whose spreads are alike.".into(),
            });
            fit.push(Offer {
                test: Some(GroupTest::MannWhitney),
                correction: None,
                title: "The Mann–Whitney test".into(),
                detail: format!(
                    "Uses only the order of the values. For values with a few far from the rest. It sees less: with {} against {} the smallest p it can give is {}.",
                    sizes.0,
                    sizes.1,
                    p_value(mann_whitney_smallest(sizes.0, sizes.1))
                ),
            });
        }
        misfit.push(Offer {
            test: None,
            correction: None,
            title: "ANOVA, Kruskal–Wallis, Friedman’s test".into(),
            detail: "For three groups or more; this table has two.".into(),
        });
    } else {
        if matched {
            fit.push(Offer {
                test: Some(GroupTest::Friedman),
                correction: None,
                title: format!("Friedman’s test, then {whom} by the ranks inside each experiment"),
                detail: format!(
                    "Uses only the order of the values inside each experiment. For values with a few far from the rest. It sees less: with {} the smallest p it can give a comparison is {}.",
                    plural(rows, "experiment", "experiments"),
                    format_small(friedman_smallest(rows, k, m))
                ),
            });
            fit.push(Offer {
                test: Some(GroupTest::Anova),
                correction: None,
                title: format!(
                    "One-way ANOVA, then {}, without the experiments",
                    if every {
                        "Tukey’s test"
                    } else if chosen {
                        "the chosen pairs"
                    } else {
                        "Dunnett’s test"
                    }
                ),
                detail: format!(
                    "Treats the {values} values as {values} separate samples. A high day and a low day then count as noise, and real differences are harder to see."
                ),
            });
        } else {
            fit.push(Offer {
                test: Some(GroupTest::WelchAnova),
                correction: None,
                title: format!(
                    "Welch’s ANOVA, then {}",
                    if every {
                        "the Games–Howell test"
                    } else {
                        "Dunnett’s T3 test"
                    }
                ),
                detail: "Does not assume the groups spread alike. For groups whose spreads differ."
                    .into(),
            });
            fit.push(Offer {
                test: Some(GroupTest::Kruskal),
                correction: None,
                title: format!("The Kruskal–Wallis test, then {whom} by Dunn’s test"),
                detail: "Uses only the order of the values. For values with a few far from the rest. It sees less with few values in a group.".into(),
            });
        }
        misfit.push(Offer {
            test: None,
            correction: None,
            title: "Welch’s t-test, the paired t-test, Mann–Whitney".into(),
            detail: format!("For two groups; this table has {}.", number_word(k)),
        });
        if chosen && pairs > 1 {
            fit.push(Offer {
                test: None,
                correction: Some("bonferroni"),
                title: format!("{first}, then the chosen pairs with Bonferroni’s adjustment"),
                detail: "Each p multiplied by the number of pairs. Simpler to say than Holm’s, and never finds more.".into(),
            });
            fit.push(Offer {
                test: None,
                correction: Some("sidak"),
                title: format!("{first}, then the chosen pairs with Šidák’s adjustment"),
                detail: "A little less strict than Bonferroni’s when the pairs share no group; Holm’s finds at least as much.".into(),
            });
        }
        if chosen {
            misfit.push(Offer {
                test: None,
                correction: None,
                title: "Dunnett’s test".into(),
                detail: format!(
                    "For each group with one control; you chose pairs. Pick Each group with {control} above to use it."
                ),
            });
        }
        misfit.push(if every {
            Offer {
                test: None,
                correction: None,
                title: "Dunnett’s test".into(),
                detail: format!(
                    "For each group with one control; you asked for every pair. Pick Each group with {control} above to use it."
                ),
            }
        } else {
            Offer {
                test: None,
                correction: None,
                title: "Tukey’s test (Tukey–Kramer when the groups differ in size)".into(),
                detail: if chosen {
                    "For every pair with every other; you chose pairs. Pick Every pair above to use it.".to_string()
                } else {
                    format!(
                        "For every pair with every other; you asked for each group with {control}. Pick Every pair above to use it."
                    )
                },
            }
        });
        if !matched {
            misfit.push(Offer {
                test: None,
                correction: None,
                title: "Friedman’s test".into(),
                detail: "For one experiment in each row, with every group in it; here each row is a separate sample.".into(),
            });
        }
    }
    // The mixed model (phase 2, Q1148, Q1152): nlme's, from the Statistics
    // kit.
    if wells {
        fit.push(Offer {
            test: Some(GroupTest::Mixed),
            correction: None,
            title: "Every well, with each experiment’s culture as a grouping (a mixed model)".into(),
            detail: "Keeps every well and lets each experiment’s culture have its own level. The same answer as averaging when every experiment has as many wells in each group. Worked out with nlme, from the Statistics kit.".into(),
        });
    } else if matched && gap != Gap::None {
        fit.push(Offer {
            test: Some(GroupTest::Mixed),
            correction: None,
            title: "Every value with the experiment as a grouping (a mixed model)".into(),
            detail: "For an experiment that lacks a group: it keeps every value. Sandhill uses it by itself when the Statistics kit is in R; without the kit, only the experiments with every group are tested.".into(),
        });
    } else if matched {
        misfit.push(Offer {
            test: None,
            correction: None,
            title: "Every value with the experiment as a grouping (a mixed model)".into(),
            detail: "For when an experiment lacks a group; here every experiment has every group, so it would give the same answer as the suggested test.".into(),
        });
    }
    Choices {
        suggested,
        reasons,
        fit,
        misfit,
    }
}

/// The choices of several measures of which some have a gap and are tested
/// another way: `whole` and `gapped`, each with its choices. A test that is
/// not the same for both is named for each.
pub fn choices_together(whole: (&[String], Choices), gapped: (&[String], Choices)) -> Choices {
    let ((whole, of_whole), (gapped, mut of_gapped)) = (whole, gapped);
    let both = |a: &str, b: &str| format!("{}: {a}; {}: {}", list(whole), list(gapped), small(b));
    for offer in &mut of_gapped.fit {
        let same = |o: &&Offer| o.test == offer.test && o.correction == offer.correction;
        if let Some(o) = of_whole.fit.iter().find(same)
            && o.title != offer.title
        {
            offer.title = both(&o.title, &offer.title);
        }
    }
    let mut reasons = of_whole.reasons;
    let more = of_gapped.reasons.into_iter();
    reasons.extend(
        more.filter(|r| r.starts_with("An experiment lacks a group"))
            .map(|r| format!("{}: {}", list(gapped), small(&r))),
    );
    Choices {
        suggested: both(&of_whole.suggested, &of_gapped.suggested),
        reasons,
        ..of_gapped
    }
}

/// A phrase begun with a small letter inside another; a name in capitals
/// (ANOVA) stays.
fn small(s: &str) -> String {
    let mut letters = s.chars();
    match (letters.next(), letters.next()) {
        (Some(a), Some(b)) if !b.is_uppercase() => {
            a.to_lowercase().collect::<String>() + &s[a.len_utf8()..]
        }
        _ => s.to_string(),
    }
}

/// A small p for the words: one significant digit below 0.01 (0.003).
fn format_small(p: f64) -> String {
    if (0.0001..0.01).contains(&p) {
        let digits = (-p.log10()).ceil() as usize;
        format!("{p:.digits$}")
    } else {
        p_value(p)
    }
}

/// How Sandhill chose, in Change…'s notes, for what is compared there now.
pub fn how_chosen(k: usize, one_row: OneRowIs, compare: CompareWith, control: &str) -> String {
    let whom = match compare {
        CompareWith::Control => {
            format!("which group the others are compared with ({control})")
        }
        CompareWith::EveryPair => "what is compared (every pair)".into(),
        CompareWith::Pairs => "what is compared (the pairs you choose)".into(),
    };
    format!(
        "From four facts in What we know: how many groups ({k}), what one row is ({}), {whom}, and whether differences or ratios are asked for.",
        match one_row {
            OneRowIs::Experiment => "one experiment",
            OneRowIs::Sample => "a separate sample",
            OneRowIs::Repeat => "repeats of one sample",
            OneRowIs::Well => "wells of experiments",
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sentences_numbers_stay_with_their_signs() {
        for (said, shown) in [
            (
                "R1881 is 24.4 ng/mL above Vehicle (95% interval 17.9 to 30.9, p < 0.0001).",
                "R1881 is 24.4 ng/mL above Vehicle (95%_interval 17.9 to 30.9, p_<_0.0001).",
            ),
            (
                "Among the 3 groups: F(2, 8) = 54.6, p = 0.01.",
                "Among the 3 groups: F(2, 8)_=_54.6, p_=_0.01.",
            ),
            ("p > 0.99", "p_>_0.99"),
            ("", ""),
        ] {
            assert_eq!(sentence(said), shown.replace('_', "\u{a0}"));
        }
    }

    #[test]
    fn numbers_and_p_values_are_written_as_the_guides_write_them() {
        assert_eq!(num(24.43), "24.4");
        assert_eq!(num(-0.7), "−0.7");
        assert_eq!(num(-0.712), "−0.712");
        assert_eq!(num(0.4612), "0.461");
        assert_eq!(num(1250.0), "1,250");
        assert_eq!(num(7.0), "7");
        assert_eq!(p_value(0.07699), "0.08");
        assert_eq!(p_value(1.585e-5), "< 0.0001");
        assert_eq!(p_value(0.0031), "0.003");
        assert_eq!(p_words(0.0004), "p = 0.0004");
        assert_eq!(number_word(3), "three");
        assert_eq!(number_word(12), "12");
        assert_eq!(span(&["Exp 1".into(), "Exp 5".into()]), "Exp 1 and Exp 5");
    }

    #[test]
    fn friedmans_smallest_p_with_five_experiments_is_0_003() {
        // Q1103: three groups, five experiments, two comparisons with Holm's.
        assert_eq!(format_small(friedman_smallest(5, 3, 2)), "0.003");
        assert!((mann_whitney_smallest(3, 3) - 0.1).abs() < 1e-12);
    }

    #[test]
    fn marked_cells_say_what_to_do() {
        let at = "Exp 2, Vehicle";
        let limit = Mark::Reason(Reason::Limit {
            bound: Bound::Below,
            value: 0.5,
        });
        assert_eq!(
            mark_note(at, "<0.5", &limit),
            "Exp 2, Vehicle: “<0.5” is not a number. It may mean below what the kit can measure. Type the value to use, or Leave Out… with the reason."
        );
        let date = Mark::Reason(Reason::Date {
            day: Some(10),
            month: Some(3),
        });
        assert_eq!(
            mark_note("Exp 4, R1881 + Enza", "10-Mar", &date),
            "Exp 4, R1881 + Enza: Excel turned this into a date (10 March). If it was 10.3, type 10.3."
        );
        let two = Mark::Reason(Reason::SeveralNumbers(vec![30.2, 29.8]));
        assert_eq!(
            mark_note("Exp 5, R1881", "30.2 / 29.8", &two),
            "Exp 5, R1881: two numbers in one cell (30.2 and 29.8). If they are repeats of one sample, type their mean; if they are two experiments, give each a row."
        );
    }
}
