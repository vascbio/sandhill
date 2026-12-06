//! Code colouring: tree-sitter with each grammar's highlight queries, in
//! Xcode's Default colours, as today's app colours code (Kit's highlighter
//! with `app/src/look.rs::xcode_syntax` and the R and Python queries of
//! `app/src/main.rs::register_r`).
//!
//! nsh's editor colours with a few fixed kinds of token in its own palette,
//! so Sandhill gives the editor its colours as decorations instead: ranges
//! with classes (`text-[#…] dark:text-[#…] font-bold italic`), one per piece
//! of a line. The same colours reach code blocks in rendered Markdown
//! through nsh's `CodeHighlighter` ([`code_block_styles`]).
//!
//! Which colour wins where captures overlap follows Kit's highlighter
//! (`gpui-component`'s `highlighter.rs`): captures in the order the query
//! gives them, a capture of the same range as the one before it taking that
//! one's name (so the first pattern wins, which is how Sandhill's R and
//! Python patterns, put first, take effect), injected languages after the
//! host's, and later captures over earlier ones where they overlap.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Mutex, OnceLock};

use streaming_iterator::StreamingIterator;
use tree_sitter::{InputEdit, Language, Node, Parser, Point, Query, QueryCursor, Tree};

use super::rainbow;

// ---- Colours -------------------------------------------------------------

/// A colour of code, light and dark.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ink {
    Keyword,
    String,
    Number,
    Comment,
    Function,
    Operator,
    Heading,
    Marker,
    Argument,
    Type,
    /// Brackets by depth (rainbow brackets), 0 to 2.
    Bracket(u8),
    /// A closing bracket that closes nothing open.
    Unmatched,
    /// A terminal colour (`bio_text`).
    Ansi(u8),
}

impl Ink {
    /// Its light and dark colours: Xcode's Default (Light) and Default
    /// (Dark) themes, and Kit's ANSI yellow, magenta and blue for brackets.
    pub fn rgb(self) -> (u32, u32) {
        match self {
            Ink::Keyword => (0x9b2393, 0xfc5fa3),
            Ink::String => (0xc41a16, 0xfc6a5d),
            Ink::Number => (0x1c00cf, 0xd0bf69),
            Ink::Comment => (0x5d6c79, 0x6c7986),
            Ink::Function => (0x326d74, 0x67b7a4),
            Ink::Operator => (0x262626, 0xdddddf),
            Ink::Heading => (0x000000, 0xffffff),
            Ink::Marker => (0x4a5560, 0x92a1b1),
            Ink::Argument => (0x0f68a0, 0x41a1c0),
            Ink::Type => (0x0b4f79, 0x5dd8ff),
            Ink::Bracket(0) => (0xca8a04, 0xfacc15),
            Ink::Bracket(1) => (0x9333ea, 0xc084fc),
            Ink::Bracket(_) => (0x2563eb, 0x60a5fa),
            Ink::Unmatched => (0xef4444, 0xf87171),
            // The terminal's colours, Kit's Default Light/Dark ANSI hues
            // (bioinformatics text, `bio_text`): 1 red, 2 green, 3 yellow,
            // 4 blue, 5 magenta, 6 cyan, 8 muted.
            Ink::Ansi(1) => (0xdc2626, 0xf87171),
            Ink::Ansi(2) => (0x16a34a, 0x4ade80),
            Ink::Ansi(3) => (0xca8a04, 0xfacc15),
            Ink::Ansi(4) => (0x2563eb, 0x60a5fa),
            Ink::Ansi(5) => (0x9333ea, 0xc084fc),
            Ink::Ansi(6) => (0x0891b2, 0x22d3ee),
            Ink::Ansi(_) => (0x737373, 0xa3a3a3),
        }
    }
}

/// How a piece of code looks: a colour, bold, italic. What sets nothing
/// keeps the editor's text colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Look {
    pub ink: Option<Ink>,
    pub bold: bool,
    pub italic: bool,
}

impl Look {
    const fn ink(ink: Ink) -> Look {
        Look {
            ink: Some(ink),
            bold: false,
            italic: false,
        }
    }

    /// Only a colour.
    pub const fn coloured(ink: Ink) -> Look {
        Look::ink(ink)
    }

    /// The same, bold.
    pub const fn bolded(self) -> Look {
        self.bold()
    }

    const fn bold(mut self) -> Look {
        self.bold = true;
        self
    }

    const fn italic(mut self) -> Look {
        self.italic = true;
        self
    }

    fn is_plain(&self) -> bool {
        *self == Look::default()
    }

    /// `over` on top of this: its colour if it has one, and its bold and
    /// italic added (Kit's `merge_highlight_style`).
    fn then(mut self, over: Look) -> Look {
        if over.ink.is_some() {
            self.ink = over.ink;
        }
        self.bold |= over.bold;
        self.italic |= over.italic;
        self
    }

    /// Its Tailwind classes, for an editor decoration.
    pub fn class(&self) -> String {
        let mut c = String::new();
        if let Some(ink) = self.ink {
            let (light, dark) = ink.rgb();
            c.push_str(&format!("text-[#{light:06x}] dark:text-[#{dark:06x}]"));
        }
        if self.bold {
            c.push_str(" font-bold");
        }
        if self.italic {
            c.push_str(" italic");
        }
        c.trim_start().to_string()
    }
}

/// The look of a capture name, as `xcode_syntax` styles Kit's names.
fn xcode(name: &str) -> Option<Look> {
    use Ink::*;
    Some(match name {
        "keyword" => Look::ink(Keyword).bold(),
        "tag" => Look::ink(Keyword),
        // Python's import words (Sandhill's own capture).
        "primary" => Look::ink(Keyword).bold().italic(),
        // R's library() and require() (Sandhill's own capture).
        "hint" => Look::ink(Function).italic(),
        "string"
        | "string.escape"
        | "string.special"
        | "string.special.symbol"
        | "text.literal" => Look::ink(String),
        "number" | "boolean" | "constant" => Look::ink(Number),
        "comment" | "comment.doc" => Look::ink(Comment),
        "function" | "link_text" | "link_uri" => Look::ink(Function),
        "constructor" | "type" => Look::ink(Type),
        "property" | "attribute" => Look::ink(Argument),
        // Argument names in calls (Sandhill's own capture).
        "label" => Look::ink(Argument).italic(),
        "operator"
        | "punctuation"
        | "punctuation.bracket"
        | "punctuation.delimiter"
        | "embedded" => Look::ink(Operator),
        "punctuation.special" | "punctuation.list_marker" => Look::ink(Marker),
        "title" => Look::ink(Heading).bold(),
        "emphasis" => Look::default().italic(),
        "emphasis.strong" => Look::default().bold(),
        _ => return None,
    })
}

/// A capture name's look: its own, else its first part's (Kit falls back
/// from `keyword.function` to `keyword`).
fn look_of(name: &str) -> Option<Look> {
    xcode(name).or_else(|| xcode(name.split('.').next()?))
}

// ---- Grammars ------------------------------------------------------------

/// A language: its grammar, its queries, and each capture's look.
pub struct Grammar {
    pub name: &'static str,
    language: Language,
    highlights: Query,
    injections: Option<Query>,
    looks: Vec<Option<Look>>,
    /// Brackets coloured by depth (R and Python).
    rainbow: Option<rainbow::Lang>,
}

/// Sandhill's R patterns before the grammar's own (`register_r`): R's
/// package-loading calls and argument names in calls.
fn r_highlights() -> String {
    format!(
        r#"
((call function: [
    (identifier) @hint
    (namespace_operator rhs: (identifier) @hint)
]) (#match? @hint "^(library|require)$"))
(call arguments: (arguments (argument name: (identifier) @label)))
{}
"#,
        tree_sitter_r::HIGHLIGHTS_QUERY
    )
}

/// Sandhill's Python patterns before the grammar's own (`register_r`):
/// import words, argument names in calls, and the word operators Xcode
/// colours as keywords.
fn python_highlights() -> String {
    format!(
        r#"
(import_statement "import" @primary)
(import_from_statement ["from" "import"] @primary)
(future_import_statement ["from" "import"] @primary)
(aliased_import "as" @primary)
(call arguments: (argument_list (keyword_argument name: (identifier) @label)))
; Xcode colours these reserved words (including the `in` of `for`) as keywords.
["and" "in" "is" "not" "or" "is not" "not in"] @keyword
{}
"#,
        tree_sitter_python::HIGHLIGHTS_QUERY
    )
}

/// The names `language` takes (a language, an extension, a fence's word)
/// and the grammar's key.
fn key(language: &str) -> Option<&'static str> {
    let name = language.trim().trim_start_matches('.').to_ascii_lowercase();
    Some(match name.as_str() {
        "r" | "rscript" | "rprofile" => "r",
        "python" | "py" | "python3" | "ipython" | "pyi" => "python",
        "markdown" | "md" | "mdx" | "qmd" | "rmd" | "quarto" | "rmarkdown" => "markdown",
        "markdown_inline" => "markdown_inline",
        "bash" | "sh" | "shell" | "zsh" | "console" => "bash",
        "yaml" | "yml" => "yaml",
        "toml" => "toml",
        "sql" => "sql",
        "diff" | "patch" => "diff",
        "html" | "htm" => "html",
        "css" | "scss" => "css",
        "javascript" | "js" | "mjs" | "cjs" | "jsx" => "javascript",
        "json" | "jsonc" | "ipynb" | "geojson" => "json",
        _ => return None,
    })
}

fn build(key: &'static str) -> Option<Grammar> {
    let r = r_highlights();
    let python = python_highlights();
    let (language, highlights, injections, rainbow): (Language, &str, &str, _) = match key {
        "r" => (
            tree_sitter_r::LANGUAGE.into(),
            r.as_str(),
            "",
            Some(rainbow::Lang::R),
        ),
        "python" => (
            tree_sitter_python::LANGUAGE.into(),
            python.as_str(),
            "",
            Some(rainbow::Lang::Python),
        ),
        "markdown" => (
            tree_sitter_md::LANGUAGE.into(),
            include_str!("queries/markdown-highlights.scm"),
            include_str!("queries/markdown-injections.scm"),
            None,
        ),
        "markdown_inline" => (
            tree_sitter_md::INLINE_LANGUAGE.into(),
            include_str!("queries/markdown_inline-highlights.scm"),
            "",
            None,
        ),
        "bash" => (
            tree_sitter_bash::LANGUAGE.into(),
            tree_sitter_bash::HIGHLIGHT_QUERY,
            "",
            None,
        ),
        "yaml" => (
            tree_sitter_yaml::LANGUAGE.into(),
            tree_sitter_yaml::HIGHLIGHTS_QUERY,
            "",
            None,
        ),
        "toml" => (
            tree_sitter_toml_ng::LANGUAGE.into(),
            tree_sitter_toml_ng::HIGHLIGHTS_QUERY,
            "",
            None,
        ),
        "sql" => (
            tree_sitter_sequel::LANGUAGE.into(),
            tree_sitter_sequel::HIGHLIGHTS_QUERY,
            "",
            None,
        ),
        "diff" => (
            tree_sitter_diff::LANGUAGE.into(),
            tree_sitter_diff::HIGHLIGHTS_QUERY,
            "",
            None,
        ),
        "html" => (
            tree_sitter_html::LANGUAGE.into(),
            include_str!("queries/html-highlights.scm"),
            include_str!("queries/html-injections.scm"),
            None,
        ),
        "css" => (
            tree_sitter_css::LANGUAGE.into(),
            tree_sitter_css::HIGHLIGHTS_QUERY,
            "",
            None,
        ),
        "javascript" => (
            tree_sitter_javascript::LANGUAGE.into(),
            include_str!("queries/javascript-highlights.scm"),
            include_str!("queries/javascript-injections.scm"),
            None,
        ),
        "json" => (
            tree_sitter_json::LANGUAGE.into(),
            include_str!("queries/json-highlights.scm"),
            "",
            None,
        ),
        _ => return None,
    };
    let highlights = match Query::new(&language, highlights) {
        Ok(q) => q,
        Err(err) => {
            tracing::error!("the {key} colouring query does not build: {err}");
            return None;
        }
    };
    let injections = (!injections.is_empty())
        .then(|| Query::new(&language, injections))
        .transpose()
        .unwrap_or_else(|err| {
            tracing::error!("the {key} injection query does not build: {err}");
            None
        });
    let looks = highlights
        .capture_names()
        .iter()
        .map(|n| look_of(n))
        .collect();
    Some(Grammar {
        name: key,
        language,
        highlights,
        injections,
        looks,
        rainbow,
    })
}

/// The grammar for `language` (a name, an extension or a fence's word),
/// built once for the whole app: its queries take a while to compile.
pub fn grammar(language: &str) -> Option<&'static Grammar> {
    static GRAMMARS: OnceLock<Mutex<HashMap<&'static str, Option<&'static Grammar>>>> =
        OnceLock::new();
    let key = key(language)?;
    let grammars = GRAMMARS.get_or_init(Mutex::default);
    let mut grammars = grammars.lock().unwrap_or_else(|e| e.into_inner());
    *grammars
        .entry(key)
        .or_insert_with(|| build(key).map(|g| &*Box::leak(Box::new(g))))
}

/// Whether Sandhill colours `language` (else its text stays plain).
pub fn colours(language: &str) -> bool {
    key(language).is_some()
}

// ---- Highlighting --------------------------------------------------------

/// A tree of an injected language over some of the text.
struct Layer {
    grammar: &'static Grammar,
    tree: Tree,
}

/// The language a fence or an injection names: `r`, `{r}`, `{r, echo=FALSE}`,
/// `{python label}`.
fn fence_language(word: &str) -> &str {
    word.trim()
        .trim_start_matches('{')
        .split(|c: char| c == '}' || c == ',' || c.is_whitespace())
        .next()
        .unwrap_or("")
}

/// The trees of the languages `tree`'s injections put in `text` (Markdown's
/// inline text and fenced code, HTML's scripts and styles), one level deep
/// as Kit's highlighter does.
fn layers(grammar: &Grammar, tree: &Tree, text: &str) -> Vec<Layer> {
    let Some(query) = &grammar.injections else {
        return Vec::new();
    };
    let names = query.capture_names();
    let mut combined: Vec<(&'static Grammar, Vec<tree_sitter::Range>)> = Vec::new();
    let mut single: Vec<(&'static Grammar, tree_sitter::Range)> = Vec::new();
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(query, tree.root_node(), text.as_bytes());
    while let Some(m) = matches.next() {
        let mut lang: Option<String> = None;
        let mut is_combined = false;
        for prop in query.property_settings(m.pattern_index) {
            match prop.key.as_ref() {
                "injection.language" => lang = prop.value.as_deref().map(str::to_string),
                "injection.combined" => is_combined = true,
                _ => {}
            }
        }
        let mut content: Vec<Node> = Vec::new();
        for cap in m.captures {
            match names[cap.index as usize] {
                "injection.language" => {
                    lang = cap.node.utf8_text(text.as_bytes()).ok().map(str::to_string)
                }
                "injection.content" => content.push(cap.node),
                _ => {}
            }
        }
        let Some(injected) = lang.and_then(|l| grammar_for_injection(&l)) else {
            continue;
        };
        for node in content {
            if node.byte_range().is_empty() {
                continue;
            }
            if is_combined {
                match combined
                    .iter_mut()
                    .find(|(g, _)| std::ptr::eq(*g, injected))
                {
                    Some((_, ranges)) => ranges.push(node.range()),
                    None => combined.push((injected, vec![node.range()])),
                }
            } else {
                single.push((injected, node.range()));
            }
        }
    }
    let mut out = Vec::new();
    let mut parse = |g: &'static Grammar, ranges: &[tree_sitter::Range]| {
        let mut parser = Parser::new();
        if parser.set_language(&g.language).is_err() || parser.set_included_ranges(ranges).is_err()
        {
            return;
        }
        if let Some(tree) = parser.parse(text, None) {
            out.push(Layer { grammar: g, tree });
        }
    };
    for (g, mut ranges) in combined {
        ranges.sort_by_key(|r| (r.start_byte, r.end_byte));
        ranges.dedup_by(|b, a| b.start_byte < a.end_byte);
        parse(g, &ranges);
    }
    for (g, range) in single {
        parse(g, &[range]);
    }
    out.sort_by_key(|l| l.tree.root_node().start_byte());
    out
}

fn grammar_for_injection(word: &str) -> Option<&'static Grammar> {
    grammar(fence_language(word))
}

/// The looks of `text`'s pieces: sorted, not overlapping, plain pieces left
/// out.
fn spans(
    grammar: &Grammar,
    tree: &Tree,
    layers: &[Layer],
    text: &str,
) -> Vec<(Range<usize>, Look)> {
    let mut items: Vec<(Range<usize>, Option<Look>)> = Vec::new();
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(&grammar.highlights, tree.root_node(), text.as_bytes());
    while let Some(m) = matches.next() {
        for cap in m.captures {
            let range = cap.node.byte_range();
            let look = grammar.looks[cap.index as usize];
            // A capture of the same range as the one before takes its look:
            // the first pattern wins.
            match items.last() {
                Some((last, last_look)) if *last == range => {
                    let l = *last_look;
                    items.push((range, l));
                }
                _ => items.push((range, look)),
            }
        }
    }
    // Injected languages are more specific than the host's: last, so they
    // win over broad captures (Markdown's fenced block as a literal).
    for layer in layers {
        let query = &layer.grammar.highlights;
        let mut cursor = QueryCursor::new();
        let mut matches = cursor.matches(query, layer.tree.root_node(), text.as_bytes());
        let mut last_end = 0usize;
        while let Some(m) = matches.next() {
            let overlap = query
                .property_settings(m.pattern_index)
                .iter()
                .any(|p| p.key.as_ref() == "highlight.allow-overlap");
            for cap in m.captures {
                let range = cap.node.byte_range();
                if !overlap && range.start < last_end {
                    continue;
                }
                if !overlap {
                    last_end = range.end;
                }
                items.push((range, layer.grammar.looks[cap.index as usize]));
            }
        }
    }
    let styled: Vec<(Range<usize>, Look)> = items
        .into_iter()
        .filter_map(|(r, l)| Some((r, l?)))
        .filter(|(r, _)| !r.is_empty() && r.end <= text.len())
        .collect();
    flatten(styled)
}

/// Overlapping looks made into pieces, a later look over an earlier one
/// where they overlap (Kit's `unique_styles`).
fn flatten(styles: Vec<(Range<usize>, Look)>) -> Vec<(Range<usize>, Look)> {
    let mut edges: Vec<(usize, bool, usize)> = Vec::with_capacity(styles.len() * 2);
    for (i, (r, _)) in styles.iter().enumerate() {
        edges.push((r.start, true, i));
        edges.push((r.end, false, i));
    }
    // Ends before starts at one place; otherwise the order they came in.
    edges.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let mut out: Vec<(Range<usize>, Look)> = Vec::new();
    let mut active: Vec<usize> = Vec::new();
    let mut at = 0usize;
    for (pos, start, i) in edges {
        if pos > at && !active.is_empty() {
            let look = active
                .iter()
                .fold(Look::default(), |acc, &i| acc.then(styles[i].1));
            if !look.is_plain() {
                match out.last_mut() {
                    Some((r, l)) if r.end == at && *l == look => r.end = pos,
                    _ => out.push((at..pos, look)),
                }
            }
        }
        if start {
            active.push(i);
        } else {
            active.retain(|&a| a != i);
        }
        at = pos;
    }
    out
}

/// Brackets coloured by depth, over the syntax's looks.
fn with_brackets(
    spans: Vec<(Range<usize>, Look)>,
    text: &str,
    lang: rainbow::Lang,
    tree: &Tree,
) -> Vec<(Range<usize>, Look)> {
    if text.len() > rainbow::LIMIT {
        return spans;
    }
    let marks = rainbow::brackets(text, lang, tree);
    if marks.is_empty() {
        return spans;
    }
    let mut all: Vec<(Range<usize>, Look)> = spans;
    all.extend(marks.iter().take(rainbow::MAX_MARKS).map(|m| {
        let ink = m
            .depth
            .map_or(Ink::Unmatched, |d| Ink::Bracket((d % 3) as u8));
        (m.at..m.at + 1, Look::ink(ink))
    }));
    // Sorted by start, a bracket after the syntax piece around it, so it
    // wins where they overlap.
    all.sort_by_key(|(r, _)| (r.start, std::cmp::Reverse(r.end)));
    flatten(all)
}

/// `text` coloured once, from scratch: (byte range, look) pieces.
pub fn highlight(language: &str, text: &str) -> Vec<(Range<usize>, Look)> {
    let Some(grammar) = grammar(language) else {
        return Vec::new();
    };
    let mut parser = Parser::new();
    if parser.set_language(&grammar.language).is_err() {
        return Vec::new();
    }
    let Some(tree) = parser.parse(text, None) else {
        return Vec::new();
    };
    let layers = layers(grammar, &tree, text);
    let found = spans(grammar, &tree, &layers, text);
    match grammar.rainbow {
        Some(lang) => with_brackets(found, text, lang, &tree),
        None => found,
    }
}

// ---- One editor's colouring ---------------------------------------------

/// A coloured piece of one line: its line and UTF-16 columns, as the
/// editor's positions count them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    pub line: u32,
    pub start: u32,
    pub end: u32,
    pub look: Look,
}

/// Byte pieces made into line pieces (a piece over several lines becomes
/// one per line, so the editor never looks far back for one).
pub fn pieces(text: &str, spans: &[(Range<usize>, Look)]) -> Vec<Piece> {
    let mut out = Vec::with_capacity(spans.len());
    // Line starts, walked forward as the spans are sorted.
    let mut line = 0u32;
    let mut line_start = 0usize;
    let col16 = |from: usize, to: usize| -> u32 {
        let s = &text[from..to];
        if s.is_ascii() {
            s.len() as u32
        } else {
            s.encode_utf16().count() as u32
        }
    };
    for (range, look) in spans {
        let (mut start, end) = (range.start, range.end.min(text.len()));
        if !text.is_char_boundary(start) || !text.is_char_boundary(end) {
            continue;
        }
        while start < end {
            // Move to the line holding `start`.
            while let Some(nl) = text[line_start..].find('\n') {
                if line_start + nl >= start {
                    break;
                }
                line_start += nl + 1;
                line += 1;
            }
            let line_end = text[line_start..]
                .find('\n')
                .map_or(text.len(), |n| line_start + n);
            let piece_end = end.min(line_end);
            if piece_end > start {
                out.push(Piece {
                    line,
                    start: col16(line_start, start),
                    end: col16(line_start, piece_end),
                    look: *look,
                });
            }
            if piece_end >= end {
                break;
            }
            // On past the line break.
            start = line_end + 1;
        }
    }
    out
}

/// One text's colouring kept between edits: the parser and its last tree,
/// so an edit reparses only what changed.
pub struct Colourer {
    grammar: &'static Grammar,
    parser: Parser,
    tree: Option<Tree>,
    text: String,
}

impl Colourer {
    pub fn new(language: &str) -> Option<Colourer> {
        let grammar = grammar(language)?;
        let mut parser = Parser::new();
        parser.set_language(&grammar.language).ok()?;
        Some(Colourer {
            grammar,
            parser,
            tree: None,
            text: String::new(),
        })
    }

    /// Colours `text`, reparsing from the last tree.
    pub fn update(&mut self, text: &str) -> Vec<Piece> {
        if let Some(tree) = &mut self.tree {
            match edit_between(&self.text, text) {
                Some(edit) => tree.edit(&edit),
                None if self.text == text => {}
                None => self.tree = None,
            }
        }
        self.text.clear();
        self.text.push_str(text);
        self.tree = self.parser.parse(text, self.tree.as_ref());
        let Some(tree) = &self.tree else {
            return Vec::new();
        };
        let layers = layers(self.grammar, tree, text);
        let mut found = spans(self.grammar, tree, &layers, text);
        if let Some(lang) = self.grammar.rainbow {
            found = with_brackets(found, text, lang, tree);
        }
        pieces(text, &found)
    }
}

/// The edit that makes `old` into `new`: what lies between their common
/// start and their common end. `None` when they are the same.
fn edit_between(old: &str, new: &str) -> Option<InputEdit> {
    if old == new {
        return None;
    }
    let (a, b) = (old.as_bytes(), new.as_bytes());
    let mut start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    while !old.is_char_boundary(start) || !new.is_char_boundary(start) {
        start -= 1;
    }
    let room = a.len().min(b.len()) - start;
    let mut tail = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take(room)
        .take_while(|(x, y)| x == y)
        .count();
    while !old.is_char_boundary(a.len() - tail) || !new.is_char_boundary(b.len() - tail) {
        tail -= 1;
    }
    let point = |s: &str, at: usize| {
        let before = &s[..at];
        let row = before.matches('\n').count();
        let column = at - before.rfind('\n').map_or(0, |n| n + 1);
        Point { row, column }
    };
    let (old_end, new_end) = (a.len() - tail, b.len() - tail);
    Some(InputEdit {
        start_byte: start,
        old_end_byte: old_end,
        new_end_byte: new_end,
        start_position: point(old, start),
        old_end_position: point(old, old_end),
        new_end_position: point(new, new_end),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The look of the first piece covering `word` in `text`.
    fn look_at(language: &str, text: &str, word: &str) -> Look {
        let at = text.find(word).expect("the word is in the text");
        highlight(language, text)
            .into_iter()
            .find(|(r, _)| r.start <= at && at < r.end)
            .map(|(_, l)| l)
            .unwrap_or_default()
    }

    #[test]
    fn every_language_builds() {
        for l in [
            "r",
            "python",
            "markdown",
            "markdown_inline",
            "bash",
            "yaml",
            "toml",
            "sql",
            "diff",
            "html",
            "css",
            "javascript",
            "json",
        ] {
            assert!(grammar(l).is_some(), "{l} builds");
        }
        assert!(grammar("fortran").is_none());
    }

    #[test]
    fn r_reads_as_xcode_colours_it() {
        let code = "library(dplyr)\nf <- function(x, n = 2) {\n  # twice\n  mean(x, na.rm = TRUE) + 1.5\n}\n";
        assert_eq!(
            look_at("r", code, "library"),
            Look::ink(Ink::Function).italic()
        );
        assert_eq!(
            look_at("r", code, "function"),
            Look::ink(Ink::Keyword).bold()
        );
        assert_eq!(look_at("r", code, "# twice"), Look::ink(Ink::Comment));
        assert_eq!(
            look_at("r", code, "na.rm"),
            Look::ink(Ink::Argument).italic()
        );
        assert_eq!(look_at("r", code, "1.5"), Look::ink(Ink::Number));
        assert_eq!(look_at("r", code, "TRUE"), Look::ink(Ink::Number));
    }

    #[test]
    fn python_reads_as_xcode_colours_it() {
        let code = "import numpy as np\nfrom os import path\ndef f(a):\n    return \"hi\" if a in b else g(key=1)\n";
        assert_eq!(
            look_at("python", code, "import"),
            Look::ink(Ink::Keyword).bold().italic()
        );
        assert_eq!(
            look_at("python", code, "def"),
            Look::ink(Ink::Keyword).bold()
        );
        assert_eq!(look_at("python", code, "\"hi\""), Look::ink(Ink::String));
        assert_eq!(
            look_at("python", code, "in b"),
            Look::ink(Ink::Keyword).bold()
        );
        assert_eq!(
            look_at("python", code, "key"),
            Look::ink(Ink::Argument).italic()
        );
    }

    #[test]
    fn markdown_colours_its_fenced_code_in_its_language() {
        let text =
            "# Title\n\nSome *words*.\n\n```r\nx <- c(1, 2)\n```\n\n```{python}\nimport os\n```\n";
        assert_eq!(
            look_at("markdown", text, "Title"),
            Look::ink(Ink::Heading).bold()
        );
        assert_eq!(look_at("markdown", text, "words"), Look::default().italic());
        assert_eq!(look_at("markdown", text, "1"), Look::ink(Ink::Number));
        assert_eq!(
            look_at("markdown", text, "import"),
            Look::ink(Ink::Keyword).bold().italic()
        );
    }

    #[test]
    fn brackets_take_colours_by_depth() {
        let code = "f(g(x[1]))";
        let at = |i: usize| {
            highlight("r", code)
                .into_iter()
                .find(|(r, _)| r.start <= i && i < r.end)
                .and_then(|(_, l)| l.ink)
        };
        assert_eq!(at(1), Some(Ink::Bracket(0)));
        assert_eq!(at(3), Some(Ink::Bracket(1)));
        assert_eq!(at(5), Some(Ink::Bracket(2)));
        assert_eq!(at(9), Some(Ink::Bracket(0)));
        assert_eq!(
            highlight("r", "x)").last().and_then(|(_, l)| l.ink),
            Some(Ink::Unmatched)
        );
    }

    #[test]
    fn pieces_are_per_line_in_utf16_columns() {
        let text = "a = \"\"\"é😀\nz\"\"\"\n";
        let found = highlight("python", text);
        let p = pieces(text, &found);
        let string: Vec<&Piece> = p
            .iter()
            .filter(|p| p.look.ink == Some(Ink::String))
            .collect();
        assert_eq!(
            string
                .iter()
                .map(|p| (p.line, p.start, p.end))
                .collect::<Vec<_>>(),
            vec![(0, 4, 10), (1, 0, 4)]
        );
    }

    #[test]
    fn an_edit_recolours_as_a_fresh_parse_does() {
        let mut c = Colourer::new("r").unwrap();
        c.update("x <- 1\ny <- 2\n");
        let edited = "x <- 1\ny <- \"two\" # a comment\n";
        let incremental = c.update(edited);
        assert_eq!(incremental, pieces(edited, &highlight("r", edited)));
        // A character of two bytes typed and taken out again.
        let incremental = c.update("x <- 1é\ny <- 2\n");
        assert_eq!(
            incremental,
            pieces("x <- 1é\ny <- 2\n", &highlight("r", "x <- 1é\ny <- 2\n"))
        );
    }

    #[test]
    fn classes_carry_both_appearances() {
        assert_eq!(
            Look::ink(Ink::Keyword).bold().class(),
            "text-[#9b2393] dark:text-[#fc5fa3] font-bold"
        );
        assert_eq!(Look::default().italic().class(), "italic");
    }

    proptest::proptest! {
        /// The edit found between two texts, spliced into the old one,
        /// gives the new one (`edit_between`;
        /// `docs/design/property-tests-plan.md`, section 3.6): it starts and
        /// ends on character boundaries, keeps their common start and end,
        /// and its rows and columns are the bytes' own.
        #[test]
        fn the_edit_between_two_texts_makes_the_old_into_the_new(
            old in "(TP53|GAPDH|\n|é|😀|\u{301}|x){0,10}",
            new in "(TP53|GAPDH|\n|é|😀|\u{301}|x){0,10}",
            splice in proptest::option::of((
                proptest::prelude::any::<proptest::sample::Index>(),
                proptest::prelude::any::<proptest::sample::Index>(),
                "(BRCA1|\n|é|🧬){0,3}",
            )),
        ) {
            // Often a real edit of the old text, else any other text.
            let new = match splice {
                Some((a, b, typed)) => {
                    let bounds: Vec<usize> =
                        old.char_indices().map(|(i, _)| i).chain([old.len()]).collect();
                    let (a, b) = (bounds[a.index(bounds.len())], bounds[b.index(bounds.len())]);
                    let (a, b) = (a.min(b), a.max(b));
                    format!("{}{typed}{}", &old[..a], &old[b..])
                }
                None => new,
            };
            let Some(edit) = edit_between(&old, &new) else {
                proptest::prop_assert_eq!(&old, &new);
                return Ok(());
            };
            proptest::prop_assert_ne!(&old, &new);
            let (start, old_end, new_end) = (edit.start_byte, edit.old_end_byte, edit.new_end_byte);
            proptest::prop_assert!(start <= old_end && start <= new_end);
            for (text, at) in [(&old, start), (&old, old_end), (&new, start), (&new, new_end)] {
                proptest::prop_assert!(text.is_char_boundary(at));
            }
            let spliced = format!("{}{}{}", &old[..start], &new[start..new_end], &old[old_end..]);
            proptest::prop_assert_eq!(&spliced, &new);
            let point = |text: &str, at: usize| {
                let before = &text[..at];
                Point {
                    row: before.matches('\n').count(),
                    column: before.len() - before.rfind('\n').map_or(0, |n| n + 1),
                }
            };
            proptest::prop_assert_eq!(edit.start_position, point(&old, start));
            proptest::prop_assert_eq!(edit.old_end_position, point(&old, old_end));
            proptest::prop_assert_eq!(edit.new_end_position, point(&new, new_end));
        }
    }
}
