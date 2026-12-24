//! Turns a run's journaled kernel messages into nbformat 4 output objects,
//! the form notebooks store and the app renders.
//!
//! The app (`app/`) uses this module for live events too, so both follow
//! the same rules; `tests/fixtures/outputs.json` holds the cases.

use std::collections::BTreeSet;
use std::path::Path;

use sandhill_proto::{CellOutputs, FileOutputs, Plot, SessionPlots, SessionRun, SessionRuns};
use serde_json::{Map, Value, json};

use crate::journal::{Journal, Result};
use crate::sidecar;

/// Outputs of one run from its journaled events up to `max_seq`.
pub fn run_outputs(journal: &Journal, run_id: &str, max_seq: i64) -> Result<Vec<Value>> {
    let mut builder = OutputBuilder::new();
    for (msg_type, content) in journal.run_events(run_id, max_seq)? {
        builder.push(&msg_type, &content);
    }
    Ok(builder.finish())
}

/// The latest run of every cell of `file`, as of one journal position.
pub fn file_outputs(journal: &Journal, file: &str) -> Result<FileOutputs> {
    // Fix the position first: anything journaled after it is left for the
    // client's subscription, so nothing arrives twice or not at all.
    let seq = journal.max_seq()?;
    let mut cells = Vec::new();
    for run in journal.latest_cell_runs(file)? {
        let outputs = run_outputs(journal, &run.run_id, seq)?;
        cells.push(CellOutputs {
            cell_id: run.cell_id,
            run: run.run_id,
            session: run.session_id,
            language: run.language,
            code: Some(run.code),
            quarto_source: run.quarto_source,
            quarto_id: run.quarto_id,
            part: run.part,
            started_ms: run.started_ms,
            finished_ms: run.finished_ms,
            status: run.status,
            execution_count: run.execution_count,
            outputs,
        });
    }
    let document = Path::new(file);
    if sidecar::applies_to(document)
        && let Some(index) =
            sidecar::dir_for(document).and_then(|dir| sidecar::read_index(&dir.join("index.json")))
    {
        let mut saved = index.cells;
        for cell in &cells {
            saved.remove(&cell.cell_id);
        }
        if !saved.is_empty() {
            // A daemon that predates sidecar replay only cleared the journal.
            let cleared = journal.cleared_runs(file)?;
            cells.extend(saved.into_iter().filter_map(|(cell_id, cell)| {
                if cleared.contains(&cell.run) {
                    return None;
                }
                let run = restored_run_id(file, &cell_id);
                Some(CellOutputs {
                    cell_id,
                    run,
                    session: String::new(),
                    language: cell.language,
                    code: Some(cell.code),
                    quarto_source: cell.quarto_source,
                    quarto_id: cell.quarto_id,
                    part: cell.part,
                    started_ms: cell.started_ms,
                    finished_ms: cell.finished_ms,
                    status: cell.status,
                    execution_count: cell.execution_count,
                    outputs: cell.outputs,
                })
            }));
        }
    }
    let quarto_sources = cells
        .iter()
        .filter_map(|cell| cell.quarto_source.as_deref())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter_map(|hash| {
            let bytes = journal
                .blobs()
                .get(hash)
                .ok()
                .or_else(|| std::fs::read(sidecar::blob_path(document, hash)?).ok())?;
            Some((hash.to_string(), String::from_utf8(bytes).ok()?))
        })
        .collect();
    Ok(FileOutputs {
        file: file.to_string(),
        cells,
        quarto_sources,
        seq,
        renamed_from: None,
    })
}

/// The run id of a result restored from `file`'s results folder for
/// `cell_id`. Two copies of a document can have identical sidecars, so
/// restored runs get their own identity in each document: the file's
/// length keeps every file and cell pair's id its own. Built without
/// `format!`, as written for Kani's proof of that rule, removed on
/// 2026-12-06; the property test (`rules`) checks it matches `format!`.
fn restored_run_id(file: &str, cell_id: &str) -> String {
    let mut id = String::from("sidecar:");
    id.push_str(&file.len().to_string());
    id.push(':');
    id.push_str(file);
    id.push_str(cell_id);
    id
}

/// A session's latest `limit` runs with their outputs, for its Console, as
/// of one journal position.
pub fn session_runs(journal: &Journal, session: &str, limit: u32) -> Result<SessionRuns> {
    let seq = journal.max_seq()?;
    let mut runs = Vec::new();
    for run in journal.console_runs(session, limit)? {
        let outputs = run_outputs(journal, &run.run_id, seq)?;
        runs.push(SessionRun {
            run: run.run_id,
            cell: run.cell,
            by: run.by,
            code: run.code,
            started_ms: run.started_ms,
            finished_ms: run.finished_ms,
            status: run.status,
            execution_count: run.execution_count,
            outputs,
        });
    }
    Ok(SessionRuns {
        session: session.to_string(),
        runs,
        seq,
    })
}

/// A session's latest plots, for the plot window, the @ menu and agents:
/// the images its runs showed.
pub fn session_plots(journal: &Journal, session: &str, limit: u32) -> Result<SessionPlots> {
    let seq = journal.max_seq()?;
    let plots = journal
        .session_plots(session, limit)?
        .into_iter()
        .filter(|p| {
            p.content["data"]
                .as_object()
                .is_some_and(|data| data.keys().any(|mime| is_plot_mime(mime)))
        })
        .map(|p| Plot {
            run: p.run_id,
            seq: p.seq,
            ts_ms: p.ts_ms,
            cell: p.cell,
            by: p.by,
            code: p.code,
            data: p.content["data"].clone(),
            metadata: p.content.get("metadata").cloned().unwrap_or(Value::Null),
        })
        .collect();
    Ok(SessionPlots {
        session: session.to_string(),
        plots,
        seq,
    })
}

/// A session's latest web pages, for the Viewer: see [`for_viewer`].
pub fn session_pages(journal: &Journal, session: &str, limit: u32) -> Result<SessionPlots> {
    let seq = journal.max_seq()?;
    // Read more than asked for, as notebooks' outputs are left out.
    let plots = journal
        .session_html(session, limit.saturating_mul(4))?
        .into_iter()
        .filter(|p| {
            for_viewer(
                p.cell.as_ref().map(|c| c.file.as_str()),
                &p.content["data"],
                &p.content["metadata"],
            )
        })
        .map(|p| Plot {
            run: p.run_id,
            seq: p.seq,
            ts_ms: p.ts_ms,
            cell: p.cell,
            by: p.by,
            code: p.code,
            data: p.content["data"].clone(),
            metadata: p.content.get("metadata").cloned().unwrap_or(Value::Null),
        })
        .collect::<Vec<_>>();
    let skip = plots.len().saturating_sub(limit as usize);
    Ok(SessionPlots {
        session: session.to_string(),
        plots: plots.into_iter().skip(skip).collect(),
        seq,
    })
}

/// Whether the Viewer shows an output of a run from `file` (none for the
/// Console): a page from the Console or a script, or an app's address from
/// anywhere, but not a web page opened in the browser. Notebooks keep their other pages under their cells.
pub fn for_viewer(file: Option<&str>, data: &Value, metadata: &Value) -> bool {
    // A web page R opened in the browser.
    if data[crate::viewer::MIME]["browser"] == Value::Bool(true) {
        return false;
    }
    if file.is_some_and(|f| !is_script(f)) {
        return data[crate::viewer::MIME]["url"].is_string();
    }
    is_page(data, metadata)
}

/// Whether an output is a web page rather than HTML for the Console (a
/// table): it names a page (see `viewer`), is a plotly figure, runs
/// scripts (htmlwidgets, plotly), says it wants a frame of its own
/// (IRkernel's `isolated`), or is large enough to be kept as a blob.
pub fn is_page(data: &Value, metadata: &Value) -> bool {
    if data.get(crate::viewer::MIME).is_some() || data.get(PLOTLY_MIME).is_some() {
        return true;
    }
    let Some(html) = data.get("text/html") else {
        return false;
    };
    if html.get(sandhill_proto::BLOB_KEY).is_some()
        || metadata["text/html"]["isolated"] == Value::Bool(true)
    {
        return true;
    }
    let text = match html {
        Value::String(text) => text.clone(),
        Value::Array(lines) => lines.iter().filter_map(Value::as_str).collect(),
        _ => return false,
    };
    text.to_ascii_lowercase().contains("<script")
}

/// A plotly figure as data, which Python's plotly shows in Jupyter.
pub const PLOTLY_MIME: &str = "application/vnd.plotly.v1+json";

/// An image output's intended display size, which can differ from its pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize)]
pub struct ImageDisplaySize {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<f32>,
}

impl ImageDisplaySize {
    pub fn from_metadata(metadata: &Value, mime: &str) -> Self {
        let dimension = |value: &Value| {
            value
                .as_f64()
                .map(|n| n as f32)
                .filter(|n| n.is_finite() && *n > 0.0)
        };
        let read =
            |name: &str| dimension(&metadata[mime][name]).or_else(|| dimension(&metadata[name]));
        Self {
            width: read("width"),
            height: read("height"),
        }
    }
}

/// A script's file (`.R`, `.py`), whose code runs as the Console's does.
fn is_script(file: &str) -> bool {
    let lower = file.to_ascii_lowercase();
    lower.ends_with(".r") || lower.ends_with(".py")
}

/// The image types the plot window shows.
pub fn is_plot_mime(mime: &str) -> bool {
    matches!(
        mime,
        "image/png" | "image/jpeg" | "image/gif" | "image/svg+xml"
    )
}

#[derive(Debug, Default)]
pub struct OutputBuilder {
    outputs: Vec<Output>,
    /// A `clear_output` with `wait: true` clears when the next output arrives.
    clear_pending: bool,
}

#[derive(Debug)]
struct Output {
    value: Value,
    /// `transient.display_id`, which `update_display_data` targets.
    display_id: Option<String>,
}

impl OutputBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Applies one journaled event. Events that aren't outputs are ignored.
    pub fn push(&mut self, msg_type: &str, content: &Value) {
        match msg_type {
            "clear_output" => {
                if content["wait"].as_bool().unwrap_or(false) {
                    self.clear_pending = true;
                } else {
                    self.outputs.clear();
                    self.clear_pending = false;
                }
            }
            "update_display_data" => {
                let Some(id) = display_id(content) else {
                    return;
                };
                for output in &mut self.outputs {
                    if output.display_id.as_deref() == Some(id) {
                        output.value["data"] = content["data"].clone();
                        output.value["metadata"] = metadata(content);
                    }
                }
            }
            "stream" => {
                self.take_pending_clear();
                let name = content["name"].as_str().unwrap_or("stdout");
                let text = content["text"].as_str().unwrap_or_default();
                if let Some(last) = self.outputs.last_mut()
                    && last.value["output_type"] == "stream"
                    && last.value["name"] == name
                {
                    // Added in place: a run's outputs are built again for
                    // each event that arrives, and joining into a new
                    // string each time copied a long output once for
                    // every piece of it.
                    match &mut last.value["text"] {
                        Value::String(joined) => joined.push_str(text),
                        other => *other = Value::String(text.to_string()),
                    }
                    return;
                }
                self.add(
                    json!({"output_type": "stream", "name": name, "text": text}),
                    None,
                );
            }
            "display_data" => {
                self.take_pending_clear();
                let value = json!({
                    "output_type": "display_data",
                    "data": content["data"].clone(),
                    "metadata": metadata(content),
                });
                self.add(value, display_id(content).map(str::to_string));
            }
            "execute_result" => {
                self.take_pending_clear();
                let value = json!({
                    "output_type": "execute_result",
                    "execution_count": content["execution_count"].clone(),
                    "data": content["data"].clone(),
                    "metadata": metadata(content),
                });
                self.add(value, display_id(content).map(str::to_string));
            }
            "error" => {
                self.take_pending_clear();
                self.add(
                    json!({
                        "output_type": "error",
                        "ename": content["ename"].clone(),
                        "evalue": content["evalue"].clone(),
                        "traceback": content["traceback"].clone(),
                    }),
                    None,
                );
            }
            _ => {}
        }
    }

    pub fn finish(self) -> Vec<Value> {
        self.outputs.into_iter().map(|o| o.value).collect()
    }

    fn add(&mut self, value: Value, display_id: Option<String>) {
        self.outputs.push(Output { value, display_id });
    }

    fn take_pending_clear(&mut self) {
        if self.clear_pending {
            self.outputs.clear();
            self.clear_pending = false;
        }
    }
}

fn display_id(content: &Value) -> Option<&str> {
    content["transient"]["display_id"].as_str()
}

fn metadata(content: &Value) -> Value {
    match &content["metadata"] {
        Value::Object(m) => Value::Object(m.clone()),
        _ => Value::Object(Map::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// A journal with one session.
    fn journal(dir: &std::path::Path) -> Journal {
        let blobs = crate::blobs::BlobStore::new(dir.join("blobs"));
        let journal = Journal::open(&dir.join("j.sqlite"), blobs).unwrap();
        let session = crate::journal::SessionRecord {
            id: "s".into(),
            kernel: "ark".into(),
            language: "R".into(),
            cwd: "/w".into(),
            connection_file: "/w/k.json".into(),
            client_session: "c".into(),
            pid: None,
            interrupt_mode: "message".into(),
            status: sandhill_proto::SessionStatus::Running,
            created_ms: 0,
            ended_ms: None,
            project: None,
            language_version: None,
        };
        journal.insert_session(&session).unwrap();
        journal
    }

    proptest! {
        /// The plot window's list has the pictures the Console shows:
        /// of each run's displays, what was put in their place last.
        #[test]
        fn the_plots_are_the_pictures_the_console_shows(
            events in prop::collection::vec(
                (0..3usize, 0..4u8, any::<bool>(), 0..5u8),
                1..24,
            ),
        ) {
            let dir = tempfile::tempdir().unwrap();
            let journal = journal(dir.path());
            let runs = ["r0", "r1", "r2"];
            for run in runs {
                let new = crate::journal::NewRun::default();
                journal.insert_run(run, "s", run, "plot(1)", new).unwrap();
            }
            for (n, (run, id, update, kind)) in events.into_iter().enumerate() {
                // A picture shown can have words put in its place; one
                // display in four has no id.
                let data = if update && kind == 0 {
                    json!({"text/plain": n.to_string()})
                } else {
                    json!({"image/svg+xml": format!("<svg>{n}</svg>")})
                };
                let transient = match id {
                    3 => json!({}),
                    _ => json!({"display_id": format!("d{id}")}),
                };
                let msg_type = if update {
                    "update_display_data"
                } else {
                    "display_data"
                };
                let content = json!({"data": data, "metadata": {}, "transient": transient});
                journal.append("s", Some(runs[run]), msg_type, content).unwrap();
            }
            let listed = session_plots(&journal, "s", 100).unwrap().plots;
            for run in runs {
                let mut console = OutputBuilder::new();
                for (msg_type, content) in journal.run_events(run, i64::MAX).unwrap() {
                    console.push(&msg_type, &content);
                }
                let shown = console.finish().into_iter().map(|o| o["data"].clone());
                let shown: Vec<Value> = shown
                    .filter(|data| data.get("image/svg+xml").is_some())
                    .collect();
                let of_run = listed.iter().filter(|p| p.run == run);
                let of_run: Vec<Value> = of_run.map(|p| p.data.clone()).collect();
                prop_assert_eq!(of_run, shown);
            }
        }
    }

    /// Shared with the UI's tests so both sides build identical outputs.
    #[test]
    fn matches_shared_fixtures() {
        let text = include_str!("../../../tests/fixtures/outputs.json");
        let cases: Vec<Value> = serde_json::from_str(text).unwrap();
        assert!(!cases.is_empty());
        for case in cases {
            let mut builder = OutputBuilder::new();
            for event in case["events"].as_array().unwrap() {
                builder.push(event["msg_type"].as_str().unwrap(), &event["content"]);
            }
            assert_eq!(
                Value::Array(builder.finish()),
                case["outputs"],
                "case {}",
                case["name"]
            );
        }
    }

    /// Shared with the UI's tests so both sides send the same pages to the
    /// Viewer.
    #[test]
    fn the_viewer_takes_the_shared_fixtures_pages() {
        let text = include_str!("../../../tests/fixtures/pages.json");
        let cases: Vec<Value> = serde_json::from_str(text).unwrap();
        assert!(!cases.is_empty());
        for case in cases {
            assert_eq!(
                for_viewer(case["file"].as_str(), &case["data"], &case["metadata"]),
                case["viewer"].as_bool().unwrap(),
                "case {}",
                case["name"]
            );
        }
    }
}

/// The rule the property test tries (`docs/design/property-tests-plan.md`,
/// sections 3.1 and 3.8). Kani's proof of it, for short files and cells,
/// was removed on 2026-12-06: even a file and a cell of up to 2 bytes each
/// ran out of memory.
#[cfg(test)]
mod rules {
    use super::restored_run_id;

    /// The file and cell a restored run id was made from.
    fn read_back(run: &str) -> Option<(&str, &str)> {
        let (length, rest) = run.strip_prefix("sidecar:")?.split_once(':')?;
        let length: usize = length.parse().ok()?;
        rest.split_at_checked(length)
    }

    /// A restored result's run id is never shared by two different file
    /// and cell pairs: the pair reads back from it.
    pub(super) fn restored_run_ids_are_their_own(file: &str, cell_id: &str) {
        assert_eq!(
            read_back(&restored_run_id(file, cell_id)),
            Some((file, cell_id))
        );
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use proptest::prelude::*;

        /// Names with digits and colons, the id's own marks, and paths.
        fn name() -> impl Strategy<Value = String> {
            prop::collection::vec(
                prop::sample::select(vec!['1', '2', ':', '/', 'a', '.', 'q', 'd', '-', 'é']),
                0..16,
            )
            .prop_map(|c| c.into_iter().collect())
        }

        proptest! {
            #[test]
            fn a_restored_run_id_is_never_shared(
                file in name(),
                cell_id in name(),
                moved in 0usize..4,
            ) {
                restored_run_ids_are_their_own(&file, &cell_id);
                // As `format!` wrote it before.
                prop_assert_eq!(
                    restored_run_id(&file, &cell_id),
                    format!("sidecar:{}:{file}{cell_id}", file.len())
                );
                // The pair that would collide without the length: part of
                // the file moved to the cell.
                let at = file.char_indices().rev().nth(moved).map_or(0, |(at, _)| at);
                let other = (&file[..at], format!("{}{cell_id}", &file[at..]));
                if at < file.len() {
                    prop_assert_ne!(
                        restored_run_id(&file, &cell_id),
                        restored_run_id(other.0, &other.1)
                    );
                }
            }
        }
    }
}
