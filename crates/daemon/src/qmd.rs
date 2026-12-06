//! The executable chunks of a Quarto (`.qmd`) or R Markdown (`.Rmd`)
//! document: fenced blocks whose info string is in braces, like ```` ```{r} ````.
//! The app (`app/`) uses this module to find them too, so a chunk gets the
//! same id in both, as outputs are saved under it; `tests/fixtures/chunks.json`
//! holds the cases.

use std::collections::{HashMap, HashSet};

const COLLISION_PREFIX: &str = "quarto-id-";

#[derive(Debug, Clone, PartialEq)]
pub struct Chunk {
    /// Lower-case engine name: `r`, `python`, ...
    pub language: String,
    pub label: Option<String>,
    /// The unique ID used for runs and edits.
    pub cell_id: String,
    /// The label or `chunk-<position>` used by older versions. All chunks
    /// with this same ID have a separate `cell_id` when it collides.
    pub legacy_id: String,
    /// Byte offsets of the opening fence line's start and the closing
    /// fence line's end.
    pub from: usize,
    pub to: usize,
    /// 1-based line numbers of the fences; `close_line` is the last line
    /// when the chunk is never closed.
    pub open_line: usize,
    pub close_line: usize,
    pub closed: bool,
    /// The code between the fences, and where it is.
    pub code: String,
    pub code_from: usize,
    pub code_to: usize,
}

struct Line<'a> {
    text: &'a str,
    start: usize,
    end: usize,
}

pub fn parse_chunks(text: &str) -> Vec<Chunk> {
    let lines = split_with_offsets(text);
    let mut chunks = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let Some((fence, info)) = open_fence(lines[i].text) else {
            i += 1;
            continue;
        };
        let start = i;
        let mut end = start + 1;
        while end < lines.len() && !is_closing_fence(lines[end].text, fence) {
            end += 1;
        }
        let closed = end < lines.len();
        if let Some((language, header_rest)) = engine(info) {
            let code_from = lines[start].end + line_break_length(text, lines[start].end);
            let code_to = if end > start + 1 {
                lines[end - 1].end
            } else {
                code_from
            };
            let code = text[code_from..code_to.max(code_from)].to_string();
            let label = label_from(header_rest, &code);
            let legacy_id = label
                .clone()
                .unwrap_or_else(|| format!("chunk-{}", chunks.len() + 1));
            let last_line = if closed { end } else { lines.len() - 1 };
            chunks.push(Chunk {
                language: language.to_lowercase(),
                cell_id: legacy_id.clone(),
                legacy_id,
                label,
                from: lines[start].start,
                to: lines[last_line].end,
                open_line: start + 1,
                close_line: last_line + 1,
                closed,
                code,
                code_from,
                code_to: code_to.max(code_from),
            });
        }
        i = if closed { end + 1 } else { lines.len() };
    }
    distinguish_collisions(&mut chunks);
    chunks
}

fn distinguish_collisions(chunks: &mut [Chunk]) {
    let mut occupied = HashSet::new();
    let mut next_number = HashMap::new();
    for chunk in &*chunks {
        if !occupied.insert(chunk.legacy_id.clone()) {
            next_number.insert(chunk.legacy_id.clone(), 1);
        }
    }
    for chunk in chunks {
        let Some(number) = next_number.get_mut(&chunk.legacy_id) else {
            continue;
        };
        loop {
            let id = format!("{COLLISION_PREFIX}{number}-{}", chunk.legacy_id);
            *number += 1;
            if occupied.insert(id.clone()) {
                chunk.cell_id = id;
                break;
            }
        }
    }
}

/// The original ID encoded in a disambiguated ID. A label can also have
/// this shape, so callers check the document's legacy IDs first.
pub fn collision_base(id: &str) -> Option<&str> {
    let (number, base) = id.strip_prefix(COLLISION_PREFIX)?.split_once('-')?;
    (number.parse::<usize>().ok()? > 0).then_some(base)
}

/// Which earlier chunk each current chunk can be identified with after an
/// outside edit. Positions delimit the search for edited code between
/// surviving chunks. Position alone is never evidence of identity.
pub fn match_edited_chunks(before: &[Chunk], after: &[Chunk]) -> Vec<Option<usize>> {
    let mut matched = vec![None; after.len()];
    match_unique(before, after, &mut matched, |old, new| {
        before[old].label.is_some()
            && before[old].label == after[new].label
            && before[old].language == after[new].language
    });
    match_unique(before, after, &mut matched, |old, new| {
        before[old].label == after[new].label
            && before[old].language == after[new].language
            && before[old].code == after[new].code
    });
    let bounds: Vec<_> = (0..after.len())
        .map(|i| {
            let start = matched[..i].iter().flatten().max().map_or(0, |i| i + 1);
            let end = matched[i + 1..]
                .iter()
                .flatten()
                .min()
                .copied()
                .unwrap_or(before.len());
            start..end
        })
        .collect();
    match_unique(before, after, &mut matched, |old, new| {
        bounds[new].contains(&old)
            && before[old].language == after[new].language
            && before[old].label == after[new].label
            && continues_code(&before[old].code, &after[new].code)
    });
    matched
}

fn match_unique(
    before: &[Chunk],
    after: &[Chunk],
    matched: &mut [Option<usize>],
    compatible: impl Fn(usize, usize) -> bool,
) {
    let used: HashSet<_> = matched.iter().flatten().copied().collect();
    for (new, slot) in matched.iter_mut().enumerate() {
        if slot.is_some() {
            continue;
        }
        let mut candidates = (0..before.len()).filter(|&old| compatible(old, new));
        if let Some(old) = candidates.next()
            && !used.contains(&old)
            && candidates.next().is_none()
            && (0..after.len()).filter(|&i| compatible(old, i)).count() == 1
        {
            *slot = Some(old);
        }
    }
}

fn continues_code(before: &str, after: &str) -> bool {
    // An unchanged statement is evidence even if the lines around it
    // changed. A call with added arguments can also keep its original
    // identifying words, such as summary(TP53_counts).
    if before.lines().map(str::trim).any(|line| {
        !line.is_empty()
            && !line.starts_with('#')
            && line.chars().any(char::is_alphabetic)
            && after.lines().map(str::trim).any(|new| line == new)
    }) {
        return true;
    }
    fn words(code: &str) -> impl Iterator<Item = &str> {
        code.split(|c: char| !c.is_alphanumeric() && c != '_')
            .filter(|word| !word.is_empty())
    }
    let old: Vec<_> = words(before).collect();
    let new: Vec<_> = words(after).collect();
    old.len().min(new.len()) >= 2 && old != new && (old.starts_with(&new) || new.starts_with(&old))
}

/// The kernel the YAML front matter names with `jupyter: python3` or
/// `jupyter: {kernelspec: {name: ...}}`, as Quarto reads it.
pub fn front_matter_kernel(text: &str) -> Option<String> {
    let mut lines = text.lines().map(|l| l.trim_end_matches('\r'));
    if lines.next()? != "---" {
        return None;
    }
    let header: Vec<&str> = lines.take_while(|l| !l.starts_with("---")).collect();
    for (i, line) in header.iter().enumerate() {
        let Some(value) = line
            .strip_prefix("jupyter")
            .map(str::trim_start)
            .and_then(|s| s.strip_prefix(':'))
        else {
            continue;
        };
        let value = value.split('#').next().unwrap_or("").trim();
        if !value.is_empty() {
            return Some(unquote(value));
        }
        let nested = header[i + 1..]
            .iter()
            .take_while(|l| l.starts_with([' ', '\t']));
        let mut in_kernelspec = false;
        for line in nested {
            let line = line.trim();
            if line.starts_with("kernelspec") {
                in_kernelspec = true;
            } else if in_kernelspec
                && let Some(name) = line.strip_prefix("name").map(str::trim_start)
                && let Some(name) = name.strip_prefix(':')
            {
                return Some(unquote(name.trim()));
            }
        }
    }
    None
}

/// The label from `#| label:` lines or the R Markdown header
/// (`{r name, echo=FALSE}`, `{r, label="name"}`).
fn label_from(header_rest: &str, code: &str) -> Option<String> {
    for line in code.split('\n') {
        let Some(option) = line.trim_start().strip_prefix("#|") else {
            break;
        };
        let value = option
            .trim_start()
            .strip_prefix("label")
            .map(str::trim_start)
            .and_then(|s| s.strip_prefix(':'))
            .map(str::trim)
            .filter(|v| !v.is_empty());
        if let Some(value) = value {
            return Some(unquote(value));
        }
    }
    let rest = header_rest.strip_prefix(',').unwrap_or(header_rest).trim();
    if rest.is_empty() {
        return None;
    }
    if let Some(named) = label_argument(rest) {
        return Some(unquote(named));
    }
    let first = rest.split(',').next().unwrap_or("").trim();
    (!first.is_empty() && !first.contains('=')).then(|| unquote(first))
}

/// An opening fence: up to three spaces, then three or more backticks or
/// tildes. Returns the fence and the info string after it.
fn open_fence(line: &str) -> Option<(&str, &str)> {
    let rest = strip_indent(line)?;
    let mark = *rest.as_bytes().first()?;
    if mark != b'`' && mark != b'~' {
        return None;
    }
    let len = rest.bytes().take_while(|&b| b == mark).count();
    (len >= 3).then(|| (&rest[..len], rest[len..].trim()))
}

fn is_closing_fence(line: &str, fence: &str) -> bool {
    open_fence(line).is_some_and(|(found, info)| {
        info.is_empty() && found.as_bytes()[0] == fence.as_bytes()[0] && found.len() >= fence.len()
    })
}

/// Up to three leading spaces or tabs, as `^\s{0,3}`.
fn strip_indent(line: &str) -> Option<&str> {
    let indent = line.bytes().take_while(|b| b.is_ascii_whitespace()).count();
    (indent <= 3).then(|| &line[indent..])
}

/// `{r name, echo=FALSE}`: the engine and the rest of the header.
fn engine(info: &str) -> Option<(&str, &str)> {
    let inner = info.strip_prefix('{')?.trim_end().strip_suffix('}')?;
    let inner = inner.trim_start();
    let len = inner
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
        .count();
    (len > 0).then(|| (&inner[..len], inner[len..].trim()))
}

/// The value of `label=...` among a header's options, quotes kept.
fn label_argument(options: &str) -> Option<&str> {
    let starts = std::iter::once(0).chain(options.match_indices(',').map(|(i, _)| i + 1));
    for start in starts {
        let value = options[start..]
            .trim_start()
            .strip_prefix("label")
            .map(str::trim_start)
            .and_then(|s| s.strip_prefix('='))
            .map(str::trim_start);
        let Some(value) = value else { continue };
        for quote in ['"', '\''] {
            if let Some(inside) = value.strip_prefix(quote)
                && let Some(end) = inside.find(quote)
            {
                return Some(&value[..end + 2]);
            }
        }
        let len = value
            .find(|c: char| c == ',' || c.is_whitespace())
            .unwrap_or(value.len());
        if len > 0 {
            return Some(&value[..len]);
        }
    }
    None
}

fn unquote(s: &str) -> String {
    for quote in ['"', '\''] {
        if s.len() >= 2 && s.starts_with(quote) && s.ends_with(quote) {
            return s[1..s.len() - 1].to_string();
        }
    }
    s.to_string()
}

fn split_with_offsets(text: &str) -> Vec<Line<'_>> {
    let mut lines = Vec::new();
    let mut start = 0;
    loop {
        let newline = text[start..].find('\n').map(|n| start + n);
        let raw_end = newline.unwrap_or(text.len());
        let end = if raw_end > start && text.as_bytes()[raw_end - 1] == b'\r' {
            raw_end - 1
        } else {
            raw_end
        };
        lines.push(Line {
            text: &text[start..end],
            start,
            end,
        });
        match newline {
            Some(n) => start = n + 1,
            None => break,
        }
    }
    lines
}

fn line_break_length(text: &str, at: usize) -> usize {
    if text[at..].starts_with("\r\n") {
        2
    } else if at < text.len() {
        1
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use serde_json::Value;

    proptest! {
        #[test]
        fn repeated_labels_have_distinct_chunk_ids(
            label in prop::sample::select(vec!["setup", "TP53", "GAPDH"]),
        ) {
            let text = format!(
                "```{{r {label}}}\nsummary(TP53_counts)\n```\n\n```{{r {label}}}\nsummary(GAPDH_counts)\n```\n"
            );
            let chunks = parse_chunks(&text);
            prop_assert_eq!(chunks.len(), 2);
            prop_assert_ne!(&chunks[0].cell_id, &chunks[1].cell_id);
        }

        #[test]
        fn explicit_label_and_unlabelled_position_have_distinct_chunk_ids(
            preceding in 0..10usize,
        ) {
            let preceding_chunks = "```{r}\nsummary(ACTB_counts)\n```\n\n".repeat(preceding);
            let position = preceding + 2;
            let text = format!(
                "{preceding_chunks}```{{r chunk-{position}}}\nsummary(TP53_counts)\n```\n\n```{{r}}\nsummary(GAPDH_counts)\n```\n"
            );
            let chunks = parse_chunks(&text);
            prop_assert_eq!(chunks.len(), position);
            prop_assert_ne!(&chunks[preceding].cell_id, &chunks[preceding + 1].cell_id);
        }
    }

    #[test]
    fn duplicate_gene_chunks_do_not_take_an_existing_label() {
        let text = concat!(
            "```{r setup}\nsummary(TP53_counts)\n```\n\n",
            "```{r setup}\nsummary(GAPDH_counts)\n```\n\n",
            "```{r quarto-id-1-setup}\nsummary(ACTB_counts)\n```\n",
        );
        let chunks = parse_chunks(text);
        let ids: Vec<_> = chunks.iter().map(|chunk| chunk.cell_id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "quarto-id-2-setup",
                "quarto-id-3-setup",
                "quarto-id-1-setup"
            ]
        );
        assert_eq!(chunks[0].label.as_deref(), Some("setup"));
        assert_eq!(chunks[1].label.as_deref(), Some("setup"));
        assert_eq!(chunks[2].label.as_deref(), Some("quarto-id-1-setup"));
    }

    /// The cases the app's parser is tested against too.
    #[test]
    fn chunks_match_the_shared_fixture() {
        let text = include_str!("../../../tests/fixtures/chunks.json");
        let cases: Vec<Value> = serde_json::from_str(text).unwrap();
        assert!(!cases.is_empty());
        for case in cases {
            let name = case["name"].as_str().unwrap();
            let chunks = parse_chunks(case["text"].as_str().unwrap());
            let expected = case["chunks"].as_array().unwrap();
            assert_eq!(chunks.len(), expected.len(), "{name}");
            for (chunk, want) in chunks.iter().zip(expected) {
                assert_eq!(chunk.cell_id, want["cell_id"], "{name}");
                assert_eq!(chunk.language, want["language"], "{name}");
                assert_eq!(chunk.code, want["code"], "{name}");
                assert_eq!(chunk.open_line as u64, want["open_line"], "{name}");
                assert_eq!(chunk.close_line as u64, want["close_line"], "{name}");
            }
            if let Some(previous) = case["previous_text"].as_str() {
                let matched = match_edited_chunks(&parse_chunks(previous), &chunks);
                assert_eq!(
                    serde_json::json!(matched),
                    case["previous_chunks"],
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn front_matter_names_the_kernel() {
        assert_eq!(
            front_matter_kernel("---\ntitle: x\njupyter: conda-env-omicverse-py\n---\n").as_deref(),
            Some("conda-env-omicverse-py")
        );
        let nested =
            "---\njupyter:\n  kernelspec:\n    display_name: Py\n    name: \"py311\"\n---\n";
        assert_eq!(front_matter_kernel(nested).as_deref(), Some("py311"));
        assert_eq!(front_matter_kernel("# no front matter\njupyter: x\n"), None);
    }

    #[test]
    fn offsets_cover_the_fences_and_the_code() {
        let text = "Intro\n\n```{r setup}\nlibrary(x)\n```\n";
        let chunk = &parse_chunks(text)[0];
        assert_eq!(&text[chunk.from..chunk.to], "```{r setup}\nlibrary(x)\n```");
        assert_eq!(&text[chunk.code_from..chunk.code_to], "library(x)");
    }
}

/// The rule Kani proves for every short line, and the property test tries
/// for longer ones (`docs/design/property-tests-plan.md`, sections 3.6 and
/// 3.8). `parse_chunks` itself stays out of the proof: it keeps ids in hash
/// sets, whose random seed Kani can't take. Kani runs only in GitHub's Deep
/// checks; normal builds leave out the `proofs` module.
#[cfg(any(test, kani))]
mod rules {
    use super::*;

    /// Whether `part` lies within `whole`, as a slice of it does.
    fn within(part: &str, whole: &str) -> bool {
        let range = whole.as_bytes().as_ptr_range();
        let part = part.as_bytes().as_ptr_range();
        range.start <= part.start && part.end <= range.end
    }

    /// The readers of a chunk's fences and header never crash or cut a
    /// character in two, and what they return lies within what they read.
    /// A closing fence is checked against a fence `open_fence` found, as
    /// `parse_chunks` does.
    pub(super) fn fence_readers_keep_characters_whole(line: &str, other: &str) {
        if let Some(rest) = strip_indent(line) {
            assert!(within(rest, line));
        }
        if let Some((fence, info)) = open_fence(line) {
            assert!(fence.len() >= 3 && within(fence, line) && within(info, line));
            let _ = is_closing_fence(line, fence);
            let _ = is_closing_fence(other, fence);
        }
        if let Some((language, rest)) = engine(line) {
            assert!(!language.is_empty() && within(language, line) && within(rest, line));
        }
        if let Some(value) = label_argument(line) {
            assert!(within(value, line));
        }
        let _ = label_from(line, other);
        let _ = unquote(line);
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use proptest::prelude::*;

        /// Lines thick with fence marks, braces, options and quotes.
        fn line() -> impl Strategy<Value = String> {
            prop::collection::vec(
                prop_oneof![
                    3 => prop::sample::select(vec!['`', '~', '{', '}', ',', '=', ' ', '\t']),
                    2 => prop::sample::select(vec!['r', 'l', 'a', 'b', 'e', '#', '|', ':', '\n']),
                    1 => prop::sample::select(vec!['"', '\'', 'é', '🧬', '\r']),
                ],
                0..32,
            )
            .prop_map(|c| c.into_iter().collect())
        }

        proptest! {
            #[test]
            fn the_fence_readers_never_crash_or_cut_a_character(line in line(), other in line()) {
                fence_readers_keep_characters_whole(&line, &other);
            }
        }
    }

    /// Kani's proof: every line of up to 6 bytes of UTF-8 (was 8), one
    /// length at a time, each with every other line or chunk code of up to
    /// 3 bytes (was 6), whose length is left unknown so that the two
    /// sizes don't multiply (`crate::kani_inputs`). That is room for a
    /// fence with its info string ("```r"), a header ("{r a}", "```{r}"),
    /// "label=", and a character of up to three bytes after a fence or of
    /// up to four after an indent. A `#| label:` line is longer than 3 bytes, so reading one is
    /// left to the property test. The unwind limit is the 7 lengths tried,
    /// plus two.
    #[cfg(kani)]
    mod proofs {
        use super::*;
        use crate::kani_inputs::{any_text, every_text};

        #[kani::proof]
        #[kani::unwind(9)]
        fn the_fence_readers_never_crash_or_cut_a_character() {
            every_text::<6>(|line| {
                any_text::<3>(|other| fence_readers_keep_characters_whole(line, other));
            });
        }
    }
}
