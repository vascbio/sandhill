//! Experiment design for ChIP-seq, CUT&RUN and CUT&Tag (phase 5 of
//! `docs/design/chip-cut-plan.md`, approved as drawn on 2026-12-11,
//! Q1248 to Q1252): the facts the rules read, the words they fill in, the
//! three methods side by side while the method isn't decided, and the
//! sheet's lines, table and samples list, which is Your reads' own sheet
//! kind (sample, group, replicate, antibody, control, batch).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use sandhill_proto::{
    ChipAcross, ChipCompare, ChipCompareCell, ChipCompareRow, ChipLibrary, ChipMethod,
    DesignAdvice, DesignAnswers, DesignCollected, DesignSamples, DesignSuggestion,
    design_chip_libraries,
};

use super::{lower_first, rules, wire};

/// The answers as the chip-cut rules name them.
pub(super) fn facts(answers: &DesignAnswers, facts: &mut BTreeMap<&'static str, String>) {
    let Some(chip) = answers.chip.as_ref() else {
        return;
    };
    if let Some(method) = chip.method {
        facts.insert("method", wire(method));
    }
    if !chip.antibody().is_empty() {
        facts.insert("target", wire(chip.target()));
    }
    if let Some(kind) = chip.control_kind() {
        facts.insert("control", wire(kind));
    }
    if let Some(cells) = chip.cells {
        facts.insert("cells", wire(cells));
    }
    if let Some(across) = chip.across {
        facts.insert("across", wire(across));
    }
    facts.insert(
        "antibodies",
        if chip.several_antibodies() {
            "several"
        } else {
            "one"
        }
        .into(),
    );
    facts.insert(
        "batches-set",
        if answers.batch_count().is_some() {
            "yes"
        } else {
            "no"
        }
        .into(),
    );
}

/// "Vehicle and R1881", "A, B and C".
pub(crate) fn and_list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The words the chip-cut rules fill in: the antibody, the method, the
/// control, how many libraries, the groups, the cells and the batches.
pub(super) fn words(answers: &DesignAnswers) -> Vec<(&'static str, String)> {
    let Some(chip) = answers.chip.as_ref() else {
        return Vec::new();
    };
    let groups: Vec<String> = answers
        .groups
        .iter()
        .map(|g| g.name.trim().to_owned())
        .collect();
    let mut out = vec![
        ("antibody", chip.antibody().to_owned()),
        (
            "libraries",
            design_chip_libraries(answers).len().to_string(),
        ),
        ("groups", and_list(&groups)),
    ];
    if let Some(method) = chip.decided() {
        out.push(("method", method.label().to_owned()));
    }
    if let Some(kind) = chip.control_kind() {
        out.push(("control", kind.label().to_owned()));
    }
    if let Some(cells) = chip.cells {
        out.push(("cells", cells.words().to_owned()));
    }
    if let Some(n) = answers.batch_count() {
        out.push(("batches", n.to_string()));
    }
    out
}

/// The three side by side for answers whose method isn't decided: each
/// row's first matching cell for each method, and the method rule's
/// heading and best fits.
pub(super) fn compare(
    answers: &DesignAnswers,
    method_rule: Option<&super::Rule>,
    words: &[(&'static str, String)],
) -> Option<ChipCompare> {
    let rule = method_rule?;
    let facts = super::facts(answers);
    let mut rows: Vec<ChipCompareRow> = Vec::new();
    let mut order: Vec<&str> = Vec::new();
    for entry in &rules().compare {
        if !order.contains(&entry.row.as_str()) {
            order.push(&entry.row);
        }
    }
    for row in order {
        let mut label = String::new();
        let cells: Vec<ChipCompareCell> = ChipMethod::ALL
            .iter()
            .map(|method| {
                rules()
                    .compare
                    .iter()
                    .filter(|entry| entry.row == row && entry.method == *method)
                    .find(|entry| super::matches(&entry.when, &facts))
                    .map(|entry| {
                        label = entry.label.clone();
                        ChipCompareCell {
                            text: entry.text.clone(),
                            mark: entry.mark,
                        }
                    })
                    .unwrap_or_default()
            })
            .collect();
        if cells.iter().any(|cell| !cell.text.is_empty()) {
            rows.push(ChipCompareRow { label, cells });
        }
    }
    Some(ChipCompare {
        best: rule.best.clone(),
        heading: super::fill(&rule.short, answers, words),
        rows,
    })
}

/// The summary and the rail start with the method picked.
pub(super) fn with_method(answers: &DesignAnswers, line: String) -> String {
    match answers.chip.as_ref().and_then(|c| c.decided()) {
        Some(method) if line.is_empty() => method.label().to_owned(),
        Some(method) => format!("{} · {line}", method.label()),
        None => line,
    }
}

// ---- The sheet -----------------------------------------------------------------

fn suggestion<'a>(advice: &'a DesignAdvice, setting: &str) -> Option<&'a DesignSuggestion> {
    advice.suggestions.iter().find(|s| s.setting == setting)
}

fn short_of(answers: &DesignAnswers, setting: &str) -> Option<String> {
    let words = words(answers);
    super::picked(answers)
        .into_iter()
        .find(|(s, _)| s.id == setting)
        .and_then(|(_, rule)| rule)
        .filter(|rule| rule.show && !rule.short.is_empty())
        .map(|rule| super::fill(&rule.short, answers, &words))
}

/// "fresh cells", "frozen tissue".
fn samples_words(answers: &DesignAnswers) -> String {
    let what = match answers.samples {
        Some(DesignSamples::Tissue) => "tissue",
        _ => "cells",
    };
    match answers.kept {
        Some(kept) => format!("{} {what}", kept.label().to_lowercase()),
        None => what.to_owned(),
    }
}

/// The sheet's lines, as Bulk RNA-seq's are laid out: the libraries, the
/// organism, the spike-in, the reads and what to send back.
pub(super) fn lines(answers: &DesignAnswers, advice: &DesignAdvice) -> Vec<(&'static str, String)> {
    let Some(chip) = answers.chip.as_ref() else {
        return Vec::new();
    };
    let method = chip.decided().map(ChipMethod::label).unwrap_or_default();
    let libraries = design_chip_libraries(answers);
    let controls = libraries.iter().filter(|l| l.is_control()).count();
    let groups: Vec<String> = answers
        .groups
        .iter()
        .map(|g| format!("{} {}", g.name.trim(), g.samples))
        .collect();
    let mut first = format!(
        "{} {method} libraries from {}",
        libraries.len(),
        samples_words(answers)
    );
    if let Some(cells) = short_of(answers, "cells") {
        write!(first, ", {cells}").expect("writing to a string cannot fail");
    }
    write!(
        first,
        ": {} with an antibody to {} ({}): {}",
        answers.total_samples(),
        chip.antibody(),
        lower_first(chip.target().label()),
        groups.join(", ")
    )
    .expect("writing to a string cannot fail");
    if let Some(kind) = chip.control_kind() {
        let each = if answers.batch_count().is_some_and(|n| n > 1) {
            "one for each group in each batch"
        } else {
            "one for each group"
        };
        write!(
            first,
            "; {controls} {} {}, {each}",
            kind.label(),
            if controls == 1 { "control" } else { "controls" }
        )
        .expect("writing to a string cannot fail");
    }
    if let Some(n) = answers.batch_count() {
        write!(first, "; collected in {n} batches, as in the table below")
            .expect("writing to a string cannot fail");
    }
    let pick = |setting: &str| suggestion(advice, setting).map(|s| s.suggest.clone());
    let mut out = vec![
        ("Libraries", first),
        (
            "Organism",
            answers
                .organism
                .map(|o| o.sheet_name().to_owned())
                .unwrap_or_default(),
        ),
    ];
    if let Some(spike) = pick("spike-in")
        && chip.across == Some(ChipAcross::Yes)
        && chip.decided().is_some_and(ChipMethod::is_cut)
    {
        out.push(("Spike-in", spike));
    }
    out.push(("Reads", pick("layout").unwrap_or_default()));
    out.push(("Depth", pick("reads").unwrap_or_default()));
    out.push((
        "Send back",
        if chip.decided().is_some_and(ChipMethod::is_cut) {
            "gzipped FASTQ files, read 1 and read 2, with each library’s name in its file names, the files’ md5 checksums, and your run’s quality report"
        } else {
            "gzipped FASTQ files with each library’s name in its file names, the files’ md5 checksums, and your run’s quality report"
        }
        .into(),
    ));
    out
}

/// The table's columns: every library, its group and replicate, the
/// antibody (IgG or Input on a control's row), its control, the batch and
/// the DNA to fill in.
pub(super) const HEADER: [&str; 7] = [
    "Sample",
    "Group",
    "Replicate",
    "Antibody",
    "Control",
    "Batch",
    "DNA (ng/µl)",
];

/// The batch said in the table and the samples list: 1 when collected all
/// at once; empty while the number of batches isn't set.
fn batch_cell(answers: &DesignAnswers, library: &ChipLibrary) -> String {
    match (library.batch, answers.collected) {
        (Some(n), _) => n.to_string(),
        (None, Some(DesignCollected::InBatches)) => String::new(),
        (None, _) => "1".into(),
    }
}

/// A row of the printed table: "–" where a control has none.
pub(super) fn row(answers: &DesignAnswers, library: &ChipLibrary) -> Vec<String> {
    let dash = |cell: Option<String>| cell.unwrap_or_else(|| "–".into());
    vec![
        library.name.clone(),
        dash(library.group.clone()),
        dash(library.replicate.map(|n| n.to_string())),
        library.antibody.clone(),
        dash(library.control.clone()),
        batch_cell(answers, library),
        String::new(),
    ]
}

pub(super) fn rows(answers: &DesignAnswers) -> Vec<Vec<String>> {
    design_chip_libraries(answers)
        .iter()
        .map(|library| row(answers, library))
        .collect()
}

/// `design/samples.csv`: Your reads' own sheet kind, whose antibody cell
/// tells a control (`chip_samples.rs`); a control's group, replicate and
/// control are empty.
pub(super) fn samples_csv(answers: &DesignAnswers) -> String {
    let mut out = String::from("sample,group,replicate,antibody,control,batch\n");
    for library in design_chip_libraries(answers) {
        let cells = [
            super::csv(&library.name),
            super::csv(library.group.as_deref().unwrap_or_default()),
            library.replicate.map(|n| n.to_string()).unwrap_or_default(),
            super::csv(&library.antibody),
            super::csv(library.control.as_deref().unwrap_or_default()),
            batch_cell(answers, &library),
        ];
        out.push_str(&cells.join(","));
        out.push('\n');
    }
    out
}

/// design.md's answers.
pub(super) fn answers_md(answers: &DesignAnswers) -> Vec<(&'static str, String)> {
    let Some(chip) = answers.chip.as_ref() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(method) = chip.method {
        out.push(("Method", method.label().to_owned()));
    }
    out.push((
        "Antibody against",
        format!(
            "{} ({}{})",
            chip.antibody(),
            lower_first(chip.target().label()),
            if chip.target.is_none() {
                ", guessed from its name"
            } else {
                ""
            }
        ),
    ));
    if let Some(kind) = chip.control_kind() {
        out.push(("Control", kind.label().to_owned()));
    }
    if let Some(samples) = answers.samples {
        out.push(("Samples", samples.label().to_owned()));
    }
    if let Some(kept) = answers.kept {
        out.push(("Kept as", kept.label().to_owned()));
    }
    if let Some(cells) = chip.cells {
        out.push(("Cells per sample", cells.label().to_owned()));
    }
    if let Some(organism) = answers.organism {
        out.push(("Organism", organism.label().to_owned()));
    }
    if let Some(across) = chip.across {
        out.push(("Across the genome", across.label().to_owned()));
    }
    out
}

/// The report's paragraph from the plan: "… CUT&RUN of AR in fresh cells,
/// 500,000 cells a tube, Vehicle and R1881, 3 of each, an IgG for each
/// group and E. coli DNA, about 1% of the reads; paired-end, 3 to 8
/// million reads a library."
pub(super) fn methods(answers: &DesignAnswers, when: &str, date: &str) -> String {
    let Some(chip) = answers.chip.as_ref() else {
        return String::new();
    };
    let method = chip.decided().map(ChipMethod::label).unwrap_or("ChIP");
    let mut what = format!(
        "{method} of {} in {}",
        chip.antibody(),
        samples_words(answers)
    );
    if let Some(cells) = short_of(answers, "cells") {
        write!(what, ", {cells}").expect("writing to a string cannot fail");
    }
    let names: Vec<String> = answers
        .groups
        .iter()
        .map(|g| g.name.trim().to_owned())
        .collect();
    let same = answers
        .groups
        .windows(2)
        .all(|pair| pair[0].samples == pair[1].samples);
    let groups = match answers.groups.first() {
        Some(first) if same && answers.groups.len() > 1 => {
            format!("{}, {} of each", and_list(&names), first.samples)
        }
        _ => and_list(
            &answers
                .groups
                .iter()
                .map(|g| format!("{} {}", g.name.trim(), g.samples))
                .collect::<Vec<_>>(),
        ),
    };
    write!(what, ", {groups}").expect("writing to a string cannot fail");
    let mut kept: Vec<String> = Vec::new();
    for setting in ["control", "spike-in"] {
        kept.extend(short_of(answers, setting));
    }
    if !kept.is_empty() {
        write!(what, ", {}", and_list(&kept)).expect("writing to a string cannot fail");
    }
    if let Some(batches) = short_of(answers, "batches") {
        write!(what, ", {batches}").expect("writing to a string cannot fail");
    }
    let reads: Vec<String> = ["layout", "reads"]
        .iter()
        .filter_map(|setting| short_of(answers, setting))
        .collect();
    format!(
        "{when}, with suggestions checked against published sources on {date}: {what}; {}.",
        reads.join(", ")
    )
}
