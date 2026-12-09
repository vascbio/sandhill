//! Reading the plan back (phase 5 of `docs/design/western-qpcr-plan.md`,
//! drawing `plates-from-plan`): the plate layout Experiment design wrote,
//! read with the exports. Each export plate is matched to a planned plate;
//! a well the export leaves unnamed takes its sample, target and role from
//! the layout, the Cq always from the export; where the two differ the
//! export's names are kept and the well is marked.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use sandhill_proto::{
    GuidedCheck, GuidedOutcome, PLATE_LAYOUT, PLATE_LAYOUT_COLUMNS, PlannedWell, QpcrPlanDiffers,
    QpcrPlate, QpcrRole, qpcr_half_up,
};

use super::read;

/// The layout in `design/plate-layout.tsv`, or none.
pub(crate) fn read_layout(project: &Path) -> Vec<PlannedWell> {
    std::fs::read_to_string(project.join(PLATE_LAYOUT))
        .ok()
        .and_then(|text| parse_layout(&text))
        .unwrap_or_default()
}

/// The layout's rows, when its header is the one Experiment design writes.
pub(crate) fn parse_layout(text: &str) -> Option<Vec<PlannedWell>> {
    let mut lines = text.lines();
    let header: Vec<&str> = lines.next()?.split('\t').map(str::trim).collect();
    if header != PLATE_LAYOUT_COLUMNS {
        return None;
    }
    let mut out = Vec::new();
    for line in lines.filter(|l| !l.trim().is_empty()) {
        let cells: Vec<&str> = line.split('\t').collect();
        let cell = |i: usize| cells.get(i).map_or("", |c| c.trim());
        let holds: QpcrRole =
            serde_json::from_value(serde_json::Value::String(cell(2).into())).ok()?;
        out.push(PlannedWell {
            plate: cell(0).parse().ok()?,
            well: read::well_name(cell(1))?,
            holds,
            sample: cell(3).to_string(),
            target: cell(4).to_string(),
            quantity: cell(5).parse().ok(),
        });
    }
    Some(out)
}

/// The number after "plate" in a file's name: "plate2_…" is 2.
fn number_in_name(file: &str) -> Option<u32> {
    let name = file.rsplit('/').next().unwrap_or(file).to_lowercase();
    let at = name.find("plate")? + "plate".len();
    let digits: String = name[at..]
        .chars()
        .skip_while(|c| matches!(c, ' ' | '_' | '-' | '#'))
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// What reading the plan back found.
#[derive(Default)]
pub(super) struct Filled {
    pub checks: Vec<GuidedCheck>,
    pub differs: Vec<QpcrPlanDiffers>,
    /// Each plate named from the plan, with its planned number.
    pub from_plan: Vec<(String, u32)>,
}

/// Each export plate's planned plate: the one whose sample names agree
/// most with the export's, else the number in the file's name, else the
/// next one in order.
fn match_plates(plates: &[QpcrPlate], plan: &[PlannedWell]) -> Vec<Option<u32>> {
    let numbers: BTreeSet<u32> = plan
        .iter()
        .filter(|w| w.holds != QpcrRole::Standard)
        .map(|w| w.plate)
        .collect();
    let efficiency: BTreeSet<u32> = plan
        .iter()
        .filter(|w| w.holds == QpcrRole::Standard)
        .map(|w| w.plate)
        .collect();
    let all: Vec<u32> = numbers.iter().chain(&efficiency).copied().collect();
    let mut used: BTreeSet<u32> = BTreeSet::new();
    let mut out = vec![None; plates.len()];
    // By the names first: a plate whose export names agree with one plan.
    for (pi, plate) in plates.iter().enumerate() {
        if plate.table.is_some() {
            continue;
        }
        let score = |n: u32| {
            plate
                .wells
                .iter()
                .filter(|w| !w.sample.is_empty())
                .filter(|w| {
                    plan.iter().any(|p| {
                        p.plate == n
                            && p.well == w.well
                            && p.sample == w.sample
                            && (w.target.is_empty() || p.target == w.target)
                    })
                })
                .count()
        };
        let scores: Vec<(u32, usize)> = all.iter().map(|&n| (n, score(n))).collect();
        let best = scores.iter().map(|s| s.1).max().unwrap_or(0);
        let top: Vec<u32> = scores.iter().filter(|s| s.1 == best).map(|s| s.0).collect();
        if best > 0 && top.len() == 1 && !used.contains(&top[0]) {
            out[pi] = Some(top[0]);
            used.insert(top[0]);
        }
    }
    for (pi, plate) in plates.iter().enumerate() {
        if out[pi].is_some() || plate.table.is_some() {
            continue;
        }
        if let Some(n) =
            number_in_name(&plate.file).filter(|n| all.contains(n) && !used.contains(n))
        {
            out[pi] = Some(n);
            used.insert(n);
        }
    }
    for (pi, plate) in plates.iter().enumerate() {
        if out[pi].is_some() || plate.table.is_some() {
            continue;
        }
        if let Some(&n) = all.iter().find(|n| !used.contains(n)) {
            out[pi] = Some(n);
            used.insert(n);
        }
    }
    out
}

/// The plan's names on the export's wells.
pub(super) fn fill(plates: &mut [QpcrPlate], plan: &[PlannedWell]) -> Filled {
    let mut filled = Filled::default();
    if plan.is_empty() {
        return filled;
    }
    let matched = match_plates(plates, plan);
    let mut took = 0usize;
    let mut named_in_export = 0usize;
    let mut missing: Vec<String> = Vec::new();
    for (pi, (plate, number)) in plates.iter_mut().zip(matched).enumerate() {
        let Some(number) = number else { continue };
        let planned: BTreeMap<&str, &PlannedWell> = plan
            .iter()
            .filter(|w| w.plate == number)
            .map(|w| (w.well.as_str(), w))
            .collect();
        filled.from_plan.push((plate.id.clone(), number));
        let label = format!("Plate {}", pi + 1);
        for well in &mut plate.wells {
            let unnamed = well.sample.is_empty() && well.target.is_empty();
            match planned.get(well.well.as_str()) {
                Some(p) if unnamed => {
                    well.sample = p.sample.clone();
                    well.target = p.target.clone();
                    if well.role == QpcrRole::Sample || p.holds != QpcrRole::Sample {
                        well.role = p.holds;
                    }
                    if well.quantity.is_none() {
                        well.quantity = p.quantity;
                    }
                    took += 1;
                }
                Some(p) => {
                    named_in_export += 1;
                    if well.target.is_empty() {
                        well.target = p.target.clone();
                    }
                    let sample_differs = !well.sample.is_empty()
                        && p.holds == QpcrRole::Sample
                        && well.sample != p.sample;
                    let target_differs = well.target != p.target;
                    if sample_differs || target_differs {
                        let said = |sample: &str, target: &str| {
                            if sample.is_empty() {
                                target.to_string()
                            } else {
                                format!("{sample} for {target}")
                            }
                        };
                        filled.differs.push(QpcrPlanDiffers {
                            plate: plate.id.clone(),
                            well: well.well.clone(),
                            text: format!(
                                "{label}, well {}: the export says {}, the plan {}; the export’s names are kept.",
                                well.well,
                                said(&well.sample, &well.target),
                                said(&p.sample, &p.target)
                            ),
                        });
                    }
                }
                None if well.cq.is_some() => {
                    filled.differs.push(QpcrPlanDiffers {
                        plate: plate.id.clone(),
                        well: well.well.clone(),
                        text: format!(
                            "{label}, well {}: the plan leaves it empty, but the machine read a Cq of {}. A sample put in the wrong well, or a splash: say what it held, or leave it out.",
                            well.well,
                            qpcr_half_up(well.cq.unwrap_or_default(), 2)
                        ),
                    });
                }
                None => {}
            }
        }
        for (name, p) in &planned {
            let has_cq = plate
                .wells
                .iter()
                .any(|w| w.well == *name && w.cq.is_some());
            if p.holds == QpcrRole::Sample && !has_cq {
                missing.push(format!("{label} {name}"));
            }
        }
        // Named from the plan: the plate's target isn't typed; a well the
        // plan leaves empty is marked on its own.
        plate.needs_target = false;
    }
    if filled.from_plan.is_empty() {
        return filled;
    }
    let other = if filled.differs.is_empty() {
        "every"
    } else {
        "every other"
    };
    if took > 0 && named_in_export == 0 {
        filled.checks.push(GuidedCheck {
            outcome: GuidedOutcome::Pass,
            text: format!(
                "The export names no samples, as is common: {other} well took its sample and target from the plate layout."
            ),
        });
    } else if took > 0 {
        filled.checks.push(GuidedCheck {
            outcome: GuidedOutcome::Pass,
            text: format!(
                "{took} unnamed {} took their sample and target from the plate layout; the export named the rest.",
                if took == 1 { "well" } else { "wells" }
            ),
        });
    } else {
        filled.checks.push(GuidedCheck {
            outcome: GuidedOutcome::Pass,
            text: "The export names every well; Sandhill keeps its names and compares them with the plate layout.".into(),
        });
    }
    if missing.is_empty() {
        filled.checks.push(GuidedCheck {
            outcome: GuidedOutcome::Pass,
            text: "Every planned well has a Cq except the NTC and No-RT wells, as planned.".into(),
        });
    } else {
        let shown: Vec<&str> = missing.iter().take(6).map(String::as_str).collect();
        filled.checks.push(GuidedCheck {
            outcome: GuidedOutcome::Warning,
            text: format!(
                "{} planned sample {} no Cq: {}{}. A well left unfilled, or one that didn’t rise.",
                missing.len(),
                if missing.len() == 1 {
                    "well has"
                } else {
                    "wells have"
                },
                shown.join(", "),
                if missing.len() > shown.len() {
                    ", …"
                } else {
                    ""
                }
            ),
        });
    }
    for d in &filled.differs {
        filled.checks.push(GuidedCheck {
            outcome: GuidedOutcome::Warning,
            text: d.text.clone(),
        });
    }
    filled
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plate_number_is_read_from_a_file_name() {
        assert_eq!(
            number_in_name("data/plate2 -  Quantification Cq Results.csv"),
            Some(2)
        );
        assert_eq!(number_in_name("data/cfx_plate_3.csv"), Some(3));
        assert_eq!(number_in_name("data/KLK3.csv"), None);
    }

    #[test]
    fn a_layout_reads_back_as_written() {
        let text = "plate\twell\tholds\tsample\ttarget\tquantity\n1\tA1\tsample\tVeh_1\tKLK3\t\n1\tG1\tntc\t\tKLK3\t\n2\tC5\tstandard\tPool\tTBP\t0.0001\n";
        let wells = parse_layout(text).unwrap();
        assert_eq!(wells.len(), 3);
        assert_eq!(wells[1].holds, QpcrRole::Ntc);
        assert_eq!(wells[2].quantity, Some(0.0001));
        assert!(parse_layout("plate\twell\n1\tA1\n").is_none());
    }
}
