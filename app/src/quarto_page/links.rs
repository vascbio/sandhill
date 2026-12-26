//! Links of a Quarto page's text to a place in the same document:
//! `[the results](#qc-results)` and `@fig-volcano`. The page is the text as
//! typed, so a plain click puts the caret there, as anywhere in it; with ⌘
//! held the link under the pointer is underlined, and ⌘-click, or F12 with
//! the caret in it, goes there. A place is what the rendered document has it
//! as: an id written in the text (`{#fig-volcano}`, of a heading, a picture
//! or a block), a heading by the id that Pandoc gives it, or a chunk by its
//! label.

use std::collections::HashSet;

use nsh_base::editor::{EditorDefinitionRequest, EditorDefinitionTrigger, EditorTextPressEvent};
use nsh_base::text_view::Parser;
use nsh_base::{Editor, EditorApi, EditorPosition, EditorRange};
use nsh_core::prelude::*;
use sandhill_daemon::qmd;

use super::pictures::find::{address, closing, read};
use super::{attributes, shape};
use crate::editor::outline;
use crate::workbench::Workbench;

/// The editor asks about the link at a place: under the pointer with ⌘
/// held, or at the caret.
pub(super) fn asked(wb: &Workbench, api: ComponentRef<Editor>, asked: &EditorDefinitionRequest) {
    match asked.trigger {
        EditorDefinitionTrigger::Hover => {
            if let (Some((range, _)), Some(api)) = (to(wb, asked.position), api.api::<EditorApi>())
            {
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

fn go(wb: &Workbench, position: EditorPosition) {
    if let Some((_, item)) = to(wb, position) {
        outline::jump(wb, &item);
    }
}

/// The link at `position` of the page, and the place it goes to.
fn to(wb: &Workbench, position: EditorPosition) -> Option<(EditorRange, outline::Item)> {
    let page = wb.page.now(wb);
    let (range, id) = at(&page.text, position)?;
    let item = outline::Item {
        cell: 0,
        line: place(&page.text, &page.chunks, &id)?,
        level: 0,
        title: id,
    };
    Some((range, item))
}

/// The link at `position` of `text`: where it is written, and the id it goes
/// to.
fn at(text: &str, position: EditorPosition) -> Option<(EditorRange, String)> {
    let mut found = None;
    read(text, |paragraph, at| {
        let (id, end) = link(&paragraph.text, at)?;
        let place = |at| {
            let (line, column) = paragraph.place(at);
            EditorPosition::new(line, column)
        };
        let range = EditorRange::new(place(at), place(end));
        if (range.start..=range.end).contains(&position) {
            found = Some((range, id));
        }
        Some(end)
    });
    found
}

/// The link that starts at byte `at` of `text`: the id it goes to, and where
/// it ends.
fn link(text: &str, at: usize) -> Option<(String, usize)> {
    let rest = &text[at..];
    if let Some(inside) = rest.strip_prefix('[') {
        let shown = closing(inside, '[', ']')?;
        let (address, end) = address(inside[shown + 1..].strip_prefix('(')?)?;
        let id = percent_encoding::percent_decode_str(address.strip_prefix('#')?);
        return Some((id.decode_utf8_lossy().into(), at + shown + 3 + end));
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
    (!id.is_empty()).then(|| (id.to_string(), at + 1 + id.len()))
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
fn ids(text: &str) -> Vec<(usize, String)> {
    let mut written = Vec::new();
    read(text, |paragraph, at| {
        let (its, len) = attributes::read(&paragraph.text[at..])?;
        written.extend(its.id.map(|id| (paragraph.line(at) as usize, id)));
        Some(at + len)
    });
    let mut written = written.into_iter().peekable();
    let (mut ids, mut known) = (Vec::new(), HashSet::new());
    for heading in shape::headings(text) {
        let mut named = false;
        while let Some((line, id)) = written.next_if(|(line, _)| *line <= heading.line) {
            named |= line == heading.line;
            known.insert(id.clone());
            ids.push((line, id));
        }
        if named {
            continue;
        }
        let first = identifier(&heading.title);
        let mut id = first.clone();
        for n in 1.. {
            if known.insert(id.clone()) {
                break;
            }
            id = format!("{first}-{n}");
        }
        ids.push((heading.line, id));
    }
    ids.extend(written);
    ids
}

/// The id Pandoc gives a heading with the title `title`: what it reads, in
/// lower case, from its first letter on, with `-` for spaces and without
/// punctuation but `_`, `-` and `.`.
fn identifier(title: &str) -> String {
    // `{.unnumbered}` isn't the title's.
    let title = match title.rfind('{') {
        Some(at) if attributes::read(&title[at..]).is_some_and(|(_, n)| at + n == title.len()) => {
            &title[..at]
        }
        _ => title,
    };
    let shown = Parser::new().markdown(title).plain_text().to_lowercase();
    // Pandoc reads dashes and an ellipsis in these.
    let shown = shown
        .replace("---", "")
        .replace("--", "")
        .replace("...", "");
    let kept = |c: &char| c.is_whitespace() || c.is_alphanumeric() || matches!(c, '_' | '-' | '.');
    let kept: String = shown.chars().filter(kept).collect();
    let words: Vec<&str> = kept.split_whitespace().collect();
    let id = words.join("-");
    match id.trim_start_matches(|c: char| !c.is_alphabetic()) {
        "" => "section".into(),
        id => id.into(),
    }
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
            assert_eq!(identifier(title), id, "{title}");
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
        // Its line's text, where the link starts and ends, and its id.
        for (text, expected) in [
            ("See [the QC](#qc).", Some((4, 17, "qc"))),
            ("差异 🧬 [a [b] `]`](#qc \"T\")", Some((6, 26, "qc"))),
            ("[a](<#my id>)", Some((0, 13, "my id"))),
            ("[a](#%E5%B7%AE)", Some((0, 15, "差"))),
            ("[![V](v.png)](#fig-v)", Some((0, 21, "fig-v"))),
            ("As @fig-v.1 shows", Some((3, 11, "fig-v.1"))),
            ("(see [@fig-v; @x]).", Some((6, 12, "fig-v"))),
            ("As in @fig-v.", Some((6, 12, "fig-v"))),
            ("[a](https://x/y#qc)", None),
            ("[a](qc.qmd#qc)", None),
            ("me@fig-v", None),
            ("`[a](#qc)` <!-- [a](#qc) --> \\[a](#qc)", None),
        ] {
            let places = 0..text.encode_utf16().count() as u32;
            let on: Vec<u32> = (places.clone())
                .filter(|n| at(text, EditorPosition::new(0, *n)).is_some_and(|(_, id)| id != "x"))
                .collect();
            let Some((from, to, id)) = expected else {
                assert!(on.is_empty(), "{text}: {on:?}");
                continue;
            };
            let until = (to + 1).min(places.end);
            assert_eq!(on, (from..until).collect::<Vec<_>>(), "{text}");
            let place = |n| EditorPosition::new(0, n);
            let found = at(text, place(from + 1)).unwrap();
            let range = EditorRange::new(place(from), place(to));
            assert_eq!(found, (range, id.to_string()), "{text}");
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
            prop_assert_eq!(&found, id);
            prop_assert_eq!(place(&text, &[], &found), Some(4 * pick));
        }

        #[test]
        fn any_text_is_read(text in "([\\[\\](){}#@!`<> \\n\\\\a-c差🧬\"-]|--){0,40}", line in 0u32..4, column in 0u32..20) {
            let _ = at(&text, EditorPosition::new(line, column));
            let _ = ids(&text);
        }
    }
}
