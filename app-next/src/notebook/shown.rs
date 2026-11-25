//! What each output shows as: a port of `app/src/editor/shown.rs`
//! (`show`), without the GPUI parts.

use sandhill_proto::BLOB_KEY;

use super::multiline;
use serde_json::Value;

/// What an output shows as.
#[derive(Debug, Clone, PartialEq)]
pub enum Shown {
    /// stdout, or a result's `text/plain`.
    Text(String),
    /// stderr.
    Warning(String),
    Error(String),
    /// An image: its MIME type and its value, a string (base64, or SVG text)
    /// or a blob reference.
    Plot {
        mime: String,
        value: Value,
    },
    /// A web page: its HTML, or the hash of HTML in the blob store.
    Page(Page),
    Note(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Page {
    Html(String),
    Blob(String),
}

/// `output` is an nbformat 4 output object, as the daemon's output rules
/// build it.
pub fn show(output: &Value) -> Shown {
    match output["output_type"].as_str().unwrap_or("") {
        "stream" => {
            let text = strip_ansi(&multiline(&output["text"]));
            if output["name"] == "stderr" {
                Shown::Warning(text)
            } else {
                Shown::Text(text)
            }
        }
        "error" => {
            let traceback: Vec<String> = output["traceback"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(strip_ansi)
                .collect();
            if traceback.is_empty() {
                Shown::Error(format!(
                    "{}: {}",
                    output["ename"].as_str().unwrap_or("Error"),
                    output["evalue"].as_str().unwrap_or("")
                ))
            } else {
                Shown::Error(traceback.join("\n"))
            }
        }
        "execute_result" | "display_data" => {
            let data = &output["data"];
            let Some(mimes) = data.as_object() else {
                return Shown::Note("Empty output".into());
            };
            if sandhill_daemon::outputs::is_page(data, &output["metadata"]) {
                match &data["text/html"] {
                    Value::Null => {}
                    html if html[BLOB_KEY].is_string() => {
                        let hash = html[BLOB_KEY].as_str().unwrap_or_default();
                        return Shown::Page(Page::Blob(hash.to_string()));
                    }
                    html => return Shown::Page(Page::Html(multiline(html))),
                }
            }
            let plot = ["image/png", "image/jpeg", "image/gif", "image/svg+xml"]
                .into_iter()
                .find(|m| mimes.contains_key(*m));
            if let Some(mime) = plot {
                Shown::Plot {
                    mime: mime.to_string(),
                    value: data[mime].clone(),
                }
            } else if mimes.contains_key("text/plain") {
                Shown::Text(strip_ansi(&multiline(&data["text/plain"])))
            } else {
                let kinds: Vec<&str> = mimes.keys().map(String::as_str).collect();
                Shown::Note(format!("Output of type {}", kinds.join(", ")))
            }
        }
        other => Shown::Note(format!("Output of type {other}")),
    }
}

/// Removes terminal colour codes, which R and IPython put in errors.
pub fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        if chars.peek() == Some(&'[') {
            chars.next();
            for c in chars.by_ref() {
                if ('@'..='~').contains(&c) {
                    break;
                }
            }
        }
    }
    out
}

/// The cache key of an image value: its blob hash, or a hash of its text.
pub fn image_key(value: &Value) -> String {
    if let Some(hash) = value[BLOB_KEY].as_str() {
        return hash.to_string();
    }
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    multiline(value).hash(&mut hasher);
    format!("inline-{:016x}", hasher.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notebook_reads_into_cells_with_ids_and_outputs() {
        use crate::notebook::{CellKind, parse};
        let text = r##"{"metadata":{"kernelspec":{"name":"ir","language":"R"}},
            "cells":[{"cell_type":"code","source":["x <- 1\n","x"],"outputs":[{"output_type":"stream","name":"stdout","text":"1\n"}],"execution_count":3},
                     {"cell_type":"markdown","id":"intro","source":"# Hi"}]}"##;
        let nb = parse("/p/a.ipynb", text).unwrap();
        assert_eq!(nb.kernel.as_deref(), Some("ir"));
        assert_eq!(nb.language.as_deref(), Some("r"));
        assert_eq!(nb.cells.len(), 2);
        assert_eq!(nb.cells[0].id, "cell-1");
        assert_eq!(nb.cells[0].source, "x <- 1\nx");
        assert_eq!(nb.cells[0].execution_count, Some(3));
        assert_eq!(nb.cells[1].kind, CellKind::Text);
        assert_eq!(nb.cells[1].id, "intro");
        assert_eq!(nb.folder(), "/p");
        assert_eq!(show(&nb.cells[0].outputs[0]), Shown::Text("1\n".into()));
    }

    #[test]
    fn errors_and_plots_show_as_such() {
        let err = serde_json::json!({"output_type":"error","ename":"E","evalue":"v","traceback":["\u{1b}[31mboom\u{1b}[0m"]});
        assert_eq!(show(&err), Shown::Error("boom".into()));
        let png = serde_json::json!({"output_type":"display_data","data":{"image/png":{"sandhill_blob":"abc"},"text/plain":"<plot>"},"metadata":{}});
        assert!(matches!(show(&png), Shown::Plot { ref mime, .. } if mime == "image/png"));
        assert_eq!(image_key(&png["data"]["image/png"]), "abc");
    }
}
