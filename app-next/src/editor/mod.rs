//! The code editor of scripts and notebook cells: nsh's `Editor` with
//! Sandhill's colouring (tree-sitter, Xcode's colours), completion with its
//! documentation, hover, find, the outline, diffs and history. A port of
//! `app/src/editor/`.

pub mod checks;
pub mod colour;
pub mod diff;
pub mod doc_text;
pub mod find;
pub mod language;
pub mod outline;
pub mod popups;
pub mod rainbow;
pub mod run;
pub mod statements;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use nsh_base::{EditorDecoration, EditorPosition, EditorRange};
use nsh_core::element::StyleRefinement;
use nsh_core::prelude::*;

use crate::look;
use colour::{Colourer, Look, Piece};

/// Texts up to this size are coloured at once, on the engine thread, so a
/// cell never shows uncoloured; larger ones off it.
const SYNC_BYTES: usize = 32_768;

/// One editor's colouring: the decorations that colour its text, kept up to
/// date as it is edited.
#[derive(Clone)]
pub struct Colouring {
    pub decorations: Signal<Vec<EditorDecoration>>,
    inner: Rc<RefCell<Work>>,
}

#[derive(Default)]
struct Work {
    colourer: Option<Arc<Mutex<Colourer>>>,
    /// A pass runs off the engine thread.
    busy: bool,
    /// The text to colour once the running pass ends.
    pending: Option<String>,
}

impl Colouring {
    /// Colours `text` as `language` (plain when Sandhill has no grammar
    /// for it).
    pub fn new(language: &str, text: &str) -> Colouring {
        let colouring = Colouring {
            decorations: signal(Vec::new()),
            inner: Rc::new(RefCell::new(Work {
                colourer: Colourer::new(language).map(|c| Arc::new(Mutex::new(c))),
                ..Work::default()
            })),
        };
        colouring.edited(text);
        colouring
    }

    /// The text is now `text`: colour it again.
    pub fn edited(&self, text: &str) {
        let mut work = self.inner.borrow_mut();
        let Some(colourer) = work.colourer.clone() else {
            return;
        };
        if work.busy {
            work.pending = Some(text.to_string());
            return;
        }
        if text.len() <= SYNC_BYTES {
            drop(work);
            let pieces = colourer
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .update(text);
            self.decorations.set(decorations(&pieces));
            return;
        }
        work.busy = true;
        drop(work);
        let text = text.to_string();
        let job = crate::daemon::runtime().spawn_blocking(move || {
            colourer
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .update(&text)
        });
        let this = self.clone();
        spawn(async move {
            if let Ok(pieces) = job.await {
                this.decorations.set(decorations(&pieces));
            }
            let next = {
                let mut work = this.inner.borrow_mut();
                work.busy = false;
                work.pending.take()
            };
            if let Some(text) = next {
                this.edited(&text);
            }
        });
    }
}

/// Each look's classes, made once.
fn class(look: Look) -> SharedString {
    thread_local! {
        static CLASSES: RefCell<HashMap<Look, SharedString>> = RefCell::default();
    }
    CLASSES.with(|c| {
        c.borrow_mut()
            .entry(look)
            .or_insert_with(|| SharedString::from(look.class()))
            .clone()
    })
}

/// The editor's decorations for coloured pieces.
pub fn decorations(pieces: &[Piece]) -> Vec<EditorDecoration> {
    pieces
        .iter()
        .map(|p| {
            let mut d = EditorDecoration::default();
            d.range = EditorRange::new(
                EditorPosition::new(p.line, p.start),
                EditorPosition::new(p.line, p.end),
            );
            d.class = Some(class(p.look));
            d
        })
        .collect()
}

/// Colours code blocks in rendered Markdown (notebook text cells, the
/// completion documentation, the hover popup) as the editor colours code:
/// given to the window's text views with `provide_context`.
pub fn code_highlighter() -> nsh_base::CodeHighlighter {
    nsh_base::CodeHighlighter::new(|code: &nsh_base::text_view::CodeBlock| {
        let Some(language) = code.language.as_deref() else {
            return Vec::new();
        };
        colour::highlight(language, &code.code)
            .into_iter()
            .map(|(range, look)| (range, style(look)))
            .collect()
    })
}

/// A look as a typed style.
fn style(look: Look) -> StyleRefinement {
    let mut s = StyleRefinement::default();
    if let Some(ink) = look.ink {
        let (light, dark) = ink.rgb();
        s = s.text_color(AdaptiveColor::new(
            rgb(light).to_hsla(),
            rgb(dark).to_hsla(),
        ));
    }
    if look.bold {
        s = s.font_weight(FontWeight::BOLD);
    }
    if look.italic {
        s = s.italic();
    }
    s
}

/// A code editor as [`code_editor`] makes it.
pub struct CodeEditor {
    pub element: nsh_base::EditorElement,
    pub colouring: Colouring,
    /// Its methods (selections, completion, search), once it is shown.
    pub api: ComponentRef<nsh_base::Editor>,
}

/// The code editor every script and code cell uses: nsh's `Editor` in the
/// code font and size, coloured by Sandhill, with `text` and `language`;
/// `changed` hears each new text. (Set no other `on_change` or
/// `component_ref` on it: the colouring and the find bar use these.)
pub fn code_editor(language: &str, text: &str, changed: impl Fn(&str) + 'static) -> CodeEditor {
    let colouring = Colouring::new(language, text);
    let decorations = colouring.decorations;
    let edits = colouring.clone();
    let api = component_ref::<nsh_base::Editor>();
    let element = nsh_base::editor()
        .component_ref(&api)
        .default_value(Some(SharedString::from(text.to_string())))
        .language(Some(SharedString::from(language.to_string())))
        .highlighting(false)
        .decorations(move || decorations.get())
        .font_family(Some(SharedString::from(look::MONO_FONT)))
        .font_size(px(look::code()))
        .line_height(px(look::line_height(look::code())))
        .on_change(move |text: &SharedString| {
            edits.edited(text);
            changed(text);
        });
    CodeEditor {
        element,
        colouring,
        api,
    }
}
