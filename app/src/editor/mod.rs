//! The code editor of scripts and notebook cells: nsh's `Editor` with
//! Sandhill's colouring (tree-sitter, Xcode's colours), completion with its
//! documentation, hover, find, the outline, diffs and history. A port of
//! `app/src/editor/`.

pub mod bio_text;
pub mod checks;
pub mod colour;
pub mod diff;
pub mod doc_text;
pub mod edit_menu;
pub mod find;
pub mod history;
pub mod jump;
pub mod keys;
pub mod language;
pub mod outline;
pub mod page_scroll;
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
    /// Bioinformatics and workflow text, coloured by `bio_text` instead.
    bio: Option<String>,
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
                bio: bio_text::colours(language).then(|| language.to_string()),
                ..Work::default()
            })),
        };
        colouring.edited(text);
        colouring
    }

    /// The text is now `text`: colour it again.
    pub fn edited(&self, text: &str) {
        let mut work = self.inner.borrow_mut();
        if let Some(language) = work.bio.clone() {
            // Bounded (the first 256 KB), so at once.
            drop(work);
            self.decorations
                .set(decorations(&bio_text::pieces(text, &language)));
            return;
        }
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

/// Finds the headings of a text: the line of each, from 0, and its level, 1
/// for `#`.
pub type Headings = fn(&str) -> Vec<(u32, usize)>;

/// What a page of text and code adds to its editor's colouring.
pub struct Marks {
    /// Decorations after the colours (the Quarto page's chunk colour).
    pub extra: Memo<Vec<EditorDecoration>>,
    /// Its headings, drawn larger (`look::page_heading`).
    pub headings: Headings,
}

/// A heading's size, over its whole line. Its end is the next line's start,
/// so that a letter typed at the heading's end is in it at once, before the
/// text is coloured again.
fn heading_mark(line: u32, level: usize) -> EditorDecoration {
    let mut mark = EditorDecoration::default();
    mark.range = EditorRange::new(
        EditorPosition::new(line, 0),
        EditorPosition::new(line + 1, 0),
    );
    mark.font_size = Some(px(look::page_heading(level)));
    mark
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

/// `text` coloured as `language`, all at once: for short code that has no
/// [`Colouring`] of its own (the Console's input and its past runs), so it
/// is coloured as the editor colours code, not by nsh's built-in
/// highlighter (left out of the app with syntect).
pub fn colour_now(language: &str, text: &str) -> Vec<EditorDecoration> {
    let coloured = Colourer::new(language)
        .map(|mut c| decorations(&c.update(text)))
        .unwrap_or_default();
    italic_as_chosen(coloured)
}

/// `decorations` with General's "Italic in syntax highlighting" (live):
/// off, the italic ones are left out (Juanjose, 2026-11-29). Read in an
/// editor's `decorations` closure, so an open editor follows a change at
/// once, not at its next edit.
pub fn italic_as_chosen(decorations: Vec<EditorDecoration>) -> Vec<EditorDecoration> {
    if look::code_italic() {
        return decorations;
    }
    decorations
        .into_iter()
        .filter(|d| d.class.as_deref() != Some(ITALIC))
        .collect()
}

/// The class of [`decorations`]' italic pieces.
const ITALIC: &str = "italic";

/// The editor's decorations for coloured pieces: each piece's colour and
/// weight, then, after them all, `italic` over its italic pieces. Apart and
/// last, so leaving them out ([`italic_as_chosen`]) changes the list over
/// those pieces alone: nsh's editor draws a line again when the decorations
/// over its spans change, not when a class changes in place.
pub fn decorations(pieces: &[Piece]) -> Vec<EditorDecoration> {
    let decoration = |p: &Piece, class: SharedString| {
        let mut d = EditorDecoration::default();
        d.range = EditorRange::new(
            EditorPosition::new(p.line, p.start),
            EditorPosition::new(p.line, p.end),
        );
        d.class = Some(class);
        d
    };
    let coloured = pieces.iter().filter_map(|p| {
        let look = Look {
            italic: false,
            ..p.look
        };
        (look != Look::default()).then(|| decoration(p, class(look)))
    });
    let italic = pieces
        .iter()
        .filter(|p| p.look.italic)
        .map(|p| decoration(p, SharedString::from(ITALIC)));
    coloured.chain(italic).collect()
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
    if look.italic && look::code_italic() {
        s = s.italic();
    }
    s
}

/// Today's folds of `text` as nsh's editor takes them: the start line stays,
/// the lines after it up to the one before where the fold stops hide.
fn folds_of(text: &str, language: &str) -> Vec<nsh_base::EditorFoldRange> {
    outline::fold_ranges(text, language)
        .into_iter()
        .filter(|(start, end)| end.saturating_sub(1) > *start)
        .map(|(start, end)| nsh_base::EditorFoldRange::new(start as u32, (end - 1) as u32))
        .collect()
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
    code_editor_with(language, text, None, changed)
}

/// [`code_editor`] with the `marks` of a page (the Quarto page's).
pub fn code_editor_with(
    language: &str,
    text: &str,
    marks: Option<Marks>,
    changed: impl Fn(&str) + 'static,
) -> CodeEditor {
    let (extra, headings) = marks.map(|m| (m.extra, m.headings)).unzip();
    let colouring = Colouring::new(language, text);
    let decorations = colouring.decorations;
    // The headings of the text last asked about: chunks lit or changed ask
    // again for the same one.
    let found = headings.map(|find| RefCell::new((text.to_string(), find(text))));
    let edits = colouring.clone();
    // Today's fold rules for R, Python and Markdown; others fold by indent.
    let fold_language = match language.to_ascii_lowercase().as_str() {
        "r" => Some("r"),
        "python" | "py" => Some("python"),
        "markdown" | "md" => Some("markdown"),
        _ => None,
    };
    let folds = signal(fold_language.map(|l| folds_of(text, l)));
    let api = component_ref::<nsh_base::Editor>();
    let element = nsh_base::editor()
        .component_ref(&api)
        .default_value(Some(SharedString::from(text.to_string())))
        .language(Some(SharedString::from(language.to_string())))
        .highlighting(false)
        .decorations(move || {
            let mut all = italic_as_chosen(decorations.get());
            all.extend(language::blanks::marks(api));
            // Of the text as it is now: these make lines taller, and the
            // colours of a long text come a moment after it.
            if let Some((find, found)) = headings.zip(found.as_ref()) {
                let mut found = found.borrow_mut();
                if let Some(editor) = api.api::<nsh_base::EditorApi>() {
                    let now = editor.value();
                    if now != found.0 {
                        let headings = find(&now);
                        *found = (now, headings);
                    }
                }
                let headings = found.1.iter();
                all.extend(headings.map(|(line, level)| heading_mark(*line, *level)));
            }
            if let Some(extra) = extra {
                all.extend(extra.get());
            }
            all
        })
        .font_family(|| Some(look::mono_family()))
        .font_size(move || px(look::code()))
        .line_height(move || px(look::code_line()))
        .fold_ranges(move || folds.get())
        .on_change(move |change: &nsh_base::editor::EditorChange| {
            let text = &change.value;
            edits.edited(text);
            if let Some(l) = fold_language
                && text.len() <= SYNC_BYTES
            {
                folds.set(Some(folds_of(text, l)));
            }
            changed(text);
        });
    CodeEditor {
        element,
        colouring,
        api,
    }
}

#[cfg(test)]
mod colour_now_tests {
    #[test]
    fn short_code_is_coloured_without_nsh_highlighting() {
        assert!(!super::colour_now("r", "x <- mean(c(1, 2))").is_empty());
        assert!(!super::colour_now("python", "import os\nprint(1)").is_empty());
        assert!(super::colour_now("no-such-language", "x").is_empty());
    }
}
