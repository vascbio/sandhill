//! Calibrating between plates (Juanjose, 2026-12-09, Q1161;
//! `docs/design/western-qpcr-plan.md`, phase 5). A gene whose wells are on
//! more than one plate is compared across plates; samples run on two
//! plates show the plates' own difference, which is taken off the later
//! plate's wells of that gene before anything is compared (Hellemans and
//! others 2007, qBase's inter-run calibrators). Each plate is tied to the
//! first plate holding the gene, by two or more samples on both; with
//! fewer it isn't tied, and Your plates says so. The wells keep the Cq the
//! machine wrote; only the sums in `expression.rs` use the moved values.

use std::collections::BTreeMap;

use sandhill_proto::{GuidedQpcr, QpcrCalibration, QpcrRole, QpcrShared};

use super::checks::used;

/// The fewest samples on both plates that tie them (Q1161).
pub(crate) const FEWEST: usize = 2;

/// Each gene's later plates tied to the first plate holding it, in the
/// targets' order, whether or not calibrating is switched on.
pub(crate) fn tie(qpcr: &GuidedQpcr) -> Vec<QpcrCalibration> {
    // Each sample's mean Cq of each gene on each plate, over the wells the
    // checks use (not left out, not omitted, of a sample kept).
    let mut sums: BTreeMap<(&str, &str, &str), (f64, u32)> = BTreeMap::new();
    for u in used(&qpcr.plates, &qpcr.targets, &qpcr.samples, &qpcr.left_out) {
        let w = u.well;
        if w.role != QpcrRole::Sample || w.target.is_empty() || w.sample.is_empty() {
            continue;
        }
        if let Some(cq) = w.cq {
            let sum = sums
                .entry((w.target.as_str(), u.plate.id.as_str(), w.sample.as_str()))
                .or_default();
            sum.0 += cq;
            sum.1 += 1;
        }
    }
    let mean = |target: &str, plate: &str, sample: &str| {
        sums.get(&(target, plate, sample))
            .map(|(s, n)| s / f64::from(*n))
    };
    let mut out = Vec::new();
    for target in qpcr.targets.iter().map(|t| t.target.as_str()) {
        let plates: Vec<&str> = qpcr
            .plates
            .iter()
            .map(|p| p.id.as_str())
            .filter(|p| sums.keys().any(|(t, pl, _)| *t == target && pl == p))
            .collect();
        let Some((&against, later)) = plates.split_first() else {
            continue;
        };
        for &plate in later {
            let shared: Vec<QpcrShared> = sums
                .keys()
                .filter(|(t, pl, _)| *t == target && *pl == plate)
                .filter_map(|(_, _, sample)| {
                    Some(QpcrShared {
                        sample: (*sample).to_string(),
                        against: mean(target, against, sample)?,
                        plate: mean(target, plate, sample)?,
                    })
                })
                .collect();
            if shared.len() < FEWEST {
                continue;
            }
            let differences: Vec<f64> = shared.iter().map(|s| s.plate - s.against).collect();
            let offset = differences.iter().sum::<f64>() / differences.len() as f64;
            let spread = differences.iter().copied().fold(f64::MIN, f64::max)
                - differences.iter().copied().fold(f64::MAX, f64::min);
            out.push(QpcrCalibration {
                target: target.to_string(),
                plate: plate.to_string(),
                against: against.to_string(),
                shared,
                offset,
                spread,
            });
        }
    }
    out
}

/// What is taken off each gene's wells on each plate: none when
/// calibrating is switched off.
pub(crate) fn offsets(qpcr: &GuidedQpcr) -> BTreeMap<(String, String), f64> {
    if qpcr.edits.no_calibration {
        return BTreeMap::new();
    }
    tie(qpcr)
        .into_iter()
        .map(|c| ((c.target, c.plate), c.offset))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandhill_proto::{QpcrPlate, QpcrTarget, QpcrWell};

    fn well(name: &str, sample: &str, target: &str, cq: f64) -> QpcrWell {
        serde_json::from_value(serde_json::json!({
            "well": name, "sample": sample, "target": target, "role": "sample", "cq": cq,
        }))
        .unwrap()
    }

    fn plate(id: &str, wells: Vec<QpcrWell>) -> QpcrPlate {
        serde_json::from_value(serde_json::json!({
            "id": id, "file": format!("data/{id}.csv"), "layout": "cfx", "wells": wells,
        }))
        .unwrap()
    }

    fn target(name: &str) -> QpcrTarget {
        serde_json::from_value(serde_json::json!({
            "target": name, "kind": "interest", "efficiency": {"from": "assumed"},
            "wells": 0, "samples": 0,
        }))
        .unwrap()
    }

    /// KLK3 on two plates, three samples on both, plate 2 planted 0.4
    /// cycles later (each well of a sample on plate 2 = plate 1's + 0.4,
    /// with a little scatter).
    fn split(later: f64, scatter: [f64; 3]) -> GuidedQpcr {
        let mut p1 = Vec::new();
        let mut p2 = Vec::new();
        for (i, (sample, cq)) in [("Veh_1", 28.0), ("R1881_1", 23.1), ("Enza_1", 25.6)]
            .into_iter()
            .enumerate()
        {
            for r in 0..3 {
                let jitter = 0.02 * r as f64;
                p1.push(well(
                    &format!("A{}", 3 * i + r + 1),
                    sample,
                    "KLK3",
                    cq + jitter,
                ));
                p2.push(well(
                    &format!("A{}", 3 * i + r + 1),
                    sample,
                    "KLK3",
                    cq + jitter + later + scatter[i],
                ));
            }
        }
        // Samples only on one plate or the other.
        p1.push(well("B1", "Veh_2", "KLK3", 27.9));
        p2.push(well("B1", "Veh_5", "KLK3", 28.3));
        GuidedQpcr {
            plates: vec![plate("p1", p1), plate("p2", p2)],
            targets: vec![target("KLK3")],
            ..GuidedQpcr::default()
        }
    }

    #[test]
    fn a_planted_plate_offset_is_recovered_from_the_samples_on_both() {
        let qpcr = split(0.4, [0.01, -0.02, 0.01]);
        let tied = tie(&qpcr);
        assert_eq!(tied.len(), 1);
        let c = &tied[0];
        assert_eq!(
            (c.target.as_str(), c.plate.as_str(), c.against.as_str()),
            ("KLK3", "p2", "p1")
        );
        let names: Vec<&str> = c.shared.iter().map(|s| s.sample.as_str()).collect();
        assert_eq!(names, ["Enza_1", "R1881_1", "Veh_1"]);
        assert!((c.offset - 0.4).abs() < 1e-9, "{c:?}");
        assert!((c.spread - 0.03).abs() < 1e-9, "{c:?}");
        let moved = offsets(&qpcr);
        assert!((moved[&("KLK3".to_string(), "p2".to_string())] - 0.4).abs() < 1e-9);
    }

    #[test]
    fn switched_off_nothing_moves_and_one_shared_sample_ties_nothing() {
        let mut qpcr = split(0.4, [0.0; 3]);
        qpcr.edits.no_calibration = true;
        assert!(offsets(&qpcr).is_empty());
        assert_eq!(tie(&qpcr).len(), 1, "still shown");
        // Only Veh_1 on both plates.
        let mut one = split(0.4, [0.0; 3]);
        one.plates[1]
            .wells
            .retain(|w| w.sample == "Veh_1" || w.sample == "Veh_5");
        assert!(tie(&one).is_empty());
    }

    /// The fold changes' sums take the offset off plate 2's wells: Veh_5,
    /// only on plate 2, comes back 0.4 cycles earlier; switched off, as
    /// read.
    #[test]
    fn the_sums_behind_the_fold_changes_use_the_calibrated_cq() {
        let mut qpcr = split(0.4, [0.0; 3]);
        for sample in ["Veh_1", "R1881_1", "Enza_1", "Veh_2", "Veh_5"] {
            qpcr.samples.rows.push(
                serde_json::from_value(serde_json::json!({
                    "sample": sample, "fields": 3, "usable_fields": 3, "keep": true,
                    "factors": {"group": sample.split('_').next().unwrap()},
                }))
                .unwrap(),
            );
        }
        let cq = |q: &GuidedQpcr, s: &str| super::super::expression::Measured::of(q).cq[s]["KLK3"];
        assert!((cq(&qpcr, "Veh_5") - 27.9).abs() < 1e-9);
        assert!(
            (cq(&qpcr, "Veh_2") - 27.9).abs() < 1e-9,
            "plate 1 isn't moved"
        );
        // A sample on both: its six wells, plate 2's moved onto plate 1.
        assert!((cq(&qpcr, "Veh_1") - 28.02).abs() < 1e-9);
        qpcr.edits.no_calibration = true;
        assert!((cq(&qpcr, "Veh_5") - 28.3).abs() < 1e-9);
    }

    #[test]
    fn samples_that_disagree_show_in_the_spread() {
        let qpcr = split(0.4, [0.0, 0.6, 0.0]);
        let c = &tie(&qpcr)[0];
        assert!((c.spread - 0.6).abs() < 1e-9, "{c:?}");
        assert!(c.spread > sandhill_proto::QPCR_CALIBRATION_SPREAD);
    }
}
