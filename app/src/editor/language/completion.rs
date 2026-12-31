//! Completion in scripts and code cells, as `app/src/editor/language/
//! providers.rs` gives it (decisions in `editor-and-kernels.md`):
//!
//! - nsh's editor keeps the list (filtering, keys, accepting); Sandhill
//!   answers its requests with the language server's items (Ark for R, the
//!   Python server), and the kernel's where it answers (not Ark), ranked as
//!   today: prefix matches first, a call's arguments first among them, then
//!   the names assigned in the document;
//! - a plain word's first two letters open the list after a 3-second pause,
//!   the third letter and letters after `. $ @ :: ( , [` at once; never in a
//!   comment or a number;
//! - an accepted Python function gets `()` with the caret inside, R's
//!   templates keep their blanks for Tab to walk (`blanks.rs`), other
//!   snippets become plain text, R's `...` is never offered and files only
//!   on Tab.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use lsp_types::{CompletionItem, CompletionItemKind, CompletionResponse, CompletionTextEdit};
use nsh_base::editor::{
    EditorCompletionAcceptEvent, EditorCompletionItem, EditorCompletionKind,
    EditorCompletionRequest, EditorCompletionTrigger,
};
use nsh_base::{Editor, EditorApi, EditorCommand, EditorPosition, EditorRange};
use nsh_core::prelude::*;
use sandhill_proto::{Call, CompletionReply, HelpPage};
use serde_json::{Value, json};

use super::doc::{Document, component_position, position_byte};
use super::items::{self, Accept, HELP_TOPIC};
use super::transport::Transport;

/// The first two letters of a word wait this long without typing.
const TYPING_PAUSE: Duration = Duration::from_secs(3);
/// After the language server answers, the kernel gets this long more.
const KERNEL_GRACE: Duration = Duration::from_millis(300);
/// How long a session's package list may take, after `library(`.
const PACKAGES_WAIT: Duration = Duration::from_millis(1500);
/// A kernel busy with another request is asked again after this long.
pub(super) const KERNEL_RETRY: Duration = Duration::from_millis(150);
/// The calls whose first argument is a package's name.
const LIBRARY: &[&str] = &["library", "require", "requireNamespace"];
/// What else asks for completions as it is typed.
pub const TRIGGERS: [&str; 7] = ["$", "@", "[", "(", ",", "::", "."];

/// Where a cell's code starts in the text of its editor: a chunk's in a
/// Quarto page, which holds more than it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Start {
    pub byte: usize,
    /// The line, from 0; the code starts at the line's start.
    pub line: u32,
}

/// Whether `err` is the daemon turning a call away while the kernel is at
/// work.
pub(super) fn kernel_busy(err: &impl std::fmt::Display) -> bool {
    format!("{err:#}").contains("kernel_busy")
}

/// Where an editor's text sits in its document, asked at each request.
#[derive(Clone, Debug)]
pub struct Source {
    pub project: String,
    /// The file on disk.
    pub path: String,
    /// `r` or `python`.
    pub language: String,
    pub script: bool,
    /// The document's code of this language, by cell (a script: one).
    pub cells: Vec<(usize, String)>,
    /// The editor's cell among them.
    pub cell: usize,
    /// Where that cell's code starts in the editor; none when it is all of
    /// the editor's text.
    pub start: Option<Start>,
    /// The R kernel Ark serves the document from.
    pub lsp_session: Option<String>,
    /// A kernel that answers completion requests (not Ark).
    pub kernel_session: Option<String>,
    /// The edit count when the source was read.
    pub revision: u64,
}

impl Source {
    pub(super) fn text(&self) -> &str {
        self.cells
            .iter()
            .find(|(c, _)| *c == self.cell)
            .map_or("", |(_, t)| t.as_str())
    }

    /// The first line of the cell's code in its editor.
    fn first_line(&self) -> u32 {
        self.start.map_or(0, |start| start.line)
    }

    /// The byte of the cell's code at `position` of its editor.
    pub(crate) fn byte(&self, position: EditorPosition) -> usize {
        let line = position.line.saturating_sub(self.first_line());
        position_byte(self.text(), lsp_types::Position::new(line, position.column))
    }

    pub(crate) fn document(&self) -> Document {
        let mut document = Document::new(
            &self.path,
            &self.language,
            self.script,
            if self.language == "r" {
                self.lsp_session.clone()
            } else {
                None
            },
            self.cells.clone(),
        );
        document.revision = self.revision;
        document
    }
}

/// An item of the list shown, as the servers gave it: for its
/// documentation and for where the caret goes once it is accepted.
#[derive(Clone)]
pub struct Shown {
    pub item: CompletionItem,
    pub accept: Option<Accept>,
    pub source: Source,
}

/// One window's language features: the link to the language servers, the
/// list shown and its items' documentation.
#[derive(Clone, Default)]
pub struct Language {
    inner: Rc<RefCell<Inner>>,
    /// The newest completion request's number (`Inner::typed`), read by
    /// the daemon tasks asking for older ones.
    newest: Arc<AtomicU64>,
    pub docs: super::super::popups::Docs,
    pub hover: super::hover::HoverBox,
    pub diagnostics: super::diagnostics::Diagnostics,
    pub signature: super::signature::SignatureHint,
}

#[derive(Default)]
struct Inner {
    transport: Option<Arc<Transport>>,
    shown: HashMap<(String, String), Shown>,
    docs: HashMap<String, Option<String>>,
    /// Counts typing, so a pause is a pause.
    typed: u64,
    /// The list was asked for by Tab: files may be offered.
    tab: bool,
}

impl Language {
    /// The language servers' link, made once the daemon is reached.
    pub(crate) fn transport(
        &self,
        wb: &crate::workbench::Workbench,
        daemon: &crate::daemon::Daemon,
    ) -> Option<Arc<Transport>> {
        if let Some(t) = &self.inner.borrow().transport {
            return Some(t.clone());
        }
        let messages = daemon.take_lsp_messages()?;
        let rt = crate::daemon::runtime();
        let (transport, mut rest) = Transport::new(daemon.client(), messages, &rt);
        // The servers' other messages: their problems (diagnostics).
        let diagnostics = self.diagnostics.clone();
        wb.task(async move {
            while let Some(message) = rest.recv().await {
                diagnostics.message(message);
            }
        });
        self.inner.borrow_mut().transport = Some(transport.clone());
        Some(transport)
    }

    /// The connection has gone (the device menu's Reconnect, Disconnect,
    /// Restart sandhilld): the next connection's link is made afresh.
    pub(crate) fn forget_transport(&self) {
        self.inner.borrow_mut().transport = None;
    }

    /// The item of the list shown that nsh's `item` is.
    pub fn shown(&self, item: &EditorCompletionItem) -> Option<Shown> {
        let key = (
            item.label.to_string(),
            item.sort_text.as_deref().unwrap_or("").to_string(),
        );
        self.inner.borrow().shown.get(&key).cloned()
    }

    /// The documentation of `shown`, from the cache, else asked of its
    /// server (`completionItem/resolve`) or a Python kernel's help, once.
    pub async fn documentation(
        &self,
        wb: &crate::workbench::Workbench,
        shown: Shown,
    ) -> Option<String> {
        if let Some(text) = items::docs_markdown(&shown.item) {
            return Some(text);
        }
        let key = items::docs_key(&shown.item)?;
        if let Some(cached) = self.inner.borrow().docs.get(&key) {
            return cached.clone();
        }
        let daemon = wb.daemon()?;
        let python = shown.source.language == "python";
        let found = if let Some(topic) = shown
            .item
            .data
            .as_ref()
            .and_then(|d| d.get(HELP_TOPIC))
            .and_then(Value::as_str)
        {
            let session = shown.source.kernel_session.clone()?;
            daemon
                .call::<HelpPage>(Call::HelpPage {
                    session,
                    topic: topic.to_string(),
                    package: None,
                })
                .await
                .ok()
                .and_then(|page| items::help_markdown(&page))
        } else {
            let transport = self.transport(wb, &daemon)?;
            let source = shown.source.clone();
            let params = serde_json::to_value(&shown.item).ok()?;
            let rt = crate::daemon::runtime();
            let job = rt.spawn(async move {
                transport
                    .request(
                        source.project.clone(),
                        source.document(),
                        "completionItem/resolve",
                        params,
                    )
                    .await
            });
            match job.await {
                Ok(Ok(value)) => serde_json::from_value::<CompletionItem>(value)
                    .ok()
                    .and_then(|mut item| {
                        if python {
                            items::plain_docs_as_markdown(&mut item);
                        }
                        items::docs_markdown(&item)
                    }),
                Ok(Err(err)) => {
                    tracing::debug!("completion documentation: {err:#}");
                    return None;
                }
                Err(_) => return None,
            }
        };
        let mut inner = self.inner.borrow_mut();
        if inner.docs.len() > 512 {
            inner.docs.clear();
        }
        inner.docs.insert(key, found.clone());
        found
    }

    /// The next list comes from Tab: files may be offered, and its
    /// documentation shows at once.
    pub fn tab_asked(&self) {
        self.inner.borrow_mut().tab = true;
        self.docs.now();
    }
}

/// The kind nsh's list knows for a server's kind.
fn kind(k: CompletionItemKind) -> Option<EditorCompletionKind> {
    use EditorCompletionKind as E;
    Some(match k {
        CompletionItemKind::TEXT => E::Text,
        CompletionItemKind::METHOD => E::Method,
        CompletionItemKind::FUNCTION => E::Function,
        CompletionItemKind::CONSTRUCTOR => E::Constructor,
        CompletionItemKind::FIELD => E::Field,
        CompletionItemKind::VARIABLE => E::Variable,
        CompletionItemKind::CLASS => E::Class,
        CompletionItemKind::INTERFACE => E::Interface,
        CompletionItemKind::MODULE => E::Module,
        CompletionItemKind::PROPERTY => E::Property,
        CompletionItemKind::UNIT => E::Unit,
        CompletionItemKind::VALUE => E::Value,
        CompletionItemKind::ENUM => E::Enum,
        CompletionItemKind::KEYWORD => E::Keyword,
        CompletionItemKind::SNIPPET => E::Snippet,
        CompletionItemKind::COLOR => E::Color,
        CompletionItemKind::FILE => E::File,
        CompletionItemKind::REFERENCE => E::Reference,
        CompletionItemKind::FOLDER => E::Folder,
        CompletionItemKind::ENUM_MEMBER => E::EnumMember,
        CompletionItemKind::CONSTANT => E::Constant,
        CompletionItemKind::STRUCT => E::Struct,
        CompletionItemKind::EVENT => E::Event,
        CompletionItemKind::OPERATOR => E::Operator,
        CompletionItemKind::TYPE_PARAMETER => E::TypeParameter,
        _ => return None,
    })
}

/// The byte of UTF-16 offset `units` in `text`.
fn utf16_byte(text: &str, units: u32) -> usize {
    let mut n = 0u32;
    for (byte, ch) in text.char_indices() {
        if n >= units {
            return byte;
        }
        n += ch.len_utf16() as u32;
    }
    text.len()
}

/// The call the caret is in on its statement, if any: its name and
/// whether only its first argument is being typed (`library(`).
fn open_call(before: &str) -> Option<(String, bool)> {
    let mut depth = 0i32;
    let mut commas = 0;
    let mut quote: Option<char> = None;
    let chars: Vec<(usize, char)> = before.char_indices().collect();
    for &(at, ch) in chars.iter().rev() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' | '`' => quote = Some(ch),
            ')' | ']' | '}' => depth += 1,
            '[' | '{' if depth == 0 => return None,
            '(' | '[' | '{' => depth -= 1,
            ',' if depth == 0 => commas += 1,
            _ => {}
        }
        if ch == '(' && depth < 0 {
            let name: String = before[..at]
                .chars()
                .rev()
                .take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | ':'))
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            let name = name.rsplit(':').next().unwrap_or("").to_string();
            return (!name.is_empty()).then_some((name, commas == 0));
        }
    }
    None
}

/// Whether the caret, after `before` on its line, is on the first argument
/// of `library(`, `require(` or `requireNamespace(`: R packages are offered,
/// also for a name typed in quotes (`library("DES`) and with spaces before
/// the bracket (`library (`), as R allows both.
fn offers_packages(before: &str) -> bool {
    let typed = before.trim_end_matches(|c: char| c.is_alphanumeric() || matches!(c, '.' | '_'));
    let before = typed.strip_suffix(['"', '\'']).unwrap_or(before);
    let mut call = String::with_capacity(before.len());
    for c in before.chars() {
        if c == '(' {
            call.truncate(call.trim_end_matches([' ', '\t']).len());
        }
        call.push(c);
    }
    open_call(&call).is_some_and(|(name, first)| first && LIBRARY.contains(&name.as_str()))
}

/// The items for `source` at byte `byte` of its cell, ready for the list:
/// the language server's and the kernel's, ranked and made plain.
#[allow(clippy::too_many_arguments)]
async fn fetch(
    lang: &Language,
    wb: &crate::workbench::Workbench,
    source: &Source,
    byte: usize,
    tab: bool,
    typed: u64,
) -> Vec<Shown> {
    let Some(daemon) = wb.daemon() else {
        return Vec::new();
    };
    let r = source.language == "r";
    let python = source.language == "python";
    let text = source.text().to_string();
    let document = source.document();
    let position = document.position(source.cell, byte);
    let transport = lang.transport(wb, &daemon);
    let rt = crate::daemon::runtime();
    // The kernel, at once, beside the language server.
    let kernel = source.kernel_session.clone().map(|session| {
        let client = daemon.client();
        let newest = lang.newest.clone();
        let call = Call::Complete {
            session,
            code: text.clone(),
            cursor_pos: text[..byte].chars().count(),
        };
        rt.spawn(async move {
            tokio::time::timeout(Duration::from_secs(5), async move {
                // The daemon turns a request away while the kernel answers
                // another (Variables reading it after a run, the signature
                // hint, the documentation): asked again shortly, for as
                // long as no newer request has come (an older one asking on
                // would keep the kernel busy for Help and the others).
                loop {
                    match client.call::<CompletionReply>(call.clone()).await {
                        Err(err)
                            if newest.load(Ordering::Relaxed) == typed && kernel_busy(&err) =>
                        {
                            tokio::time::sleep(KERNEL_RETRY).await;
                        }
                        other => return other.ok(),
                    }
                }
            })
            .await
            .ok()
            .flatten()
        })
    });
    let lsp = match (transport, position) {
        (Some(transport), Some(position)) => {
            let (project, doc) = (source.project.clone(), document.clone());
            let newest = lang.newest.clone();
            Some(rt.spawn(async move {
                let end = tokio::time::Instant::now() + Duration::from_secs(5);
                // Ark's server can't start while the kernel runs: asked
                // again shortly, as the kernel is above.
                loop {
                    let asked = transport.request(
                        project.clone(),
                        doc.clone(),
                        "textDocument/completion",
                        json!({"position": position, "context": {"triggerKind": 1}}),
                    );
                    match asked.await {
                        Err(err)
                            if newest.load(Ordering::Relaxed) == typed
                                && kernel_busy(&err)
                                && tokio::time::Instant::now() < end =>
                        {
                            tokio::time::sleep(KERNEL_RETRY).await;
                        }
                        other => return other,
                    }
                }
            }))
        }
        _ => None,
    };
    let lsp_items: Option<Vec<CompletionItem>> = match lsp {
        Some(job) => match job.await {
            Ok(Ok(value)) => match serde_json::from_value::<Option<CompletionResponse>>(value) {
                Ok(Some(CompletionResponse::Array(items))) => Some(items),
                Ok(Some(CompletionResponse::List(list))) => Some(list.items),
                _ => Some(Vec::new()),
            },
            Ok(Err(err)) => {
                tracing::debug!(target: "sandhill::completion", "language server: {err:#}");
                None
            }
            Err(_) => None,
        },
        None => None,
    };
    let reply = match kernel {
        Some(job) if lsp_items.is_some() => {
            // The language server answered: the kernel has a little longer.
            let waited = rt.spawn(async move { tokio::time::timeout(KERNEL_GRACE, job).await });
            waited
                .await
                .ok()
                .and_then(Result::ok)
                .and_then(Result::ok)
                .flatten()
        }
        Some(job) => job.await.ok().flatten(),
        None => None,
    };

    let start = items::word_start(&text, byte, r);
    let token = lsp_types::Range::new(
        component_position(&text, start),
        component_position(&text, byte),
    );
    let cursor = position.unwrap_or_default();
    let mut found: Vec<CompletionItem> = Vec::new();
    for mut item in lsp_items.unwrap_or_default() {
        if !items::map_completion(&mut item, &document, source.cell, cursor, token) {
            continue;
        }
        if python {
            items::plain_docs_as_markdown(&mut item);
        }
        if items::coalesce_edits(&mut item, &text) {
            found.push(item);
        }
    }
    if let Some(reply) = reply {
        found.extend(items::kernel_items(&text, reply, python));
    }
    let line_start = text[..byte].rfind('\n').map_or(0, |n| n + 1);
    let call = open_call(&text[line_start..byte]);
    let library = r && offers_packages(&text[line_start..byte]);
    // Ark offers the installed packages in `library(`; other R kernels
    // (IRkernel) don't, so their session lists them (today's
    // `providers.rs`).
    if library
        && !found
            .iter()
            .any(|item| item.kind == Some(CompletionItemKind::MODULE))
        && let Some(session) = source.kernel_session.clone()
    {
        let client = daemon.client();
        let listed = rt
            .spawn(async move {
                tokio::time::timeout(
                    PACKAGES_WAIT,
                    client.call::<sandhill_proto::Packages>(Call::ListPackages { session }),
                )
                .await
                .ok()
                .and_then(Result::ok)
            })
            .await
            .ok()
            .flatten();
        found.extend(listed.into_iter().flat_map(|listed| {
            listed
                .packages
                .into_iter()
                .map(|package| package_item(package, token))
        }));
    }
    let mut ranked = items::rank(found, &text, byte, start, call.is_some(), library);
    if !library {
        let mut names: HashSet<String> = items::assigned_names(&document.text, r);
        names.extend(items::assigned_names(&text, r));
        // And the Variables pane's (today's `providers.rs`).
        names.extend(wb.side.variables.names());
        items::variables_first(&mut ranked, &names);
    }
    ranked.retain(|item| {
        let file = matches!(
            item.kind,
            Some(CompletionItemKind::FILE | CompletionItemKind::FOLDER)
        );
        (tab || !file) && !(r && item.label.trim_end_matches([' ', '=']) == "...")
    });
    ranked
        .into_iter()
        .map(|mut item| {
            let accept = items::finish(&mut item, &text, python);
            Shown {
                item,
                accept,
                source: source.clone(),
            }
        })
        .collect()
}

/// An installed package, offered after `library(`.
fn package_item(package: sandhill_proto::Package, token: lsp_types::Range) -> CompletionItem {
    CompletionItem {
        text_edit: Some(CompletionTextEdit::Edit(lsp_types::TextEdit {
            range: token,
            new_text: package.name.clone(),
        })),
        kind: Some(CompletionItemKind::MODULE),
        detail: Some(package.title).filter(|title| !title.is_empty()),
        label: package.name,
        ..Default::default()
    }
}

/// An item for nsh's list, its place kept in `sort_text`.
pub(crate) fn list_item(shown: &Shown, at: usize) -> EditorCompletionItem {
    let item = &shown.item;
    let mut out = EditorCompletionItem::new(item.label.clone());
    out.kind = item.kind.and_then(kind);
    out.detail = item.detail.clone().map(SharedString::from);
    out.filter_text = item.filter_text.clone().map(SharedString::from);
    out.sort_text = Some(SharedString::from(format!("{at:05}")));
    if let Some(edit) = &item.text_edit {
        let (range, new_text) = match edit {
            CompletionTextEdit::Edit(edit) => (edit.range, &edit.new_text),
            CompletionTextEdit::InsertAndReplace(edit) => (edit.replace, &edit.new_text),
        };
        out.insert_text = Some(SharedString::from(new_text.clone()));
        let first = shown.source.first_line();
        out.range = Some(EditorRange::new(
            EditorPosition::new(first + range.start.line, range.start.character),
            EditorPosition::new(first + range.end.line, range.end.character),
        ));
    }
    out
}

/// Turns on completion in `editor`: its requests answered for the document
/// `source` says it is in, through `api`.
pub fn complete(
    wb: &crate::workbench::Workbench,
    editor: nsh_base::EditorElement,
    api: ComponentRef<Editor>,
    source: impl Fn() -> Option<Source> + 'static,
) -> nsh_base::EditorElement {
    let source: Rc<SourceAt> = Rc::new(move |_| source());
    // Its problems, as squiggles.
    let (marks, mark_source) = (wb.language.diagnostics.clone(), source.clone());
    let key = move || untracked(|| mark_source(None)).map(|s| (s.path, s.cell));
    let editor = asks(wb, editor, api).diagnostics(move || match key() {
        Some((path, cell)) => marks.of(&path, cell),
        None => Vec::new(),
    });
    lists(wb, hovers(wb, editor, source.clone()), api, source, false)
}

/// Which document a line of an editor (from 0; none: its caret's) is in.
pub(crate) type SourceAt = dyn Fn(Option<u32>) -> Option<Source>;

/// Turns on completion and hover in a Quarto page's editor, whose chunks
/// `source` tells apart by their lines; `problems` are theirs, where they
/// stand in the page.
pub(crate) fn complete_page(
    wb: &crate::workbench::Workbench,
    editor: nsh_base::EditorElement,
    api: ComponentRef<Editor>,
    source: Rc<SourceAt>,
    problems: impl Fn() -> Vec<nsh_base::EditorDiagnostic> + 'static,
) -> nsh_base::EditorElement {
    let editor = asks(wb, editor, api).diagnostics(problems);
    lists(wb, hovers(wb, editor, source.clone()), api, source, false)
}

/// The menu over what is selected, with Ask AI About Selection.
fn asks(
    wb: &crate::workbench::Workbench,
    editor: nsh_base::EditorElement,
    api: ComponentRef<Editor>,
) -> nsh_base::EditorElement {
    let wb = wb.clone();
    editor.on_context_menu(move |event: &nsh_base::editor::EditorContextMenuEvent| {
        crate::agents::selection_menu(&wb, api, point(event.x, event.y))
    })
}

/// The explanation box, asked for the code `source` finds at the pointer.
fn hovers(
    wb: &crate::workbench::Workbench,
    editor: nsh_base::EditorElement,
    source: Rc<SourceAt>,
) -> nsh_base::EditorElement {
    let (wb, end) = (wb.clone(), wb.language.hover.clone());
    editor
        .on_hover(move |event: &nsh_base::EditorHoverEvent| {
            super::hover::hovered(&wb, source(Some(event.position.line)), event)
        })
        .on_hover_end(move || end.ended())
}

/// Turns on completion in the Console's input, as today's app had it there
/// (`providers.rs`, `console: true`): the same list, documentation and
/// signature hint as in scripts, for the one-cell document `source` gives;
/// no hover box, squiggles or right-click menu.
pub fn complete_console(
    wb: &crate::workbench::Workbench,
    editor: nsh_base::EditorElement,
    api: ComponentRef<Editor>,
    source: impl Fn() -> Option<Source> + 'static,
) -> nsh_base::EditorElement {
    lists(wb, editor, api, Rc::new(move |_| source()), true)
}

/// The completion list and the signature hint, answered for `source`
/// (`console`: the Console's input).
fn lists(
    wb: &crate::workbench::Workbench,
    editor: nsh_base::EditorElement,
    api: ComponentRef<Editor>,
    source: Rc<SourceAt>,
    console: bool,
) -> nsh_base::EditorElement {
    let lang = wb.language.clone();
    let (req_wb, req_lang, req_source) = (wb.clone(), lang.clone(), source.clone());
    let accept_lang = lang.clone();
    let accept_wb = wb.clone();
    let (sig_wb, sig_source) = (wb.clone(), source.clone());
    let blurred = wb.language.signature.clone();
    // This editor's hint goes with it (a tab or file switched, a pane
    // closed, the Console's input made again).
    let owner = super::signature::next_owner();
    let gone = wb.language.signature.clone();
    cleanup(move || gone.editor_gone(owner));
    editor
        .on_selection_change(move |at: &Vec<nsh_base::EditorSelection>| {
            super::signature::follow(&sig_wb, api, owner, untracked(|| sig_source(None)), at)
        })
        // An editor that loses the focus takes its signature hint with it
        // (a cell run with Shift-Return moves on to the next).
        .on_blur(move || blurred.editor_gone(owner))
        .completion(true)
        .completion_trigger_characters(
            TRIGGERS
                .iter()
                .map(|t| SharedString::from(*t))
                .collect::<Vec<_>>(),
        )
        .on_completion_request(move |request: &EditorCompletionRequest| {
            request_completions(&req_wb, &req_lang, api, &*req_source, request.clone())
        })
        .on_completion_accept(move |event: &EditorCompletionAcceptEvent| {
            // A template over several lines (`for`, `if`, `while`, `fun`)
            // opens the minimized Console, whose one line can't show it.
            let lines = event
                .item
                .insert_text
                .as_deref()
                .is_some_and(|text| text.contains('\n'));
            if console && lines && untracked(|| accept_wb.layout.console_folded()) {
                accept_wb.layout.reveal(crate::layout::Panel::Console);
            }
            let Some(shown) = accept_lang.shown(&event.item) else {
                return;
            };
            let Some(accept) = shown.accept else {
                return;
            };
            // The caret goes inside what was inserted (`mean(|)`); a
            // template's first blank is selected already (no `accept`).
            let back = accept.text[accept.cursor..].encode_utf16().count();
            if let Some(api) = api.api::<EditorApi>() {
                for _ in 0..back {
                    api.run(EditorCommand::MoveLeft);
                }
            }
        })
}

/// Answers one of nsh's requests, or holds it for the typing pause.
fn request_completions(
    wb: &crate::workbench::Workbench,
    lang: &Language,
    api: ComponentRef<Editor>,
    source: &SourceAt,
    request: EditorCompletionRequest,
) {
    tracing::debug!(target: "sandhill::completion", "request {:?} {:?} {:?}", request.id, request.trigger, request.query);
    let Some(source) = source(None) else {
        tracing::debug!(target: "sandhill::completion", "no source");
        return;
    };
    if source.language != "r" && source.language != "python" {
        return;
    }
    let text = source.text().to_string();
    let byte = match source.start {
        // nsh's offset counts the editor's text: the cell's.
        None => utf16_byte(&text, request.offset),
        Some(_) => source.byte(request.position),
    };
    let line_start = text[..byte].rfind('\n').map_or(0, |n| n + 1);
    let line = &text[line_start..byte];
    let tab = std::mem::take(&mut lang.inner.borrow_mut().tab);
    let typed = {
        let mut inner = lang.inner.borrow_mut();
        inner.typed += 1;
        inner.typed
    };
    lang.newest.store(typed, Ordering::Relaxed);
    match request.trigger {
        EditorCompletionTrigger::Typing | EditorCompletionTrigger::Character => {
            let last = line
                .chars()
                .next_back()
                .map(String::from)
                .unwrap_or_default();
            let before = &line[..line.len() - last.len()];
            if !items::trigger(before, &last) {
                return;
            }
            if request.trigger == EditorCompletionTrigger::Typing && items::pauses(before, &last) {
                // The first two letters: the list after a pause in typing.
                // The request is left unanswered, so nsh's session for it is
                // ended: the next letter asks again (a third letter opens
                // the list at once), and the pause shows the list only if
                // nothing was typed since (not after `x <- `).
                let lang = lang.clone();
                let asked = api.api::<EditorApi>().map(|api| api.value());
                spawn(async move {
                    timer(Duration::ZERO).await;
                    if let Some(api) = api.api::<EditorApi>()
                        && lang.inner.borrow().typed == typed
                    {
                        api.hide_completions();
                    }
                    timer(TYPING_PAUSE).await;
                    if lang.inner.borrow().typed == typed
                        && let Some(api) = api.api::<EditorApi>()
                        && Some(api.value()) == asked
                    {
                        api.show_completions();
                    }
                });
                return;
            }
        }
        EditorCompletionTrigger::Invoked => {}
    }
    let (wb, lang) = (wb.clone(), lang.clone());
    spawn(async move {
        let shown = fetch(&lang, &wb, &source, byte, tab, typed).await;
        tracing::debug!(target: "sandhill::completion", "{} items for {}", shown.len(), request.id);
        let Some(api) = api.api::<EditorApi>() else {
            return;
        };
        let list: Vec<EditorCompletionItem> = shown
            .iter()
            .enumerate()
            .map(|(i, s)| list_item(s, i))
            .collect();
        {
            let mut inner = lang.inner.borrow_mut();
            inner.shown = list
                .iter()
                .zip(shown)
                .map(|(l, s)| {
                    (
                        (
                            l.label.to_string(),
                            l.sort_text.as_deref().unwrap_or("").to_string(),
                        ),
                        s,
                    )
                })
                .collect();
        }
        lang.docs.new_items();
        api.present_completions(request.id, list, None);
    });
}

/// Tab in an R or Python editor: the list at once after a name, a `$` or
/// the like (with files, and its documentation shown at once), else an
/// indent.
pub fn tab(lang: &Language, api: &EditorApi) {
    let text = api.value();
    let at = api.selections();
    let Some(sel) = at.last() else {
        api.run(EditorCommand::Indent);
        return;
    };
    if sel.anchor != sel.head {
        api.run(EditorCommand::Indent);
        return;
    }
    let byte = position_byte(
        &text,
        lsp_types::Position::new(sel.head.line, sel.head.column),
    );
    let before = text[..byte].chars().next_back();
    if before.is_some_and(|c| c.is_alphanumeric() || "_.$@:(,[/\"'".contains(c)) {
        lang.tab_asked();
        api.show_completions();
    } else {
        api.run(EditorCommand::Indent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lsp_types::{InsertReplaceEdit, InsertTextFormat, Range};
    use nsh_engine::EngineConfig;
    use nsh_testing::Headless;

    #[test]
    fn the_call_around_the_caret_is_found() {
        assert_eq!(open_call("library("), Some(("library".into(), true)));
        assert_eq!(open_call("x <- mean(a, "), Some(("mean".into(), false)));
        assert_eq!(open_call("stats::sd(c(1, 2), "), Some(("sd".into(), false)));
        assert_eq!(open_call("f(\"(\", "), Some(("f".into(), false)));
        assert_eq!(open_call("x[1"), None);
        assert_eq!(open_call("y <- 2"), None);
    }

    /// The shrunk inputs the property test found: a name typed in quotes,
    /// and a space before the bracket, which R allows.
    #[test]
    fn packages_are_offered_in_quotes_and_after_a_space() {
        assert!(offers_packages("library(\""));
        assert!(offers_packages("library('DES"));
        assert!(offers_packages("library (DES"));
        assert!(offers_packages("  require \t( \"lim"));
        assert!(!offers_packages("library(\"DESeq2\""));
        assert!(!offers_packages("library(\"DESeq2\", \""));
        assert!(!offers_packages("library(DESeq2)"));
        assert!(!offers_packages("print (\"TP53"));
    }

    #[test]
    fn packages_become_module_items_over_the_word() {
        let token = Range::new(
            lsp_types::Position::new(0, 8),
            lsp_types::Position::new(0, 10),
        );
        let item = package_item(
            sandhill_proto::Package {
                name: "DESeq2".into(),
                title: "Differential gene expression".into(),
                ..serde_json::from_value(json!({"name": "", "version": "1.0"})).unwrap()
            },
            token,
        );
        assert_eq!(item.label, "DESeq2");
        assert_eq!(item.kind, Some(CompletionItemKind::MODULE));
        assert_eq!(item.detail.as_deref(), Some("Differential gene expression"));
        assert!(
            matches!(item.text_edit, Some(CompletionTextEdit::Edit(ref e)) if e.range == token && e.new_text == "DESeq2")
        );
    }

    #[test]
    fn utf16_offsets_become_bytes() {
        assert_eq!(utf16_byte("aé😀b", 2), 3);
        assert_eq!(utf16_byte("aé😀b", 4), 7);
        assert_eq!(utf16_byte("ab", 9), 2);
    }

    proptest::proptest! {
        /// UTF-16 offsets turn into byte offsets on character boundaries,
        /// and back (`utf16_byte`; `docs/design/property-tests-plan.md`,
        /// section 3.6): every character boundary's UTF-16 offset gives that
        /// boundary back; an offset inside a character of two units, or past
        /// the end, gives the next boundary; and later offsets never give
        /// earlier bytes.
        #[test]
        fn utf16_offsets_and_bytes_turn_into_each_other(
            chars in proptest::collection::vec(
                proptest::prop_oneof![
                    proptest::sample::select(vec!['T', 'P', '5', '3', '(', '\n']),
                    proptest::sample::select(vec!['é', 'µ', '→', '\u{301}', '😀', '🧬']),
                ],
                0..16,
            ),
            units in 0..40u32,
        ) {
            let text: String = chars.into_iter().collect();
            for (byte, _) in text.char_indices().chain([(text.len(), ' ')]) {
                let offset = text[..byte].encode_utf16().count() as u32;
                proptest::prop_assert_eq!(utf16_byte(&text, offset), byte);
            }
            let at = utf16_byte(&text, units);
            proptest::prop_assert!(text.is_char_boundary(at));
            let before = text[..at].encode_utf16().count() as u32;
            proptest::prop_assert!(before >= units.min(text.encode_utf16().count() as u32));
            if at > 0 {
                let previous = text.floor_char_boundary(at - 1);
                proptest::prop_assert!((text[..previous].encode_utf16().count() as u32) < units);
            }
            proptest::prop_assert!(utf16_byte(&text, units + 1) >= at);
        }
    }

    #[derive(Clone, PartialEq, Props)]
    struct CompletionFixture {
        before: String,
        language: String,
        item: Value,
        delay_ms: u32,
    }

    #[component]
    fn Fixture(props: CompletionFixture) -> impl IntoElement {
        let api = component_ref::<Editor>();
        let value = signal(props.before.clone());
        view()
            .child(
                view().test_id("fixture-editor").child(
                    nsh_base::editor::editor()
                        .default_value(props.before)
                        .component_ref(&api)
                        .h(px(300.0))
                        .auto_close(true)
                        .completion(true)
                        .completion_trigger_characters(vec![SharedString::from("(")])
                        .on_change(move |change: &nsh_base::editor::EditorChange| {
                            value.set(change.value.to_string())
                        })
                        .on_completion_request(move |request: &EditorCompletionRequest| {
                            let mut item = serde_json::from_value(props.item.clone()).unwrap();
                            let source = Source {
                                start: None,
                                project: "/fixture".into(),
                                path: "/fixture/script".into(),
                                language: props.language.clone(),
                                script: true,
                                cells: vec![(0, api.api::<EditorApi>().unwrap().value())],
                                cell: 0,
                                lsp_session: None,
                                kernel_session: None,
                                revision: 0,
                            };
                            let text = source.text();
                            let cursor = utf16_byte(text, request.offset);
                            let token = Range::new(
                                component_position(
                                    text,
                                    items::word_start(text, cursor, props.language == "r"),
                                ),
                                component_position(text, cursor),
                            );
                            assert!(items::map_completion(
                                &mut item,
                                &source.document(),
                                0,
                                token.end,
                                token,
                            ));
                            let accept = items::finish(&mut item, text, props.language == "python");
                            let shown = Shown {
                                item,
                                accept,
                                source,
                            };
                            let id = request.id;
                            let delay = Duration::from_millis(props.delay_ms.into());
                            spawn(async move {
                                timer(delay).await;
                                api.api::<EditorApi>().unwrap().present_completions(
                                    id,
                                    vec![list_item(&shown, 0)],
                                    None,
                                );
                            });
                        }),
                ),
            )
            .child(text(move || format!("Buffer: {:?}", value.get())))
    }

    fn start_fixture(fixture: CompletionFixture) -> Headless {
        let mut config = EngineConfig::new(nsh_testing::windowed_root_with::<Fixture>(move || {
            fixture.clone()
        }));
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.clock = nsh_core::time::Clock::manual(std::time::SystemTime::UNIX_EPOCH);
        let mut app = Headless::start(config).unwrap();
        app.wait_for("id:fixture-editor").unwrap();
        app.type_text("id:fixture-editor", "").unwrap();
        app.press_key("mod+right").unwrap();
        app
    }

    #[test]
    fn ark_function_completion_replaces_letters_typed_after_the_list_opens() {
        // Ark's ordinary function items supply a snippet and no textEdit.
        let mut app = start_fixture(CompletionFixture {
            before: "li".into(),
            language: "r".into(),
            item: json!({"label": "library", "insertText": "library($0)", "insertTextFormat": InsertTextFormat::SNIPPET}),
            delay_ms: 0,
        });
        app.type_text("id:fixture-editor", "b").unwrap();
        app.wait_for("text:library").unwrap();
        app.type_text("id:fixture-editor", "r").unwrap();
        app.press_key("enter").unwrap();
        app.wait_for(r#"text:Buffer: "library()""#).unwrap();
    }

    #[test]
    fn ark_package_completion_replaces_the_whole_prefix_inside_library() {
        let delay = Duration::from_secs(1);
        let mut app = start_fixture(CompletionFixture {
            before: "library".into(),
            language: "r".into(),
            item: json!({"label": "tidyverse", "kind": CompletionItemKind::MODULE}),
            delay_ms: 1000,
        });
        app.type_text("id:fixture-editor", "(t").unwrap();
        app.run_for(delay).unwrap();
        app.wait_for("text:tidyverse").unwrap();
        app.type_text("id:fixture-editor", "idyv").unwrap();
        app.press_key("enter").unwrap();
        app.wait_for(r#"text:Buffer: "library(tidyverse)""#)
            .unwrap();
    }

    #[test]
    fn python_completion_respects_the_server_replacement_after_typing() {
        let mut app = start_fixture(CompletionFixture {
            before: "\"😀\"; pri".into(),
            language: "python".into(),
            item: json!(CompletionItem {
                label: "print".into(),
                kind: Some(CompletionItemKind::FUNCTION),
                text_edit: Some(CompletionTextEdit::InsertAndReplace(InsertReplaceEdit {
                    insert: Range::new(
                        lsp_types::Position::new(0, 6),
                        lsp_types::Position::new(0, 10),
                    ),
                    replace: Range::new(
                        lsp_types::Position::new(0, 6),
                        lsp_types::Position::new(0, 10),
                    ),
                    new_text: "print".into(),
                })),
                ..Default::default()
            }),
            delay_ms: 0,
        });
        app.type_text("id:fixture-editor", "n").unwrap();
        app.wait_for("text:print").unwrap();
        app.type_text("id:fixture-editor", "t").unwrap();
        app.press_key("enter").unwrap();
        app.wait_for(r#"text:Buffer: "\"😀\"; print()""#).unwrap();
    }

    // Completion blanks (2026-12-04, `docs/design/completion-blanks-plan.md`).

    /// Ark's items for R: the `for` template and its keyword, a variable
    /// and a function.
    fn ark_items() -> Vec<Value> {
        vec![
            json!({"label": "for", "kind": CompletionItemKind::KEYWORD, "sortText": "1", "insertText": "for"}),
            json!({"label": "for", "kind": CompletionItemKind::SNIPPET, "sortText": "2",
                "insertText": "for (${1:variable} in ${2:vector}) {\n\t${0}\n}",
                "insertTextFormat": InsertTextFormat::SNIPPET}),
            json!({"label": "genes", "kind": CompletionItemKind::VARIABLE, "sortText": "3"}),
            json!({"label": "rownames", "kind": CompletionItemKind::FUNCTION, "sortText": "4",
                "insertText": "rownames($0)", "insertTextFormat": InsertTextFormat::SNIPPET}),
        ]
    }

    #[derive(Clone, PartialEq, Props)]
    struct WalkFixture {
        before: String,
        /// The text is the app's (`value`), as the Console's is.
        controlled: bool,
    }

    /// An R editor answered with [`ark_items`], the walk's keys taken as
    /// the project window takes them, Tab and ⌘↵ bound as `keys.rs` and
    /// `run.rs` bind them (after the editor's own, at the focus), and its
    /// state written out.
    #[component]
    fn Walker(props: WalkFixture) -> impl IntoElement {
        let hint = super::super::signature::SignatureHint::default();
        provide_context(super::super::blanks::walk_keys(hint.clone()));
        let api = component_ref::<Editor>();
        let value = signal(props.before.clone());
        let selected = signal(String::new());
        let ran = signal(0u32);
        let focuses = signal(0u32);
        let lang = Language::default();
        effect(move || {
            if focuses.get() == 0 {
                return;
            }
            let options = KeyOptions {
                when: nsh_core::keymap::When::Always,
                ..Default::default()
            };
            let tab_lang = lang.clone();
            on_key_with("tab", options, move |_| {
                if let Some(api) = api.api::<EditorApi>() {
                    tab(&tab_lang, &api);
                }
            });
            on_key_with("mod+enter", options, move |_| {
                if let Some(api) = api.api::<EditorApi>()
                    && !super::super::blanks::select_untouched(&api)
                {
                    api.end_snippet();
                    ran.update(|n| *n += 1);
                }
            });
        });
        let shown_hint = hint.shown;
        let mut editor = nsh_base::editor::editor()
            .component_ref(&api)
            .language(Some(SharedString::from("r")))
            .h(px(300.0))
            .auto_close(true)
            .completion(true)
            .completion_trigger_characters(vec![SharedString::from("(")])
            .on_focus(move || {
                spawn(async move {
                    timer(Duration::ZERO).await;
                    focuses.update(|n| *n += 1);
                });
            })
            .on_change(move |change: &nsh_base::editor::EditorChange| {
                value.set(change.value.to_string())
            })
            .on_selection_change(move |_: &Vec<nsh_base::EditorSelection>| {
                if let Some(api) = api.api::<EditorApi>() {
                    selected.set(api.selected_text());
                }
            })
            .on_completion_request(move |request: &EditorCompletionRequest| {
                let editor = api.api::<EditorApi>().unwrap();
                let text = editor.value();
                let cursor = utf16_byte(&text, request.offset);
                let start = items::word_start(&text, cursor, true);
                let token = Range::new(
                    component_position(&text, start),
                    component_position(&text, cursor),
                );
                let source = Source {
                    start: None,
                    project: "/fixture".into(),
                    path: "/fixture/script.R".into(),
                    language: "r".into(),
                    script: true,
                    cells: vec![(0, text.clone())],
                    cell: 0,
                    lsp_session: None,
                    kernel_session: None,
                    revision: 0,
                };
                let found: Vec<CompletionItem> = ark_items()
                    .into_iter()
                    .filter_map(|item| {
                        let mut item: CompletionItem = serde_json::from_value(item).unwrap();
                        items::map_completion(&mut item, &source.document(), 0, token.end, token)
                            .then_some(item)
                    })
                    .collect();
                let list: Vec<EditorCompletionItem> =
                    items::rank(found, &text, cursor, start, false, false)
                        .into_iter()
                        .enumerate()
                        .map(|(at, mut item)| {
                            let accept = items::finish(&mut item, &text, false);
                            let shown = Shown {
                                item,
                                accept,
                                source: source.clone(),
                            };
                            list_item(&shown, at)
                        })
                        .collect();
                editor.present_completions(request.id, list, None);
            });
        editor = if props.controlled {
            editor.value(move || Some(SharedString::from(value.get())))
        } else {
            editor.default_value(props.before.clone())
        };
        view()
            .child(view().test_id("walk-editor").child(editor))
            .child(text(move || format!("Buffer: {:?}", value.get())))
            .child(text(move || format!("Selected: {:?}", selected.get())))
            .child(text(move || {
                value.get();
                selected.get();
                let blanks = api
                    .api::<EditorApi>()
                    .and_then(|api| api.snippet_walk_tracked())
                    .map_or(0, |walk| walk.blanks.len());
                format!("Blanks: {blanks}")
            }))
            .child(text(move || format!("Ran: {}", ran.get())))
            .child(text(move || {
                format!("Hint: {}", shown_hint.with(Option::is_some))
            }))
            .child(
                view()
                    .test_id("show-hint")
                    .w(px(20.0))
                    .h(px(20.0))
                    .on_press(move || {
                        let hint = super::super::signature::Hint {
                            label: "f(x)".into(),
                            params: std::iter::once(2..3).collect(),
                            active: Some(0),
                        };
                        shown_hint.set(Some((hint, Bounds::default())));
                    }),
            )
    }

    fn start_walker(before: &str, controlled: bool) -> Headless {
        let fixture = WalkFixture {
            before: before.into(),
            controlled,
        };
        let mut config = EngineConfig::new(nsh_testing::windowed_root_with::<Walker>(move || {
            fixture.clone()
        }));
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.clock = nsh_core::time::Clock::manual(std::time::SystemTime::UNIX_EPOCH);
        let mut app = Headless::start(config).unwrap();
        app.wait_for("id:walk-editor").unwrap();
        app.type_text("id:walk-editor", "").unwrap();
        app.press_key("mod+down").unwrap();
        app
    }

    /// Types `fo` and accepts the top item, the `for` template.
    fn accept_for(app: &mut Headless) {
        app.type_text("id:walk-editor", "fo").unwrap();
        app.wait_for("text:for").unwrap();
        app.press_key("enter").unwrap();
        app.wait_for(r#"text:Selected: "variable""#).unwrap();
    }

    #[test]
    fn a_template_is_walked_blank_by_blank() {
        for controlled in [false, true] {
            let mut app = start_walker("", controlled);
            accept_for(&mut app);
            app.wait_for(r#"text:Buffer: "for (variable in vector) {\n  \n}""#)
                .unwrap();
            app.wait_for("text:Blanks: 2").unwrap();
            // Typing replaces the blank; with the list open, Tab keeps what
            // was typed and goes on (Q604 A).
            app.type_text("id:walk-editor", "gene").unwrap();
            app.wait_for("text:genes").unwrap();
            app.press_key("tab").unwrap();
            app.wait_for(r#"text:Selected: "vector""#).unwrap();
            app.wait_for(r#"text:Buffer: "for (gene in vector) {\n  \n}""#)
                .unwrap();
            // Shift+Tab goes back, Tab on again.
            app.press_key("shift+tab").unwrap();
            app.wait_for(r#"text:Selected: "gene""#).unwrap();
            app.press_key("tab").unwrap();
            app.wait_for(r#"text:Selected: "vector""#).unwrap();
            // Return takes a suggestion, and the walk goes on.
            app.type_text("id:walk-editor", "rown").unwrap();
            app.wait_for("text:rownames").unwrap();
            app.press_key("enter").unwrap();
            app.wait_for(r#"text:Buffer: "for (gene in rownames()) {\n  \n}""#)
                .unwrap();
            app.wait_for("text:Blanks: 2").unwrap();
            // The last Tab puts the caret in the body and ends the walk.
            app.press_key("tab").unwrap();
            app.wait_for("text:Blanks: 0").unwrap();
            app.wait_for(r#"text:Selected: """#).unwrap();
            // Then Tab is an ordinary Tab again.
            app.press_key("tab").unwrap();
            app.wait_for(r#"text:Buffer: "for (gene in rownames()) {\n    \n}""#)
                .unwrap();
        }
    }

    #[test]
    fn one_escape_stops_the_walk_and_closes_the_hint() {
        let mut app = start_walker("", false);
        accept_for(&mut app);
        // An open list takes the first Escape; the walk goes on.
        app.type_text("id:walk-editor", "gene").unwrap();
        app.wait_for("text:genes").unwrap();
        app.press_key("escape").unwrap();
        app.wait_for_gone("text:genes", Duration::from_secs(2))
            .unwrap();
        app.wait_for("text:Blanks: 2").unwrap();
        app.press("id:show-hint").unwrap();
        app.wait_for("text:Hint: true").unwrap();
        app.type_text("id:walk-editor", "").unwrap();
        app.press_key("escape").unwrap();
        app.wait_for("text:Hint: false").unwrap();
        app.wait_for("text:Blanks: 0").unwrap();
        // The blanks stay as written.
        app.wait_for(r#"text:Buffer: "for (gene in vector) {\n  \n}""#)
            .unwrap();
    }

    #[test]
    fn escape_on_a_selected_blank_leaves_a_caret_at_its_end() {
        let mut app = start_walker("", false);
        accept_for(&mut app);
        // `variable` is selected; Escape ends the walk, and a run after it
        // can't take the bare name.
        app.press_key("escape").unwrap();
        app.wait_for("text:Blanks: 0").unwrap();
        app.wait_for(r#"text:Selected: """#).unwrap();
        app.type_text("id:walk-editor", "s").unwrap();
        app.wait_for(r#"text:Buffer: "for (variables in vector) {\n  \n}""#)
            .unwrap();
    }

    #[test]
    fn an_untouched_blank_never_runs() {
        let mut app = start_walker("", false);
        accept_for(&mut app);
        app.type_text("id:walk-editor", "gene").unwrap();
        app.press_key("escape").unwrap();
        // `vector` is untouched: ⌘↵ selects it and runs nothing.
        app.press_key("mod+enter").unwrap();
        app.wait_for(r#"text:Selected: "vector""#).unwrap();
        app.wait_for("text:Ran: 0").unwrap();
        app.type_text("id:walk-editor", "genes").unwrap();
        app.press_key("escape").unwrap();
        app.press_key("mod+enter").unwrap();
        app.wait_for("text:Ran: 1").unwrap();
    }

    #[test]
    fn the_walk_ends_when_the_caret_leaves_the_template() {
        let mut app = start_walker("x <- 1\n", false);
        accept_for(&mut app);
        app.wait_for("text:Blanks: 2").unwrap();
        // Within the template, it goes on.
        app.press_key("right").unwrap();
        app.wait_for("text:Blanks: 2").unwrap();
        app.press_key("mod+up").unwrap();
        app.wait_for("text:Blanks: 0").unwrap();
        // Tab is an ordinary Tab there.
        app.press_key("tab").unwrap();
        app.wait_for(r#"text:Buffer: "  x <- 1\nfor (variable in vector) {\n  \n}""#)
            .unwrap();
    }

    mod packages {
        use super::*;
        use proptest::prelude::*;

        const PACKAGES: [&str; 5] = ["DESeq2", "dplyr", "edgeR", "limma", "Seurat"];

        /// A line up to the caret inside `library(` or its kin: any code
        /// before it on the line, any spacing, and a package name typed so
        /// far, perhaps in quotes.
        fn inside_library() -> impl Strategy<Value = (String, String, &'static str)> {
            (
                prop::sample::select(vec![
                    "",
                    "  ",
                    "\t",
                    "x <- 1; ",
                    "suppressPackageStartupMessages(",
                    "if (TRUE) ",
                ]),
                prop::sample::select(LIBRARY.to_vec()),
                " {0,2}",
                " {0,2}",
                prop::sample::select(vec!["", "\"", "'"]),
                prop::sample::select(PACKAGES.to_vec()),
                any::<prop::sample::Index>(),
            )
                .prop_map(|(lead, call, before, after, quote, package, typed)| {
                    let typed = &package[..typed.index(package.len() + 1)];
                    (
                        format!("{lead}{call}{before}({after}{quote}{typed}"),
                        package.to_string(),
                        quote,
                    )
                })
        }

        fn listed(package: &str, typed_from: usize, line: &str) -> CompletionItem {
            let token = lsp_types::Range::new(
                component_position(line, typed_from),
                component_position(line, line.len()),
            );
            package_item(
                sandhill_proto::Package {
                    name: package.into(),
                    title: String::new(),
                    ..serde_json::from_value(json!({"name": "", "version": "1.0"})).unwrap()
                },
                token,
            )
        }

        proptest! {
            /// After `library(` in R, with any spacing or a half-typed name,
            /// the list offers packages (5c436e1e), the one being typed
            /// among them.
            #[test]
            fn packages_are_offered_after_library((line, package, _) in inside_library()) {
                prop_assert!(offers_packages(&line), "{line:?}");
                let start = items::word_start(&line, line.len(), true);
                let found = PACKAGES.iter().map(|p| listed(p, start, &line)).collect();
                let ranked = items::rank(found, &line, line.len(), start, true, true);
                prop_assert!(
                    ranked.iter().any(|item| item.label == package),
                    "{package} not offered after {line:?}"
                );
            }

            /// Not after its first argument, nor once it is closed.
            #[test]
            fn packages_are_not_offered_past_the_first_argument(
                (line, _, quote) in inside_library(),
                past in prop::sample::select(vec![", ", ", quietly = ", ")", ") "]),
            ) {
                // The name typed so far, its quotes closed.
                let line = format!("{line}{quote}{past}");
                prop_assert!(!offers_packages(&line), "{line:?}");
            }
        }
    }
}
