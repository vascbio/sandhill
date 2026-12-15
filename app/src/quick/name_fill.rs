//! Fill from Names… (Juanjose, 2026-12-14, Q1360 B): the part of the
//! sample names that differs between them, proposed as rows of "names
//! containing TEXT → level LEVEL", and what Apply does with the rows as
//! edited. Nothing here changes the card: the panel shows the outcome and
//! Apply makes one edit of it.

/// What separates the parts of a name.
const SEPARATORS: [char; 4] = ['_', '-', '.', ' '];

/// One row of a proposal: names containing `text` get `level`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub text: String,
    pub level: String,
}

/// A part of the names that splits the samples into groups, as rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub rows: Vec<Row>,
}

impl Part {
    /// Its levels, for its button: "untrt, dex".
    pub fn label(&self) -> String {
        let shown: Vec<&str> = self.rows.iter().take(3).map(|r| r.level.as_str()).collect();
        let more = if self.rows.len() > 3 { ", …" } else { "" };
        format!("{}{more}", shown.join(", "))
    }
}

/// The parts of `names` that split them into groups, first found first:
/// each part between separators that every name has, else the first
/// character after what all names start with. A part is useful when it
/// makes at least two groups and no more than half as many groups as
/// samples; its texts are lengthened from the part until each matches
/// exactly the names of its group ("1" in mfM11 and mfM21 becomes "M1").
pub fn propose(names: &[&str]) -> Vec<Part> {
    if names.len() < 2 {
        return Vec::new();
    }
    let parts = by_separators(names);
    if !parts.is_empty() {
        return parts;
    }
    by_first_difference(names).into_iter().collect()
}

/// Whether `distinct` groups of `n` samples are worth proposing.
fn useful(distinct: usize, n: usize) -> bool {
    distinct >= 2 && distinct * 2 <= n
}

/// The values of each name in first-seen order, and each name's value.
fn groups<'a>(values: &[&'a str]) -> Vec<&'a str> {
    let mut seen: Vec<&str> = Vec::new();
    for v in values {
        if !seen.contains(v) {
            seen.push(v);
        }
    }
    seen
}

/// `text` is in exactly the names whose value is `value`.
fn exact(names: &[&str], values: &[&str], value: &str, text: &str) -> bool {
    !text.is_empty()
        && names
            .iter()
            .zip(values)
            .all(|(name, v)| name.contains(text) == (*v == value))
}

/// Where the `at`th part of `name` starts (in bytes), its empty parts
/// skipped as `by_separators` skips them.
fn part_start(name: &str, at: usize) -> Option<usize> {
    let mut offset = 0;
    let mut seen = 0;
    for piece in name.split(SEPARATORS) {
        if !piece.is_empty() {
            if seen == at {
                return Some(offset);
            }
            seen += 1;
        }
        offset += piece.len() + 1;
    }
    None
}

fn by_separators(names: &[&str]) -> Vec<Part> {
    if !names.iter().all(|n| n.contains(SEPARATORS)) {
        return Vec::new();
    }
    let split: Vec<Vec<&str>> = names
        .iter()
        .map(|n| n.split(SEPARATORS).filter(|p| !p.is_empty()).collect())
        .collect();
    let least = split.iter().map(Vec::len).min().unwrap_or(0);
    let mut parts = Vec::new();
    for at in 0..least {
        let values: Vec<&str> = split.iter().map(|p| p[at]).collect();
        let seen = groups(&values);
        if !useful(seen.len(), names.len()) {
            continue;
        }
        let rows: Option<Vec<Row>> = seen
            .iter()
            .map(|value| {
                // The value alone, else with the separators around it in
                // the first name that has it.
                let name = names[values.iter().position(|v| v == value)?];
                let start = part_start(name, at)?;
                let before = name[..start]
                    .chars()
                    .last()
                    .filter(|c| SEPARATORS.contains(c));
                let after = name[start + value.len()..]
                    .chars()
                    .next()
                    .filter(|c| SEPARATORS.contains(c));
                let with = |b: Option<char>, a: Option<char>| {
                    format!(
                        "{}{value}{}",
                        b.map(String::from).unwrap_or_default(),
                        a.map(String::from).unwrap_or_default()
                    )
                };
                [
                    value.to_string(),
                    with(before, None),
                    with(None, after),
                    with(before, after),
                ]
                .into_iter()
                .find(|text| exact(names, &values, value, text))
                .map(|text| Row {
                    text,
                    level: value.to_string(),
                })
            })
            .collect();
        if let Some(rows) = rows {
            parts.push(Part { rows });
        }
    }
    parts
}

fn by_first_difference(names: &[&str]) -> Option<Part> {
    let chars: Vec<Vec<char>> = names.iter().map(|n| n.chars().collect()).collect();
    let shortest = chars.iter().map(Vec::len).min()?;
    let common = (0..shortest)
        .take_while(|&i| chars.iter().all(|c| c[i] == chars[0][i]))
        .count();
    // A number that ends every name counts the samples (S01 … S18): its
    // tens aren't groups.
    if common >= shortest
        || chars
            .iter()
            .all(|c| c[common..].iter().all(char::is_ascii_digit))
    {
        return None;
    }
    let owned: Vec<String> = chars.iter().map(|c| c[common].to_string()).collect();
    let values: Vec<&str> = owned.iter().map(String::as_str).collect();
    let seen = groups(&values);
    if !useful(seen.len(), names.len()) {
        return None;
    }
    // Lengthened to the left, from what all names start with, the same
    // for every group so the levels read alike ("M0", "M1", not "0").
    let prefix = &chars[0][..common];
    (0..=common).find_map(|keep| {
        let tail: String = prefix[common - keep..].iter().collect();
        let rows: Vec<Row> = seen
            .iter()
            .map(|value| Row {
                text: format!("{tail}{value}"),
                level: format!("{tail}{value}"),
            })
            .collect();
        rows.iter()
            .zip(&seen)
            .all(|(row, value)| exact(names, &values, value, &row.text))
            .then_some(Part { rows })
    })
}

/// What Apply does with `rows` (as edited, dropped ones left out) for
/// `names`: each name containing exactly one row's text gets its level;
/// the others stay as they were.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    /// Each row's sample count, in order.
    pub counts: Vec<usize>,
    /// The samples given a level, with it, in the rows' order.
    pub levels: Vec<(String, String)>,
    /// Samples no row matched.
    pub unmatched: Vec<String>,
    /// Samples more than one row matched.
    pub ambiguous: Vec<String>,
}

pub fn outcome(names: &[&str], rows: &[Row]) -> Outcome {
    let usable = |row: &Row| !row.text.trim().is_empty() && !row.level.trim().is_empty();
    let mut out = Outcome {
        counts: vec![0; rows.len()],
        ..Outcome::default()
    };
    let mut given: Vec<(usize, String)> = Vec::new();
    for name in names {
        let hits: Vec<usize> = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| usable(row) && name.contains(row.text.trim()))
            .map(|(at, _)| at)
            .collect();
        match hits[..] {
            [] => out.unmatched.push(name.to_string()),
            [at] => {
                out.counts[at] += 1;
                given.push((at, name.to_string()));
            }
            _ => out.ambiguous.push(name.to_string()),
        }
    }
    given.sort_by_key(|(at, _)| *at);
    out.levels = given
        .into_iter()
        .map(|(at, name)| (name, rows[at].level.trim().to_string()))
        .collect();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(part: &Part) -> Vec<(&str, &str)> {
        part.rows
            .iter()
            .map(|r| (r.text.as_str(), r.level.as_str()))
            .collect()
    }

    /// The brief's example: ctrl_1, ctrl_2, dex_1 propose ctrl and dex.
    #[test]
    fn the_first_part_between_separators_is_proposed() {
        let parts = propose(&["ctrl_1", "ctrl_2", "dex_1", "dex_2"]);
        assert_eq!(texts(&parts[0]), [("ctrl", "ctrl"), ("dex", "dex")]);
        assert_eq!(parts[0].label(), "ctrl, dex");
    }

    /// Names in one run, no separators (as mfM11 … mfM2Z3): the first
    /// character that differs, lengthened until each text is exact.
    #[test]
    fn names_without_separators_split_at_their_first_difference() {
        let names = [
            "mfM11", "mfM12", "mfM13", "mfM1Z1", "mfM1Z2", "mfM21", "mfM22", "mfM0Z1", "mfM0Z2",
        ];
        let parts = propose(&names);
        assert_eq!(parts.len(), 1);
        assert_eq!(texts(&parts[0]), [("M1", "M1"), ("M2", "M2"), ("M0", "M0")]);
        let out = outcome(&names, &parts[0].rows);
        assert_eq!(out.counts, [5, 2, 2]);
        assert!(out.unmatched.is_empty() && out.ambiguous.is_empty());
    }

    /// Every part that makes groups is offered, the copies' numbers too,
    /// their text kept from matching inside other parts ("_1", not "1").
    #[test]
    fn each_part_that_makes_groups_is_offered() {
        let names = [
            "untrt_N61311_1",
            "dex_N61311_1",
            "untrt_N052611_1",
            "dex_N052611_1",
            "untrt_N61311_2",
            "dex_N61311_2",
            "untrt_N052611_2",
            "dex_N052611_2",
        ];
        let parts = propose(&names);
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[1].label(), "N61311, N052611");
        assert_eq!(texts(&parts[2]), [("_1", "1"), ("_2", "2")]);
        assert_eq!(outcome(&names, &parts[2].rows).counts, [4, 4]);
    }

    /// No part makes groups: nothing is proposed.
    #[test]
    fn names_that_share_nothing_useful_propose_nothing() {
        assert!(propose(&["A1", "B7", "Q3", "Z9"]).is_empty());
        assert!(propose(&["s1", "s2", "s3", "s4"]).is_empty());
        let numbered: Vec<String> = (1..=18).map(|n| format!("S{n:02}")).collect();
        let numbered: Vec<&str> = numbered.iter().map(String::as_str).collect();
        assert!(
            propose(&numbered).is_empty(),
            "S01 … S18 are counted, not grouped"
        );
        assert!(propose(&["only"]).is_empty());
    }

    /// Edited rows: a renamed level, a dropped row, an edited text;
    /// samples no row matches, or two rows match, are counted and keep
    /// their level.
    #[test]
    fn edited_rows_fill_what_they_match_and_count_the_rest() {
        let names = ["ctrl_1", "ctrl_2", "dex_1", "dex_2", "blank", "ctrl_dex"];
        let rows = vec![
            Row {
                text: "ctrl".into(),
                level: "control".into(),
            },
            Row {
                text: "dex".into(),
                level: "dexamethasone".into(),
            },
        ];
        let out = outcome(&names, &rows);
        assert_eq!(out.counts, [2, 2]);
        assert_eq!(
            out.levels,
            [
                ("ctrl_1".to_string(), "control".to_string()),
                ("ctrl_2".into(), "control".into()),
                ("dex_1".into(), "dexamethasone".into()),
                ("dex_2".into(), "dexamethasone".into()),
            ]
        );
        assert_eq!(out.unmatched, ["blank"]);
        assert_eq!(out.ambiguous, ["ctrl_dex"]);
        // A row with no text or no level matches nothing.
        let blank = vec![Row {
            text: " ".into(),
            level: "x".into(),
        }];
        assert_eq!(outcome(&names, &blank).unmatched.len(), names.len());
    }
}
