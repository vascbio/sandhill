//! Saving a notebook and reading it back (`docs/design/property-tests-plan.md`,
//! section 2.1, fabcf575: saved notebooks kept run counts).

use proptest::prelude::*;
use serde_json::{Map, Value, json};

use super::{CellKind, parse};

/// Text as a cell holds it: lines of code or prose, any line endings,
/// letters beyond ASCII.
fn source() -> impl Strategy<Value = String> {
    let line = "[ -~]{0,20}|TP53 <- \"é\"|# GAPDH 😀|";
    prop::collection::vec((line, prop::sample::select(vec!["\n", "\r\n", ""])), 0..5)
        .prop_map(|lines| lines.into_iter().map(|(l, e)| format!("{l}{e}")).collect())
}

fn metadata() -> impl Strategy<Value = Value> {
    prop::collection::btree_map(
        "[a-z_]{1,8}",
        prop_oneof![
            any::<bool>().prop_map(Value::from),
            any::<i32>().prop_map(Value::from),
            "[ -~]{0,10}".prop_map(Value::from),
            prop::collection::vec("[a-z]{1,5}".prop_map(Value::from), 0..3).prop_map(Value::from),
        ],
        0..4,
    )
    .prop_map(|m| Value::Object(m.into_iter().collect::<Map<_, _>>()))
}

/// A cell as Jupyter writes it: code with run counts and results, or
/// Markdown; its id present, missing or repeated.
fn cell() -> impl Strategy<Value = Value> {
    (
        any::<bool>(),
        source(),
        metadata(),
        prop::option::of("[a-f0-9]{8}|cell-[0-9]"),
        prop::option::of(1..400u64),
        prop::collection::vec((prop::option::of(1..400u64), "[ -~]{0,12}"), 0..3),
        any::<bool>(),
    )
        .prop_map(|(code, source, metadata, id, count, results, as_lines)| {
            let source = if as_lines {
                Value::from(
                    source
                        .split_inclusive('\n')
                        .map(Value::from)
                        .collect::<Vec<_>>(),
                )
            } else {
                Value::from(source)
            };
            let mut cell = json!({"metadata": metadata, "source": source});
            if let Some(id) = id {
                cell["id"] = json!(id);
            }
            if code {
                cell["cell_type"] = json!("code");
                cell["execution_count"] = json!(count);
                cell["outputs"] = Value::from(
                    results
                        .into_iter()
                        .map(|(n, text)| match n {
                            Some(n) => {
                                json!({"output_type": "execute_result", "execution_count": n,
                                              "data": {"text/plain": text}, "metadata": {}})
                            }
                            None => {
                                json!({"output_type": "stream", "name": "stdout", "text": text})
                            }
                        })
                        .collect::<Vec<_>>(),
                );
            } else {
                cell["cell_type"] = json!("markdown");
            }
            cell
        })
}

/// Every run count left in a saved file.
fn run_counts(value: &Value, found: &mut Vec<Value>) {
    match value {
        Value::Object(map) => {
            for (key, v) in map {
                if key == "execution_count" && !v.is_null() {
                    found.push(v.clone());
                }
                run_counts(v, found);
            }
        }
        Value::Array(items) => items.iter().for_each(|v| run_counts(v, found)),
        _ => {}
    }
}

proptest! {
    /// Saving a notebook and reading it back keeps every cell's source, id
    /// and metadata, and the saved file holds no run counts (fabcf575).
    #[test]
    fn saving_keeps_each_cell_and_no_run_counts(
        cells in prop::collection::vec(cell(), 0..8),
        minor in 0..6u64,
    ) {
        let text = serde_json::to_string_pretty(&json!({
            "cells": cells,
            "metadata": {"kernelspec": {"name": "python3", "language": "python", "display_name": "Python 3"}},
            "nbformat": 4,
            "nbformat_minor": minor,
        }))
        .unwrap();
        let opened = parse("/project/pbmc.ipynb", &text).unwrap();
        let sources: Vec<String> = opened.cells.iter().map(|c| c.source.clone()).collect();
        let saved = opened.render(&sources).unwrap();
        let again = parse("/project/pbmc.ipynb", &saved).unwrap();

        prop_assert_eq!(again.cells.len(), cells.len());
        for ((before, after), original) in opened.cells.iter().zip(&again.cells).zip(&cells) {
            prop_assert_eq!(&after.source, &before.source);
            prop_assert_eq!(&after.id, &before.id);
            prop_assert_eq!(after.kind, before.kind);
            prop_assert_eq!(after.kind == CellKind::Code, original["cell_type"] == "code");
            prop_assert_eq!(&after.json["metadata"], &original["metadata"]);
        }
        let ids: std::collections::BTreeSet<&String> = again.cells.iter().map(|c| &c.id).collect();
        prop_assert_eq!(ids.len(), again.cells.len(), "ids repeat");

        let mut counts = Vec::new();
        run_counts(&serde_json::from_str(&saved).unwrap(), &mut counts);
        prop_assert!(counts.is_empty(), "run counts kept: {:?}", counts);
        // Saving what was read back changes nothing more.
        let sources: Vec<String> = again.cells.iter().map(|c| c.source.clone()).collect();
        prop_assert_eq!(again.render(&sources).unwrap(), saved);
    }
}

proptest! {
    /// A notebook's text split into lines and joined back is the same,
    /// line endings included (`lines`, `multiline`;
    /// `docs/design/property-tests-plan.md`, section 3.6): carriage returns
    /// alone or before a line feed, no final line break or several, empty
    /// text. Each line but the last ends in a line feed, as nbformat writes
    /// them, and no line is empty.
    #[test]
    fn a_notebook_text_split_into_lines_joins_back_the_same(
        text in "(TP53|GAPDH|\n|\r\n|\r|é|😀| ){0,12}",
    ) {
        let split = super::lines(&text);
        let parts: Vec<&str> = split.as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
        prop_assert_eq!(super::multiline(&split), text.clone());
        prop_assert!(parts.iter().all(|part| !part.is_empty()));
        if let Some((_, rest)) = parts.split_last() {
            prop_assert!(rest.iter().all(|part| part.ends_with('\n')));
        }
        prop_assert!(parts.iter().all(|part| part.find('\n').is_none_or(|at| at == part.len() - 1)));
    }
}
