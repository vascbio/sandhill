//! The exports read again (Juanjose, 2026-12-26): what the wells hold now
//! against what the steps were worked out from, which is `wells.tsv`,
//! written whenever Your plates or the wells left out are saved. Another Cq
//! puts the results out of date and says why; the same ones, also in a file
//! exported again, leave everything as it was.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use sandhill_proto::*;

use super::checks::plate_name;
use super::record::{OMITTED, WELLS_COLUMNS, and_list, tsv, wells_rows};
use crate::quick::step_result;

/// The columns that say which well it is: its file, sheet and place.
const PLACE: [&str; 3] = ["file", "sheet", "well"];
const CQ: [&str; 2] = ["cq", "no_cq"];
const OTHER: [&str; 6] = [
    "sample",
    "target",
    "holds",
    "quantity",
    "melt_peaks",
    "experiment",
];
type Row = BTreeMap<String, String>;
/// Each place's rows, in the table's order: a well read in two dyes has two.
type Wells = BTreeMap<Vec<String>, Vec<Row>>;

fn table(text: &str) -> Wells {
    let mut lines = text.lines();
    let header: Vec<&str> = lines.next().unwrap_or_default().split('\t').collect();
    let mut wells = Wells::new();
    for line in lines {
        let cells = header.iter().zip(line.split('\t'));
        let row: Row = cells.map(|(h, c)| (h.to_string(), c.into())).collect();
        let place = PLACE.map(|column| row.get(column).cloned().unwrap_or_default());
        wells.entry(place.into()).or_default().push(row);
    }
    wells
}

fn now(qpcr: &GuidedQpcr) -> Wells {
    let mut text = WELLS_COLUMNS.join("\t");
    for row in wells_rows(qpcr, &BTreeSet::new()) {
        text.push('\n');
        text.push_str(&row.iter().map(|c| tsv(c)).collect::<Vec<_>>().join("\t"));
    }
    table(&text)
}

/// Both hold the same in these columns, those both tables have.
fn same(columns: &[&str], then: &Row, now: &Row) -> bool {
    columns.iter().all(|column| {
        let (Some(then), Some(now)) = (then.get(*column), now.get(*column)) else {
            return true;
        };
        let number = |cell: &str| cell.parse::<f64>().ok();
        then == now || number(then).is_some_and(|then| Some(then) == number(now))
    })
}

/// What another reading of the wells changed.
#[derive(Default, PartialEq, Eq, Debug)]
struct Changes {
    cq: usize,
    other: usize,
    new: usize,
    gone: usize,
    /// The files and sheets they are in.
    of: BTreeSet<(String, String)>,
}

fn changes(then: &Wells, now: &Wells) -> Changes {
    let mut found = Changes::default();
    let places: BTreeSet<&Vec<String>> = then.keys().chain(now.keys()).collect();
    for place in places {
        let rows = |wells: &Wells| wells.get(place).cloned().unwrap_or_default();
        let (then, now) = (rows(then), rows(now));
        let before = (found.cq, found.other);
        for (then, now) in then.iter().zip(&now) {
            let omitted = |row: &Row| row.get("why").is_some_and(|why| why == OMITTED);
            if !same(&CQ, then, now) {
                found.cq += 1;
            } else if !same(&OTHER, then, now) || omitted(then) != omitted(now) {
                found.other += 1;
            }
        }
        found.new += now.len().saturating_sub(then.len());
        found.gone += then.len().saturating_sub(now.len());
        if before != (found.cq, found.other) || then.len() != now.len() {
            found.of.insert((place[0].clone(), place[1].clone()));
        }
    }
    found
}

/// The wells as the steps were worked out from them; none before Your
/// plates is saved.
fn worked_out_from(project: &Path) -> Option<Wells> {
    fs::read_to_string(project.join(QPCR_WELLS))
        .ok()
        .map(|text| table(&text))
}

/// Why what was worked out is out of date, when the wells are others now.
fn why(project: &Path, qpcr: &GuidedQpcr) -> Option<String> {
    let found = changes(&worked_out_from(project)?, &now(qpcr));
    if found.of.is_empty() {
        return None;
    }
    let numbers = qpcr.plates.iter().filter_map(|plate| {
        let sheet = plate.sheet.clone().unwrap_or_default();
        let changed = found.of.contains(&(plate.file.clone(), sheet));
        changed.then(|| plate_name(&qpcr.plates, &plate.id))
    });
    let numbers: Vec<String> = numbers
        .map(|name| name.trim_start_matches("Plate ").to_string())
        .collect();
    let exports = match numbers.as_slice() {
        [] => "The exports are others than those".to_string(),
        [one] => format!("Plate {one}'s export is another than the one"),
        _ => format!(
            "The exports of plates {} are others than those",
            and_list(&numbers)
        ),
    };
    let parts = [
        (found.cq, "holds another Cq", "hold another Cq"),
        (
            found.other,
            "has another name, amount or melt peak",
            "have another name, amount or melt peak",
        ),
        (found.new, "is new", "are new"),
        (found.gone, "is gone", "are gone"),
    ];
    let parts: Vec<String> = parts
        .into_iter()
        .filter(|(n, ..)| *n > 0)
        .map(|(n, one, many)| {
            if n == 1 {
                format!("1 well {one}")
            } else {
                format!("{n} wells {many}")
            }
        })
        .collect();
    Some(format!(
        "{exports} this was worked out from: {}.",
        and_list(&parts)
    ))
}

/// The steps whose results are of other wells than the record's: out of
/// date, and each says why. Asked when the exports were read again, and as
/// the record is read, for an analysis from a Sandhill that took another Cq
/// in without a word.
pub(crate) fn out_of_date(project: &Path, analysis: &mut GuidedAnalysis) {
    let plates = |s: &GuidedStep| s.id == GuidedStepId::Plates;
    let (Some(at), Some(qpcr)) = (
        analysis.steps.iter().position(plates),
        analysis.qpcr.as_deref(),
    ) else {
        return;
    };
    let stands = |step: &GuidedStep| step_result::stands(step);
    if !analysis.steps[at..].iter().any(stands) {
        return;
    }
    if let Some(why) = why(project, qpcr) {
        step_result::outdate_reread(analysis, at, &why);
    }
}

#[cfg(test)]
mod tests {
    use GuidedStepId::*;
    use proptest::prelude::*;

    use super::super::named_tests::Bench;
    use super::super::record::{read_project, save_wells};
    use super::super::save_references;
    use super::*;
    use crate::quick::guided;

    /// Every step after Your plates.
    const AFTER: [GuidedStepId; 6] = [
        Targets,
        Samples,
        WellChecks,
        ReferenceGenes,
        CompareGroups,
        Report,
    ];

    /// An analysis with every step done.
    fn finished() -> Bench {
        let bench = Bench::new(&["Veh_1", "Veh_2", "R1881_1", "R1881_2"]);
        let revision = bench.qpcr().revision;
        save_wells(&bench.project, revision, Vec::new(), true).unwrap();
        save_references(&bench.project, revision + 1, None, true).unwrap();
        // Compare groups and the Report are R's.
        let mut analysis = bench.analysis();
        for step in &mut analysis.steps {
            if step.status == GuidedStatus::NotRun {
                step.status = GuidedStatus::Done;
            }
        }
        save(&bench, &analysis);
        bench
    }

    fn save(bench: &Bench, analysis: &GuidedAnalysis) {
        let _guard = guided::record_lock(&bench.project).unwrap();
        guided::save_record(&bench.project, analysis).unwrap();
    }

    fn export_again(bench: &Bench, change: impl Fn(String) -> String) {
        let file = bench.export("KLK3");
        let text = fs::read_to_string(&file).unwrap();
        fs::write(&file, change(text)).unwrap();
    }

    /// The steps from Your plates on that are out of date, and why.
    fn waiting(bench: &Bench) -> Vec<(GuidedStepId, Option<String>)> {
        let steps = bench.analysis().steps.into_iter();
        steps
            .filter(|s| s.status == GuidedStatus::OutOfDate)
            .map(|s| (s.id, s.why))
            .collect()
    }

    #[test]
    fn another_cq_puts_what_was_worked_out_from_it_out_of_date_and_says_why() {
        let mut bench = finished();
        assert_eq!(waiting(&bench), []);
        // Read again as it is, or exported again with the same Cq values.
        read_project(&bench.project).unwrap();
        export_again(&bench, |text| text.replace("25.00", "25.000"));
        read_project(&bench.project).unwrap();
        assert_eq!(waiting(&bench), []);
        let sha = |bench: &Bench| {
            let inputs = bench.analysis().inputs;
            let one = inputs.iter().find(|i| i.file.contains("KLK3"));
            one.unwrap().sha256.clone()
        };
        let file = guided::file_sha256(&bench.export("KLK3")).unwrap();
        assert_eq!(sha(&bench), file, "the file it is now");

        export_again(&bench, |text| {
            text.replace("25.000", "24.10").replace("25.35", "NaN")
        });
        read_project(&bench.project).unwrap();
        let said = "Plate 2's export is another than the one this was worked out from: 2 wells hold another Cq.";
        let every = |ids: &[GuidedStepId]| -> Vec<_> {
            ids.iter().map(|id| (*id, Some(said.to_string()))).collect()
        };
        let all: Vec<GuidedStepId> = [Plates].into_iter().chain(AFTER).collect();
        assert_eq!(waiting(&bench), every(&all));
        // Continued again, each step has its new numbers and no reason more.
        bench.plates(true);
        assert_eq!(waiting(&bench), every(&AFTER));
        assert_eq!(bench.step(Plates).why, None);
        read_project(&bench.project).unwrap();
        assert_eq!(waiting(&bench), every(&AFTER));
    }

    #[test]
    fn an_export_changed_before_a_name_was_corrected_says_so_too() {
        let mut bench = finished();
        export_again(&bench, |text| text.replace("25.00", "24.10"));
        bench.name(None, 2, "Veh_3");
        let why = "Plate 2's export is another than the one this was worked out from: 1 well holds another Cq.";
        for id in [Plates].into_iter().chain(AFTER) {
            let step = bench.step(id);
            assert_eq!(step.status, GuidedStatus::OutOfDate, "{id:?}");
            assert_eq!(step.why.as_deref(), Some(why), "{id:?}");
        }
    }

    /// An analysis whose Cq values an older Sandhill took in, with every
    /// step left done.
    #[test]
    fn an_older_analysis_read_again_without_a_word_is_out_of_date() {
        let bench = finished();
        let mut analysis = bench.analysis();
        let well = &mut analysis.qpcr.as_mut().unwrap().plates[1].wells[0];
        well.cq = Some(24.1);
        save(&bench, &analysis);
        let waiting = waiting(&bench);
        assert_eq!(waiting.len(), 7, "{waiting:?}");
        assert!(waiting[0].1.as_ref().unwrap().contains("1 well holds"));
    }

    fn well() -> impl Strategy<Value = QpcrWell> {
        let name = "[A-Za-z0-9 _\t\r\n\"é#-]{0,8}";
        let cq = prop_oneof![
            3 => (10.0..40.0f64).prop_map(Some),
            1 => Just(None),
        ];
        let melt = prop::collection::vec(60.0..95.0f64, 0..3);
        let amount = prop::option::of(1e-6..1e6f64);
        (name, name, cq, name, melt, amount, any::<bool>()).prop_map(
            |(sample, target, cq, no_cq, melt, quantity, omitted)| QpcrWell {
                sample,
                target,
                cq,
                no_cq: if cq.is_none() { no_cq } else { String::new() },
                melt,
                quantity,
                omitted,
                ..QpcrWell::new("")
            },
        )
    }

    fn qpcr() -> impl Strategy<Value = GuidedQpcr> {
        let plate = prop::collection::vec(well(), 1..8);
        prop::collection::vec(plate, 1..4).prop_map(|plates| {
            let plates = plates.into_iter().enumerate().map(|(i, mut wells)| {
                for (n, well) in wells.iter_mut().enumerate() {
                    // A well read in two dyes stands twice.
                    well.well = format!("A{}", n / 2 + 1);
                }
                let plate = serde_json::json!({
                    "id": format!("data/{i}.csv"), "file": format!("data/{i}.csv"),
                    "layout": "cfx", "wells": wells
                });
                serde_json::from_value(plate).unwrap()
            });
            GuidedQpcr {
                plates: plates.collect(),
                ..GuidedQpcr::default()
            }
        })
    }

    proptest! {
        #[test]
        fn only_the_wells_that_changed_are_counted(
            then in qpcr(),
            picked in prop::collection::vec((any::<prop::sample::Index>(), any::<prop::sample::Index>(), 0..3u8), 0..6),
        ) {
            prop_assert_eq!(changes(&super::now(&then), &super::now(&then)), Changes::default());
            let mut now = then.clone();
            let mut touched = BTreeMap::new();
            for (plate, well, kind) in picked {
                let plate = plate.index(now.plates.len());
                let well = well.index(now.plates[plate].wells.len());
                if touched.insert((plate, well), kind).is_some() {
                    return Ok(());
                }
                let well = &mut now.plates[plate].wells[well];
                match kind {
                    0 => well.cq = Some(well.cq.map_or(20.0, |cq| cq + 0.01)),
                    1 => well.sample.push('x'),
                    _ => well.omitted = !well.omitted,
                }
            }
            let found = changes(&super::now(&then), &super::now(&now));
            let cq = touched.values().filter(|kind| **kind == 0).count();
            prop_assert_eq!((found.cq, found.other), (cq, touched.len() - cq));
            prop_assert_eq!((found.new, found.gone), (0, 0));
            let plates: BTreeSet<usize> = touched.keys().map(|(plate, _)| *plate).collect();
            prop_assert_eq!(found.of.len(), plates.len());
        }

        #[test]
        fn wells_that_came_or_went_are_counted(all in qpcr(), gone in any::<prop::sample::Index>()) {
            let mut fewer = all.clone();
            let wells = &mut fewer.plates[0].wells;
            // The last of a plate: those read in two dyes are told by order.
            let left = gone.index(wells.len());
            let gone = wells.len() - left;
            wells.truncate(left);
            let (all, fewer) = (super::now(&all), super::now(&fewer));
            prop_assert_eq!(changes(&all, &fewer).gone, gone);
            prop_assert_eq!(changes(&fewer, &all).new, gone);
        }
    }
}
