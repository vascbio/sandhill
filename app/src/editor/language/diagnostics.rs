//! Problems the language servers find (Ruff for Python, Ark for R), shown
//! as squiggles under their text, as today's app shows them
//! (`app/src/editor/language/mod.rs`'s `on_lsp_message`):
//!
//! - the document is sent to its server 300 ms after an edit stops, and
//!   when an editor first shows it;
//! - a report counts only for the text it was made for, and for R only
//!   from the document's own Ark session;
//! - an edit clears marks for the replaced text immediately;
//! - it is shown once 500 ms have passed since the last edit, cut at the
//!   cells' edges, each cell's marks replacing its old ones;
//! - the pointer over a mark shows its message at once (the explanation
//!   box, `hover.rs`).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use lsp_types::{Diagnostic, DiagnosticSeverity, NumberOrString};
use nsh_base::{EditorDiagnostic, EditorDiagnosticSeverity, EditorPosition, EditorRange};
use nsh_core::prelude::*;
use sandhill_proto::LspMessage;
use serde_json::Value;

use super::Source;
use super::completion::{KERNEL_RETRY, kernel_busy};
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
    /// The current editor text, including edits still waiting to be sent.
    documents: Rc<RefCell<HashMap<String, (Document, Instant)>>>,
    revision: Rc<Cell<u64>>,
}

impl Default for Diagnostics {
    fn default() -> Self {
        Diagnostics {
            marks: signal(HashMap::new()),
            documents: Rc::default(),
            revision: Rc::default(),
        }
    }
}

impl Diagnostics {
    pub(crate) fn revision(&self, path: &str, language: &str) -> u64 {
        self.documents
            .borrow()
            .values()
            .find(|(doc, _)| doc.path == path && doc.language == language)
            .map_or(0, |(doc, _)| doc.revision)
    }

    fn is_current(&self, document: &Document) -> bool {
        self.documents
            .borrow()
            .get(&document.uri)
            .is_some_and(|(latest, _)| latest.revision == document.revision)
    }

    fn record(&self, mut document: Document) -> Document {
        let mut documents = self.documents.borrow_mut();
        let previous = documents.get(&document.uri);
        if let Some((previous, _)) = previous
            && previous.text == document.text
            && previous.cells == document.cells
            && previous.session == document.session
        {
            return previous.clone();
        }
        document.revision = self.revision.get() + 1;
        self.revision.set(document.revision);
        let had_marks = previous.is_some_and(|(previous, _)| {
            self.marks.with_untracked(|marks| {
                previous
                    .cells
                    .iter()
                    .any(|cell| marks.contains_key(&(previous.path.clone(), cell.cell)))
            })
        });
        let previous = documents.insert(document.uri.clone(), (document.clone(), Instant::now()));
        drop(documents);
        if had_marks && let Some((previous, _)) = previous {
            self.marks.update(|marks| {
                for cell in previous.cells {
                    marks.remove(&(previous.path.clone(), cell.cell));
                }
            });
        }
        document
    }

    /// The marks of `source`'s editor.
    pub fn of(&self, path: &str, cell: usize) -> Vec<EditorDiagnostic> {
        self.marks
            .with(|m| m.get(&(path.to_string(), cell)).cloned())
            .unwrap_or_default()
    }

    /// `source`'s text changed (or first showed): sent once typing stops.
    pub fn edited(&self, wb: &crate::workbench::Workbench, source: Source, now: bool) {
        let document = self.record(source.document());
        // Nothing of it changed (another language's chunk of a Quarto page
        // did, or its text): what was sent stands.
        if !now && document.revision == source.revision {
            return;
        }
        let (this, wb) = (self.clone(), wb.clone());
        spawn(async move {
            if !now {
                timer(SYNC_PAUSE).await;
            }
            if !this.is_current(&document) {
                return;
            }
            let Some(daemon) = wb.daemon() else {
                return;
            };
            let Some(transport) = wb.language.transport(&wb, &daemon) else {
                return;
            };
            // Ark's server can't start while the kernel runs code, which a
            // kernel started by a run does at once: asked again until it
            // can, so that it is there for the next name typed.
            let mut wait = KERNEL_RETRY;
            loop {
                let (transport, project) = (transport.clone(), source.project.clone());
                let sent = document.clone();
                let sync = crate::daemon::runtime()
                    .spawn(async move { transport.sync(project, sent, false).await });
                let Ok(Err(err)) = sync.await else {
                    return;
                };
                tracing::debug!(target: "sandhill::completion", "sync: {err:#}");
                if !kernel_busy(&err) {
                    return;
                }
                timer(wait).await;
                wait = (wait * 2).min(Duration::from_secs(2));
                if !this.is_current(&document) {
                    return;
                }
            }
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
        let Some((document, edited)) = self.documents.borrow().get(uri).cloned() else {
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
        let wait = SETTLE.saturating_sub(edited.elapsed());
        let this = self.clone();
        spawn(async move {
            timer(wait).await;
            if !this.is_current(&document) {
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
                    let key = (document.path.clone(), source.cell);
                    if let Some(found) = by_cell.remove(&source.cell) {
                        marks.insert(key, found);
                    } else {
                        marks.remove(&key);
                    }
                }
            });
        });
    }

    /// Another project opened: nothing is marked.
    pub fn clear(&self) {
        for (_, (document, _)) in self.documents.borrow_mut().drain() {
            document
                .alive
                .store(false, std::sync::atomic::Ordering::Release);
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_base::editor::{Editor, EditorApi, EditorCompletionItem, EditorCompletionRequest};
    use nsh_engine::EngineConfig;
    use nsh_testing::Headless;
    use serde_json::json;

    const PATH: &str = "/fixture/script.R";

    fn document(text: &str) -> Document {
        Document::new(PATH, "r", true, Some("ark".into()), [(0, text.to_owned())])
    }

    fn report(document: &Document, diagnostics: Value) -> LspMessage {
        LspMessage {
            lsp: "fixture".into(),
            message: json!({
                "method": "textDocument/publishDiagnostics",
                "params": {"uri": document.uri, "diagnostics": diagnostics},
                "_sandhill": {"textHash": document.text_hash(), "session": document.session},
            }),
        }
    }

    #[component]
    fn CompletionWithDiagnostics() -> impl IntoElement {
        let diagnostics = Diagnostics::default();
        let before = diagnostics.record(document("libr"));
        let old_warning = json!([{
            "range": {"start": {"line": 0, "character": 0},
                      "end": {"line": 0, "character": 4}},
            "message": "No symbol named 'libr' in scope."
        }]);
        diagnostics.message(report(&before, old_warning.clone()));

        let edits = diagnostics.clone();
        let editor = crate::editor::code_editor("r", "libr", move |text| {
            let current = edits.record(document(text));
            // Simulate a delayed report arriving before the edit is sent.
            edits.message(report(&before, old_warning.clone()));
            assert!(!edits.is_current(&before));
            assert!(edits.is_current(&current));
            assert_eq!(current.text, "library(tidyverse)");
        });
        let api: ComponentRef<Editor> = editor.api;
        let marks = diagnostics.clone();
        view()
            .child(
                view().test_id("script").child(
                    editor
                        .element
                        .h(px(300.0))
                        .diagnostics(move || marks.of(PATH, 0))
                        .completion(true)
                        .on_completion_request(move |request: &EditorCompletionRequest| {
                            let mut item = EditorCompletionItem::default();
                            item.label = "library(tidyverse)".into();
                            api.api::<EditorApi>().unwrap().present_completions(
                                request.id,
                                vec![item],
                                None,
                            );
                        }),
                ),
            )
            .child(text(move || {
                format!("Diagnostics: {}", diagnostics.of(PATH, 0).len())
            }))
            .child(
                view()
                    .test_id("complete")
                    .size(px(20.0))
                    .on_press(move || api.api::<EditorApi>().unwrap().show_completions()),
            )
    }

    #[test]
    fn accepting_completion_replaces_the_document_and_rejects_old_diagnostics() {
        let mut config =
            EngineConfig::new(nsh_testing::windowed_root::<CompletionWithDiagnostics>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.clock = nsh_core::time::Clock::manual(std::time::SystemTime::UNIX_EPOCH);
        let mut app = Headless::start(config).unwrap();
        let limit = Duration::from_secs(2);
        app.wait_for_within("text:Diagnostics: 1", limit).unwrap();
        app.type_text("id:script", "").unwrap();
        app.press_key("mod+right").unwrap();
        app.press("id:complete").unwrap();
        app.wait_for_within("text:library(tidyverse)", limit)
            .unwrap();
        app.press_key("enter").unwrap();
        app.wait_for_within("text:Diagnostics: 0", limit).unwrap();
        app.run_for(SETTLE).unwrap();
        app.wait_for_within("text:Diagnostics: 0", limit).unwrap();
    }

    mod marks {
        use super::super::super::doc::Document;
        use lsp_types::{Position, Range};
        use proptest::prelude::*;

        /// A cell's text: lines of R with any line ending, letters beyond
        /// one UTF-16 unit included (`é`, `😀`).
        fn cell() -> impl Strategy<Value = String> {
            let line = "[a-z0-9 ()<-]{0,12}|TP53 <- \"é😀\"|";
            let ending = prop::sample::select(vec!["\n", "\r\n", "\r"]);
            prop::collection::vec((line, ending), 0..5).prop_map(|lines| {
                lines
                    .into_iter()
                    .map(|(l, e)| format!("{l}{e}"))
                    .collect::<String>()
            })
        }

        /// The UTF-16 length of each of `text`'s lines, as the editor counts
        /// them (CR LF, LF and a lone CR each end one).
        fn rows(text: &str) -> Vec<u32> {
            text.replace("\r\n", "\n")
                .split(['\n', '\r'])
                .map(|row| row.encode_utf16().count() as u32)
                .collect()
        }

        fn position() -> impl Strategy<Value = Position> {
            (0..30u32, 0..40u32).prop_map(|(line, character)| Position::new(line, character))
        }

        proptest! {
            /// A server's problem, wherever its range points (past the end,
            /// between cells), is marked only inside a cell's own text, in
            /// order, and never past it (9a386206: marks stayed after an edit
            /// had shortened the text).
            #[test]
            fn no_mark_points_past_its_cells_text(
                cells in prop::collection::vec(cell(), 1..4),
                a in position(),
                b in position(),
            ) {
                let document = Document::new(
                    "/fixture/qc.qmd",
                    "r",
                    false,
                    None,
                    cells.iter().cloned().enumerate(),
                );
                let range = Range::new(a.min(b), a.max(b));
                for (cell, mark) in document.split_range(range) {
                    let rows = rows(&cells[cell]);
                    prop_assert!(mark.start <= mark.end, "{mark:?}");
                    for p in [mark.start, mark.end] {
                        let row = rows.get(p.line as usize);
                        prop_assert!(row.is_some_and(|len| p.character <= *len), "{p:?} past {rows:?}");
                    }
                }
            }
        }
    }
}
