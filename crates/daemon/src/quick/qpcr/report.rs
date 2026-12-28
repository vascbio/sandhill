//! RT-qPCR's part of the report (`docs/design/western-qpcr-plan.md`,
//! section 15): each step's explanation, the plates' methods paragraph
//! (the machine, how the Cq was found with each target's threshold, the
//! blanks, the efficiencies, the wells left out, what one sample is), the
//! warnings that stay (Q1027, Q1028), the wells left out and the MIQE list.

use std::collections::{BTreeMap, BTreeSet};

use sandhill_proto::{
    GuidedAnalysis, GuidedQpcr, GuidedStatus, GuidedStepId, ImageSampleUnit, QpcrRole,
    qpcr_half_up, qpcr_lasting_warnings, with_article,
};

use super::super::bench_samples;
use super::checks::plate_name;
use super::record::and_list;
use super::reference::efficiency_words;

/// Calibrating between plates (Q1161), for the methods: empty when no
/// gene's plates were tied.
fn calibration_words(qpcr: &GuidedQpcr) -> String {
    if qpcr.calibration.is_empty() {
        return String::new();
    }
    let ties: Vec<String> = qpcr
        .calibration
        .iter()
        .map(|c| {
            format!(
                "{}, {} {} cycles {} than {} by {} samples",
                c.target,
                plate_name(&qpcr.plates, &c.plate).to_lowercase(),
                qpcr_half_up(c.offset.abs(), 2),
                if c.offset >= 0.0 { "later" } else { "earlier" },
                plate_name(&qpcr.plates, &c.against).to_lowercase(),
                c.shared.len()
            )
        })
        .collect();
    if qpcr.edits.no_calibration {
        format!(
            " Some genes' wells were on more than one plate, and the samples run on both showed the plates' difference ({}); calibrating between plates was switched off, so it was not taken off.",
            ties.join("; ")
        )
    } else {
        format!(
            " Where a gene's wells were on more than one plate, each later plate was calibrated to the first by the mean Cq difference of the samples run on both, as qBase does with inter-run calibrators ({}).",
            ties.join("; ")
        )
    }
}

/// What each step does, under its heading.
pub(crate) fn explanation(id: GuidedStepId) -> Option<&'static str> {
    Some(match id {
        GuidedStepId::Plates => {
            "Sandhill read each PCR machine's export with its own readers: every well's sample, target, role and Cq as the machine worked it out, with the machine's threshold. Changes made by hand (Sample and Target swapped, wells of another target, a layout) are kept apart from what was read and listed in the record."
        }
        GuidedStepId::Targets => {
            "Each target is a gene of interest or a reference gene, with the efficiency of its primers: measured from a dilution series on the plates, typed in from elsewhere, or 100% assumed (every cycle doubling the DNA)."
        }
        GuidedStepId::Samples => {
            "This step says what one sample is (a culture, an animal, a person) and which group each belongs to. The tests use one value for each sample, never its wells."
        }
        GuidedStepId::WellChecks => {
            "Before any sum, this step checks the wells: how well each sample's technical replicates agree, whether the blanks stayed clean, late Cq values, and melt peaks away from the target's. Wells left out are listed below with their reasons."
        }
        GuidedStepId::ReferenceGenes => {
            "A reference gene stands for how much RNA each sample gave, so it must not change with the treatment. Each one is measured against the others between the groups: a gene that moves alone by more than 0.5 cycles answers to the treatment. With three or more, geNorm's stability M says how steady each is against the rest (Vandesompele et al. 2002)."
        }
        GuidedStepId::CompareGroups => {
            "Each target against the reference genes in every sample, then the chosen groups compared on the log2 scale. A sample's wells are averaged first, so a group of three samples is three values. In the by-group figure, the reference group keeps its spread around a geometric mean of 1."
        }
        _ => return None,
    })
}

fn unit_words(unit: Option<ImageSampleUnit>) -> &'static str {
    match unit {
        Some(ImageSampleUnit::Animal) => "an animal",
        Some(ImageSampleUnit::Person) => "a person",
        Some(ImageSampleUnit::IndependentExperiment) => {
            "an independent experiment (a culture grown and treated on its own)"
        }
        None => "a sample as Your samples lists it",
    }
}

/// The machines and their software, as the files name them.
fn machines(qpcr: &GuidedQpcr) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for plate in &qpcr.plates {
        if plate.wells.is_empty() || qpcr.edits.set_aside.contains(&plate.id) {
            continue;
        }
        let machine = plate
            .machine
            .clone()
            .unwrap_or_else(|| plate.layout.label().to_string());
        let machine = with_article(&machine);
        let text = match &plate.software {
            Some(software) => format!("{machine} ({software})"),
            None => machine,
        };
        if !seen.contains(&text) {
            seen.push(text);
        }
    }
    seen
}

/// Each target's threshold, plate by plate where they differ.
fn thresholds(qpcr: &GuidedQpcr) -> Vec<String> {
    let mut by_target: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for plate in &qpcr.plates {
        if qpcr.edits.set_aside.contains(&plate.id) {
            continue;
        }
        for (target, value) in &plate.thresholds {
            by_target
                .entry(target.clone())
                .or_default()
                .insert(qpcr_half_up(*value, 3));
        }
    }
    by_target
        .into_iter()
        .map(|(target, values)| {
            let values: Vec<String> = values.into_iter().collect();
            format!("{target} {}", and_list(&values))
        })
        .collect()
}

/// The blanks and what they showed.
fn blanks_words(qpcr: &GuidedQpcr) -> String {
    let Some(checks) = &qpcr.checks else {
        return "No blank was read.".into();
    };
    match (checks.blanks, checks.blanks_with_cq) {
        (0, _) => "No blank (no-template control) was on the plates.".into(),
        (n, 0) => format!("All {n} blanks (no-template controls) stayed without a Cq."),
        (n, k) => {
            let cqs: Vec<String> = qpcr
                .plates
                .iter()
                .flat_map(|p| p.wells.iter())
                .filter(|w| w.role.is_blank() && !w.omitted)
                .filter_map(|w| w.cq)
                .map(|c| qpcr_half_up(c, 1))
                .collect();
            format!(
                "{k} of {n} blanks (no-template controls) had a Cq ({}).",
                and_list(&cqs)
            )
        }
    }
}

fn left_out_words(qpcr: &GuidedQpcr) -> String {
    match qpcr.left_out.len() {
        0 => "No well was left out.".into(),
        1 => "One well was left out; its reason is listed with the wells left out.".into(),
        n => format!("{n} wells were left out; each reason is listed with the wells left out."),
    }
}

/// The plates' paragraph of the methods.
pub(crate) fn methods(analysis: &GuidedAnalysis) -> Option<String> {
    let qpcr = analysis.qpcr.as_deref()?;
    let machines = machines(qpcr);
    let mut text = format!(
        "Quantitative PCR was run on {}. Sandhill {} read the machine's own Cq for every well",
        and_list(&machines),
        env!("CARGO_PKG_VERSION")
    );
    let thresholds = thresholds(qpcr);
    if thresholds.is_empty() {
        text.push_str(
            "; the exports did not state the threshold, which the machine's software set.",
        );
    } else {
        text.push_str(&format!(
            ", found at a fluorescence threshold set for each target ({}).",
            and_list(&thresholds)
        ));
    }
    text.push_str(&format!(" {}", blanks_words(qpcr)));
    if let Some(checks) = &qpcr.checks
        && let Some(spread) = checks.median_spread
    {
        text.push_str(&format!(
            " The technical replicates of each sample agreed within a median standard deviation of {} cycles.",
            qpcr_half_up(spread, 2)
        ));
    }
    text.push_str(&format!(" {}", left_out_words(qpcr)));
    let wells = |sample: &str| {
        let each = qpcr.plates.iter().flat_map(|plate| {
            let wells = plate.wells.iter();
            let of = wells.filter(|w| w.role == QpcrRole::Sample && w.sample == sample);
            of.filter(|w| !w.omitted).map(|well| {
                let left = qpcr.left_out.iter();
                left.clone()
                    .find(|left| left.plate == plate.id && left.well == well.well)
                    .map(|left| left.reason.clone())
            })
        });
        each.collect()
    };
    for said in bench_samples::left_out_methods(&qpcr.samples, "well", wells) {
        text.push_str(&format!(" {said}"));
    }
    text.push_str(&calibration_words(qpcr));
    text.push_str(&format!(
        " Amplification efficiency: {}.",
        efficiency_words(qpcr)
    ));
    text.push_str(&curves_words(qpcr));
    text.push_str(&format!(
        " One sample was {}; the statistics use one value for each sample.",
        unit_words(qpcr.samples.unit)
    ));
    Some(text)
}

/// Where the raw curves are, as RDES tables (phase 5, Q1163), or that
/// the exports didn't hold them.
fn curves_words(qpcr: &sandhill_proto::GuidedQpcr) -> String {
    let kept: Vec<&sandhill_proto::QpcrRawCurves> = qpcr
        .raw_curves
        .iter()
        .filter(|c| c.file.is_some())
        .collect();
    let missing = qpcr.raw_curves.len() - kept.len();
    let mut out = String::new();
    if let Some(first) = kept.first() {
        let files: Vec<String> = kept
            .iter()
            .filter_map(|c| c.file.as_deref())
            .map(|f| f.rsplit('/').next().unwrap_or(f).to_string())
            .collect();
        out.push_str(&format!(
            " The raw fluorescence of each well, cycle by cycle, is kept in RDES 1.0 {} ({}), as {}; Sandhill did not fit the curves again.",
            if files.len() == 1 { "table" } else { "tables" },
            and_list(&files),
            first.values
        ));
    }
    if missing > 0 {
        out.push_str(&format!(
            " The {} of {} {} held no amplification curves, so the raw fluorescence was not kept.",
            if missing == 1 { "export" } else { "exports" },
            missing,
            if missing == 1 { "plate" } else { "plates" }
        ));
    }
    out
}

fn row(out: &mut String, item: &str, value: &str) {
    let clean = |s: &str| s.replace('|', "/").replace('\n', " ");
    out.push_str(&format!("| {} | {} |\n", clean(item), clean(value)));
}

const BY_HAND: &str = "*To fill in by hand.*";

/// After the steps: the warnings that stay, the wells left out, and the
/// MIQE list, its rows filled in from the record or marked to fill in by
/// hand, never guessed.
pub(crate) fn sections(analysis: &GuidedAnalysis, out: &mut String) {
    let Some(qpcr) = analysis.qpcr.as_deref() else {
        return;
    };
    let lasting = qpcr_lasting_warnings(qpcr);
    let compared = analysis
        .steps
        .iter()
        .find(|s| s.id == GuidedStepId::CompareGroups)
        .filter(|s| matches!(s.status, GuidedStatus::Done | GuidedStatus::Warning));
    if !lasting.is_empty() && compared.is_some() {
        out.push_str("## What to keep in mind\n\n");
        for text in &lasting {
            out.push_str(&format!("- **Warning:** {text}\n"));
        }
        out.push('\n');
    }
    if !qpcr.left_out.is_empty() {
        out.push_str("## The wells left out\n\n| Plate | Well | Sample | Target | Cq | Reason |\n|---|---|---|---|---|---|\n");
        for left in &qpcr.left_out {
            let well = qpcr
                .plates
                .iter()
                .find(|p| p.id == left.plate)
                .and_then(|p| p.wells.iter().find(|w| w.well == left.well));
            let clean = |s: &str| s.replace('|', "/").replace('\n', " ");
            out.push_str(&format!(
                "| {} | {} | {} | {} | {} | {} |\n",
                plate_name(&qpcr.plates, &left.plate),
                left.well,
                clean(well.map_or("", |w| w.sample.as_str())),
                clean(well.map_or("", |w| w.target.as_str())),
                well.and_then(|w| w.cq)
                    .map_or_else(|| "none".to_string(), |c| qpcr_half_up(c, 2)),
                clean(&left.reason)
            ));
        }
        out.push('\n');
    }
    out.push_str("## The MIQE list\n\n");
    out.push_str("The rows of MIQE 2.0 (Bustin et al. 2025) an analysis can answer, filled in from this one; the rows only the bench can answer are left to fill in by hand.\n\n| MIQE 2.0 | This analysis |\n|---|---|\n");
    let versions = compared
        .map(|s| &s.facts["versions"])
        .filter(|v| v.is_object());
    let mut program = format!(
        "Sandhill {} (reading, checks, relative expression)",
        env!("CARGO_PKG_VERSION")
    );
    if let Some(v) = versions {
        if let Some(r) = v["R"].as_str() {
            program.push_str(&format!("; R {r}"));
        }
        // Analyses compared before phase 2 name emmeans; on the engine,
        // mvtnorm only where a blot's blocks are uneven.
        if let Some(e) = v["emmeans"].as_str() {
            program.push_str(&format!(" with emmeans {e} (the tests)"));
        }
        if let Some(m) = v["mvtnorm"].as_str() {
            program.push_str(&format!(" with mvtnorm {m} (Dunnett's test)"));
        }
    }
    row(out, "Analysis program and version", &program);
    row(
        out,
        "Instrument and its software",
        &and_list(&machines(qpcr)),
    );
    let thresholds = thresholds(qpcr);
    row(
        out,
        "Cq method",
        &if thresholds.is_empty() {
            "The machine's Cq; the threshold isn't in the exports.".to_string()
        } else {
            format!(
                "The machine's Cq at a threshold for each target: {}.",
                and_list(&thresholds)
            )
        },
    );
    row(out, "No-template controls", &blanks_words(qpcr));
    row(
        out,
        "Amplification efficiency and how it was found",
        &format!("{}.", efficiency_words(qpcr)),
    );
    row(
        out,
        "How quantities were worked out",
        "Each sample's technical replicates averaged, weighted by efficiency (Cq × log2 E), against the average of its reference genes on that scale (their geometric mean): each target's relative expression on a log2 scale.",
    );
    let sample_wells: Vec<u32> = {
        let mut counts: BTreeMap<(&str, &str), u32> = BTreeMap::new();
        for w in qpcr
            .plates
            .iter()
            .flat_map(|p| p.wells.iter())
            .filter(|w| w.role == QpcrRole::Sample && !w.omitted)
        {
            *counts.entry((&w.sample, &w.target)).or_default() += 1;
        }
        counts.into_values().collect()
    };
    let typical = {
        let mut v = sample_wells.clone();
        v.sort_unstable();
        v.get(v.len() / 2).copied()
    };
    let kept = qpcr.samples.rows.iter().filter(|r| r.keep).count();
    row(
        out,
        "Technical and biological replicates",
        &format!(
            "{} wells for each sample and target, usually; {kept} samples, one sample being {}.",
            typical.map_or_else(|| "No".to_string(), |n| n.to_string()),
            unit_words(qpcr.samples.unit)
        ),
    );
    row(
        out,
        "Repeatability",
        &match qpcr.checks.as_ref().and_then(|c| c.median_spread) {
            Some(spread) => format!(
                "Median standard deviation of the technical replicates {} cycles. {}",
                qpcr_half_up(spread, 2),
                left_out_words(qpcr)
            ),
            None => left_out_words(qpcr),
        },
    );
    let references = analysis
        .steps
        .iter()
        .find(|s| s.id == GuidedStepId::ReferenceGenes)
        .and_then(|s| s.methods.clone());
    row(
        out,
        "Reference genes and how they were validated",
        references.as_deref().map_or(BY_HAND, |m| {
            m.split(" Each sample's technical replicates")
                .next()
                .unwrap_or(m)
        }),
    );
    let used: Vec<String> = qpcr
        .references
        .as_ref()
        .map(|r| {
            r.genes
                .iter()
                .filter(|g| g.used)
                .map(|g| g.gene.clone())
                .collect()
        })
        .unwrap_or_default();
    row(
        out,
        "Normalisation",
        &match used.len() {
            0 => BY_HAND.to_string(),
            1 => format!("Against one reference gene, {}.", used[0]),
            n => format!(
                "Against the geometric mean of {n} reference genes, {}.",
                and_list(&used)
            ),
        },
    );
    row(
        out,
        "Statistics",
        compared
            .and_then(|s| s.methods.as_deref())
            .map_or(BY_HAND, |m| m.split(" Analysed in R").next().unwrap_or(m)),
    );
    for item in [
        "Samples: how they were taken and stored",
        "RNA extraction, its quality and integrity (RIN or RQI, A260/280)",
        "DNase treatment, and a no-RT control for genomic DNA",
        "Reverse transcription: the kit, its primers and the amount of RNA",
        "Primer sequences, amplicon length and location, specificity",
        "qPCR reagents, reaction volume and cycling conditions",
    ] {
        row(out, item, BY_HAND);
    }
    out.push('\n');
}
