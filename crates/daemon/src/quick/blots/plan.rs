//! Reading the loading order back (phase 5 of
//! `docs/design/western-qpcr-plan.md`, drawing `lanes-from-plan`): the
//! lanes found on a membrane are named from the gel Experiment design
//! planned, but only when as many were found as were planned; Your
//! samples takes each sample's group and experiment from it, so nothing is
//! guessed from the names.

use std::path::Path;

use sandhill_proto::{
    BlotLane, BlotLaneHolds, LOADING_ORDER, LOADING_ORDER_COLUMNS, PlannedHolds, PlannedLane,
};

/// The loading order in `design/loading-order.tsv`, or none.
pub(crate) fn read_loading_order(project: &Path) -> Vec<PlannedLane> {
    std::fs::read_to_string(project.join(LOADING_ORDER))
        .ok()
        .and_then(|text| parse_loading_order(&text))
        .unwrap_or_default()
}

/// The order's rows, when its header is the one Experiment design writes.
pub(crate) fn parse_loading_order(text: &str) -> Option<Vec<PlannedLane>> {
    let mut lines = text.lines();
    let header: Vec<&str> = lines.next()?.split('\t').map(str::trim).collect();
    if header != LOADING_ORDER_COLUMNS {
        return None;
    }
    let mut out = Vec::new();
    for line in lines.filter(|l| !l.trim().is_empty()) {
        let cells: Vec<&str> = line.split('\t').collect();
        let cell = |i: usize| cells.get(i).map_or("", |c| c.trim());
        let holds: PlannedHolds =
            serde_json::from_value(serde_json::Value::String(cell(2).into())).ok()?;
        out.push(PlannedLane {
            gel: cell(0).parse().ok()?,
            lane: cell(1).parse().ok()?,
            holds,
            sample: cell(3).to_string(),
            group: cell(4).to_string(),
            experiment: cell(5).parse().ok(),
            load_ug: cell(6).parse().ok(),
        });
    }
    Some(out)
}

/// Gel `gel`'s lanes that hold something, in their order: what the
/// pictures can show.
pub(crate) fn loaded(planned: &[PlannedLane], gel: u32) -> Vec<&PlannedLane> {
    let mut lanes: Vec<&PlannedLane> = planned
        .iter()
        .filter(|l| l.gel == gel && l.holds != PlannedHolds::Empty)
        .collect();
    lanes.sort_by_key(|l| l.lane);
    lanes
}

/// The planned lanes `found` lanes stand for: every lane that holds
/// something, or all but the marker when the picture doesn't show it (a
/// chemiluminescence picture rarely shows a prestained ladder); none when
/// the counts differ otherwise.
pub(crate) fn matched(
    planned: &[PlannedLane],
    gel: u32,
    found: usize,
) -> Option<Vec<&PlannedLane>> {
    let plan = loaded(planned, gel);
    if plan.is_empty() {
        return None;
    }
    if plan.len() == found {
        return Some(plan);
    }
    if plan.len() == found + 1 && plan[0].holds == PlannedHolds::Marker {
        return Some(plan[1..].to_vec());
    }
    None
}

/// Names `lanes` from gel `gel`'s loading order when they match it (as
/// [`matched`] says); returns whether it did.
pub(crate) fn name_lanes(lanes: &mut [BlotLane], planned: &[PlannedLane], gel: u32) -> bool {
    let Some(plan) = matched(planned, gel, lanes.len()) else {
        return false;
    };
    for (lane, p) in lanes.iter_mut().zip(plan) {
        lane.holds = match p.holds {
            PlannedHolds::Marker => BlotLaneHolds::Marker,
            PlannedHolds::Series => BlotLaneHolds::Series,
            PlannedHolds::Empty => BlotLaneHolds::Empty,
            PlannedHolds::Sample => BlotLaneHolds::Sample,
        };
        lane.sample = if p.holds == PlannedHolds::Sample {
            p.sample.clone()
        } else {
            String::new()
        };
        lane.load_ug = p.load_ug;
    }
    true
}

/// A planned sample's group and experiment.
pub(crate) fn factors(planned: &[PlannedLane], sample: &str) -> Option<(String, Option<String>)> {
    planned
        .iter()
        .find(|l| l.holds == PlannedHolds::Sample && l.sample == sample)
        .map(|l| (l.group.clone(), l.experiment.map(|e| e.to_string())))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORDER: &str = "gel\tlane\tholds\tsample\tgroup\texperiment\tload_ug\n1\t1\tmarker\t\t\t\t\n1\t2\tsample\tVeh_1\tVeh\t1\t20\n1\t3\tsample\tR1881_1\tR1881\t1\t20\n1\t4\tseries\tPool\t\t\t40\n1\t5\tempty\t\t\t\t\n";

    fn found(n: usize) -> Vec<BlotLane> {
        (0..n)
            .map(|i| BlotLane {
                left: i as f64 * 10.0,
                right: i as f64 * 10.0 + 8.0,
                ..BlotLane::default()
            })
            .collect()
    }

    #[test]
    fn lanes_are_named_only_when_as_many_are_found_as_planned() {
        let planned = parse_loading_order(ORDER).unwrap();
        assert_eq!(planned.len(), 5);
        let mut four = found(4);
        assert!(name_lanes(&mut four, &planned, 1));
        assert_eq!(four[0].holds, BlotLaneHolds::Marker);
        assert_eq!(
            (four[2].sample.as_str(), four[2].load_ug),
            ("R1881_1", Some(20.0))
        );
        assert_eq!(
            (four[3].holds, four[3].load_ug),
            (BlotLaneHolds::Series, Some(40.0))
        );
        // The picture doesn't show the marker: three lanes are the plan's
        // two samples and the series step.
        let mut three = found(3);
        assert!(name_lanes(&mut three, &planned, 1));
        assert_eq!(three[0].sample, "Veh_1");
        assert_eq!(three[2].holds, BlotLaneHolds::Series);
        let mut two = found(2);
        assert!(!name_lanes(&mut two, &planned, 1));
        assert!(two.iter().all(|l| l.sample.is_empty()));
        assert!(!name_lanes(&mut found(4), &planned, 2));
        assert_eq!(
            factors(&planned, "R1881_1"),
            Some(("R1881".into(), Some("1".into())))
        );
    }
}
