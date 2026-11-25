//! Problems the language servers find (Ruff for Python, Ark for R), shown
//! as squiggles under their text, as today's app shows them
//! (`app/src/editor/language/mod.rs`'s `on_lsp_message`):
//!
//! - the document is sent to its server 300 ms after an edit stops, and
//!   when an editor first shows it;
//! - a report counts only for the text it was made for, and for R only
//!   from the document's own Ark session;
//! - it is shown once 500 ms have passed since the last edit, cut at the
//!   cells' edges, each cell's marks replacing its old ones;
//! - the pointer over a mark shows its message at once (the explanation
//!   box, `hover.rs`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use lsp_types::{Diagnostic, DiagnosticSeverity, NumberOrString};
use nsh_base::{EditorDiagnostic, EditorDiagnosticSeverity, EditorPosition, EditorRange};
use nsh_core::prelude::*;
use sandhill_proto::LspMessage;
use serde_json::Value;

use super::Source;
use super::doc::Document;

/// An edit is sent to the server after typing stops this long.
const SYNC_PAUSE: Duration = Duration::from_millis(300);
/// Marks wait this long after the last edit.
const SETTLE: Duration = Duration::from_millis(500);

/// One window's problems, by document and cell.
#[derive(Clone)]
pub struct Diagnostics {
    /// Each editor's marks, by (file, cell).
    pub marks: Signal<HashMap<(String, usize), Vec<EditorDiagnostic>>>,
    /// The documents as last sent, by their address on the server.
    sent: Rc<RefCell<HashMap<String, Document>>>,
    /// Edits counted per file, and when the last one was.
    revisions: Rc<RefCell<HashMap<String, (u64, Instant)>>>,
}

impl Default for Diagnostics {
    fn default() -> Self {
        Diagnostics {
            marks: signal(HashMap::new()),
            sent: Rc::default(),
            revisions: Rc::default(),
        }
    }
}

impl Diagnostics {
    fn revision(&self, path: &str) -> u64 {
        self.revisions.borrow().get(path).map_or(0, |(r, _)| *r)
    }

    /// The marks of `source`'s editor.
    pub fn of(&self, path: &str, cell: usize) -> Vec<EditorDiagnostic> {
        self.marks
            .with(|m| m.get(&(path.to_string(), cell)).cloned())
            .unwrap_or_default()
    }

    /// `source`'s text changed (or first showed): sent once typing stops.
    pub fn edited(&self, wb: &crate::workbench::Workbench, source: Source, now: bool) {
        let revision = {
            let mut revisions = self.revisions.borrow_mut();
            let entry = revisions
                .entry(source.path.clone())
                .or_insert((0, Instant::now()));
            entry.0 += 1;
            entry.1 = Instant::now();
            entry.0
        };
        let (this, wb) = (self.clone(), wb.clone());
        spawn(async move {
            if !now {
                timer(SYNC_PAUSE).await;
            }
            if this.revision(&source.path) != revision {
                return;
            }
            let Some(daemon) = wb.daemon() else {
                return;
            };
            let Some(transport) = wb.language.transport(&wb, &daemon) else {
                return;
            };
            let document = source.document();
            this.sent
                .borrow_mut()
                .insert(document.uri.clone(), document.clone());
            let project = source.project.clone();
            crate::daemon::runtime().spawn(async move {
                if let Err(err) = transport.sync(project, document, false).await {
                    tracing::debug!(target: "sandhill::completion", "sync: {err:#}");
                }
            });
        });
    }

    /// A message from a language server that isn't a reply.
    pub fn message(&self, message: LspMessage) {
        let m = &message.message;
        if m["method"] != "textDocument/publishDiagnostics" {
            return;
        }
        let Some(uri) = m["params"]["uri"].as_str() else {
            return;
        };
        let Some(document) = self.sent.borrow().get(uri).cloned() else {
            return;
        };
        // Only for the text it was made for, and R's from its own session.
        if m["_sandhill"]["textHash"].as_u64() != Some(document.text_hash()) {
            return;
        }
        if document.language == "r"
            && m["_sandhill"]["session"].as_str() != document.session.as_deref()
        {
            return;
        }
        let Ok(found) = serde_json::from_value::<Vec<Diagnostic>>(
            m["params"]
                .get("diagnostics")
                .cloned()
                .unwrap_or(Value::Null),
        ) else {
            return;
        };
        let (revision, edited) = self
            .revisions
            .borrow()
            .get(&document.path)
            .copied()
            .unwrap_or((0, Instant::now() - SETTLE));
        let wait = SETTLE.saturating_sub(edited.elapsed());
        let this = self.clone();
        spawn(async move {
            timer(wait).await;
            if this.revision(&document.path) != revision {
                return;
            }
            let mut by_cell: HashMap<usize, Vec<EditorDiagnostic>> = HashMap::new();
            for d in found {
                for (cell, range) in document.split_range(d.range) {
                    by_cell.entry(cell).or_default().push(mark(&d, range));
                }
            }
            this.marks.update(|marks| {
                for source in &document.cells {
                    marks.insert(
                        (document.path.clone(), source.cell),
                        by_cell.remove(&source.cell).unwrap_or_default(),
                    );
                }
            });
        });
    }

    /// Another project opened: nothing is marked.
    pub fn clear(&self) {
        self.sent.borrow_mut().clear();
        self.marks.set(HashMap::new());
    }
}

/// A server's problem as nsh's editor marks it, in a cell's own range.
fn mark(d: &Diagnostic, range: lsp_types::Range) -> EditorDiagnostic {
    let mut out = EditorDiagnostic::default();
    out.range = EditorRange::new(
        EditorPosition::new(range.start.line, range.start.character),
        EditorPosition::new(range.end.line, range.end.character),
    );
    out.severity = match d.severity {
        Some(DiagnosticSeverity::WARNING) => EditorDiagnosticSeverity::Warning,
        Some(DiagnosticSeverity::INFORMATION) => EditorDiagnosticSeverity::Info,
        Some(DiagnosticSeverity::HINT) => EditorDiagnosticSeverity::Hint,
        _ => EditorDiagnosticSeverity::Error,
    };
    out.message = SharedString::from(d.message.clone());
    out.source = d.source.clone().map(SharedString::from);
    out.code = d.code.as_ref().map(|c| match c {
        NumberOrString::Number(n) => SharedString::from(n.to_string()),
        NumberOrString::String(s) => SharedString::from(s.clone()),
    });
    out
}
