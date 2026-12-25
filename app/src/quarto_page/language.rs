//! The language features inside a Quarto page's chunks
//! (`docs/design/done/quarto-page-plan.md`, phase 2): completion, hover, the
//! signature hint and problems, as in today's cells
//! (`crate::editor::language`). The page is one editor, so where the caret
//! or the pointer is says which chunk is meant; the YAML header, the text
//! and the fences have none of them.
//!
//! A language server sees what it sees of the cells: the chunks of its
//! language, one after the other, as one document. A chunk's number there
//! counts the chunks of its own language only, so writing an R chunk leaves
//! a Python document as it is, and its problems where they are.

use std::rc::Rc;

use nsh_base::{Editor, EditorApi, EditorDiagnostic, EditorElement, EditorPosition};
use nsh_core::prelude::*;
use sandhill_daemon::qmd;

use super::code::{self, Parsed};
use crate::editor::language::{Source, Start, code_language, completion, sessions};
use crate::workbench::{Session, Workbench};

const LANGUAGES: [&str; 2] = ["r", "python"];

/// The chunks of `language`, each with its number among the document's
/// cells: apart from the other language's, whose problems are kept beside.
fn cells<'a>(
    chunks: &'a [qmd::Chunk],
    language: &'static str,
) -> impl Iterator<Item = (usize, &'a qmd::Chunk)> {
    let other = usize::from(language != LANGUAGES[0]);
    chunks
        .iter()
        .filter(move |chunk| code_language(&chunk.language) == Some(language))
        .enumerate()
        .map(move |(n, chunk)| (LANGUAGES.len() * n + other, chunk))
}

/// Where a chunk's code starts in the page.
fn start(chunk: &qmd::Chunk) -> Start {
    Start {
        byte: chunk.code_from,
        line: code::first_line(chunk),
    }
}

/// The document of `language` in the page, asked from `chunk`.
fn source(
    wb: &Workbench,
    parsed: &Parsed,
    language: &'static str,
    chunk: Option<&qmd::Chunk>,
) -> Option<Source> {
    let path = wb
        .notebook
        .with_untracked(|nb| nb.as_ref().map(|nb| nb.path.clone()))?;
    let its = |of: &&(usize, &qmd::Chunk)| chunk.is_some_and(|chunk| of.1.from == chunk.from);
    let all: Vec<_> = cells(&parsed.chunks, language).collect();
    let (lsp_session, kernel_session) = sessions(wb, language);
    Some(Source {
        project: wb.project_path()?,
        language: language.into(),
        script: false,
        cell: all.iter().find(its).map_or(0, |(n, _)| *n),
        start: chunk.map(start),
        cells: all.into_iter().map(|(n, c)| (n, c.code.clone())).collect(),
        lsp_session,
        kernel_session,
        revision: wb.language.diagnostics.revision(&path, language),
        path,
    })
}

/// The chunk of R or Python whose code `line` of the page's editor is in
/// (none: its caret's line).
fn source_at(wb: &Workbench, api: ComponentRef<Editor>, line: Option<u32>) -> Option<Source> {
    let api = api.api::<EditorApi>()?;
    let line = match line {
        Some(line) => line,
        None => api.selections().last()?.head.line,
    };
    let parsed = wb.page.parsed(&api.value());
    let chunk = parsed.code_at(line)?;
    source(wb, &parsed, code_language(&chunk.language)?, Some(chunk))
}

/// The same for the check aid's `hover`.
pub fn at_line(wb: &Workbench, line: u32) -> Option<Source> {
    let (api, _) = wb.find.editor(0)?;
    let parsed = wb.page.parsed(&api.value());
    let chunk = parsed.code_at(line)?;
    source(wb, &parsed, code_language(&chunk.language)?, Some(chunk))
}

/// Turns the language features on in the page's editor.
pub(super) fn attach(
    wb: &Workbench,
    editor: EditorElement,
    api: ComponentRef<Editor>,
) -> EditorElement {
    let (source_wb, marks_wb) = (wb.clone(), wb.clone());
    completion::complete_page(
        wb,
        editor,
        api,
        Rc::new(move |line| source_at(&source_wb, api, line)),
        move || problems(&marks_wb),
    )
}

/// The problems of every chunk, where it stands in the page. Tracked: the
/// problems, and the chunks as last read.
fn problems(wb: &Workbench) -> Vec<EditorDiagnostic> {
    wb.page.chunks.with(|_| ());
    let Some(path) = wb
        .notebook
        .with_untracked(|nb| nb.as_ref().map(|nb| nb.path.clone()))
    else {
        return Vec::new();
    };
    // Between a key and the next reading of the chunks, the lines are
    // those of the text as it is.
    let parsed = untracked(|| wb.page.now(wb));
    let marks = &wb.language.diagnostics;
    let mut found = Vec::new();
    for language in LANGUAGES {
        for (cell, chunk) in cells(&parsed.chunks, language) {
            let line = code::first_line(chunk);
            let down = |at: EditorPosition| EditorPosition::new(line + at.line, at.column);
            found.extend(marks.of(&path, cell).into_iter().map(|mut mark| {
                mark.range.start = down(mark.range.start);
                mark.range.end = down(mark.range.end);
                mark
            }));
        }
    }
    found
}

/// Sends each language's document to its server: `now`, or once typing
/// stops when it changed.
fn send(wb: &Workbench, now: bool) {
    let parsed = wb.page.now(wb);
    for language in LANGUAGES {
        let Some(source) = source(wb, &parsed, language, None) else {
            return;
        };
        // A language the page never had has no document.
        if source.cells.is_empty() && source.revision == 0 {
            continue;
        }
        wb.language.diagnostics.edited(wb, source, now);
    }
}

/// The page's text changed.
pub(super) fn edited(wb: &Workbench) {
    wb.language.docs.typing();
    wb.language.hover.close();
    send(wb, false);
}

/// The page shows: its chunks go to their language servers, and again when
/// its kernel starts or changes, which Ark answers from.
pub(super) fn shown(wb: &Workbench) {
    let wb = wb.clone();
    let session = wb.session;
    let ready = computed(move || match session.get() {
        Session::Ready(session) => Some(session),
        _ => None,
    });
    effect(move || {
        ready.with(|_| ());
        let wb = wb.clone();
        spawn(async move {
            timer(std::time::Duration::ZERO).await;
            if wb.page.drawn(&wb) {
                send(&wb, true);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use lsp_types::{CompletionItem, CompletionTextEdit, Range, TextEdit};
    use proptest::prelude::*;

    use super::*;
    use crate::editor::language::completion::{Shown, list_item};
    use crate::editor::language::doc::{component_position, position_byte};
    use crate::editor::language::items::map_completion;

    /// The document of `language` asked from `chunk`, without a workbench.
    fn asked(chunks: &[qmd::Chunk], language: &'static str, chunk: &qmd::Chunk) -> Source {
        let all: Vec<_> = cells(chunks, language).collect();
        let cell = all.iter().find(|(_, c)| c.from == chunk.from).unwrap().0;
        Source {
            project: "/data".into(),
            path: "/data/TP53.qmd".into(),
            language: language.into(),
            script: false,
            cell,
            start: Some(start(chunk)),
            cells: all.into_iter().map(|(n, c)| (n, c.code.clone())).collect(),
            lsp_session: None,
            kernel_session: None,
            revision: 0,
        }
    }

    /// A page with one chunk or more: lines of text, code, and fences that
    /// open and close.
    fn page() -> impl Strategy<Value = String> {
        let line = prop::sample::select(vec![
            "TP53 <- mean(",
            "  x = \"🧬é\", GAPDH",
            "Über 😀 the results",
            "",
            "#| label: top",
            "```{r}",
            "```{python}",
            "```{r}",
            "```",
            "```",
            "---",
        ]);
        let lines = prop::collection::vec(line, 0..24);
        (lines, any::<bool>(), any::<bool>()).prop_map(|(mut lines, python, end)| {
            // The first line opens a block, so there is one.
            lines.insert(0, ["```{r}", "```{python}"][usize::from(python)]);
            lines.join("\n") + if end { "\n" } else { "" }
        })
    }

    proptest! {
        /// What a language server answers for a place in a chunk lands at
        /// that place in the page: an accepted completion changes its own
        /// chunk's code as it would change a cell's, and not a byte around
        /// it.
        #[test]
        fn a_completion_changes_only_its_own_chunk(
            page in page(),
            chunk in any::<prop::sample::Index>(),
            place in (0..80usize, 0..80usize, 0..80usize),
        ) {
            let chunks = qmd::parse_chunks(&page);
            let chunk = &chunks[chunk.index(chunks.len())];
            let language = code_language(&chunk.language).unwrap();
            let source = asked(&chunks, language, chunk);
            let code = &chunk.code;
            let at = |n: usize| code.floor_char_boundary(n.min(code.len()));
            let mut place = [at(place.0), at(place.1), at(place.2)];
            place.sort();
            let [from, caret, to] = place;

            // The caret in the page is the one in the code.
            let there = component_position(&page, chunk.code_from + caret);
            let there = EditorPosition::new(there.line, there.character);
            prop_assert_eq!(source.byte(there), caret);

            // The server's edit around it, to the page and into its text.
            let document = source.document();
            let position = |byte| document.position(source.cell, byte).unwrap();
            let token = Range::new(component_position(code, from), component_position(code, caret));
            let mut item = CompletionItem {
                label: "GAPDH".into(),
                text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                    range: Range::new(position(from), position(to)),
                    new_text: "GAPDH".into(),
                })),
                ..Default::default()
            };
            prop_assert!(map_completion(&mut item, &document, source.cell, position(caret), token));
            let shown = Shown { item, accept: None, source: source.clone() };
            let range = list_item(&shown, 0).range.unwrap();
            let byte = |at: EditorPosition| {
                position_byte(&page, lsp_types::Position::new(at.line, at.column))
            };
            let mut edited = page.clone();
            edited.replace_range(byte(range.start)..byte(range.end), "GAPDH");
            let mut changed = code.clone();
            changed.replace_range(from..to, "GAPDH");
            let around = (&page[..chunk.code_from], &page[chunk.code_from + code.len()..]);
            prop_assert_eq!(edited, format!("{}{changed}{}", around.0, around.1));
        }

        /// Writing a chunk of the other language, or text, leaves a chunk
        /// the number its problems are kept under.
        #[test]
        fn the_other_languages_chunks_leave_a_document_as_it_is(
            page in page(),
            language in prop::sample::select(LANGUAGES.to_vec()),
        ) {
            let chunks = qmd::parse_chunks(&page);
            let own: Vec<_> = chunks
                .iter()
                .filter(|chunk| code_language(&chunk.language) == Some(language))
                .cloned()
                .collect();
            let with = |chunks: &[qmd::Chunk]| -> Vec<_> {
                cells(chunks, language).map(|(n, c)| (n, c.code.clone())).collect()
            };
            prop_assert_eq!(with(&chunks), with(&own));
            let other = LANGUAGES.into_iter().find(|l| *l != language).unwrap();
            let theirs: Vec<_> = cells(&chunks, other).map(|(n, _)| n).collect();
            prop_assert!(with(&chunks).iter().all(|(n, _)| !theirs.contains(n)));
        }
    }
}
