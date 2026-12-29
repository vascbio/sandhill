//! The RT-qPCR record: the exports found, linked and read; the person's
//! changes kept apart and applied on top of what was read, in a fixed order
//! (each plate's swap and target, the tables' columns, then the wells), so
//! reading the files again gives the same plates; and each step saved.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use sandhill_proto::bench_samples::{BenchSample, remembered};
use sandhill_proto::*;

use super::super::{bench_samples, guided};
use super::checks::{self, MELT, median, plate_name};
use super::reread::out_of_date;
use super::{calibrate, plan, read, standards};

/// Folders below the chosen one that are looked through.
const DEPTH: usize = 6;

// ---- Finding and making ------------------------------------------------

pub(crate) fn find(folder: &Path) -> Result<QpcrFound> {
    let folder = folder.canonicalize()?;
    ensure!(
        folder.is_dir(),
        "Choose a folder of a PCR machine's exports."
    );
    let mut found = QpcrFound::default();
    visit(&folder, &folder, 0, &mut found)?;
    found.exports.sort_by(|a, b| a.relative.cmp(&b.relative));
    found.aside.sort_by(|a, b| a.file.cmp(&b.file));
    Ok(found)
}

fn visit(root: &Path, folder: &Path, depth: usize, found: &mut QpcrFound) -> Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_dir() {
            if depth < DEPTH && !path.join(GUIDED_RECORD).is_file() {
                visit(root, &path, depth + 1, found)?;
            }
            continue;
        }
        if !kind.is_file() {
            continue;
        }
        let relative = path
            .strip_prefix(root)?
            .to_str()
            .context("A file name isn't valid UTF-8.")?
            .to_string();
        if let Some(layout) = read::sniff(&path) {
            // A CFX's raw curves are a file of their own beside it.
            let curves = (layout == QpcrLayout::Cfx)
                .then(|| read::curves::cfx_partner(&path))
                .flatten()
                .and_then(|c| {
                    c.strip_prefix(root)
                        .ok()
                        .and_then(Path::to_str)
                        .map(str::to_owned)
                });
            let melt = (layout == QpcrLayout::Cfx)
                .then(|| read::cfx_melt_partner(&path))
                .flatten()
                .and_then(|melt| {
                    melt.strip_prefix(root)
                        .ok()
                        .and_then(Path::to_str)
                        .map(str::to_owned)
                });
            found.exports.push(QpcrCandidate {
                source: path.to_string_lossy().into_owned(),
                relative,
                bytes: entry.metadata()?.len(),
                layout,
                melt,
                curves,
            });
        } else if let Some(reason) = read::aside_reason(&path) {
            found.aside.push(QpcrAside {
                file: relative,
                reason,
            });
        }
    }
    Ok(())
}

/// Makes the analysis: the exports read first, so a file Sandhill can't
/// read stops here, then linked into `data/` (never copied) with their
/// SHA-256.
pub(crate) fn create(parent: &str, name: &str, root: &Path) -> Result<PathBuf> {
    let root = root.canonicalize()?;
    let found = find(&root)?;
    ensure!(
        !found.exports.is_empty(),
        "No PCR machine's exports were found in this folder. Sandhill reads a CFX's Quantification Cq Results, an Applied Biosystems or QuantStudio results export, a LightCycler Cp table, an RDML file, or a plain table."
    );
    let mut qpcr = GuidedQpcr {
        sources: found.exports.clone(),
        aside: found.aside,
        ..GuidedQpcr::default()
    };
    rebuild(&root, &mut qpcr)?;
    let sources = found.exports;
    guided::create_qpcr(parent, name, qpcr, |data| {
        link_exports(&root, &sources, data)
    })
}

/// Each export and its melt file linked into `data/` (never copied), with
/// its SHA-256.
fn link_exports(root: &Path, sources: &[QpcrCandidate], data: &Path) -> Result<Vec<GuidedInput>> {
    let mut inputs = Vec::new();
    let mut linked = HashSet::new();
    for export in sources {
        let files = std::iter::once(export.relative.clone())
            .chain(export.melt.clone())
            .chain(export.curves.clone());
        for relative in files {
            if !linked.insert(relative.clone()) {
                continue;
            }
            let source = root.join(&relative);
            let link = data.join(&relative);
            if let Some(parent) = link.parent() {
                fs::create_dir_all(parent)?;
            }
            symlink(&source, &link)
                .with_context(|| format!("cannot link {} into the analysis", source.display()))?;
            inputs.push(GuidedInput {
                role: GuidedInputRole::PcrExport,
                file: format!("data/{relative}"),
                sha256: guided::file_sha256(&link)?,
                source: source.to_string_lossy().into_owned(),
                bytes: Some(fs::metadata(&link)?.len()),
                downloaded: None,
                sample: None,
            });
        }
    }
    Ok(inputs)
}

/// Add the Export…: a plan made in Experiment design gets its exports,
/// linked into `data/` and read as Start an Analysis reads them (phase 5).
pub(crate) fn add_exports(project: &Path, folder: &Path) -> Result<GuidedQpcr> {
    let root = folder.canonicalize()?;
    let _guard = guided::record_lock(project)?;
    let mut analysis = read_analysis(project)?;
    ensure!(
        analysis.waits_for_bench_data(),
        "This analysis already has its exports."
    );
    let found = find(&root)?;
    ensure!(
        !found.exports.is_empty(),
        "No PCR machine's exports were found in this folder. Sandhill reads a CFX's Quantification Cq Results, an Applied Biosystems or QuantStudio results export, a LightCycler Cp table, an RDML file, or a plain table."
    );
    let mut fresh = GuidedQpcr {
        sources: found.exports.clone(),
        aside: found.aside,
        ..GuidedQpcr::default()
    };
    // Read first, so an export Sandhill can't read links nothing.
    rebuild(&root, &mut fresh)?;
    let inputs = link_exports(&root, &found.exports, &data(project))?;
    analysis.inputs = inputs;
    let qpcr = qpcr_mut(&mut analysis);
    qpcr.sources = fresh.sources;
    qpcr.aside = fresh.aside;
    qpcr.planned = plan::read_layout(project);
    rebuild(&data(project), qpcr)?;
    advance(project, analysis)
}

// ---- Reading and the person's changes ----------------------------------

fn read_plates(base: &Path, sources: &[QpcrCandidate]) -> Result<Vec<QpcrPlate>> {
    let mut plates = Vec::new();
    for export in sources {
        let path = base.join(&export.relative);
        let melt = export.melt.as_ref().map(|melt| base.join(melt));
        let file = format!("data/{}", export.relative);
        let read = read::read(&path, export.layout, &file, melt.as_deref())
            .with_context(|| format!("Sandhill couldn't read {}.", export.relative))?;
        plates.extend(read);
    }
    ensure!(!plates.is_empty(), "The exports hold no plate.");
    Ok(plates)
}

/// The wells each change touched, by plate and well.
type Changed = BTreeSet<(String, String)>;

/// The person's changes, on top of what was read.
fn apply(base: &Path, plates: &mut [QpcrPlate], edits: &QpcrEdits) -> Result<Changed> {
    let mut changed = Changed::new();
    let aside = |plate: &str| edits.set_aside.iter().any(|p| p == plate);
    for answer in edits.tables.iter().filter(|a| !aside(&a.plate)) {
        let plate = plates
            .iter_mut()
            .find(|p| p.id == answer.plate)
            .with_context(|| format!("No table {} in this analysis.", answer.plate))?;
        let relative = plate.file.strip_prefix("data/").unwrap_or(&plate.file);
        plate.wells = read::table_wells(&base.join(relative), plate.sheet.as_deref(), answer)?;
    }
    for plate in plates.iter_mut() {
        let Some(answer) = edits.plates.iter().find(|a| a.plate == plate.id) else {
            continue;
        };
        let typed = answer
            .target
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty());
        let swap = answer.swap == Some(true) && plate.swap.is_some();
        for well in &mut plate.wells {
            if swap {
                well.sample = std::mem::take(&mut well.target);
                well.target = typed.unwrap_or_default().to_string();
                // A blank keeps no sample's name.
                if well.role.is_blank() {
                    well.sample.clear();
                }
            } else if let Some(typed) = typed
                && well.target.is_empty()
            {
                well.target = typed.to_string();
            }
        }
    }
    for edit in edits.wells.iter().filter(|e| !aside(&e.plate)) {
        let plate = plates
            .iter_mut()
            .find(|p| p.id == edit.plate)
            .with_context(|| format!("No plate {} in this analysis.", edit.plate))?;
        for name in &edit.wells {
            // `A01` and `a1` are A1, as the readers name wells.
            let name = read::well_name(name).unwrap_or_else(|| name.clone());
            let well = plate
                .wells
                .iter_mut()
                .find(|w| w.well == name)
                .with_context(|| format!("No well {name} on that plate."))?;
            if let Some(sample) = &edit.sample {
                well.sample = sample.trim().to_string();
            }
            if let Some(target) = &edit.target {
                well.target = target.trim().to_string();
            }
            if let Some(role) = edit.role {
                well.role = role;
            }
            if let Some(quantity) = edit.quantity {
                well.quantity = Some(quantity);
            }
            changed.insert((plate.id.clone(), name));
        }
    }
    Ok(changed)
}

/// One spelling for names written two ways on different plates
/// ("R1881-2", "R1881_2"): the commonest, unless the person typed the
/// name themselves. Returns what was read as one.
fn one_spelling(plates: &mut [QpcrPlate], changed: &Changed) -> Vec<(String, Vec<String>)> {
    fn key(name: &str) -> String {
        name.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    }
    let mut counts: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    for plate in plates.iter() {
        for well in &plate.wells {
            if well.role == QpcrRole::Sample
                && !well.sample.is_empty()
                && !changed.contains(&(plate.id.clone(), well.well.clone()))
            {
                *counts
                    .entry(key(&well.sample))
                    .or_default()
                    .entry(well.sample.clone())
                    .or_default() += 1;
            }
        }
    }
    let mut merged = Vec::new();
    let mut rename = HashMap::new();
    for spellings in counts.values().filter(|s| s.len() > 1) {
        let (best, _) = spellings
            .iter()
            .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
            .expect("two spellings");
        let others: Vec<String> = spellings.keys().filter(|s| *s != best).cloned().collect();
        for other in &others {
            rename.insert(other.clone(), best.clone());
        }
        merged.push((best.clone(), others));
    }
    if !rename.is_empty() {
        for plate in plates.iter_mut() {
            for well in &mut plate.wells {
                if !changed.contains(&(plate.id.clone(), well.well.clone()))
                    && let Some(to) = rename.get(&well.sample)
                {
                    well.sample = to.clone();
                }
            }
        }
    }
    merged
}

/// Reads the exports from `base` (the chosen folder, or the project's
/// `data/`) and works out everything the record shows from them and the
/// person's answers: the plates, Your plates' checks, wells of another
/// target, the targets, the samples and Replicates and blanks.
fn rebuild(base: &Path, qpcr: &mut GuidedQpcr) -> Result<Changed> {
    remember_older(qpcr);
    let mut plates = read_plates(base, &qpcr.sources)?;
    plates.retain(|p| !qpcr.edits.set_aside.contains(&p.id));
    ensure!(
        !plates.is_empty(),
        "Every plate is set aside. Bring one back to go on."
    );
    for plate in &mut plates {
        plate.target_guess = plate
            .swap
            .as_ref()
            .and_then(|s| s.target_guess.clone())
            .or_else(|| read::target_from_name(file_name(&plate.file)));
    }
    // The plate layout first, so the person's changes win over it.
    let filled = plan::fill(&mut plates, &qpcr.planned);
    let changed = apply(base, &mut plates, &qpcr.edits)?;
    let merged = one_spelling(&mut plates, &changed);
    qpcr.plates = plates;
    qpcr.from_plan = filled.from_plan;
    qpcr.plan_differs = filled.differs;
    qpcr.other_targets = other_targets(qpcr);
    qpcr.calibration = calibrate::tie(qpcr);
    qpcr.plate_checks = plate_checks(qpcr, &merged);
    qpcr.plate_checks.extend(filled.checks);
    qpcr.plate_checks
        .sort_by_key(|c| c.outcome == GuidedOutcome::Pass);
    qpcr.waiting = waiting(qpcr);
    update_targets(qpcr);
    update_samples(qpcr);
    qpcr.checks = Some(checks::run(
        &qpcr.plates,
        &qpcr.targets,
        &qpcr.samples,
        &qpcr.left_out,
    ));
    Ok(changed)
}

/// Q1053: a sample with more wells of a target than the plate's other
/// samples, whose extra wells melt more than 1 °C from the target's
/// median; named after another plate's target that melts within 1 °C.
fn other_targets(qpcr: &GuidedQpcr) -> Vec<QpcrOtherTarget> {
    let answered: HashSet<&str> = qpcr
        .edits
        .plates
        .iter()
        .filter(|a| a.swap.is_some())
        .map(|a| a.plate.as_str())
        .collect();
    let mut target_melts: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    for plate in &qpcr.plates {
        for well in plate.wells.iter().filter(|w| w.role == QpcrRole::Sample) {
            if let Some(&peak) = well.melt.first() {
                target_melts.entry(&well.target).or_default().push(peak);
            }
        }
    }
    let medians: BTreeMap<&str, f64> = target_melts
        .into_iter()
        .filter_map(|(t, mut v)| median(&mut v).map(|m| (t, m)))
        .collect();
    let mut found = Vec::new();
    for plate in &qpcr.plates {
        // A plate still waiting for its swap has samples for targets.
        if plate.swap.is_some() && !answered.contains(plate.id.as_str()) {
            continue;
        }
        let mut by: BTreeMap<(&str, &str), Vec<&QpcrWell>> = BTreeMap::new();
        for well in plate.wells.iter().filter(|w| w.role == QpcrRole::Sample) {
            by.entry((&well.target, &well.sample))
                .or_default()
                .push(well);
        }
        let mut counts: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for ((target, _), wells) in &by {
            counts.entry(target).or_default().push(wells.len());
        }
        for ((target, sample), wells) in &by {
            let usual = mode(&counts[target]);
            let Some(&target_melt) = medians.get(target) else {
                continue;
            };
            if wells.len() <= usual {
                continue;
            }
            let extra = wells.len() - usual;
            // The sample's wells in groups by their melt peak: a gap of
            // more than 1 °C starts a new one. A target's own wells can
            // melt over several degrees (Kerwin's PTENP1, 76 to 85 °C),
            // so the extra wells are a group of their own size, apart
            // from the target's usual peak.
            let mut peaks: Vec<(&QpcrWell, f64)> = wells
                .iter()
                .filter_map(|w| w.melt.first().map(|p| (*w, *p)))
                .collect();
            peaks.sort_by(|a, b| a.1.total_cmp(&b.1));
            let mut groups: Vec<Vec<(&QpcrWell, f64)>> = Vec::new();
            for peak in peaks {
                match groups.last_mut() {
                    Some(group) if peak.1 - group.last().expect("never empty").1 <= MELT => {
                        group.push(peak)
                    }
                    _ => groups.push(vec![peak]),
                }
            }
            let best = groups
                .iter()
                .filter(|g| g.len() == extra)
                .filter_map(|g| {
                    let mut values: Vec<f64> = g.iter().map(|p| p.1).collect();
                    let melt = median(&mut values)?;
                    ((melt - target_melt).abs() > MELT).then(|| {
                        let guess = medians
                            .iter()
                            .filter(|(other, m)| **other != *target && (melt - **m).abs() <= MELT)
                            .min_by(|a, b| (melt - a.1).abs().total_cmp(&(melt - b.1).abs()))
                            .map(|(other, _)| other.to_string());
                        (g, melt, guess)
                    })
                })
                // A group that melts where another plate's target does
                // first, then the one farthest from this target's peak.
                .max_by(|a, b| {
                    a.2.is_some().cmp(&b.2.is_some()).then(
                        (a.1 - target_melt)
                            .abs()
                            .total_cmp(&(b.1 - target_melt).abs()),
                    )
                });
            let Some((group, melt, guess)) = best else {
                continue;
            };
            let mut named: Vec<&QpcrWell> = group.iter().map(|p| p.0).collect();
            // In the plate's own order.
            named.sort_by_key(|w| wells.iter().position(|x| std::ptr::eq(*x, *w)));
            found.push(QpcrOtherTarget {
                plate: plate.id.clone(),
                wells: named.iter().map(|w| w.well.clone()).collect(),
                sample: sample.to_string(),
                target: target.to_string(),
                melt,
                target_melt,
                guess,
            });
        }
    }
    found
}

fn mode(counts: &[usize]) -> usize {
    let mut tally: BTreeMap<usize, usize> = BTreeMap::new();
    for &c in counts {
        *tally.entry(c).or_default() += 1;
    }
    tally
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
        .map_or(0, |(c, _)| c)
}

fn plates_list(qpcr: &GuidedQpcr, ids: &[&str]) -> String {
    if ids.len() == qpcr.plates.len() && ids.len() > 1 {
        return format!("all {} plates", ids.len());
    }
    let names: Vec<String> = ids
        .iter()
        .map(|id| plate_name(&qpcr.plates, id).to_lowercase())
        .collect();
    let numbers: Vec<String> = names
        .iter()
        .map(|n| n.trim_start_matches("plate ").to_string())
        .collect();
    match numbers.as_slice() {
        [one] => format!("plate {one}"),
        _ => format!("plates {}", and_list(&numbers)),
    }
}

pub(super) fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [a, b] => format!("{a} and {b}"),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn file_name(file: &str) -> &str {
    Path::new(file)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(file)
}

/// The plate's target is typed once: a file without targets
/// (LightCycler), or a table whose columns name none.
pub(super) fn needs_target(qpcr: &GuidedQpcr, plate: &QpcrPlate) -> bool {
    plate.needs_target
        || plate.table.as_ref().is_some_and(|table| {
            let answer = qpcr
                .edits
                .tables
                .iter()
                .find(|t| t.plate == plate.id)
                .unwrap_or(&table.guess);
            read::table_needs_target(answer)
        })
}

/// What Your plates still needs answered before Continue (Q1052, Q1054,
/// Q1055), in plain words; empty when it can go on.
pub(super) fn waiting(qpcr: &GuidedQpcr) -> Vec<String> {
    let mut lines = Vec::new();
    let answer = |id: &str| qpcr.edits.plates.iter().find(|a| a.plate == id);
    let swaps: Vec<&str> = qpcr
        .plates
        .iter()
        .filter(|p| p.swap.is_some() && answer(&p.id).and_then(|a| a.swap).is_none())
        .map(|p| p.id.as_str())
        .collect();
    if !swaps.is_empty() {
        lines.push(format!(
            "Swap Sample and Target, or keep them as read, on {}.",
            plates_list(qpcr, &swaps)
        ));
    }
    for plate in &qpcr.plates {
        let typed = answer(&plate.id)
            .and_then(|a| a.target.as_deref())
            .is_some_and(|t| !t.trim().is_empty());
        let swapped = plate.swap.is_some() && answer(&plate.id).and_then(|a| a.swap) == Some(true);
        if (swapped || needs_target(qpcr, plate)) && !typed {
            lines.push(format!(
                "Type {}'s target.",
                plate_name(&qpcr.plates, &plate.id)
            ));
        }
        if plate.table.is_some() {
            let answer = qpcr.edits.tables.iter().find(|t| t.plate == plate.id);
            if !answer.is_some_and(|a| a.confirmed) {
                lines.push(format!(
                    "Confirm how {} is laid out.",
                    file_name(&plate.file)
                ));
            } else if answer.is_some_and(|a| {
                a.layout == QpcrTableLayout::PerReplicate && a.replicates.is_none()
            }) {
                lines.push(format!(
                    "Say what {}'s Cq columns are: one sample's wells, or separate experiments.",
                    file_name(&plate.file)
                ));
            }
        }
    }
    lines
}

fn plate_checks(qpcr: &GuidedQpcr, merged: &[(String, Vec<String>)]) -> Vec<GuidedCheck> {
    let warn = |text: String| GuidedCheck {
        outcome: GuidedOutcome::Warning,
        text,
    };
    let pass = |text: String| GuidedCheck {
        outcome: GuidedOutcome::Pass,
        text,
    };
    let mut warnings = Vec::new();
    let mut passes = Vec::new();
    let answer = |id: &str| qpcr.edits.plates.iter().find(|a| a.plate == id);

    // Q1044: Sample and Target the wrong way round.
    let pending: Vec<&QpcrPlate> = qpcr
        .plates
        .iter()
        .filter(|p| p.swap.is_some() && answer(&p.id).and_then(|a| a.swap).is_none())
        .collect();
    if let Some(first) = pending.first().and_then(|p| p.swap.as_ref()) {
        let ids: Vec<&str> = pending.iter().map(|p| p.id.as_str()).collect();
        warnings.push(warn(format!(
            "Sample and Target look the wrong way round on {}. Until they are swapped or kept as read, each plate holds only {}, and no sample can be told from another.",
            plates_list(qpcr, &ids),
            and_list(&first.places),
        )));
    }
    let swapped: Vec<&str> = qpcr
        .plates
        .iter()
        .filter(|p| p.swap.is_some() && answer(&p.id).and_then(|a| a.swap) == Some(true))
        .map(|p| p.id.as_str())
        .collect();
    for line in waiting(qpcr) {
        if !line.starts_with("Swap Sample") {
            warnings.push(warn(line));
        }
    }
    if !swapped.is_empty() {
        passes.push(pass(format!(
            "Sample and Target swapped on {}, with each plate's target as typed.",
            plates_list(qpcr, &swapped)
        )));
    }
    if let Some(groups) = pending
        .first()
        .and_then(|p| p.swap.as_ref())
        .filter(|s| s.groups_agree)
    {
        passes.push(pass(format!(
            "The CFX numbered {} replicate groups in Content, and each holds one of the names in the Target column: one more sign that those names are the samples.",
            groups.names.len()
        )));
    }

    // Names written two ways.
    for (best, others) in merged {
        let quoted: Vec<String> = others.iter().map(|o| format!("“{o}”")).collect();
        warnings.push(warn(format!(
            "A sample is written {} on some plates and “{best}” on others. Sandhill reads them as one sample. Say so if they aren't.",
            and_list(&quoted)
        )));
    }

    // Wells of another target (Q1053).
    for other in &qpcr.other_targets {
        let plate = qpcr.plates.iter().find(|p| p.id == other.plate);
        let (n, usual) = plate.map_or((0, 0), |p| {
            let mut by: BTreeMap<&str, usize> = BTreeMap::new();
            for w in p
                .wells
                .iter()
                .filter(|w| w.role == QpcrRole::Sample && w.target == other.target)
            {
                *by.entry(&w.sample).or_default() += 1;
            }
            let counts: Vec<usize> = by.values().copied().collect();
            (
                by.get(other.sample.as_str()).copied().unwrap_or(0),
                mode(&counts),
            )
        });
        let rest = plate.map_or(0, |p| {
            p.wells
                .iter()
                .filter(|w| {
                    w.role == QpcrRole::Sample
                        && w.target == other.target
                        && !other.wells.contains(&w.well)
                })
                .count()
        });
        let named = match &other.guess {
            Some(guess) => format!(", where {guess}'s wells melt"),
            None => ", where no other plate's target melts".into(),
        };
        warnings.push(warn(format!(
            "{}: {} has {n} wells of {}, and every other sample {usual}. {} of them, {}, melt at {} °C{named}; {}'s other {rest} wells melt around {} °C. They may hold another target: select them, then These Wells Are Another Target….",
            plate_name(&qpcr.plates, &other.plate),
            other.sample,
            other.target,
            number_word(other.wells.len()),
            and_list(&other.wells),
            checks_hu(other.melt),
            other.target,
            checks_hu(other.target_melt),
        )));
    }

    // Every sample, the same number of wells of each target.
    let mut wells_of: BTreeMap<&str, BTreeMap<&str, usize>> = BTreeMap::new();
    let mut plates_of: BTreeMap<&str, BTreeMap<&str, BTreeSet<&str>>> = BTreeMap::new();
    let mut ntc: BTreeMap<&str, usize> = BTreeMap::new();
    let mut no_rt: BTreeMap<&str, usize> = BTreeMap::new();
    let mut targets: Vec<&str> = Vec::new();
    for plate in &qpcr.plates {
        for w in &plate.wells {
            if w.target.is_empty() {
                continue;
            }
            match w.role {
                QpcrRole::Sample if !w.sample.is_empty() => {
                    if !targets.contains(&w.target.as_str()) {
                        targets.push(&w.target);
                    }
                    *wells_of
                        .entry(&w.target)
                        .or_default()
                        .entry(&w.sample)
                        .or_default() += 1;
                    plates_of
                        .entry(&w.target)
                        .or_default()
                        .entry(&w.sample)
                        .or_default()
                        .insert(&plate.id);
                }
                QpcrRole::Ntc => *ntc.entry(&w.target).or_default() += 1,
                QpcrRole::NoRt => *no_rt.entry(&w.target).or_default() += 1,
                _ => {}
            }
        }
    }
    let flagged: HashSet<(&str, &str)> = qpcr
        .other_targets
        .iter()
        .map(|o| (o.target.as_str(), o.sample.as_str()))
        .collect();
    let mut even = true;
    let mut usual_all = BTreeSet::new();
    for (target, samples) in &wells_of {
        // A sample run on more than one plate (to tie them, Q1161) has
        // its wells on each: compare each plate's share.
        let on = |sample: &str| {
            plates_of
                .get(target)
                .and_then(|s| s.get(sample))
                .map_or(1, |p| p.len().max(1))
        };
        let per_plate = |sample: &str, n: usize| {
            let k = on(sample);
            if n.is_multiple_of(k) { n / k } else { n }
        };
        let counts: Vec<usize> = samples.iter().map(|(s, n)| per_plate(s, *n)).collect();
        let usual = mode(&counts);
        usual_all.insert(usual);
        for (sample, n) in samples.iter().filter(|(s, n)| per_plate(s, **n) != usual) {
            even = false;
            if !flagged.contains(&(*target, *sample)) {
                warnings.push(warn(format!(
                    "{sample} has {n} {} of {target}; the other samples have {usual}.",
                    if *n == 1 { "well" } else { "wells" }
                )));
            }
        }
    }
    // A target split over plates needs samples on both to tie them.
    let mut one_plate = true;
    for (target, samples) in &plates_of {
        let all: BTreeSet<&str> = samples.values().flatten().copied().collect();
        if all.len() < 2 {
            continue;
        }
        one_plate = false;
        let shared = samples.values().filter(|p| p.len() > 1).count();
        let ids: Vec<&str> = all.iter().copied().collect();
        if shared == 0 {
            warnings.push(warn(format!(
                "{target}'s samples are on {}, and no sample is on more than one to tie them together. Differences between the plates then fall between the samples being compared.",
                plates_list(qpcr, &ids)
            )));
        } else if shared < calibrate::FEWEST {
            warnings.push(warn(format!(
                "{target}'s samples are on {}, and only 1 sample is on more than one. Calibrating between plates needs {} on both, so the plates' difference stays between the samples being compared.",
                plates_list(qpcr, &ids),
                calibrate::FEWEST
            )));
        } else {
            passes.push(pass(format!(
                "{target}'s samples are on {}, tied together by {shared} samples on more than one.",
                plates_list(qpcr, &ids)
            )));
        }
        for c in qpcr.calibration.iter().filter(|c| c.target == **target) {
            let (plate, against) = (
                plates_list(qpcr, &[c.plate.as_str()]),
                plates_list(qpcr, &[c.against.as_str()]),
            );
            let mut shift = format!(
                "{plate} runs {} than {against} for {target}, by {} cycles",
                if c.offset >= 0.0 { "later" } else { "earlier" },
                qpcr_half_up(c.offset.abs(), 2)
            );
            shift[..1].make_ascii_uppercase();
            if qpcr.edits.no_calibration {
                passes.push(pass(format!(
                    "{shift}, by the {} samples on both. Calibrating between plates is off, so that difference stays in.",
                    c.shared.len()
                )));
            } else {
                passes.push(pass(format!(
                    "{shift}, by the {} samples on both: it is taken off {plate}'s {target} wells before anything is compared.",
                    c.shared.len()
                )));
            }
            if c.spread > QPCR_CALIBRATION_SPREAD {
                warnings.push(warn(format!(
                    "{target}: the samples on both {plate} and {against} disagree about the plates' difference by up to {} cycles. Look at their wells before trusting the calibration.",
                    qpcr_half_up(c.spread, 2)
                )));
            }
        }
    }
    if even && !wells_of.is_empty() {
        let n = usual_all.iter().next().copied().unwrap_or(0);
        passes.push(pass(format!(
            "Every sample has {n} {} of each target{}.",
            if n == 1 { "well" } else { "wells" },
            if one_plate {
                "; each target's samples are all on one plate"
            } else {
                ""
            }
        )));
    }
    // Blanks for each target.
    let without: Vec<String> = targets
        .iter()
        .filter(|t| !ntc.contains_key(*t))
        .map(|t| t.to_string())
        .collect();
    if !targets.is_empty() && without.len() == targets.len() {
        warnings.push(warn(
            "No target has a blank (NTC), so nothing shows whether the wells were contaminated."
                .into(),
        ));
    } else if !without.is_empty() {
        warnings.push(warn(format!(
            "{} {} no blank (NTC), so nothing shows whether {} wells were contaminated.",
            and_list(&without),
            if without.len() == 1 { "has" } else { "have" },
            if without.len() == 1 { "its" } else { "their" }
        )));
    } else if !targets.is_empty() {
        let ntcs: BTreeSet<usize> = ntc.values().copied().collect();
        let rts: BTreeSet<usize> = targets
            .iter()
            .map(|t| no_rt.get(t).copied().unwrap_or(0))
            .collect();
        let blank = |set: &BTreeSet<usize>, what: &str| match set.iter().collect::<Vec<_>>()[..] {
            [n] => format!("{n} {what}"),
            _ => format!("some {what}"),
        };
        let mut line = format!("Each target has {} wells", blank(&ntcs, "NTC"));
        if rts.iter().any(|n| *n > 0) {
            line = format!(
                "Each target has {} and {} wells",
                blank(&ntcs, "NTC"),
                blank(&rts, "No-RT")
            );
        }
        passes.push(pass(format!("{line}.")));
    }

    // How the files were read.
    let mut kinds: Vec<&str> = qpcr
        .plates
        .iter()
        .map(|p| match p.layout {
            QpcrLayout::Cfx => "Bio-Rad CFX exports",
            QpcrLayout::AppliedBiosystems => "Applied Biosystems exports",
            QpcrLayout::QuantStudio2 => "QuantStudio exports",
            QpcrLayout::LightCycler => "LightCycler Cp tables",
            QpcrLayout::Rdml => "RDML files",
            QpcrLayout::Table => "plain tables",
        })
        .collect();
    kinds.dedup();
    let files: BTreeSet<&str> = qpcr.plates.iter().map(|p| p.file.as_str()).collect();
    if qpcr.plates.iter().all(|p| p.layout != QpcrLayout::Table) {
        let kinds = and_list(&kinds.iter().map(|k| k.to_string()).collect::<Vec<_>>());
        passes.push(pass(if files.len() == 1 {
            format!("The file is one of the {kinds}. The Cq of each well was read from it.")
        } else {
            format!(
                "All {} files are {kinds}. The Cq of each well was read from them.",
                files.len()
            )
        }));
    }
    let melts = qpcr
        .plates
        .iter()
        .filter(|p| p.wells.iter().any(|w| !w.melt.is_empty()))
        .count();
    if melts > 0 {
        passes.push(pass(if qpcr.plates.iter().any(|p| p.melt_file.is_some()) {
            "Each plate's melt peaks are in its Melt Curve Peak Results; Replicates and blanks checks them.".into()
        } else {
            "The melt peaks are in the files; Replicates and blanks checks them.".into()
        }));
    }
    let omitted: usize = qpcr
        .plates
        .iter()
        .map(|p| p.wells.iter().filter(|w| w.omitted).count())
        .sum();
    if omitted > 0 {
        passes.push(pass(format!(
            "{omitted} {} omitted on the machine and {} left out, with that reason.",
            if omitted == 1 {
                "well was"
            } else {
                "wells were"
            },
            if omitted == 1 { "is" } else { "are" }
        )));
    }
    if !qpcr.edits.set_aside.is_empty() {
        let names: Vec<String> = qpcr
            .edits
            .set_aside
            .iter()
            .map(|id| {
                let (file, sheet) = id.split_once('#').unwrap_or((id, ""));
                if sheet.is_empty() {
                    file_name(file).to_string()
                } else {
                    format!("{}, sheet {sheet}", file_name(file))
                }
            })
            .collect();
        passes.push(pass(format!(
            "Set aside by you, as not a plate: {}.",
            and_list(&names)
        )));
    }
    for plate in &qpcr.plates {
        for note in &plate.notes {
            passes.push(pass(format!(
                "{}: {note}",
                plate_name(&qpcr.plates, &plate.id)
            )));
        }
    }
    warnings.extend(passes);
    warnings
}

fn checks_hu(x: f64) -> String {
    qpcr_half_up(x, 1)
}

fn number_word(n: usize) -> String {
    match n {
        1 => "One".into(),
        2 => "Two".into(),
        3 => "Three".into(),
        4 => "Four".into(),
        5 => "Five".into(),
        n => n.to_string(),
    }
}

/// The targets the wells name, each with its saved choice or a guess.
fn update_targets(qpcr: &mut GuidedQpcr) {
    let mut names: Vec<String> = Vec::new();
    let mut wells: HashMap<String, (u32, BTreeSet<String>)> = HashMap::new();
    let mut points: HashMap<String, Vec<(f64, f64)>> = HashMap::new();
    for plate in &qpcr.plates {
        for w in &plate.wells {
            if w.target.is_empty() || !matches!(w.role, QpcrRole::Sample | QpcrRole::Standard) {
                continue;
            }
            if !names.contains(&w.target) {
                names.push(w.target.clone());
            }
            if w.role == QpcrRole::Sample {
                let entry = wells.entry(w.target.clone()).or_default();
                entry.0 += 1;
                entry.1.insert(w.sample.clone());
            }
            if w.role == QpcrRole::Standard
                && !w.omitted
                && let (Some(q), Some(cq)) = (w.quantity, w.cq)
            {
                points.entry(w.target.clone()).or_default().push((q, cq));
            }
        }
    }
    let mut ticked = Vec::new();
    let targets = names.into_iter().map(|name| {
        let fit = points.get(&name).and_then(|p| standards::fit(p));
        let (n, samples) = wells.remove(&name).unwrap_or_default();
        let held = target_wells(qpcr, &name);
        let was = target_said(&qpcr.saved_targets, &name, &held);
        if was.is_some_and(|said| said.ticked == Some(true)) {
            ticked.push(name.clone());
        }
        let guess = |name: &str| {
            if qpcr_reference_guess(name) {
                QpcrTargetKind::Reference
            } else {
                QpcrTargetKind::Interest
            }
        };
        QpcrTarget {
            // A use that only its old name gave is what the new one gives.
            kind: match was {
                Some(said) if said.target == name || said.kind != guess(&said.target) => said.kind,
                _ => guess(&name),
            },
            guessed: was.is_none(),
            efficiency: match was.map(|said| &said.efficiency) {
                // Standards gone (a change to the wells): back to 100%.
                Some(QpcrEfficiency::Standards | QpcrEfficiency::NeedsChoice) if fit.is_none() => {
                    QpcrEfficiency::Assumed
                }
                Some(QpcrEfficiency::Standards | QpcrEfficiency::NeedsChoice) | None
                    if fit.is_some() =>
                {
                    if fit.as_ref().is_some_and(QpcrStandardFit::usable) {
                        QpcrEfficiency::Standards
                    } else {
                        QpcrEfficiency::NeedsChoice
                    }
                }
                Some(said) => said.clone(),
                None => QpcrEfficiency::Assumed,
            },
            standards: fit,
            wells: n,
            samples: samples.len() as u32,
            target: name,
        }
    });
    qpcr.targets = targets.collect();
    let chosen = qpcr.references.as_mut().and_then(|r| r.chosen.as_mut());
    if let Some(chosen) = chosen
        && qpcr.saved_targets.iter().any(|said| said.ticked.is_some())
    {
        *chosen = ticked;
    }
}

/// The wells of a target: its samples' and its standards'.
fn target_wells(qpcr: &GuidedQpcr, target: &str) -> BTreeMap<String, BTreeSet<String>> {
    qpcr.wells_of(|well| {
        well.target == target && matches!(well.role, QpcrRole::Sample | QpcrRole::Standard)
    })
}

/// What was said of the target in these wells. Of two made one it is what
/// was said of the one named like it; without one, only what was said of
/// both.
fn target_said<'a>(
    said: &'a [QpcrTargetSaid],
    name: &str,
    wells: &BTreeMap<String, BTreeSet<String>>,
) -> Option<&'a QpcrTargetSaid> {
    let shares = |said: &&QpcrTargetSaid| {
        let mut plates = said.wells.iter();
        plates.any(|(plate, mine)| wells.get(plate).is_some_and(|w| !w.is_disjoint(mine)))
    };
    let was: Vec<&QpcrTargetSaid> = said.iter().filter(shares).collect();
    let alike = |said: &&QpcrTargetSaid| said.target == name;
    if let Some(same) = was.iter().copied().find(alike) {
        return Some(same);
    }
    let Some(&first) = was.first() else {
        return said.iter().find(alike);
    };
    let agree = |said: &&QpcrTargetSaid| {
        (said.kind, &said.efficiency, said.ticked) == (first.kind, &first.efficiency, first.ticked)
    };
    was.iter().all(agree).then_some(first)
}

/// Targets as they are now are what the person said of them. What was said
/// of wells that no target has now (a plate set aside) stays beside it.
pub(super) fn remember_targets(qpcr: &mut GuidedQpcr) {
    let references = qpcr.references.as_ref();
    let chosen = references.and_then(|r| r.chosen.as_ref());
    let targets = qpcr.targets.iter().filter(|t| !t.guessed);
    let mut said: Vec<QpcrTargetSaid> = targets
        .map(|t| QpcrTargetSaid {
            target: t.target.clone(),
            kind: t.kind,
            efficiency: t.efficiency.clone(),
            ticked: chosen
                .filter(|_| t.kind == QpcrTargetKind::Reference)
                .map(|c| c.contains(&t.target)),
            wells: target_wells(qpcr, &t.target),
        })
        .collect();
    let holds = |role| matches!(role, QpcrRole::Sample | QpcrRole::Standard);
    let held = qpcr.wells_of(|w| !w.target.is_empty() && holds(w.role));
    for mut old in std::mem::take(&mut qpcr.saved_targets) {
        for (plate, wells) in &mut old.wells {
            if let Some(held) = held.get(plate) {
                wells.retain(|w| !held.contains(w));
            }
        }
        old.wells.retain(|_, wells| !wells.is_empty());
        if !old.wells.is_empty() {
            said.push(old);
        }
    }
    qpcr.saved_targets = said;
}

/// An analysis from before answers were kept with their wells: they are
/// taken as they stand, before anything is read or named again.
fn remember_older(qpcr: &mut GuidedQpcr) {
    if qpcr.saved_targets.is_empty() {
        remember_targets(qpcr);
    }
    if qpcr.saved_samples.is_empty() && qpcr.samples.unit.is_some() {
        qpcr.saved_samples = qpcr.bench_samples();
    }
}

/// "Veh_1" is group Veh; "siLUC-rep5" is siLUC; a name with no number at
/// its end is its own group.
fn group_of(sample: &str) -> String {
    let trimmed = sample.trim();
    for sep in ['_', '-', ' ', '.'] {
        if let Some((stem, end)) = trimmed.rsplit_once(sep) {
            let end = end.to_ascii_lowercase();
            let digits = end
                .strip_prefix("rep")
                .or_else(|| end.strip_prefix("exp"))
                .or_else(|| end.strip_prefix('r'))
                .unwrap_or(&end);
            if !stem.is_empty() && !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
            {
                return stem.trim().to_string();
            }
        }
    }
    trimmed.to_string()
}

/// Your samples' rows: every sample a well names, its wells counted, with
/// its saved factors or the ones its name suggests.
fn update_samples(qpcr: &mut GuidedQpcr) {
    let mut names: Vec<String> = Vec::new();
    let mut counts: HashMap<String, (u32, u32)> = HashMap::new();
    let mut experiment: HashMap<String, String> = HashMap::new();
    for plate in &qpcr.plates {
        for w in plate
            .wells
            .iter()
            .filter(|w| w.role == QpcrRole::Sample && !w.sample.is_empty())
        {
            if !names.contains(&w.sample) {
                names.push(w.sample.clone());
            }
            let entry = counts.entry(w.sample.clone()).or_default();
            entry.0 += 1;
            entry.1 += u32::from(w.cq.is_some());
            if let Some(e) = &w.experiment {
                experiment.insert(w.sample.clone(), e.clone());
            }
        }
    }
    let now: Vec<BenchSample> = names
        .into_iter()
        .map(|sample| BenchSample {
            wells: qpcr.wells_of(|w| w.role == QpcrRole::Sample && w.sample == sample),
            sample,
            ..BenchSample::default()
        })
        .collect();
    let guess = |name: &str, sample: &BenchSample| {
        let mut factors = BTreeMap::new();
        match experiment.get(&sample.sample) {
            Some(e) => {
                let group = name
                    .strip_suffix(e.as_str())
                    .map(str::trim)
                    .filter(|g| !g.is_empty())
                    .map_or_else(|| group_of(name), str::to_string);
                factors.insert("group".to_string(), group);
                factors.insert("experiment".to_string(), e.clone());
            }
            None => {
                factors.insert("group".to_string(), group_of(name));
            }
        }
        factors
    };
    // Until Your samples is saved, its guesses follow the names as they
    // are now (a swap changes every one of them).
    let fresh = qpcr.samples.unit.is_none();
    let said = &qpcr.saved_samples;
    let (mut rows, notes) = bench_samples::rows(said, &now, guess, "group", bench_samples::WELLS);
    for row in &mut rows {
        (row.fields, row.usable_fields) = counts.get(&row.sample).copied().unwrap_or_default();
    }
    qpcr.samples.rows = rows;
    if fresh {
        qpcr.samples.group_factor = None;
        qpcr.samples.batch_factor = None;
        let groups: BTreeSet<&String> = qpcr
            .samples
            .rows
            .iter()
            .filter_map(|r| r.factors.get("group"))
            .collect();
        if groups.len() > 1 {
            qpcr.samples.group_factor = Some("group".into());
        }
        if qpcr
            .samples
            .rows
            .iter()
            .any(|r| r.factors.contains_key("experiment"))
        {
            qpcr.samples.batch_factor = Some("experiment".into());
        }
    }
    sample_checks(&mut qpcr.samples);
    qpcr.samples.checks.splice(0..0, notes);
}

fn sample_checks(samples: &mut ImageSamples) {
    let kept: Vec<&ImageSample> = samples.rows.iter().filter(|r| r.keep).collect();
    let mut checks: Vec<String> = kept
        .iter()
        .filter(|r| r.usable_fields == 0)
        .map(|r| format!("{} has no well with a Cq.", r.sample))
        .collect();
    if let Some(factor) = &samples.group_factor {
        let mut groups: BTreeMap<&str, usize> = BTreeMap::new();
        let mut batches: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for row in &kept {
            match row.factors.get(factor).filter(|v| !v.is_empty()) {
                Some(value) => {
                    *groups.entry(value).or_default() += 1;
                    if let Some(batch) = samples
                        .batch_factor
                        .as_ref()
                        .and_then(|name| row.factors.get(name))
                    {
                        batches.entry(batch).or_default().insert(value);
                    }
                }
                None => checks.push(format!("{} has no value for {factor}.", row.sample)),
            }
        }
        if groups.len() < 2 {
            checks.push("There are fewer than two groups to compare.".into());
        }
        for (group, count) in groups.iter().filter(|(_, c)| **c < 2) {
            checks.push(format!("{group} has only {count} sample."));
        }
        if groups.len() > 1 && !batches.is_empty() && batches.values().all(|v| v.len() == 1) {
            checks.push("The batches follow the groups. Their effects can't be separated.".into());
        }
    }
    samples.checks = checks;
}

// ---- The record and its steps ------------------------------------------

pub(super) fn read_analysis(project: &Path) -> Result<GuidedAnalysis> {
    let analysis = guided::read(project)?;
    ensure!(
        analysis.kind == GuidedKind::Rtqpcr && analysis.qpcr.is_some(),
        "This isn't an RT-qPCR analysis."
    );
    Ok(analysis)
}

pub(super) fn qpcr_mut(analysis: &mut GuidedAnalysis) -> &mut GuidedQpcr {
    let compared = analysis
        .steps
        .iter()
        .any(|s| s.id == GuidedStepId::CompareGroups && s.status != GuidedStatus::NotRun);
    let q = analysis.qpcr.as_mut().expect("read RT-qPCR analysis");
    if compared && q.efficiency_review.is_none() {
        q.efficiency_review = q.efficiency_block();
    }
    q
}

pub(super) fn revision(analysis: &GuidedAnalysis, expected: u64) -> Result<()> {
    ensure!(
        analysis
            .qpcr
            .as_ref()
            .is_some_and(|q| q.revision == expected),
        "The RT-qPCR analysis changed. Read it again before saving."
    );
    Ok(())
}

pub(super) fn index(analysis: &GuidedAnalysis, id: GuidedStepId) -> Result<usize> {
    analysis
        .steps
        .iter()
        .position(|s| s.id == id)
        .with_context(|| format!("This analysis has no {} step.", id.label()))
}

pub(super) fn done(analysis: &GuidedAnalysis, id: GuidedStepId) -> bool {
    analysis
        .steps
        .iter()
        .find(|s| s.id == id)
        .is_some_and(|s| matches!(s.status, GuidedStatus::Done | GuidedStatus::Warning))
}

/// The steps after `id` that ran are out of date.
pub(super) fn downstream(analysis: &mut GuidedAnalysis, at: usize) {
    for step in &mut analysis.steps[at + 1..] {
        if step.status != GuidedStatus::NotRun {
            step.status = GuidedStatus::OutOfDate;
        }
    }
}

fn data(project: &Path) -> PathBuf {
    project.join("data")
}

pub(super) fn advance(project: &Path, mut analysis: GuidedAnalysis) -> Result<GuidedQpcr> {
    let qpcr = qpcr_mut(&mut analysis);
    qpcr.calibration = calibrate::tie(qpcr);
    qpcr.revision += 1;
    guided::save_record(project, &analysis)?;
    Ok(*analysis.qpcr.expect("read RT-qPCR analysis"))
}

/// Read Again: the exports read from `data/` with the person's changes.
pub(crate) fn read_project(project: &Path) -> Result<GuidedQpcr> {
    let _guard = guided::record_lock(project)?;
    let mut analysis = read_analysis(project)?;
    // A CFX's curves exported after the analysis was made (as Your plates
    // says to do), linked beside its Cq Results.
    let added = link_new_curves(project, qpcr_mut(&mut analysis))?;
    analysis.inputs.extend(added);
    let qpcr = qpcr_mut(&mut analysis);
    // The layout as Experiment design last wrote it.
    if analysis_planned(project) {
        qpcr.planned = plan::read_layout(project);
    }
    let before = qpcr.samples.rows.clone();
    rebuild(&data(project), qpcr)?;
    let said = |rows: &[ImageSample]| -> Vec<(String, bool, BTreeMap<String, String>)> {
        let each = rows.iter();
        each.map(|r| (r.sample.clone(), r.keep, r.factors.clone()))
            .collect()
    };
    let other_samples = said(&before) != said(&qpcr.samples.rows);
    if !qpcr.raw_curves.is_empty() {
        write_rdes(project, qpcr)?;
        qpcr.plate_checks.extend(rdes_checks(qpcr));
        let curves: Vec<String> = qpcr
            .raw_curves
            .iter()
            .filter_map(|c| c.file.clone())
            .collect();
        if let Ok(at) = index(&analysis, GuidedStepId::Plates) {
            let step = &mut analysis.steps[at];
            step.outputs.retain(|o| !o.ends_with(".rdes.tsv"));
            step.outputs.extend(curves);
        }
    }
    // The files name other samples than before: what was made of the ones
    // there were is out of date, from Your samples on.
    if other_samples && let Ok(at) = index(&analysis, GuidedStepId::Samples) {
        downstream(&mut analysis, at - 1);
    }
    // They hold another Cq, or anything else than was worked with.
    out_of_date(project, &mut analysis);
    inputs_now(project, &mut analysis.inputs);
    advance(project, analysis)
}

/// Each export as it is now, and whether any is another file than before.
fn inputs_now(project: &Path, inputs: &mut [GuidedInput]) -> bool {
    let mut another = false;
    for input in inputs {
        let file = project.join(&input.file);
        // Reading the plates says when one can't be read.
        if input.role == GuidedInputRole::PcrExport
            && let Ok(sha256) = guided::file_sha256(&file)
            && sha256 != input.sha256
        {
            another = true;
            input.sha256 = sha256;
            input.bytes = fs::metadata(&file).ok().map(|m| m.len());
        }
    }
    another
}

/// A CFX export without its curves: its Amplification Results, when they
/// have since been exported beside the Cq Results, linked into `data/`.
fn link_new_curves(project: &Path, qpcr: &mut GuidedQpcr) -> Result<Vec<GuidedInput>> {
    let mut added = Vec::new();
    for source in qpcr
        .sources
        .iter_mut()
        .filter(|s| s.layout == QpcrLayout::Cfx && s.curves.is_none())
    {
        let Some(found) = read::curves::cfx_partner(Path::new(&source.source)) else {
            continue;
        };
        let Some(name) = found.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let relative = match Path::new(&source.relative).parent() {
            Some(dir) if !dir.as_os_str().is_empty() => format!("{}/{name}", dir.display()),
            _ => name.to_string(),
        };
        let link = data(project).join(&relative);
        if fs::symlink_metadata(&link).is_err() {
            symlink(&found, &link)
                .with_context(|| format!("cannot link {} into the analysis", found.display()))?;
        }
        added.push(GuidedInput {
            role: GuidedInputRole::PcrExport,
            file: format!("data/{relative}"),
            sha256: guided::file_sha256(&link)?,
            source: found.to_string_lossy().into_owned(),
            bytes: Some(fs::metadata(&link)?.len()),
            downloaded: None,
            sample: None,
        });
        source.curves = Some(relative);
    }
    Ok(added)
}

/// The analysis has a plate layout from Experiment design.
fn analysis_planned(project: &Path) -> bool {
    project.join(PLATE_LAYOUT).is_file()
}

pub(crate) fn save_plates(
    project: &Path,
    expected: u64,
    edits: QpcrEdits,
    confirm: bool,
) -> Result<GuidedQpcr> {
    let _guard = guided::record_lock(project)?;
    let mut analysis = read_analysis(project)?;
    revision(&analysis, expected)?;
    let at = index(&analysis, GuidedStepId::Plates)?;
    // An export changed since it was last read is taken in here too, and
    // says so as Read Again does: with the changes there were, so that only
    // the file's own are counted.
    if inputs_now(project, &mut analysis.inputs) {
        rebuild(&data(project), qpcr_mut(&mut analysis))?;
        out_of_date(project, &mut analysis);
    }
    let qpcr = qpcr_mut(&mut analysis);
    for edit in &edits.wells {
        ensure!(!edit.wells.is_empty(), "Choose the wells to change.");
        if let Some(target) = &edit.target {
            ensure!(!target.trim().is_empty(), "Type the wells' target.");
        }
    }
    let changed_edits = qpcr.edits != edits;
    qpcr.edits = edits;
    let changed = rebuild(&data(project), qpcr)?;
    if confirm {
        let waiting = waiting(qpcr);
        if !waiting.is_empty() {
            bail!("{}", waiting.join(" "));
        }
        ensure!(
            qpcr.plates.iter().any(|p| p
                .wells
                .iter()
                .any(|w| w.role == QpcrRole::Sample && !w.target.is_empty())),
            "No well holds a sample and a target yet."
        );
    }
    write_wells(project, qpcr, &changed)?;
    // Phase 5 (Q1163): the raw curves as RDES, whenever the export has them.
    write_rdes(project, qpcr)?;
    qpcr.plate_checks.extend(rdes_checks(qpcr));
    let warned = qpcr
        .plate_checks
        .iter()
        .any(|c| c.outcome == GuidedOutcome::Warning);
    let checks = qpcr.plate_checks.clone();
    let summary = plates_summary(qpcr);
    let tied = !qpcr.calibration.is_empty();
    let curves: Vec<String> = qpcr
        .raw_curves
        .iter()
        .filter_map(|c| c.file.clone())
        .collect();
    let step = &mut analysis.steps[at];
    step.outputs = vec![QPCR_WELLS.into()];
    if tied {
        step.outputs.push(QPCR_CALIBRATION.into());
    }
    step.outputs.extend(curves);
    step.checks = checks;
    step.sentence = Some(summary);
    if confirm {
        step.status = if warned {
            GuidedStatus::Warning
        } else {
            GuidedStatus::Done
        };
        if changed_edits {
            downstream(&mut analysis, at);
        }
    } else if changed_edits && analysis.steps[at].status != GuidedStatus::NotRun {
        // A change after Continue: continue it again.
        analysis.steps[at].status = GuidedStatus::OutOfDate;
        downstream(&mut analysis, at);
    }
    advance(project, analysis)
}

/// "6 plates, 183 wells, from a Bio-Rad CFX".
pub(super) fn plates_summary(qpcr: &GuidedQpcr) -> String {
    let wells: usize = qpcr.plates.iter().map(|p| p.wells.len()).sum();
    let tables = qpcr.plates.iter().all(|p| p.layout == QpcrLayout::Table);
    let machine = qpcr
        .plates
        .iter()
        .find_map(|p| p.machine.clone())
        .or_else(|| {
            qpcr.plates.first().map(|p| {
                match p.layout {
                    QpcrLayout::Cfx => "a Bio-Rad CFX",
                    QpcrLayout::AppliedBiosystems => "an Applied Biosystems machine",
                    QpcrLayout::QuantStudio2 => "a QuantStudio",
                    QpcrLayout::LightCycler => "a LightCycler 480",
                    QpcrLayout::Rdml => "an RDML file",
                    QpcrLayout::Table => "a table",
                }
                .to_string()
            })
        })
        .unwrap_or_default();
    let n = qpcr.plates.len();
    if tables {
        format!(
            "{n} {}, {wells} wells",
            if n == 1 { "table" } else { "tables" }
        )
    } else {
        format!(
            "{n} {}, {wells} wells, from {}",
            if n == 1 { "plate" } else { "plates" },
            with_article(&machine)
        )
    }
}

pub(crate) fn save_targets(
    project: &Path,
    expected: u64,
    targets: Vec<QpcrTargetChoice>,
) -> Result<GuidedQpcr> {
    let _guard = guided::record_lock(project)?;
    let mut analysis = read_analysis(project)?;
    revision(&analysis, expected)?;
    ensure!(
        done(&analysis, GuidedStepId::Plates),
        "Continue Your plates first."
    );
    let at = index(&analysis, GuidedStepId::Targets)?;
    let qpcr = qpcr_mut(&mut analysis);
    let names: BTreeSet<&str> = qpcr.targets.iter().map(|t| t.target.as_str()).collect();
    let given: BTreeSet<&str> = targets.iter().map(|t| t.target.as_str()).collect();
    ensure!(
        names == given && given.len() == targets.len(),
        "Give each target once."
    );
    for choice in &targets {
        if choice.kind == QpcrTargetKind::NotUsed
            && !matches!(choice.efficiency, QpcrEfficiency::Typed { .. })
        {
            continue;
        }
        let fitted = qpcr
            .targets
            .iter()
            .find(|t| t.target == choice.target)
            .is_some_and(|t| t.standards.as_ref().is_some_and(QpcrStandardFit::usable));
        match &choice.efficiency {
            QpcrEfficiency::Standards | QpcrEfficiency::NeedsChoice => ensure!(
                fitted && choice.efficiency == QpcrEfficiency::Standards,
                "{} needs a standard curve with 90–110% efficiency and R² ≥ 0.99. Choose 100%, type a verified efficiency and source, or repeat the dilution series.",
                choice.target
            ),
            QpcrEfficiency::Typed { percent, source } => {
                ensure!(
                    percent.is_finite() && *percent > 0.0 && *percent <= 200.0,
                    "Type {}'s efficiency as a percentage, such as 95.",
                    choice.target
                );
                ensure!(
                    !source.trim().is_empty(),
                    "Say where {}'s efficiency comes from.",
                    choice.target
                );
            }
            QpcrEfficiency::Assumed => {}
        }
    }
    ensure!(
        targets.iter().any(|t| t.kind == QpcrTargetKind::Interest),
        "Choose at least one gene of interest."
    );
    for target in &mut qpcr.targets {
        let choice = targets
            .iter()
            .find(|c| c.target == target.target)
            .expect("every target given");
        target.kind = choice.kind;
        target.efficiency = choice.efficiency.clone();
        target.guessed = false;
    }
    remember_targets(qpcr);
    qpcr.checks = Some(checks::run(
        &qpcr.plates,
        &qpcr.targets,
        &qpcr.samples,
        &qpcr.left_out,
    ));
    let assumed: Vec<String> = qpcr
        .targets
        .iter()
        .filter(|t| t.kind != QpcrTargetKind::NotUsed && t.efficiency == QpcrEfficiency::Assumed)
        .map(|t| t.target.clone())
        .collect();
    let references = qpcr
        .targets
        .iter()
        .filter(|t| t.kind == QpcrTargetKind::Reference)
        .count();
    let interest = qpcr
        .targets
        .iter()
        .filter(|t| t.kind == QpcrTargetKind::Interest)
        .count();
    let mut checks: Vec<_> = qpcr
        .efficiency_notes()
        .into_iter()
        .map(|text| GuidedCheck {
            outcome: GuidedOutcome::Warning,
            text,
        })
        .collect();
    if !assumed.is_empty() {
        checks.push(GuidedCheck {
            outcome: GuidedOutcome::Warning,
            text: format!(
                "{} {} taken as 100% efficient by assumption. MIQE 2.0 says assuming 100% brings a bias that grows with the Cq; the warning stays on the results and in the report.",
                and_list(&assumed),
                if assumed.len() == 1 { "is" } else { "are" }
            ),
        });
    }
    if references == 1 {
        checks.push(GuidedCheck {
            outcome: GuidedOutcome::Warning,
            text: "Only one reference gene: nothing can check it against another, so a change in it would pass for a change in every gene. The warning goes into the results and the report.".into(),
        });
    } else if references == 0 {
        checks.push(GuidedCheck {
            outcome: GuidedOutcome::Warning,
            text: "No reference gene: choose at least one before the genes can be compared.".into(),
        });
    }
    let summary = format!(
        "{interest} {} of interest, {references} reference {}",
        if interest == 1 { "gene" } else { "genes" },
        if references == 1 { "gene" } else { "genes" },
    );
    let warned = !checks.is_empty();
    let step = &mut analysis.steps[at];
    step.checks = checks;
    step.sentence = Some(summary);
    step.status = if warned {
        GuidedStatus::Warning
    } else {
        GuidedStatus::Done
    };
    downstream(&mut analysis, at);
    advance(project, analysis)
}

pub(crate) fn save_samples(
    project: &Path,
    expected: u64,
    mut samples: ImageSamples,
) -> Result<GuidedQpcr> {
    let _guard = guided::record_lock(project)?;
    let mut analysis = read_analysis(project)?;
    revision(&analysis, expected)?;
    ensure!(
        done(&analysis, GuidedStepId::Targets),
        "Save Targets first."
    );
    let at = index(&analysis, GuidedStepId::Samples)?;
    let qpcr = analysis.qpcr.as_mut().expect("read RT-qPCR analysis");
    let wanted: HashSet<&String> = qpcr.samples.rows.iter().map(|r| &r.sample).collect();
    let supplied: HashSet<&String> = samples.rows.iter().map(|r| &r.sample).collect();
    ensure!(
        wanted == supplied && supplied.len() == samples.rows.len(),
        "Use one row for each sample."
    );
    ensure!(samples.unit.is_some(), "Choose what one sample is.");
    samples.table = None;
    qpcr.samples = samples;
    let now = qpcr.bench_samples();
    if let Some(colours) = analysis.figure_colours.as_mut() {
        (qpcr.coloured).follow(&qpcr.saved_samples, &now, colours);
    }
    qpcr.saved_samples = remembered(&qpcr.saved_samples, now);
    update_samples(qpcr);
    write_sample_groups(project, qpcr)?;
    qpcr.checks = Some(checks::run(
        &qpcr.plates,
        &qpcr.targets,
        &qpcr.samples,
        &qpcr.left_out,
    ));
    let warned = !qpcr.samples.checks.is_empty();
    let checks = qpcr
        .samples
        .checks
        .iter()
        .map(|text| GuidedCheck {
            outcome: GuidedOutcome::Warning,
            text: text.clone(),
        })
        .collect();
    let kept = qpcr.samples.rows.iter().filter(|r| r.keep).count();
    let step = &mut analysis.steps[at];
    step.outputs = vec![QPCR_SAMPLE_GROUPS.into()];
    step.checks = checks;
    step.sentence = Some(format!(
        "{kept} {}",
        if kept == 1 { "sample" } else { "samples" }
    ));
    step.left_out = bench_samples::left_out(&analysis.qpcr.as_ref().expect("read").samples);
    let step = &mut analysis.steps[at];
    step.status = if warned {
        GuidedStatus::Warning
    } else {
        GuidedStatus::Done
    };
    downstream(&mut analysis, at);
    advance(project, analysis)
}

pub(crate) fn save_wells(
    project: &Path,
    expected: u64,
    left_out: Vec<QpcrLeftOut>,
    confirm: bool,
) -> Result<GuidedQpcr> {
    let _guard = guided::record_lock(project)?;
    let mut analysis = read_analysis(project)?;
    revision(&analysis, expected)?;
    ensure!(
        done(&analysis, GuidedStepId::Samples),
        "Save Your samples first."
    );
    let at = index(&analysis, GuidedStepId::WellChecks)?;
    let qpcr = qpcr_mut(&mut analysis);
    let mut seen = HashSet::new();
    for l in &left_out {
        ensure!(
            !l.reason.trim().is_empty(),
            "Say why {} is left out.",
            l.well
        );
        ensure!(
            qpcr.plates
                .iter()
                .any(|p| p.id == l.plate && p.wells.iter().any(|w| w.well == l.well)),
            "No well {} on that plate.",
            l.well
        );
        ensure!(
            seen.insert((&l.plate, &l.well)),
            "{} is listed twice.",
            l.well
        );
    }
    let changed_list = qpcr.left_out != left_out;
    qpcr.left_out = left_out;
    let checks = checks::run(&qpcr.plates, &qpcr.targets, &qpcr.samples, &qpcr.left_out);
    qpcr.checks = Some(checks.clone());
    write_wells(project, qpcr, &Changed::new())?;
    write_well_checks(project, qpcr)?;
    let warned = checks
        .checks
        .iter()
        .any(|c| c.outcome == GuidedOutcome::Warning);
    let n_out = qpcr.left_out.len();
    let summary = match (warned, n_out) {
        (_, 0) if !warned => "Every well agrees; the blanks are clean".to_string(),
        (_, n) => {
            let warnings = checks
                .checks
                .iter()
                .filter(|c| c.outcome == GuidedOutcome::Warning)
                .count();
            let mut parts = Vec::new();
            if warnings > 0 {
                parts.push(format!(
                    "{warnings} {}",
                    if warnings == 1 { "warning" } else { "warnings" }
                ));
            }
            if n > 0 {
                parts.push(format!(
                    "{n} {} left out",
                    if n == 1 { "well" } else { "wells" }
                ));
            }
            parts.join(", ")
        }
    };
    let step = &mut analysis.steps[at];
    step.outputs = vec![QPCR_WELL_CHECKS.into(), QPCR_WELLS.into()];
    step.checks = checks.checks;
    step.sentence = Some(summary);
    if confirm {
        step.status = if warned {
            GuidedStatus::Warning
        } else {
            GuidedStatus::Done
        };
        downstream(&mut analysis, at);
    } else if changed_list && step.status != GuidedStatus::NotRun {
        step.status = GuidedStatus::OutOfDate;
        downstream(&mut analysis, at);
    }
    advance(project, analysis)
}

// ---- Tables written for the person -------------------------------------

pub(super) fn tsv(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if matches!(c, '\t' | '\n' | '\r') {
                ' '
            } else {
                c
            }
        })
        .collect()
}

pub(super) fn write_table(
    project: &Path,
    file: &str,
    headers: &[&str],
    rows: Vec<Vec<String>>,
) -> Result<()> {
    let mut text = headers.join("\t");
    text.push('\n');
    for row in rows {
        text.push_str(&row.iter().map(|c| tsv(c)).collect::<Vec<_>>().join("\t"));
        text.push('\n');
    }
    let path = project.join(file);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    crate::files::write_atomic(&path, text.as_bytes())
}

/// Every digit kept: `{}` is the shortest form that reads back the same.
pub(super) fn number(x: Option<f64>) -> String {
    x.map(|x| format!("{x}")).unwrap_or_default()
}

/// `calibration.tsv`: each sample on two plates, its mean Cq on each,
/// and each plate's offset (Q1161); removed when no gene is tied.
fn write_calibration(project: &Path, qpcr: &GuidedQpcr) -> Result<()> {
    let file = project.join(QPCR_CALIBRATION);
    if qpcr.calibration.is_empty() {
        if file.exists() {
            fs::remove_file(&file)
                .with_context(|| format!("Could not remove {QPCR_CALIBRATION}"))?;
        }
        return Ok(());
    }
    let name = |id: &str| plate_name(&qpcr.plates, id);
    let mut rows = Vec::new();
    for c in &qpcr.calibration {
        for s in &c.shared {
            rows.push(vec![
                c.target.clone(),
                name(&c.plate),
                name(&c.against),
                s.sample.clone(),
                number(Some(s.against)),
                number(Some(s.plate)),
                number(Some(s.plate - s.against)),
                number(Some(c.offset)),
                if qpcr.edits.no_calibration {
                    "no"
                } else {
                    "yes"
                }
                .into(),
            ]);
        }
    }
    write_table(
        project,
        QPCR_CALIBRATION,
        &[
            "target",
            "plate",
            "tied_to",
            "sample",
            "mean_cq_tied_to",
            "mean_cq_plate",
            "difference",
            "plate_offset",
            "taken_off",
        ],
        rows,
    )
}

/// RDES 1.0's sample types (rdml.org/rdes.html).
fn rdes_sample_type(role: QpcrRole) -> &'static str {
    match role {
        QpcrRole::Ntc => "ntc",
        QpcrRole::NoRt => "nrt",
        QpcrRole::Standard => "std",
        QpcrRole::Positive => "pos",
        QpcrRole::Negative => "ntp",
        QpcrRole::Sample | QpcrRole::NotUsed => "unkn",
    }
}

/// The raw curves file for plate `i` of `n`: one table for one plate,
/// else one for each, as RDES keeps one run to a table.
fn rdes_file(i: usize, n: usize) -> String {
    if n == 1 {
        "results/qpcr/raw-curves.rdes.tsv".into()
    } else {
        format!("results/qpcr/raw-curves-plate-{}.rdes.tsv", i + 1)
    }
}

/// Each plate's raw curves as an RDES 1.0 table (Q1163): one row a well,
/// its sample, type, target, dye and Cq, then its fluorescence at each
/// cycle as the export holds it. Plates whose export has no curves are
/// recorded with none, for the report to say how to export them.
fn write_rdes(project: &Path, qpcr: &mut GuidedQpcr) -> Result<()> {
    let base = data(project);
    let references: HashSet<&str> = qpcr
        .targets
        .iter()
        .filter(|t| t.kind == QpcrTargetKind::Reference)
        .map(|t| t.target.as_str())
        .collect();
    let n = qpcr.plates.len();
    let mut written = Vec::new();
    for (i, plate) in qpcr.plates.iter().enumerate() {
        let relative = plate.file.strip_prefix("data/").unwrap_or(&plate.file);
        let source = qpcr.sources.iter().find(|s| s.relative == relative);
        let curves = match plate.layout {
            QpcrLayout::Cfx => source
                .and_then(|s| s.curves.as_deref())
                .and_then(|c| read::curves::read_cfx(&base.join(c))),
            QpcrLayout::AppliedBiosystems | QpcrLayout::QuantStudio2 => {
                read::curves::read_applied(&base.join(relative))
            }
            _ => None,
        };
        let file = rdes_file(i, n);
        let path = project.join(&file);
        let Some(curves) = curves else {
            let _ = fs::remove_file(&path);
            written.push(QpcrRawCurves {
                plate: plate.id.clone(),
                file: None,
                wells: 0,
                cycles: 0,
                values: String::new(),
            });
            continue;
        };
        let cycles = curves.cycles();
        let mut text = String::from("Well\tSample\tSample Type\tTarget\tTarget Type\tDye\tCq");
        for c in 1..=cycles {
            text.push_str(&format!("\t{c}"));
        }
        text.push('\n');
        let mut wells = 0;
        for w in plate.wells.iter().filter(|w| w.role != QpcrRole::NotUsed) {
            let Some(values) = curves.wells.get(&w.well) else {
                continue;
            };
            let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
            let row = [
                w.well.clone(),
                clean(&w.sample),
                rdes_sample_type(w.role).to_string(),
                clean(&w.target),
                if references.contains(w.target.as_str()) {
                    "ref"
                } else {
                    "toi"
                }
                .to_string(),
                clean(curves.dye.as_deref().unwrap_or_default()),
                w.cq.map(|c| format!("{c}")).unwrap_or_default(),
            ];
            text.push_str(&row.join("\t"));
            for c in 0..cycles {
                text.push('\t');
                if let Some(v) = values.get(c).filter(|v| v.is_finite()) {
                    text.push_str(&format!("{v}"));
                }
            }
            text.push('\n');
            wells += 1;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        crate::files::write_atomic(&path, text.as_bytes())
            .with_context(|| format!("cannot write {file}"))?;
        written.push(QpcrRawCurves {
            plate: plate.id.clone(),
            file: Some(file),
            wells,
            cycles,
            values: match curves.values {
                read::curves::CurveValues::CfxRfu => {
                    "the RFU as CFX Maestro's Amplification Results hold them, after its own baseline setting".into()
                }
                read::curves::CurveValues::AppliedRn => {
                    "Rn, the reporter over the passive reference, before any baseline is taken off".into()
                }
            },
        });
    }
    // Tables of plates no longer there, or named for another count, go.
    let kept: HashSet<String> = written.iter().filter_map(|c| c.file.clone()).collect();
    for name in std::iter::once(rdes_file(0, 1)).chain((0..n + 8).map(|i| rdes_file(i, 2))) {
        if !kept.contains(&name) {
            let _ = fs::remove_file(project.join(&name));
        }
    }
    qpcr.raw_curves = written;
    Ok(())
}

/// What Your plates says of the raw curves: where they are kept, and
/// for plates without them, how to export them from that machine.
fn rdes_checks(qpcr: &GuidedQpcr) -> Vec<GuidedCheck> {
    let mut out = Vec::new();
    let kept: Vec<&QpcrRawCurves> = qpcr
        .raw_curves
        .iter()
        .filter(|c| c.file.is_some())
        .collect();
    if !kept.is_empty() {
        let wells: usize = kept.iter().map(|c| c.wells).sum();
        let cycles = kept.iter().map(|c| c.cycles).max().unwrap_or(0);
        out.push(GuidedCheck {
            outcome: GuidedOutcome::Pass,
            text: format!(
                "The raw curves of {wells} wells, {cycles} cycles each, are kept as {}: each row with its well’s sample, target, type and Cq.",
                if kept.len() == 1 {
                    "an RDES table".to_string()
                } else {
                    format!("{} RDES tables, one for each plate", kept.len())
                }
            ),
        });
    }
    let mut by_kind: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
    for c in qpcr.raw_curves.iter().filter(|c| c.file.is_none()) {
        let layout = qpcr
            .plates
            .iter()
            .find(|p| p.id == c.plate)
            .map(|p| p.layout);
        let how = match layout {
            Some(QpcrLayout::Cfx) => {
                "In CFX Maestro, Export, All Data Sheets writes them beside the Cq Results; then Read Again."
            }
            Some(QpcrLayout::AppliedBiosystems | QpcrLayout::QuantStudio2) => {
                "Export the results again with the Amplification Data included; then Read Again."
            }
            _ => "Sandhill doesn’t read the curves of this kind of export yet.",
        };
        by_kind
            .entry(how)
            .or_default()
            .push(plate_name(&qpcr.plates, &c.plate));
    }
    for (how, plates) in by_kind {
        out.push(GuidedCheck {
            outcome: GuidedOutcome::Pass,
            text: format!(
                "{} {} no raw curves in {}, so they aren’t kept. {how}",
                plates.join(", "),
                if plates.len() == 1 { "has" } else { "have" },
                if plates.len() == 1 {
                    "its export"
                } else {
                    "their exports"
                }
            ),
        });
    }
    out
}

/// `wells.tsv`: every well as it was last worked with, which Read Again
/// compares the exports with (`reread`).
pub(super) const WELLS_COLUMNS: [&str; 16] = [
    "plate",
    "file",
    "sheet",
    "well",
    "sample",
    "target",
    "holds",
    "quantity",
    "cq",
    "no_cq",
    "machine_flags",
    "melt_peaks",
    "experiment",
    "changed_by_hand",
    "left_out",
    "why",
];
/// Why a well the machine omitted is left out.
pub(super) const OMITTED: &str = "omitted on the machine";

fn write_wells(project: &Path, qpcr: &GuidedQpcr, changed: &Changed) -> Result<()> {
    write_calibration(project, qpcr)?;
    let rows = wells_rows(qpcr, changed);
    write_table(project, QPCR_WELLS, &WELLS_COLUMNS, rows)
}

pub(super) fn wells_rows(qpcr: &GuidedQpcr, changed: &Changed) -> Vec<Vec<String>> {
    let out: HashMap<(&str, &str), &str> = qpcr
        .left_out
        .iter()
        .map(|l| ((l.plate.as_str(), l.well.as_str()), l.reason.as_str()))
        .collect();
    let mut rows = Vec::new();
    for (i, plate) in qpcr.plates.iter().enumerate() {
        for w in &plate.wells {
            let reason = if w.omitted {
                OMITTED.to_string()
            } else {
                out.get(&(plate.id.as_str(), w.well.as_str()))
                    .map(|r| r.to_string())
                    .unwrap_or_default()
            };
            rows.push(vec![
                (i + 1).to_string(),
                plate.file.clone(),
                plate.sheet.clone().unwrap_or_default(),
                w.well.clone(),
                w.sample.clone(),
                w.target.clone(),
                w.role.label().to_string(),
                number(w.quantity),
                number(w.cq),
                w.no_cq.clone(),
                w.flags.join(","),
                w.melt
                    .iter()
                    .map(|m| format!("{m}"))
                    .collect::<Vec<_>>()
                    .join(","),
                w.experiment.clone().unwrap_or_default(),
                if changed.contains(&(plate.id.clone(), w.well.clone())) {
                    "yes"
                } else {
                    ""
                }
                .into(),
                if reason.is_empty() { "" } else { "yes" }.into(),
                reason,
            ]);
        }
    }
    rows
}

fn write_sample_groups(project: &Path, qpcr: &mut GuidedQpcr) -> Result<()> {
    let factors: BTreeSet<&String> = qpcr
        .samples
        .rows
        .iter()
        .flat_map(|r| r.factors.keys())
        .collect();
    let mut headers = vec!["sample", "wells", "wells_with_cq", "keep"];
    headers.extend(factors.iter().map(|f| f.as_str()));
    let rows = qpcr
        .samples
        .rows
        .iter()
        .map(|r| {
            let mut row = vec![
                r.sample.clone(),
                r.fields.to_string(),
                r.usable_fields.to_string(),
                r.keep.to_string(),
            ];
            row.extend(
                factors
                    .iter()
                    .map(|f| r.factors.get(*f).cloned().unwrap_or_default()),
            );
            row
        })
        .collect();
    write_table(project, QPCR_SAMPLE_GROUPS, &headers, rows)?;
    qpcr.samples.table = Some(ImageTable {
        file: QPCR_SAMPLE_GROUPS.into(),
        sha256: guided::file_sha256(&project.join(QPCR_SAMPLE_GROUPS))?,
    });
    Ok(())
}

fn write_well_checks(project: &Path, qpcr: &GuidedQpcr) -> Result<()> {
    let Some(checks) = &qpcr.checks else {
        return Ok(());
    };
    let rows = checks
        .findings
        .iter()
        .map(|f| {
            vec![
                plate_name(&qpcr.plates, &f.plate),
                f.wells.join(","),
                f.sample.clone(),
                f.target.clone(),
                serde_json::to_value(f.kind)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .unwrap_or_default(),
                number(f.cq),
                f.beside
                    .iter()
                    .map(|b| format!("{b}"))
                    .collect::<Vec<_>>()
                    .join(","),
                number(f.value),
                if f.suggest { "yes" } else { "" }.into(),
                f.text.clone(),
            ]
        })
        .collect();
    write_table(
        project,
        QPCR_WELL_CHECKS,
        &[
            "plate",
            "wells",
            "sample",
            "target",
            "finding",
            "cq",
            "beside",
            "value",
            "suggested_leave_out",
            "text",
        ],
        rows,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn well(name: &str, sample: &str, target: &str, cq: f64, melt: f64) -> QpcrWell {
        let mut w = QpcrWell::new(name);
        w.sample = sample.into();
        w.target = target.into();
        w.cq = Some(cq);
        w.melt = vec![melt];
        w
    }

    fn plate(id: &str, wells: Vec<QpcrWell>) -> QpcrPlate {
        QpcrPlate {
            id: id.into(),
            file: format!("data/{id}"),
            sheet: None,
            layout: QpcrLayout::Cfx,
            size: Some(96),
            machine: None,
            software: None,
            thresholds: Vec::new(),
            melt_file: None,
            wells,
            swap: None,
            needs_target: false,
            target_guess: None,
            table: None,
            notes: Vec::new(),
        }
    }

    #[test]
    fn groups_come_from_the_names() {
        assert_eq!(group_of("Veh_1"), "Veh");
        assert_eq!(group_of("R1881-2"), "R1881");
        assert_eq!(group_of("siLUC-rep5"), "siLUC");
        assert_eq!(group_of("Vehicle Exp 1"), "Vehicle Exp");
        assert_eq!(group_of("Control"), "Control");
        assert_eq!(group_of("A549"), "A549");
    }

    /// Phase 0's Kerwin plate: three extra wells under one sample's name,
    /// melting at another plate's target's temperature (Q1053).
    #[test]
    fn extra_wells_that_melt_apart_are_pointed_at_with_a_guess() {
        let mut klk3 = Vec::new();
        for (c, s) in ["Veh_1", "Veh_2", "R1881_2"].iter().enumerate() {
            for r in 0..3 {
                klk3.push(well(
                    &format!("{}{}", (b'A' + r) as char, c + 1),
                    s,
                    "KLK3",
                    25.0,
                    82.6,
                ));
            }
        }
        for (i, name) in ["D5", "D6", "D7"].iter().enumerate() {
            klk3.push(well(name, "R1881_2", "KLK3", 18.6 + i as f64 * 0.1, 86.2));
        }
        let gapdh: Vec<QpcrWell> = (0..3)
            .map(|r| {
                well(
                    &format!("{}1", (b'A' + r) as char),
                    "Veh_1",
                    "GAPDH",
                    18.4,
                    86.1,
                )
            })
            .collect();
        let mut qpcr = GuidedQpcr {
            plates: vec![plate("p1", klk3), plate("p4", gapdh)],
            ..Default::default()
        };
        let found = other_targets(&qpcr);
        qpcr.other_targets = found.clone();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].wells, ["D5", "D6", "D7"]);
        assert_eq!(found[0].sample, "R1881_2");
        assert_eq!(found[0].guess.as_deref(), Some("GAPDH"));
        let checks = plate_checks(&qpcr, &[]);
        assert!(checks[0].text.starts_with("Plate 1: R1881_2 has 6 wells of KLK3, and every other sample 3. Three of them, D5, D6 and D7, melt at 86.2 °C"), "{}", checks[0].text);
        assert!(checks[0].text.contains("melt at 86.2 °C, where GAPDH's wells melt; KLK3's other 9 wells melt around 82.6 °C."), "{}", checks[0].text);
        // Its count isn't warned about twice.
        assert!(
            !checks
                .iter()
                .any(|c| c.text.starts_with("R1881_2 has 6 wells"))
        );
    }

    #[test]
    fn names_written_two_ways_are_read_as_one_unless_typed() {
        let mut plates = vec![
            plate(
                "p1",
                vec![
                    well("A1", "R1881_2", "KLK3", 25.0, 82.6),
                    well("A2", "R1881_2", "KLK3", 25.0, 82.6),
                ],
            ),
            plate("p2", vec![well("A1", "R1881-2", "FKBP5", 25.0, 80.0)]),
        ];
        let merged = one_spelling(&mut plates, &Changed::new());
        assert_eq!(
            merged,
            vec![("R1881_2".to_string(), vec!["R1881-2".to_string()])]
        );
        assert_eq!(plates[1].wells[0].sample, "R1881_2");
        let mut plates = vec![
            plate("p1", vec![well("A1", "R1881_2", "KLK3", 25.0, 82.6)]),
            plate("p2", vec![well("A1", "R1881-2", "FKBP5", 25.0, 80.0)]),
        ];
        let typed: Changed = [("p2".to_string(), "A1".to_string())].into();
        assert!(one_spelling(&mut plates, &typed).is_empty());
        assert_eq!(plates[1].wells[0].sample, "R1881-2");
    }

    #[test]
    fn a_swap_moves_each_name_and_types_the_plate_target_once() {
        let mut wells = Vec::new();
        for (r, place) in ["Sample 1", "Sample 2", "Sample 3"].iter().enumerate() {
            let mut w = QpcrWell::new(format!("{}1", (b'A' + r as u8) as char));
            w.sample = place.to_string();
            w.target = "Veh_1".into();
            w.cq = Some(25.0);
            wells.push(w);
        }
        let mut ntc = QpcrWell::new("D1");
        ntc.role = QpcrRole::Ntc;
        wells.push(ntc);
        let mut p = plate("p1", wells);
        p.swap = Some(QpcrSwapSeen {
            names: vec!["Veh_1".into()],
            places: vec!["Sample 1".into(), "Sample 2".into(), "Sample 3".into()],
            target_guess: Some("KLK3".into()),
            groups_agree: true,
        });
        let mut plates = vec![p.clone()];
        let mut edits = QpcrEdits::default();
        let qpcr = GuidedQpcr {
            plates: vec![p.clone()],
            ..Default::default()
        };
        assert_eq!(
            waiting(&qpcr),
            ["Swap Sample and Target, or keep them as read, on plate 1."]
        );
        edits.plates.push(QpcrPlateAnswer {
            plate: "p1".into(),
            swap: Some(true),
            target: None,
        });
        let qpcr = GuidedQpcr {
            plates: vec![p.clone()],
            edits: edits.clone(),
            ..Default::default()
        };
        assert_eq!(waiting(&qpcr), ["Type Plate 1's target."]);
        edits.plates[0].target = Some(" KLK3 ".into());
        apply(Path::new("/nowhere"), &mut plates, &edits).unwrap();
        assert!(
            plates[0].wells[..3]
                .iter()
                .all(|w| w.sample == "Veh_1" && w.target == "KLK3")
        );
        assert_eq!(
            (
                plates[0].wells[3].sample.as_str(),
                plates[0].wells[3].target.as_str()
            ),
            ("", "KLK3")
        );
        // Applying the same answers to the same reading gives the same plate.
        let mut again = vec![p];
        apply(Path::new("/nowhere"), &mut again, &edits).unwrap();
        assert_eq!(again, plates);
    }

    #[test]
    fn wells_are_changed_by_their_place_not_their_name() {
        let mut plates = vec![plate(
            "p1",
            vec![
                well("A5", "R1881_2", "KLK3", 25.0, 82.6),
                well("D5", "R1881_2", "KLK3", 18.6, 84.6),
            ],
        )];
        let edits = QpcrEdits {
            wells: vec![QpcrWellEdit {
                plate: "p1".into(),
                wells: vec!["D5".into()],
                sample: None,
                target: Some("KLK2".into()),
                role: None,
                quantity: None,
                another_target: true,
            }],
            ..Default::default()
        };
        let changed = apply(Path::new("/nowhere"), &mut plates, &edits).unwrap();
        assert_eq!(plates[0].wells[0].target, "KLK3");
        assert_eq!(plates[0].wells[1].target, "KLK2");
        assert!(changed.contains(&("p1".to_string(), "D5".to_string())));
    }

    /// Kerwin's PTENP1 plate (the gates, 2026-12-08): the gene's own wells
    /// melt anywhere from 76 to 85 °C, this sample's three at 77, and the
    /// three extra wells at 89.5, where β-actin's do. Only the extras are
    /// pointed at.
    #[test]
    fn extra_wells_are_found_when_the_genes_own_wells_melt_widely() {
        let mut wells = Vec::new();
        for (c, s) in ["siLUC-rep1", "siLUC-rep2", "siLUC-rep5"]
            .iter()
            .enumerate()
        {
            for r in 0..3u8 {
                let peak = match (c, r) {
                    (2, _) => 77.0,
                    (0, 0) => 76.0,
                    (0, 1) => 85.0,
                    _ => 80.5,
                };
                wells.push(well(
                    &format!("{}{}", (b'A' + r) as char, c + 1),
                    s,
                    "PTENP1",
                    31.0,
                    peak,
                ));
            }
        }
        for (i, name) in ["H1", "H2", "H3"].iter().enumerate() {
            wells.push(well(
                name,
                "siLUC-rep5",
                "PTENP1",
                15.0 + i as f64 * 0.1,
                89.5,
            ));
        }
        let actin: Vec<QpcrWell> = (0..3)
            .map(|r| {
                well(
                    &format!("{}1", (b'A' + r) as char),
                    "siLUC-rep1",
                    "Actin",
                    15.0,
                    89.5,
                )
            })
            .collect();
        let qpcr = GuidedQpcr {
            plates: vec![plate("p3", wells), plate("p2", actin)],
            ..Default::default()
        };
        let found = other_targets(&qpcr);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].wells, ["H1", "H2", "H3"]);
        assert_eq!(found[0].guess.as_deref(), Some("Actin"));
    }

    /// Not a Plate: a spreadsheet in the folder set aside stops waiting,
    /// and Bring Back brings it back.
    #[test]
    fn a_table_set_aside_no_longer_waits_and_comes_back() {
        let dir = tempfile::tempdir().unwrap();
        let cfx = ",Well,Fluor,Target,Content,Sample,Biological Set Name,Cq\n,A01,SYBR,KLK3,Unkn,Veh_1,,25.1\n,B01,SYBR,KLK3,Unkn,Veh_1,,25.2\n,A02,SYBR,KLK3,Unkn,Veh_2,,25.6\n";
        fs::write(dir.path().join("run -  Quantification Cq Results.csv"), cfx).unwrap();
        fs::write(
            dir.path().join("RNA conc.csv"),
            "Sample,Cq_GAPDH\nVeh_1,18.2\nVeh_2,18.4\n",
        )
        .unwrap();
        let found = find(dir.path()).unwrap();
        assert_eq!(found.exports.len(), 2, "{found:?}");
        let mut qpcr = GuidedQpcr {
            sources: found.exports,
            ..Default::default()
        };
        let base = dir.path().canonicalize().unwrap();
        rebuild(&base, &mut qpcr).unwrap();
        assert_eq!(qpcr.plates.len(), 2);
        assert_eq!(qpcr.waiting, ["Confirm how RNA conc.csv is laid out."]);
        let table = qpcr
            .plates
            .iter()
            .find(|p| p.table.is_some())
            .unwrap()
            .id
            .clone();
        qpcr.edits.set_aside.push(table.clone());
        rebuild(&base, &mut qpcr).unwrap();
        assert_eq!(qpcr.plates.len(), 1);
        assert!(qpcr.waiting.is_empty());
        assert!(
            qpcr.plate_checks
                .iter()
                .any(|c| c.text == "Set aside by you, as not a plate: RNA conc.csv.")
        );
        qpcr.edits.set_aside.clear();
        rebuild(&base, &mut qpcr).unwrap();
        assert_eq!(qpcr.plates.len(), 2);
        // Every plate set aside is refused.
        qpcr.edits.set_aside = qpcr.plates.iter().map(|p| p.id.clone()).collect();
        assert!(rebuild(&base, &mut qpcr).is_err());
    }
}
