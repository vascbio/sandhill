//! Completion items from the language servers and kernels, made ready for
//! the editor's list: mapped into a cell, ranked, R's templates kept as
//! snippets whose blanks Tab walks, other snippets made plain. The
//! pure parts of `app/src/editor/language/providers/completion_items.rs`,
//! unchanged but for the columns (UTF-16 here, as nsh counts them).

use std::collections::{HashMap, HashSet};

use lsp_types::{
    CompletionItem, CompletionItemKind, CompletionTextEdit, Documentation, InsertTextFormat,
    MarkupContent, MarkupKind, Position, Range, TextEdit,
};
use sandhill_proto::{CompletionReply, HelpPage};
use serde_json::{Value, json};

use super::doc::{Document, component_position};

/// Where a Python kernel item keeps the help topic its documentation is
/// asked for under.
pub const HELP_TOPIC: &str = "sandhill_help";

/// An accepted item's text, and where the caret goes in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Accept {
    pub start: usize,
    pub end: usize,
    pub text: String,
    pub cursor: usize,
}

/// IPython's experimental completion types (`function`, `class`…), by text.
fn kernel_kinds(metadata: &Value) -> HashMap<String, CompletionItemKind> {
    let Some(types) = metadata
        .get("_jupyter_types_experimental")
        .and_then(Value::as_array)
    else {
        return HashMap::new();
    };
    types
        .iter()
        .filter_map(|entry| {
            let kind = match entry.get("type")?.as_str()? {
                "function" => CompletionItemKind::FUNCTION,
                "class" => CompletionItemKind::CLASS,
                "module" => CompletionItemKind::MODULE,
                "keyword" => CompletionItemKind::KEYWORD,
                "instance" | "statement" | "param" => CompletionItemKind::VARIABLE,
                "property" => CompletionItemKind::PROPERTY,
                "path" => CompletionItemKind::FILE,
                _ => return None,
            };
            Some((entry.get("text")?.as_str()?.to_string(), kind))
        })
        .collect()
}

/// Plain-text documentation (ty sends docstrings so) as markdown, so its
/// code shows as code and its prose keeps its sections and entries.
pub fn plain_docs_as_markdown(item: &mut CompletionItem) {
    let plain = match &item.documentation {
        Some(Documentation::String(text)) => text.clone(),
        Some(Documentation::MarkupContent(content)) if content.kind == MarkupKind::PlainText => {
            content.value.clone()
        }
        _ => return,
    };
    item.documentation = Some(Documentation::MarkupContent(MarkupContent {
        kind: MarkupKind::Markdown,
        value: crate::editor::doc_text::docstring_markdown(&plain),
    }));
}

/// The kernel's matches as items. A Python item names its help topic: the
/// dotted name it completes (`sc.` + `AnnData`), asked once it is selected.
pub fn kernel_items(text: &str, reply: CompletionReply, python: bool) -> Vec<CompletionItem> {
    let kinds = kernel_kinds(&reply.metadata);
    let scalar_byte = |scalar| {
        text.char_indices()
            .nth(scalar)
            .map_or(text.len(), |(byte, _)| byte)
    };
    let start = scalar_byte(reply.cursor_start);
    let range = Range::new(
        component_position(text, start),
        component_position(text, scalar_byte(reply.cursor_end)),
    );
    let owner_start = text[..start]
        .char_indices()
        .rev()
        .take_while(|(_, ch)| ch.is_alphanumeric() || *ch == '_' || *ch == '.')
        .last()
        .map_or(start, |(at, _)| at);
    let owner = &text[owner_start..start];
    reply
        .matches
        .into_iter()
        .map(|label| CompletionItem {
            kind: kinds.get(&label).copied(),
            data: (python && !owner.starts_with(|ch: char| ch == '.' || ch.is_ascii_digit()))
                .then(|| json!({ HELP_TOPIC: format!("{owner}{label}") })),
            label: label.clone(),
            text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                range,
                new_text: label,
            })),
            ..Default::default()
        })
        .collect()
}

/// What an item's documentation is stored under: its label and the data
/// its source needs to find it again. Items without data can't be asked.
pub fn docs_key(item: &CompletionItem) -> Option<String> {
    Some(format!("{}\u{0}{}", item.label, item.data.as_ref()?))
}

/// An item's documentation as markdown, if it has any.
pub fn docs_markdown(item: &CompletionItem) -> Option<String> {
    let text = match item.documentation.as_ref()? {
        Documentation::String(text) => text.clone(),
        Documentation::MarkupContent(content) => content.value.clone(),
    };
    (!text.trim().is_empty()).then_some(text)
}

/// A Python help page as markdown: how it is called, then its docstring.
pub fn help_markdown(page: &HelpPage) -> Option<String> {
    let mut parts = vec![];
    if let Some(signature) = page.signature.as_deref().filter(|sig| !sig.is_empty()) {
        parts.push(crate::editor::doc_text::python_code_markdown(
            &crate::editor::doc_text::signature_lines(&page.topic, signature, 60),
        ));
    }
    if let Some(text) = page.text.as_deref().filter(|text| !text.trim().is_empty()) {
        parts.push(crate::editor::doc_text::docstring_markdown(text));
    }
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

/// Moves a server item into cell coordinates. A primary edit that leaves the
/// cell but spans the cursor (Ark's argument items can) replaces the word
/// being typed instead; one that misses the cursor drops the item.
pub fn map_completion(
    item: &mut CompletionItem,
    document: &Document,
    cell: usize,
    cursor: Position,
    token: Range,
) -> bool {
    let map = |range| document.component_range(cell, range);
    let spans = |range: Range| range.start <= cursor && cursor <= range.end;
    if let Some(edit) = &mut item.text_edit {
        match edit {
            CompletionTextEdit::Edit(edit) => {
                edit.range = match map(edit.range) {
                    Some(range) => range,
                    None if spans(edit.range) => token,
                    None => return false,
                };
            }
            CompletionTextEdit::InsertAndReplace(edit) => {
                match (map(edit.insert), map(edit.replace)) {
                    (Some(insert), Some(replace)) => {
                        edit.insert = insert;
                        edit.replace = replace;
                    }
                    _ if spans(edit.insert) || spans(edit.replace) => {
                        edit.insert = token;
                        edit.replace = token;
                    }
                    _ => return false,
                }
            }
        }
    } else {
        item.text_edit = Some(CompletionTextEdit::Edit(TextEdit {
            range: token,
            new_text: inserted_text(item).to_string(),
        }));
    }
    if let Some(edits) = &mut item.additional_text_edits {
        for edit in edits {
            let Some(range) = map(edit.range) else {
                return false;
            };
            edit.range = range;
        }
    }
    true
}

/// Fold same-cell import edits into the primary
/// replacement so accepting a suggestion never silently loses its imports.
/// A snippet primary keeps its syntax; the plain text around it is escaped.
pub fn coalesce_edits(item: &mut CompletionItem, text: &str) -> bool {
    let Some(edits) = item.additional_text_edits.take() else {
        return true;
    };
    if edits.is_empty() {
        return true;
    }
    let primary = match &item.text_edit {
        Some(CompletionTextEdit::Edit(edit)) => edit.clone(),
        Some(CompletionTextEdit::InsertAndReplace(edit)) => TextEdit {
            range: edit.replace,
            new_text: edit.new_text.clone(),
        },
        None => return false,
    };
    let snippet = item.insert_text_format == Some(InsertTextFormat::SNIPPET);
    let plain = |text: &str| {
        if snippet {
            text.replace('\\', "\\\\")
                .replace('$', "\\$")
                .replace('}', "\\}")
        } else {
            text.to_string()
        }
    };
    let mut edits: Vec<(TextEdit, bool)> = edits.into_iter().map(|edit| (edit, false)).collect();
    edits.push((primary, true));
    edits.sort_by_key(|(edit, _)| edit.range.start);
    if edits
        .windows(2)
        .any(|pair| pair[0].0.range.end > pair[1].0.range.start)
    {
        return false;
    }
    let offset = |position| component_byte(text, position);
    let range = Range::new(
        edits.first().unwrap().0.range.start,
        edits.last().unwrap().0.range.end,
    );
    let mut cursor = offset(range.start);
    let mut replacement = String::new();
    for (edit, primary) in edits {
        let start = offset(edit.range.start);
        let end = offset(edit.range.end);
        if start < cursor || end < start {
            return false;
        }
        replacement.push_str(&plain(&text[cursor..start]));
        if primary {
            replacement.push_str(&edit.new_text);
        } else {
            replacement.push_str(&plain(&edit.new_text));
        }
        cursor = end;
    }
    item.text_edit = Some(CompletionTextEdit::Edit(TextEdit {
        range,
        new_text: replacement,
    }));
    true
}

/// The byte at a cell's own position (line, UTF-16 column) of `text`.
fn component_byte(text: &str, position: Position) -> usize {
    super::doc::position_byte(text, position)
}

/// Where the name being typed at `offset` starts; R names include dots.
pub fn word_start(text: &str, offset: usize, r: bool) -> usize {
    text[..offset]
        .char_indices()
        .rev()
        .take_while(|(_, ch)| ch.is_alphanumeric() || *ch == '_' || (r && *ch == '.'))
        .last()
        .map_or(offset, |(byte, _)| byte)
}

fn inserted_text(item: &CompletionItem) -> &str {
    match &item.text_edit {
        Some(CompletionTextEdit::Edit(edit)) => &edit.new_text,
        Some(CompletionTextEdit::InsertAndReplace(edit)) => &edit.new_text,
        None => item.insert_text.as_deref().unwrap_or(&item.label),
    }
}

/// Where the item's replacement starts, when that is on the cursor's line.
fn edit_start(item: &CompletionItem, text: &str, offset: usize) -> Option<usize> {
    let range = match item.text_edit.as_ref()? {
        CompletionTextEdit::Edit(edit) => edit.range,
        CompletionTextEdit::InsertAndReplace(edit) => edit.insert,
    };
    Some(component_byte(text, range.start))
        .filter(|start| *start <= offset && !text[*start..offset].contains('\n'))
}

/// `organism = ` (Ark) or `axis=` (`ty`, the kernel): a call's argument.
fn is_argument(text: &str) -> bool {
    text.trim_end()
        .strip_suffix('=')
        .map(str::trim_end)
        .is_some_and(|name| {
            !name.is_empty()
                && name
                    .chars()
                    .all(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '.'))
        })
}

/// How `query` matches `name`, best first: exact-case prefix, any-case
/// prefix, word starts (`rN` → `rowNames`), then any subsequence.
fn match_tier(query: &str, name: &str) -> Option<u8> {
    if name.starts_with(query) {
        return Some(0);
    }
    let lower = |text: &str| {
        text.chars()
            .flat_map(char::to_lowercase)
            .collect::<Vec<_>>()
    };
    let (typed, name_lower) = (lower(query), lower(name));
    if name_lower.starts_with(&typed) {
        return Some(1);
    }
    let typed: Vec<char> = typed
        .into_iter()
        .filter(|ch| ch.is_alphanumeric())
        .collect();
    if typed.is_empty() {
        return None;
    }
    if abbreviates(&typed, &words(name)) {
        return Some(2);
    }
    let mut rest = name_lower.iter();
    typed
        .iter()
        .all(|ch| rest.any(|candidate| candidate == ch))
        .then_some(3)
}

/// A name's lowercase words: split at punctuation and lower-to-upper case.
fn words(name: &str) -> Vec<Vec<char>> {
    let mut words: Vec<Vec<char>> = Vec::new();
    let mut previous: Option<char> = None;
    for ch in name.chars() {
        if !ch.is_alphanumeric() {
            previous = None;
            continue;
        }
        if previous.is_none_or(|previous| ch.is_uppercase() && !previous.is_uppercase()) {
            words.push(Vec::new());
        }
        if let Some(word) = words.last_mut() {
            word.extend(ch.to_lowercase());
        }
        previous = Some(ch);
    }
    words
}

/// Whether `typed` reads as prefixes of successive words, in order.
fn abbreviates(typed: &[char], words: &[Vec<char>]) -> bool {
    if typed.is_empty() {
        return true;
    }
    words.iter().enumerate().any(|(at, word)| {
        let common = word.iter().zip(typed).take_while(|(a, b)| a == b).count();
        (1..=common)
            .rev()
            .any(|take| abbreviates(&typed[take..], &words[at + 1..]))
    })
}

/// Keeps the items that match what is typed and orders them by match
/// quality; a call's arguments (in `library(`, packages) come first among
/// prefix matches and among looser ones; then the server's `sortText`, then
/// shorter names. One item per resulting text, the language server's first.
pub fn rank(
    items: Vec<CompletionItem>,
    text: &str,
    offset: usize,
    start: usize,
    call: bool,
    library: bool,
) -> Vec<CompletionItem> {
    let mut seen = HashSet::new();
    let mut ranked: Vec<_> = items
        .into_iter()
        .filter_map(|item| {
            let from = edit_start(&item, text, offset).unwrap_or(start);
            let line = text[..from].rfind('\n').map_or(0, |at| at + 1);
            let inserted = inserted_text(&item);
            // Ark's `library($0)` and the kernel's `library` are one item.
            let plain = match item.insert_text_format {
                Some(InsertTextFormat::SNIPPET) => snippet_text(inserted).0,
                _ => inserted.to_string(),
            };
            let plain = plain.strip_suffix("()").unwrap_or(&plain);
            if !seen.insert(format!("{}{plain}", &text[line..from])) {
                return None;
            }
            // An item that only inserts at the cursor (Ark's `...`) still has
            // to match the name typed before it.
            let query = &text[from.min(start)..offset];
            let name = item.filter_text.as_deref().unwrap_or(&item.label);
            let tier = match_tier(query, name).or_else(|| {
                let word = query.trim_start_matches(|ch: char| !ch.is_alphanumeric() && ch != '_');
                (word.len() < query.len())
                    .then(|| match_tier(word, name))
                    .flatten()
            })?;
            let first = if library {
                item.kind == Some(CompletionItemKind::MODULE)
            } else {
                call && (is_argument(&item.label) || is_argument(inserted))
            };
            Some(((tier >= 2, !first, tier), item))
        })
        .collect();
    ranked.sort_by(|(left, a), (right, b)| {
        left.cmp(right)
            // LSP: an item without `sortText` sorts by its label.
            .then_with(|| {
                let a_order = a.sort_text.as_deref().unwrap_or(&a.label);
                a_order.cmp(b.sort_text.as_deref().unwrap_or(&b.label))
            })
            .then_with(|| a.label.len().cmp(&b.label.len()))
            .then_with(|| a.label.cmp(&b.label))
    });
    let mut ranked: Vec<CompletionItem> = ranked.into_iter().map(|(_, item)| item).collect();
    templates_first(&mut ranked, &text[start.min(offset)..offset]);
    ranked
}

/// Moves each template (Ark's `for`, `if`...) just before the keyword of
/// the same name, which Ark may sort ahead of it (both are `4-for`); and
/// a template named exactly what was `typed` to the top, its keyword
/// next, so `for` and Return give the loop. Ark sorts every package and
/// function ahead of its keywords and templates (`3-1-forcats`,
/// `4-1-format`, `4-for`), which left `for` last of about a hundred
/// (2026-12-04, `docs/design/completion-blanks-plan.md`).
fn templates_first(items: &mut Vec<CompletionItem>, typed: &str) {
    let mut at = 0;
    while at < items.len() {
        let keyword = (items[at].kind == Some(CompletionItemKind::SNIPPET))
            .then(|| {
                items[..at].iter().position(|other| {
                    other.kind == Some(CompletionItemKind::KEYWORD)
                        && other.label == items[at].label
                })
            })
            .flatten();
        if let Some(keyword) = keyword {
            let template = items.remove(at);
            items.insert(keyword, template);
        }
        at += 1;
    }
    let named = |item: &CompletionItem, kind| item.kind == Some(kind) && item.label == typed;
    if !typed.is_empty()
        && let Some(at) = items
            .iter()
            .position(|item| named(item, CompletionItemKind::SNIPPET))
    {
        let template = items.remove(at);
        items.insert(0, template);
        if let Some(at) = items
            .iter()
            .position(|item| named(item, CompletionItemKind::KEYWORD))
        {
            let keyword = items.remove(at);
            items.insert(1, keyword);
        }
    }
}

/// Moves the names the user has, in the Variables pane or assigned in the
/// file, ahead of everything else, keeping [`rank`]'s order within each
/// group (Juanjose, 2026-11-16).
pub fn variables_first(items: &mut [CompletionItem], names: &HashSet<String>) {
    items.sort_by_key(|item| !names.contains(item.label.as_str()));
}

/// The names `code` assigns: `x <- …`, `x = …`, `… -> x`, `a, b = …`,
/// `def x`, `class x`, `import … as x`, `from m import x`, loop and `with`
/// variables. Line by line, as written; good enough to order a menu.
pub fn assigned_names(code: &str, r: bool) -> HashSet<String> {
    let name_end = |s: &str| {
        s.find(|c: char| !(c.is_alphanumeric() || c == '_' || (r && c == '.')))
            .unwrap_or(s.len())
    };
    let whole = |s: &str| {
        let s = s
            .trim()
            .trim_start_matches('*')
            .trim_matches(['(', ')', '[', ']', ' ']);
        let s = if r { s.trim_matches('`') } else { s };
        // An annotated Python name, `x: int`.
        let s = s.split(':').next().unwrap_or(s).trim();
        (!s.is_empty() && name_end(s) == s.len() && !s.starts_with(|c: char| c.is_ascii_digit()))
            .then(|| s.to_string())
    };
    let mut names = HashSet::new();
    let add_all = |list: &str, names: &mut HashSet<String>| {
        names.extend(list.split(',').filter_map(whole));
    };
    for line in code.lines() {
        let line = line.trim();
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let word = |prefix: &str| {
            line.strip_prefix(prefix)
                .map(|rest| &rest[..name_end(rest)])
        };
        if !r {
            for prefix in ["def ", "async def ", "class "] {
                if let Some(name) = word(prefix).filter(|n| !n.is_empty()) {
                    names.insert(name.to_string());
                }
            }
            if let Some(rest) = line.strip_prefix("import ") {
                for part in rest.split(',') {
                    let part = part.trim();
                    let name = match part.split_once(" as ") {
                        Some((_, alias)) => alias,
                        None => part.split('.').next().unwrap_or(part),
                    };
                    names.extend(whole(name));
                }
            }
            if let Some((_, rest)) = line
                .strip_prefix("from ")
                .and_then(|l| l.split_once(" import "))
            {
                for part in rest.trim_matches(['(', ')']).split(',') {
                    let part = part.trim();
                    names.extend(whole(part.split_once(" as ").map_or(part, |(_, a)| a)));
                }
            }
            if (line.starts_with("with ") || line.starts_with("except "))
                && let Some((_, alias)) = line.rsplit_once(" as ")
            {
                names.extend(whole(alias.trim_end_matches(':')));
            }
        }
        if let Some(rest) = line.strip_prefix(if r { "for (" } else { "for " })
            && let Some((targets, _)) = rest.split_once(" in ")
        {
            add_all(targets, &mut names);
        }
        if r {
            if let Some((left, _)) = line.split_once("<-") {
                names.extend(whole(left.trim_end_matches('<')));
            }
            if let Some((_, right)) = line.rsplit_once("->") {
                names.extend(whole(right.trim_start_matches('>')));
            }
        }
        // `x = …` at the line's top level, not `==`, `<=`, `!=` or `f(a = 1)`.
        let bytes = line.as_bytes();
        let mut depth = 0i32;
        for (at, &b) in bytes.iter().enumerate() {
            match b {
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => depth -= 1,
                b'"' | b'\'' => break,
                b'=' if depth == 0 => {
                    let before = at.checked_sub(1).map(|i| bytes[i]);
                    let after = bytes.get(at + 1).copied();
                    if after != Some(b'=')
                        && !matches!(
                            before,
                            Some(
                                b'=' | b'<'
                                    | b'>'
                                    | b'!'
                                    | b'+'
                                    | b'-'
                                    | b'*'
                                    | b'/'
                                    | b'%'
                                    | b'|'
                                    | b'&'
                                    | b':'
                            )
                        )
                    {
                        add_all(&line[..at], &mut names);
                    }
                    break;
                }
                _ => {}
            }
        }
    }
    names
}

/// Whether typing `inserted` after `line` (the current line up to it)
/// should ask for completions: `$ @ . [ :: ( ,` and every letter of a name,
/// from the first (`pauses` may hold the first two back); not in numbers
/// or comments.
pub fn trigger(line: &str, inserted: &str) -> bool {
    let Some(last) = inserted.chars().last() else {
        return false;
    };
    let typed = format!("{line}{inserted}");
    if in_comment(&typed) {
        return roxygen_tag(&typed);
    }
    let numeric = |text: &str| {
        text.chars()
            .rev()
            .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
            .last()
            .is_some_and(|first| first.is_ascii_digit())
    };
    match last {
        '$' | '@' | '[' | '(' | ',' => true,
        ':' => typed.ends_with("::"),
        '.' => !numeric(&typed[..typed.len() - 1]),
        ch if ch.is_alphanumeric() || ch == '_' => !numeric(&typed),
        _ => false,
    }
}

/// Whether `typed` (a line up to the caret) ends in a roxygen tag being
/// typed: `@` in a `#'` line, after a space or the `#'`, and the letters
/// after it. Ark offers the installed roxygen2's tags there; other
/// comments stay quiet.
fn roxygen_tag(typed: &str) -> bool {
    let Some(rest) = typed.trim_start().strip_prefix("#'") else {
        return false;
    };
    let before_word = rest.trim_end_matches(|ch: char| ch.is_alphanumeric() || ch == '_');
    before_word
        .strip_suffix('@')
        .is_some_and(|before| before.chars().next_back().is_none_or(char::is_whitespace))
}

fn in_comment(line: &str) -> bool {
    let mut quote = None;
    let mut escaped = false;
    for ch in line.chars() {
        match quote {
            Some(_) if escaped => escaped = false,
            Some(_) if ch == '\\' => escaped = true,
            Some(close) if ch == close => quote = None,
            Some(_) => {}
            None if ch == '#' => return true,
            None if matches!(ch, '"' | '\'' | '`') => quote = Some(ch),
            None => {}
        }
    }
    false
}

/// Whether a letter typed after `line` waits for a pause before the menu:
/// the first two letters of a word, unless the word follows `. $ @ :: ( , [`
/// (`np.l` refines at once). Tab skips the wait.
pub fn pauses(line: &str, inserted: &str) -> bool {
    if !inserted
        .chars()
        .last()
        .is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
    {
        return false;
    }
    let typed = format!("{line}{inserted}");
    let word: Vec<char> = typed
        .chars()
        .rev()
        .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
        .collect();
    if word.len() >= 3 {
        return false;
    }
    let bytes: usize = word.iter().map(|ch| ch.len_utf8()).sum();
    let before = typed[..typed.len() - bytes].trim_end_matches([' ', '\t']);
    !(before.ends_with(['.', '$', '@', '(', ',', '[']) || before.ends_with("::"))
}

/// A snippet's text without its syntax, and the cursor's byte in it: at
/// `$0`, else at the lowest-numbered tab stop. Placeholders keep their
/// default, choices their first option, variables their default (if any).
fn snippet_text(snippet: &str) -> (String, Option<usize>) {
    let (text, stops) = snippet_stops(snippet);
    let cursor = stops
        .iter()
        .find(|(stop, _)| *stop == 0)
        .or_else(|| stops.iter().filter(|(stop, _)| *stop > 0).min())
        .map(|(_, byte)| *byte);
    (text, cursor)
}

/// A snippet's text without its syntax, and its tab stops: each one's
/// number and byte in the text.
fn snippet_stops(snippet: &str) -> (String, Vec<(u32, usize)>) {
    let chars: Vec<char> = snippet.chars().collect();
    let mut text = String::new();
    let mut stops = Vec::new();
    let mut at = 0;
    snippet_part(&chars, &mut at, &mut text, &mut stops, false);
    (text, stops)
}

/// Whether a snippet has blanks to Tab through: a stop other than `$0`.
/// Ark's `library($0)`, `else` and `repeat` have none.
fn has_blanks(snippet: &str) -> bool {
    snippet_stops(snippet).1.iter().any(|(stop, _)| *stop > 0)
}

/// A snippet written at a line indented `indent`: each line after the
/// first starts with that indent, and each tab starting a line becomes one
/// indent step `step` (Ark writes its templates' bodies with `\t`).
pub fn indent_snippet(snippet: &str, indent: &str, step: &str) -> String {
    let mut out = String::with_capacity(snippet.len());
    for (n, line) in snippet.split('\n').enumerate() {
        if n == 0 {
            out.push_str(line);
            continue;
        }
        let body = line.trim_start_matches('\t');
        out.push('\n');
        out.push_str(indent);
        out.push_str(&step.repeat(line.len() - body.len()));
        out.push_str(body);
    }
    out
}

/// A template's documentation: the code it writes, its blanks as their
/// names, in place of Ark's (the snippet's own syntax).
fn template_docs(snippet: &str, step: &str) -> Documentation {
    let (code, _) = snippet_text(&indent_snippet(snippet, "", step));
    Documentation::MarkupContent(MarkupContent {
        kind: MarkupKind::Markdown,
        value: format!("```r\n{code}\n```"),
    })
}

/// Text up to the end of `chars` (or a placeholder's `}` when `nested`).
fn snippet_part(
    chars: &[char],
    at: &mut usize,
    text: &mut String,
    stops: &mut Vec<(u32, usize)>,
    nested: bool,
) {
    while let Some(&ch) = chars.get(*at) {
        match ch {
            '\\' if matches!(chars.get(*at + 1), Some('$' | '}' | '\\')) => {
                text.push(chars[*at + 1]);
                *at += 2;
            }
            '}' if nested => {
                *at += 1;
                return;
            }
            '$' => {
                *at += 1;
                if !snippet_element(chars, at, text, stops) {
                    text.push('$');
                }
            }
            _ => {
                text.push(ch);
                *at += 1;
            }
        }
    }
}

/// `$1`, `${1}`, `${1:default}`, `${1|a,b|}`, `$name`, `${name:default}`
/// after a `$`; false (nothing consumed) when it is a literal `$`.
fn snippet_element(
    chars: &[char],
    at: &mut usize,
    text: &mut String,
    stops: &mut Vec<(u32, usize)>,
) -> bool {
    let start = *at;
    let scan = |at: &mut usize, keep: fn(&char) -> bool| {
        let from = *at;
        while chars.get(*at).is_some_and(keep) {
            *at += 1;
        }
        chars[from..*at].iter().collect::<String>()
    };
    let name_start = |ch: &char| ch.is_ascii_alphabetic() || *ch == '_';
    let name_char = |ch: &char| ch.is_ascii_alphanumeric() || *ch == '_';
    match chars.get(*at) {
        Some(ch) if ch.is_ascii_digit() => {
            let stop = scan(at, char::is_ascii_digit).parse().unwrap_or(u32::MAX);
            stops.push((stop, text.len()));
            true
        }
        Some(ch) if name_start(ch) => {
            scan(at, name_char);
            true
        }
        Some('{') => {
            *at += 1;
            let stop = match chars.get(*at) {
                Some(ch) if ch.is_ascii_digit() => {
                    Some(scan(at, char::is_ascii_digit).parse().unwrap_or(u32::MAX))
                }
                Some(ch) if name_start(ch) => {
                    scan(at, name_char);
                    None
                }
                _ => {
                    *at = start;
                    return false;
                }
            };
            match chars.get(*at) {
                Some('}' | ':') => {}
                Some('|') if stop.is_some() => {}
                _ => {
                    *at = start;
                    return false;
                }
            }
            if let Some(stop) = stop {
                stops.push((stop, text.len()));
            }
            match chars[*at] {
                '}' => *at += 1,
                ':' => {
                    *at += 1;
                    snippet_part(chars, at, text, stops, true);
                }
                _ => {
                    *at += 1;
                    let mut first = true;
                    while let Some(&ch) = chars.get(*at) {
                        match ch {
                            '\\' if matches!(
                                chars.get(*at + 1),
                                Some(',' | '|' | '\\' | '$' | '}')
                            ) =>
                            {
                                if first {
                                    text.push(chars[*at + 1]);
                                }
                                *at += 2;
                                continue;
                            }
                            ',' => first = false,
                            '|' if chars.get(*at + 1) == Some(&'}') => {
                                *at += 2;
                                break;
                            }
                            _ if first => text.push(ch),
                            _ => {}
                        }
                        *at += 1;
                    }
                }
            }
            true
        }
        _ => false,
    }
}

/// Makes an item ready to insert and says where the cursor belongs:
///
/// - an R template (Ark's `for`, `if`, `while`, `fun`, a roxygen tag with a
///   template) stays a snippet of kind snippet, for the editor to walk its
///   blanks with Tab, the first selected; it has no cursor of its own;
/// - other snippets become plain text (`else`, `repeat`, Ark's
///   `library($0)`, Python's), the cursor where their `$0` was;
/// - a snippet's new lines take the line's indent, and the tab starting
///   one an indent step (R 2 spaces, Python 4);
/// - a Python function, method or constructor gets `()` (not in `import`,
///   `def`, `class` or decorator lines); none adds `()` before an existing
///   `(`.
pub fn finish(item: &mut CompletionItem, text: &str, python: bool) -> Option<Accept> {
    let range = match item.text_edit.as_ref()? {
        CompletionTextEdit::Edit(edit) => edit.range,
        CompletionTextEdit::InsertAndReplace(edit) => edit.replace,
    };
    let start = component_byte(text, range.start);
    let end = component_byte(text, range.end).max(start);
    let next = text[end..].chars().next();
    let line = &text[text[..start].rfind('\n').map_or(0, |at| at + 1)..start];
    let (mut plain, mut cursor) = if item.insert_text_format == Some(InsertTextFormat::SNIPPET) {
        let indent: String = line
            .chars()
            .take_while(|ch| matches!(ch, ' ' | '\t'))
            .collect();
        let step = if python { "    " } else { "  " };
        let snippet = indent_snippet(inserted_text(item), &indent, step);
        if item.kind == Some(CompletionItemKind::SNIPPET) {
            item.documentation = Some(template_docs(inserted_text(item), step));
        }
        if !python && has_blanks(&snippet) {
            // Roxygen's tags come without a kind.
            item.kind = Some(CompletionItemKind::SNIPPET);
            set_new_text(item, &snippet);
            return None;
        }
        item.insert_text_format = Some(InsertTextFormat::PLAIN_TEXT);
        snippet_text(&snippet)
    } else {
        (inserted_text(item).to_string(), None)
    };
    if python
        && cursor.is_none()
        && matches!(
            item.kind,
            Some(
                CompletionItemKind::FUNCTION
                    | CompletionItemKind::METHOD
                    | CompletionItemKind::CONSTRUCTOR
            )
        )
        && !plain.contains('(')
        && !next.is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
        && !["import ", "from ", "def ", "class ", "@"]
            .iter()
            .any(|prefix| line.trim_start().starts_with(prefix))
    {
        plain.push_str("()");
        cursor = Some(plain.len() - 1);
    }
    if next == Some('(') && plain.ends_with("()") && cursor == Some(plain.len() - 1) {
        plain.truncate(plain.len() - 2);
        cursor = None;
    }
    set_new_text(item, &plain);
    let cursor = cursor.filter(|cursor| *cursor < plain.len())?;
    Some(Accept {
        start,
        end,
        text: plain,
        cursor,
    })
}

/// What accepting `item` writes.
fn set_new_text(item: &mut CompletionItem, text: &str) {
    match item.text_edit.as_mut() {
        Some(CompletionTextEdit::Edit(edit)) => text.clone_into(&mut edit.new_text),
        Some(CompletionTextEdit::InsertAndReplace(edit)) => text.clone_into(&mut edit.new_text),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ark's item for `label` with `snippet`, over the word ending at the
    /// end of `text`'s only line.
    fn ark(
        label: &str,
        kind: Option<CompletionItemKind>,
        snippet: &str,
        text: &str,
    ) -> CompletionItem {
        let end = text.encode_utf16().count() as u32;
        let start = word_start(text, text.len(), true).min(text.len());
        let start = text[..start].encode_utf16().count() as u32;
        CompletionItem {
            label: label.into(),
            kind,
            insert_text_format: Some(InsertTextFormat::SNIPPET),
            text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                range: Range::new(Position::new(0, start), Position::new(0, end)),
                new_text: snippet.into(),
            })),
            ..Default::default()
        }
    }

    fn new_text(item: &CompletionItem) -> &str {
        inserted_text(item)
    }

    #[test]
    fn templates_keep_their_blanks_and_take_the_lines_indent() {
        let mut item = ark(
            "for",
            Some(CompletionItemKind::SNIPPET),
            "for (${1:variable} in ${2:vector}) {\n\t${0}\n}",
            "  fo",
        );
        assert_eq!(finish(&mut item, "  fo", false), None);
        assert_eq!(item.kind, Some(CompletionItemKind::SNIPPET));
        assert_eq!(item.insert_text_format, Some(InsertTextFormat::SNIPPET));
        assert_eq!(
            new_text(&item),
            "for (${1:variable} in ${2:vector}) {\n    ${0}\n  }"
        );
        // Its documentation is the code it writes, not Ark's syntax.
        assert_eq!(
            docs_markdown(&item).as_deref(),
            Some("```r\nfor (variable in vector) {\n  \n}\n```")
        );
    }

    #[test]
    fn else_repeat_and_calls_stay_plain_with_the_caret_placed() {
        let mut item = ark(
            "else",
            Some(CompletionItemKind::SNIPPET),
            "else {\n\t${0}\n}",
            "els",
        );
        let accept = finish(&mut item, "els", false).unwrap();
        assert_eq!(accept.text, "else {\n  \n}");
        assert_eq!(&accept.text[accept.cursor..], "\n}");
        assert_eq!(item.insert_text_format, Some(InsertTextFormat::PLAIN_TEXT));
        let mut item = ark(
            "library",
            Some(CompletionItemKind::FUNCTION),
            "library($0)",
            "libr",
        );
        let accept = finish(&mut item, "libr", false).unwrap();
        assert_eq!((accept.text.as_str(), accept.cursor), ("library()", 8));
        assert_eq!(item.kind, Some(CompletionItemKind::FUNCTION));
    }

    #[test]
    fn roxygen_tags_with_a_template_become_snippets() {
        let text = "#' @pa";
        let mut item = ark("param", None, "param ${1:name} ${2:description}", text);
        assert_eq!(finish(&mut item, text, false), None);
        assert_eq!(item.kind, Some(CompletionItemKind::SNIPPET));
        assert_eq!(new_text(&item), "param ${1:name} ${2:description}");
        // A new line in a tag's template is continued with `#' `.
        assert_eq!(
            indent_snippet("section ${1:title}:\n#' ${0}", "", "  "),
            "section ${1:title}:\n#' ${0}"
        );
    }

    #[test]
    fn python_snippets_stay_plain() {
        let mut item = ark("f", Some(CompletionItemKind::SNIPPET), "f(${1:x})", "f");
        let accept = finish(&mut item, "f", true).unwrap();
        assert_eq!(accept.text, "f(x)");
    }

    #[test]
    fn a_template_comes_before_its_keyword() {
        let item = |label: &str, kind| CompletionItem {
            label: label.into(),
            kind: Some(kind),
            ..Default::default()
        };
        let mut items = vec![
            item("for", CompletionItemKind::KEYWORD),
            item("format", CompletionItemKind::FUNCTION),
            item("for", CompletionItemKind::SNIPPET),
            item("fun", CompletionItemKind::SNIPPET),
        ];
        templates_first(&mut items, "fo");
        let order: Vec<_> = items
            .iter()
            .map(|i| {
                (
                    i.label.as_str(),
                    i.kind == Some(CompletionItemKind::SNIPPET),
                )
            })
            .collect();
        assert_eq!(
            order,
            [
                ("for", true),
                ("for", false),
                ("format", false),
                ("fun", true)
            ]
        );
    }

    /// As Ark 0.1.252 sorts them: packages `3-1-`, functions `4-1-`,
    /// keywords and templates `4-`, so `for` came after every `fo…` name.
    #[test]
    fn the_template_named_what_was_typed_comes_first() {
        let item = |label: &str, kind, sort: &str, insert: &str| CompletionItem {
            label: label.into(),
            kind: Some(kind),
            sort_text: Some(sort.into()),
            insert_text: Some(insert.into()),
            insert_text_format: insert.contains('$').then_some(InsertTextFormat::SNIPPET),
            ..Default::default()
        };
        let items = vec![
            item(
                "force",
                CompletionItemKind::FUNCTION,
                "4-1-force",
                "force($0)",
            ),
            item(
                "forcats",
                CompletionItemKind::MODULE,
                "3-1-forcats",
                "forcats::",
            ),
            item(
                "for",
                CompletionItemKind::SNIPPET,
                "4-for",
                "for (${1:variable} in ${2:vector}) {\n\t${0}\n}",
            ),
            item(
                "format",
                CompletionItemKind::FUNCTION,
                "4-1-format",
                "format($0)",
            ),
            item("for", CompletionItemKind::KEYWORD, "4-for", "for"),
        ];
        let order = |typed: &str| -> Vec<(String, bool)> {
            rank(items.clone(), typed, typed.len(), 0, false, false)
                .iter()
                .map(|i| (i.label.clone(), i.kind == Some(CompletionItemKind::SNIPPET)))
                .collect()
        };
        let owned = |list: &[(&str, bool)]| -> Vec<(String, bool)> {
            list.iter().map(|(l, s)| (l.to_string(), *s)).collect()
        };
        assert_eq!(
            order("for"),
            owned(&[
                ("for", true),
                ("for", false),
                ("forcats", false),
                ("force", false),
                ("format", false)
            ])
        );
        // Not yet the whole name: Ark's order, the template before its
        // keyword.
        assert_eq!(
            order("fo"),
            owned(&[
                ("forcats", false),
                ("force", false),
                ("format", false),
                ("for", true),
                ("for", false)
            ])
        );
    }

    #[test]
    fn at_opens_the_tags_in_roxygen_lines_only() {
        assert!(trigger("#' ", "@"));
        assert!(trigger("  #' @pa", "r"));
        assert!(trigger("#'", "@"));
        assert!(!pauses("#' @", "p"));
        // Other comments, and `@` inside a word, stay quiet.
        assert!(!trigger("# ", "@"));
        assert!(!trigger("#' an email@", "x"));
        assert!(!trigger("#' text", "s"));
        // Code is as before.
        assert!(trigger("obj", "@"));
    }

    mod exact {
        use super::*;
        use proptest::prelude::*;

        /// Ark's templates, each with its keyword.
        const TEMPLATES: [(&str, &str); 4] = [
            ("for", "for (${1:variable} in ${2:vector}) {\n\t${0}\n}"),
            ("if", "if (${1:condition}) {\n\t${0}\n}"),
            ("while", "while (${1:condition}) {\n\t${0}\n}"),
            ("function", "function(${1:arguments}) {\n\t${0}\n}"),
        ];
        /// Other names that start like them.
        const OTHERS: [&str; 10] = [
            "forcats",
            "force",
            "format",
            "formula",
            "ifelse",
            "if_else",
            "identity",
            "whisker",
            "functional",
            "fun",
        ];

        fn item(
            label: &str,
            kind: CompletionItemKind,
            sort: String,
            insert: &str,
        ) -> CompletionItem {
            CompletionItem {
                label: label.into(),
                kind: Some(kind),
                sort_text: Some(sort),
                insert_text: Some(insert.into()),
                insert_text_format: insert.contains('$').then_some(InsertTextFormat::SNIPPET),
                ..Default::default()
            }
        }

        /// Ark's way of sorting (`3-1-forcats`, `4-1-format`, `4-for`), or
        /// any other.
        fn sort() -> impl Strategy<Value = String> {
            prop_oneof![
                prop::sample::select(vec!["3-1-", "4-1-", "4-", "0-"]).prop_map(String::from),
                "[0-9a-z-]{0,6}",
            ]
        }

        fn other() -> impl Strategy<Value = CompletionItem> {
            (
                prop::sample::select(OTHERS.to_vec()),
                prop::sample::select(vec![
                    CompletionItemKind::MODULE,
                    CompletionItemKind::FUNCTION,
                    CompletionItemKind::VARIABLE,
                ]),
                sort(),
            )
                .prop_map(|(label, kind, sort)| {
                    let insert = match kind {
                        CompletionItemKind::MODULE => format!("{label}::"),
                        CompletionItemKind::FUNCTION => format!("{label}($0)"),
                        _ => label.to_string(),
                    };
                    item(label, kind, format!("{sort}{label}"), &insert)
                })
        }

        proptest! {
            /// The completion item named exactly what was typed comes first:
            /// the template, then its keyword, whatever the server's order
            /// and the other names (fe22fc63: `for` came last of about a
            /// hundred).
            #[test]
            fn the_template_named_what_was_typed_comes_first(
                template in prop::sample::select(TEMPLATES.to_vec()),
                keyword in any::<bool>(),
                sorts in (sort(), sort()),
                others in prop::collection::vec(other(), 0..12),
                at in (any::<prop::sample::Index>(), any::<prop::sample::Index>()),
                call in any::<bool>(),
            ) {
                let (typed, body) = template;
                // Anywhere among the others.
                let mut items = others;
                let snippet = item(typed, CompletionItemKind::SNIPPET, format!("{}{typed}", sorts.0), body);
                items.insert(at.0.index(items.len() + 1), snippet);
                if keyword {
                    let word = item(typed, CompletionItemKind::KEYWORD, format!("{}{typed}", sorts.1), typed);
                    items.insert(at.1.index(items.len() + 1), word);
                }
                let ranked = rank(items, typed, typed.len(), 0, call, false);
                let first = &ranked[0];
                prop_assert_eq!((first.label.as_str(), first.kind), (typed, Some(CompletionItemKind::SNIPPET)));
                if keyword {
                    let second = &ranked[1];
                    prop_assert_eq!((second.label.as_str(), second.kind), (typed, Some(CompletionItemKind::KEYWORD)));
                }
            }
        }
    }

    mod in_cell_positions {
        //! Completion ranges reach the editor in the caret cell's own
        //! positions (`map_completion`; `docs/design/property-tests-plan.md`,
        //! section 3.6), whatever the server sends.
        use super::*;
        use crate::editor::language::doc::{Document, byte_position, position_byte};
        use lsp_types::{Position, Range};
        use proptest::prelude::*;

        fn cell_text() -> impl Strategy<Value = String> {
            prop::collection::vec(
                prop::sample::select(vec![
                    "TP53", "GAPDH", " <- ", "mean(", "\n", "\r\n", "é", "😀", "x",
                ]),
                0..10,
            )
            .prop_map(|pieces| pieces.concat())
        }

        /// A place in the joined document: a cell's byte, or any line and
        /// column (the blank lines between cells included).
        fn place() -> impl Strategy<Value = (Option<(prop::sample::Index, usize)>, u32, u32)> {
            (
                prop::option::of((any::<prop::sample::Index>(), 0..60usize)),
                0..30u32,
                0..12u32,
            )
        }

        fn at(
            doc: &Document,
            cells: &[String],
            place: &(Option<(prop::sample::Index, usize)>, u32, u32),
        ) -> Position {
            match place {
                (Some((cell, byte)), _, _) => doc.position(cell.index(cells.len()), *byte).unwrap(),
                (None, line, character) => Position::new(*line, *character),
            }
        }

        /// Whether `range` is a range of `text`'s own positions, each on a
        /// character boundary.
        fn own(text: &str, range: Range) -> bool {
            [range.start, range.end].iter().all(|p| {
                let rows =
                    text.split_inclusive('\n').count().max(1) + usize::from(text.ends_with('\n'));
                (p.line as usize) < rows && byte_position(text, position_byte(text, *p)) == *p
            }) && range.start <= range.end
        }

        proptest! {
            #[test]
            fn completion_ranges_reach_the_editor_in_the_caret_cells_own_positions(
                cells in prop::collection::vec(cell_text(), 1..4),
                caret in (any::<prop::sample::Index>(), 0..60usize),
                edit in (place(), place()),
                extra in prop::option::of((place(), place())),
            ) {
                let doc = Document::new(
                    "/data/GAPDH.ipynb",
                    "r",
                    false,
                    None,
                    cells.iter().cloned().enumerate(),
                );
                let cell = caret.0.index(cells.len());
                let text = &cells[cell];
                let byte = text.floor_char_boundary(caret.1.min(text.len()));
                let cursor = doc.position(cell, byte).unwrap();
                let start = word_start(text, byte, true);
                let token = Range::new(byte_position(text, start), byte_position(text, byte));
                let range = |(a, b): &(_, _)| {
                    let (a, b) = (at(&doc, &cells, a), at(&doc, &cells, b));
                    Range::new(a.min(b), a.max(b))
                };
                let sent = range(&edit);
                let extra = extra.as_ref().map(range);
                let mut item = CompletionItem {
                    label: "TP53".into(),
                    text_edit: Some(CompletionTextEdit::Edit(TextEdit { range: sent, new_text: "TP53".into() })),
                    additional_text_edits: extra.map(|range| vec![TextEdit { range, new_text: "library(DESeq2)\n".into() }]),
                    ..Default::default()
                };
                let kept = map_completion(&mut item, &doc, cell, cursor, token);
                let inside = doc.component_range(cell, sent);
                let spans = sent.start <= cursor && cursor <= sent.end;
                let extra_inside = extra.map(|range| doc.component_range(cell, range));
                let expected_kept = (inside.is_some() || spans) && extra_inside.is_none_or(|r| r.is_some());
                prop_assert_eq!(kept, expected_kept);
                if !kept {
                    return Ok(());
                }
                let Some(CompletionTextEdit::Edit(primary)) = &item.text_edit else {
                    panic!("the primary edit changed its kind");
                };
                prop_assert_eq!(primary.range, inside.unwrap_or(token));
                prop_assert!(own(text, primary.range), "{:?} is not {:?}'s own", primary.range, text);
                if let Some(local) = inside {
                    // Mapped back, the cell's positions are the server's.
                    let back = |p| doc.position(cell, position_byte(text, p)).unwrap();
                    prop_assert_eq!(back(local.start), doc.position(cell, doc.local(sent.start).unwrap().1).unwrap());
                    prop_assert_eq!(back(local.end), doc.position(cell, doc.local(sent.end).unwrap().1).unwrap());
                }
                for edit in item.additional_text_edits.iter().flatten() {
                    prop_assert!(own(text, edit.range));
                }
            }
        }
    }
}
