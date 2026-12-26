//! Links of rendered Markdown (`docs/decisions/files.md`): a click follows
//! them, as this text isn't edited. One to a website opens in the Mac's
//! browser. One to a heading of the same text (`[the results](#qc-results)`)
//! goes there; in a notebook to a heading of any of its text cells, whose ids
//! go on from cell to cell. The ids are a Quarto page's (`heading_ids`). nsh
//! shows where a link goes under the pointer, says which one was pressed, and
//! brings a place in what a view reads into sight.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use nsh_base::text_view::{Block, Document, TextViewRange};
use nsh_base::{TextView, TextViewApi, TextViewElement, TextViewLinkPressEvent};
use nsh_core::element::cleanup;
use nsh_core::prelude::*;

use crate::heading_ids::{self, Ids};

/// The rendered texts on screen, by their place in the document: a file's
/// one, or each of a notebook's text cells.
#[derive(Clone, Default)]
pub struct Texts(Rc<RefCell<BTreeMap<usize, Text>>>);

#[derive(Clone)]
struct Text {
    view: ComponentRef<TextView>,
    /// What the view shows now.
    shows: Rc<dyn Fn() -> Document>,
}

impl Texts {
    /// `view`, which is the text at `place` and shows what `shows` gives,
    /// with its links.
    pub fn linked(
        &self,
        place: usize,
        view: TextViewElement,
        shows: impl Fn() -> Document + 'static,
    ) -> TextViewElement {
        let text = Text {
            view: component_ref(),
            shows: Rc::new(shows),
        };
        let own = text.view;
        self.0.borrow_mut().insert(place, text);
        let gone = self.clone();
        cleanup(move || {
            // Unless another has taken its place.
            let mut texts = gone.0.borrow_mut();
            if texts.get(&place).is_some_and(|text| text.view == own) {
                texts.remove(&place);
            }
        });
        let texts = self.clone();
        view.component_ref(&own)
            .on_link_press(move |press: &TextViewLinkPressEvent| texts.go(&press.url))
    }

    /// Goes where the link to `url` leads: in these texts, or outside
    /// Sandhill.
    fn go(&self, url: &str) {
        let Some(id) = url.strip_prefix('#') else {
            if opens_outside(url) {
                drop(open_url(url.to_owned()));
            }
            return;
        };
        let id = percent_encoding::percent_decode_str(id).decode_utf8_lossy();
        let texts: Vec<Text> = self.0.borrow().values().cloned().collect();
        let shown = texts.iter().map(|text| (text.shows)());
        if let Some((n, at)) = place(shown, &id)
            && let Some(view) = texts[n].view.api::<TextViewApi>()
        {
            view.reveal_range(TextViewRange::new(at, at));
        }
    }
}

/// Whether the link to `url` opens outside Sandhill: a website in the Mac's
/// browser, or an e-mail address in its mail program, as in Help. Nothing
/// else does, such as a file or another app's own kind of address.
fn opens_outside(url: &str) -> bool {
    let url = url.to_ascii_lowercase();
    let mut kinds = ["http://", "https://", "mailto:"].iter();
    kinds.any(|kind| url.starts_with(kind))
}

/// The text of `texts`, and the place in what it reads, of the block with
/// the heading that `id` names, counted as `reveal_range` does: in UTF-16
/// units, with a blank line between blocks once there is text.
fn place(texts: impl Iterator<Item = Document>, id: &str) -> Option<(usize, u32)> {
    let mut known = Ids::default();
    for (n, text) in texts.enumerate() {
        let mut at = 0;
        for block in &text.blocks {
            if at > 0 {
                at += 2;
            }
            let mut found = false;
            headings(block, &mut |shown| {
                let (title, written) = heading_ids::split(shown);
                let its = match written {
                    Some(id) => known.written(id),
                    None => known.heading(title),
                };
                found |= its == id;
            });
            if found {
                return Some((n, at));
            }
            at += block.plain_text().encode_utf16().count() as u32;
        }
    }
    None
}

/// What each heading in `block` reads.
fn headings(block: &Block, found: &mut impl FnMut(&str)) {
    match block {
        Block::Heading { .. } => found(&block.plain_text()),
        Block::Blockquote { children, .. } | Block::Details { children, .. } => {
            children.iter().for_each(|block| headings(block, found));
        }
        Block::List { items, .. } => {
            let blocks = items.iter().flat_map(|item| &item.children);
            blocks.for_each(|block| headings(block, found));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use nsh_base::text_view::Parser;
    use proptest::prelude::*;

    use super::*;

    /// Where `id` leads in `texts`: which one, and the line its place reads.
    fn leads(texts: &[&str], id: &str) -> Option<(usize, String)> {
        let read = |text: &str| Parser::new().markdown(text);
        let (n, at) = place(texts.iter().map(|text| read(text)), id)?;
        let units: Vec<u16> = read(texts[n]).plain_text().encode_utf16().collect();
        let rest = String::from_utf16(&units[at as usize..]).unwrap();
        Some((n, rest.lines().next().unwrap_or_default().to_string()))
    }

    #[test]
    fn a_link_leads_to_a_heading_of_any_text() {
        let texts = [
            "Differenz 🧬 [a][b]\n\n---\n\n# QC *results*\n\n```r\n# Not one\n```\n\nSetext\n======\n\n[b]: https://x/y",
            "Words.\n\n## 2. QC results\n\n> ## In a quote\n\n- a\n\n  ### In a list\n\n## Named {#sec-a}\n\n## snake_case \\_x\\_",
        ];
        for (id, expected) in [
            ("qc-results", Some((0, "QC results"))),
            ("setext", Some((0, "Setext"))),
            // The second of that name, though in another cell.
            ("qc-results-1", Some((1, "2. QC results"))),
            ("in-a-quote", Some((1, "In a quote"))),
            // As far as the list it is in.
            ("in-a-list", Some((1, "a"))),
            ("sec-a", Some((1, "Named {#sec-a}"))),
            ("snake_case-_x_", Some((1, "snake_case _x_"))),
            ("not-one", None),
            ("named", None),
            ("", None),
        ] {
            let expected = expected.map(|(n, line)| (n, line.to_string()));
            assert_eq!(leads(&texts, id), expected, "{id}");
        }
    }

    #[test]
    fn a_website_and_an_email_address_open_outside_and_nothing_else() {
        for (url, opens) in [
            ("https://www.ncbi.nlm.nih.gov/gene/7157#summary", true),
            ("http://example.org", true),
            ("HTTPS://Example.org/a?b=c", true),
            ("mailto:someone@example.org", true),
            ("file:///bin/ls", false),
            ("javascript:alert(1)", false),
            ("vscode://file/bin/ls", false),
            ("ftp://example.org/genes.gtf", false),
            ("//example.org", false),
            ("https:", false),
            ("methods.md", false),
            ("https/methods.md", false),
            ("", false),
        ] {
            assert_eq!(opens_outside(url), opens, "{url}");
        }
    }

    proptest! {
        /// Rendered or as typed, a heading has the same id, and its link
        /// leads to it.
        #[test]
        fn a_heading_is_reached_by_the_id_of_the_quarto_page(
            titles in prop::collection::vec("[A-Za-z0-9 é差*`_.&-]{0,8}[A-Za-z]", 1..8),
            words in "[a-z 🧬差]{0,12}",
            pick in any::<prop::sample::Index>(),
        ) {
            let pick = pick.index(titles.len());
            let text: String = titles.iter().map(|t| format!("{words}\n\n## {t}\n\n")).collect();
            let ids = crate::quarto_page::links::ids(&text);
            prop_assert_eq!(ids.len(), titles.len());
            let blocks = Parser::new().markdown(&text).blocks;
            let heading = blocks.iter().filter(|b| matches!(b, Block::Heading { .. })).nth(pick);
            prop_assert_eq!(leads(&[&text], &ids[pick].1), Some((0, heading.unwrap().plain_text())));
        }
    }
}
