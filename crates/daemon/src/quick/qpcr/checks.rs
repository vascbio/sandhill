//! Replicates and blanks (section 12, with Q1029, Q1030 and Q1045): every
//! check runs on the wells left after those the person left out, before
//! any gene is compared. Sandhill suggests; it never leaves a well out by
//! itself, and never gives a well without a Cq a made-up cycle.

use std::collections::{BTreeMap, HashSet};

use sandhill_proto::{
    GuidedCheck, GuidedOutcome, ImageSamples, QpcrChecks, QpcrFinding, QpcrFindingKind,
    QpcrLeftOut, QpcrPlate, QpcrRole, QpcrSpread, QpcrTarget, QpcrTargetKind, QpcrWell,
    qpcr_half_up as hu,
};

/// A sample's wells spread more than this (SD, cycles): a setting.
pub(super) const SPREAD: f64 = 0.3;
/// One of three wells this far from the middle one…
const ODD: f64 = 0.5;
/// …while the other two agree within this.
const AGREE: f64 = 0.3;
/// A well this far from every other well of its sample (Q1045).
pub(super) const FAR: f64 = 3.0;
/// Two wells left this far apart can't be told apart.
const TWO_APART: f64 = 0.5;
/// Later than this, a note.
pub(super) const LATE: f64 = 35.0;
/// A blank within this many cycles of the latest sample (MIQE 2.0).
pub(super) const BLANK_GAP: f64 = 5.0;
/// A melt peak this far from its target's median, °C (web LinRegPCR).
pub(super) const MELT: f64 = 1.0;

/// Plate N, as the person sees it.
pub(super) fn plate_name(plates: &[QpcrPlate], id: &str) -> String {
    plates
        .iter()
        .position(|p| p.id == id)
        .map_or_else(|| id.to_string(), |i| format!("Plate {}", i + 1))
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

pub(super) fn sd(values: &[f64]) -> f64 {
    if values.len() < 2 {
        return 0.0;
    }
    let m = mean(values);
    (values.iter().map(|v| (v - m).powi(2)).sum::<f64>() / (values.len() - 1) as f64).sqrt()
}

pub(super) fn median(values: &mut [f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let n = values.len();
    Some(if n % 2 == 1 {
        values[n / 2]
    } else {
        (values[n / 2 - 1] + values[n / 2]) / 2.0
    })
}

/// "the two" / "all 4 of"…
fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [a, b] => format!("{a} and {b}"),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

pub(super) struct Used<'a> {
    pub plate: &'a QpcrPlate,
    pub well: &'a QpcrWell,
}

/// The wells the checks look at: what the plates hold, less those left
/// out, omitted on the machine, of a target not used, or of a sample not
/// kept.
pub(super) fn used<'a>(
    plates: &'a [QpcrPlate],
    targets: &[QpcrTarget],
    samples: &ImageSamples,
    left_out: &[QpcrLeftOut],
) -> Vec<Used<'a>> {
    let not_used: HashSet<&str> = targets
        .iter()
        .filter(|t| t.kind == QpcrTargetKind::NotUsed)
        .map(|t| t.target.as_str())
        .collect();
    let dropped: HashSet<&str> = samples
        .rows
        .iter()
        .filter(|r| !r.keep)
        .map(|r| r.sample.as_str())
        .collect();
    let out: HashSet<(&str, &str)> = left_out
        .iter()
        .map(|l| (l.plate.as_str(), l.well.as_str()))
        .collect();
    plates
        .iter()
        .flat_map(|plate| plate.wells.iter().map(move |well| Used { plate, well }))
        .filter(|u| {
            !u.well.omitted
                && !out.contains(&(u.plate.id.as_str(), u.well.well.as_str()))
                && !not_used.contains(u.well.target.as_str())
                && !(u.well.role == QpcrRole::Sample && dropped.contains(u.well.sample.as_str()))
        })
        .collect()
}

pub(super) fn run(
    plates: &[QpcrPlate],
    targets: &[QpcrTarget],
    samples: &ImageSamples,
    left_out: &[QpcrLeftOut],
) -> QpcrChecks {
    let used = used(plates, targets, samples, left_out);
    let mut findings = Vec::new();
    let mut spreads = Vec::new();
    let mut spread_values = Vec::new();
    let name = |id: &str| plate_name(plates, id);

    // A sample's wells of one target on one plate are its technical replicates.
    let mut groups: BTreeMap<(usize, &str, &str), Vec<&Used>> = BTreeMap::new();
    let mut order: Vec<(usize, &str, &str)> = Vec::new();
    for u in used.iter().filter(|u| u.well.role == QpcrRole::Sample) {
        let plate = plates.iter().position(|p| p.id == u.plate.id).unwrap_or(0);
        let key = (plate, u.well.target.as_str(), u.well.sample.as_str());
        if !groups.contains_key(&key) {
            order.push(key);
        }
        groups.entry(key).or_default().push(u);
    }
    let mut sample_wells = 0;
    for key in order {
        let wells = &groups[&key];
        let (_, target, sample) = key;
        let plate = &wells[0].plate.id;
        let where_ = name(plate);
        sample_wells += wells.len() as u32;
        let with: Vec<(&str, f64)> = wells
            .iter()
            .filter_map(|u| u.well.cq.map(|cq| (u.well.well.as_str(), cq)))
            .collect();
        let base =
            |kind, wells: Vec<String>, cq, beside, value, suggest, warning, text| QpcrFinding {
                kind,
                plate: plate.clone(),
                wells,
                sample: sample.to_string(),
                target: target.to_string(),
                cq,
                beside,
                value,
                suggest,
                warning,
                text,
            };
        if with.is_empty() {
            findings.push(base(
                QpcrFindingKind::NotDetected,
                wells.iter().map(|u| u.well.well.clone()).collect(),
                None,
                Vec::new(),
                None,
                false,
                false,
                format!(
                    "{target} was not detected in {sample}: none of its {} on {where_} has a Cq. No fold change is made up for it.",
                    if wells.len() == 1 { "well".to_string() } else { format!("{} wells", wells.len()) },
                ),
            ));
            continue;
        }
        for u in wells.iter().filter(|u| u.well.cq.is_none()) {
            let said = if u.well.no_cq.is_empty() {
                String::new()
            } else {
                format!(" (“{}”)", u.well.no_cq)
            };
            findings.push(base(
                QpcrFindingKind::NoCq,
                vec![u.well.well.clone()],
                None,
                Vec::new(),
                None,
                false,
                false,
                format!(
                    "{where_}, {} ({sample}, {target}) has no Cq{said}: left out and counted, never given a cycle.",
                    u.well.well
                ),
            ));
        }
        let values: Vec<f64> = with.iter().map(|w| w.1).collect();
        let mut explained = false;
        if values.len() >= 3 {
            // Q1045: a well more than 3 cycles from every other one.
            let far: Vec<usize> = (0..values.len())
                .filter(|&i| {
                    (0..values.len())
                        .filter(|&j| j != i)
                        .all(|j| (values[i] - values[j]).abs() > FAR)
                })
                .collect();
            if let [i] = far.as_slice() {
                let i = *i;
                let others: Vec<f64> = (0..values.len())
                    .filter(|&j| j != i)
                    .map(|j| values[j])
                    .collect();
                let nearest = others
                    .iter()
                    .map(|o| (values[i] - o).abs())
                    .fold(f64::INFINITY, f64::min);
                let partners: Vec<String> = others.iter().map(|o| hu(*o, 2)).collect();
                let apart = others.iter().cloned().fold(f64::NEG_INFINITY, f64::max)
                    - others.iter().cloned().fold(f64::INFINITY, f64::min);
                let disagree = if others.len() == 2 && apart > AGREE {
                    format!(", which differ by {} themselves", hu(apart, 2))
                } else {
                    String::new()
                };
                findings.push(base(
                    QpcrFindingKind::FarFromAll,
                    vec![with[i].0.to_string()],
                    Some(values[i]),
                    others.clone(),
                    Some(nearest),
                    true,
                    true,
                    format!(
                        "{where_}, {} ({sample}, {target}) is {}: {} cycles or more from {} of its partners ({}){disagree}. A well more than 3 cycles from all the others is suggested for leaving out, whatever the others do: tick it, and the reason goes into the report.",
                        with[i].0,
                        hu(values[i], 2),
                        hu(nearest, 1),
                        if others.len() == 2 { "both".to_string() } else { format!("all {}", others.len()) },
                        and_list(&partners),
                    ),
                ));
                explained = true;
            } else if far.len() == values.len() {
                findings.push(base(
                    QpcrFindingKind::Spread,
                    with.iter().map(|w| w.0.to_string()).collect(),
                    None,
                    values.clone(),
                    Some(sd(&values)),
                    false,
                    true,
                    format!(
                        "{where_}: {sample}'s {} {target} wells all disagree, more than 3 cycles apart. That is a problem with the sample or the primers; leaving one out won't mend it.",
                        values.len()
                    ),
                ));
                explained = true;
            }
        }
        if !explained && values.len() == 3 {
            let mut sorted: Vec<(usize, f64)> = values.iter().cloned().enumerate().collect();
            sorted.sort_by(|a, b| a.1.total_cmp(&b.1));
            let (a, b, c) = (sorted[0], sorted[1], sorted[2]);
            let odd = if c.1 - b.1 > ODD && b.1 - a.1 <= AGREE {
                Some((c.0, a.1, b.1))
            } else if b.1 - a.1 > ODD && c.1 - b.1 <= AGREE {
                Some((a.0, b.1, c.1))
            } else {
                None
            };
            if let Some((i, p, q)) = odd {
                let gap = values[i] - (p + q) / 2.0;
                findings.push(base(
                    QpcrFindingKind::OddOneOut,
                    vec![with[i].0.to_string()],
                    Some(values[i]),
                    vec![p, q],
                    Some(gap.abs()),
                    true,
                    true,
                    format!(
                        "{where_}, {} ({sample}, {target}) is {} cycles {} its two partners, which agree within {}. One well out of three that far off is usually a pipetting slip. Leaving it out is suggested, not done: tick it, and the reason goes into the report.",
                        with[i].0,
                        hu(gap.abs(), 1),
                        if gap > 0.0 { "after" } else { "before" },
                        hu((q - p).abs(), 2),
                    ),
                ));
                explained = true;
            }
        }
        if !explained && values.len() == 2 && (values[0] - values[1]).abs() > TWO_APART {
            let apart = (values[0] - values[1]).abs();
            findings.push(base(
                QpcrFindingKind::TwoDisagree,
                with.iter().map(|w| w.0.to_string()).collect(),
                None,
                values.clone(),
                Some(apart),
                false,
                true,
                format!(
                    "{where_}: {sample}'s two {target} wells, {} and {}, differ by {} cycles. Sandhill can't tell which is right, so the sample keeps both, with a warning carried to the results.",
                    with[0].0,
                    with[1].0,
                    hu(apart, 2)
                ),
            ));
            explained = true;
        }
        if values.len() >= 2 {
            let spread = sd(&values);
            spread_values.push(spread);
            spreads.push(QpcrSpread {
                target: target.to_string(),
                sample: sample.to_string(),
                sd: spread,
                wells: values.len() as u32,
            });
            if !explained && spread > SPREAD {
                findings.push(base(
                    QpcrFindingKind::Spread,
                    with.iter().map(|w| w.0.to_string()).collect(),
                    None,
                    values.clone(),
                    Some(spread),
                    false,
                    true,
                    format!(
                        "{where_}: {sample}'s {} {target} wells spread {} cycles (SD), more than {}.",
                        values.len(),
                        hu(spread, 2),
                        hu(SPREAD, 1)
                    ),
                ));
            }
        }
        for (well, cq) in with.iter().filter(|w| w.1 > LATE) {
            findings.push(base(
                QpcrFindingKind::Late,
                vec![well.to_string()],
                Some(*cq),
                Vec::new(),
                None,
                false,
                false,
                format!(
                    "{where_}, {well} ({sample}, {target}) comes up after cycle 35, at {}: so few copies were there to start that its wells spread more.",
                    hu(*cq, 2)
                ),
            ));
        }
    }

    // The blanks, against the latest sample of their target.
    let mut latest: BTreeMap<&str, f64> = BTreeMap::new();
    for u in used.iter().filter(|u| u.well.role == QpcrRole::Sample) {
        if let Some(cq) = u.well.cq {
            let entry = latest.entry(u.well.target.as_str()).or_insert(cq);
            *entry = entry.max(cq);
        }
    }
    let medians = melt_medians(&used);
    let mut blanks = 0;
    let mut blanks_with_cq = 0;
    for u in used.iter().filter(|u| u.well.role.is_blank()) {
        blanks += 1;
        let Some(cq) = u.well.cq else { continue };
        blanks_with_cq += 1;
        let target = u.well.target.as_str();
        let where_ = name(&u.plate.id);
        let what = if u.well.role == QpcrRole::NoRt {
            "No-RT well"
        } else {
            "blank"
        };
        let gap = latest.get(target).map(|l| cq - l);
        let near = gap.is_none_or(|g| g < BLANK_GAP);
        let melt = match (u.well.melt.first(), medians.get(target)) {
            (Some(peak), Some(m)) if (peak - m).abs() > MELT && !near => format!(
                ", and melts at {} °C, not {}: primers sticking to each other, not sample",
                hu(*peak, 1),
                hu(*m, 1)
            ),
            _ => String::new(),
        };
        let text = match gap {
            Some(g) if near && u.well.role == QpcrRole::NoRt => format!(
                "{target}'s No-RT well {} on {where_} comes up at cycle {}, only {} cycles after the latest sample: DNA left in the RNA may be counted in {target}'s wells. MIQE 2.0 counts a sample as positive only when its Cq comes at least 5 cycles before a blank's.",
                u.well.well,
                hu(cq, 1),
                hu(g, 1)
            ),
            Some(g) if near => format!(
                "{target}'s blank {} on {where_} comes up at cycle {}, only {} cycles after the latest sample: {target}'s wells can't be trusted. MIQE 2.0 counts a sample as positive only when its Cq comes at least 5 cycles before a blank's.",
                u.well.well,
                hu(cq, 1),
                hu(g, 1)
            ),
            Some(g) => format!(
                "{target}'s {what} {} on {where_} comes up at cycle {}, {} cycles after the latest sample{melt}. It can't change the result.",
                u.well.well,
                hu(cq, 1),
                hu(g, 1)
            ),
            None => format!(
                "{target}'s {what} {} on {where_} comes up at cycle {}, and no sample of {target} has a Cq.",
                u.well.well,
                hu(cq, 1)
            ),
        };
        findings.push(QpcrFinding {
            kind: if near {
                QpcrFindingKind::BlankNear
            } else {
                QpcrFindingKind::BlankLate
            },
            plate: u.plate.id.clone(),
            wells: vec![u.well.well.clone()],
            sample: u.well.role.label().to_string(),
            target: target.to_string(),
            cq: Some(cq),
            beside: latest.get(target).copied().into_iter().collect(),
            value: gap,
            suggest: false,
            warning: true,
            text,
        });
    }

    // One product: the melt peaks of the sample wells.
    let mut melt_wells = 0;
    let mut melt_spread: f64 = 0.0;
    for u in used.iter().filter(|u| u.well.role == QpcrRole::Sample) {
        let Some(&first) = u.well.melt.first() else {
            continue;
        };
        melt_wells += 1;
        let target = u.well.target.as_str();
        let where_ = name(&u.plate.id);
        let Some(&m) = medians.get(target) else {
            continue;
        };
        melt_spread = melt_spread.max((first - m).abs());
        let one = |kind, text| QpcrFinding {
            kind,
            plate: u.plate.id.clone(),
            wells: vec![u.well.well.clone()],
            sample: u.well.sample.clone(),
            target: target.to_string(),
            cq: u.well.cq,
            beside: vec![m],
            value: Some(first),
            suggest: false,
            warning: true,
            text,
        };
        if u.well.melt.len() > 1 {
            let peaks: Vec<String> = u.well.melt.iter().map(|p| hu(*p, 1)).collect();
            findings.push(one(
                QpcrFindingKind::MeltPeaks,
                format!(
                    "{where_}, {} ({}, {target}) has {} melt peaks, at {} °C: more than one product. One peak doesn't prove the right product either, MIQE 2.0 says, but two show something else was made.",
                    u.well.well,
                    u.well.sample,
                    peaks.len(),
                    and_list(&peaks)
                ),
            ));
        } else if (first - m).abs() > MELT {
            findings.push(one(
                QpcrFindingKind::MeltOff,
                format!(
                    "{where_}, {} ({}, {target}) melts at {} °C, {} °C from {target}'s usual {}: it may hold another product.",
                    u.well.well,
                    u.well.sample,
                    hu(first, 1),
                    hu((first - m).abs(), 1),
                    hu(m, 1)
                ),
            ));
        }
    }

    // The machine's own flags, beside Sandhill's checks.
    for u in &used {
        if u.well.flags.is_empty() {
            continue;
        }
        findings.push(QpcrFinding {
            kind: QpcrFindingKind::MachineFlag,
            plate: u.plate.id.clone(),
            wells: vec![u.well.well.clone()],
            sample: u.well.sample.clone(),
            target: u.well.target.clone(),
            cq: u.well.cq,
            beside: Vec::new(),
            value: None,
            suggest: false,
            warning: false,
            text: format!(
                "{}, {}: the machine flagged it {}.",
                name(&u.plate.id),
                u.well.well,
                and_list(&u.well.flags)
            ),
        });
    }

    let median_spread = median(&mut spread_values);
    let mut checks: Vec<GuidedCheck> = findings
        .iter()
        .filter(|f| f.warning)
        .map(|f| GuidedCheck {
            outcome: GuidedOutcome::Warning,
            text: f.text.clone(),
        })
        .collect();
    let pass = |text: String| GuidedCheck {
        outcome: GuidedOutcome::Pass,
        text,
    };
    if blanks == 0 {
        checks.push(GuidedCheck {
            outcome: GuidedOutcome::Warning,
            text: "There are no blanks (NTC or No-RT), so nothing shows whether a target's wells were contaminated. The report will say the blanks weren't given.".into(),
        });
    } else if blanks_with_cq == 0 {
        checks.push(pass(format!(
            "{} {} no Cq.",
            if blanks == 1 {
                "The one blank".to_string()
            } else {
                format!("All {blanks} blanks")
            },
            if blanks == 1 { "has" } else { "have" }
        )));
    } else if blanks > blanks_with_cq {
        let rest = blanks - blanks_with_cq;
        checks.push(pass(format!(
            "The other {rest} {} no Cq.",
            if rest == 1 {
                "blank has"
            } else {
                "blanks have"
            }
        )));
    }
    let late: Vec<&QpcrFinding> = findings
        .iter()
        .filter(|f| f.kind == QpcrFindingKind::Late)
        .collect();
    checks.push(pass(match late.as_slice() {
        [] => "No sample well is later than cycle 35.".into(),
        [one] => format!(
            "No sample well but {} is later than cycle 35.",
            one.wells[0]
        ),
        many => format!(
            "{} sample wells are later than cycle 35; the rest aren't.",
            many.len()
        ),
    }));
    if melt_wells == 0 {
        checks.push(pass(
            "The files hold no melt peaks, so one product can't be checked here.".into(),
        ));
    } else if !findings.iter().any(|f| {
        matches!(
            f.kind,
            QpcrFindingKind::MeltPeaks | QpcrFindingKind::MeltOff
        )
    }) {
        checks.push(pass(format!(
            "Each target melts at one temperature in every sample well, within {} °C.",
            hu(melt_spread.max(0.1), 1)
        )));
    }
    for f in findings.iter().filter(|f| !f.warning) {
        checks.push(pass(f.text.clone()));
    }
    QpcrChecks {
        sample_wells,
        blanks,
        blanks_with_cq,
        median_spread,
        findings,
        spreads,
        checks,
    }
}

/// Each target's median first melt peak over its sample wells.
fn melt_medians<'a>(used: &[Used<'a>]) -> BTreeMap<&'a str, f64> {
    let mut peaks: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    for u in used.iter().filter(|u| u.well.role == QpcrRole::Sample) {
        if let Some(&first) = u.well.melt.first() {
            peaks.entry(u.well.target.as_str()).or_default().push(first);
        }
    }
    peaks
        .into_iter()
        .filter_map(|(target, mut values)| median(&mut values).map(|m| (target, m)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use sandhill_proto::{QpcrEfficiency, QpcrLayout};

    fn well(name: &str, sample: &str, target: &str, cq: Option<f64>) -> QpcrWell {
        let mut w = QpcrWell::new(name);
        w.sample = sample.into();
        w.target = target.into();
        w.cq = cq;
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

    fn triple(row: &str, col: usize, sample: &str, target: &str, cqs: [f64; 3]) -> Vec<QpcrWell> {
        cqs.iter()
            .enumerate()
            .map(|(i, cq)| {
                well(
                    &format!("{}{}", (row.as_bytes()[0] + i as u8) as char, col),
                    sample,
                    target,
                    Some(*cq),
                )
            })
            .collect()
    }

    fn target(name: &str, kind: QpcrTargetKind) -> QpcrTarget {
        QpcrTarget {
            target: name.into(),
            kind,
            guessed: false,
            efficiency: QpcrEfficiency::Assumed,
            standards: None,
            wells: 0,
            samples: 0,
        }
    }

    fn kinds(checks: &QpcrChecks) -> Vec<(QpcrFindingKind, Vec<String>)> {
        checks
            .findings
            .iter()
            .map(|f| (f.kind, f.wells.clone()))
            .collect()
    }

    /// Kerwin's failed well (phase 0): 38.27 beside 14.07 and 15.58, whose
    /// partners differ by 1.51 and so escape section 12's first rule.
    #[test]
    fn a_well_far_from_both_partners_is_suggested_even_when_they_disagree() {
        let plates = vec![plate(
            "p1",
            triple("A", 9, "Enza_3", "FKBP5", [14.07, 15.58, 38.27]),
        )];
        let checks = run(&plates, &[], &ImageSamples::default(), &[]);
        let far: Vec<_> = checks
            .findings
            .iter()
            .filter(|f| f.kind == QpcrFindingKind::FarFromAll)
            .collect();
        assert_eq!(far.len(), 1);
        assert_eq!(far[0].wells, vec!["C9".to_string()]);
        assert!(far[0].suggest && far[0].warning);
        assert!(
            far[0].text.contains("22.7 cycles or more from both"),
            "{}",
            far[0].text
        );
        assert!(
            far[0].text.contains("which differ by 1.51 themselves"),
            "{}",
            far[0].text
        );
        // Late, but never left out by Sandhill.
        assert!(kinds(&checks).contains(&(QpcrFindingKind::Late, vec!["C9".into()])));
        assert_eq!(checks.sample_wells, 3);

        // Left out by the person: the two left get section 12's warning.
        let left = [QpcrLeftOut {
            plate: "p1".into(),
            well: "C9".into(),
            reason: "Far from both partners.".into(),
        }];
        let checks = run(&plates, &[], &ImageSamples::default(), &left);
        assert_eq!(
            kinds(&checks),
            vec![(QpcrFindingKind::TwoDisagree, vec!["A9".into(), "B9".into()])]
        );
        assert!(checks.findings[0].text.contains("differ by 1.51 cycles"));
    }

    #[test]
    fn one_well_off_while_two_agree_is_the_odd_one_out() {
        let plates = vec![plate(
            "p1",
            triple("A", 5, "R1881_2", "KLK3", [22.80, 24.04, 22.87]),
        )];
        let checks = run(&plates, &[], &ImageSamples::default(), &[]);
        assert_eq!(
            kinds(&checks),
            vec![(QpcrFindingKind::OddOneOut, vec!["B5".into()])]
        );
        let f = &checks.findings[0];
        assert!(f.suggest);
        assert!(
            f.text
                .contains("1.2 cycles after its two partners, which agree within 0.07"),
            "{}",
            f.text
        );
    }

    #[test]
    fn wells_that_spread_without_an_odd_one_are_listed_only() {
        let plates = vec![plate(
            "p1",
            triple("A", 1, "Veh_1", "KLK3", [25.0, 25.4, 25.8]),
        )];
        let checks = run(&plates, &[], &ImageSamples::default(), &[]);
        assert_eq!(
            kinds(&checks),
            vec![(
                QpcrFindingKind::Spread,
                vec!["A1".into(), "B1".into(), "C1".into()]
            )]
        );
        assert!(!checks.findings[0].suggest);
        // Three wells all far apart: no suggestion either.
        let plates = vec![plate(
            "p1",
            triple("A", 1, "Veh_1", "KLK3", [20.0, 24.0, 28.0]),
        )];
        let checks = run(&plates, &[], &ImageSamples::default(), &[]);
        assert_eq!(checks.findings.len(), 1);
        assert!(!checks.findings[0].suggest);
        assert!(checks.findings[0].text.contains("all disagree"));
    }

    #[test]
    fn wells_without_a_cq_are_counted_and_a_sample_without_any_is_not_detected() {
        let mut wells = triple("A", 1, "Veh_1", "KLK3", [25.0, 25.1, 25.05]);
        wells[2].cq = None;
        wells[2].no_cq = "Undetermined".into();
        let mut none = triple("A", 2, "Veh_2", "KLK3", [0.0; 3]);
        for w in &mut none {
            w.cq = None;
        }
        wells.extend(none);
        let checks = run(&[plate("p1", wells)], &[], &ImageSamples::default(), &[]);
        let k = kinds(&checks);
        assert!(k.contains(&(QpcrFindingKind::NoCq, vec!["C1".into()])));
        assert!(k.contains(&(
            QpcrFindingKind::NotDetected,
            vec!["A2".into(), "B2".into(), "C2".into()]
        )));
        // Neither is a number.
        assert!(checks.findings.iter().all(|f| f.cq.is_none()));
        assert!(
            checks
                .checks
                .iter()
                .any(|c| c.text.contains("“Undetermined”"))
        );
    }

    #[test]
    fn blanks_are_judged_against_the_latest_sample() {
        let mut wells = triple("A", 1, "Veh_1", "TMPRSS2", [25.40, 25.49, 25.33]);
        let mut ntc = well("D1", "", "TMPRSS2", Some(37.92));
        ntc.role = QpcrRole::Ntc;
        ntc.melt = vec![74.5];
        let mut near = well("D2", "", "TMPRSS2", Some(28.0));
        near.role = QpcrRole::NoRt;
        let mut clean = well("D3", "", "TMPRSS2", None);
        clean.role = QpcrRole::Ntc;
        for w in &mut wells {
            w.melt = vec![81.9];
        }
        wells.extend([ntc, near, clean]);
        let checks = run(&[plate("p1", wells)], &[], &ImageSamples::default(), &[]);
        let late = checks.findings.iter().find(|f| f.wells == ["D1"]).unwrap();
        assert_eq!(late.kind, QpcrFindingKind::BlankLate);
        assert!(
            late.text
                .contains("12.4 cycles after the latest sample, and melts at 74.5 °C, not 81.9"),
            "{}",
            late.text
        );
        let near = checks.findings.iter().find(|f| f.wells == ["D2"]).unwrap();
        assert_eq!(near.kind, QpcrFindingKind::BlankNear);
        assert!(near.text.contains("DNA left in the RNA"));
        assert_eq!((checks.blanks, checks.blanks_with_cq), (3, 2));
        assert!(
            checks
                .checks
                .iter()
                .any(|c| c.text == "The other 1 blank has no Cq.")
        );
    }

    #[test]
    fn a_second_melt_peak_and_a_peak_off_the_median_are_named() {
        let mut wells = triple("A", 1, "Veh_1", "KLK3", [25.0, 25.1, 25.05]);
        wells.extend(triple("A", 2, "Veh_2", "KLK3", [25.0, 25.1, 25.05]));
        for w in &mut wells {
            w.melt = vec![82.6];
        }
        wells[1].melt = vec![82.6, 76.1];
        wells[4].melt = vec![84.1];
        let checks = run(&[plate("p1", wells)], &[], &ImageSamples::default(), &[]);
        let k = kinds(&checks);
        assert!(k.contains(&(QpcrFindingKind::MeltPeaks, vec!["B1".into()])));
        assert!(k.contains(&(QpcrFindingKind::MeltOff, vec!["B2".into()])));
    }

    #[test]
    fn targets_not_used_and_samples_not_kept_are_not_checked() {
        let plates = vec![plate(
            "p1",
            triple("A", 5, "R1881_2", "KLK2", [22.80, 24.04, 22.87]),
        )];
        let checks = run(
            &plates,
            &[target("KLK2", QpcrTargetKind::NotUsed)],
            &ImageSamples::default(),
            &[],
        );
        assert!(checks.findings.is_empty());
        let mut samples = ImageSamples::default();
        samples.rows.push(sandhill_proto::ImageSample {
            sample: "R1881_2".into(),
            fields: 3,
            usable_fields: 3,
            keep: false,
            factors: Default::default(),
        });
        let checks = run(&plates, &[], &samples, &[]);
        assert!(checks.findings.is_empty());
    }

    proptest! {
        /// Adding the same number of cycles to every well of a sample
        /// changes none of the replicate findings (lateness aside).
        #[test]
        fn shifting_a_samples_wells_together_changes_no_finding(
            a in 15.0f64..30.0, b in 15.0f64..30.0, c in 15.0f64..30.0, shift in -4.0f64..4.0,
        ) {
            let base = vec![plate("p1", triple("A", 1, "S", "T", [a, b, c]))];
            let moved = vec![plate("p1", triple("A", 1, "S", "T", [a + shift, b + shift, c + shift]))];
            let keep = |checks: QpcrChecks| -> Vec<(QpcrFindingKind, Vec<String>, bool)> {
                checks.findings.into_iter()
                    .filter(|f| f.kind != QpcrFindingKind::Late)
                    .map(|f| (f.kind, f.wells, f.suggest))
                    .collect()
            };
            // Equal up to rounding at a threshold's very edge.
            let edge = |x: f64, y: f64| [FAR, ODD, AGREE, TWO_APART].iter().any(|t| ((x - y).abs() - t).abs() < 1e-9);
            prop_assume!(!(edge(a, b) || edge(b, c) || edge(a, c)));
            prop_assert_eq!(
                keep(run(&base, &[], &ImageSamples::default(), &[])),
                keep(run(&moved, &[], &ImageSamples::default(), &[]))
            );
        }

        /// Sandhill never leaves a well out by itself: every suggested well
        /// is still counted, and no finding has a Cq the wells didn't.
        #[test]
        fn suggestions_leave_every_well_counted(cqs in proptest::collection::vec(proptest::option::of(10.0f64..40.0), 1..6)) {
            let wells: Vec<QpcrWell> = cqs.iter().enumerate()
                .map(|(i, cq)| well(&format!("A{}", i + 1), "S", "T", *cq))
                .collect();
            let checks = run(&[plate("p1", wells)], &[], &ImageSamples::default(), &[]);
            prop_assert_eq!(checks.sample_wells as usize, cqs.len());
            let had: Vec<f64> = cqs.iter().flatten().copied().collect();
            for f in &checks.findings {
                if let Some(cq) = f.cq {
                    prop_assert!(had.contains(&cq));
                }
            }
        }
    }
}
