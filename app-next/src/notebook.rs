//! A `.ipynb` read into cells, and what each output shows as. Ported from
//! `app/src/editor/notebook.rs` (`parse_ipynb`) and `app/src/editor/shown.rs`
//! (`show`), without the GPUI parts.
//!
//! Phase 1 opens `.ipynb` only; Quarto and R Markdown (chunks found by the
//! daemon's `qmd.rs`) come in phase 2, as do HTML tables drawn as a grid.

use anyhow::{Context, Result};
use sandhill_proto::BLOB_KEY;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellKind {
    Code,
    /// Markdown and raw cells.
    Text,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub id: String,
    pub kind: CellKind,
    pub source: String,
    /// The outputs saved in the file (with blob references).
    pub outputs: Vec<Value>,
    pub execution_count: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Notebook {
    /// Its absolute path on the daemon's machine.
    pub path: String,
    pub cells: Vec<Cell>,
    /// `metadata.kernelspec.language`, else `language_info.name`, lowercased.
    pub language: Option<String>,
    /// `metadata.kernelspec.name`.
    pub kernel: Option<String>,
    pub mtime_ms: i64,
}

impl Notebook {
    /// The folder the notebook is in.
    pub fn folder(&self) -> String {
        match self.path.rsplit_once('/') {
            Some(("", _)) => "/".into(),
            Some((dir, _)) => dir.into(),
            None => ".".into(),
        }
    }
}

pub fn parse_ipynb(path: &str, text: &str, mtime_ms: i64) -> Result<Notebook> {
    let json: Value = serde_json::from_str(text).context("the notebook is not valid JSON")?;
    let meta = &json["metadata"];
    let kernel = meta["kernelspec"]["name"].as_str().map(str::to_string);
    let language = meta["kernelspec"]["language"]
        .as_str()
        .or(meta["language_info"]["name"].as_str())
        .map(str::to_ascii_lowercase);
    let mut cells = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (i, cell) in json["cells"].as_array().into_iter().flatten().enumerate() {
        let id = match cell["id"].as_str() {
            Some(id) if !id.is_empty() && !seen.contains(id) => id.to_string(),
            _ => sandhill_proto::notebook_cell_id(i, &seen),
        };
        seen.insert(id.clone());
        let kind = if cell["cell_type"] == "code" {
            CellKind::Code
        } else {
            CellKind::Text
        };
        cells.push(Cell {
            id,
            kind,
            source: multiline(&cell["source"]),
            outputs: cell["outputs"].as_array().cloned().unwrap_or_default(),
            execution_count: cell["execution_count"].as_u64(),
        });
    }
    Ok(Notebook {
        path: path.to_string(),
        cells,
        language,
        kernel,
        mtime_ms,
    })
}

pub fn multiline(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts.iter().filter_map(Value::as_str).collect(),
        _ => String::new(),
    }
}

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

/// The kernel for a notebook: the one it names if installed, else the first
/// with its language, else the first (`app/src/editor/notebook.rs`
/// `pick_kernel`).
pub fn pick_kernel(nb: &Notebook, kernels: &[sandhill_proto::KernelspecInfo]) -> Option<String> {
    if let Some(name) = &nb.kernel
        && kernels.iter().any(|k| &k.name == name)
    {
        return Some(name.clone());
    }
    if let Some(lang) = &nb.language
        && let Some(k) = kernels
            .iter()
            .find(|k| k.language.eq_ignore_ascii_case(lang))
    {
        return Some(k.name.clone());
    }
    kernels.first().map(|k| k.name.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notebook_reads_into_cells_with_ids_and_outputs() {
        let text = r##"{"metadata":{"kernelspec":{"name":"ir","language":"R"}},
            "cells":[{"cell_type":"code","source":["x <- 1\n","x"],"outputs":[{"output_type":"stream","name":"stdout","text":"1\n"}],"execution_count":3},
                     {"cell_type":"markdown","id":"intro","source":"# Hi"}]}"##;
        let nb = parse_ipynb("/p/a.ipynb", text, 0).unwrap();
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
