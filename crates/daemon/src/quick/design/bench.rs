//! Experiment design for Western blot and RT-qPCR (phase 5 of
//! `docs/design/western-qpcr-plan.md`, Q1158–Q1164): the gel's loading
//! order and the plates' layout, worked out once from the answers. The
//! suggestions' numbers, the checks and the files all read it.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context, Result};
use sandhill_proto::{
    BENCH_SAMPLES, BENCH_SAMPLES_COLUMNS, BenchLayout, BlotControl, BlotImager, BlotPlan,
    DESIGN_FOLDER, DESIGN_SUMMARY, DesignAdvice, DesignAnswers, EFFICIENCY_STEPS, GuidedCheck,
    GuidedKind, GuidedOutcome, LOADING_ORDER, LOADING_ORDER_COLUMNS, PLATE_LAYOUT,
    PLATE_LAYOUT_COLUMNS, PlannedHolds, PlannedLane, PlannedPlate, PlannedWell, QpcrChemistry,
    QpcrPlan, QpcrPlanEfficiency, QpcrRole, SAMPLE_LOAD_UG, SERIES_UG, WELLS_EACH,
    design_sample_names, plate_shape, with_article,
};

use super::{markdown_table, md_escape, wire};
use crate::files::write_atomic;

/// The `.qmd` each PDF is made from, removed once it is made.
pub(crate) const LOADING_ORDER_QMD: &str = "design/loading-order.qmd";
pub(crate) const PLATE_LAYOUT_QMD: &str = "design/plate-layout.qmd";

/// The standards' amounts, the undiluted pool being 1.
const STEPS: [f64; EFFICIENCY_STEPS as usize] = [1.0, 0.1, 0.01, 0.001, 0.0001];

fn pass(text: String) -> GuidedCheck {
    GuidedCheck {
        outcome: GuidedOutcome::Pass,
        text,
    }
}

fn warn(text: String) -> GuidedCheck {
    GuidedCheck {
        outcome: GuidedOutcome::Warning,
        text,
    }
}

fn fail(text: String) -> GuidedCheck {
    GuidedCheck {
        outcome: GuidedOutcome::Fail,
        text,
    }
}

pub(super) fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// 1st, 2nd, 3rd, 4th… 11th, 12th, 13th, 21st.
pub(crate) fn ordinal(n: u32) -> String {
    let tail = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{tail}")
}

/// µg as written: 20, 2.5.
pub(crate) fn amount(ug: f64) -> String {
    if ug.fract() == 0.0 {
        format!("{ug:.0}")
    } else {
        format!("{ug}")
    }
}

/// "A1": the row's letter, then the column from 1.
pub(crate) fn well_name(row: u32, col: u32) -> String {
    format!("{}{}", char::from(b'A' + row as u8), col + 1)
}

/// The layout for a bench plan with enough answered to lay out: a gel
/// needs its lanes, plates their size and a gene.
pub(crate) fn layout(answers: &DesignAnswers) -> Option<BenchLayout> {
    if answers.groups.iter().all(|g| g.samples == 0) {
        return None;
    }
    match answers.kind {
        GuidedKind::WesternBlot => {
            let plan = answers.blot.as_ref()?;
            plan.lanes?;
            Some(gel(answers, plan))
        }
        GuidedKind::Rtqpcr => {
            let plan = answers.qpcr.as_ref()?;
            plan.plate?;
            if plan.targets().is_empty() {
                return None;
            }
            Some(plates(answers, plan))
        }
        _ => None,
    }
}

// ---- Western blot: the loading order -----------------------------------------

/// One sample lane before it has a place: sample, group, experiment.
type Loaded = (String, String, Option<u32>);
/// One lane before it has its number: what it holds, sample, group,
/// experiment and load.
type Held = (PlannedHolds, String, String, Option<u32>, Option<f64>);

/// Each experiment's groups side by side, in the groups' order (Q1159):
/// experiment k is sample k of every group that has one. The marker in
/// lane 1 of each gel; the series after gel 1's samples (Q1158); whole
/// experiments to a gel, an experiment larger than a gel split.
pub(crate) fn gel(answers: &DesignAnswers, plan: &BlotPlan) -> BenchLayout {
    let per_gel = plan.lanes.unwrap_or(15).max(3);
    let names = design_sample_names(&answers.groups, false);
    let most = answers.groups.iter().map(|g| g.samples).max().unwrap_or(0);
    let units: Vec<Vec<Loaded>> = (0..most)
        .map(|k| {
            answers
                .groups
                .iter()
                .enumerate()
                .filter(|(_, g)| k < g.samples)
                .map(|(gi, g)| {
                    (
                        names[gi][k as usize].clone(),
                        g.name.trim().to_string(),
                        plan.own_experiments.then_some(k + 1),
                    )
                })
                .collect()
        })
        .collect();
    let series = if plan.series { SERIES_UG.len() } else { 0 };
    let room = |gel: usize| -> usize {
        (per_gel as usize - 1).saturating_sub(if gel == 1 { series } else { 0 })
    };
    let mut gels: Vec<Vec<Loaded>> = vec![Vec::new()];
    // Experiments split over gels: (experiment, its gels).
    let mut split: Vec<(u32, Vec<usize>)> = Vec::new();
    for (k, unit) in units.into_iter().enumerate() {
        let at = gels.len();
        if unit.len() <= room(at).saturating_sub(gels[at - 1].len()) {
            gels[at - 1].extend(unit);
            continue;
        }
        if unit.len() <= room(at + 1) {
            gels.push(unit);
            continue;
        }
        let mut on = Vec::new();
        for item in unit {
            if gels.last().map_or(0, Vec::len) >= room(gels.len()) {
                gels.push(Vec::new());
            }
            if !on.contains(&gels.len()) {
                on.push(gels.len());
            }
            gels.last_mut().expect("one gel at least").push(item);
        }
        split.push((k as u32 + 1, on));
    }
    let mut lanes = Vec::new();
    for (gi, loaded) in gels.iter().enumerate() {
        let gel = gi as u32 + 1;
        let mut held: Vec<Held> = vec![(
            PlannedHolds::Marker,
            String::new(),
            String::new(),
            None,
            None,
        )];
        for (sample, group, experiment) in loaded {
            held.push((
                PlannedHolds::Sample,
                sample.clone(),
                group.clone(),
                *experiment,
                Some(SAMPLE_LOAD_UG),
            ));
        }
        if gel == 1 && plan.series {
            for ug in SERIES_UG {
                held.push((
                    PlannedHolds::Series,
                    "Pool".into(),
                    String::new(),
                    None,
                    Some(ug),
                ));
            }
        }
        while held.len() < per_gel as usize {
            held.push((
                PlannedHolds::Empty,
                String::new(),
                String::new(),
                None,
                None,
            ));
        }
        for (i, (holds, sample, group, experiment, load_ug)) in held.into_iter().enumerate() {
            lanes.push(PlannedLane {
                gel,
                lane: i as u32 + 1,
                holds,
                sample,
                group,
                experiment,
                load_ug,
            });
        }
    }
    let mut layout = BenchLayout {
        lanes,
        fits: true,
        ..BenchLayout::default()
    };
    layout.checks = gel_checks(answers, plan, &layout, &split);
    layout
}

fn gel_checks(
    answers: &DesignAnswers,
    plan: &BlotPlan,
    layout: &BenchLayout,
    split: &[(u32, Vec<usize>)],
) -> Vec<GuidedCheck> {
    let per_gel = plan.lanes.unwrap_or(15);
    let samples = answers.total_samples() as usize;
    let gels = layout.gels();
    let series = if plan.series {
        format!(
            ", {} and {} steps of the series",
            plural(samples, "sample", "samples"),
            SERIES_UG.len()
        )
    } else {
        format!(" and {}", plural(samples, "sample", "samples"))
    };
    let mut checks = Vec::new();
    if gels == 1 {
        checks.push(pass(format!(
            "The plan fits one gel of {per_gel} lanes: a marker{series}."
        )));
    } else {
        checks.push(pass(format!(
            "The plan takes {gels} gels of {per_gel} lanes: a marker on each{series}{}.",
            if plan.series { " on gel 1" } else { "" }
        )));
    }
    for (experiment, on) in split {
        // The lanes name their experiment only when each sample is its own.
        let groups = answers
            .groups
            .iter()
            .filter(|g| g.samples >= *experiment)
            .count();
        let on: Vec<String> = on.iter().map(ToString::to_string).collect();
        let what = if plan.own_experiments {
            format!("Experiment {experiment}’s {groups} groups don’t")
        } else {
            format!("The {groups} groups don’t")
        };
        checks.push(warn(format!(
            "{what} fit one gel of {per_gel} lanes: they are split over gels {}, and can’t all be compared within a gel. Choose more lanes, or fewer groups.",
            super::chip::and_list(&on)
        )));
    }
    if split.is_empty() {
        let most = answers.groups.iter().map(|g| g.samples).max().unwrap_or(0) as usize;
        let gel_words = if gels == 1 { "the gel" } else { "one gel" };
        // Groups with fewer samples than the others aren't in every
        // experiment (Starost's one starved lane, say).
        let fewer: Vec<String> = answers
            .group_names()
            .iter()
            .zip(&answers.groups)
            .filter(|(_, g)| (g.samples as usize) < most)
            .map(|(name, g)| format!("{name} is in {} of them", g.samples))
            .collect();
        checks.push(pass(
            if plan.own_experiments && most > 1 && fewer.is_empty() {
                format!("Every group is on {gel_words} in each of the {most} experiments.")
            } else if plan.own_experiments && most > 1 {
                format!(
                    "Each of the {most} experiments has its groups together on {gel_words}; {}.",
                    fewer.join(", ")
                )
            } else if plan.own_experiments {
                format!("Every group is on {gel_words} in the experiment.")
            } else {
                format!("Every group is on {gel_words} each time.")
            },
        ));
    }
    if plan.series && gels > 1 {
        checks.push(warn(format!(
            "The dilution series is on gel 1 only: {} judged by gel 1’s range, which can differ from blot to blot.",
            if gels == 2 {
                "gel 2’s loads are".to_string()
            } else {
                format!("gels 2 to {gels}’s loads are")
            }
        )));
    }
    checks.sort_by_key(|c| c.outcome != GuidedOutcome::Warning);
    checks
}

// ---- RT-qPCR: the plates ------------------------------------------------------

/// Genes a plate holds when each takes `bands` bands of three rows, with
/// three NTC and three No-RT wells for each in the rows below.
fn genes_per_plate(size: u32, bands: u32) -> u32 {
    let (rows, cols) = plate_shape(size);
    (1..=rows)
        .take_while(|&k| k * bands * WELLS_EACH + 2 * (WELLS_EACH * k).div_ceil(cols) <= rows)
        .last()
        .unwrap_or(0)
}

/// How many genes' tenfold steps an efficiency plate holds side by side,
/// and in all.
fn efficiency_room(size: u32) -> (u32, u32) {
    let (rows, cols) = plate_shape(size);
    let across = (cols / EFFICIENCY_STEPS).max(1);
    (across, (across * (rows / WELLS_EACH)).max(1))
}

/// The efficiency plates a plan takes: as many for its genes whether or not
/// its samples fit.
fn efficiency_plates(plan: &QpcrPlan) -> u32 {
    if plan.efficiency != Some(QpcrPlanEfficiency::Measure) {
        return 0;
    }
    let (_, room) = efficiency_room(plan.plate.unwrap_or(96));
    (plan.targets().len() as u32).div_ceil(room)
}

/// Every sample of a gene on one plate (qBase's sample maximisation):
/// each sample's three wells down a column, the genes of interest and
/// then the reference genes in the order typed, NTC and No-RT for every
/// gene in the rows below, and an efficiency plate of each gene's five
/// tenfold steps when it is measured here.
pub(crate) fn plates(answers: &DesignAnswers, plan: &QpcrPlan) -> BenchLayout {
    let size = plan.plate.unwrap_or(96);
    let (_, cols) = plate_shape(size);
    let targets = plan.targets();
    let samples: Vec<String> = design_sample_names(&answers.groups, false)
        .into_iter()
        .flatten()
        .collect();
    let n = samples.len() as u32;
    let bands = n.div_ceil(cols).max(1);
    let per = genes_per_plate(size, bands);
    let mut layout = BenchLayout::default();
    if per == 0 {
        layout.checks.push(fail(format!(
            "Each gene’s {n} samples need {} rows of {cols} for their 3 wells, more than one plate of {size} holds with its blanks: choose 384 wells, or split the samples over plates with 2 or more of them on every plate.",
            bands * WELLS_EACH
        )));
        return layout;
    }
    for (pi, on) in targets.chunks(per as usize).enumerate() {
        let plate = pi as u32 + 1;
        layout.plates.push(PlannedPlate {
            plate,
            size,
            targets: on.to_vec(),
            efficiency: false,
        });
        let here = on.len() as u32;
        for (slot, target) in on.iter().enumerate() {
            for (i, sample) in samples.iter().enumerate() {
                let (band, col) = (i as u32 / cols, i as u32 % cols);
                for r in 0..WELLS_EACH {
                    let row = (slot as u32 * bands + band) * WELLS_EACH + r;
                    layout.wells.push(PlannedWell {
                        plate,
                        well: well_name(row, col),
                        holds: QpcrRole::Sample,
                        sample: sample.clone(),
                        target: target.clone(),
                        quantity: None,
                    });
                }
            }
        }
        let first = here * bands * WELLS_EACH;
        let blank_rows = (WELLS_EACH * here).div_ceil(cols);
        for (kind, start) in [(QpcrRole::Ntc, first), (QpcrRole::NoRt, first + blank_rows)] {
            for (slot, target) in on.iter().enumerate() {
                for r in 0..WELLS_EACH {
                    let at = slot as u32 * WELLS_EACH + r;
                    layout.wells.push(PlannedWell {
                        plate,
                        well: well_name(start + at / cols, at % cols),
                        holds: kind,
                        sample: String::new(),
                        target: target.clone(),
                        quantity: None,
                    });
                }
            }
        }
    }
    if plan.efficiency == Some(QpcrPlanEfficiency::Measure) {
        let (across, per_plate) = efficiency_room(size);
        let after = layout.plates.len() as u32;
        for (pi, on) in targets.chunks(per_plate as usize).enumerate() {
            let plate = after + pi as u32 + 1;
            layout.plates.push(PlannedPlate {
                plate,
                size,
                targets: on.to_vec(),
                efficiency: true,
            });
            for (e, target) in on.iter().enumerate() {
                let (band, slot) = (e as u32 / across, e as u32 % across);
                for (step, quantity) in STEPS.iter().enumerate() {
                    for r in 0..WELLS_EACH {
                        layout.wells.push(PlannedWell {
                            plate,
                            well: well_name(
                                band * WELLS_EACH + r,
                                slot * EFFICIENCY_STEPS + step as u32,
                            ),
                            holds: QpcrRole::Standard,
                            sample: "Pool".into(),
                            target: target.clone(),
                            quantity: Some(*quantity),
                        });
                    }
                }
            }
        }
    }
    layout.fits = true;
    layout.checks = plate_checks(plan, &layout, n);
    layout
}

fn plate_checks(plan: &QpcrPlan, layout: &BenchLayout, samples: u32) -> Vec<GuidedCheck> {
    let size = plan.plate.unwrap_or(96);
    let genes = plan.targets().len();
    let sample_plates: Vec<&PlannedPlate> =
        layout.plates.iter().filter(|p| !p.efficiency).collect();
    let count = |plate: u32, blank: bool| {
        layout
            .wells
            .iter()
            .filter(|w| {
                w.plate == plate
                    && if blank {
                        matches!(w.holds, QpcrRole::Ntc | QpcrRole::NoRt)
                    } else {
                        w.holds == QpcrRole::Sample
                    }
            })
            .count()
    };
    let each: Vec<(usize, usize)> = sample_plates
        .iter()
        .map(|p| (count(p.plate, false), count(p.plate, true)))
        .collect();
    let mut checks = Vec::new();
    let plates_words = plural(sample_plates.len(), "plate", "plates");
    let genes_words = plural(genes, "gene", "genes");
    match each.as_slice() {
        [(s, b)] => checks.push(pass(format!(
            "{genes_words} on 1 plate of {size}: {s} sample wells and {b} blanks."
        ))),
        [first, rest @ ..] if rest.iter().all(|x| x == first) => checks.push(pass(format!(
            "{genes_words} on {plates_words} of {size}: {} sample wells and {} blanks each.",
            first.0, first.1
        ))),
        _ => {
            let (s, b) = each.iter().fold((0, 0), |(s, b), (x, y)| (s + x, b + y));
            checks.push(pass(format!(
                "{genes_words} on {plates_words} of {size}: {s} sample wells and {b} blanks in all."
            )));
        }
    }
    checks.push(pass(format!(
        "Each gene’s {} {} on one plate.",
        plural(samples as usize, "sample", "samples"),
        if samples == 1 { "is" } else { "are all" }
    )));
    let efficiency: Vec<u32> = layout
        .plates
        .iter()
        .filter(|p| p.efficiency)
        .map(|p| p.plate)
        .collect();
    match efficiency.as_slice() {
        [] => {}
        [one] => checks.push(pass(format!(
            "Plate {one} holds each gene’s {EFFICIENCY_STEPS} tenfold steps of a pooled cDNA, 3 wells a step."
        ))),
        many => checks.push(pass(format!(
            "Plates {} {} {} hold each gene’s {EFFICIENCY_STEPS} tenfold steps of a pooled cDNA, 3 wells a step.",
            many[0],
            if many.len() == 2 { "and" } else { "to" },
            many[many.len() - 1]
        ))),
    }
    if plan.references.iter().all(|r| r.trim().is_empty()) {
        checks.push(warn(
            "No reference gene yet: Reference genes needs one to divide by, and two or three to check each other.".into(),
        ));
    }
    checks.sort_by_key(|c| c.outcome != GuidedOutcome::Warning);
    checks
}

// ---- The rules' facts and words ------------------------------------------------

/// The bench answers as the rules name them.
pub(crate) fn facts(answers: &DesignAnswers, facts: &mut BTreeMap<&'static str, String>) {
    let yes = |b: bool| if b { "yes" } else { "no" }.to_string();
    if let Some(plan) = &answers.blot {
        facts.insert(
            "experiments",
            match experiments(answers, plan) {
                0 | 1 => "one",
                2 => "two",
                _ => "three-or-more",
            }
            .into(),
        );
        facts.insert("modified", yes(plan.modified));
        facts.insert("series", yes(plan.series));
        facts.insert("own-experiments", yes(plan.own_experiments));
        if let Some(imager) = plan.imager {
            facts.insert("imager", wire(imager));
        }
        if let Some(control) = plan.control {
            facts.insert("control", wire(control));
        }
    }
    if let Some(plan) = &answers.qpcr {
        let references = plan
            .references
            .iter()
            .filter(|r| !r.trim().is_empty())
            .count();
        facts.insert(
            "references",
            match references {
                0 => "none",
                1 => "one",
                _ => "two-or-more",
            }
            .into(),
        );
        if let Some(chemistry) = plan.chemistry {
            facts.insert("chemistry", wire(chemistry));
        }
        if let Some(efficiency) = plan.efficiency {
            facts.insert("efficiency", wire(efficiency));
        }
        if let Some(layout) = layout(answers) {
            facts.insert("fits", yes(layout.fits));
        }
    }
}

/// The experiments a blot plan holds: as many as the largest group's
/// samples when each sample is its own experiment, else one.
pub(crate) fn experiments(answers: &DesignAnswers, plan: &BlotPlan) -> u32 {
    if plan.own_experiments {
        answers.groups.iter().map(|g| g.samples).max().unwrap_or(0)
    } else {
        1
    }
}

/// What the rules' `{…}` stand for in this plan.
pub(crate) fn words(
    answers: &DesignAnswers,
    layout: Option<&BenchLayout>,
) -> Vec<(&'static str, String)> {
    let mut out = vec![("load", amount(SAMPLE_LOAD_UG))];
    let Some(layout) = layout else {
        return out;
    };
    if let Some(plan) = &answers.blot {
        let n = experiments(answers, plan);
        out.push(("experiments_n", n.to_string()));
        out.push((
            "experiments",
            plural(n as usize, "experiment", "experiments"),
        ));
        let series: Vec<u32> = layout
            .lanes
            .iter()
            .filter(|l| l.holds == PlannedHolds::Series)
            .map(|l| l.lane)
            .collect();
        if let (Some(first), Some(last)) = (series.first(), series.last()) {
            out.push((
                "series_lanes",
                format!(
                    "lanes {first} to {last}{}",
                    if layout.gels() > 1 { " of gel 1" } else { "" }
                ),
            ));
        }
        out.push((
            "on_the_gel",
            if layout.gels() > 1 {
                "on each gel"
            } else {
                "on the gel"
            }
            .into(),
        ));
    }
    if let Some(plan) = &answers.qpcr {
        let references: Vec<&str> = plan
            .references
            .iter()
            .map(|r| r.trim())
            .filter(|r| !r.is_empty())
            .collect();
        out.push(("references", references.len().to_string()));
        out.push(("reference_names", references.join(", ")));
        out.push(("plate", format!("{} wells", plan.plate.unwrap_or(96))));
        let sample_plates = layout.plates.iter().filter(|p| !p.efficiency).count();
        let most = layout
            .plates
            .iter()
            .filter(|p| !p.efficiency)
            .map(|p| p.targets.len())
            .max()
            .unwrap_or(0);
        out.push((
            "genes_to_a_plate",
            format!("{} to a plate", plural(most, "gene", "genes")),
        ));
        out.push(("plates", plural(sample_plates, "plate", "plates")));
        let next = sample_plates as u32 + 1;
        let nth = |n: u32| with_article(&ordinal(n));
        // Numbered after the samples' plates; how many of those there are
        // isn't known while a gene's samples don't fit one.
        let numbered = match efficiency_plates(plan) {
            1 if layout.fits => Ok(nth(next)),
            2 if layout.fits => Ok(format!("{} and {}", nth(next), nth(next + 1))),
            n => Err(n),
        };
        let long = match &numbered {
            Ok(nth) => format!("{} plate", nth.replacen('a', "A", 1)),
            Err(n) => plural(*n as usize, "more plate", "more plates"),
        };
        let short = numbered.unwrap_or_else(|n| format!("{n} more"));
        out.push(("efficiency_plates", long));
        out.push(("efficiency_short", short));
    }
    out
}

// ---- The sheet -------------------------------------------------------------------

/// Make the Loading Order or Make the Plate Layout: the table the Guide
/// reads back, the samples, the summary and the `.qmd` its PDF is made
/// from. Returns the files written and the `.qmd`.
pub(crate) fn write(
    project: &Path,
    name: &str,
    answers: &DesignAnswers,
    advice: &DesignAdvice,
    date: &str,
) -> Result<(Vec<String>, String)> {
    let layout = advice
        .layout
        .as_ref()
        .context("Answer every question first: the sheet needs them all.")?;
    anyhow::ensure!(
        layout.fits,
        "{}",
        layout
            .checks
            .iter()
            .find(|c| c.outcome == GuidedOutcome::Fail)
            .map_or("The plan doesn’t fit yet.", |c| c.text.as_str())
    );
    let folder = project.join(DESIGN_FOLDER);
    std::fs::create_dir_all(&folder)?;
    anyhow::ensure!(
        folder.symlink_metadata()?.is_dir(),
        "design/ isn't a folder in the analysis."
    );
    let (table, file, qmd, qmd_file) = if answers.kind == GuidedKind::WesternBlot {
        (
            loading_order_tsv(layout),
            LOADING_ORDER,
            loading_order_qmd(name, date, answers, layout),
            LOADING_ORDER_QMD,
        )
    } else {
        (
            plate_layout_tsv(layout),
            PLATE_LAYOUT,
            plate_layout_qmd(name, date, answers, layout),
            PLATE_LAYOUT_QMD,
        )
    };
    let files = [
        (file, table),
        (BENCH_SAMPLES, samples_tsv(answers)),
        (DESIGN_SUMMARY, summary_md(name, date, advice)),
    ];
    for (file, text) in &files {
        write_atomic(&project.join(file), text.as_bytes())
            .with_context(|| format!("cannot write {file}"))?;
    }
    write_atomic(&project.join(qmd_file), qmd.as_bytes())
        .with_context(|| format!("cannot write {qmd_file}"))?;
    Ok((
        files.iter().map(|(file, _)| (*file).to_owned()).collect(),
        qmd_file.to_owned(),
    ))
}

/// A cell of a tab-separated table: tabs and line ends become spaces.
fn cell(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ")
}

pub(crate) fn loading_order_tsv(layout: &BenchLayout) -> String {
    let mut out = LOADING_ORDER_COLUMNS.join("\t");
    out.push('\n');
    for l in &layout.lanes {
        let row = [
            l.gel.to_string(),
            l.lane.to_string(),
            wire(l.holds),
            cell(&l.sample),
            cell(&l.group),
            l.experiment.map(|e| e.to_string()).unwrap_or_default(),
            l.load_ug.map(amount).unwrap_or_default(),
        ];
        out.push_str(&row.join("\t"));
        out.push('\n');
    }
    out
}

pub(crate) fn plate_layout_tsv(layout: &BenchLayout) -> String {
    let mut out = PLATE_LAYOUT_COLUMNS.join("\t");
    out.push('\n');
    for w in &layout.wells {
        let row = [
            w.plate.to_string(),
            w.well.clone(),
            wire(w.holds),
            cell(&w.sample),
            cell(&w.target),
            w.quantity.map(|q| format!("{q}")).unwrap_or_default(),
        ];
        out.push_str(&row.join("\t"));
        out.push('\n');
    }
    out
}

fn samples_tsv(answers: &DesignAnswers) -> String {
    let own = answers.blot.as_ref().is_none_or(|b| b.own_experiments);
    let names = design_sample_names(&answers.groups, false);
    let mut out = BENCH_SAMPLES_COLUMNS.join("\t");
    out.push('\n');
    for (gi, group) in answers.groups.iter().enumerate() {
        for (k, sample) in names[gi].iter().enumerate() {
            let experiment = if answers.kind == GuidedKind::WesternBlot && own {
                (k + 1).to_string()
            } else {
                String::new()
            };
            writeln!(
                out,
                "{}\t{}\t{experiment}",
                cell(sample),
                cell(group.name.trim())
            )
            .expect("writing to a string cannot fail");
        }
    }
    out
}

fn summary_md(name: &str, date: &str, advice: &DesignAdvice) -> String {
    let mut out = format!(
        "# Experiment design\n\n{} · {date}\n\n**{}**\n\n",
        md_escape(name),
        md_escape(&advice.summary)
    );
    for s in &advice.suggestions {
        let sources: Vec<&str> = s.sources.iter().map(|x| x.short.as_str()).collect();
        writeln!(
            out,
            "- **{}:** {}. {}{}",
            md_escape(&s.label),
            md_escape(&s.suggest),
            md_escape(&s.why),
            if sources.is_empty() {
                if s.rule_of_thumb {
                    " (rule of thumb)".to_string()
                } else {
                    String::new()
                }
            } else {
                format!(
                    " ({}{})",
                    sources.join(", "),
                    if s.rule_of_thumb {
                        "; rule of thumb"
                    } else {
                        ""
                    }
                )
            }
        )
        .expect("writing to a string cannot fail");
    }
    out
}

fn front(title: &str, name: &str, date: &str, size: &str) -> String {
    format!(
        "---\ntitle: \"{title}\"\nsubtitle: {}\nformat:\n  typst:\n    papersize: a4\n    margin:\n      x: 1.6cm\n      y: 1.6cm\n    fontsize: {size}\nengine: markdown\n---\n\n",
        serde_json::to_string(&format!("{name} · {date}")).expect("a string always serializes")
    )
}

fn loading_order_qmd(
    name: &str,
    date: &str,
    answers: &DesignAnswers,
    layout: &BenchLayout,
) -> String {
    let plan = answers.blot.clone().unwrap_or_default();
    let mut out = front("Loading order", name, date, "10pt");
    let protein = plan.protein.trim();
    let control = match plan.control {
        Some(BlotControl::Housekeeping) => {
            "a housekeeping protein, checked by a total-protein stain"
        }
        _ => "a total-protein stain on the same membrane",
    };
    writeln!(
        out,
        "**Protein:** {}{}\\",
        md_escape(protein),
        if plan.modified {
            " (a modified form, with its total)"
        } else {
            ""
        }
    )
    .expect("writing to a string cannot fail");
    writeln!(out, "**Loading control:** {control}\\").expect("writing to a string cannot fail");
    writeln!(
        out,
        "**Each sample lane:** {} µg of protein\\",
        amount(SAMPLE_LOAD_UG)
    )
    .expect("writing to a string cannot fail");
    writeln!(
        out,
        "**Imager:** {}\n",
        match plan.imager {
            Some(BlotImager::Film) => "film",
            Some(BlotImager::Camera) => "a camera",
            _ => "a fluorescence imager",
        }
    )
    .expect("writing to a string cannot fail");
    for gel in 1..=layout.gels() {
        writeln!(
            out,
            "## Gel {gel}\n\nFrom the left, with the wells at the top, as you load it.\n"
        )
        .expect("writing to a string cannot fail");
        let rows: Vec<Vec<String>> = layout
            .lanes
            .iter()
            .filter(|l| l.gel == gel)
            .map(|l| {
                vec![
                    l.lane.to_string(),
                    l.holds.label().to_string(),
                    l.sample.clone(),
                    l.group.clone(),
                    l.experiment.map(|e| e.to_string()).unwrap_or_default(),
                    l.load_ug
                        .map(|u| format!("{} µg", amount(u)))
                        .unwrap_or_default(),
                ]
            })
            .collect();
        out.push_str(&markdown_table(
            &["Lane", "Holds", "Sample", "Group", "Experiment", "Load"],
            &rows,
        ));
        out.push('\n');
    }
    if plan.series {
        writeln!(
            out,
            "The series: one pooled lysate made from {}.\n",
            answers.pooled_from()
        )
        .expect("writing to a string cannot fail");
    }
    out.push_str("## Antibodies\n\n");
    let mut antibodies = vec![if protein.is_empty() {
        "Protein".to_string()
    } else {
        protein.to_string()
    }];
    if plan.modified {
        antibodies.push(format!("{} total", antibodies[0]));
    }
    if plan.control == Some(BlotControl::Housekeeping) {
        antibodies.push("Housekeeping protein".into());
    }
    let rows: Vec<Vec<String>> = antibodies
        .into_iter()
        .map(|a| {
            vec![
                a,
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ]
        })
        .collect();
    out.push_str(&markdown_table(
        &[
            "Antibody",
            "Maker",
            "Catalogue number",
            "Lot",
            "RRID",
            "Dilution",
        ],
        &rows,
    ));
    out
}

pub(crate) fn plate_layout_qmd(
    name: &str,
    date: &str,
    answers: &DesignAnswers,
    layout: &BenchLayout,
) -> String {
    let size = layout.plates.first().map_or(96, |p| p.size);
    let (rows, cols) = plate_shape(size);
    let mut out = front(
        "Plate layout",
        name,
        date,
        if size == 384 { "6pt" } else { "8pt" },
    );
    let plan = answers.qpcr.clone().unwrap_or_default();
    writeln!(
        out,
        "**Chemistry:** {}\\\n**Each sample:** {WELLS_EACH} wells for each gene\n",
        match plan.chemistry {
            Some(QpcrChemistry::Probes) => "probes",
            _ => "a dye, with a melt curve after every run",
        }
    )
    .expect("writing to a string cannot fail");
    for plate in &layout.plates {
        let title = if plate.efficiency {
            format!("Plate {} · efficiency", plate.plate)
        } else {
            format!("Plate {} · {}", plate.plate, plate.targets.join(", "))
        };
        writeln!(out, "## {}\n", md_escape(&title)).expect("writing to a string cannot fail");
        let mut grid = vec![vec![String::new(); cols as usize]; rows as usize];
        // A row of one kind of blank is named by it ("G · NTC"), so each
        // cell holds only its gene and fits the printed column.
        let mut kinds: Vec<Option<Option<QpcrRole>>> = vec![None; rows as usize];
        for w in layout.wells.iter().filter(|w| w.plate == plate.plate) {
            let row = u32::from(w.well.as_bytes()[0] - b'A') as usize;
            let blank = matches!(w.holds, QpcrRole::Ntc | QpcrRole::NoRt).then_some(w.holds);
            kinds[row] = match kinds[row] {
                None => Some(blank),
                Some(k) if k == blank => Some(k),
                Some(_) => Some(None),
            };
        }
        for w in layout.wells.iter().filter(|w| w.plate == plate.plate) {
            let row = u32::from(w.well.as_bytes()[0] - b'A') as usize;
            let col: usize = w.well[1..].parse::<usize>().unwrap_or(1) - 1;
            let named = matches!(kinds[row], Some(Some(_)));
            grid[row][col] = match w.holds {
                QpcrRole::Ntc | QpcrRole::NoRt if named => w.target.clone(),
                QpcrRole::Ntc => format!("NTC {}", w.target),
                QpcrRole::NoRt => format!("No-RT {}", w.target),
                QpcrRole::Standard => format!(
                    "{} {}",
                    w.target,
                    w.quantity.map(|q| format!("{q}")).unwrap_or_default()
                ),
                _ => w.sample.clone(),
            };
        }
        let mut header = vec![String::new()];
        header.extend((1..=cols).map(|c| c.to_string()));
        let header: Vec<&str> = header.iter().map(String::as_str).collect();
        let table: Vec<Vec<String>> = grid
            .into_iter()
            .enumerate()
            .map(|(r, cells)| {
                let letter = char::from(b'A' + r as u8);
                let mut row = vec![match kinds[r] {
                    Some(Some(QpcrRole::Ntc)) => format!("{letter} · NTC"),
                    Some(Some(_)) => format!("{letter} · No-RT"),
                    _ => letter.to_string(),
                }];
                row.extend(cells);
                row
            })
            .collect();
        out.push_str(&markdown_table(&header, &table));
        out.push('\n');
        if !plate.efficiency {
            for target in &plate.targets {
                let mut on: Vec<u8> = layout
                    .wells
                    .iter()
                    .filter(|w| {
                        w.plate == plate.plate && w.holds == QpcrRole::Sample && &w.target == target
                    })
                    .map(|w| w.well.as_bytes()[0])
                    .collect();
                on.sort_unstable();
                on.dedup();
                if let (Some(a), Some(b)) = (on.first(), on.last()) {
                    writeln!(
                        out,
                        "- {}: rows {} to {}, with its NTC and No-RT below",
                        md_escape(target),
                        char::from(*a),
                        char::from(*b)
                    )
                    .expect("writing to a string cannot fail");
                }
            }
            out.push('\n');
        }
    }
    out.push_str("## Master mixes\n\nEach gene’s wells on every plate, and the reactions to make with a tenth over.\n\n");
    let mut wells: BTreeMap<&str, usize> = BTreeMap::new();
    for w in &layout.wells {
        *wells.entry(w.target.as_str()).or_default() += 1;
    }
    let rows: Vec<Vec<String>> = plan
        .targets()
        .iter()
        .map(|t| {
            let n = wells.get(t.as_str()).copied().unwrap_or(0);
            vec![t.clone(), n.to_string(), (n * 11).div_ceil(10).to_string()]
        })
        .collect();
    out.push_str(&markdown_table(&["Gene", "Wells", "Make for"], &rows));
    out
}

// ---- The report's paragraph ---------------------------------------------------------

/// What was planned and suggested, for the report.
pub(crate) fn methods(answers: &DesignAnswers, advice: &DesignAdvice) -> String {
    let date = super::super::report_bulk::long_date(&advice.rules_checked);
    let samples = super::samples_in_groups(answers);
    let find = |setting: &str| {
        advice
            .suggestions
            .iter()
            .find(|s| s.setting == setting)
            .map(|s| super::lower_first(&s.suggest))
            .unwrap_or_default()
    };
    if answers.kind == GuidedKind::WesternBlot {
        let layout = advice.layout.as_ref();
        let gels = layout.map_or(0, BenchLayout::gels);
        format!(
            "The experiment was planned in Sandhill before the gel, with suggestions checked against published sources on {date}: {samples}, on {} of {} lanes; the suggested loading control was {}; {}; {}.",
            plural(gels as usize, "gel", "gels"),
            answers.blot.as_ref().and_then(|b| b.lanes).unwrap_or(0),
            find("loading-control"),
            if answers.blot.as_ref().is_some_and(|b| b.series) {
                format!("a dilution series of {}", find("series"))
            } else {
                "no dilution series was planned".to_string()
            },
            find("load"),
        )
    } else {
        let plan = answers.qpcr.clone().unwrap_or_default();
        let layout = advice.layout.as_ref();
        let plates = layout.map_or(0, |l| l.plates.iter().filter(|p| !p.efficiency).count());
        let efficiency = layout.map_or(0, |l| l.plates.iter().filter(|p| p.efficiency).count());
        format!(
            "The experiment was planned in Sandhill before the plates, with suggestions checked against published sources on {date}: {samples}; {} and {} on {} of {} wells, every sample of a gene on one plate, {WELLS_EACH} wells for each sample and gene, with NTC and No-RT wells for every gene{}.",
            plural(
                plan.genes.iter().filter(|g| !g.trim().is_empty()).count(),
                "gene of interest",
                "genes of interest"
            ),
            match plan
                .references
                .iter()
                .filter(|g| !g.trim().is_empty())
                .count()
            {
                0 => "no reference gene".to_string(),
                n => plural(n, "reference gene", "reference genes"),
            },
            plural(plates, "plate", "plates"),
            plan.plate.unwrap_or(96),
            if efficiency > 0 {
                format!(
                    ", and {} of each gene’s {EFFICIENCY_STEPS} tenfold steps of a pooled cDNA for its efficiency",
                    plural(efficiency, "plate", "plates")
                )
            } else {
                String::new()
            }
        )
    }
}
