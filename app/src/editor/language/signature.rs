//! The signature hint: after `(` or `,` in a call, the called function's
//! parameters above the caret line, the one being typed in bold
//! (`app/src/editor/language/signature.rs`; the finding of the call and the
//! reading of the answers are its own, unchanged, with their tests).

use std::ops::Range;

use lsp_types::{ParameterLabel, SignatureHelp};
use serde_json::Value;

/// The call around the cursor, from the text before the cursor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallSite {
    /// Byte offset of the call's `(`.
    pub open: usize,
    /// The callee as written: `getKEGG`, `np.mean`, `stats::lm`.
    pub name: String,
    /// Byte offset just after the callee, where the kernel inspects it.
    pub name_end: usize,
    /// The argument the cursor is in, counted from zero.
    pub index: usize,
    /// The argument's name once it reads `name =`.
    pub named: Option<String>,
}

/// Bracketed words that are syntax, not calls.
const KEYWORDS: &[&str] = &[
    "if", "elif", "while", "for", "function", "in", "not", "and", "or", "return", "yield",
    "lambda", "assert", "del", "with", "except", "import", "from", "repeat", "else",
];

/// The innermost call whose parentheses hold the end of `before`. Strings
/// keep their call (`library("gg`); a comment or a bracket has none.
pub fn call_site(before: &str, r: bool) -> Option<CallSite> {
    // (bracket, its byte, commas so far, where the current argument starts)
    let mut stack: Vec<(char, usize, usize, usize)> = Vec::new();
    let mut quote: Option<(char, bool)> = None;
    let mut comment = false;
    let mut chars = before.char_indices().peekable();
    while let Some((at, ch)) = chars.next() {
        if comment {
            comment = ch != '\n';
            continue;
        }
        if let Some((close, triple)) = quote {
            if ch == '\\' {
                chars.next();
            } else if ch == close {
                if !triple {
                    quote = None;
                } else if before[at..].starts_with(&close.to_string().repeat(3)) {
                    chars.next();
                    chars.next();
                    quote = None;
                }
            } else if ch == '\n' && !r && !triple {
                quote = None;
            }
            continue;
        }
        match ch {
            '#' => comment = true,
            '"' | '\'' => {
                let triple = !r && before[at..].starts_with(&ch.to_string().repeat(3));
                if triple {
                    chars.next();
                    chars.next();
                }
                quote = Some((ch, triple));
            }
            '`' if r => quote = Some(('`', false)),
            '(' | '[' | '{' => stack.push((ch, at, 0, at + 1)),
            ')' | ']' | '}' => {
                stack.pop();
            }
            ',' => {
                if let Some(top) = stack.last_mut() {
                    top.2 += 1;
                    top.3 = at + 1;
                }
            }
            _ => {}
        }
    }
    if comment {
        return None;
    }
    let &('(', open, index, start) = stack.last()? else {
        return None;
    };
    let head = before[..open].trim_end_matches([' ', '\t']);
    let callee = |ch: char| {
        ch.is_alphanumeric() || matches!(ch, '_' | '.') || (r && matches!(ch, ':' | '$' | '@'))
    };
    let name_start = head
        .char_indices()
        .rev()
        .take_while(|(_, ch)| callee(*ch))
        .last()
        .map(|(at, _)| at)?;
    let name = &head[name_start..];
    // `def f(` and `class C(` define rather than call.
    let defines = !r
        && head[..name_start]
            .trim_end()
            .rsplit(char::is_whitespace)
            .next()
            .is_some_and(|word| matches!(word, "def" | "class"));
    if defines || name.starts_with(|ch: char| ch.is_ascii_digit()) || KEYWORDS.contains(&name) {
        return None;
    }
    Some(CallSite {
        open,
        name: name.to_string(),
        name_end: head.len(),
        index,
        named: argument_name(&before[start..]),
    })
}

/// `organism = "hsa"` → `organism`; `x == 1` and `f(` → none.
fn argument_name(argument: &str) -> Option<String> {
    let argument = argument.trim_start();
    let end = argument
        .find(|ch: char| !(ch.is_alphanumeric() || matches!(ch, '_' | '.')))
        .unwrap_or(argument.len());
    let rest = argument[end..].trim_start();
    (end > 0 && rest.starts_with('=') && !rest.starts_with("=="))
        .then(|| argument[..end].to_string())
}

/// A signature with its parameters as byte ranges of `label`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hint {
    pub label: String,
    pub params: Vec<Range<usize>>,
    pub active: Option<usize>,
}

impl Hint {
    /// Whether the hint helps: a call with no parameters, or only R's
    /// `...` (`c(...)`), shows none (Juanjose, 2026-11-16).
    fn useful(self) -> Option<Self> {
        self.params
            .iter()
            .any(|range| self.label[range.clone()].trim() != "...")
            .then_some(self)
    }
}

/// `textDocument/signatureHelp`'s answer, if it has a signature.
pub fn from_lsp(value: Value, call: &CallSite) -> Option<Hint> {
    let help = serde_json::from_value::<Option<SignatureHelp>>(value).ok()??;
    let chosen = help.active_signature.unwrap_or(0) as usize;
    let signature = help
        .signatures
        .get(chosen)
        .or(help.signatures.first())?
        .clone();
    let label = signature.label;
    let mut params = Vec::new();
    let mut from = label.find('(').map_or(0, |at| at + 1);
    for parameter in signature.parameters.unwrap_or_default() {
        let range = match parameter.label {
            ParameterLabel::Simple(text) => label[from..]
                .find(&text)
                .map(|at| from + at..from + at + text.len()),
            ParameterLabel::LabelOffsets([start, end]) => {
                let byte = |units: u32| {
                    let mut seen = 0;
                    label
                        .char_indices()
                        .find(|(_, ch)| {
                            let past = seen >= units as usize;
                            seen += ch.len_utf16();
                            past
                        })
                        .map_or(label.len(), |(at, _)| at)
                };
                Some(byte(start)..byte(end))
            }
        };
        if let Some(range) = range.filter(|range| range.start <= range.end) {
            from = range.end;
            params.push(range);
        }
    }
    let server = signature
        .active_parameter
        .or(help.active_parameter)
        .map(|active| active as usize);
    let active = active_parameter(&label, &params, call, server);
    Hint {
        label,
        params,
        active,
    }
    .useful()
}

/// A kernel's `inspect_reply` text: IPython's `Signature:` line, or an R
/// function's `function (…)` header.
pub fn from_inspect(text: &str, call: &CallSite) -> Option<Hint> {
    let text = strip_ansi(text);
    let label = if text.trim_start().starts_with("function") {
        let open = text.find('(')?;
        let close = open + matching(&text[open..])?;
        format!("{}{}", call.name, &text[open..=close])
    } else {
        let mut lines = text.lines();
        let first = lines.find_map(|line| {
            ["Signature:", "Init signature:", "Call signature:"]
                .iter()
                .find_map(|key| line.strip_prefix(key))
        })?;
        // IPython breaks a long signature over lines, one parameter each.
        let mut label = first.trim().to_string();
        let closed = |label: &str| {
            label
                .find('(')
                .is_some_and(|at| matching(&label[at..]).is_some())
        };
        for line in lines {
            if closed(&label) {
                break;
            }
            if !label.is_empty() && !label.ends_with('(') {
                label.push(' ');
            }
            label.push_str(line.trim());
        }
        label.replace(",)", ")").replace(", )", ")")
    };
    let open = label.find('(')?;
    let close = open + matching(&label[open..])?;
    let mut params = Vec::new();
    let mut depth = 0;
    let mut quote = None;
    let mut start = open + 1;
    for (at, ch) in label[open + 1..close]
        .char_indices()
        .map(|(i, c)| (open + 1 + i, c))
    {
        match (quote, ch) {
            (Some(q), _) if ch == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(ch),
            (None, '(' | '[' | '{') => depth += 1,
            (None, ')' | ']' | '}') => depth -= 1,
            (None, ',') if depth == 0 => {
                push_param(&label, start..at, &mut params);
                start = at + 1;
            }
            _ => {}
        }
    }
    push_param(&label, start..close, &mut params);
    let active = active_parameter(&label, &params, call, None);
    Hint {
        label,
        params,
        active,
    }
    .useful()
}

fn push_param(label: &str, range: Range<usize>, params: &mut Vec<Range<usize>>) {
    let text = &label[range.clone()];
    let start = range.start + (text.len() - text.trim_start().len());
    let end = range.end - (text.len() - text.trim_end().len());
    // Python's bare `/` and `*` only mark how the others may be passed.
    if start < end && !matches!(&label[start..end], "/" | "*") {
        params.push(start..end);
    }
}

/// Bytes from an opening `(` to its `)`.
fn matching(text: &str) -> Option<usize> {
    let mut depth = 0;
    for (at, ch) in text.char_indices() {
        match ch {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(at);
                }
            }
            _ => {}
        }
    }
    None
}

fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next();
            for next in chars.by_ref() {
                if ('@'..='~').contains(&next) {
                    break;
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// A named argument picks its parameter; otherwise the server's choice or
/// the position, with extra arguments falling to a trailing `...`/`*args`.
fn active_parameter(
    label: &str,
    params: &[Range<usize>],
    call: &CallSite,
    server: Option<usize>,
) -> Option<usize> {
    if let Some(name) = &call.named
        && let Some(found) = params.iter().position(|range| {
            let text = label[range.clone()].trim_start_matches('*');
            text.strip_prefix(name.as_str()).is_some_and(|rest| {
                !rest.starts_with(|ch: char| ch.is_alphanumeric() || matches!(ch, '_' | '.'))
            })
        })
    {
        return Some(found);
    }
    let index = server.unwrap_or(call.index);
    if index < params.len() {
        return Some(index);
    }
    params
        .iter()
        .rposition(|range| {
            let text = &label[range.clone()];
            text.starts_with("...") || (text.starts_with('*') && !text.starts_with("**"))
        })
        .filter(|_| call.named.is_none())
}

// ---- Following the caret, and the hint --------------------------------

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use crate::look::Floats as _;
use nsh_base::{Editor, EditorApi, EditorSelection};
use nsh_core::prelude::*;
use sandhill_proto::{Call, InspectReply};
use serde_json::json;

use super::Source;
use super::doc::position_byte;
use crate::look::{self, palette};
use crate::workbench::Workbench;

/// The longest a hint is before it wraps.
const MAX_HINT_WIDTH: f32 = 640.0;

/// What a hint was asked for: the document, the cell, the call's `(`, the
/// argument and its name.
type Asked = (String, usize, usize, usize, Option<String>);

/// One window's signature hint.
#[derive(Clone)]
pub struct SignatureHint {
    /// The hint shown, and the caret line's box it sits above.
    pub shown: Signal<Option<(Hint, Bounds<Points>)>>,
    /// What was last asked: the document, the call's `(`, the argument.
    asked: Rc<RefCell<Option<Asked>>>,
    /// The call Escape closed the hint for (the document, the cell, its
    /// `(`): it stays closed there until the caret leaves the call.
    dismissed: Rc<RefCell<Option<(String, usize, usize)>>>,
    /// What the shown hint describes: the editor it was asked from and its
    /// text up to the call's `(`.
    subject: Rc<RefCell<Option<Subject>>>,
}

/// What a shown hint describes.
#[derive(Clone)]
struct Subject {
    /// The editor's place among the editors that follow hints
    /// ([`next_owner`]).
    owner: u64,
    editor: ComponentRef<Editor>,
    /// The editor's text up to and with the call's `(`.
    before: String,
}

/// A number for an editor that follows hints, so its hint goes with it.
pub fn next_owner() -> u64 {
    thread_local! {
        static NEXT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    }
    NEXT.with(|n| {
        n.set(n.get() + 1);
        n.get()
    })
}

impl Default for SignatureHint {
    fn default() -> Self {
        SignatureHint {
            shown: signal(None),
            asked: Rc::default(),
            dismissed: Rc::default(),
            subject: Rc::default(),
        }
    }
}

impl SignatureHint {
    /// Hides the hint without remembering the call (it may come back).
    pub fn hide(&self) {
        self.asked.replace(None);
        self.subject.replace(None);
        self.shown.set(None);
    }

    /// Whether the hint is the Console input's (its document is the
    /// Console's own, `.sandhill/console`).
    pub fn is_consoles(&self) -> bool {
        self.asked
            .borrow()
            .as_ref()
            .is_some_and(|a| a.0.ends_with("/.sandhill/console"))
    }

    /// The hint stands by `line` (in the window) instead: the Console's
    /// prompt line, measured afresh, as the editor's own idea of where it
    /// is lags when the transcript around it scrolls (2026-12-03).
    pub fn move_to(&self, line: Bounds<Points>) {
        let moved = untracked(|| {
            self.shown
                .with(|s| s.as_ref().is_some_and(|(_, at)| *at != line))
        });
        if moved {
            self.shown.update(|s| {
                if let Some((_, at)) = s {
                    *at = line;
                }
            });
        }
    }

    /// The editor numbered `owner` is gone (its tab or file switched, its
    /// pane closed, the Console's input made again): its hint goes.
    pub fn editor_gone(&self, owner: u64) {
        let mine = self
            .subject
            .borrow()
            .as_ref()
            .is_some_and(|s| s.owner == owner);
        if mine {
            self.hide();
        }
    }

    /// Whether the hint is the one asked for cell `cell` of `path`.
    fn is_for(&self, path: &str, cell: usize) -> bool {
        self.asked
            .borrow()
            .as_ref()
            .is_some_and(|a| a.0 == path && a.1 == cell)
    }

    /// The editor of cell `cell` of `path` lost the focus: its hint goes,
    /// as in the old app (`blur_signature`).
    pub fn leave(&self, path: &str, cell: usize) {
        if self.is_for(path, cell) {
            self.hide();
        }
    }

    /// Escape: hides the hint and keeps it closed for this call.
    pub fn dismiss(&self) {
        let asked = self.asked.borrow().clone();
        if let Some((path, cell, open, ..)) = asked {
            self.dismissed.replace(Some((path, cell, open)));
        }
        self.hide();
    }
}

/// The caret moved or the text changed in an editor whose text is
/// `source`'s: after `(` or `,` the call's signature is asked for; moving
/// within the call updates it; leaving the call, `)`, or a selection hides
/// it (`follow_signature`).
pub fn follow(
    wb: &Workbench,
    api: ComponentRef<Editor>,
    owner: u64,
    source: Option<Source>,
    at: &[EditorSelection],
) {
    let hint = wb.language.signature.clone();
    let Some(source) = source else {
        return;
    };
    let r = source.language == "r";
    let Some(mut sel) = at.last().copied() else {
        return;
    };
    let mine = hint
        .asked
        .borrow()
        .as_ref()
        .is_some_and(|a| a.0 == source.path && a.1 == source.cell);
    // The blank a walk has selected keeps the hint, asked at its start
    // (2026-12-04); any other selection hides it.
    if let Some(start) = api
        .api::<EditorApi>()
        .and_then(|api| selected_blank(&api, sel))
    {
        sel = EditorSelection::caret(start);
    }
    if sel.anchor != sel.head {
        if mine {
            hint.hide();
        }
        return;
    }
    // The editor's own text: its change may not have reached the
    // workbench yet.
    let Some(text) = api.api::<EditorApi>().map(|a| a.value()) else {
        return;
    };
    let mut source = source;
    if let Some((_, t)) = source.cells.iter_mut().find(|(c, _)| *c == source.cell) {
        t.clone_from(&text);
    }
    let cursor = position_byte(
        &text,
        lsp_types::Position::new(sel.head.line, sel.head.column),
    );
    let trigger = text[..cursor]
        .chars()
        .rev()
        .find(|c| !c.is_whitespace())
        .is_some_and(|c| matches!(c, '(' | ','));
    let call = call_site(&text[..cursor], r);
    // The call Escape closed the hint for stays closed while the caret is
    // in it; anywhere else, it may show again.
    let (here, dismissed) = hint
        .dismissed
        .borrow()
        .as_ref()
        .map_or((false, false), |d| {
            let here = d.0 == source.path && d.1 == source.cell;
            (here, here && call.as_ref().is_some_and(|c| c.open == d.2))
        });
    if dismissed {
        return;
    }
    if here {
        hint.dismissed.replace(None);
    }
    if !mine && !trigger {
        return;
    }
    let Some(call) = call else {
        if mine {
            hint.hide();
        }
        return;
    };
    let same_call = hint
        .asked
        .borrow()
        .as_ref()
        .is_some_and(|a| a.0 == source.path && a.1 == source.cell && a.2 == call.open);
    if !same_call && !trigger {
        if mine {
            hint.hide();
        }
        return;
    }
    let key = (
        source.path.clone(),
        source.cell,
        call.open,
        call.index,
        call.named.clone(),
    );
    if hint.asked.borrow().as_ref() == Some(&key) {
        return;
    }
    hint.asked.replace(Some(key.clone()));
    let before = text[..call.open + 1].to_string();
    let editor = api;
    let wb = wb.clone();
    spawn(async move {
        let found = ask(&wb, &source, &text, cursor, &call).await;
        if hint.asked.borrow().as_ref() != Some(&key) {
            return;
        }
        let Some(api) = api.api::<EditorApi>() else {
            return;
        };
        // The caret's line, the Console's as a script's: its prompt sits in
        // the transcript, with no edge to keep clear (Juanjose, 2026-12-03).
        let Some(line) = api.caret_bounds().map(|b| b.page_bounds) else {
            return;
        };
        match found {
            Some(found) => {
                hint.subject.replace(Some(Subject {
                    owner,
                    editor,
                    before,
                }));
                hint.shown.set(Some((found, line)));
            }
            // Keep the last answer for this call rather than flicker.
            None if same_call => {}
            None => hint.shown.set(None),
        }
    });
}

/// Where the walk's current blank starts, when `sel` is exactly it.
fn selected_blank(api: &EditorApi, sel: EditorSelection) -> Option<nsh_base::EditorPosition> {
    let walk = api.snippet_walk()?;
    let blank = walk.blanks.iter().find(|blank| blank.current)?;
    blank
        .ranges
        .iter()
        .find(|range| {
            (range.start, range.end) == (sel.anchor, sel.head)
                || (range.start, range.end) == (sel.head, sel.anchor)
        })
        .map(|range| range.start)
}

/// The call's signature: from the language server, else from the
/// kernel's `inspect` (retried while the kernel is busy).
async fn ask(
    wb: &Workbench,
    source: &Source,
    text: &str,
    cursor: usize,
    call: &CallSite,
) -> Option<Hint> {
    let daemon = wb.daemon()?;
    let document = source.document();
    if let (Some(transport), Some(position)) = (
        wb.language.transport(wb, &daemon),
        document.position(source.cell, cursor),
    ) {
        let project = source.project.clone();
        let job = crate::daemon::runtime().spawn(async move {
            transport
                .request(
                    project,
                    document,
                    "textDocument/signatureHelp",
                    json!({"position": position}),
                )
                .await
        });
        if let Ok(Ok(value)) = job.await
            && let Some(hint) = from_lsp(value, call)
        {
            return Some(hint);
        }
    }
    let session = source
        .kernel_session
        .clone()
        .or_else(|| source.lsp_session.clone())?;
    let cursor_pos = text[..call.name_end].chars().count();
    // A kernel is often busy for a moment after a run (Variables asks it
    // what changed): asked again for up to about two seconds.
    for attempt in 0..14 {
        let reply = daemon
            .call::<InspectReply>(Call::Inspect {
                session: session.clone(),
                code: text.to_string(),
                cursor_pos,
            })
            .await;
        match reply {
            Ok(reply) => {
                return reply
                    .found
                    .then(|| reply.data["text/plain"].as_str().map(str::to_string))
                    .flatten()
                    .and_then(|t| from_inspect(&t, call));
            }
            Err(err) if attempt < 13 && format!("{err:#}").contains("kernel_busy") => {
                timer(Duration::from_millis(150)).await;
            }
            Err(_) => return None,
        }
    }
    None
}

/// Whether the hint goes above the caret line `line`: when it fits under
/// the title bar, else below.
fn hint_above(line: Bounds<Points>) -> bool {
    line.origin.y.0 - look::TITLE_AREA - 4.0 > 40.0
}

/// The most rows the completion list shows, and the room its box adds.
const LIST_ROWS: f32 = 10.0;
const LIST_EDGES: f32 = 12.0;

/// Whether the hint waits while its editor's completion list is open
/// (`list_open`), so the two never cover each other: the list opens under
/// the caret line unless its rows (`row` points each) don't fit between
/// the line and the window's bottom (`window_height`), and the hint goes
/// over the line when there is room. It stays only while each has its own
/// side.
fn waits_for_list(line: Bounds<Points>, list_open: bool, window_height: f32, row: f32) -> bool {
    if !list_open {
        return false;
    }
    let room_below = window_height - (line.origin.y.0 + line.size.height.0) - 2.0;
    let list_may_go_above = room_below < LIST_ROWS * row + LIST_EDGES;
    !hint_above(line) || list_may_go_above
}

/// The hint over the caret line: the signature in the code font, a point
/// under the code size (the Text design), the parameter being typed in bold; above the line when it
/// fits under the title bar, else below.
pub fn hint_box(wb: &Workbench) -> AnyElement {
    let shown = wb.language.signature.shown;
    // It goes when what it describes does: its editor, or the text before
    // its call (the Console's input swapped for another session's, a line
    // run, an earlier line recalled), however that changed.
    let watch = wb.language.signature.clone();
    effect(move || {
        if !shown.with(Option::is_some) {
            return;
        }
        let Some(subject) = watch.subject.borrow().clone() else {
            return;
        };
        let still = subject.editor.api::<EditorApi>().is_some_and(|api| {
            let _ = api.text_revision_tracked();
            api.value().starts_with(&subject.before)
        });
        if !still {
            untracked(|| watch.hide());
        }
    });
    // It waits while its editor's completion list could cover it, and
    // comes back when the list closes (as in the old app): the list opens
    // under the line, the hint over it; when either has to go to the other
    // side, they would meet.
    let list_open = {
        let hint = wb.language.signature.clone();
        computed(move || {
            let editor = hint.subject.borrow().as_ref().map(|s| s.editor);
            shown.with(Option::is_some)
                && editor
                    .and_then(|e| e.api::<EditorApi>())
                    .is_some_and(|api| api.completion_open_tracked())
        })
    };
    // The room under the line is this project window's, not the app's
    // first window's (Welcome's, when the app starts on it).
    let layout = wb.layout;
    let visible = move || {
        let Some(line) = shown.with(|s| s.as_ref().map(|(_, b)| *b)) else {
            return false;
        };
        !waits_for_list(
            line,
            list_open.get(),
            layout.window.get().1,
            look::code_line(),
        )
    };
    // Escape closes it, wherever the focus is, and does nothing else: a
    // maximized pane stays maximized. An open completion list takes Escape
    // first.
    let escape = wb.language.signature.clone();
    effect(move || {
        if shown.with(Option::is_some) && !list_open.get() {
            let hint = escape.clone();
            on_key_with(
                "escape",
                KeyOptions {
                    when: nsh_core::keymap::When::Always,
                    ..Default::default()
                },
                move |_| hint.dismiss(),
            );
        }
    });
    when(visible, move || {
        let p = palette();
        let line = move || shown.with(|s| s.as_ref().map(|(_, b)| *b).unwrap_or_default());
        let spans = move || {
            let Some((hint, _)) = shown.get() else {
                return Vec::new();
            };
            let active = hint.active.and_then(|i| hint.params.get(i).cloned());
            let mut out = Vec::new();
            let mut at = 0;
            if let Some(range) = active.filter(|r| r.end <= hint.label.len()) {
                out.push(text(hint.label[..range.start].to_string()).into_element());
                out.push(
                    text(hint.label[range.clone()].to_string())
                        .font_weight(FontWeight::BOLD)
                        .into_element(),
                );
                at = range.end;
            }
            out.push(text(hint.label[at..].to_string()).into_element());
            out
        };
        overlay()
            .anchor_bounds(line)
            .placement(move || {
                if hint_above(line()) {
                    nsh_core::overlay::Placement::Top
                } else {
                    nsh_core::overlay::Placement::Bottom
                }
            })
            .align(nsh_core::overlay::Align::Start)
            .offset(px(4.0))
            .child(
                view()
                    .max_w(px(MAX_HINT_WIDTH))
                    .px(px(8.0))
                    .py(px(4.0))
                    // The floating surface (the shared rules).
                    .on_float()
                    .test_id("signature-hint")
                    .child(
                        text("")
                            .font_family(look::mono_family)
                            .text_size(move || px((look::code() - 1.0).max(look::LEAST_TEXT)))
                            .text_color(p.text)
                            .child(dynamic(spans)),
                    ),
            )
    })
    .into_element()
}

#[cfg(test)]
mod tests {
    use super::{CallSite, call_site, from_inspect, waits_for_list};
    use nsh_core::geometry::{Bounds, Point, Size, px};

    #[test]
    fn the_hint_and_the_list_keep_to_their_own_sides() {
        let line =
            |y: f32| Bounds::new(Point::new(px(100.0), px(y)), Size::new(px(400.0), px(20.0)));
        // No list: the hint shows.
        assert!(!waits_for_list(line(300.0), false, 900.0, 20.0));
        // A script's line high in the window: the list opens under the
        // line, the hint over it; both show.
        assert!(!waits_for_list(line(300.0), true, 900.0, 20.0));
        // The Console's line near the window's bottom: the list opens
        // upward, over the line where the hint goes; the hint waits.
        assert!(waits_for_list(line(820.0), true, 900.0, 20.0));
        // A line just under the title bar: the hint has to go under the
        // line, where the list opens; it waits.
        assert!(waits_for_list(line(60.0), true, 900.0, 20.0));
    }

    fn call(before: &str, r: bool) -> Option<(String, usize, Option<String>)> {
        call_site(before, r).map(|call| (call.name, call.index, call.named))
    }

    #[test]
    fn finds_the_innermost_call_and_argument() {
        assert_eq!(call("getKEGG(", true), Some(("getKEGG".into(), 0, None)));
        assert_eq!(call("getKEGG(org", true), Some(("getKEGG".into(), 0, None)));
        assert_eq!(
            call("f(x, g(1, 2), organism = \"h", true),
            Some(("f".into(), 2, Some("organism".into())))
        );
        assert_eq!(
            call("np.mean(a, axis=", false),
            Some(("np.mean".into(), 1, Some("axis".into())))
        );
        assert_eq!(
            call("stats::lm(y ~ x, ", true),
            Some(("stats::lm".into(), 1, None))
        );
        assert_eq!(call("f(a, \"x, (y\", ", true), Some(("f".into(), 2, None)));
        assert_eq!(
            call("print('''a,\n(''', ", false),
            Some(("print".into(), 1, None))
        );
        assert_eq!(call("f(x == ", true), Some(("f".into(), 0, None)));
        let site = call_site("x <- getKEGG (", true).unwrap();
        assert_eq!(site.open, 13);
        assert_eq!(site.name_end, 12);
    }

    #[test]
    fn closed_calls_brackets_and_syntax_are_not_calls() {
        assert_eq!(call("f(x)", true), None);
        assert_eq!(call("f(x) + g(1)", true), None);
        assert_eq!(call("x[1, ", true), None);
        assert_eq!(call("f([1, ", false), None);
        assert_eq!(call("(a + ", true), None);
        assert_eq!(call("if (x > ", true), None);
        assert_eq!(call("function(x, ", true), None);
        assert_eq!(call("def f(a, ", false), None);
        assert_eq!(
            call("x = undef(a, ", false),
            Some(("undef".into(), 1, None))
        );
        assert_eq!(call("f(x, # note (a, ", true), None);
        assert_eq!(call("f(x, # note\n", true), Some(("f".into(), 1, None)));
        assert_eq!(call("f(x)\ng(", true), Some(("g".into(), 0, None)));
    }

    #[test]
    fn kernel_signatures_mark_the_current_parameter() {
        let site = |index, named: Option<&str>| CallSite {
            open: 0,
            name: "f".into(),
            name_end: 0,
            index,
            named: named.map(str::to_string),
        };
        let text = "\u{1b}[31mSignature:\u{1b}[39m f(alpha, beta=\u{1b}[32m2\u{1b}[39m, *args, gamma=None)\n\u{1b}[31mDocstring:\u{1b}[39m x";
        let hint = from_inspect(text, &site(1, None)).unwrap();
        assert_eq!(hint.label, "f(alpha, beta=2, *args, gamma=None)");
        let param = |hint: &super::Hint| {
            hint.active
                .map(|i| hint.label[hint.params[i].clone()].to_string())
        };
        assert_eq!(param(&hint).as_deref(), Some("beta=2"));
        assert_eq!(
            param(&from_inspect(text, &site(5, None)).unwrap()).as_deref(),
            Some("*args")
        );
        assert_eq!(
            param(&from_inspect(text, &site(0, Some("gamma"))).unwrap()).as_deref(),
            Some("gamma=None")
        );
        // IPython puts a long signature one parameter per line.
        let long = "Signature:\nnp.mean(\n    a,\n    axis=None,\n    *,\n    where=<no value>,\n)\nDocstring: x";
        let hint = from_inspect(long, &site(1, None)).unwrap();
        assert_eq!(hint.label, "np.mean(a, axis=None, *, where=<no value>)");
        assert_eq!(hint.params.len(), 3);
        assert_eq!(param(&hint).as_deref(), Some("axis=None"));
        let r = from_inspect(
            "function (x, trim = 0, na.rm = FALSE, ...) \nNULL",
            &site(1, Some("na.rm")),
        )
        .unwrap();
        assert_eq!(r.label, "f(x, trim = 0, na.rm = FALSE, ...)");
        assert_eq!(param(&r).as_deref(), Some("na.rm = FALSE"));
        // `c(...)` and `f()` say nothing worth showing.
        assert_eq!(from_inspect("function (...) \nNULL", &site(0, None)), None);
        assert_eq!(from_inspect("function () \nNULL", &site(0, None)), None);
        assert_eq!(
            from_inspect("Signature: f()\nDocstring: x", &site(0, None)),
            None
        );
    }

    /// The four copies of `strip_ansi` (this one, the notebook's, the
    /// device menu's and the daemon's) agree on every escape code the app
    /// meets: the colours, styles, erases, cursor moves and private modes R,
    /// IPython and the daemon's log write. They differ only on codes no
    /// caller is known to meet, listed at the end with what each makes of
    /// them (`docs/design/less-code-plan.md`, phase 3).
    #[test]
    fn the_strip_ansi_copies_agree_on_the_codes_the_app_meets() {
        type Strip = fn(&str) -> String;
        let copies: [(&str, Strip); 4] = [
            ("signature", super::strip_ansi),
            ("notebook", crate::notebook::strip_ansi),
            ("device menu", crate::device_menu::strip_ansi),
            ("daemon", sandhill_daemon::mcp::text::strip_ansi),
        ];
        let met = [
            // IPython's tracebacks and prompts.
            ("\u{1b}[0;31mNameError\u{1b}[0m: x", "NameError: x"),
            ("\u{1b}[1;32mIn [1]:\u{1b}[0m", "In [1]:"),
            ("\u{1b}[0;31mSignature:\u{1b}[0m f(a)", "Signature: f(a)"),
            // 256 colours and true colour (rlang, cli, IPython themes).
            ("\u{1b}[38;5;208mwarn\u{1b}[39m", "warn"),
            ("\u{1b}[48;2;255;0;0mred\u{1b}[m", "red"),
            // The daemon's log: dim times, italic field names.
            ("\u{1b}[2mtime\u{1b}[0m ok", "time ok"),
            ("\u{1b}[3mfield\u{1b}[0m\u{1b}[2m=\u{1b}[0m1", "field=1"),
            ("\u{1b}[1m\u{1b}[4mbold\u{1b}[22m\u{1b}[24m", "bold"),
            // Progress written in place: erases and cursor moves.
            ("50%\u{1b}[K\r100%\u{1b}[2K", "50%\r100%"),
            ("\u{1b}[1A\u{1b}[1Gline", "line"),
            ("\u{1b}[H\u{1b}[2Jclear", "clear"),
            ("\u{1b}[?25lworking\u{1b}[?25h", "working"),
            // No codes at all.
            ("Café → ünïcode [1] 2", "Café → ünïcode [1] 2"),
        ];
        for (input, want) in met {
            for (name, strip) in copies {
                assert_eq!(strip(input), want, "{name}: {input:?}");
            }
        }
        // Where they differ: hyperlinks (OSC 8, ended by ESC \ or BEL), a
        // character set choice, CSI codes ending in `~` or `@`, and an
        // escape left at the end. The answers are the signature's, the
        // notebook's, the device menu's and the daemon's.
        let differ = [
            (
                "\u{1b}]8;;https://x.org\u{1b}\\link\u{1b}]8;;\u{1b}\\",
                [
                    "\u{1b}]8;;https://x.org\u{1b}\\link\u{1b}]8;;\u{1b}\\",
                    "]8;;https://x.org\\link]8;;\\",
                    "]8;;https://x.org\\link]8;;\\",
                    "link",
                ],
            ),
            (
                "\u{1b}]8;;https://x.org\u{7}link\u{1b}]8;;\u{7}",
                [
                    "\u{1b}]8;;https://x.org\u{7}link\u{1b}]8;;\u{7}",
                    "]8;;https://x.org\u{7}link]8;;\u{7}",
                    "]8;;https://x.org\u{7}link]8;;\u{7}",
                    "link",
                ],
            ),
            (
                "\u{1b}(Btext",
                ["\u{1b}(Btext", "(Btext", "(Btext", "Btext"],
            ),
            (
                "\u{1b}[200~paste\u{1b}[201~",
                ["paste", "paste", "aste", "paste"],
            ),
            ("\u{1b}[2@ab", ["ab", "ab", "b", "ab"]),
            ("a\u{1b}", ["a\u{1b}", "a", "a", "a"]),
        ];
        for (input, wants) in differ {
            for ((name, strip), want) in copies.into_iter().zip(wants) {
                assert_eq!(strip(input), want, "{name}: {input:?}");
            }
        }
    }
}
