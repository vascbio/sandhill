//! For the bench Guides' page tests: a table's headings and names are each
//! whole on one line, and every column can be scrolled to (Juanjose,
//! 2026-12-23). The page is drawn with the words once more under it, each as
//! wide as it needs: what the widths in the table are measured against.

use nsh_core::prelude::*;
use nsh_testing::Headless;

use super::view::{bold, t};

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
