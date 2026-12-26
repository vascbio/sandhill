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

/// A fenced block: a chunk, or code only shown (```` ```r ````).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fenced {
    /// 1-based line numbers of the fences; `close_line` is the last line
    /// when the block is never closed.
    pub open_line: usize,
    pub close_line: usize,
    pub closed: bool,
}

/// Every fenced block of a document, in order: what is inside one is
/// neither a heading nor another block. [`parse_chunks`] finds its chunks
/// among them.
pub fn fenced_blocks(text: &str) -> Vec<Fenced> {
    let lines = split_with_offsets(text);
    fenced(&lines)
        .into_iter()
        .map(|(start, end, _)| Fenced {
            open_line: start + 1,
            close_line: end.min(lines.len() - 1) + 1,
            closed: end < lines.len(),
        })
        .collect()
}

/// Each block's opening and closing lines, from 0 (the closing one past the
/// last line when the block is never closed), and its info string.
fn fenced<'a>(lines: &[Line<'a>]) -> Vec<(usize, usize, &'a str)> {
    let mut blocks = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let Some((fence, info)) = open_fence(lines[i].text) else {
            i += 1;
            continue;
        };
        let mut end = i + 1;
        while end < lines.len() && !is_closing_fence(lines[end].text, fence) {
            end += 1;
        }
        blocks.push((i, end, info));
        i = end + 1;
    }
    blocks
}

/// The last line of the YAML front matter, 1-based: `---` on the first
/// line, to the next `---` or `...`.
pub fn front_matter_end(text: &str) -> Option<usize> {
    let mut lines = text.lines().map(str::trim_end);
    if lines.next()? != "---" {
        return None;
    }
    let end = lines.position(|line| matches!(line, "---" | "..."))?;
    Some(end + 2)
}

pub fn parse_chunks(text: &str) -> Vec<Chunk> {
    let lines = split_with_offsets(text);
    let mut chunks = Vec::new();
    for (start, end, info) in fenced(&lines) {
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

/// Whether `after` can be `before` edited: they share a statement, or one
/// begins with the words of the other.
pub fn continues_code(before: &str, after: &str) -> bool {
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

/// The largest side a plot is asked for, in inches, as `ggsave` has it.
const MOST_INCHES: f64 = 50.0;

/// The width and height in inches that `chunk`'s options ask its plots to
/// have: `#| fig-width: 5` under its fence, or `fig.width=5` in it as
/// knitr's are. One alone goes with Quarto's own 7 by 5, and `fig-asp` says
/// the height as so much of the width. None without them; one that isn't
/// written as a number is left out.
pub fn figure_size(text: &str, chunk: &Chunk) -> Option<(f64, f64)> {
    let fence = text.get(chunk.from..chunk.code_from).unwrap_or_default();
    let header = open_fence(fence.trim_end_matches(['\r', '\n']))
        .and_then(|(_, info)| engine(info))
        .map_or("", |(_, rest)| rest);
    let mut sizes = [None; 3];
    let mut take = |key: &str, value: &str| {
        let key = key.trim().replace('-', ".");
        let names = ["fig.width", "fig.height", "fig.asp"];
        if let Some(at) = names.iter().position(|name| *name == key) {
            let value = value.split('#').next().unwrap_or_default().trim();
            let number = value.parse().ok();
            sizes[at] = number.filter(|n| *n > 0.0 && *n <= MOST_INCHES);
        }
    };
    for (key, value) in arguments(header) {
        take(key, value);
    }
    let mut lines = chunk.code.lines().map(str::trim_start);
    while let Some(option) = lines.next().and_then(|line| line.strip_prefix("#|")) {
        match option.split_once(':').filter(|(key, _)| !key.contains('=')) {
            Some((key, value)) => take(key, value),
            None => arguments(option).for_each(|(key, value)| take(key, value)),
        }
    }
    let [width, height, asp] = sizes;
    width.or(height).or(asp)?;
    let width = width.unwrap_or(7.0);
    let height = asp.map(|asp| width * asp).or(height).unwrap_or(5.0);
    Some((width, height.min(MOST_INCHES)))
}

/// Options written as R's arguments are, `fig.cap="A, b", fig.width=5`: the
/// name and value of each that has both.
fn arguments(options: &str) -> impl Iterator<Item = (&str, &str)> {
    let (mut quote, mut depth) = (None, 0);
    options
        .split(move |c| {
            match (quote, c) {
                (Some(open), _) => quote = Some(open).filter(|open| *open != c),
                (None, '"' | '\'') => quote = Some(c),
                (None, '(') => depth += 1,
                (None, ')') => depth -= 1,
                _ => {}
            }
            c == ',' && quote.is_none() && depth <= 0
        })
        .filter_map(|part| part.split_once('='))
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

    fn asked(header: &str, code: &str) -> Option<(f64, f64)> {
        let text = format!("Text.\n\n```{{{header}}}\n{code}\n```\n");
        let chunks = parse_chunks(&text);
        figure_size(&text, &chunks[0])
    }

    #[test]
    fn a_chunks_options_say_how_large_its_plots_are() {
        for (header, code, size) in [
            ("r", "plot(1)", None),
            ("r", "#| fig-width: 5\n#| fig-height: 3", Some((5.0, 3.0))),
            ("python", "#| fig-width: 5.5  # wide", Some((5.5, 5.0))),
            ("r", "#| label: a\n#| fig-height: 12.5", Some((7.0, 12.5))),
            ("r, fig.height=3, fig.width = 5", "", Some((5.0, 3.0))),
            (
                "r volcano, fig.cap=\"A, fig.width=9\", fig.height=3",
                "",
                Some((7.0, 3.0)),
            ),
            ("r", "#| fig.width=5, fig.height=3", Some((5.0, 3.0))),
            ("r, fig.width=9", "#| fig-width: 5", Some((5.0, 5.0))),
            ("r, fig.width=6, fig.asp=0.5", "", Some((6.0, 3.0))),
            // R's own expressions, and what is no size, are left out.
            ("r, fig.width=c(5, 6), fig.height=h", "", None),
            ("r", "#| fig-width: 0\n#| fig-height: 800", None),
            ("r", "#| fig-width: inf\n#| fig-height: NaN", None),
            ("r", "plot(1)\n#| fig-width: 5", None),
        ] {
            assert_eq!(asked(header, code), size, "{header} / {code}");
        }
    }

    proptest! {
        /// Whichever way they are written, among whatever else.
        #[test]
        fn sizes_are_read_however_they_are_written(
            width in 1u32..500, height in 1u32..500, header in any::<bool>(), dots in any::<bool>(),
            other in "[ a-z0-9.\"'(),#:-]{0,12}",
        ) {
            let (width, height) = (f64::from(width) / 10.0, f64::from(height) / 10.0);
            let mark = if dots { '.' } else { '-' };
            let found = match header {
                true => asked(&format!("r, fig.width={width}, fig.height={height}, eval=FALSE"), &other),
                false => asked("r", &format!("#| fig{mark}width: {width}\n#| echo: {other}\n#| fig{mark}height: {height}")),
            };
            prop_assert_eq!(found, Some((width, height)));
        }

        #[test]
        fn any_options_are_read(header in "[ a-z.,=0-9\"'()-]{0,30}", code in "(#\\| |[ a-z.,=0-9\"'():\n-]){0,30}") {
            if let Some((width, height)) = asked(&format!("r {header}"), &code) {
                prop_assert!(width > 0.0 && width <= MOST_INCHES, "{}", width);
                prop_assert!(height > 0.0 && height <= MOST_INCHES, "{}", height);
            }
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
    fn fenced_blocks_are_chunks_and_code_only_shown() {
        let text = "---\ntitle: QC\n---\n\n```r\n# not a heading\n```\n\n````\n```{r}\n```\n````\n\n```{r}\nx <- 1";
        let block = |open_line, close_line, closed| Fenced {
            open_line,
            close_line,
            closed,
        };
        assert_eq!(
            fenced_blocks(text),
            vec![block(5, 7, true), block(9, 12, true), block(14, 15, false)]
        );
        assert_eq!(parse_chunks(text).len(), 1);
        assert_eq!(fenced_blocks("Only text."), Vec::new());
    }

    #[test]
    fn the_front_matter_ends_at_its_second_fence() {
        assert_eq!(front_matter_end("---\ntitle: x\n---\nText"), Some(3));
        assert_eq!(front_matter_end("---\r\ntitle: x\r\n...\r\n"), Some(3));
        assert_eq!(front_matter_end("---\n---"), Some(2));
        // Never closed, or not on the first line: none.
        assert_eq!(front_matter_end("---\ntitle: x\n"), None);
        assert_eq!(front_matter_end("\n---\ntitle: x\n---\n"), None);
        assert_eq!(front_matter_end(""), None);
    }

    #[test]
    fn offsets_cover_the_fences_and_the_code() {
        let text = "Intro\n\n```{r setup}\nlibrary(x)\n```\n";
        let chunk = &parse_chunks(text)[0];
        assert_eq!(&text[chunk.from..chunk.to], "```{r setup}\nlibrary(x)\n```");
        assert_eq!(&text[chunk.code_from..chunk.code_to], "library(x)");
    }
}

/// The rule the property test tries (`docs/design/property-tests-plan.md`,
/// sections 3.6 and 3.8). Kani's proof of it, for short lines, was
/// removed on 2026-12-06: lines of 6 bytes ran out of memory, because
/// the readers are many text searches and Unicode
/// trimming, which no smaller size leaves out.
#[cfg(test)]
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

        /// A document's lines: fences of every kind, options and text.
        fn document() -> impl Strategy<Value = String> {
            let line = prop::sample::select(vec![
                "```{r}",
                "```{python qc}",
                "   ```{r}",
                "    ```{r}",
                "```r",
                "```",
                "   ```",
                "````",
                "`````{r}",
                "~~~",
                "~~~{python}",
                "---",
                "...",
                "# QC",
                "#| label: qc",
                "x <- 1",
                "",
            ]);
            let end = prop::sample::select(vec!["\n", "\r\n"]);
            prop::collection::vec((line, end), 0..24)
                .prop_map(|lines| lines.iter().map(|(l, e)| format!("{l}{e}")).collect())
        }

        proptest! {
            /// The blocks come one after the other, each chunk is one of
            /// them, and the front matter ends on a line of its own kind.
            #[test]
            fn every_chunk_is_a_fenced_block(text in document()) {
                let blocks = fenced_blocks(&text);
                let last = text.split('\n').count();
                for pair in blocks.windows(2) {
                    prop_assert!(pair[0].closed && pair[0].close_line < pair[1].open_line);
                }
                for block in &blocks {
                    prop_assert!(block.open_line <= block.close_line && block.close_line <= last);
                    prop_assert!(!block.closed || block.open_line < block.close_line);
                }
                for chunk in parse_chunks(&text) {
                    let its = Fenced {
                        open_line: chunk.open_line,
                        close_line: chunk.close_line,
                        closed: chunk.closed,
                    };
                    prop_assert!(blocks.contains(&its), "{its:?} in {blocks:?}");
                }
                if let Some(end) = front_matter_end(&text) {
                    let line = text.lines().nth(end - 1).unwrap();
                    prop_assert!(end > 1 && matches!(line, "---" | "..."), "{line:?}");
                }
            }

            #[test]
            fn the_fence_readers_never_crash_or_cut_a_character(line in line(), other in line()) {
                fence_readers_keep_characters_whole(&line, &other);
            }
        }
    }
}
