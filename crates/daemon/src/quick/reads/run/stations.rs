//! The quick count's small map, its stations' popups (Juanjose,
//! 2026-12-09, Q1181; `docs/design/metro-map-plan.md`): as on the full
//! pipeline's map, a row for each sample at fastp and Salmon (its state,
//! how long its step took or has run, and its log), and one for the study
//! at tximport and MultiQC. Read from the count's progress file, whose
//! events carry their time, and its logs folder.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Result, bail};
use sandhill_proto::{
    PipelineStationDetail, PipelineStationRow, PipelineStationRowState as Row,
    ReadsFailureKind as Kind, ReadsRunState, ReadsSampleStage, ReadsStage, TerminalInfo,
};

use super::{OUT, PROGRESS};

/// When a sample's steps began, from the progress file's last attempt.
#[derive(Debug, Default, Clone, Copy)]
struct Times {
    trimming: Option<u64>,
    counting: Option<u64>,
    done: Option<u64>,
}

/// When the study's steps began and ended.
#[derive(Debug, Default, Clone, Copy)]
struct Study {
    adding: Option<u64>,
    making: Option<u64>,
    ready: Option<u64>,
    ended: Option<u64>,
}

/// When a sample's step began and when the next one did.
type Span = dyn Fn(&Times) -> (Option<u64>, Option<u64>);

/// The times in the progress file: each line is the time, the event, and
/// up to two words; a new attempt (`begin`, `reset`) starts afresh.
fn times(text: &str) -> (BTreeMap<String, Times>, Study) {
    let (mut samples, mut study) = (BTreeMap::<String, Times>::new(), Study::default());
    for line in text.lines() {
        let mut fields = line.split('\t');
        let (Some(at), Some(kind)) = (
            fields.next().and_then(|t| t.trim().parse::<u64>().ok()),
            fields.next(),
        ) else {
            continue;
        };
        let (first, second) = (fields.next().unwrap_or(""), fields.next().unwrap_or(""));
        match kind {
            "begin" | "reset" => {
                samples.clear();
                study = Study::default();
            }
            "sample" => {
                let t = samples.entry(first.to_owned()).or_default();
                match second.split(':').next().unwrap_or("") {
                    "trimming" => t.trimming = Some(at),
                    "counting" => t.counting = Some(at),
                    "done" => t.done = Some(at),
                    _ => {}
                }
            }
            "stage" => {
                let name = if first.is_empty() { second } else { first };
                match name {
                    "adding_up_counts" => {
                        study.adding.get_or_insert(at);
                    }
                    "making_report" => {
                        study.making.get_or_insert(at);
                    }
                    "report_ready" => {
                        study.ready.get_or_insert(at);
                    }
                    "done" | "stopped" | "failed" | "partial" | "no_counts" | "no_space" => {
                        study.ended = Some(at);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    (samples, study)
}

/// The station a sample's failure stopped it at, as the map draws it.
fn failed_at(kind: Kind) -> &'static str {
    match kind {
        Kind::DamagedFastq
        | Kind::PairMismatch
        | Kind::NotFastq
        | Kind::MissingFastq
        | Kind::ShortRead
        | Kind::SwappedReads => "fastp",
        Kind::Multiqc => "multiqc",
        _ => "salmon",
    }
}

/// A step's state from when it began and when the next one did: done,
/// kept from an earlier attempt (ended with no start), working, stopped,
/// or not begun.
fn step(began: Option<u64>, ended: Option<u64>, running: bool, now: u64) -> (Row, Option<u64>) {
    match (began, ended) {
        (Some(a), Some(b)) => (Row::Done, Some(b.saturating_sub(a))),
        (None, Some(_)) => (Row::Reused, None),
        (Some(a), None) if running => (Row::Running, Some(now.saturating_sub(a))),
        (Some(_), None) => (Row::Stopped, None),
        (None, None) => (Row::Waiting, None),
    }
}

/// One station's rows from the count's `state`, its progress file's
/// `text` and its logs folder (`log` gives a log's path while it is
/// there).
fn rows(
    state: &ReadsRunState,
    text: &str,
    running: bool,
    station: &str,
    now: u64,
    log: impl Fn(&str) -> Option<String>,
) -> Result<Vec<PipelineStationRow>> {
    let (times, study) = times(text);
    let failed = |name: &str| {
        state
            .samples
            .iter()
            .any(|s| s.name == name && s.stage == ReadsSampleStage::Failed)
            .then(|| {
                state
                    .failures
                    .iter()
                    .find(|f| f.sample.as_deref() == Some(name))
                    .map_or("salmon", |f| failed_at(f.kind))
            })
    };
    let row = |sample: &str, (state, seconds): (Row, Option<u64>), file: Option<String>| {
        PipelineStationRow {
            sample: sample.to_owned(),
            state,
            seconds,
            log: (state != Row::Waiting).then_some(file).flatten(),
        }
    };
    let per_sample = |pick: &Span, file: &str| {
        state
            .samples
            .iter()
            .map(|s| {
                let t = times.get(&s.name).copied().unwrap_or_default();
                let (began, ended) = pick(&t);
                let shown = if failed(&s.name) == Some(station) {
                    (Row::Failed, None)
                } else {
                    step(began, ended, running, now)
                };
                row(&s.name, shown, log(&format!("{}.{file}.log", s.name)))
            })
            .collect::<Vec<_>>()
    };
    let multiqc_failed = state.failures.iter().any(|f| f.kind == Kind::Multiqc);
    let study_ended =
        |next: Option<u64>| next.or(study.ended.filter(|_| state.stage == ReadsStage::Done));
    Ok(match station {
        "fastq_in" => state
            .samples
            .iter()
            .map(|s| {
                let t = times.get(&s.name).copied().unwrap_or_default();
                let read = t.trimming.or(t.done).is_some();
                row(
                    &s.name,
                    (if read { Row::Done } else { Row::Waiting }, None),
                    None,
                )
            })
            .collect(),
        "fastp" => per_sample(
            &|t| {
                (
                    t.trimming,
                    t.counting.or(t.done.filter(|_| t.trimming.is_none())),
                )
            },
            "fastp",
        ),
        "salmon" => per_sample(&|t| (t.counting, t.done), "salmon"),
        "tximport" => vec![row(
            "",
            step(study.adding, study_ended(study.making), running, now),
            log("tximport.log"),
        )],
        "multiqc" => vec![row(
            "",
            if multiqc_failed {
                (Row::Failed, None)
            } else {
                step(study.making, study_ended(study.ready), running, now)
            },
            log("multiqc.log"),
        )],
        "report" => vec![row(
            "",
            if study.ready.is_some() || state.stage == ReadsStage::Done {
                (Row::Done, None)
            } else {
                (Row::Waiting, None)
            },
            None,
        )],
        other => bail!("The quick count's map has no station {other}."),
    })
}

/// One station of the quick count's map: its rows now.
pub(crate) fn station_detail(
    project: &Path,
    terminal: Option<&TerminalInfo>,
    station: &str,
    now: u64,
) -> Result<PipelineStationDetail> {
    let state = super::state(project, terminal)?;
    let running = terminal.is_some_and(|t| t.running)
        && !matches!(
            state.stage,
            ReadsStage::Done | ReadsStage::Stopped | ReadsStage::Failed
        );
    let text = std::fs::read_to_string(project.join(PROGRESS)).unwrap_or_default();
    let logs = project.join(OUT).join("logs");
    let rows = rows(&state, &text, running, station, now, |name| {
        let path = logs.join(name);
        path.is_file().then(|| path.to_string_lossy().into_owned())
    })?;
    Ok(PipelineStationDetail {
        id: station.to_owned(),
        rows,
        logs_gone: false,
    })
}

#[cfg(test)]
mod tests {
    use sandhill_proto::{ReadsFailure, ReadsSampleProgress};

    use super::*;

    fn sample(name: &str, stage: ReadsSampleStage) -> ReadsSampleProgress {
        ReadsSampleProgress {
            name: name.into(),
            stage,
            reads: None,
            percent_counted: None,
            library_type: None,
            message: None,
            cells: None,
        }
    }

    const PROGRESS_TEXT: &str = "100\tbegin\t\tjob-1\n\
        101\tstage\t\tcounting_samples\n\
        110\tsample\tA\ttrimming\n\
        170\tsample\tA\tcounting\n\
        290\tsample\tA\tdone\n\
        300\tsample\tB\ttrimming\n\
        330\tsample\tB\tcounting\n";

    fn state(stage: ReadsStage, samples: Vec<ReadsSampleProgress>) -> ReadsRunState {
        ReadsRunState {
            stage,
            samples,
            ..Default::default()
        }
    }

    fn shown(rows: &[PipelineStationRow]) -> Vec<(&str, Row, Option<u64>, bool)> {
        rows.iter()
            .map(|r| (r.sample.as_str(), r.state, r.seconds, r.log.is_some()))
            .collect()
    }

    #[test]
    fn each_samples_fastp_and_salmon_with_their_times_and_logs() {
        let st = state(
            ReadsStage::CountingSamples,
            vec![
                sample("A", ReadsSampleStage::Done),
                sample("B", ReadsSampleStage::Counting),
                sample("C", ReadsSampleStage::Waiting),
            ],
        );
        let log = |name: &str| Some(format!("/logs/{name}"));
        let fastp = rows(&st, PROGRESS_TEXT, true, "fastp", 400, log).unwrap();
        assert_eq!(
            shown(&fastp),
            [
                ("A", Row::Done, Some(60), true),
                ("B", Row::Done, Some(30), true),
                ("C", Row::Waiting, None, false),
            ]
        );
        assert_eq!(fastp[0].log.as_deref(), Some("/logs/A.fastp.log"));
        let salmon = rows(&st, PROGRESS_TEXT, true, "salmon", 400, log).unwrap();
        assert_eq!(
            shown(&salmon),
            [
                ("A", Row::Done, Some(120), true),
                ("B", Row::Running, Some(70), true),
                ("C", Row::Waiting, None, false),
            ]
        );
        // Stopped part way: the working sample says so.
        let salmon = rows(&st, PROGRESS_TEXT, false, "salmon", 400, log).unwrap();
        assert_eq!(salmon[1].state, Row::Stopped);
        // The study waits for the samples.
        let tximport = rows(&st, PROGRESS_TEXT, true, "tximport", 400, log).unwrap();
        assert_eq!(shown(&tximport), [("", Row::Waiting, None, false)]);
        assert!(rows(&st, PROGRESS_TEXT, true, "kallisto", 400, log).is_err());
    }

    #[test]
    fn a_failure_shows_at_its_step_and_the_study_follows_its_stages() {
        let mut st = state(
            ReadsStage::Done,
            vec![
                sample("A", ReadsSampleStage::Done),
                sample("B", ReadsSampleStage::Failed),
            ],
        );
        st.failures.push(ReadsFailure {
            kind: Kind::DamagedFastq,
            sample: Some("B".into()),
            file: None,
            message: String::new(),
            advice: String::new(),
            actions: Vec::new(),
        });
        let text = format!(
            "{PROGRESS_TEXT}400\tstage\t\tadding_up_counts\n\
             430\tstage\t\tmaking_report\n\
             470\tstage\t\treport_ready\n\
             480\tstage\t\tdone\n"
        );
        let none = |_: &str| None;
        let fastp = rows(&st, &text, false, "fastp", 500, none).unwrap();
        assert_eq!(fastp[1].state, Row::Failed);
        let salmon = rows(&st, &text, false, "salmon", 500, none).unwrap();
        assert_ne!(
            salmon[1].state,
            Row::Failed,
            "B failed at fastp, not Salmon"
        );
        let tximport = rows(&st, &text, false, "tximport", 500, none).unwrap();
        assert_eq!(shown(&tximport), [("", Row::Done, Some(30), false)]);
        let multiqc = rows(&st, &text, false, "multiqc", 500, none).unwrap();
        assert_eq!(shown(&multiqc), [("", Row::Done, Some(40), false)]);
        let report = rows(&st, &text, false, "report", 500, none).unwrap();
        assert_eq!(report[0].state, Row::Done);
    }

    #[test]
    fn counts_kept_from_an_earlier_attempt_are_reused() {
        let st = state(
            ReadsStage::CountingSamples,
            vec![sample("A", ReadsSampleStage::Done)],
        );
        let text = "100\tbegin\t\tjob-2\n105\tsample\tA\tdone\n";
        let none = |_: &str| None;
        assert_eq!(
            rows(&st, text, true, "salmon", 200, none).unwrap()[0].state,
            Row::Reused
        );
        assert_eq!(
            rows(&st, text, true, "fastp", 200, none).unwrap()[0].state,
            Row::Reused
        );
        assert_eq!(
            rows(&st, text, true, "fastq_in", 200, none).unwrap()[0].state,
            Row::Done
        );
    }
}
