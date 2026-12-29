//! Counts (phase 4, `p4-counts-table`, Q1197–Q1199): how many fell in each
//! box, the rows named in the first column (KRAS wild-type, KRAS mutant),
//! the columns over the counts (Responded, Did not respond); or, picked,
//! one row a person with a word in each of two columns, counted by the
//! engine.
//!
//! What each count is is always asked, its guess waiting (Q1197): counts
//! of cells, fields or wells from a few samples are not tested as counts,
//! and a table of each sample's share is made for Groups side by side
//! instead ([`shares`]).

use sandhill_proto::{
    CompareAs, CompareFigure, CompareSpec, CompareWith, CountIs, CountsFacts, CountsLayout,
    CountsSpec, Known, MeasureFacts, OneRowIs, QuickFrom,
};

use super::grid::Grid;
use super::guess;
use super::spec::{Waiting, stem};

/// The table's layout, as read: the grid's rows and columns (from 0)
/// that hold the counts; or, one row a person, the two columns of words.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub layout: CountsLayout,
    pub rows: Vec<usize>,
    pub cols: Vec<usize>,
}

fn whole(text: &str) -> Option<f64> {
    let v = text.trim().parse::<f64>().ok()?;
    (v.is_finite() && v >= 0.0 && v.fract() == 0.0).then_some(v)
}

/// Whether a name is a sample's ("Exp 1", "Sample A", "PDO 3", "S1"): it
/// ends in a number or a single letter. "Stage II" is not.
pub fn sample_like(name: &str) -> bool {
    let n = name.trim();
    let last = n.rsplit([' ', '_', '-']).next().unwrap_or(n);
    let digits_end = n.chars().last().is_some_and(|c| c.is_ascii_digit());
    digits_end || (last.chars().count() == 1 && n.contains([' ', '_', '-']))
}

fn named_rows(grid: &Grid) -> Vec<usize> {
    (0..grid.rows())
        .filter(|&r| {
            !grid.names[r].trim().is_empty()
                || grid.cells[r].iter().any(|c| !c.text.trim().is_empty())
        })
        .collect()
}

/// The columns holding anything (a new grid's "Group 3" with nothing
/// under it is not one).
fn named_cols(grid: &Grid, rows: &[usize]) -> Vec<usize> {
    (0..grid.cols())
        .filter(|&c| {
            rows.iter()
                .any(|&r| !grid.cells[r][c].text.trim().is_empty())
        })
        .collect()
}

/// Words that name an outcome over a column (Responded, Did not, Yes,
/// Alive): a counts table's columns.
const OUTCOME_WORDS: [&str; 24] = [
    "yes",
    "no",
    "responded",
    "respond",
    "response",
    "responders",
    "responder",
    "positive",
    "negative",
    "alive",
    "dead",
    "died",
    "present",
    "absent",
    "relapsed",
    "remission",
    "cured",
    "improved",
    "worse",
    "success",
    "failure",
    "survived",
    "not",
    "none",
];

/// What the numbers of a table shaped for counts are, guessed (Q1212):
/// measurements when its columns are named like groups with a control
/// (siCtrl, Vehicle) and none like an outcome; counts otherwise.
pub fn guess_numbers(grid: &Grid) -> sandhill_proto::NumbersAre {
    let rows = named_rows(grid);
    let heads: Vec<String> = named_cols(grid, &rows)
        .into_iter()
        .map(|c| grid.groups[c].trim().to_string())
        .collect();
    let outcome = heads.iter().any(|h| {
        h.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| OUTCOME_WORDS.contains(&w))
    });
    if !outcome && heads.iter().any(|h| super::guess::says_control(h)) {
        sandhill_proto::NumbersAre::Measurements
    } else {
        sandhill_proto::NumbersAre::Counts
    }
}

/// The table read as counts, if it is one. Picked: any table with names
/// over its columns and rows (one row a person when two columns hold
/// words). Read from the table alone: 2 to 10 rows named in words, not
/// as samples, 2 to 6 columns, every box a whole number of 0 or more.
pub fn shape(grid: &Grid, picked: bool) -> Option<Shape> {
    let rows = named_rows(grid);
    let cols = named_cols(grid, &rows);
    if rows.len() < 2 || cols.is_empty() {
        return None;
    }
    let words_col = |c: usize| {
        rows.iter().any(|&r| {
            grid.cells[r][c].number().is_none() && !grid.cells[r][c].text.trim().is_empty()
        })
    };
    if picked {
        let word_cols: Vec<usize> = cols.iter().copied().filter(|&c| words_col(c)).collect();
        if word_cols.len() >= 2 && cols.iter().all(|&c| words_col(c)) {
            return Some(Shape {
                layout: CountsLayout::People,
                rows,
                cols: word_cols[..2].to_vec(),
            });
        }
        return (cols.len() >= 2).then_some(Shape {
            layout: CountsLayout::Counts,
            rows,
            cols,
        });
    }
    let names: Vec<String> = rows
        .iter()
        .map(|&r| grid.names[r].trim().to_string())
        .collect();
    let mut distinct = names.clone();
    distinct.sort();
    distinct.dedup();
    let all_whole = rows.iter().all(|&r| {
        cols.iter()
            .all(|&c| whole(&grid.cells[r][c].text).is_some())
    });
    let words = names
        .iter()
        .all(|n| !n.is_empty() && n.parse::<f64>().is_err() && !sample_like(n));
    let heads = cols
        .iter()
        .all(|&c| !grid.groups[c].trim().is_empty() && !sample_like(&grid.groups[c]));
    (all_whole
        && words
        && heads
        && distinct.len() == names.len()
        && (2..=10).contains(&rows.len())
        && (2..=6).contains(&cols.len())
        && guess::one_row(&names) == OneRowIs::Sample)
        .then_some(Shape {
            layout: CountsLayout::Counts,
            rows,
            cols,
        })
}

/// The rows' and columns' names as the test sees them.
pub fn names(grid: &Grid, shape: &Shape) -> (Vec<String>, Vec<String>) {
    match shape.layout {
        CountsLayout::Counts => (
            shape
                .rows
                .iter()
                .map(|&r| grid.names[r].trim().to_string())
                .collect(),
            shape
                .cols
                .iter()
                .map(|&c| grid.groups[c].trim().to_string())
                .collect(),
        ),
        CountsLayout::People => {
            let distinct = |c: usize| {
                let mut out: Vec<String> = Vec::new();
                for &r in &shape.rows {
                    let t = grid.cells[r][c].text.trim().to_string();
                    if !t.is_empty() && !out.contains(&t) {
                        out.push(t);
                    }
                }
                out
            };
            (distinct(shape.cols[0]), distinct(shape.cols[1]))
        }
    }
}

/// The counts, row by row (one row a person: counted here).
pub fn table(grid: &Grid, shape: &Shape) -> Vec<Vec<f64>> {
    let (rows, cols) = names(grid, shape);
    match shape.layout {
        CountsLayout::Counts => shape
            .rows
            .iter()
            .map(|&r| {
                shape
                    .cols
                    .iter()
                    .map(|&c| whole(&grid.cells[r][c].text).unwrap_or(0.0))
                    .collect()
            })
            .collect(),
        CountsLayout::People => rows
            .iter()
            .map(|row| {
                cols.iter()
                    .map(|col| {
                        shape
                            .rows
                            .iter()
                            .filter(|&&r| {
                                grid.cells[r][shape.cols[0]].text.trim() == row
                                    && grid.cells[r][shape.cols[1]].text.trim() == col
                            })
                            .count() as f64
                    })
                    .collect()
            })
            .collect(),
    }
}

/// Words a column's heading holds when cells or fields were counted.
const CELL_WORDS: [&str; 9] = [
    "cell", "cells", "field", "fields", "nuclei", "well", "wells", "foci", "spots",
];

/// What each count is, guessed: cells when a heading says so or the
/// counts run to hundreds; else a separate person or sample.
pub fn guess_each(grid: &Grid, shape: &Shape) -> CountIs {
    let total: f64 = table(grid, shape).iter().flatten().sum();
    let said = shape.cols.iter().any(|&c| {
        grid.groups[c]
            .to_lowercase()
            .split(|ch: char| !ch.is_alphanumeric())
            .any(|w| CELL_WORDS.contains(&w))
    });
    if said || total >= 200.0 {
        CountIs::Cells
    } else {
        CountIs::Person
    }
}

/// Names that say a row is the one the others are compared with, beyond
/// the groups' (Vehicle, Control, WT…): wild-type, placebo, normal.
pub fn says_control(name: &str) -> bool {
    let lower = name.to_lowercase();
    guess::says_control(name)
        || [
            "wild-type",
            "wild type",
            "wildtype",
            "placebo",
            "normal",
            "untreated",
            "negative",
        ]
        .iter()
        .any(|w| lower.split([' ', '(', ',']).any(|part| part == *w) || lower.contains(w))
}

/// The row the others are compared with: the first, unless a later
/// one's name says it is the control.
pub fn guess_control(rows: &[String]) -> Option<String> {
    let first = rows.first()?;
    if says_control(first) {
        return Some(first.clone());
    }
    Some(
        rows.iter()
            .find(|r| says_control(r))
            .unwrap_or(first)
            .clone(),
    )
}

/// The rows' thing: the top-left cell, else the first word every row's
/// name shares ("KRAS"), else none.
pub fn rows_name(grid: &Grid, rows: &[String]) -> String {
    let head = grid.names_head.trim();
    if !head.is_empty() {
        return head.to_string();
    }
    let first: Vec<&str> = rows
        .iter()
        .map(|r| r.split(' ').next().unwrap_or(""))
        .collect();
    if rows.len() > 1
        && rows.iter().all(|r| r.contains(' '))
        && first.iter().all(|f| *f == first[0])
    {
        first[0].to_string()
    } else {
        String::new()
    }
}

/// Whether the rows are in an order: named Stage, Grade or Dose, or
/// numbered I, II, III or 1, 2, 3 after a shared word.
pub fn ordered(rows: &[String], rows_name: &str) -> bool {
    let thing = rows_name.to_lowercase();
    if [
        "stage", "grade", "dose", "level", "score", "age", "tertile", "quartile",
    ]
    .iter()
    .any(|w| thing.contains(w))
    {
        return true;
    }
    let roman = |s: &str| match s {
        "I" => Some(1),
        "II" => Some(2),
        "III" => Some(3),
        "IV" => Some(4),
        "V" => Some(5),
        _ => s.parse::<i32>().ok(),
    };
    let ranks: Option<Vec<i32>> = rows
        .iter()
        .map(|r| r.rsplit(' ').next().and_then(roman))
        .collect();
    ranks.is_some_and(|k| k.len() >= 3 && k.windows(2).all(|w| w[0] < w[1]))
}

/// What we know for a table of counts, after a change. True when the
/// facts changed.
pub fn follow(facts: &mut MeasureFacts, grid: &Grid) -> bool {
    let was = facts.clone();
    let mut c = facts.counts.clone().unwrap_or_default();
    let Some(shape) = shape(grid, c.picked) else {
        return false;
    };
    let (rows, _) = names(grid, &shape);
    if c.each_is.as_ref().is_none_or(|k| k.from != QuickFrom::Told) {
        c.each_is = Some(Known {
            value: guess_each(grid, &shape),
            from: QuickFrom::Suggested,
        });
    }
    c.rows_name = rows_name(grid, &rows);
    if !c.ordered || c.test.is_none() {
        c.ordered = ordered(&rows, &c.rows_name);
    }
    if facts.groups.value != rows {
        facts.groups = Known::found(rows);
    }
    facts.row_names = true;
    facts.one_row_is = Some(Known::found(OneRowIs::Sample));
    facts.two_way = None;
    facts.several = None;
    facts.xy = None;
    facts.survival = None;
    facts.counts = Some(c);
    *facts != was
}

/// What each count is, as said (None while only guessed).
pub fn each_is(facts: &MeasureFacts) -> Option<CountIs> {
    facts
        .counts
        .as_ref()?
        .each_is
        .as_ref()
        .filter(|k| k.from == QuickFrom::Told)
        .map(|k| k.value)
}

pub fn waiting(facts: &MeasureFacts, grid: &Grid) -> Option<Waiting> {
    let c = facts.counts.as_ref()?;
    let Some(shape) = shape(grid, c.picked) else {
        return Some(Waiting::Empty);
    };
    let (rows, cols) = names(grid, &shape);
    if shape.layout == CountsLayout::Counts {
        for &r in &shape.rows {
            for &col in &shape.cols {
                let text = grid.cells[r][col].text.trim();
                if whole(text).is_none() {
                    return Some(Waiting::NotCount(
                        grid.names[r].trim().to_string(),
                        grid.groups[col].trim().to_string(),
                        text.to_string(),
                    ));
                }
            }
        }
    }
    if rows.len() < 2 || cols.len() < 2 {
        return Some(Waiting::OneGroup);
    }
    for (name, counts) in rows.iter().zip(table(grid, &shape)) {
        if counts.iter().sum::<f64>() == 0.0 {
            return Some(Waiting::Few(name.clone()));
        }
    }
    match each_is(facts) {
        None => Some(Waiting::EachCount),
        Some(CountIs::Cells) => Some(Waiting::Cells),
        Some(CountIs::Person) => None,
    }
}

/// What was counted, plural and one: the Values fact ("Organoid lines"),
/// else samples.
pub fn count_words(facts: &MeasureFacts) -> (String, String) {
    match facts
        .values_name
        .as_ref()
        .map(|v| v.value.trim().to_lowercase())
    {
        Some(v) if !v.is_empty() => {
            let one = v.strip_suffix('s').unwrap_or(&v).to_string();
            (v, one)
        }
        _ => ("samples".into(), "sample".into()),
    }
}

/// The columns' thing for the words: the table's name ("cetuximab") when
/// it is not New Table…'s own ("table-2").
pub fn columns_name(file: &str) -> String {
    let s = stem(file);
    let own = s
        .strip_prefix("table-")
        .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
    if own || s == "table" {
        return String::new();
    }
    let mut chars = s.chars();
    chars.next().map_or(String::new(), |f| {
        format!(
            "{}{}",
            f.to_uppercase(),
            chars.as_str().replace(['-', '_'], " ")
        )
    })
}

/// The Guide header's words: "2 by 2, 30 organoid lines".
pub fn header(grid: &Grid, facts: &MeasureFacts) -> String {
    let Some(c) = facts.counts.as_ref() else {
        return String::new();
    };
    let Some(shape) = shape(grid, c.picked) else {
        return String::new();
    };
    let (rows, cols) = names(grid, &shape);
    let total: f64 = table(grid, &shape).iter().flatten().sum();
    let (many, _) = count_words(facts);
    let many = if each_is(facts) == Some(CountIs::Cells) {
        "counted".to_string()
    } else {
        many
    };
    format!(
        "{} by {}, {} {many}",
        rows.len(),
        cols.len(),
        super::words::num(total)
    )
}

/// The figure's name under it: "Responded by KRAS".
pub fn figure_label(facts: &MeasureFacts, grid: &Grid) -> String {
    let Some(c) = facts.counts.as_ref() else {
        return "Counts".into();
    };
    let first = shape(grid, c.picked)
        .map(|s| names(grid, &s).1)
        .and_then(|cols| cols.first().cloned())
        .unwrap_or_else(|| "Counts".into());
    // "Responded by stage", "Responded by KRAS".
    let name = &c.rows_name;
    let keep = name.chars().nth(1).is_some_and(char::is_uppercase);
    if name.is_empty() {
        format!("{first} by row")
    } else if keep {
        format!("{first} by {name}")
    } else {
        format!("{first} by {}", name.to_lowercase())
    }
}

/// The request Test the Counts sends, once nothing waits.
pub fn compare_spec(
    file: &str,
    facts: &MeasureFacts,
    grid: &Grid,
    sandhill: &str,
) -> Option<CompareSpec> {
    let c = facts.counts.as_ref()?;
    if waiting(facts, grid).is_some() {
        return None;
    }
    let shape = shape(grid, c.picked)?;
    let (rows, cols) = names(grid, &shape);
    let (count_word, count_word_one) = count_words(facts);
    // The table's name names the columns' thing unless it names the rows'
    // ("stages" for a table of stages).
    let columns = Some(columns_name(file))
        .filter(|n| {
            let n = n.to_lowercase();
            let r = c.rows_name.to_lowercase();
            r.is_empty() || (n != r && n != super::words::lower_plural(&r))
        })
        .unwrap_or_default();
    let stem = stem(file);
    Some(CompareSpec {
        table: file.to_string(),
        groups: rows.clone(),
        row_names: true,
        one_row_is: OneRowIs::Sample,
        compare: CompareWith::Control,
        control: None,
        pairs: Vec::new(),
        correction: None,
        compare_as: CompareAs::Differences,
        test: None,
        left_out: Vec::new(),
        values_name: None,
        unit: None,
        options: facts.options.clone(),
        output: None,
        figure: Some(CompareFigure {
            file: format!("results/figures/{stem}-counts.png"),
            format: "png".into(),
            width: 4.0,
            height: 3.8,
            grows: false,
            dpi: 200,
            label: figure_label(facts, grid),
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
        survival: None,
        counts: Some(CountsSpec {
            layout: shape.layout,
            rows: rows.clone(),
            columns: cols.clone(),
            row_column: (shape.layout == CountsLayout::People)
                .then(|| grid.file_column(shape.cols[0] + 1)),
            column_column: (shape.layout == CountsLayout::People)
                .then(|| grid.file_column(shape.cols[1] + 1)),
            each_is: Some(CountIs::Person),
            control: super::spec::control(facts, &rows),
            test: c.test,
            three: c.three.clone(),
            ordered: c.ordered,
            rows_name: (!c.rows_name.is_empty()).then(|| c.rows_name.clone()),
            rows_plural: (!c.rows_name.is_empty())
                .then(|| super::words::lower_plural(&c.rows_name)),
            // "stage" for the words; a name in capitals (KRAS) stays a row.
            rows_word: (!c.rows_name.is_empty()
                && !c.rows_name.chars().nth(1).is_some_and(char::is_uppercase))
            .then(|| c.rows_name.to_lowercase()),
            columns_name: (!columns.is_empty()).then_some(columns),
            columns_plural: None,
            count_word: Some(count_word),
            count_word_one: Some(count_word_one),
            outcome: cols.first().map(|f| in_sentence(f)),
        }),
        as_groups: None,
    })
}

/// A name in a sentence: its first letter lowered when the rest is plain
/// lower-case words ("Responded" → "responded"), else as written ("Ki67+
/// cells", "KRAS mutant").
pub fn in_sentence(name: &str) -> String {
    let mut c = name.chars();
    let Some(first) = c.next() else {
        return String::new();
    };
    let rest = c.as_str();
    if rest
        .chars()
        .all(|ch| ch.is_lowercase() || ch == ' ' || ch == '-' || ch == '’' || ch == '\'')
    {
        first.to_lowercase().collect::<String>() + rest
    } else {
        name.to_string()
    }
}

/// What counts of three rows or more compare: only two rows are said one
/// against the other, so no row of these is the control.
pub fn compared(facts: &CountsFacts, rows: usize) -> Option<String> {
    let name = &facts.rows_name;
    // A name in capitals (KRAS) stays a row, as in the result's words.
    let plural = if name.is_empty() || name.chars().nth(1).is_some_and(char::is_uppercase) {
        "rows".to_string()
    } else {
        super::words::lower_plural(name)
    };
    (rows > 2).then(|| match facts.three.as_deref() {
        Some("all") => format!("The {rows} {plural} together, by one test"),
        _ => format!("Every pair of {plural}"),
    })
}

/// Counts picked in New Table… or the layout cards.
pub fn picked() -> CountsFacts {
    CountsFacts {
        picked: true,
        ..CountsFacts::default()
    }
}

/// A sample's group, from its name: "Ctrl" for "Ctrl 2", "siKD" for
/// "siKD_3"; None when the name does not end in a number or a letter.
fn group_of(name: &str) -> Option<String> {
    let n = name.trim();
    if !sample_like(n) {
        return None;
    }
    let cut = n.trim_end_matches(|c: char| c.is_ascii_digit());
    let cut = if cut.len() == n.len() {
        // A single letter after a space: "Ctrl A".
        n.rsplit_once([' ', '_', '-']).map_or(n, |(head, _)| head)
    } else {
        cut
    };
    let g = cut.trim_end_matches([' ', '_', '-', '#']).trim();
    (!g.is_empty()).then(|| g.to_string())
}

/// Cells, fields or wells counted in a few samples (Q1197): each sample's
/// share of the first column, in per cent, as a table for Groups side by
/// side (a column for each group, a row for each sample), and its values'
/// name. None when the rows are not each a sample of a group with at
/// least two samples each.
pub fn shares(grid: &Grid, facts: &MeasureFacts) -> Option<(Grid, String)> {
    let c = facts.counts.as_ref()?;
    let shape = shape(grid, c.picked)?;
    if shape.layout != CountsLayout::Counts {
        return None;
    }
    let (rows, cols) = names(grid, &shape);
    let counts = table(grid, &shape);
    let mut groups: Vec<(String, Vec<f64>)> = Vec::new();
    for (name, row) in rows.iter().zip(&counts) {
        let g = group_of(name)?;
        let total: f64 = row.iter().sum();
        if total == 0.0 {
            return None;
        }
        let share = 100.0 * row[0] / total;
        match groups.iter_mut().find(|(n, _)| *n == g) {
            Some((_, v)) => v.push(share),
            None => groups.push((g, vec![share])),
        }
    }
    if groups.len() < 2 || groups.iter().any(|(_, v)| v.len() < 2) {
        return None;
    }
    let most = groups.iter().map(|(_, v)| v.len()).max().unwrap_or(0);
    let mut out = Grid::new(groups.len(), most);
    out.names_head = String::new();
    out.groups = groups.iter().map(|(n, _)| n.clone()).collect();
    for r in 0..most {
        out.names[r] = String::new();
        for (j, (_, v)) in groups.iter().enumerate() {
            if let Some(x) = v.get(r) {
                out.cells[r][j].text = format!("{:.1}", x);
            }
        }
    }
    Some((out, cols[0].clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(text: &str) -> Grid {
        let mut g = Grid::new(3, 5);
        g.paste(text);
        g
    }

    #[test]
    fn a_two_by_two_is_read_and_what_each_count_is_waits() {
        let g = grid("\tResponded\tDid not respond\nKRAS wild-type\t11\t5\nKRAS mutant\t2\t12\n");
        let s = shape(&g, false).expect("counts");
        assert_eq!(s.cols.len(), 2);
        let mut f = MeasureFacts::new(Vec::new(), true, true);
        assert!(super::super::spec::follow(&mut f, &Grid::new(0, 0), &g));
        let c = f.counts.as_ref().unwrap();
        assert_eq!(c.rows_name, "KRAS");
        assert_eq!(c.control.as_ref().unwrap().value, "KRAS wild-type");
        assert_eq!(c.each_is.as_ref().unwrap().value, CountIs::Person);
        assert_eq!(waiting(&f, &g), Some(Waiting::EachCount));
        f.counts.as_mut().unwrap().each_is = Some(Known::told(CountIs::Person));
        let spec = compare_spec("tables/cetuximab.tsv", &f, &g, "0.1.0").unwrap();
        let ct = spec.counts.unwrap();
        assert_eq!(ct.columns_name.as_deref(), Some("Cetuximab"));
        assert_eq!(ct.outcome.as_deref(), Some("responded"));
        assert_eq!(ct.control.as_deref(), Some("KRAS wild-type"));
    }

    #[test]
    fn groups_and_samples_are_not_taken_for_counts() {
        assert!(
            shape(
                &grid("\tVehicle\tR1881\nExp 1\t5\t39\nExp 2\t2\t17\nExp 3\t3\t30\n"),
                false
            )
            .is_none()
        );
        assert!(
            shape(
                &grid("\tCtrl\tsiKD\nMouse A\t5\t39\nMouse B\t2\t17\n"),
                false
            )
            .is_none()
        );
        assert!(
            shape(
                &grid("\tVehicle\tR1881\nLNCaP\t5.2\t39.1\nVCaP\t2.3\t17.8\n"),
                false
            )
            .is_none()
        );
        assert!(ordered(
            &["Stage II".into(), "Stage III".into(), "Stage IV".into()],
            ""
        ));
    }

    #[test]
    fn cells_from_a_few_samples_become_each_samples_share() {
        let g = grid(
            "\tKi67+ cells\tKi67− cells\nCtrl 1\t120\t380\nCtrl 2\t90\t410\nsiKD 1\t40\t460\nsiKD 2\t55\t445\n",
        );
        let mut f = MeasureFacts::new(Vec::new(), true, true);
        f.counts = Some(picked());
        assert!(follow(&mut f, &g));
        assert_eq!(
            f.counts.as_ref().unwrap().each_is.as_ref().unwrap().value,
            CountIs::Cells
        );
        f.counts.as_mut().unwrap().each_is = Some(Known::told(CountIs::Cells));
        assert_eq!(waiting(&f, &g), Some(Waiting::Cells));
        let (out, first) = shares(&g, &f).expect("a table of shares");
        assert_eq!(first, "Ki67+ cells");
        assert_eq!(out.groups, vec!["Ctrl".to_string(), "siKD".into()]);
        assert_eq!(out.cells[0][0].text, "24.0");
        assert_eq!(out.cells[1][1].text, "11.0");
    }
}
