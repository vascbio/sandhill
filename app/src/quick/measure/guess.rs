//! Sandhill's guesses for a table of measurements
//! (`docs/design/stats-graphs-plan.md`, section 2): what one row is, from
//! the rows' names, and which group the others are compared with. A guess
//! is marked and waits for the person (Q1067).

use sandhill_proto::OneRowIs;

/// Names that say a group is the control: the first group so named is
/// the one the others are compared with, else the first column.
/// **Proposal** (section 2; tried in phase 0, not yet approved on its own).
pub const CONTROL_NAMES: [&str; 9] = [
    "Vehicle",
    "Control",
    "Ctrl",
    "Untreated",
    "WT",
    "DMSO",
    "Mock",
    "siCtrl",
    "0",
];

/// Words a row's name starts with when each row is one experiment (or
/// person) with every group in it.
const EXPERIMENT_WORDS: [&str; 6] = ["exp", "experiment", "day", "donor", "patient", "person"];

/// Words a row's name starts with when the rows are repeats of one
/// sample: wells, fields, technical replicates.
const REPEAT_WORDS: [&str; 6] = ["well", "field", "rep", "replicate", "repeat", "technical"];

/// Whether a heading says that what stands beside it are the repeats'
/// names: "Repeat", "Exp", "Donors"; not "Donor 1", one of them.
pub(super) fn says_repeats(heading: &str) -> bool {
    let word = first_word(heading);
    word == heading.trim().to_lowercase() && repeat_word(word.strip_suffix('s').unwrap_or(&word))
}

/// Whether a name is one repeat's: "Exp 1", "Donor B".
pub(super) fn one_repeat(name: &str) -> bool {
    repeat_word(&first_word(name))
}

fn repeat_word(word: &str) -> bool {
    EXPERIMENT_WORDS.contains(&word) || REPEAT_WORDS.contains(&word)
}

/// The letters a name starts with, lower case: "exp" for "Exp 1" and
/// "Exp1", "well" for "Well A".
pub(super) fn first_word(name: &str) -> String {
    name.trim()
        .chars()
        .take_while(|c| c.is_alphabetic())
        .collect::<String>()
        .to_lowercase()
}

/// What one row is, guessed from the rows' names: most named Exp, Day,
/// Donor, Patient or Person are experiments; most named Well, Field, Rep
/// or Technical are repeats of one sample; anything else, separate
/// samples.
pub fn one_row(names: &[String]) -> OneRowIs {
    // Rows whose names repeat, each name as often and at least twice
    // (Exp 1, Exp 1, Exp 1, Exp 2…): wells of experiments (phase 2).
    let mut counts = std::collections::BTreeMap::<&str, usize>::new();
    for n in names.iter().map(|n| n.trim()).filter(|n| !n.is_empty()) {
        *counts.entry(n).or_default() += 1;
    }
    if counts.len() >= 2
        && counts.values().all(|&c| c >= 2)
        && counts.values().min() == counts.values().max()
    {
        return OneRowIs::Well;
    }
    let named: Vec<String> = names
        .iter()
        .filter(|n| !n.trim().is_empty())
        .map(|n| first_word(n))
        .collect();
    let most = |words: &[&str]| {
        let n = named.iter().filter(|w| words.contains(&w.as_str())).count();
        n > 0 && 2 * n > named.len()
    };
    if most(&EXPERIMENT_WORDS) {
        OneRowIs::Experiment
    } else if most(&REPEAT_WORDS) {
        OneRowIs::Repeat
    } else {
        OneRowIs::Sample
    }
}

/// What a row of repeats is called, from the rows' names: "wells",
/// "fields", else "repeats".
pub fn repeats_word(names: &[String]) -> &'static str {
    let words: Vec<String> = names.iter().map(|n| first_word(n)).collect();
    if words.iter().any(|w| w == "well") {
        "wells"
    } else if words.iter().any(|w| w == "field") {
        "fields"
    } else {
        "repeats"
    }
}

/// Why a group was taken as the control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlWhy {
    /// It is the first column.
    First,
    /// Its name says it (a later column named Vehicle, DMSO…).
    Named,
}

/// Whether `name` says it is a control: one of [`CONTROL_NAMES`], or
/// starting with one as a word ("DMSO 0.1%").
pub fn says_control(name: &str) -> bool {
    let name = name.trim();
    CONTROL_NAMES.iter().any(|c| {
        name.eq_ignore_ascii_case(c)
            || name
                .get(..c.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(c))
                && name[c.len()..].starts_with([' ', '(', '-', '_'])
    })
}

/// The group the others are compared with: the first column, unless a
/// later one's name says it is the control. None without groups.
pub fn control(groups: &[String]) -> Option<(String, ControlWhy)> {
    let first = groups.first()?;
    if says_control(first) {
        return Some((first.clone(), ControlWhy::First));
    }
    match groups.iter().find(|g| says_control(g)) {
        Some(named) => Some((named.clone(), ControlWhy::Named)),
        None => Some((first.clone(), ControlWhy::First)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn experiments_are_guessed_from_names_like_exp_day_donor() {
        let exp = names(&["Exp 1", "Exp 2", "Exp 3", "Exp 4", "Exp 5"]);
        assert_eq!(one_row(&exp), OneRowIs::Experiment);
        for list in [
            &["Experiment 1", "Experiment 2"][..],
            &["Day 1", "Day 2", "Day 3"],
            &["Donor A", "Donor B"],
            &["Patient 7", "Patient 9"],
            &["Person 1", "Person 2"],
            &["exp1", "exp2"],
        ] {
            assert_eq!(one_row(&names(list)), OneRowIs::Experiment, "{list:?}");
        }
    }

    #[test]
    fn names_that_repeat_are_guessed_as_wells_of_experiments() {
        let wells = names(&[
            "Exp 1", "Exp 1", "Exp 1", "Exp 2", "Exp 2", "Exp 2", "Exp 3", "Exp 3", "Exp 3",
        ]);
        assert_eq!(one_row(&wells), OneRowIs::Well);
        // Repeated unevenly, or one name alone: not wells of experiments.
        assert_ne!(
            one_row(&names(&["Exp 1", "Exp 1", "Exp 2"])),
            OneRowIs::Well
        );
        assert_ne!(
            one_row(&names(&["Exp 1", "Exp 1", "Exp 1"])),
            OneRowIs::Well
        );
    }

    #[test]
    fn repeats_are_guessed_from_wells_fields_and_replicates() {
        let wells = names(&["Well A", "Well B", "Well C", "Well D", "Well E"]);
        assert_eq!(one_row(&wells), OneRowIs::Repeat);
        assert_eq!(repeats_word(&wells), "wells");
        for list in [
            &["Field 1", "Field 2"][..],
            &["Rep 1", "Rep 2", "Rep 3"],
            &["Replicate 1", "Replicate 2"],
            &["Technical 1", "Technical 2"],
        ] {
            assert_eq!(one_row(&names(list)), OneRowIs::Repeat, "{list:?}");
        }
        assert_eq!(repeats_word(&names(&["Field 1"])), "fields");
        assert_eq!(repeats_word(&names(&["Rep 1"])), "repeats");
    }

    #[test]
    fn anything_else_is_separate_samples() {
        assert_eq!(one_row(&[]), OneRowIs::Sample);
        assert_eq!(one_row(&names(&["", "", ""])), OneRowIs::Sample);
        assert_eq!(
            one_row(&names(&["LNCaP a", "LNCaP b", "LNCaP c"])),
            OneRowIs::Sample
        );
        assert_eq!(one_row(&names(&["1", "2", "3"])), OneRowIs::Sample);
        // Most rows decide: one experiment name among sample names does not.
        assert_eq!(
            one_row(&names(&["Exp 1", "S2", "S3", "S4"])),
            OneRowIs::Sample
        );
    }

    #[test]
    fn the_control_is_the_first_column_unless_a_name_says_otherwise() {
        let psa = names(&["Vehicle", "R1881", "R1881 + Enza"]);
        assert_eq!(control(&psa), Some(("Vehicle".into(), ControlWhy::First)));
        let later = names(&["R1881", "R1881 + Enza", "DMSO"]);
        assert_eq!(control(&later), Some(("DMSO".into(), ControlWhy::Named)));
        let none = names(&["R1881", "Enza"]);
        assert_eq!(control(&none), Some(("R1881".into(), ControlWhy::First)));
        for name in CONTROL_NAMES {
            let groups = names(&["Treated", name]);
            assert_eq!(control(&groups).unwrap().0, name, "{name}");
        }
        assert_eq!(
            control(&names(&["Treated", "dmso 0.1%"])).unwrap().0,
            "dmso 0.1%"
        );
        // A word that only starts like one is not.
        assert_eq!(control(&names(&["Treated", "WTX"])).unwrap().0, "Treated");
        assert_eq!(control(&[]), None);
    }
}
