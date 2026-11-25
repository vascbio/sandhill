//! The explanation box (hover): what the language server says of the name
//! under the pointer, once the pointer has rested 3 s on the name's own
//! letters (never the blank past a line's end), covering that name only;
//! leaving the name (or the box) closes it (Juanjose, 2026-11-16;
//! `app/src/editor/language/providers.rs`'s `HoverProvider`).

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use lsp_types::{Hover, HoverContents, MarkedString};
use nsh_base::EditorHoverEvent;
use nsh_core::prelude::*;
use serde_json::json;

use super::Source;
use super::doc::position_byte;

/// How long the pointer rests on a name before its box shows.
const HOVER_PAUSE: Duration = Duration::from_secs(3);

/// The window's explanation box.
#[derive(Clone)]
pub struct HoverBox {
    /// What it shows (Markdown) and the name's box in the window.
    pub shown: Signal<Option<(String, Bounds<Points>)>>,
    /// The pointer is over the box itself.
    pub inside: Signal<bool>,
    generation: Rc<Cell<u64>>,
}

impl Default for HoverBox {
    fn default() -> Self {
        HoverBox {
            shown: signal(None),
            inside: signal(false),
            generation: Rc::default(),
        }
    }
}

impl HoverBox {
    /// The pointer left the name: the box closes unless it went into it.
    pub fn ended(&self) {
        self.generation.set(self.generation.get() + 1);
        let this = self.clone();
        spawn(async move {
            timer(Duration::from_millis(150)).await;
            if !this.inside.get_untracked() {
                this.shown.set(None);
            }
        });
    }

    pub fn close(&self) {
        self.generation.set(self.generation.get() + 1);
        self.inside.set(false);
        self.shown.set(None);
    }
}

/// ty's hover: the signature fenced as Python, `---`, then the docstring
/// as written. The docstring made Markdown, as completion documentation
/// is; `None` for anything else.
fn hover_docstring(value: &str) -> Option<String> {
    let close = value.strip_prefix("```")?.find("\n```\n")? + 3;
    let (code, rest) = value.split_at(close + 5);
    let docstring = rest.strip_prefix("---\n")?;
    Some(format!(
        "{code}\n{}",
        crate::editor::doc_text::docstring_markdown(docstring)
    ))
}

/// A hover's contents as Markdown.
fn markdown(hover: Hover) -> Option<String> {
    let marked = |m: MarkedString| match m {
        MarkedString::String(s) => s,
        MarkedString::LanguageString(l) => format!("```{}\n{}\n```", l.language, l.value),
    };
    let text = match hover.contents {
        HoverContents::Markup(content) => hover_docstring(&content.value).unwrap_or(content.value),
        HoverContents::Scalar(m) => marked(m),
        HoverContents::Array(all) => all.into_iter().map(marked).collect::<Vec<_>>().join("\n\n"),
    };
    (!text.trim().is_empty()).then_some(text)
}

/// The pointer rests on a character of an editor whose text is `source`'s:
/// after the pause, the box for the name there.
pub fn hovered(wb: &crate::workbench::Workbench, source: Option<Source>, event: &EditorHoverEvent) {
    let hover = wb.language.hover.clone();
    hover.generation.set(hover.generation.get() + 1);
    let generation = hover.generation.get();
    // nsh reports the next character at once rather than ending the hover:
    // a box shown for another name (or for none) closes now, unless the
    // pointer went into it (Juanjose, 2026-11-16: leaving the name closes it).
    if !hover.inside.get_untracked()
        && hover
            .shown
            .with_untracked(|s| s.as_ref().is_some_and(|(_, at)| *at != event.page_bounds))
    {
        hover.shown.set(None);
    }
    let Some(source) = source else {
        return;
    };
    if !event.diagnostics.is_empty() {
        // A problem's own message, at once (today's diagnostic bubble).
        let text = event
            .diagnostics
            .iter()
            .map(|d| d.message.to_string())
            .collect::<Vec<_>>()
            .join("\n\n");
        hover.shown.set(Some((text, event.page_bounds)));
        return;
    }
    let text = source
        .cells
        .iter()
        .find(|(c, _)| *c == source.cell)
        .map(|(_, t)| t.clone())
        .unwrap_or_default();
    // The name's own letters only: not blanks or punctuation, and not the
    // room past the end of a line.
    let (start, end) = (
        position_byte(
            &text,
            lsp_types::Position::new(event.range.start.line, event.range.start.column),
        ),
        position_byte(
            &text,
            lsp_types::Position::new(event.range.end.line, event.range.end.column),
        ),
    );
    let word = &text[start.min(text.len())..end.min(text.len())];
    let name = !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '.')
        && event.page_bounds.contains(&event.page_position);
    if !name {
        return;
    }
    let byte = position_byte(
        &text,
        lsp_types::Position::new(event.position.line, event.position.column),
    );
    let bounds = event.page_bounds;
    let wb = wb.clone();
    spawn(async move {
        timer(HOVER_PAUSE).await;
        if hover.generation.get() != generation {
            return;
        }
        let Some(daemon) = wb.daemon() else {
            return;
        };
        let Some(transport) = wb.language.transport(&wb, &daemon) else {
            return;
        };
        let document = source.document();
        let Some(position) = document.position(source.cell, byte) else {
            return;
        };
        let project = source.project.clone();
        let job = crate::daemon::runtime().spawn(async move {
            transport
                .request(
                    project,
                    document,
                    "textDocument/hover",
                    json!({"position": position}),
                )
                .await
        });
        let Ok(Ok(value)) = job.await else {
            return;
        };
        let Some(text) = serde_json::from_value::<Option<Hover>>(value)
            .ok()
            .flatten()
            .and_then(markdown)
        else {
            return;
        };
        if hover.generation.get() == generation {
            hover.shown.set(Some((text, bounds)));
        }
    });
}
