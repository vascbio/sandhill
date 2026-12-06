//! How a Quarto document's chunks are found
//! (`docs/design/property-tests-plan.md`, section 3.6;
//! `crates/daemon/src/qmd.rs` `parse_chunks`, which the app uses too). Kept
//! in its own file, and blind to how ids are made: other work changes
//! `qmd.rs`, chunk ids and their fixture.

use proptest::prelude::*;
use sandhill_daemon::qmd::{Chunk, parse_chunks};

/// A chunk as written: its language, how its label is given, and its code.
#[derive(Debug, Clone)]
struct Written {
    language: &'static str,
    label: Option<(String, Labelled)>,
    options: bool,
    code: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
enum Labelled {
    /// ```` ```{r TP53} ````
    Header,
    /// ```` ```{r, label="TP53"} ````
    Argument,
    /// `#| label: TP53` as the code's first line.
    Pipe,
}

/// One part of a document: prose (lines that are no fence), or a chunk.
#[derive(Debug, Clone)]
enum Part {
    Prose(Vec<String>),
    Chunk(Written),
}

fn prose_line() -> impl Strategy<Value = String> {
    prop_oneof![
        Just(String::new()),
        Just("# TP53 expression".to_string()),
        Just("Results for GAPDH and ACTB, `inline` code.".to_string()),
        Just("    indented, not a fence".to_string()),
        Just("Grüße, µ and 🧬".to_string()),
        "[a-zA-Z0-9 ,.()]{0,30}",
    ]
}

fn code_line() -> impl Strategy<Value = String> {
    prop_oneof![
        Just(String::new()),
        Just("summary(TP53_counts)".to_string()),
        Just("x <- c(\"GAPDH\", \"ACTB\")".to_string()),
        Just("# a comment ``` inside".to_string()),
        Just("print('é 😀')".to_string()),
        "[a-z0-9_ <-]{0,20}",
    ]
}

fn written() -> impl Strategy<Value = Written> {
    (
        prop::sample::select(vec!["r", "python", "R", "bash"]),
        prop::option::of((
            "[A-Za-z][A-Za-z0-9_-]{0,8}",
            prop::sample::select(vec![Labelled::Header, Labelled::Argument, Labelled::Pipe]),
        )),
        any::<bool>(),
        prop::collection::vec(code_line(), 0..4),
    )
        .prop_map(|(language, label, options, code)| Written {
            language,
            label,
            options,
            code,
        })
}

fn part() -> impl Strategy<Value = Part> {
    prop_oneof![
        prop::collection::vec(prose_line(), 1..3).prop_map(Part::Prose),
        written().prop_map(Part::Chunk),
    ]
}

/// The document's lines, and each chunk's code as its lines.
fn lines(parts: &[Part]) -> Vec<String> {
    let mut lines = Vec::new();
    for part in parts {
        match part {
            Part::Prose(prose) => lines.extend(prose.iter().cloned()),
            Part::Chunk(chunk) => {
                let options = if chunk.options { ", echo=FALSE" } else { "" };
                let header = match &chunk.label {
                    Some((label, Labelled::Header)) => format!(" {label}{options}"),
                    Some((label, Labelled::Argument)) => {
                        format!(", label=\"{label}\"{options}")
                    }
                    _ => options.to_string(),
                };
                lines.push(format!("```{{{}{header}}}", chunk.language));
                if let Some((label, Labelled::Pipe)) = &chunk.label {
                    lines.push(format!("#| label: {label}"));
                }
                lines.extend(chunk.code.iter().cloned());
                lines.push("```".to_string());
            }
        }
    }
    lines
}

/// The code a chunk holds, as written.
fn code_of(chunk: &Written) -> String {
    let mut code = Vec::new();
    if let Some((label, Labelled::Pipe)) = &chunk.label {
        code.push(format!("#| label: {label}"));
    }
    code.extend(chunk.code.iter().cloned());
    code.join("\n")
}

fn document(parts: &[Part], ending: &str, final_break: bool) -> String {
    let mut text = lines(parts).join(ending);
    if final_break {
        text.push_str(ending);
    }
    text
}

fn ids_and_code(chunks: &[Chunk]) -> Vec<(String, String)> {
    chunks
        .iter()
        .map(|c| (c.cell_id.clone(), c.code.clone()))
        .collect()
}

proptest! {
    /// A chunk's offsets are in order, on character boundaries, and its
    /// code is the text between them; chunks follow one another.
    #[test]
    fn a_chunks_offsets_are_in_order_and_its_code_is_the_text_between(
        parts in prop::collection::vec(part(), 0..6),
        crlf in any::<bool>(),
        final_break in any::<bool>(),
        unclosed in any::<bool>(),
    ) {
        let ending = if crlf { "\r\n" } else { "\n" };
        let mut text = document(&parts, ending, final_break);
        if unclosed {
            if !final_break && !text.is_empty() {
                text.push_str(ending);
            }
            // A last chunk left open while it is being written.
            text.push_str("```{r}\nmean(ACTB_counts)");
        }
        let chunks = parse_chunks(&text);
        let mut last_end = 0;
        for chunk in &chunks {
            prop_assert!(last_end <= chunk.from);
            prop_assert!(chunk.from <= chunk.code_from && chunk.code_from <= chunk.code_to);
            prop_assert!(chunk.code_to <= chunk.to && chunk.to <= text.len());
            for at in [chunk.from, chunk.code_from, chunk.code_to, chunk.to] {
                prop_assert!(text.is_char_boundary(at));
            }
            prop_assert_eq!(&chunk.code, &text[chunk.code_from..chunk.code_to]);
            prop_assert!(chunk.open_line < chunk.close_line || !chunk.closed);
            last_end = chunk.to;
        }
        prop_assert_eq!(chunks.last().is_some_and(|c| !c.closed), unclosed);
    }

    /// Chunks written into a document are found again with the same
    /// language, label and code, whatever prose lies around them.
    #[test]
    fn chunks_written_are_found_again(
        parts in prop::collection::vec(part(), 0..6),
        final_break in any::<bool>(),
    ) {
        let text = document(&parts, "\n", final_break);
        let written: Vec<&Written> = parts
            .iter()
            .filter_map(|p| match p {
                Part::Chunk(c) => Some(c),
                Part::Prose(_) => None,
            })
            .collect();
        let found = parse_chunks(&text);
        prop_assert_eq!(found.len(), written.len());
        for (chunk, written) in found.iter().zip(written) {
            prop_assert_eq!(&chunk.language, &written.language.to_lowercase());
            prop_assert_eq!(&chunk.label, &written.label.as_ref().map(|(l, _)| l.clone()));
            prop_assert_eq!(&chunk.code, &code_of(written));
            prop_assert!(chunk.closed);
        }
    }

    /// A document with Windows line endings (CRLF) has the same chunks:
    /// the same languages, labels, ids, lines and code (its line breaks
    /// being the document's own).
    #[test]
    fn windows_line_endings_give_the_same_chunks(
        parts in prop::collection::vec(part(), 0..6),
        final_break in any::<bool>(),
    ) {
        let unix = parse_chunks(&document(&parts, "\n", final_break));
        let windows = parse_chunks(&document(&parts, "\r\n", final_break));
        prop_assert_eq!(unix.len(), windows.len());
        for (u, w) in unix.iter().zip(&windows) {
            prop_assert_eq!(&u.language, &w.language);
            prop_assert_eq!(&u.label, &w.label);
            prop_assert_eq!(&u.cell_id, &w.cell_id);
            prop_assert_eq!((u.open_line, u.close_line, u.closed), (w.open_line, w.close_line, w.closed));
            prop_assert_eq!(&u.code, &w.code.replace("\r\n", "\n"));
        }
    }

    /// Typing outside chunks changes no chunk's id or code: prose added or
    /// removed between chunks, or before and after them.
    #[test]
    fn typing_outside_chunks_changes_no_chunk(
        parts in prop::collection::vec(part(), 0..6),
        typed in prop::collection::vec((any::<prop::sample::Index>(), prose_line()), 1..4),
        removed in any::<bool>(),
    ) {
        let before = parse_chunks(&document(&parts, "\n", true));
        let mut edited = parts.clone();
        for (at, line) in typed {
            let at = at.index(edited.len() + 1);
            edited.insert(at, Part::Prose(vec![line]));
        }
        if removed {
            edited.retain(|p| matches!(p, Part::Chunk(_)));
        }
        let after = parse_chunks(&document(&edited, "\n", true));
        prop_assert_eq!(ids_and_code(&after), ids_and_code(&before));
    }
}
