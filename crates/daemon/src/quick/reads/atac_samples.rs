//! Group and replicate choices confirmed in Your reads.

use std::collections::{BTreeMap, HashMap};

use anyhow::{Context, Result, ensure};
use sandhill_proto::{AtacAssignment, AtacSample, ReadsSample, ReadsSheet};

use super::find;

pub(crate) fn suggest(
    samples: &[ReadsSample],
    sample_sheet: Option<&str>,
) -> Result<Vec<AtacAssignment>> {
    let mut from_sheet = HashMap::new();
    if let Some(path) = sample_sheet {
        let sheet = find::read_atac_sheet(path)?;
        for row in sheet.assignments {
            from_sheet.insert(
                row.sample.to_ascii_lowercase(),
                (row.group, Some(row.replicate)),
            );
        }
        if let ReadsSheet::Conditions { samples, rows, .. } = sheet.sheet {
            for (name, row) in samples.iter().zip(rows) {
                if let Some(group) = row.into_iter().next().filter(|group| !group.is_empty()) {
                    from_sheet.insert(find::sample_name(name).to_ascii_lowercase(), (group, None));
                }
            }
        }
    }
    let mut groups = BTreeMap::<String, Vec<(usize, Option<u32>)>>::new();
    let mut assignments = Vec::new();
    for sample in samples.iter().filter(|sample| sample.included) {
        let name = &sample.name;
        let (group, number) = from_sheet
            .get(&name.to_ascii_lowercase())
            .cloned()
            .unwrap_or_else(|| guess(name));
        groups
            .entry(group.clone())
            .or_default()
            .push((assignments.len(), number));
        assignments.push(AtacAssignment {
            sample: name.clone(),
            group,
            replicate: 1,
            ..AtacAssignment::default()
        });
    }
    // A guessed group with gaps still needs consecutive replicate numbers.
    for rows in groups.values_mut() {
        rows.sort_by_key(|(_, number)| number.unwrap_or(u32::MAX));
        for (i, (row, _)) in rows.iter().enumerate() {
            assignments[*row].replicate = i as u32 + 1;
        }
    }
    Ok(assignments)
}

fn guess(name: &str) -> (String, Option<u32>) {
    if let Some((group, ending)) = name.rsplit_once(['_', '-', '.']) {
        let number = ending
            .strip_prefix("REP")
            .or_else(|| ending.strip_prefix("rep"))
            .unwrap_or(ending)
            .parse::<u32>();
        if !group.is_empty()
            && let Ok(number) = number
            && number > 0
        {
            return (group.to_owned(), Some(number));
        }
    }
    (name.to_owned(), None)
}

/// nf-core's name for a group or a control: characters other than letters,
/// digits, `_`, `-` and `.` become `_`, and a leading `.` or `-` gets an X.
fn pipeline_name(name: &str) -> String {
    let mut out = name
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.') {
                ch
            } else {
                '_'
            }
        })
        .collect::<String>();
    if out.starts_with(['.', '-']) {
        out.insert(0, 'X');
    }
    out
}

/// A control's nf-core sample and replicate: controls named alike (`K562_input_1`,
/// `K562_input_2`) are replicates of one nf-core sample (`K562_input`), as
/// nf-core/chipseq's sheets write them, but only with one layout: nf-core
/// refuses replicates of one sample that mix single-end and paired-end, so
/// paired-end ones get a sample of their own (`K562_input_PE`).
fn control_names(
    controls: &[(&ReadsSample, bool)],
    groups: &std::collections::HashSet<String>,
) -> HashMap<String, (String, u32)> {
    let stem = |name: &str| -> (String, Option<u32>) {
        match guess(name) {
            (base, Some(n)) => (base, Some(n)),
            (base, None) => (base, None),
        }
    };
    let mut layouts = BTreeMap::<String, Vec<bool>>::new();
    for (sample, paired) in controls {
        let (base, _) = stem(&sample.name);
        layouts
            .entry(pipeline_name(&base).to_ascii_lowercase())
            .or_default()
            .push(*paired);
    }
    let mut members = BTreeMap::<String, Vec<(Option<u32>, String)>>::new();
    for (sample, paired) in controls {
        let (base, number) = stem(&sample.name);
        let mut name = pipeline_name(&base);
        let key = name.to_ascii_lowercase();
        let mixed = layouts
            .get(&key)
            .is_some_and(|list| list.iter().any(|p| *p) && list.iter().any(|p| !*p));
        if mixed && *paired {
            name.push_str("_PE");
        }
        if groups.contains(&name.to_ascii_lowercase()) {
            name.push_str("_control");
        }
        members
            .entry(name)
            .or_default()
            .push((number, sample.name.clone()));
    }
    let mut out = HashMap::new();
    for (name, mut list) in members {
        list.sort_by(|a, b| (a.0.unwrap_or(u32::MAX), &a.1).cmp(&(b.0.unwrap_or(u32::MAX), &b.1)));
        for (i, (_, sample)) in list.into_iter().enumerate() {
            out.insert(sample, (name.clone(), i as u32 + 1));
        }
    }
    out
}

pub(super) fn assign(
    samples: &[ReadsSample],
    assignments: &[AtacAssignment],
    confirmed: bool,
) -> Result<Vec<AtacSample>> {
    let mut requested = HashMap::new();
    for row in assignments {
        ensure!(
            requested
                .insert(find::sample_name(&row.sample), row)
                .is_none(),
            "Confirm one group and replicate for {}.",
            row.sample
        );
    }
    let mut groups = BTreeMap::<String, (&str, bool, Vec<u32>)>::new();
    let mut found = Vec::new();
    let chip = assignments
        .iter()
        .any(|row| row.is_control() || row.antibody.is_some());
    let paired = |sample: &ReadsSample| {
        sample
            .lanes
            .first()
            .is_some_and(|lane| lane.read2.is_some())
    };
    let controls: Vec<(&ReadsSample, bool)> = samples
        .iter()
        .filter(|s| s.included)
        .filter(|s| {
            requested
                .get(s.name.as_str())
                .is_some_and(|row| row.is_control())
        })
        .map(|s| (s, paired(s)))
        .collect();
    let sample_groups: std::collections::HashSet<String> = assignments
        .iter()
        .filter(|row| !row.is_control())
        .map(|row| pipeline_name(row.group.trim()).to_ascii_lowercase())
        .collect();
    let control_names = control_names(&controls, &sample_groups);
    let control_set: std::collections::HashSet<&str> =
        controls.iter().map(|(s, _)| s.name.as_str()).collect();
    let mut antibodies = std::collections::BTreeSet::new();
    for sample in samples.iter().filter(|s| s.included) {
        let assignment = requested
            .remove(&sample.name)
            .with_context(|| format!("Confirm a group and replicate for {}.", sample.name))?;
        if assignment.is_control() {
            let (pipeline_group, pipeline_replicate) = control_names
                .get(&sample.name)
                .cloned()
                .context("A control lost its name.")?;
            found.push(AtacSample {
                assignment: AtacAssignment {
                    sample: sample.name.clone(),
                    group: String::new(),
                    replicate: 0,
                    antibody: None,
                    control: None,
                    control_kind: assignment.control_kind,
                },
                pipeline_group,
                pipeline_replicate,
            });
            continue;
        }
        if chip && confirmed {
            let antibody = assignment
                .antibody
                .as_deref()
                .map(str::trim)
                .unwrap_or_default();
            ensure!(
                !antibody.is_empty() && antibody.len() <= 100,
                "Give {} its antibody.",
                sample.name
            );
            ensure!(
                !antibody.contains(char::is_whitespace) && !antibody.contains([',', '"']),
                "Write {}'s antibody without spaces, commas or quotes: nf-core refuses them.",
                sample.name
            );
            antibodies.insert(antibody.to_ascii_lowercase());
            let control = assignment.control.as_deref().unwrap_or_default();
            ensure!(
                !control.is_empty(),
                "Give {} a control: nf-core/chipseq finds no peaks without one.",
                sample.name
            );
            ensure!(
                control_set.contains(control),
                "{}'s control {control} isn't a ticked control. Tick it, or choose another.",
                sample.name
            );
        }
        let group = assignment.group.trim();
        ensure!(
            !group.is_empty() && group.len() <= 100,
            "Give {} a group of 1 to 100 characters.",
            sample.name
        );
        ensure!(
            !group.chars().any(char::is_control),
            "Choose a group without tabs or line breaks."
        );
        ensure!(
            !confirmed || !sample.name.eq_ignore_ascii_case("region_id"),
            "Choose another name for {}. region_id names the regions in the count table.",
            sample.name
        );
        let pipeline_group = pipeline_name(group);
        ensure!(
            !confirmed || pipeline_group.bytes().any(|ch| ch.is_ascii_alphanumeric()),
            "Use a letter or number in group {group}."
        );
        let paired = sample
            .lanes
            .first()
            .is_some_and(|lane| lane.read2.is_some());
        let entry = groups
            .entry(pipeline_group.to_ascii_lowercase())
            .or_insert_with(|| (group, paired, Vec::new()));
        ensure!(
            !confirmed || entry.0 == group,
            "The groups {} and {group} look the same to nf-core. Give them distinct names.",
            entry.0
        );
        ensure!(
            !confirmed || entry.1 == paired,
            "Use either paired-end or single-end reads throughout group {group}."
        );
        entry.2.push(assignment.replicate);
        found.push(AtacSample {
            assignment: AtacAssignment {
                sample: sample.name.clone(),
                group: group.into(),
                replicate: assignment.replicate,
                antibody: assignment.antibody.as_ref().map(|a| a.trim().to_owned()),
                control: assignment.control.clone(),
                control_kind: None,
            },
            pipeline_group,
            pipeline_replicate: assignment.replicate,
        });
    }
    ensure!(
        !confirmed || antibodies.len() <= 1,
        "Keep one antibody in an analysis: another analysis from the same folder can be about the other."
    );
    ensure!(
        requested.is_empty(),
        "Confirm groups for the included samples only."
    );
    for (group, _, numbers) in groups.values_mut() {
        numbers.sort_unstable();
        ensure!(
            !confirmed || numbers.iter().copied().eq(1..=numbers.len() as u32),
            "Number replicates in group {group} from 1, with one sample per number. Add lanes or runs to that sample."
        );
    }
    Ok(found)
}
