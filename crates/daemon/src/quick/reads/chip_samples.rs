//! ChIP-seq's Your reads (`docs/design/chip-cut-plan.md`, section 7): each
//! file's sample or control, its group, antibody and control, guessed from
//! the names or read from a sheet, what the antibody is against, and the
//! samples left unticked with their reason.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use anyhow::Result;
use sandhill_proto::{
    AtacAssignment, ChipChoice, ChipControlKind, ChipMethod, ChipSuggestion, ChipTarget,
    ReadsSample, ReadsSheet,
};

use super::{check, find};

/// BWA can't place reads shorter than about this many bases with
/// nf-core/chipseq's default lowest score of 30 (found in phase 0).
pub(crate) const SHORTEST_READ: u32 = 30;

/// ENCODE's histone marks with wide peaks; the rest of the ones it lists
/// are sharp (plan section 7). H3K9me3 is wide, in repeats.
const BROAD_MARKS: &[&str] = &[
    "H3K27ME3", "H3K36ME3", "H3K4ME1", "H3K79ME2", "H3K79ME3", "H3K9ME1", "H3K9ME2", "H4K20ME1",
    "H3K9ME3",
];
const SHARP_MARKS: &[&str] = &[
    "H3K27AC", "H3K4ME2", "H3K4ME3", "H3K9AC", "H2A.Z", "H2AZ", "H2AFZ",
];

/// Words that make a file a control, lower case.
const CONTROL_WORDS: &[&str] = &["input", "igg", "control", "ctrl", "wce"];

/// A histone mark's name in full (`H3K27me3`), from itself or from the
/// short form names often use (`K27me3`, `k4me3`); none for anything else.
pub(crate) fn histone_mark(token: &str) -> Option<String> {
    let upper = token.trim().to_ascii_uppercase();
    if upper == "H2A.Z" || upper == "H2AZ" || upper == "H2AFZ" {
        return Some("H2A.Z".into());
    }
    let (histone, rest) = if let Some(rest) = upper.strip_prefix('K') {
        ("H3", rest)
    } else {
        let at = upper
            .find('K')
            .filter(|at| *at >= 2 && upper.starts_with('H'))?;
        let histone = &upper[..at];
        if !histone[1..]
            .chars()
            .all(|c| c.is_ascii_digit() || c == 'A' || c == 'B')
        {
            return None;
        }
        (histone, &upper[at + 1..])
    };
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let modification = &rest[digits..];
    let known = matches!(
        modification,
        "ME1" | "ME2" | "ME3" | "AC" | "UB" | "CR" | "BU" | "PR" | "SU"
    );
    if !known {
        return None;
    }
    Some(format!(
        "{histone}K{}{}",
        &rest[..digits],
        modification.to_ascii_lowercase()
    ))
}

/// What an antibody is against, guessed by ENCODE's lists: a name that
/// isn't a histone mark is a transcription factor. An acetylation ENCODE
/// doesn't list is sharp; another methylation, wide.
pub(crate) fn guess_target(antibody: &str) -> ChipTarget {
    let Some(mark) = histone_mark(antibody) else {
        return ChipTarget::Factor;
    };
    let upper = mark.to_ascii_uppercase();
    if BROAD_MARKS.contains(&upper.as_str()) {
        ChipTarget::BroadMark
    } else if SHARP_MARKS.contains(&upper.as_str()) || upper.ends_with("AC") {
        ChipTarget::SharpMark
    } else {
        ChipTarget::BroadMark
    }
}

fn tokens(name: &str) -> Vec<&str> {
    name.split(['_', '-', '.'])
        .filter(|token| !token.is_empty())
        .collect()
}

fn number(token: &str) -> Option<u32> {
    let lower = token.to_ascii_lowercase();
    let digits = lower
        .strip_prefix("rep")
        .or_else(|| lower.strip_prefix('r'))
        .unwrap_or(&lower);
    digits.parse::<u32>().ok().filter(|n| *n > 0)
}

/// A file is a control when a word of its name is input, IgG, control,
/// ctrl or WCE: IgG's kind is IgG, input's and WCE's Input DNA (CUT&RUN's
/// too, which then finds its peaks with MACS2, Q1229), the others the
/// method's.
pub(crate) fn control_kind(name: &str, method: ChipMethod) -> Option<ChipControlKind> {
    let words: Vec<String> = tokens(name)
        .iter()
        .map(|t| t.to_ascii_lowercase())
        .collect();
    if words.iter().any(|word| word == "igg") {
        return Some(ChipControlKind::Igg);
    }
    if words.iter().any(|word| word == "input" || word == "wce") {
        return Some(ChipControlKind::InputDna);
    }
    words
        .iter()
        .any(|word| CONTROL_WORDS.contains(&word.as_str()))
        .then(|| method.control_kind())
}

/// A sample's name in parts: the words and the replicate number at its end.
struct Parts {
    words: Vec<String>,
    replicate: Option<u32>,
}

fn parts(name: &str) -> Parts {
    let mut words: Vec<String> = tokens(name).into_iter().map(str::to_owned).collect();
    let replicate = words.last().and_then(|last| number(last));
    if replicate.is_some() && words.len() > 1 {
        words.pop();
    }
    Parts {
        words,
        replicate: replicate.filter(|_| !words_empty(name)),
    }
}

fn words_empty(name: &str) -> bool {
    tokens(name).len() < 2
}

/// The word of the names that is the antibody: the one that is a histone
/// mark, else the place where the samples' words differ least (the
/// antibody is shared, the groups differ), the later on a tie. None when
/// the names have one word.
fn antibody_place(samples: &[&Parts]) -> Option<usize> {
    let width = samples.iter().map(|p| p.words.len()).min()?;
    if width < 2 {
        return None;
    }
    if let Some(at) =
        (0..width).find(|&at| samples.iter().any(|p| histone_mark(&p.words[at]).is_some()))
    {
        return Some(at);
    }
    (0..width).rev().min_by_key(|&at| {
        let mut seen: Vec<String> = samples
            .iter()
            .map(|p| p.words[at].to_ascii_lowercase())
            .collect();
        seen.sort();
        seen.dedup();
        seen.len()
    })
}

/// Guesses from the names: for each included file, a sample with its group,
/// replicate and antibody, or a control; then each sample's control.
fn guess(samples: &[ReadsSample], method: ChipMethod) -> Vec<AtacAssignment> {
    let named: Vec<(&ReadsSample, Parts, Option<ChipControlKind>)> = samples
        .iter()
        .map(|sample| {
            (
                sample,
                parts(&sample.name),
                control_kind(&sample.name, method),
            )
        })
        .collect();
    let sample_parts: Vec<&Parts> = named
        .iter()
        .filter(|(_, _, control)| control.is_none())
        .map(|(_, parts, _)| parts)
        .collect();
    let place = antibody_place(&sample_parts);
    let mut rows = Vec::new();
    for (sample, parts, control) in &named {
        if let Some(kind) = control {
            rows.push(AtacAssignment {
                sample: sample.name.clone(),
                control_kind: Some(*kind),
                ..AtacAssignment::default()
            });
            continue;
        }
        let (antibody, group) = match place.filter(|at| *at < parts.words.len()) {
            Some(at) => {
                let mut words = parts.words.clone();
                let word = words.remove(at);
                let antibody = histone_mark(&word).unwrap_or(word);
                let group = if words.is_empty() {
                    antibody.clone()
                } else {
                    words.join("_")
                };
                (Some(antibody), group)
            }
            None => (None, parts.words.join("_")),
        };
        rows.push(AtacAssignment {
            sample: sample.name.clone(),
            group: if group.is_empty() {
                sample.name.clone()
            } else {
                group
            },
            replicate: parts.replicate.unwrap_or(0),
            antibody,
            ..AtacAssignment::default()
        });
    }
    match_controls(&mut rows);
    rows
}

/// A control's words without its control word and number, lower case: the
/// group it belongs to (`K562_input_2` → `k562`).
fn control_key(name: &str) -> String {
    let parts = parts(name);
    parts
        .words
        .iter()
        .filter(|word| !CONTROL_WORDS.contains(&word.to_ascii_lowercase().as_str()))
        .map(|word| word.to_ascii_lowercase())
        .collect::<Vec<_>>()
        .join("_")
}

/// Each sample's control: the control whose name has the sample's group,
/// replicate by replicate when the group has several; with one control,
/// every sample gets it. A sample with no match keeps none.
fn match_controls(rows: &mut [AtacAssignment]) {
    let controls: Vec<(String, String, Option<u32>)> = rows
        .iter()
        .filter(|row| row.is_control())
        .map(|row| {
            (
                row.sample.clone(),
                control_key(&row.sample),
                parts(&row.sample).replicate,
            )
        })
        .collect();
    for row in rows.iter_mut().filter(|row| !row.is_control()) {
        if controls.len() == 1 {
            row.control = Some(controls[0].0.clone());
            continue;
        }
        let group = row.group.to_ascii_lowercase();
        let words: Vec<String> = group.split('_').map(str::to_owned).collect();
        let same: Vec<&(String, String, Option<u32>)> = controls
            .iter()
            .filter(|(_, key, _)| {
                *key == group || (!key.is_empty() && words.iter().any(|word| word == key))
            })
            .collect();
        row.control = match same.as_slice() {
            [] => None,
            [one] => Some(one.0.clone()),
            several => several
                .iter()
                .find(|(_, _, replicate)| *replicate == Some(row.replicate))
                .or(several.first())
                .map(|(name, _, _)| name.clone()),
        };
    }
}

/// Number each group's replicates 1 to n, antibody by antibody, in the
/// order of the numbers the names give (names without one last): a
/// cell line's CTCF and H3K27me3 samples are numbered apart, as only one
/// antibody is analysed at a time.
fn number_replicates(rows: &mut [AtacAssignment]) {
    let mut groups = BTreeMap::<(String, String), Vec<usize>>::new();
    for (at, row) in rows.iter().enumerate().filter(|(_, row)| !row.is_control()) {
        let antibody = row.antibody.as_deref().unwrap_or("").to_ascii_lowercase();
        groups
            .entry((antibody, row.group.clone()))
            .or_default()
            .push(at);
    }
    for list in groups.values_mut() {
        list.sort_by_key(|&at| (rows[at].replicate == 0, rows[at].replicate));
        for (i, &at) in list.iter().enumerate() {
            rows[at].replicate = i as u32 + 1;
        }
    }
}

/// The sheet's rows for these samples: nf-core/chipseq's sheet as written,
/// or a sheet of the samples with group, replicate, antibody and control
/// columns (Sandhill's own kind), by the sample's name.
fn from_sheet(
    samples: &[ReadsSample],
    path: &str,
    method: ChipMethod,
) -> Result<Option<Vec<AtacAssignment>>> {
    let sheet = find::read_atac_sheet(path)?;
    if !sheet.assignments.is_empty() {
        let mut rows = sheet.assignments;
        for row in rows.iter_mut().filter(|row| row.is_control()) {
            row.control_kind = control_kind(&row.sample, method).or(Some(method.control_kind()));
        }
        let names: HashMap<String, &ReadsSample> = samples
            .iter()
            .map(|sample| (sample.name.to_ascii_lowercase(), sample))
            .collect();
        rows.retain(|row| names.contains_key(&row.sample.to_ascii_lowercase()));
        return Ok(Some(rows));
    }
    let ReadsSheet::Conditions {
        samples: ids,
        columns,
        rows,
    } = sheet.sheet
    else {
        return Ok(None);
    };
    let column = |name: &str| {
        columns
            .iter()
            .position(|c| c.trim().eq_ignore_ascii_case(name))
    };
    let (group, replicate, antibody, control) = (
        column("group"),
        column("replicate"),
        column("antibody"),
        column("control"),
    );
    if group.is_none() && antibody.is_none() {
        return Ok(None);
    }
    let by_name: HashMap<String, Vec<String>> = ids
        .iter()
        .map(|id| find::sample_name(id).to_ascii_lowercase())
        .zip(rows)
        .collect();
    let mut out = Vec::new();
    for sample in samples {
        let Some(row) = by_name.get(&sample.name.to_ascii_lowercase()) else {
            continue;
        };
        let cell = |col: Option<usize>| {
            col.and_then(|col| row.get(col))
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
        };
        let antibody_cell = cell(antibody);
        let kind = antibody_cell
            .as_deref()
            .and_then(|value| control_kind(value, method))
            .or_else(|| {
                (antibody_cell.is_none() && cell(group).is_none())
                    .then(|| control_kind(&sample.name, method))
                    .flatten()
            });
        if let Some(kind) = kind {
            out.push(AtacAssignment {
                sample: sample.name.clone(),
                control_kind: Some(kind),
                ..AtacAssignment::default()
            });
            continue;
        }
        out.push(AtacAssignment {
            sample: sample.name.clone(),
            group: cell(group).unwrap_or_else(|| sample.name.clone()),
            replicate: cell(replicate).and_then(|n| n.parse().ok()).unwrap_or(0),
            antibody: antibody_cell.map(|value| histone_mark(&value).unwrap_or(value)),
            control: cell(control).map(|value| find::sample_name(&value)),
            ..AtacAssignment::default()
        });
    }
    if control.is_none() {
        match_controls(&mut out);
    }
    Ok(Some(out))
}

/// The first read's length of each sample, the shortest over its lanes'
/// first files.
fn read_lengths(samples: &[ReadsSample]) -> Vec<(String, u32)> {
    samples
        .iter()
        .filter_map(|sample| {
            let shortest = sample
                .lanes
                .iter()
                .filter_map(|lane| check::read_length(Path::new(&lane.read1.path)))
                .min()?;
            Some((sample.name.clone(), shortest))
        })
        .collect()
}

/// How many times the size of the other file of a pair, with reads as
/// long, says it holds more reads. The two ends of the same reads hold as
/// many, and their files differ by a few percent (R1881_AR_rep2's 1.9 and
/// 1.92 GB).
const ENDS_SIZE_RATIO: f64 = 1.5;

/// Samples whose two files are named `_1` and `_2` but whose "ends" differ
/// in read length, or in size with reads as long, so in number of reads:
/// likely two replicates (as ENCODE's CTCF files named so), said with an
/// offer to read them as two samples (Juanjose, 2026-12-09, Q1109).
pub(crate) fn ends_differ(samples: &[ReadsSample]) -> Vec<(String, String)> {
    let file_name = |path: &str| {
        Path::new(path).file_name().map_or_else(
            || path.to_owned(),
            |name| name.to_string_lossy().into_owned(),
        )
    };
    let mut found = Vec::new();
    for sample in samples.iter().filter(|sample| sample.included) {
        for lane in &sample.lanes {
            let Some(read2) = &lane.read2 else {
                continue;
            };
            let (one, two) = (&lane.read1, read2);
            if !find::numbered_end(&one.path) || !find::numbered_end(&two.path) {
                continue;
            }
            let (first, second) = (file_name(&one.path), file_name(&two.path));
            let detail = match (
                check::read_length(Path::new(&one.path)),
                check::read_length(Path::new(&two.path)),
            ) {
                (Some(a), Some(b)) if a != b => Some(format!(
                    "{first}’s reads are {a} bases long and {second}’s {b}"
                )),
                (Some(_), Some(_)) => {
                    let (small, large) = if one.bytes <= two.bytes {
                        ((&first, one.bytes), (&second, two.bytes))
                    } else {
                        ((&second, two.bytes), (&first, one.bytes))
                    };
                    let ratio = large.1 as f64 / small.1.max(1) as f64;
                    (ratio >= ENDS_SIZE_RATIO).then(|| {
                        format!(
                            "{} is {ratio:.1} times the size of {} with reads as long, so it holds more reads",
                            large.0, small.0
                        )
                    })
                }
                _ => None,
            };
            if let Some(detail) = detail {
                found.push((
                    sample.name.clone(),
                    format!(
                        "{}’s files may be two samples, not the two ends of the same reads: {detail}. The two ends of the same reads are as long and as many.",
                        sample.name
                    ),
                ));
                break;
            }
        }
    }
    found
}

/// Your reads' guesses for ChIP-seq. `antibody` picks the antibody the
/// analysis is about; else the first found. Samples of other antibodies,
/// controls no kept sample uses, and samples whose reads are too short for
/// BWA are unticked, each with its reason.
pub(crate) fn suggest(
    samples: &[ReadsSample],
    sample_sheet: Option<&str>,
    method: ChipMethod,
    antibody: Option<&str>,
) -> Result<ChipSuggestion> {
    let mut from_sheet = false;
    let mut rows = match sample_sheet {
        Some(path) => match from_sheet_rows(samples, path, method)? {
            Some(rows) => {
                from_sheet = true;
                rows
            }
            None => guess(samples, method),
        },
        None => guess(samples, method),
    };
    // A file the sheet doesn't name is guessed.
    if from_sheet {
        let named: std::collections::HashSet<String> = rows
            .iter()
            .map(|row| row.sample.to_ascii_lowercase())
            .collect();
        let rest: Vec<ReadsSample> = samples
            .iter()
            .filter(|sample| !named.contains(&sample.name.to_ascii_lowercase()))
            .cloned()
            .collect();
        if !rest.is_empty() {
            rows.extend(guess(&rest, method));
        }
    }
    number_replicates(&mut rows);
    let mut antibodies: Vec<String> = Vec::new();
    for row in &rows {
        if let Some(name) = &row.antibody
            && !antibodies
                .iter()
                .any(|known| known.eq_ignore_ascii_case(name))
        {
            antibodies.push(name.clone());
        }
    }
    let chosen = antibody
        .and_then(|asked| {
            antibodies
                .iter()
                .find(|known| known.eq_ignore_ascii_case(asked))
        })
        .or(antibodies.first())
        .cloned()
        .unwrap_or_default();
    let mut unticked = Vec::new();
    for row in rows.iter().filter(|row| !row.is_control()) {
        if let Some(other) = row
            .antibody
            .as_ref()
            .filter(|name| !chosen.is_empty() && !name.eq_ignore_ascii_case(&chosen))
        {
            unticked.push((
                row.sample.clone(),
                format!("Its antibody is {other}; this analysis is about {chosen}."),
            ));
        }
    }
    let included: Vec<&ReadsSample> = samples.iter().filter(|sample| sample.included).collect();
    let lengths = read_lengths(&included.iter().map(|s| (*s).clone()).collect::<Vec<_>>());
    // The 30-base line is BWA's, ChIP-seq's aligner; Bowtie2 places the
    // 25-base reads CUT&RUN and CUT&Tag often have (Juanjose, 2026-12-09).
    let shortest = if method.is_cut() { 0 } else { SHORTEST_READ };
    for (sample, length) in &lengths {
        if *length < shortest && !unticked.iter().any(|(name, _)| name == sample) {
            unticked.push((
                sample.clone(),
                format!(
                    "{sample}’s reads are {length} bases long. BWA can’t place reads shorter than about {SHORTEST_READ} bases, so none of them would be left."
                ),
            ));
        }
    }
    // nf-core/cutandrun takes paired-end reads only: a study with some
    // single-end files leaves those out, each with nf-core's sentence; one
    // with none paired is refused in Your reads and the review instead.
    if method.is_cut() {
        let single: Vec<&&ReadsSample> = included.iter().filter(|sample| !paired(sample)).collect();
        if single.len() < included.len() {
            for sample in single {
                if !unticked.iter().any(|(name, _)| *name == sample.name) {
                    unticked.push((sample.name.clone(), single_end_reason(&sample.name)));
                }
            }
        }
    }
    let kept_controls: std::collections::HashSet<String> = rows
        .iter()
        .filter(|row| !row.is_control() && !unticked.iter().any(|(name, _)| *name == row.sample))
        .filter_map(|row| row.control.as_ref().map(|c| c.to_ascii_lowercase()))
        .collect();
    let what = if chosen.is_empty() {
        "kept".to_owned()
    } else {
        chosen.clone()
    };
    for row in rows.iter().filter(|row| row.is_control()) {
        if !kept_controls.contains(&row.sample.to_ascii_lowercase())
            && rows.iter().any(|other| !other.is_control())
        {
            unticked.push((
                row.sample.clone(),
                format!("{} is no {what} sample’s control.", row.sample),
            ));
        }
    }
    let nothing_guessed = !from_sheet
        && rows
            .iter()
            .all(|row| row.antibody.is_none() && !row.is_control());
    let target = guess_target(&chosen);
    Ok(ChipSuggestion {
        assignments: rows,
        antibodies,
        choice: ChipChoice {
            method,
            antibody: chosen,
            target,
            spike_in: Default::default(),
        },
        unticked,
        read_lengths: lengths,
        nothing_guessed,
        ends_differ: ends_differ(samples),
    })
}

/// Every lane of the sample has a read 2.
pub(crate) fn paired(sample: &ReadsSample) -> bool {
    !sample.lanes.is_empty() && sample.lanes.iter().all(|lane| lane.read2.is_some())
}

/// nf-core/cutandrun's own words for a single-end sample (plan section 4).
pub(crate) fn single_end_reason(sample: &str) -> String {
    format!(
        "{sample} has a read 1 and no read 2. nf-core/cutandrun takes paired-end reads only: “This pipeline does not support single-end reads.”"
    )
}

fn from_sheet_rows(
    samples: &[ReadsSample],
    path: &str,
    method: ChipMethod,
) -> Result<Option<Vec<AtacAssignment>>> {
    from_sheet(samples, path, method)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use sandhill_proto::{ReadsFile, ReadsLane};

    /// A library's kind from its name (Q1229): input and WCE are Input DNA
    /// for every method, so a CUT&RUN study with Inputs finds its peaks
    /// with MACS2; control and ctrl keep the method's kind.
    #[test]
    fn input_and_wce_are_input_dna_for_every_method() {
        use ChipMethod::*;
        for method in [ChipSeq, CutRun, CutTag] {
            assert_eq!(
                control_kind("R1881_Input_rep1", method),
                Some(ChipControlKind::InputDna)
            );
            assert_eq!(
                control_kind("K562_WCE_1", method),
                Some(ChipControlKind::InputDna)
            );
            assert_eq!(
                control_kind("K562_IgG_rep1", method),
                Some(ChipControlKind::Igg)
            );
            assert_eq!(
                control_kind("Ctrl_rep1", method),
                Some(method.control_kind())
            );
            assert_eq!(control_kind("R1881_rep1", method), None);
        }
    }

    fn sample(name: &str) -> ReadsSample {
        ReadsSample {
            name: name.into(),
            included: true,
            lanes: vec![ReadsLane {
                lane: "1".into(),
                run: None,
                read1: ReadsFile {
                    path: format!("/nowhere/{name}_R1.fastq.gz"),
                    bytes: 1,
                },
                read2: None,
            }],
            sample_name: None,
            kit: None,
            expected_cells: None,
        }
    }

    fn rows(names: &[&str]) -> ChipSuggestion {
        let samples: Vec<_> = names.iter().map(|name| sample(name)).collect();
        suggest(&samples, None, ChipMethod::ChipSeq, None).unwrap()
    }

    fn row<'a>(s: &'a ChipSuggestion, name: &str) -> &'a AtacAssignment {
        s.assignments.iter().find(|row| row.sample == name).unwrap()
    }

    /// A FASTQ file of `reads` reads of `length` bases.
    fn fastq(folder: &Path, name: &str, reads: usize, length: usize) -> ReadsFile {
        let path = folder.join(name);
        let mut text = String::new();
        for n in 0..reads {
            text.push_str(&format!(
                "@read{n}\n{}\n+\n{}\n",
                "A".repeat(length),
                "I".repeat(length)
            ));
        }
        std::fs::write(&path, &text).unwrap();
        ReadsFile {
            path: path.to_string_lossy().into_owned(),
            bytes: text.len() as u64,
        }
    }

    fn pair(name: &str, read1: ReadsFile, read2: ReadsFile) -> ReadsSample {
        let mut sample = sample(name);
        sample.lanes[0].read1 = read1;
        sample.lanes[0].read2 = Some(read2);
        sample
    }

    #[test]
    fn cut_and_run_keeps_25_base_reads_and_leaves_out_single_end_files() {
        let folder = tempfile::tempdir().unwrap();
        let at = folder.path();
        // The Henikoff lab's 2x25 K562 CUT&RUN: Bowtie2 places these reads.
        let ctcf = pair(
            "K562_CTCF_rep1",
            fastq(at, "K562_CTCF_rep1_R1.fastq", 20, 25),
            fastq(at, "K562_CTCF_rep1_R2.fastq", 20, 25),
        );
        let igg = pair(
            "K562_IgG_rep1",
            fastq(at, "K562_IgG_rep1_R1.fastq", 20, 25),
            fastq(at, "K562_IgG_rep1_R2.fastq", 20, 25),
        );
        let mut single = sample("K562_CTCF_rep2");
        single.lanes[0].read1 = fastq(at, "K562_CTCF_rep2_R1.fastq", 20, 25);
        let both = [ctcf.clone(), igg.clone(), single];
        for method in [ChipMethod::CutRun, ChipMethod::CutTag] {
            let s = suggest(&both, None, method, None).unwrap();
            assert_eq!(
                s.unticked,
                vec![(
                    "K562_CTCF_rep2".to_owned(),
                    single_end_reason("K562_CTCF_rep2")
                )],
                "{method:?}"
            );
            assert_eq!(
                row(&s, "K562_IgG_rep1").control_kind,
                Some(ChipControlKind::Igg)
            );
        }
        // ChIP-seq keeps BWA's line: the same reads are too short.
        let s = suggest(&both[..2], None, ChipMethod::ChipSeq, None).unwrap();
        assert!(
            s.unticked
                .iter()
                .any(|(name, why)| name == "K562_CTCF_rep1" && why.contains("BWA"))
        );
        // A study with nothing paired is refused elsewhere, not unticked.
        let mut alone = sample("HeLa_K27me3_1");
        alone.lanes[0].read1 = fastq(at, "HeLa_K27me3_1_R1.fastq", 20, 50);
        let s = suggest(&[alone], None, ChipMethod::CutRun, None).unwrap();
        assert!(s.unticked.is_empty());
    }

    #[test]
    fn numbered_ends_that_differ_are_offered_as_two_samples() {
        let folder = tempfile::tempdir().unwrap();
        let at = folder.path();
        // ENCODE's GM12878 CTCF replicates, named _1 and _2: 36 and 100 bases.
        let lengths = pair(
            "GM12878_CTCF",
            fastq(at, "GM12878_CTCF_1.fastq", 20, 36),
            fastq(at, "GM12878_CTCF_2.fastq", 20, 100),
        );
        // As long, but one holds three times the reads.
        let counts = pair(
            "K562_input",
            fastq(at, "K562_input_1.fastq", 30, 36),
            fastq(at, "K562_input_2.fastq", 90, 36),
        );
        // SRA's two ends of the same reads.
        let ends = pair(
            "SRR28491387",
            fastq(at, "SRR28491387_1.fastq", 40, 51),
            fastq(at, "SRR28491387_2.fastq", 40, 51),
        );
        // R1 and R2 always name two ends, whatever their lengths.
        let named = pair(
            "LNCaP_AR",
            fastq(at, "LNCaP_AR_R1.fastq", 20, 26),
            fastq(at, "LNCaP_AR_R2.fastq", 20, 90),
        );
        let found = ends_differ(&[lengths, counts, ends, named]);
        let names: Vec<&str> = found.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["GM12878_CTCF", "K562_input"]);
        assert_eq!(
            found[0].1,
            "GM12878_CTCF’s files may be two samples, not the two ends of the same reads: GM12878_CTCF_1.fastq’s reads are 36 bases long and GM12878_CTCF_2.fastq’s 100. The two ends of the same reads are as long and as many."
        );
        assert!(
            found[1].1.contains(
                "K562_input_2.fastq is 3.0 times the size of K562_input_1.fastq with reads as long, so it holds more reads."
            ),
            "{}",
            found[1].1
        );
    }

    #[test]
    fn numbered_ends_are_bare_numbers_not_r1_and_r2() {
        assert!(find::numbered_end("/reads/GM12878_CTCF_1.fastq.gz"));
        assert!(find::numbered_end("/reads/SRR28491387_2.fq.gz"));
        assert!(find::numbered_end("/reads/K562.input.1.fastq"));
        assert!(find::numbered_end("/reads/K562_input_1_001.fastq.gz"));
        assert!(!find::numbered_end("/reads/LNCaP_AR_R1.fastq.gz"));
        assert!(!find::numbered_end("/reads/LNCaP_AR_R2_001.fastq.gz"));
        assert!(!find::numbered_end("/reads/K562_CTCF_rep1.fastq.gz"));
        assert!(!find::numbered_end("/reads/K562_CTCF_3.fastq.gz"));
        assert!(!find::numbered_end("/reads/notes_1.txt"));
    }

    #[test]
    fn histone_marks_are_named_in_full_and_sorted_by_encodes_lists() {
        assert_eq!(histone_mark("K27me3").as_deref(), Some("H3K27me3"));
        assert_eq!(histone_mark("h3k4me3").as_deref(), Some("H3K4me3"));
        assert_eq!(histone_mark("H4K20me1").as_deref(), Some("H4K20me1"));
        assert_eq!(histone_mark("CTCF"), None);
        assert_eq!(histone_mark("KLF4"), None);
        assert_eq!(histone_mark("K562"), None);
        assert_eq!(guess_target("H3K27me3"), ChipTarget::BroadMark);
        assert_eq!(guess_target("K27me3"), ChipTarget::BroadMark);
        assert_eq!(guess_target("H3K9me3"), ChipTarget::BroadMark);
        assert_eq!(guess_target("H3K27ac"), ChipTarget::SharpMark);
        assert_eq!(guess_target("H3K4me3"), ChipTarget::SharpMark);
        assert_eq!(guess_target("H3K18ac"), ChipTarget::SharpMark);
        assert_eq!(guess_target("AR"), ChipTarget::Factor);
        assert_eq!(guess_target("CTCF"), ChipTarget::Factor);
    }

    #[test]
    fn the_shared_word_is_the_antibody_and_each_group_gets_its_input() {
        let s = rows(&[
            "Veh_AR_1",
            "Veh_AR_2",
            "R1881_AR_1",
            "R1881_AR_2",
            "Veh_input",
            "R1881_input",
        ]);
        assert_eq!(s.antibodies, vec!["AR".to_owned()]);
        assert_eq!(s.choice.target, ChipTarget::Factor);
        let veh = row(&s, "Veh_AR_2");
        assert_eq!((veh.group.as_str(), veh.replicate), ("Veh", 2));
        assert_eq!(veh.control.as_deref(), Some("Veh_input"));
        assert_eq!(
            row(&s, "R1881_AR_1").control.as_deref(),
            Some("R1881_input")
        );
        assert_eq!(
            row(&s, "Veh_input").control_kind,
            Some(ChipControlKind::InputDna)
        );
        assert!(s.unticked.is_empty());
    }

    #[test]
    fn two_antibodies_pick_the_first_and_untick_the_other_and_unused_inputs() {
        let s = rows(&[
            "K562_CTCF_1",
            "K562_CTCF_2",
            "GM12878_CTCF_1",
            "GM12878_CTCF_2",
            "K562_K27me3_1",
            "GM12878_K27me3_1",
            "K562_input_1",
            "K562_input_2",
            "K562_input_3",
            "GM12878_input_1",
        ]);
        assert_eq!(s.antibodies, vec!["CTCF".to_owned(), "H3K27me3".to_owned()]);
        assert_eq!(s.choice.antibody, "CTCF");
        assert_eq!(
            row(&s, "K562_CTCF_2").control.as_deref(),
            Some("K562_input_2")
        );
        assert_eq!(
            row(&s, "GM12878_CTCF_2").control.as_deref(),
            Some("GM12878_input_1")
        );
        let unticked: Vec<&str> = s.unticked.iter().map(|(name, _)| name.as_str()).collect();
        assert!(unticked.contains(&"K562_K27me3_1"));
        assert!(unticked.contains(&"K562_input_3"));
        assert!(!unticked.contains(&"K562_input_1"));
        // Each antibody's replicates are numbered apart, so the CTCF
        // samples keep 1 and 2 beside K562's H3K27me3 (the ENCODE run of
        // 2026-12-08 refused "replicate 2" alone in K562).
        assert_eq!(row(&s, "K562_CTCF_1").replicate, 1);
        assert_eq!(row(&s, "K562_CTCF_2").replicate, 2);
        assert_eq!(row(&s, "K562_K27me3_1").replicate, 1);
    }

    #[test]
    fn one_input_serves_every_sample_and_names_without_words_guess_nothing() {
        let s = rows(&["DMSO_H3K27me3_1", "EZH2i_H3K27me3_1", "IgG_1"]);
        assert_eq!(
            row(&s, "EZH2i_H3K27me3_1").control.as_deref(),
            Some("IgG_1")
        );
        assert_eq!(row(&s, "IgG_1").control_kind, Some(ChipControlKind::Igg));
        assert_eq!(s.choice.target, ChipTarget::BroadMark);
        let s = rows(&["ENCFF201CTA", "ENCFF202CTB"]);
        assert!(s.nothing_guessed);
        assert!(s.antibodies.is_empty());
        assert!(s.assignments.iter().all(|row| row.control.is_none()));
    }

    proptest! {
        /// The guesses never pair a sample with itself or with another sample,
        /// and never make a control of a name without a control word.
        #[test]
        fn a_sample_is_paired_only_with_a_control(
            names in prop::collection::btree_set("[A-Za-z0-9]{1,6}(_(input|IgG|ctrl|[A-Za-z0-9]{1,5})){0,2}(_[0-9]{1,2})?", 1..12)
        ) {
            let samples: Vec<_> = names.iter().map(|name| sample(name)).collect();
            let s = suggest(&samples, None, ChipMethod::ChipSeq, None).unwrap();
            for row in &s.assignments {
                if let Some(control) = &row.control {
                    prop_assert_ne!(control, &row.sample);
                    let other = s.assignments.iter().find(|other| &other.sample == control);
                    prop_assert!(other.is_some_and(AtacAssignment::is_control));
                }
                if row.is_control() {
                    prop_assert!(control_kind(&row.sample, ChipMethod::ChipSeq).is_some());
                    prop_assert!(row.control.is_none());
                }
            }
        }

        /// Whatever mix of cell lines, antibodies and replicate numbers a
        /// folder has, the samples kept for the antibody chosen number each
        /// group's replicates 1 to n (the ENCODE run of 2026-12-08 found
        /// K562's CTCF numbered after its H3K27me3).
        #[test]
        fn each_groups_replicates_are_one_to_n_for_the_antibody_chosen(
            files in prop::collection::btree_set(
                (0usize..3, 0usize..3, 1u32..5),
                1..16,
            ),
            chosen in 0usize..3,
        ) {
            const GROUPS: [&str; 3] = ["K562", "GM12878", "HepG2"];
            const ANTIBODIES: [&str; 3] = ["CTCF", "H3K27me3", "H3K4me3"];
            let mut names: Vec<String> = files
                .iter()
                .map(|&(g, a, n)| format!("{}_{}_rep{n}", GROUPS[g], ANTIBODIES[a]))
                .collect();
            names.extend(GROUPS.iter().map(|g| format!("{g}_input_rep1")));
            let samples: Vec<_> = names.iter().map(|name| sample(name)).collect();
            let antibody = ANTIBODIES[chosen];
            let s = suggest(&samples, None, ChipMethod::ChipSeq, Some(antibody)).unwrap();
            let unticked: Vec<&str> = s.unticked.iter().map(|(n, _)| n.as_str()).collect();
            let mut groups = BTreeMap::<&str, Vec<u32>>::new();
            for row in s.assignments.iter().filter(|row| {
                !row.is_control()
                    && !unticked.contains(&row.sample.as_str())
                    && row.antibody.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(&s.choice.antibody))
            }) {
                groups.entry(row.group.as_str()).or_default().push(row.replicate);
            }
            for (group, mut replicates) in groups {
                replicates.sort_unstable();
                let expected: Vec<u32> = (1..=replicates.len() as u32).collect();
                prop_assert_eq!(&replicates, &expected, "group {}", group);
            }
        }
    }
}
