//! What holds for each of the four maps (`docs/design/metro-map-plan.md`):
//! the map, its table and its pin agree, and the steps that real runs had
//! fit the route. And what the tests of each map share.

use std::path::{Path, PathBuf};

use proptest::prelude::*;
use sandhill_proto::{
    PipelineFailure, PipelineFailureKind, PipelineMap, PipelineStation, PipelineStationDetail,
    PipelineStationRoute as Route, PipelineStationRowState as Row, PipelineStationState as State,
    PipelineStepState as Step,
};

use super::super::events::{Progress, Task, TaskState};
use super::super::{ATAC_PIN, CHIP_PIN, CUT_PIN, PIN, Pin};
use super::*;

/// A map with its table, its pin and the lists recorded for it.
struct Pinned {
    table: &'static Table,
    pin: &'static LazyLock<Pin>,
    /// Every step the pin can run, and how many they are.
    steps: (&'static str, usize),
    /// The steps that a run had.
    runs: &'static [&'static str],
    /// The stations those runs stop at.
    stops: fn(&'static Table) -> Vec<&'static str>,
}

const PINNED: &[Pinned] = &[
    Pinned {
        table: &RNASEQ,
        pin: &PIN,
        steps: ("nf-core-rnaseq-3.28.0-steps.txt", 179),
        runs: &["nf-core-rnaseq-3.28.0-default-run.txt"],
        stops: all_stops,
    },
    Pinned {
        table: &ATACSEQ,
        pin: &ATAC_PIN,
        steps: ("nf-core-atacseq-2.2.0dev-steps.txt", 116),
        runs: &[
            "nf-core-atacseq-2.2.0dev-default-run.txt",
            // Nextflow's own graph of a default run: its preview, the names
            // rebuilt from its subworkflows.
            "nf-core-atacseq-2.2.0dev-preview-graph.txt",
        ],
        stops: all_stops,
    },
    Pinned {
        table: &CHIPSEQ,
        pin: &CHIP_PIN,
        steps: ("nf-core-chipseq-2.2.0dev-steps.txt", 88),
        runs: &["nf-core-chipseq-2.2.0dev-default-run.txt"],
        stops: all_stops,
    },
    Pinned {
        table: &CUTANDRUN,
        pin: &CUT_PIN,
        steps: ("nf-core-cutandrun-3.3.0dev-steps.txt", 110),
        // The CUT&Tag tutorial's H3K27me3, two samples and two IgG, E. coli
        // named: its sheet decides some of its stops.
        runs: &["nf-core-cutandrun-3.3.0dev-tutorial-run.txt"],
        stops: cut_tests::stops_of_the_tutorial,
    },
];

/// The one step of Nextflow's graph of nf-core/atacseq that the list
/// `tools/metro-map/pin_steps.py` made of the pin doesn't have.
const NOT_LISTED: &str = "NFCORE_ATACSEQ:ATACSEQ:MERGED_LIBRARY_FILTER_BAM:SAMTOOLS_INDEX";

fn all_stops(table: &'static Table) -> Vec<&'static str> {
    let ids = table.map.stations.iter().map(|s| s.id.as_str());
    ids.filter(|id| stops(table, id)).collect()
}

// ---- What the tests of each map share ------------------------------------------

pub(super) fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/pipeline")
}

/// A recorded list: its commit (from its first line) and its names.
pub(super) fn list(file: &str) -> (String, Vec<String>) {
    let text = std::fs::read_to_string(fixtures().join(file))
        .unwrap_or_else(|err| panic!("{file}: {err}; record it from the pin or a real run"));
    let first = text.lines().next().unwrap_or_default();
    let commit = first
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_ascii_hexdigit()))
        .find(|w| w.len() == 40)
        .unwrap_or_default()
        .to_owned();
    let names = text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| l.trim().to_owned())
        .collect();
    (commit, names)
}

/// A step of the workflow `scope`, as Nextflow names it, for `tag`.
pub(super) fn task_in(scope: &str, process: &str, tag: &str, state: TaskState) -> Task {
    Task {
        process: format!("{scope}:{process}"),
        tag: (!tag.is_empty()).then(|| tag.to_owned()),
        state,
        exit: None,
        attempt: 1,
        workdir: None,
        retried: false,
        submitted_at: 0,
        ended_at: None,
        realtime_ms: None,
    }
}

pub(super) fn progress(tasks: Vec<Task>) -> Progress {
    let mut p = Progress::default();
    for (i, t) in tasks.into_iter().enumerate() {
        p.tasks.insert(format!("{i:04}"), t);
    }
    p
}

pub(super) fn station<'a>(m: &'a PipelineMap, id: &str) -> &'a PipelineStation {
    m.stations
        .iter()
        .find(|s| s.id == id)
        .unwrap_or_else(|| panic!("{id} is not listed"))
}

pub(super) fn names(detail: &PipelineStationDetail) -> Vec<String> {
    detail.rows.iter().map(|r| r.sample.clone()).collect()
}

/// The server couldn't fetch the image that `step` runs in: it never started.
pub(super) fn image_failure(step: &str, sample: Option<&str>) -> PipelineFailure {
    PipelineFailure {
        kind: PipelineFailureKind::Network,
        sample: sample.map(str::to_owned),
        step: Some(step.into()),
        tool: Some("MACS3".into()),
        message: "This server couldn't fetch the image for MACS3.".into(),
        advice: String::new(),
        actions: Vec::new(),
        step_log: None,
        file: None,
        reason: None,
        image: Some("docker://community.wave.seqera.io/library/macs3".into()),
    }
}

/// Of a map whose lines run the steps of samples, groups and controls: a
/// station's done count never passes its total, its state follows its
/// counts, and its popup (`rows`) has a row for each unit it counts (one
/// more at most, for a step of the whole study at a station of samples), its
/// done rows the map's.
pub(super) fn both_lines_count_their_units_of(
    table: &Table,
    m: &PipelineMap,
    running: bool,
    rows: impl Fn(&str) -> PipelineStationDetail,
) -> Result<(), TestCaseError> {
    for s in &m.stations {
        prop_assert!(s.done <= s.total, "{}: {} of {}", s.id, s.done, s.total);
        prop_assert_eq!(s.state == State::Failed, !s.failed.is_empty(), "{}", s.id);
        if s.state != State::Failed {
            prop_assert_eq!(s.state == State::Running, s.running > 0, "{}", s.id);
        }
        if !running {
            prop_assert_eq!(s.running, 0);
        }
        let study = table.study.contains(&s.id.as_str()) || s.id == "report_final";
        let detail = rows(&s.id);
        let units = detail.rows.iter().filter(|r| study || !r.sample.is_empty());
        prop_assert_eq!(units.clone().count() as u32, s.total, "{}", s.id);
        let done = units.filter(|r| matches!(r.state, Row::Done | Row::Reused));
        prop_assert_eq!(done.count() as u32, s.done, "{}", s.id);
        prop_assert!(detail.rows.len() as u32 <= s.total + 1, "{}", s.id);
    }
    Ok(())
}

/// What a study row says by the popup rows (`rows`) of the units it covers:
/// failed if one of them failed, running if one runs, done only when every
/// one is done or reused. `groups`: the merged groups.
pub(super) fn said_by_the_units(
    table: &Table,
    m: &PipelineMap,
    parts: &[(&str, Part)],
    groups: &[String],
    rows: impl Fn(&str) -> PipelineStationDetail,
) -> Option<Step> {
    let mut covered = Vec::new();
    for (id, part) in parts {
        if !m
            .stations
            .iter()
            .any(|s| s.id == *id && s.route == Route::Stop)
        {
            continue;
        }
        let study = table.study.contains(id);
        let here = rows(id).rows.into_iter().filter(|r| match part {
            Part::All => {
                study
                    || !r.sample.is_empty()
                    || matches!(r.state, Row::Failed | Row::Running | Row::TryingAgain)
            }
            Part::Groups => groups.contains(&r.sample),
            Part::Study => r.sample.is_empty() && !study,
        });
        covered.extend(here.map(|r| r.state));
    }
    if covered.is_empty() {
        None
    } else if covered.contains(&Row::Failed) {
        Some(Step::Failed)
    } else if covered
        .iter()
        .any(|s| matches!(s, Row::Running | Row::TryingAgain))
    {
        Some(Step::Running)
    } else if covered.iter().all(|s| matches!(s, Row::Done | Row::Reused)) {
        Some(Step::Done)
    } else {
        Some(Step::Waiting)
    }
}

// ---- The maps, their pins and their tables ----------------------------------------

impl Pinned {
    fn name(&self) -> &'static str {
        &self.pin.name
    }

    fn names(&self) -> Vec<String> {
        list(self.steps.0).1
    }

    fn at<'a>(&self, names: &'a [String], id: &'a str) -> impl Iterator<Item = &'a String> {
        let table = self.table;
        names
            .iter()
            .filter(move |n| place(table, n) == Some(Place::Station(id)))
    }

    /// The patterns the map draws at a station; none at a file mark.
    fn drawn(&self, id: &str) -> &'static [String] {
        let station = self.table.map.stations.iter().find(|s| s.id == id);
        &station
            .unwrap_or_else(|| panic!("{}: {id}", self.name()))
            .steps
    }
}

#[test]
fn the_maps_and_the_lists_are_of_the_pinned_commits() {
    for p in PINNED {
        let (map, name) = (p.table.map, p.name());
        assert_eq!(map.commit, p.pin.commit, "{name}: the map file");
        assert_eq!(map.release, p.pin.release, "{name}");
        assert_eq!(map.pipeline, name);
        assert_eq!(p.names().len(), p.steps.1, "{name}");
        for file in p.runs.iter().chain([&p.steps.0]) {
            assert_eq!(list(file).0, p.pin.commit, "{file} is of another commit");
        }
    }
}

/// A step nf-core's patterns put on several stations is placed on the one
/// this run stops at.
#[test]
fn every_step_a_pin_can_run_has_one_place() {
    for p in PINNED {
        let (map, stops) = (p.table.map, all_stops(p.table));
        for name in p.names() {
            let place = place(p.table, &name);
            assert!(place.is_some(), "{name} has no place");
            let drawn = |s: &&MapStation| s.steps.iter().any(|e| matches(&map.scope, &name, e));
            if map.stations.iter().filter(drawn).count() > 1 {
                assert!(
                    matches!(place, Some(Place::Station(id)) if stops.contains(&id)),
                    "{name} goes to {place:?}, not a stop"
                );
            }
        }
    }
}

#[test]
fn every_step_a_station_needs_is_a_step_of_the_pin() {
    for p in PINNED {
        let names = p.names();
        for (station, needs) in p.table.needs {
            for ending in *needs {
                assert!(
                    p.at(&names, station)
                        .any(|n| n.ends_with(&format!(":{ending}"))),
                    "{}: {station} needs {ending}, which no step of the pin is",
                    p.name()
                );
            }
        }
    }
}

#[test]
fn every_rule_of_a_table_places_a_step_of_the_pin() {
    for p in PINNED {
        let (table, scope, names) = (p.table, &p.table.map.scope, p.names());
        let one = |rule: &str, fits: &dyn Fn(&str) -> bool| {
            assert!(
                names.iter().any(|n| fits(n)),
                "{}: no step of the pin for {rule}",
                p.name()
            );
        };
        for (ending, _) in table.helpers {
            one(ending, &|n| matches(scope, n, ending));
        }
        for (tail, _) in table.exact {
            one(tail, &|n| n == format!("{scope}:{tail}"));
        }
        for (segment, _) in table.under {
            one(segment, &|n| n.split(':').any(|s| s == *segment));
        }
        for prefix in table.group_steps {
            one(prefix, &|n| n.split(':').any(|s| s.starts_with(prefix)));
        }
        // Every station a rule names is on the map.
        let rules = [table.helpers, table.exact, table.under].concat();
        let ids = rules
            .iter()
            .map(|(_, id)| *id)
            .chain(table.lines.iter().flat_map(|l| l.route).map(|(id, _)| *id))
            .chain(table.study.iter().copied())
            .chain(table.when.iter().map(|(id, _)| *id))
            .chain(table.needs.iter().map(|(id, _)| *id))
            .chain(table.start)
            .chain(table.rows.iter().flat_map(|(_, p)| *p).map(|(id, _)| *id));
        for id in ids {
            p.drawn(id);
        }
    }
}

/// A line that stops at a station has steps of its own there: the groups'
/// line some of the merged groups', the others some that aren't.
#[test]
fn every_stop_has_steps_in_the_pin_on_its_own_line() {
    for p in PINNED {
        let (table, names) = (p.table, p.names());
        let of_groups = |n: &str| {
            n.split(':')
                .any(|s| table.group_steps.iter().any(|g| s.starts_with(g)))
        };
        for line in table.lines {
            for (id, _) in line.route.iter().filter(|(_, stop)| *stop) {
                let drawn = p.drawn(id);
                if drawn.is_empty() {
                    continue; // a file mark
                }
                let groups = line.kind == LineKind::Groups;
                assert!(
                    p.at(&names, id).any(|n| of_groups(n) == groups),
                    "{}: {} stops at {id} with none of its steps",
                    p.name(),
                    line.id
                );
                // Nor does the map draw steps there that the pin lacks.
                assert!(
                    drawn
                        .iter()
                        .any(|e| names.iter().any(|n| matches(&table.map.scope, n, e))),
                    "{}: {id}'s patterns match no step",
                    p.name()
                );
            }
        }
    }
}

/// Every step that a run had is one of the pin's and has a place, none ran at
/// a station that the run passes, and every station it stops at had one.
/// (CUT&RUN's FastQC, a stop at first, had none: Trim Galore! runs FastQC at
/// the pin.)
#[test]
fn the_real_runs_steps_fit_the_route() {
    for p in PINNED {
        let (pin, stops) = (p.names(), (p.stops)(p.table));
        for file in p.runs {
            let (_, names) = list(file);
            for name in &names {
                let known = pin.contains(name) || name == NOT_LISTED;
                assert!(known, "{file}: {name} is not of the pin");
                match place(p.table, name) {
                    Some(Place::Reference) => {}
                    Some(Place::Station(id)) => {
                        assert!(stops.contains(&id), "{file}: {name} ran at {id}, passed");
                    }
                    None => panic!("{file}: {name} has no place"),
                }
            }
            for id in stops.iter().filter(|id| !p.drawn(id).is_empty()) {
                assert!(
                    p.at(&names, id).next().is_some(),
                    "{file}: it stops at {id}, with no step there"
                );
            }
        }
    }
}
