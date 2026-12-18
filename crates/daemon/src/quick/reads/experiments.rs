//! Several unrelated experiments in one reads folder (Juanjose,
//! 2026-12-17, Q1448–Q1455; `docs/design/experiment-groups-plan.md`):
//! each sample's experiment guessed for Your reads to confirm, the quick
//! check and Read quality made within each experiment, each experiment's
//! counts added up from its own samples (`adding`), and at the run's last
//! step one ordinary Bulk RNA-seq analysis made for each (`analyses`).

pub(crate) mod adding;
pub(crate) mod alike;
pub(crate) mod analyses;
#[cfg(test)]
mod made_tests;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap};
use std::path::{Component, Path};

use anyhow::{Result, ensure};
use sandhill_proto::{ExperimentsFrom, ExperimentsGuess, ReadsSample, ReadsSelection};

use super::find;

/// An experiment's name becomes a folder's: of its analysis, and of its
/// table in the run.
const LONGEST_NAME: usize = 80;

/// The names' separators, as Fill from Names… splits names into parts.
const SEPARATORS: [char; 3] = ['_', '-', '.'];

/// Each sample's experiment, guessed in the plan's order (section 3.1):
/// folders that each hold several samples, then a sample sheet's
/// Experiment, Project or Sample_Project column, then the first part of
/// the names. Empty when the reads look like one experiment.
pub(crate) fn suggest(samples: &[ReadsSample], sheet: Option<&str>) -> ExperimentsGuess {
    by_folders(samples)
        .or_else(|| {
            let path = crate::quick::folder::table_path(sheet?).ok()?;
            by_sheet(samples, &find::sheet_rows(&path).ok()?)
        })
        .or_else(|| by_names(samples))
        .unwrap_or_default()
}

/// The deepest folder that holds every one of `folders`.
fn common_folder<'a>(folders: &[&'a Path]) -> Option<&'a Path> {
    let mut common = *folders.first()?;
    for folder in &folders[1..] {
        while !folder.starts_with(common) {
            common = common.parent()?;
        }
    }
    Some(common)
}

/// Folders right under the one holding all the reads, each holding the
/// files of two or more samples (`LNCaP_DHT/`, `MCF7_siTP53/`, or a
/// facility's `Project_X/Sample_Y/`): each is an experiment. A sample
/// whose files sit in two of them, or right in the reads folder, leaves
/// the guess to the next way.
fn by_folders(samples: &[ReadsSample]) -> Option<ExperimentsGuess> {
    let parents: Vec<Vec<&Path>> = samples
        .iter()
        .map(|sample| {
            sample
                .lanes
                .iter()
                .flat_map(|lane| lane.files())
                .filter_map(|file| Path::new(&file.path).parent())
                .collect()
        })
        .collect();
    let all: Vec<&Path> = parents.iter().flatten().copied().collect();
    let root = common_folder(&all)?;
    let mut rows = Vec::with_capacity(samples.len());
    for (sample, parents) in samples.iter().zip(&parents) {
        let mut top = None;
        for parent in parents {
            let Some(Component::Normal(name)) = parent.strip_prefix(root).ok()?.components().next()
            else {
                return None;
            };
            let name = name.to_str()?;
            if top.is_some_and(|top| top != name) {
                return None;
            }
            top = Some(name);
        }
        rows.push((sample.name.as_str(), top?));
    }
    in_sets(&rows, ExperimentsFrom::Folders)
}

/// Two or more sets of at least two samples each: each set an experiment.
fn in_sets(rows: &[(&str, &str)], from: ExperimentsFrom) -> Option<ExperimentsGuess> {
    let mut sizes = BTreeMap::<&str, usize>::new();
    for (_, set) in rows {
        *sizes.entry(set).or_default() += 1;
    }
    if sizes.len() < 2 || sizes.values().any(|n| *n < 2) {
        return None;
    }
    let samples: BTreeMap<String, String> = rows
        .iter()
        .filter_map(|(sample, set)| Some(((*sample).to_owned(), usable_name(set)?)))
        .collect();
    (samples.len() == rows.len()).then_some(ExperimentsGuess {
        from: Some(from),
        samples,
    })
}

/// A name with only its letters and digits, in lower case, as a sheet's
/// names are matched to the samples.
fn plain(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// A sample sheet's Experiment, Project or Sample_Project column (any
/// case), matched to the samples by name, then alike apart from case and
/// punctuation when only one sample is. Two or more experiments are needed.
fn by_sheet(samples: &[ReadsSample], rows: &[Vec<String>]) -> Option<ExperimentsGuess> {
    let (header, rows) = rows.split_first()?;
    let keys: Vec<String> = header
        .iter()
        .map(|key| key.trim().to_ascii_lowercase())
        .collect();
    let sample = keys
        .iter()
        .position(|key| matches!(key.as_str(), "sample" | "sample_id" | "sample_name"))?;
    let column = keys
        .iter()
        .position(|key| matches!(key.as_str(), "experiment" | "project" | "sample_project"))?;
    let mut named = HashMap::<String, String>::new();
    for row in rows {
        let (Some(name), Some(experiment)) = (row.get(sample), row.get(column)) else {
            continue;
        };
        let experiment = experiment.trim();
        if !name.trim().is_empty() && !experiment.is_empty() {
            named
                .entry(find::sample_name(name))
                .or_insert_with(|| experiment.to_owned());
        }
    }
    let mut guess = ExperimentsGuess {
        from: Some(ExperimentsFrom::Sheet),
        samples: BTreeMap::new(),
    };
    for row in samples {
        let found = named.get(&row.name).or_else(|| {
            let key = plain(&row.name);
            let mut alike = named.iter().filter(|(name, _)| plain(name) == key);
            match (alike.next(), alike.next()) {
                (Some((_, experiment)), None) => Some(experiment),
                _ => None,
            }
        });
        if let Some(name) = found.and_then(|name| usable_name(name)) {
            guess.samples.insert(row.name.clone(), name);
        }
    }
    let mut experiments: Vec<&String> = guess.samples.values().collect();
    experiments.sort();
    experiments.dedup();
    (experiments.len() >= 2).then_some(guess)
}

/// A name's last part without its replicate number: `veh_1` is `veh`,
/// `siNT_rep2` is `siNT`, `3` is empty.
fn without_replicate(rest: &str) -> &str {
    let mut rest = rest.trim_end_matches(|c: char| c.is_ascii_digit());
    for word in ["replicate", "rep", "r"] {
        let lower = rest.to_ascii_lowercase();
        if let Some(stem) = lower.strip_suffix(word)
            && (stem.is_empty() || stem.ends_with(SEPARATORS))
        {
            rest = &rest[..stem.len()];
            break;
        }
    }
    rest.trim_end_matches(SEPARATORS)
}

/// The first part of the names (up to `_`, `-` or `.`), when it splits the
/// samples into two or more sets of at least two, and the rest of the name
/// names two or more groups inside each set (`LNCaP_veh_1`, `LNCaP_DHT_1`,
/// `MCF7_siNT_1`, `MCF7_siTP53_1`). Names whose rest is only a replicate
/// (`KO_1`, `KO_2`, `WT_1`) are groups of one experiment, and a first part
/// of digits alone (a date or a run number) is a batch, so neither is
/// taken for experiments.
fn by_names(samples: &[ReadsSample]) -> Option<ExperimentsGuess> {
    let mut rows = Vec::with_capacity(samples.len());
    let mut groups = BTreeMap::<&str, Vec<String>>::new();
    for sample in samples {
        let (first, rest) = sample.name.split_once(SEPARATORS)?;
        if first.is_empty() || rest.is_empty() || first.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        rows.push((sample.name.as_str(), first));
        let group = without_replicate(rest).to_ascii_lowercase();
        let set = groups.entry(first).or_default();
        if !set.contains(&group) {
            set.push(group);
        }
    }
    if groups.values().any(|groups| groups.len() < 2) {
        return None;
    }
    in_sets(&rows, ExperimentsFrom::Names)
}

/// The name as an experiment's, or none when it can't name a folder.
fn usable_name(name: &str) -> Option<String> {
    let name = name.trim();
    check_name(name).ok()?;
    Some(name.to_owned())
}

/// An experiment's name names folders: its analysis, its table in the run.
pub(crate) fn check_name(name: &str) -> Result<()> {
    ensure!(!name.trim().is_empty(), "Give the experiment a name.");
    ensure!(
        name.chars().count() <= LONGEST_NAME,
        "An experiment’s name can have up to {LONGEST_NAME} characters."
    );
    ensure!(
        !name.starts_with('.')
            && !name.contains(['/', '\\', ':'])
            && !name.chars().any(char::is_control),
        "“{name}” can’t name an experiment: it becomes a folder’s name, so leave out / \\ : and a dot at the start."
    );
    Ok(())
}

/// Each sample's experiment in its settled form before the samples are
/// saved: trimmed, one spelling for names alike apart from case, checked
/// as a folder's name. With every counted sample in one experiment, or
/// none in any, the reads are one experiment, as they were before. Only
/// a Bulk RNA-seq analysis made from data has experiments (`allowed`):
/// ATAC-seq, ChIP-seq and single-cell have none yet (section 6), and an
/// analysis made from a plan is about one experiment (Into the Plan… is
/// phase 3).
pub(crate) fn normalise(selection: &mut ReadsSelection, allowed: bool) -> Result<()> {
    let mut spelled = HashMap::<String, String>::new();
    for sample in &mut selection.samples {
        let Some(name) = sample.experiment.take() else {
            continue;
        };
        let name = name.trim();
        if !allowed || name.is_empty() {
            continue;
        }
        check_name(name)?;
        let name = spelled
            .entry(name.to_lowercase())
            .or_insert_with(|| name.to_owned());
        sample.experiment = Some(name.clone());
    }
    if !selection.has_experiments() {
        for sample in &mut selection.samples {
            sample.experiment = None;
        }
    }
    Ok(())
}

/// Each sample's experiment in the project's record, for the checks made
/// within each (empty for a folder of one experiment).
pub(crate) fn of_project(project: &Path) -> HashMap<String, String> {
    crate::quick::guided::read(project)
        .ok()
        .and_then(|analysis| analysis.reads)
        .map(|reads| of_samples(&reads.selection))
        .unwrap_or_default()
}

/// Each counted sample's experiment for the checks made within each:
/// `""` for a sample in no experiment, and for every sample of a folder of
/// one experiment.
pub(crate) fn of_samples(selection: &ReadsSelection) -> HashMap<String, String> {
    let several = selection.has_experiments();
    selection
        .samples
        .iter()
        .map(|sample| {
            let experiment = if several {
                sample.experiment.clone().unwrap_or_default()
            } else {
                String::new()
            };
            (sample.name.clone(), experiment)
        })
        .collect()
}
