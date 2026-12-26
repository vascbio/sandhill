//! Links of a Quarto page's text: to a place in the same document
//! (`[the results](#qc-results)`, `@fig-volcano`), to a website
//! (`[GEO](https://…)`, `<https://…>`) and to a file of the project. The page
//! is the text as typed, so a plain click puts the caret there, as anywhere
//! in it; with ⌘ held the link under the pointer is underlined, and ⌘-click,
//! or F12 with the caret in it, goes there, as a click does in rendered
//! Markdown (`doc_links`). A place is what the rendered document has it as:
//! an id written in the text (`{#fig-volcano}`, of a heading, a picture or a
//! block), a heading by the id that Pandoc gives it, or a chunk by its label.

use nsh_base::editor::{EditorDefinitionRequest, EditorDefinitionTrigger, EditorTextPressEvent};
use nsh_base::text_view::Parser;
use nsh_base::{Editor, EditorApi, EditorPosition, EditorRange};
use nsh_core::prelude::*;
use sandhill_daemon::qmd;

use super::pictures::find::{address, closing, read};
use super::{attributes, shape};
use crate::doc_links::{self, Leads};
use crate::editor::outline;
use crate::heading_ids::{self, Ids};
use crate::workbench::Workbench;

/// The editor asks about the link at a place: under the pointer with ⌘
/// held, or at the caret.
pub(super) fn asked(wb: &Workbench, api: ComponentRef<Editor>, asked: &EditorDefinitionRequest) {
    match asked.trigger {
        EditorDefinitionTrigger::Hover => {
            let page = wb.page.now(wb);
            let link = at(&page.text, asked.position);
            let link = link.filter(|(_, url)| match doc_links::leads(wb, url) {
                Leads::Place(id) => place(&page.text, &page.chunks, &id).is_some(),
                leads => leads != Leads::Nowhere,
            });
            if let (Some((range, _)), Some(api)) = (link, api.api::<EditorApi>()) {
                api.present_definition_link(asked.id, range);
            }
        }
        EditorDefinitionTrigger::Key => go(wb, asked.position),
        // `pressed` hears it.
        _ => {}
    }
}

/// A press on the page's text: with ⌘ it goes where a link there leads. The
/// editor asks about a word alone, and a link's text has spaces too.
pub(super) fn pressed(wb: &Workbench, press: &EditorTextPressEvent) {
    if press.modifiers.cmd && !press.modifiers.alt && press.clicks == 1 {
        go(wb, press.position);
    }
}

/// Follows the link at `position` of the page.
fn go(wb: &Workbench, position: EditorPosition) {
    let page = wb.page.now(wb);
    let Some((_, url)) = at(&page.text, position) else {
        return;
    };
    doc_links::follow(wb, &url, |id| {
        if let Some(line) = place(&page.text, &page.chunks, id) {
            let title = id.to_string();
            let (cell, level) = (0, 0);
            outline::jump(
                wb,
                &outline::Item {
                    cell,
                    line,
                    level,
                    title,
                },
            );
        }
    });
}

/// The link at `position` of `text`: where it is written, and its address,
/// `#` and the id for a place in the document.
fn at(text: &str, position: EditorPosition) -> Option<(EditorRange, String)> {
    let mut found = None;
    read(text, |paragraph, at| {
        if paragraph.text[at..].starts_with("![") {
            // A picture is none, though its caption may hold one.
            return Some(at + 2);
        }
        let (url, end) = link(&paragraph.text, at)?;
        let place = |at| {
            let (line, column) = paragraph.place(at);
            EditorPosition::new(line, column)
        };
        let range = EditorRange::new(place(at), place(end));
        if (range.start..=range.end).contains(&position) {
            found = Some((range, url));
        }
        Some(end)
    });
    found
}

/// The link that starts at byte `at` of `text`: its address, and where it
/// ends.
fn link(text: &str, at: usize) -> Option<(String, usize)> {
    let rest = &text[at..];
    if let Some(inside) = rest.strip_prefix('[') {
        let shown = closing(inside, '[', ']')?;
        let (address, end) = address(inside[shown + 1..].strip_prefix('(')?)?;
        return Some((address, at + shown + 3 + end));
    }
    if let Some(inside) = rest.strip_prefix('<') {
        let len = inside.find(|c: char| c.is_whitespace() || matches!(c, '<' | '>'))?;
        let (url, after) = inside.split_at(len);
        let is_one = after.starts_with('>') && doc_links::opens_outside(url);
        return is_one.then(|| (url.to_string(), at + len + 2));
    }
    // Not the one in an e-mail address.
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let id = rest.strip_prefix('@')?;
    if text[..at].ends_with(word) {
        return None;
    }
    let len = id.find(|c: char| !word(c) && !matches!(c, '-' | '.' | ':'));
    // The full stop of its sentence isn't its own.
    let id = id[..len.unwrap_or(id.len())].trim_end_matches(['-', '.', ':']);
    (!id.is_empty()).then(|| (format!("#{id}"), at + 1 + id.len()))
}

/// The line of `text`, whose chunks are `chunks`, that `id` names.
fn place(text: &str, chunks: &[qmd::Chunk], id: &str) -> Option<usize> {
    let labelled = |chunk: &&qmd::Chunk| chunk.label.as_deref() == Some(id);
    let mut ids = ids(text).into_iter();
    ids.find(|(_, known)| known == id)
        .map(|(line, _)| line)
        .or_else(|| Some(chunks.iter().find(labelled)?.open_line - 1))
}

/// The ids of `text`, down the page: those written in it, and what Pandoc
/// gives each heading that has none.
pub(crate) fn ids(text: &str) -> Vec<(usize, String)> {
    let mut written = Vec::new();
    read(text, |paragraph, at| {
        let (its, len) = attributes::read(&paragraph.text[at..])?;
        written.extend(its.id.map(|id| (paragraph.line(at) as usize, id)));
        Some(at + len)
    });
    let mut written = written.into_iter().peekable();
    let (mut ids, mut known) = (Vec::new(), Ids::default());
    for heading in shape::headings(text) {
        let mut named = false;
        while let Some((line, id)) = written.next_if(|(line, _)| *line <= heading.line) {
            named |= line == heading.line;
            ids.push((line, known.written(id)));
        }
        if !named {
            ids.push((heading.line, known.heading(&reads(&heading.title))));
        }
    }
    ids.extend(written);
    ids
}

/// What the heading written as `title` reads.
fn reads(title: &str) -> String {
    // `{.unnumbered}` isn't the title's.
    let (title, _) = heading_ids::split(title);
    Parser::new().markdown(title).plain_text()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// As Pandoc 3 (Quarto's) gives them, asked on 2026-12-25.
    #[test]
    fn a_heading_has_the_id_that_pandoc_gives_it() {
        for (title, id) in [
            ("3. QC results", "qc-results"),
            ("Dex & **treated** cells", "dex-treated-cells"),
            ("A - B", "a---b"),
            ("A -- B, 1990--2000... done", "a-b-19902000-done"),
            (
                "`DESeq2::results()` and _all genes_",
                "deseq2results-and-all-genes",
            ),
            ("snake_case_name _x_", "snake_case_name-x"),
            ("[A link](https://x/y) here", "a-link-here"),
            ("差异基因 结果", "差异基因-结果"),
            ("2026", "section"),
            ("C++ / .Rmd files", "c-.rmd-files"),
            ("Don't \"quote\" it", "dont-quote-it"),
            ("Unnumbered {.unnumbered}", "unnumbered"),
            ("Water H~2~O and 10^-3^", "water-h2o-and-10-3"),
            ("$p < 0.05$ genes", "p-0.05-genes"),
            ("E. coli \\_x\\_ *b*", "e.-coli-_x_-b"),
            ("Naïve T-cells: day 0→7", "naïve-t-cells-day-07"),
            ("<span>Raw</span> html", "raw-html"),
            ("An image ![alt text](a.png) in", "an-image-alt-text-in"),
            ("Dash— em", "dash-em"),
        ] {
            assert_eq!(Ids::default().heading(&reads(title)), id, "{title}");
        }
    }

    #[test]
    fn an_id_names_a_line() {
        let text = "---\ntitle: \"{#no}\"\n---\n# Results\n\n## Results {#sec-a}\n\n## Results\n\n![V](v.png){#fig-v width=50%}\n\n::: {#fig-both layout-ncol=2}\n:::\n\n# Sec-a\n\n`{#no}` <!-- {#no} -->\n\n```{r}\n#| label: fig-umap\n# Results 2 {#no}\n```\n\n```{r results}\n```\n";
        let chunks = qmd::parse_chunks(text);
        for (id, line) in [
            ("results", Some(3)),
            ("sec-a", Some(5)),
            ("results-1", Some(7)),
            ("fig-v", Some(9)),
            ("fig-both", Some(11)),
            ("sec-a-1", Some(14)),
            ("fig-umap", Some(18)),
            ("no", None),
            ("results-2", None),
            ("Results", None),
            ("", None),
        ] {
            assert_eq!(place(text, &chunks, id), line, "{id}");
        }
    }

    #[test]
    fn a_link_is_the_whole_of_what_is_written() {
        // Its line's text, where the link starts and ends, and its address.
        for (text, expected) in [
            ("See [the QC](#qc).", Some((4, 17, "#qc"))),
            ("差异 🧬 [a [b] `]`](#qc \"T\")", Some((6, 26, "#qc"))),
            ("[a](<#my id>)", Some((0, 13, "#my id"))),
            ("[a](#%E5%B7%AE)", Some((0, 15, "#%E5%B7%AE"))),
            ("[![V](v.png)](#fig-v)", Some((0, 21, "#fig-v"))),
            ("As @fig-v.1 shows", Some((3, 11, "#fig-v.1"))),
            ("(see [@fig-v; @x]).", Some((6, 12, "#fig-v"))),
            ("As in @fig-v.", Some((6, 12, "#fig-v"))),
            ("[a](https://x/y#qc)", Some((0, 19, "https://x/y#qc"))),
            ("See <https://x/y>.", Some((4, 17, "https://x/y"))),
            ("[a](my qc.qmd#qc)", Some((0, 17, "my qc.qmd#qc"))),
            ("![V [a](a.md)](v.png)", Some((4, 13, "a.md"))),
            ("[![V](v.png)](v.pdf)", Some((0, 20, "v.pdf"))),
            ("![V](v.png)", None),
            ("<b> <- 2 > 1 <x@y> <file:///bin/ls>", None),
            ("me@fig-v", None),
            ("`[a](#qc)` <!-- [a](#qc) --> \\[a](#qc)", None),
        ] {
            let places = 0..text.encode_utf16().count() as u32;
            let on: Vec<u32> = (places.clone())
                .filter(|n| {
                    at(text, EditorPosition::new(0, *n)).is_some_and(|(_, url)| url != "#x")
                })
                .collect();
            let Some((from, to, url)) = expected else {
                assert!(on.is_empty(), "{text}: {on:?}");
                continue;
            };
            let until = (to + 1).min(places.end);
            assert_eq!(on, (from..until).collect::<Vec<_>>(), "{text}");
            let place = |n| EditorPosition::new(0, n);
            let found = at(text, place(from + 1)).unwrap();
            let range = EditorRange::new(place(from), place(to));
            assert_eq!(found, (range, url.to_string()), "{text}");
        }
    }

    proptest! {
        /// A link to any heading goes to it, wherever the two are and
        /// however many headings read the same.
        #[test]
        fn every_heading_is_reached(
            titles in prop::collection::vec("[A-Za-z0-9 é差*`_.&-]{0,8}[A-Za-z]", 1..8),
            pick in any::<prop::sample::Index>(),
        ) {
            let pick = pick.index(titles.len());
            let mut text: String = titles.iter().map(|t| format!("## {t}\n\nText.\n\n")).collect();
            let known = ids(&text);
            prop_assert_eq!(known.len(), titles.len());
            let id = &known[pick].1;
            text.push_str(&format!("See [this](#{id}).\n"));
            let line = 4 * titles.len() as u32;
            let (_, found) = at(&text, EditorPosition::new(line, 6)).unwrap();
            prop_assert_eq!(&found, &format!("#{id}"));
            prop_assert_eq!(place(&text, &[], id), Some(4 * pick));
        }

        #[test]
        fn any_text_is_read(text in "([\\[\\](){}#@!`<> \\n\\\\a-c差🧬\"-]|--){0,40}", line in 0u32..4, column in 0u32..20) {
            let _ = at(&text, EditorPosition::new(line, column));
            let _ = ids(&text);
        }
    }
}
