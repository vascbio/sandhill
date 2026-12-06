//! Outputs shown live equal those replayed later
//! (`docs/design/property-tests-plan.md`, section 3.1): the window rebuilds
//! a run's outputs from all its events by position (`apply_event`), so in
//! whatever order they arrive, and however often a replay sends them
//! again, it shows what the daemon builds from the journal on reopening
//! (`sandhill_daemon::outputs::run_outputs`).

use std::cell::Cell;
use std::collections::HashMap;

use proptest::prelude::*;
use proptest::test_runner::TestRunner;
use sandhill_daemon::blobs::BlobStore;
use sandhill_daemon::journal::{Journal, SessionRecord};
use sandhill_daemon::outputs::run_outputs;
use sandhill_proto::{EVENT_RUN_FINISHED, EVENT_RUN_STARTED, Event, SessionStatus};
use serde_json::{Value, json};

use super::{RunEvents, apply_event};

const GENES: [&str; 4] = ["TP53", "GAPDH", "ACTB", "BRCA1"];

/// One message of a run, as a kernel sends it.
fn message() -> impl Strategy<Value = (String, Value)> {
    let gene = || prop::sample::select(GENES.to_vec());
    let display = || prop::option::of(prop::sample::select(vec!["volcano", "progress"]));
    prop_oneof![
        4 => (prop::sample::select(vec!["stdout", "stderr"]), gene(), prop::sample::select(vec!["", "\n", "\r"]))
            .prop_map(|(name, gene, end)| (
                "stream".to_string(),
                json!({ "name": name, "text": format!("{gene}{end}") }),
            )),
        2 => (display(), gene()).prop_map(|(id, gene)| {
            let mut content = json!({ "data": { "text/plain": gene }, "metadata": {} });
            if let Some(id) = id {
                content["transient"] = json!({ "display_id": id });
            }
            ("display_data".to_string(), content)
        }),
        1 => (prop::sample::select(vec!["volcano", "progress"]), gene()).prop_map(|(id, gene)| (
            "update_display_data".to_string(),
            json!({ "data": { "text/plain": gene }, "metadata": {}, "transient": { "display_id": id } }),
        )),
        1 => gene().prop_map(|gene| (
            "execute_result".to_string(),
            json!({ "data": { "text/plain": gene }, "metadata": {}, "execution_count": 53 }),
        )),
        1 => gene().prop_map(|gene| (
            "error".to_string(),
            json!({ "ename": "KeyError", "evalue": gene, "traceback": [gene] }),
        )),
        1 => any::<bool>().prop_map(|wait| ("clear_output".to_string(), json!({ "wait": wait }))),
        1 => prop::sample::select(vec!["status", "execute_input"])
            .prop_map(|kind| (kind.to_string(), json!({ "execution_state": "busy" }))),
    ]
}

#[test]
fn outputs_shown_live_equal_those_replayed_later() {
    let dir = tempfile::tempdir().unwrap();
    let journal = Journal::open(
        &dir.path().join("journal.db"),
        BlobStore::new(dir.path().join("blobs")),
    )
    .unwrap();
    journal
        .insert_session(&SessionRecord {
            id: "s".into(),
            kernel: "python3".into(),
            language: "python".into(),
            cwd: "/".into(),
            connection_file: "/kernel.json".into(),
            client_session: "c".into(),
            pid: None,
            interrupt_mode: "signal".into(),
            status: SessionStatus::Ended,
            created_ms: 0,
            ended_ms: Some(0),
            project: None,
            language_version: None,
        })
        .unwrap();
    let case = Cell::new(0u32);
    // Each message with where it arrives live, and whether a replay sends
    // it again later.
    let inputs = prop::collection::vec((message(), any::<u32>(), any::<Option<u32>>()), 0..16);
    let mut runner = TestRunner::new(ProptestConfig {
        source_file: Some(file!()),
        ..ProptestConfig::default()
    });
    runner
        .run(&inputs, |messages| {
            case.set(case.get() + 1);
            let run = format!("run-{}", case.get());
            let append = |msg_type: &str, content: Value| {
                journal.append("s", Some(&run), msg_type, content).unwrap()
            };
            let mut events: Vec<(Event, u32, Option<u32>)> = Vec::new();
            let started = append(
                EVENT_RUN_STARTED,
                json!({ "cell": { "file": "TP53.ipynb", "cell_id": "c1" } }),
            );
            events.push((started, 0, None));
            for ((msg_type, content), at, again) in messages {
                events.push((append(&msg_type, content), at, again));
            }
            let finished = append(
                EVENT_RUN_FINISHED,
                json!({ "status": "ok", "execution_count": 53 }),
            );
            events.push((finished, u32::MAX, None));

            // In order: what shows after each event is the replay up to it.
            let mut runs: HashMap<String, RunEvents> = HashMap::new();
            for (event, _, _) in &events {
                apply_event(&mut runs, event);
                let replayed = run_outputs(&journal, &run, event.seq).unwrap();
                prop_assert_eq!(&runs[&run].view.outputs, &replayed);
            }

            // In any order, some twice: the end is the whole replay.
            let mut arrivals: Vec<(u32, &Event)> = Vec::new();
            for (event, at, again) in &events {
                arrivals.push((*at, event));
                if let Some(again) = again {
                    arrivals.push((*again, event));
                }
            }
            arrivals.sort_by_key(|(at, event)| (*at, event.seq));
            let mut runs: HashMap<String, RunEvents> = HashMap::new();
            for (_, event) in arrivals {
                apply_event(&mut runs, event);
            }
            let replayed = run_outputs(&journal, &run, i64::MAX).unwrap();
            prop_assert_eq!(&runs[&run].view.outputs, &replayed);
            Ok(())
        })
        .unwrap();
}
