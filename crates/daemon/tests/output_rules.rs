//! How a run's kernel messages become its outputs
//! (`docs/design/property-tests-plan.md`, section 3.1;
//! `crates/daemon/src/outputs.rs` `OutputBuilder`, which the app uses for
//! live events too). Kept in its own file: other work changes
//! `outputs.rs` and its shared fixture.

use proptest::prelude::*;
use sandhill_daemon::outputs::OutputBuilder;
use serde_json::{Value, json};

const GENES: [&str; 5] = ["TP53", "GAPDH", "ACTB", "BRCA1", "EGFR"];
const DISPLAYS: [&str; 3] = ["volcano", "heatmap", "progress"];

/// Text a stream can carry, with line breaks, carriage returns (progress
/// bars) and characters of several bytes.
fn stream_text() -> impl Strategy<Value = String> {
    prop::collection::vec(
        prop_oneof![
            3 => prop::sample::select(GENES.to_vec()).prop_map(str::to_string),
            1 => prop::sample::select(vec!["\n", "\r", " ", "µ", "→", "🧬", "\u{301}"])
                .prop_map(str::to_string),
        ],
        0..8,
    )
    .prop_map(|pieces| pieces.concat())
}

/// A display's data, tagged with the display it belongs to, so a test can
/// tell which outputs an update may change.
fn display_data(display: Option<&str>, gene: &str) -> Value {
    json!({ "text/plain": format!("{}:{gene}", display.unwrap_or("-")) })
}

fn display(display: Option<&'static str>, gene: &'static str, result: bool) -> (String, Value) {
    let mut content = json!({
        "data": display_data(display, gene),
        "metadata": { "gene": gene },
    });
    if let Some(id) = display {
        content["transient"] = json!({ "display_id": id });
    }
    if result {
        content["execution_count"] = json!(53);
        ("execute_result".into(), content)
    } else {
        ("display_data".into(), content)
    }
}

/// One kernel message that makes or changes an output.
fn output_event() -> impl Strategy<Value = (String, Value)> {
    prop_oneof![
        4 => (prop::sample::select(vec!["stdout", "stderr"]), stream_text())
            .prop_map(|(name, text)| ("stream".to_string(), json!({ "name": name, "text": text }))),
        2 => (
            prop::option::of(prop::sample::select(DISPLAYS.to_vec())),
            prop::sample::select(GENES.to_vec()),
            any::<bool>(),
        )
            .prop_map(|(id, gene, result)| display(id, gene, result)),
        1 => prop::sample::select(GENES.to_vec()).prop_map(|gene| (
            "error".to_string(),
            json!({ "ename": "ValueError", "evalue": gene, "traceback": [gene] }),
        )),
    ]
}

/// Any message of a run: outputs, updates, clears, and messages that make
/// no output.
fn any_event() -> impl Strategy<Value = (String, Value)> {
    prop_oneof![
        6 => output_event(),
        2 => update(),
        1 => any::<bool>().prop_map(|wait| ("clear_output".to_string(), json!({ "wait": wait }))),
        1 => quiet(),
    ]
}

fn update() -> impl Strategy<Value = (String, Value)> {
    (
        prop::sample::select(DISPLAYS.to_vec()),
        prop::sample::select(GENES.to_vec()),
    )
        .prop_map(|(id, gene)| {
            (
                "update_display_data".to_string(),
                json!({
                    "data": display_data(Some(id), &format!("{gene}-updated")),
                    "metadata": { "updated": gene },
                    "transient": { "display_id": id },
                }),
            )
        })
}

/// Messages that are not a new output: updates, and messages no output
/// comes from.
fn quiet() -> impl Strategy<Value = (String, Value)> {
    prop_oneof![
        update(),
        Just(("status".to_string(), json!({ "execution_state": "busy" }))),
        Just((
            "execute_input".to_string(),
            json!({ "code": "print('TP53')" })
        )),
        Just(("sandhill.run_started".to_string(), json!({}))),
    ]
}

fn build(events: &[(String, Value)]) -> Vec<Value> {
    let mut builder = OutputBuilder::new();
    for (msg_type, content) in events {
        builder.push(msg_type, content);
    }
    builder.finish()
}

/// `text` cut at the given character positions.
fn cut(text: &str, cuts: &[prop::sample::Index]) -> Vec<String> {
    let bounds: Vec<usize> = text
        .char_indices()
        .map(|(at, _)| at)
        .chain([text.len()])
        .collect();
    let mut at: Vec<usize> = cuts
        .iter()
        .map(|cut| bounds[cut.index(bounds.len())])
        .collect();
    at.push(0);
    at.push(text.len());
    at.sort_unstable();
    at.windows(2)
        .map(|w| text[w[0]..w[1]].to_string())
        .collect()
}

proptest! {
    /// Splitting a stream's text into pieces, anywhere, gives the same
    /// outputs: no text lost or doubled. Kernels send a print's text in as
    /// many messages as they like (empty ones included).
    #[test]
    fn splitting_a_streams_text_anywhere_gives_the_same_outputs(
        events in prop::collection::vec(
            (any_event(), prop::collection::vec(any::<prop::sample::Index>(), 0..4)),
            0..16,
        ),
    ) {
        let whole: Vec<(String, Value)> = events.iter().map(|(event, _)| event.clone()).collect();
        let mut pieces = Vec::new();
        for ((msg_type, content), cuts) in &events {
            if msg_type == "stream" {
                for text in cut(content["text"].as_str().unwrap(), cuts) {
                    pieces.push((
                        msg_type.clone(),
                        json!({ "name": content["name"], "text": text }),
                    ));
                }
            } else {
                pieces.push((msg_type.clone(), content.clone()));
            }
        }
        prop_assert_eq!(build(&pieces), build(&whole));
    }

    /// An update to a display changes only the outputs with its display
    /// id, and never how many outputs there are.
    #[test]
    fn a_display_update_changes_only_its_own_outputs(
        events in prop::collection::vec(any_event(), 0..16),
        update in update(),
    ) {
        let before = build(&events);
        let mut all = events.clone();
        all.push(update.clone());
        let after = build(&all);
        prop_assert_eq!(after.len(), before.len());
        let id = update.1["transient"]["display_id"].as_str().unwrap();
        for (old, new) in before.iter().zip(&after) {
            let tagged = old["data"]["text/plain"]
                .as_str()
                .is_some_and(|text| text.starts_with(&format!("{id}:")));
            let shown = matches!(old["output_type"].as_str(), Some("display_data" | "execute_result"));
            if tagged && shown {
                prop_assert_eq!(&new["data"], &update.1["data"]);
                prop_assert_eq!(&new["metadata"], &update.1["metadata"]);
                prop_assert_eq!(&new["output_type"], &old["output_type"]);
                prop_assert_eq!(&new["execution_count"], &old["execution_count"]);
            } else {
                prop_assert_eq!(new, old);
            }
        }
    }

    /// A clear that waits (`clear_output` with `wait`) clears exactly when
    /// the next output arrives, never before: until then the outputs stay
    /// (updates still reach them), and from then on only the new output and
    /// those after it show.
    #[test]
    fn a_clear_that_waits_clears_when_the_next_output_arrives(
        before in prop::collection::vec(any_event(), 0..12),
        waiting in prop::collection::vec(quiet(), 0..4),
        next in output_event(),
        after in prop::collection::vec(any_event(), 0..8),
    ) {
        let clear = ("clear_output".to_string(), json!({ "wait": true }));
        let mut held: Vec<(String, Value)> = before.clone();
        held.push(clear.clone());
        held.extend(waiting.iter().cloned());
        let mut without_clear = before.clone();
        without_clear.extend(waiting.iter().cloned());
        prop_assert_eq!(build(&held), build(&without_clear));

        let mut cleared = held;
        cleared.push(next.clone());
        cleared.extend(after.iter().cloned());
        let mut fresh = vec![next];
        fresh.extend(after);
        prop_assert_eq!(build(&cleared), build(&fresh));
    }
}
