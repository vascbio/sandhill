//! The code of a Quarto page at its caret: which chunk a line is in, what
//! ⌘↵ runs there (Q600 A: the statement at the caret, or the selection,
//! its result under the chunk), and Insert Chunk
//! (`docs/design/done/quarto-page-plan.md`, phase 2).

use std::cell::OnceCell;
use std::ops::RangeInclusive;
use std::rc::Rc;

use nsh_base::editor::EditorEdit;
use nsh_base::{EditorApi, EditorCommand, EditorPosition, EditorRange, EditorSelection};
use nsh_core::prelude::*;
use sandhill_daemon::qmd;
use sandhill_proto::ChunkPart;

use super::pictures::{self, Picture};
use super::{Page, chunks, endings, shape};
use crate::editor::language::{self, code_language, doc::position_byte};
use crate::editor::run::statement_lines;
use crate::workbench::{ChunkLines, Workbench};

/// The page's text as its editor holds it, and the chunks in it.
pub struct Parsed {
    pub text: String,
    pub chunks: Vec<qmd::Chunk>,
    pictures: OnceCell<Rc<Vec<Picture>>>,
}

impl Parsed {
    /// The pictures written in its text, found when first asked for.
    pub(super) fn pictures(&self) -> &Rc<Vec<Picture>> {
        let find = || Rc::new(pictures::find(&self.text));
        self.pictures.get_or_init(find)
    }

    /// The chunk whose code `line` (from 0) is a line of; none on its
    /// fences, in the text around it or in the YAML header.
    pub fn code_at(&self, line: u32) -> Option<&qmd::Chunk> {
        let after = |chunk: &&qmd::Chunk| line >= first_line(chunk);
        let chunk = self.chunks.iter().rev().find(after)?;
        code_lines(chunk).contains(&line).then_some(chunk)
    }
}

/// The line of a chunk's first line of code, from 0.
pub fn first_line(chunk: &qmd::Chunk) -> u32 {
    chunk.open_line as u32
}

/// A chunk's lines of code, from 0 (none for an empty chunk).
fn code_lines(chunk: &qmd::Chunk) -> RangeInclusive<u32> {
    let last = chunk.close_line as u32 - 1;
    match chunk.closed {
        true => first_line(chunk)..=last.saturating_sub(1),
        false => first_line(chunk)..=last,
    }
}

impl Page {
    /// `text` (as the editor holds it) and its chunks, read once for each
    /// text: a key typed asks several times.
    pub(crate) fn parsed(&self, text: &str) -> Rc<Parsed> {
        let mut last = self.inner.parsed.borrow_mut();
        if let Some(last) = last.as_ref().filter(|last| last.text == text) {
            return last.clone();
        }
        let parsed = Rc::new(Parsed {
            text: text.to_string(),
            chunks: qmd::parse_chunks(text),
            pictures: OnceCell::new(),
        });
        *last = Some(parsed.clone());
        parsed
    }

    /// The page's text now, and its chunks.
    pub(crate) fn now(&self, wb: &Workbench) -> Rc<Parsed> {
        self.parsed(&endings::shown(&super::text(wb)))
    }
}

/// The language, code and caret's byte in it, when the caret is alone in a
/// chunk of R or Python in the page's editor `api`.
pub fn caret_code(wb: &Workbench, api: &EditorApi) -> Option<(&'static str, String, usize)> {
    let at = api.selections().last().copied()?;
    if at.anchor != at.head {
        return None;
    }
    let parsed = wb.page.parsed(&api.value());
    let chunk = parsed.code_at(at.head.line)?;
    let line = at.head.line - first_line(chunk);
    let byte = position_byte(&chunk.code, lsp_types::Position::new(line, at.head.column));
    Some((code_language(&chunk.language)?, chunk.code.clone(), byte))
}

/// The language of the chunk whose code the caret of `api` is in.
pub fn caret_language(wb: &Workbench, api: &EditorApi) -> Option<&'static str> {
    let line = api.selections().last()?.head.line;
    let parsed = wb.page.parsed(&api.value());
    code_language(&parsed.code_at(line)?.language)
}

/// What ⌘↵ does with the caret in a chunk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statement {
    /// The code to run, and its first and last lines in the chunk's code.
    pub run: Option<(String, (u32, u32))>,
    /// Where on the page the caret goes.
    pub caret: EditorPosition,
}

/// The statement of `chunk` at `line` of the page (its opening fence or a
/// line of its code), and where the caret goes after it: the next statement,
/// or the chunk's last line. After a chunk's last statement that is its end:
/// at the start of its last line the caret would be inside a call written
/// over several lines, whose hint then covers the code (2026-12-23). None in
/// a chunk without code or in another language, whose statements Sandhill
/// doesn't read.
pub fn statement(chunk: &qmd::Chunk, line: u32) -> Option<Statement> {
    let language = code_language(&chunk.language)?;
    let lines = code_lines(chunk);
    if lines.is_empty() {
        return None;
    }
    // On the fence nothing is run, and the caret goes to the first one.
    let Some(line) = line.checked_sub(first_line(chunk)) else {
        let next = statement_lines(&format!("\n{}", chunk.code), language, 0).1;
        return Some(Statement {
            run: None,
            caret: EditorPosition::new(first_line(chunk) + next.saturating_sub(1) as u32, 0),
        });
    };
    let (here, next) = statement_lines(&chunk.code, language, line as usize);
    let mut caret = EditorPosition::new(first_line(chunk) + next as u32, 0);
    let run = here.map(|here| {
        // Without the empty lines at the chunk's end, which a bracket left
        // open takes in.
        let code = chunks::code_of(chunk);
        let lines: Vec<&str> = code.split('\n').collect();
        let to = here.to.min(lines.len() - 1);
        if next <= here.to {
            caret.line = first_line(chunk) + to as u32;
            caret.column = lines[to].encode_utf16().count() as u32;
        }
        let run = lines[here.from..=to].join("\n");
        (run, (here.from as u32, to as u32))
    });
    Some(Statement { run, caret })
}

/// Where the lines `(from, to)` that ⌘↵ ran, of a chunk whose code was
/// `ran` then, stand in its code `now`: None once they were changed
/// themselves.
pub fn lines_now(ran: &str, now: &str, (from, to): (u32, u32)) -> Option<(u32, u32)> {
    let (ran, now): (Vec<&str>, Vec<&str>) = (ran.split('\n').collect(), now.split('\n').collect());
    let same = |pairs: &mut dyn Iterator<Item = (&&str, &&str)>| {
        pairs.take_while(|(ran, now)| ran == now).count()
    };
    let before = same(&mut ran.iter().zip(&now));
    let after = same(&mut ran.iter().rev().zip(now.iter().rev()));
    if (to as usize) < before {
        return Some((from, to));
    }
    let moved = |line: u32| (line as usize + now.len()).checked_sub(ran.len());
    if from as usize + after < ran.len() {
        return None;
    }
    Some((moved(from)? as u32, moved(to)? as u32))
}

/// The part of `parsed` from `start` to `end`, when it is code of one
/// chunk: that chunk, the text, and its first and last lines in the chunk's
/// code. Whole lines selected end at the start of the line after them, the
/// closing fence's too.
fn selected(
    parsed: &Parsed,
    start: EditorPosition,
    end: EditorPosition,
) -> Option<(&qmd::Chunk, String, (u32, u32))> {
    let chunk = parsed.code_at(start.line)?;
    let last = match end.column == 0 && end.line > start.line {
        true => end.line - 1,
        false => end.line,
    };
    if !code_lines(chunk).contains(&last) {
        return None;
    }
    let byte = |at: EditorPosition| {
        position_byte(&parsed.text, lsp_types::Position::new(at.line, at.column))
    };
    let code = parsed.text[byte(start)..byte(end)].to_string();
    // The empty lines after the chunk's code are no part of it.
    let lines = chunks::code_of(chunk).split('\n').count() as u32 - 1;
    let first = first_line(chunk);
    let part = ((start.line - first).min(lines), (last - first).min(lines));
    Some((chunk, code, part))
}

/// ⌘↵ in the page's editor: in a chunk, runs the selection, else the
/// statement at the caret, which moves to the next one; the result goes
/// under the chunk. In the text between chunks it is the editor's own key.
pub fn run_statement(wb: &Workbench, api: &EditorApi) {
    // As in a script: a blank nobody typed into is selected, and nothing
    // runs; otherwise the walk ends and the whole statement does.
    if language::blanks::select_untouched(api) {
        return;
    }
    let Some(selection) = api.selections().last().copied() else {
        return;
    };
    let walking = api.snippet_walk().is_some();
    if walking {
        api.end_snippet();
    }
    wb.page.reread(wb);
    let parsed = wb.page.parsed(&api.value());
    let send = |chunk: &qmd::Chunk, code: String, lines: (u32, u32)| {
        if code.trim().is_empty() {
            return;
        }
        wb.run_lines(ChunkLines {
            code,
            part: ChunkPart {
                lines,
                code: chunks::code_of(chunk),
            },
            document: parsed.text.clone(),
            id: chunk.cell_id.clone(),
        });
    };
    let (start, end) = (
        selection.anchor.min(selection.head),
        selection.anchor.max(selection.head),
    );
    if start != end && !walking {
        match selected(&parsed, start, end) {
            Some((chunk, code, lines)) => send(chunk, code, lines),
            None => wb
                .notice
                .notice("Select code inside one chunk to run it with ⌘↵."),
        }
        return;
    }
    let line = selection.head.line;
    let chunk = parsed.chunks.iter().find(|chunk| {
        let fence = chunk.open_line as u32 - 1;
        line == fence || code_lines(chunk).contains(&line)
    });
    let Some((chunk, found)) = chunk.and_then(|chunk| Some((chunk, statement(chunk, line)?)))
    else {
        api.run(EditorCommand::NewlineBelow);
        return;
    };
    if let Some((code, lines)) = found.run {
        send(chunk, code, lines);
    }
    api.set_selections(vec![EditorSelection::caret(found.caret)]);
    api.reveal_position(found.caret, false);
}

/// The language a new chunk is in: the document's, by its first chunk of R
/// or Python, else by its kernel.
fn document_language(wb: &Workbench, chunks: &[qmd::Chunk]) -> &'static str {
    let named = |name: &str| code_language(name);
    let of_kernel = || {
        let kernel = untracked(|| wb.document_kernel())?;
        wb.kernels.with_untracked(|specs| {
            let spec = specs.iter().find(|spec| spec.name == kernel)?;
            named(&spec.language)
        })
    };
    (chunks.iter().find_map(|chunk| named(&chunk.language)))
        .or_else(of_kernel)
        .unwrap_or("r")
}

/// Insert Chunk (⌥⌘I, and under ⋯): an empty chunk at the caret, which goes
/// into it. One edit, so one ⌘Z takes it back.
pub fn insert_chunk(wb: &Workbench) {
    let Some((api, view)) = wb.find.editor(0) else {
        return;
    };
    let parsed = wb.page.parsed(&api.value());
    let line = api.selections().last().map_or(0, |at| at.head.line);
    let language = document_language(wb, &parsed.chunks);
    let Ok(new) = shape::insertion(&parsed.text, line as usize, language) else {
        wb.notice
            .notice("This chunk has no closing ``` yet. Close it before adding another.");
        return;
    };
    let lines: Vec<&str> = parsed.text.split('\n').collect();
    let start = |line: usize| EditorPosition::new(line as u32, 0);
    let end = |line: usize| {
        let units = lines[line].encode_utf16().count();
        EditorPosition::new(line as u32, units as u32)
    };
    let chunk = new.lines.join("\n");
    let edit = if new.to > new.from {
        EditorEdit::new(EditorRange::new(start(new.from), end(new.to - 1)), chunk)
    } else if new.from < lines.len() {
        let at = start(new.from);
        EditorEdit::new(EditorRange::new(at, at), format!("{chunk}\n"))
    } else {
        let at = end(lines.len() - 1);
        EditorEdit::new(EditorRange::new(at, at), format!("\n{chunk}"))
    };
    api.edit(vec![edit]);
    let caret = start(new.from + new.caret);
    view.focus();
    api.focus();
    api.set_selections(vec![EditorSelection::caret(caret)]);
    api.reveal_position(caret, false);
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn parsed(text: &str) -> Parsed {
        Parsed {
            text: text.into(),
            chunks: qmd::parse_chunks(text),
            pictures: OnceCell::new(),
        }
    }

    const TEXT: &str = "Text.\n\n```{r}\n#| label: qc\n\nx <- c(1,\n  2)\n# then\nsum(x)\n\n```\n\n```{r}\n```\n\n```{bash}\nls\n```\n";

    #[test]
    fn code_is_neither_a_fence_nor_the_text() {
        let page = parsed(TEXT);
        let lines: Vec<u32> = (0..20).filter(|n| page.code_at(*n).is_some()).collect();
        assert_eq!(lines, vec![3, 4, 5, 6, 7, 8, 9, 16]);
        // A chunk never closed has code to the end.
        let open = parsed("```{r}\nx\ny");
        assert!(open.code_at(2).is_some());
        assert!(open.code_at(0).is_none());
        assert!(parsed("```{r}").code_at(0).is_none());
    }

    #[test]
    fn a_statement_runs_and_the_caret_stays_in_the_chunk() {
        let page = parsed(TEXT);
        let chunk = &page.chunks[0];
        let at = EditorPosition::new;
        // On the fence and on a comment nothing runs.
        for line in [2, 3, 4] {
            let next = Statement {
                run: None,
                caret: at(5, 0),
            };
            assert_eq!(statement(chunk, line), Some(next), "line {line}");
        }
        let first = Some(("x <- c(1,\n  2)".to_string(), (2, 3)));
        for line in [5, 6] {
            let found = statement(chunk, line).unwrap();
            assert_eq!((&found.run, found.caret), (&first, at(8, 0)));
        }
        let last = statement(chunk, 8).unwrap();
        assert_eq!(last.run, Some(("sum(x)".to_string(), (5, 5))));
        assert_eq!(last.caret, at(9, 0));
        // After a chunk's last statement: its end.
        let page = parsed("```{r}\nf(x,\n  \"é🧬\")\n```\n");
        for line in [1, 2] {
            assert_eq!(statement(&page.chunks[0], line).unwrap().caret, at(2, 8));
        }
        let page = parsed(TEXT);
        // Without code, or in a language whose statements aren't known.
        assert_eq!(statement(&page.chunks[1], 12), None);
        assert_eq!(statement(&page.chunks[2], 16), None);
    }

    #[test]
    fn a_selection_runs_inside_one_chunk_only() {
        let page = parsed(TEXT);
        let at = EditorPosition::new;
        let run = |a, b| selected(&page, a, b).map(|(_, code, lines)| (code, lines));
        assert_eq!(run(at(8, 0), at(8, 6)), Some(("sum(x)".into(), (5, 5))));
        // Whole lines, to the closing fence's start.
        let whole = run(at(5, 0), at(10, 0));
        assert_eq!(
            whole,
            Some(("x <- c(1,\n  2)\n# then\nsum(x)\n\n".into(), (2, 5)))
        );
        assert_eq!(run(at(8, 0), at(10, 1)), None);
        assert_eq!(run(at(0, 0), at(8, 1)), None);
        assert_eq!(run(at(8, 0), at(16, 1)), None);
    }

    #[test]
    fn the_lines_that_ran_follow_what_is_typed_around_them() {
        let ran = "a\nb\nc\nd";
        assert_eq!(lines_now(ran, ran, (1, 2)), Some((1, 2)));
        assert_eq!(lines_now(ran, "new\na\nb\nc\nd", (1, 2)), Some((2, 3)));
        assert_eq!(lines_now(ran, "a\nb\nc\nd\ne", (1, 2)), Some((1, 2)));
        assert_eq!(lines_now(ran, "c\nd", (2, 2)), Some((0, 0)));
        for now in ["a\nB\nc\nd", "a\nb\n\nc\nd", "a\nb\nd", ""] {
            assert_eq!(lines_now(ran, now, (1, 2)), None, "{now:?}");
        }
    }

    fn document() -> impl Strategy<Value = String> {
        let line = prop::sample::select(vec![
            "```{r}",
            "```{python}",
            "```",
            "Text é",
            "x <- f(1,",
            "  '🧬')",
            "for i in x:",
            "    y",
            "# note",
            "",
        ]);
        prop::collection::vec(line, 0..20).prop_map(|lines| lines.join("\n"))
    }

    proptest! {
        /// The lines named as run are the ones that ran, letter for letter.
        #[test]
        fn lines_named_as_run_are_what_ran(
            ran in prop::collection::vec("[ab]?", 1..7),
            now in prop::collection::vec("[ab]?", 1..7),
            (from, to) in (0u32..7, 0u32..7),
        ) {
            let to = to.min(ran.len() as u32 - 1);
            let from = from.min(to);
            let found = lines_now(&ran.join("\n"), &now.join("\n"), (from, to));
            if let Some((a, b)) = found {
                prop_assert_eq!(
                    &now[a as usize..=b as usize],
                    &ran[from as usize..=to as usize]
                );
            }
            prop_assert!(ran != now || found == Some((from, to)));
        }

        /// ⌘↵ on any line of a chunk runs whole lines of that chunk, named
        /// as they stand in its code, and leaves the caret in the chunk.
        #[test]
        fn a_statement_is_its_lines_of_its_chunk(text in document()) {
            let page = parsed(&text);
            let lines: Vec<&str> = text.split('\n').collect();
            for chunk in &page.chunks {
                for line in code_lines(chunk) {
                    prop_assert_eq!(page.code_at(line), Some(chunk));
                    let found = statement(chunk, line).unwrap();
                    prop_assert!(code_lines(chunk).contains(&found.caret.line));
                    let on = lines[found.caret.line as usize].encode_utf16().count();
                    prop_assert!([0, on].contains(&(found.caret.column as usize)));
                    if let Some((code, (from, to))) = found.run {
                        let (first, code_of) = (first_line(chunk), chunks::code_of(chunk));
                        let on_page = &lines[(first + from) as usize..=(first + to) as usize];
                        prop_assert_eq!(&code, &on_page.join("\n"));
                        let its: Vec<&str> = code_of.split('\n').collect();
                        prop_assert_eq!(&code, &its[from as usize..=to as usize].join("\n"));
                    }
                }
            }
        }
    }
}
