//! What a Quarto page's text is made of, beside its chunks: its outline,
//! where it folds, and where Insert Chunk puts a chunk
//! (`docs/design/done/quarto-page-plan.md`, phase 2). Pure functions of the text
//! as the editor holds it (`endings::shown`); lines count from 0.

use std::collections::HashMap;

use sandhill_daemon::qmd;

use crate::editor::outline;

/// A Markdown heading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    pub line: usize,
    /// 1 for `#`, to 6.
    pub level: usize,
    pub title: String,
}

/// The lines of `text` that are text, with their numbers: not the YAML
/// header's, nor a fenced block's.
pub fn prose(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut blocks = qmd::fenced_blocks(text).into_iter().peekable();
    let header = qmd::front_matter_end(text).unwrap_or(0);
    text.split('\n').enumerate().filter(move |(line, _)| {
        while blocks.next_if(|block| block.close_line <= *line).is_some() {}
        let fenced = blocks.peek().is_some_and(|b| b.open_line <= *line + 1);
        !fenced && *line >= header
    })
}

/// The headings of `text`: not the YAML header's comments, nor lines of
/// code that start with `#`.
pub fn headings(text: &str) -> Vec<Heading> {
    let mut found = Vec::new();
    for (line, source) in prose(text) {
        let rest = source.trim_start_matches(' ');
        let level = rest.bytes().take_while(|b| *b == b'#').count();
        // Four spaces in is code.
        if source.len() - rest.len() > 3
            || !(1..=6).contains(&level)
            || !rest[level..].starts_with([' ', '\t'])
        {
            continue;
        }
        let title = rest[level..].trim();
        // Closing marks (`## QC ##`) aren't the title's.
        let open = title.trim_end_matches('#');
        let title = match open.is_empty() || open.ends_with([' ', '\t']) {
            true => open.trim_end(),
            false => title,
        };
        if !title.is_empty() {
            found.push(Heading {
                line,
                level,
                title: title.to_string(),
            });
        }
    }
    found
}

/// The page's outline: its headings and labelled chunks, down the page.
pub fn outline(text: &str) -> Vec<outline::Entry> {
    let headings = headings(text).into_iter().map(|heading| outline::Entry {
        line: heading.line,
        level: heading.level - 1,
        title: heading.title,
    });
    let chunks = qmd::parse_chunks(text).into_iter().filter_map(|chunk| {
        Some(outline::Entry {
            line: chunk.open_line - 1,
            level: 0,
            title: chunk.label?,
        })
    });
    let mut entries: Vec<_> = headings.chain(chunks).collect();
    entries.sort_by_key(|entry| entry.line);
    entries
}

/// The block that holds both line `end` (from 1) and the one after it, or
/// would hold one written there.
fn across(blocks: &[qmd::Fenced], end: usize) -> Option<&qmd::Fenced> {
    blocks
        .iter()
        .find(|block| block.open_line <= end && (end < block.close_line || !block.closed))
}

/// Where the code of each chunk folds, from its own first line: kept from
/// one reading of the page to the next, so that only a changed chunk's code
/// is read again.
#[derive(Default)]
pub struct CodeFolds(HashMap<(String, String), Vec<(usize, usize)>>);

/// Where `text` folds, as (first, last) lines, the first staying: the YAML
/// header; a heading, to the next one as high; a fenced block; and in a
/// chunk what folds in a script of its language.
pub fn folds(text: &str, chunks: &[qmd::Chunk], known: &mut CodeFolds) -> Vec<(u32, u32)> {
    let last = text.split('\n').count() - 1;
    let mut folds = Vec::new();
    let blocks = qmd::fenced_blocks(text);
    if let Some(end) = qmd::front_matter_end(text).filter(|end| across(&blocks, *end).is_none()) {
        folds.push((0, end - 1));
    }
    let headings = headings(text);
    for (i, heading) in headings.iter().enumerate() {
        let next = headings[i + 1..].iter().find(|h| h.level <= heading.level);
        folds.push((heading.line, next.map_or(last, |next| next.line - 1)));
    }
    folds.extend((blocks.iter()).map(|block| (block.open_line - 1, block.close_line - 1)));
    let mut code = HashMap::new();
    for chunk in chunks {
        let Some(language) = crate::editor::language::code_language(&chunk.language) else {
            continue;
        };
        let key = (language.to_string(), chunk.code.clone());
        let its = (known.0.remove(&key))
            .or_else(|| code.get(&key).cloned())
            .unwrap_or_else(|| outline::fold_ranges(&chunk.code, language));
        // A script's fold stops before the line it names.
        let whole = its.iter().filter(|(from, to)| to - 1 > *from);
        folds.extend(whole.map(|(from, to)| (chunk.open_line + from, chunk.open_line + to - 1)));
        code.insert(key, its);
    }
    known.0 = code;
    folds.retain(|(from, to)| from < to);
    folds.sort_unstable();
    folds
        .into_iter()
        .map(|(from, to)| (from as u32, to as u32))
        .collect()
}

/// A chunk to put in the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Insertion {
    /// The lines it stands in place of, `from` to before `to`: one empty
    /// line, or none.
    pub from: usize,
    pub to: usize,
    /// Its lines, the empty ones around it included.
    pub lines: Vec<String>,
    /// Which of them the caret goes to: the chunk's own empty line.
    pub caret: usize,
}

/// The caret's line is in a block that is never closed: a chunk put after
/// it would be more of its code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unclosed;

/// An empty chunk of `language` for a caret on `line`: on an empty line
/// there; on a line of text under it, never inside a sentence; in a chunk or
/// the YAML header after that. An empty line parts it from the text around,
/// and the page still ends with a line's end.
pub fn insertion(text: &str, line: usize, language: &str) -> Result<Insertion, Unclosed> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut at = line.min(lines.len() - 1);
    let header = qmd::front_matter_end(text).filter(|end| at < *end);
    let blocks = qmd::fenced_blocks(text);
    let block = match header {
        Some(end) => across(&blocks, end),
        None => {
            (blocks.iter()).find(|block| (block.open_line..=block.close_line).contains(&(at + 1)))
        }
    };
    let after = match block {
        Some(block) if !block.closed => return Err(Unclosed),
        Some(block) => Some(block.close_line),
        None => header,
    };
    if let Some(after) = after {
        at = after;
    }
    let blank = |line: usize| lines.get(line).is_some_and(|line| line.trim().is_empty());
    let (from, to) = match (after, blank(at)) {
        // The empty line there is the one that parts the two.
        (Some(_), true) if blank(at + 1) => (at + 1, at + 2),
        (Some(_), true) => (at + 1, at + 1),
        (Some(_), false) => (at, at),
        (None, true) => (at, at + 1),
        (None, false) => (at + 1, at + 1),
    };
    let mut chunk = vec![format!("```{{{language}}}"), String::new(), "```".into()];
    let mut caret = 1;
    if from > 0 && !blank(from - 1) {
        chunk.insert(0, String::new());
        caret += 1;
    }
    // The text after it, or the last line's end.
    if !blank(to) {
        chunk.push(String::new());
    }
    Ok(Insertion {
        from,
        to,
        lines: chunk,
        caret,
    })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const REPORT: &str = "---\n# a comment\ntitle: QC\n---\n\n# Airway\n\nText.\n\n## Counts ##\n\n```{r top-genes, echo=FALSE}\n# not a heading\nf <- function(x) {\n  y <- x\n  y\n}\n```\n\n```r\n# only shown\n```\n\n```{python}\n#| label: umap\nimport scanpy\n```\n\n# C#\n#tag\n    # code\n";

    #[test]
    fn the_outline_has_headings_and_labelled_chunks() {
        let outline: Vec<_> = outline(REPORT)
            .into_iter()
            .map(|e| (e.line, e.level, e.title))
            .collect();
        assert_eq!(
            outline,
            vec![
                (5, 0, "Airway".to_string()),
                (9, 1, "Counts".to_string()),
                (11, 0, "top-genes".to_string()),
                (23, 0, "umap".to_string()),
                (28, 0, "C#".to_string()),
            ]
        );
    }

    #[test]
    fn the_header_headings_blocks_and_code_fold() {
        let folds = folds(
            REPORT,
            &qmd::parse_chunks(REPORT),
            &mut CodeFolds::default(),
        );
        assert_eq!(
            folds,
            vec![
                (0, 3),
                (5, 27),
                (9, 27),
                (11, 17),
                (13, 15),
                (19, 21),
                (23, 26),
                (28, 31),
            ]
        );
    }

    fn inserted(text: &str, line: usize) -> String {
        let new = insertion(text, line, "r").unwrap();
        let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
        lines.splice(new.from..new.to, new.lines.clone());
        assert_eq!(lines[new.from + new.caret], "");
        assert_eq!(lines[new.from + new.caret - 1], "```{r}");
        lines.join("\n")
    }

    #[test]
    fn a_chunk_goes_to_the_caret_and_never_splits_text() {
        let new = "```{r}\n\n```";
        assert_eq!(inserted("", 0), format!("{new}\n"));
        assert_eq!(
            inserted("One.\n\nTwo.", 1),
            format!("One.\n\n{new}\n\nTwo.")
        );
        assert_eq!(
            inserted("One.\n\n\n\nTwo.", 2),
            format!("One.\n\n{new}\n\nTwo.")
        );
        // On a line of text: under it.
        assert_eq!(inserted("One.\nTwo.", 0), format!("One.\n\n{new}\n\nTwo."));
        assert_eq!(inserted("One.\n", 0), format!("One.\n\n{new}\n"));
        assert_eq!(inserted("One.\n", 1), format!("One.\n\n{new}\n"));
        // In a chunk or the YAML header: after it.
        let chunk = "```{r}\nx\n```";
        assert_eq!(inserted(chunk, 1), format!("{chunk}\n\n{new}\n"));
        assert_eq!(
            inserted(&format!("{chunk}\n\nText."), 0),
            format!("{chunk}\n\n{new}\n\nText.")
        );
        assert_eq!(
            inserted("---\ntitle: x\n---\nText.", 1),
            format!("---\ntitle: x\n---\n\n{new}\n\nText.")
        );
        assert_eq!(insertion("```{r}\nx\n", 1, "r"), Err(Unclosed));
        // The YAML header ends inside a block that is never closed.
        assert_eq!(insertion("---\n```{r}\n---", 0, "r"), Err(Unclosed));
    }

    fn document() -> impl Strategy<Value = String> {
        let line = prop::sample::select(vec![
            "```{r}",
            "```{python}",
            "```",
            "````",
            "---",
            "# QC",
            "Text",
            "x <- 1",
            "",
        ]);
        prop::collection::vec(line, 0..16).prop_map(|lines| lines.join("\n"))
    }

    proptest! {
        /// Wherever the caret is, Insert Chunk adds one empty chunk and
        /// changes nothing else: every other chunk is there with its code,
        /// and every line that isn't empty.
        #[test]
        fn insert_chunk_adds_one_empty_chunk(text in document(), line in 0usize..16) {
            let Ok(new) = insertion(&text, line, "r") else {
                prop_assert!(qmd::fenced_blocks(&text).iter().any(|block| !block.closed));
                return Ok(());
            };
            let lines: Vec<&str> = text.split('\n').collect();
            prop_assert!(lines[new.from..new.to].iter().all(|line| line.is_empty()));
            let mut after: Vec<&str> = lines.clone();
            after.splice(new.from..new.to, new.lines.iter().map(String::as_str));
            let after = after.join("\n");
            let mut chunks = qmd::parse_chunks(&after);
            let at = chunks
                .iter()
                .position(|chunk| chunk.open_line == new.from + new.caret);
            prop_assert!(at.is_some(), "no chunk where it was put:\n{after}");
            let added = chunks.remove(at.unwrap());
            prop_assert!(added.code.is_empty() && added.closed && added.language == "r");
            let code = |chunks: &[qmd::Chunk]| -> Vec<(String, String)> {
                let pair = |c: &qmd::Chunk| (c.language.clone(), c.code.clone());
                chunks.iter().map(pair).collect()
            };
            prop_assert_eq!(code(&chunks), code(&qmd::parse_chunks(&text)));
        }

        /// A fold keeps its first line and hides at least one, within the
        /// text, and two folds are never half inside each other (the editor
        /// would leave one out).
        #[test]
        fn folds_nest(text in document()) {
            let folds = folds(&text, &qmd::parse_chunks(&text), &mut CodeFolds::default());
            let last = text.split('\n').count() as u32 - 1;
            for (i, a) in folds.iter().enumerate() {
                prop_assert!(a.0 < a.1 && a.1 <= last);
                for b in &folds[i + 1..] {
                    prop_assert!(b.0 > a.1 || b.1 <= a.1, "{a:?} and {b:?}");
                }
            }
        }
    }
}
