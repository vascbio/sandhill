//! The outline: the headings, sections, labelled chunks and top-level
//! definitions of the open document, in a popup under the outline button
//! of the editor's action row; a click goes to one. Finding them is
//! `app/src/editor/outline.rs`'s, unchanged; line numbers are cell-relative.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub line: usize,
    pub level: usize,
    pub title: String,
}

fn section(line: &str) -> Option<&str> {
    let line = line.trim();
    if !line.starts_with('#') {
        return None;
    }
    let marker = line.chars().last()?;
    if !matches!(marker, '-' | '=' | '#') {
        return None;
    }
    let title = line.trim_end_matches(marker);
    if line.len() - title.len() < 4 {
        return None;
    }
    let title = title.trim_start_matches('#').trim();
    (!title.is_empty()).then_some(title)
}

/// Markdown headings inside fenced examples are not document headings.
pub fn entries(text: &str, language: &str) -> Vec<Entry> {
    let mut result = Vec::new();
    let markdown = language == "markdown";
    let comments = if markdown {
        Vec::new()
    } else {
        crate::editor::statements::comment_lines(text, language == "python")
    };
    let mut fence: Option<(char, usize)> = None;
    for (line, source) in text.lines().enumerate() {
        let trimmed = source.trim();
        if markdown && (trimmed.starts_with("```") || trimmed.starts_with("~~~")) {
            let marker = trimmed.chars().next().unwrap();
            let width = trimmed.chars().take_while(|c| *c == marker).count();
            if let Some((ch, len)) = fence {
                if ch == marker && width >= len {
                    fence = None;
                }
            } else {
                fence = Some((marker, width));
                if let Some(info) = trimmed[width..]
                    .strip_prefix('{')
                    .and_then(|s| s.strip_suffix('}'))
                {
                    let mut words = info.split_whitespace();
                    words.next();
                    if let Some(label) = words.next() {
                        result.push(Entry {
                            line,
                            level: 0,
                            title: label.trim_end_matches(',').into(),
                        });
                    }
                }
            }
            continue;
        }
        if markdown {
            if fence.is_some() {
                continue;
            }
            let level = trimmed.chars().take_while(|c| *c == '#').count();
            if (1..=6).contains(&level) && trimmed[level..].starts_with(char::is_whitespace) {
                result.push(Entry {
                    line,
                    level: level - 1,
                    title: trimmed[level..].trim().trim_end_matches('#').trim().into(),
                });
            }
        } else if comments[line]
            && let Some(title) = section(source)
        {
            result.push(Entry {
                line,
                level: 0,
                title: title.into(),
            });
        } else if comments[line]
            && let Some(label) = trimmed
                .strip_prefix("#|")
                .and_then(|s| s.trim().strip_prefix("label:"))
        {
            let title = label.trim().trim_matches(['\'', '"']);
            if !title.is_empty() {
                result.push(Entry {
                    line,
                    level: 0,
                    title: title.into(),
                });
            }
        }
    }
    if language == "python" {
        result.extend(
            crate::editor::statements::python_declarations(text)
                .into_iter()
                .map(|(line, title)| Entry {
                    line,
                    level: 0,
                    title,
                }),
        );
    }
    if language == "r" {
        let mut parser = tree_sitter::Parser::new();
        if parser.set_language(&tree_sitter_r::LANGUAGE.into()).is_ok()
            && let Some(tree) = parser.parse(text, None)
        {
            let root = tree.root_node();
            let mut cursor = root.walk();
            for node in root.named_children(&mut cursor) {
                if node.kind() == "binary_operator"
                    && node
                        .child_by_field_name("operator")
                        .is_some_and(|operator| operator.kind() == "<-")
                    && node
                        .child_by_field_name("rhs")
                        .is_some_and(|rhs| rhs.kind() == "function_definition")
                    && let Some(name) = node.child_by_field_name("lhs")
                    && name.kind() == "identifier"
                {
                    result.push(Entry {
                        line: node.start_position().row,
                        level: 0,
                        title: text[name.byte_range()].into(),
                    });
                }
            }
        }
    }
    result.sort_by_key(|entry| entry.line);
    result
}

/// Where today's editor folds: headings and sections to the next of the
/// same or a higher level, R's `{…}` over more than two lines, Python's
/// indented blocks. (start, end): the end is the line where the fold stops.
pub fn fold_ranges(text: &str, language: &str) -> Vec<(usize, usize)> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut ranges = Vec::new();
    let headings: Vec<_> = entries(text, language)
        .into_iter()
        .filter(|entry| {
            (language == "markdown" && lines[entry.line].trim_start().starts_with('#'))
                || (language != "markdown" && section(lines[entry.line]).is_some())
        })
        .collect();
    for (ix, entry) in headings.iter().enumerate() {
        let end = headings[ix + 1..]
            .iter()
            .find(|next| next.level <= entry.level)
            .map_or(lines.len(), |next| next.line);
        if end > entry.line + 1 {
            ranges.push((entry.line, end));
        }
    }
    if language == "r" {
        let mut parser = tree_sitter::Parser::new();
        if parser.set_language(&tree_sitter_r::LANGUAGE.into()).is_ok()
            && let Some(tree) = parser.parse(text, None)
        {
            fn visit(node: tree_sitter::Node<'_>, ranges: &mut Vec<(usize, usize)>) {
                let mut cursor = node.walk();
                let mut start = None;
                for child in node.children(&mut cursor) {
                    if child.kind() == "{" {
                        start = Some(child.start_position().row);
                    }
                    if child.kind() == "}"
                        && let Some(from) = start
                    {
                        let to = child.start_position().row;
                        if to > from + 1 {
                            ranges.push((from, to));
                        }
                    }
                    if child.is_named() {
                        visit(child, ranges);
                    }
                }
            }
            visit(tree.root_node(), &mut ranges);
        }
    } else if language == "python" {
        // Reuse the statement scanner, which excludes comments and tracks
        // multiline strings, so example code in docstrings cannot create folds.
        ranges.extend(super::statements::python_folds(text));
    }
    ranges.sort_by_key(|range| (range.0, std::cmp::Reverse(range.1)));
    ranges.dedup_by_key(|range| range.0);
    ranges
}

#[cfg(test)]
mod tests {
    use super::entries;
    #[test]
    fn headings_ignore_fences_and_keep_levels() {
        let items = entries("# One\n```r\n# Not a heading\n```\n### Three", "markdown");
        assert_eq!(
            items
                .iter()
                .map(|e| (e.line, e.level, e.title.as_str()))
                .collect::<Vec<_>>(),
            vec![(0, 0, "One"), (4, 2, "Three")]
        );
    }
    #[test]
    fn r_sections_functions_and_braces() {
        let text = "# Setup ----\nf <- function(x) {\n  print('}')\n  x\n}\n# Next ====\nx <- 1";
        assert_eq!(
            entries(text, "r")
                .iter()
                .map(|e| e.title.as_str())
                .collect::<Vec<_>>(),
            vec!["Setup", "f", "Next"]
        );
    }
    #[test]
    fn python_nested_blocks() {
        let text = "def f():\n    if True:\n        print(':')\n        pass\n    return 1\n\nclass C:\n    pass\n    pass";
        assert_eq!(
            entries(text, "python")
                .iter()
                .map(|e| e.title.as_str())
                .collect::<Vec<_>>(),
            vec!["f", "C"]
        );
    }
    #[test]
    fn python_docstrings_do_not_add_symbols_or_suites() {
        let text = "\"\"\"\ndef fake():\n    pass\n\"\"\"\nasync def real(\n    value,\n):\n    return value";
        assert_eq!(
            entries(text, "python")
                .iter()
                .map(|entry| entry.title.as_str())
                .collect::<Vec<_>>(),
            vec!["real"]
        );
    }
}

// ---- The outline button and its popup ------------------------------------

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use nsh_core::prelude::*;

use crate::icons::icon;
use crate::look::{self, palette};
use crate::notebook::CellKind;
use crate::workbench::Workbench;

/// One line of the outline: its cell, its line there, its depth, its title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub cell: usize,
    pub line: usize,
    pub level: usize,
    pub title: String,
}

/// One window's outline: whether its popup is open, its filter, and the
/// text cells' views (the cells' editors are the find bar's).
#[derive(Clone)]
pub struct Outline {
    pub open: Signal<bool>,
    pub filter: Signal<String>,
    /// Counts the open document's edits (its size follows them).
    pub edits: Signal<u64>,
    texts: Rc<RefCell<HashMap<usize, ElementRef>>>,
    filter_input: ElementRef,
}

impl Default for Outline {
    fn default() -> Self {
        Outline {
            open: signal(false),
            filter: signal(String::new()),
            edits: signal(0),
            texts: Rc::default(),
            filter_input: element_ref(),
        }
    }
}

impl Outline {
    /// Text cell `cell`'s view, which a heading in it reveals.
    pub fn text_cell(&self, cell: usize) -> ElementRef {
        let r = element_ref();
        self.texts.borrow_mut().insert(cell, r);
        r
    }

    /// Another document opened.
    pub fn clear(&self) {
        self.texts.borrow_mut().clear();
        self.open.set(false);
        self.filter.set(String::new());
    }
}

/// The open document's outline, cell by cell.
pub fn items(wb: &Workbench) -> Vec<Item> {
    let Some(nb) = wb.notebook.get_untracked() else {
        return Vec::new();
    };
    let language = nb.language.clone().unwrap_or_else(|| "text".into());
    let mut out = Vec::new();
    for (i, cell) in nb.cells.iter().enumerate() {
        let text = wb
            .source_text(&cell.id)
            .unwrap_or_else(|| cell.source.clone());
        let lang = match cell.kind {
            CellKind::Text => "markdown",
            CellKind::Code => nb.cell_language(i).unwrap_or(&language),
        };
        let found = entries(&text, lang);
        // A Quarto chunk's label from its header, unless a `#| label:`
        // line names it.
        if let Some(label) = nb.chunk_label(i)
            && !found.iter().any(|e| e.title == label)
        {
            out.push(Item {
                cell: i,
                line: 0,
                level: 0,
                title: label.to_string(),
            });
        }
        out.extend(found.into_iter().map(|e| Item {
            cell: i,
            line: e.line,
            level: e.level,
            title: e.title,
        }));
    }
    out
}

/// Goes to `item`: the caret at its line's start in its editor, shown; a
/// heading of a text cell, its cell shown.
pub fn jump(wb: &Workbench, item: &Item) {
    let mut options = nsh_core::RevealOptions::default();
    options.vertical = nsh_core::ScrollAlignment::Start;
    if let Some((api, view)) = wb.find.editor(item.cell) {
        let at = nsh_base::EditorPosition::new(item.line as u32, 0);
        view.reveal(options);
        api.focus();
        api.set_selections(vec![nsh_base::EditorSelection::caret(at)]);
        api.reveal_position(at, true);
    } else if let Some(r) = wb.outline.texts.borrow().get(&item.cell) {
        r.reveal(options);
    }
}

/// The line count a single-editor document shows: "30,001 ln".
pub fn line_count(text: &str) -> String {
    let n = text.split('\n').count();
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    format!("{out} ln")
}

/// The action row's right end: a document's size, then the outline button
/// (its popup under it).
pub fn bar_items(wb: &Workbench) -> View {
    let p = palette();
    let outline = wb.outline.clone();
    let (nb, edits) = (wb.notebook, outline.edits);
    let size_wb = wb.clone();
    let size = move || {
        edits.get();
        nb.with(|n| {
            let n = n.as_ref().filter(|n| n.single_editor())?;
            let cell = n.cells.first()?;
            let text = size_wb
                .source_text(&cell.id)
                .unwrap_or_else(|| cell.source.clone());
            Some(line_count(&text))
        })
    };
    let button = element_ref();
    let open = outline.open;
    let toggle = outline.clone();
    let popup_wb = wb.clone();
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_4))
        .child(
            text(move || size().unwrap_or_default())
                .test_id("document-lines")
                .text_size(move || px(look::small()))
                .text_color(p.faint),
        )
        .child(when(
            move || nb.with(Option::is_some),
            move || {
                let toggle = toggle.clone();
                view()
                    .element_ref(&button)
                    .w(px(22.0))
                    .h(move || px(look::control_row()))
                    .items_center()
                    .justify_center()
                    .rounded(px(look::CONTROL_RADIUS))
                    .bg(move || if open.get() { p.ink(10.0) } else { p.ink(0.0) })
                    .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
                    .tooltip(look::tip("Outline"))
                    .test_id("outline-button")
                    .on_press(move || {
                        let now = !toggle.open.get_untracked();
                        toggle.filter.set(String::new());
                        toggle.open.set(now);
                        if now {
                            toggle.filter_input.focus();
                        }
                    })
                    .child(icon("outline", look::ICON, p.muted))
            },
        ))
        .child(popup(&popup_wb, button))
}

/// The popup: a filter, then the rows (indented by depth), 300 wide.
fn popup(wb: &Workbench, button: ElementRef) -> AnyElement {
    let outline = wb.outline.clone();
    let open = outline.open;
    let wb = wb.clone();
    when(
        move || open.get(),
        move || {
            let p = palette();
            let (wb, outline) = (wb.clone(), outline.clone());
            let close = outline.clone();
            let filter = outline.filter;
            let list_wb = wb.clone();
            let rows = dynamic(move || {
                let query = filter.get().to_lowercase();
                let shown: Vec<Item> = items(&list_wb)
                    .into_iter()
                    .filter(|i| query.is_empty() || i.title.to_lowercase().contains(&query))
                    .collect();
                if shown.is_empty() {
                    // What is missing, in words (idea D; it said "Nothing
                    // to show").
                    return view()
                        .px(px(8.0))
                        .py(px(6.0))
                        .test_id("outline-empty")
                        .child(
                            text(if query.is_empty() {
                                "No headings or functions yet"
                            } else {
                                "Nothing matches"
                            })
                            .text_size(move || px(look::small()))
                            .text_color(p.muted),
                        )
                        .into_element();
                }
                let mut list = view().gap(px(2.0));
                for item in shown {
                    let (wb, item2, out) = (list_wb.clone(), item.clone(), list_wb.outline.clone());
                    list = list.child(
                        view()
                            .flex_row()
                            .items_center()
                            .min_h(move || px(look::row()))
                            .pl(px(8.0 + 12.0 * item.level as f32))
                            .pr(px(8.0))
                            .rounded(px(look::CONTROL_RADIUS))
                            .hover(move |s| s.bg(p.ink(look::MENU_TINT)))
                            .test_id(&format!("outline-{}", item.title))
                            .on_press(move || {
                                out.open.set(false);
                                jump(&wb, &item2);
                            })
                            .child(
                                text(item.title.clone())
                                    .number_of_lines(1)
                                    .text_size(move || px(look::small())),
                            ),
                    );
                }
                list.into_element()
            });
            overlay()
                .anchor(&button)
                .placement(nsh_core::overlay::Placement::Bottom)
                .align(nsh_core::overlay::Align::End)
                .offset(px(5.0))
                .on_press_outside(move |_: &Point<Points>| close.open.set(false))
                .child(
                    // The shared floating surface (the look refresh).
                    look::menu()
                        .w(px(300.0))
                        .test_id("outline-popup")
                        .text_size(move || px(look::small()))
                        .text_color(p.text)
                        .child(
                            nsh_core::element::input()
                                .placeholder("Filter outline".to_string())
                                .value(move || filter.get())
                                .element_ref(&outline.filter_input)
                                .auto_focus(true)
                                .h(px(look::control_row() + 4.0))
                                .px(px(look::GAP_6))
                                .rounded(px(look::CONTROL_RADIUS))
                                .border_1()
                                .border_color(p.line)
                                .text_size(move || px(look::small()))
                                .test_id("outline-filter")
                                .on_change(move |t: &str| filter.set(t.to_string()))
                                .on_key_down({
                                    let close = outline.clone();
                                    move |k: &nsh_core::KeyEvent| {
                                        if k.key.as_ref() == "Escape" {
                                            close.open.set(false);
                                        }
                                    }
                                }),
                        )
                        .child(scroll().max_h(px(360.0)).child(rows)),
                )
        },
    )
    .into_element()
}

#[cfg(test)]
mod fold_tests {
    use super::fold_ranges;

    #[test]
    fn r_sections_and_braces_fold() {
        let text = "# Setup ----\nf <- function(x) {\n  print('}')\n  x\n}\n# Next ====\nx <- 1";
        assert_eq!(fold_ranges(text, "r"), vec![(0, 5), (1, 4), (5, 7)]);
    }

    #[test]
    fn python_nested_blocks_fold() {
        let text = "def f():\n    if True:\n        print(':')\n        pass\n    return 1\n\nclass C:\n    pass\n    pass";
        assert_eq!(fold_ranges(text, "python"), vec![(0, 5), (1, 4), (6, 9)]);
        let docstring = "\"\"\"\ndef fake():\n    pass\n\"\"\"\nasync def real(\n    value,\n):\n    return value";
        assert_eq!(fold_ranges(docstring, "python"), vec![(4, 8)]);
    }

    #[test]
    fn headings_fold_until_the_next_peer_and_through_eof() {
        let text = "# A\none\n## B\ntwo\n# C\nthree";
        assert_eq!(fold_ranges(text, "markdown"), vec![(0, 4), (2, 4), (4, 6)]);
    }
}
