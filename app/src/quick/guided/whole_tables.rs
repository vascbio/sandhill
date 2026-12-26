//! For the bench Guides' page tests: a table's headings and names are each
//! whole on one line, and every column can be scrolled to (Juanjose,
//! 2026-12-23). The page is drawn with the words once more under it, each as
//! wide as it needs: what the widths in the table are measured against.

use std::collections::{HashMap, HashSet};

use nsh_core::TextEngine;
use nsh_core::prelude::*;
use nsh_engine::EngineConfig;
use nsh_platform_macos::CoreTextEngine;
use nsh_testing::Headless;

use super::view::{bold, t};

/// Samples as they are named: two replicates, alike but for their ends.
pub const LONG: [&str; 2] = ["LNCaP_shTP53_R1881_24h_rep1", "LNCaP_shTP53_R1881_24h_rep2"];

/// Each word with the row it is in, a selector: the headings' first.
pub type Words = Vec<(String, String)>;

/// The words of the comparisons table `id`: its headings, then its rows,
/// each with " | " between the cells.
pub fn of_comparisons(id: &str, lines: &[&str]) -> Words {
    let mut words = Words::new();
    for (i, line) in lines.iter().enumerate() {
        let row = match i {
            0 => format!("id:{id}-headings"),
            i => format!("id:{id}-{}", i - 1),
        };
        words.extend(
            line.split(" | ")
                .map(|word| (row.clone(), word.to_string())),
        );
    }
    words
}

pub fn below(page: View, words: &Words) -> View {
    if words.is_empty() {
        return page;
    }
    let mut whole = view().items_start();
    for (i, (row, word)) in words.iter().enumerate() {
        let word = if *row == words[0].0 {
            bold(word)
        } else {
            t(word)
        };
        whole = whole.child(word.flex_shrink_0().test_id(&format!("whole-{i}")));
    }
    view().child(page).child(whole)
}

/// Says whether the table had to be scrolled for it.
pub fn check(app: &mut Headless, words: &Words) -> bool {
    let place = |app: &Headless, at: &str| {
        let found = app.screen().layout(at).unwrap();
        found.unwrap_or_else(|| panic!("{at} is laid out"))
    };
    let mut unseen: Vec<String> = Vec::new();
    for (i, (row, word)) in words.iter().enumerate() {
        let at = format!("{row} >> text:{word}");
        let has = place(app, &at).bounds.size.width.0;
        let needs = place(app, &format!("id:whole-{i}")).bounds.size.width.0;
        assert!(has + 0.5 >= needs, "{at} is {has} wide of {needs}");
        unseen.push(at);
    }
    let scrolls = unseen.iter().any(|at| place(app, at).clipped);
    // From one end to the other, a little at a time.
    for _ in 0..60 {
        unseen.retain(|at| place(app, at).clipped);
        if unseen.is_empty() || app.scroll(&words[0].0, px(40.0)).is_err() {
            break;
        }
    }
    assert!(unseen.is_empty(), "never whole on screen: {unseen:?}");
    scrolls
}

/// Draws a page at every Interface size, in the Mac's own letters, and
/// checks that its `tables` cut nothing ([`cut`]) (Juanjose, 2026-12-26: at
/// 18 a column of 22.8 read "22…").
pub fn nothing_cut<T: AsRef<str>>(tables: &[T], page: impl Fn() -> EngineConfig) {
    let sizes = crate::settings::UI_SIZES;
    let mut cuts = Vec::new();
    for size in *sizes.start() as u8..=*sizes.end() as u8 {
        let mut config = page();
        // A Retina Mac's: a text is cut where its room is a whole pixel
        // short, half a point, and less is only the layout's rounding.
        config.environment.pixel_ratio = 2.0;
        let mut app = Headless::start_with_text_engine(config, move || {
            crate::look::draw_at(size.into());
            CoreTextEngine::default()
        })
        .unwrap();
        for table in tables.iter().map(AsRef::as_ref) {
            app.wait_for_within(table, std::time::Duration::from_secs(5))
                .unwrap_or_else(|e| panic!("{table} at {size}: {e}"));
            let cut = cut(&app, table);
            cuts.extend(
                cut.into_iter()
                    .map(|what| format!("{size}, {table}: {what}")),
            );
        }
    }
    assert!(cuts.is_empty(), "{} cut:\n{}", cuts.len(), cuts.join("\n"));
}

/// What `table` cuts: a text with less room than it needs, or anything (a
/// button, a field) that goes on past its cell. A long text may end in "…"
/// with the whole under the pointer (`look::columns::cut_text`).
fn cut(app: &Headless, table: &str) -> Vec<String> {
    let nodes = app.screen().layout_nodes();
    let of: HashMap<_, _> = nodes.iter().map(|node| (node.id, node)).collect();
    let table = app.screen().id(table).unwrap();
    let engine = CoreTextEngine::default();
    let named = |node: &nsh_testing::LayoutNode, id: &str| node.test_id.as_deref() == Some(id);
    let mut texts = 0;
    let mut cut = Vec::new();
    // Said once for all that a cell cuts at its edge.
    let mut said = HashSet::new();
    for node in nodes.iter().filter(|node| !node.hidden) {
        let mut around = Vec::new();
        let mut at: &nsh_testing::LayoutNode = node;
        while at.id != table {
            let Some(parent) = of.get(&at.parent) else {
                break;
            };
            around.push(*parent);
            at = parent;
        }
        if at.id != table || around.iter().any(|v| named(v, "copied")) {
            continue;
        }
        let words = node.text.as_ref().map(|text| text.text.text.as_str());
        if let Some(text) = &node.text {
            texts += 1;
            let drawn = engine.prepare(&text.text);
            let whole = engine.measure(&drawn, None);
            let needs = whole.width.0;
            let has = node.bounds.size.width.0;
            // A sentence on several lines is whole; one kept to a line isn't.
            let lines = engine.measure(&drawn, Some(node.bounds.size.width));
            let wraps = lines.height.0 > whole.height.0 + 0.5
                && lines.height.0 <= node.bounds.size.height.0 + 0.5;
            if has + 0.5 < needs && !wraps && !around.iter().any(|v| named(v, "cut-text")) {
                cut.push(format!("{:?} has {has} of {needs}", text.text.text));
            }
        }
        let end = |v: &nsh_testing::LayoutNode| v.bounds.origin.x.0 + v.bounds.size.width.0;
        if let Some(cell) = around.iter().find(|v| v.clips && v.id != table)
            && end(node) > end(cell) + 0.5
            && said.insert(cell.id)
        {
            let what = words.map_or_else(|| format!("{:?}", node.kind), |w| format!("{w:?}"));
            let past = end(node) - end(cell);
            cut.push(format!("{what} goes {past} past its cell"));
        }
    }
    assert!(texts > 0, "a table with nothing in it");
    cut
}
