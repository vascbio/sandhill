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
    for sample in samples.iter().filter(|s| s.included) {
        let assignment = requested
            .remove(&sample.name)
            .with_context(|| format!("Confirm a group and replicate for {}.", sample.name))?;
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
        let mut pipeline_group = group
            .chars()
            .map(|ch| {
                if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.') {
                    ch
                } else {
                    '_'
                }
            })
            .collect::<String>();
        if pipeline_group.starts_with(['.', '-']) {
            pipeline_group.insert(0, 'X');
        }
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
            },
            pipeline_group,
            pipeline_replicate: assignment.replicate,
        });
    }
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
