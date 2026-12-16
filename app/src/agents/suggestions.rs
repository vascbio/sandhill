//! The latest reply's suggestions picked into the message box (Juanjose,
//! 2026-12-16: "ai输入框上面的建议选了一个之后，再选另一个会把前一个覆盖，
//! 能否同时两个建议都选"). A pick adds the suggestion on a line of its own
//! after what the box holds, typed text too; picked again while that line
//! is still in the box unchanged, it comes back out. A chip is picked
//! while its line is in the box, so the box alone says which are; sending
//! the message, which empties the box, unpicks them. Nothing is sent.

/// Where `suggestion` stands in `text` as lines of their own, unchanged:
/// the byte where it starts, its first such place.
fn find(text: &str, suggestion: &str) -> Option<usize> {
    if suggestion.is_empty() {
        return None;
    }
    let step = suggestion.chars().next().map_or(1, char::len_utf8);
    let mut from = 0;
    while let Some(at) = text[from..].find(suggestion) {
        let start = from + at;
        let end = start + suggestion.len();
        let starts_line = start == 0 || text[..start].ends_with('\n');
        let ends_line = end == text.len() || text[end..].starts_with('\n');
        if starts_line && ends_line {
            return Some(start);
        }
        from = start + step;
    }
    None
}

/// Whether the box's `text` holds `suggestion` on a line of its own,
/// unchanged: its chip shows as picked.
pub(super) fn picked(text: &str, suggestion: &str) -> bool {
    find(text, suggestion.trim()).is_some()
}

/// The box's `text` once `suggestion` is picked: added on a line of its own
/// after what is there, or taken back out, with its line break, while it
/// is there unchanged.
pub(super) fn toggle(text: &str, suggestion: &str) -> String {
    let suggestion = suggestion.trim();
    if let Some(start) = find(text, suggestion) {
        let end = start + suggestion.len();
        // The line goes with the break before it, else the one after it.
        let (from, to) = if start > 0 {
            (start - 1, end)
        } else if end < text.len() {
            (start, end + 1)
        } else {
            (start, end)
        };
        let mut out = String::with_capacity(text.len());
        out.push_str(&text[..from]);
        out.push_str(&text[to..]);
        return out;
    }
    let kept = text.trim_end();
    if kept.is_empty() {
        suggestion.to_owned()
    } else {
        format!("{kept}\n{suggestion}")
    }
}

#[cfg(test)]
mod tests {
    use super::{picked, toggle};
    use proptest::prelude::*;

    /// Two picks add up, each on its own line after the typed text; a
    /// second pick of the first takes only it back out (Juanjose's
    /// screenshot, 2026-12-16: the second pick took the first's place).
    #[test]
    fn picks_add_up_and_a_second_pick_takes_one_back_out() {
        let first = "Run pathway enrichment";
        let second = "List the top 20 genes";
        let one = toggle("", first);
        assert_eq!(one, first);
        let both = toggle(&one, second);
        assert_eq!(both, "Run pathway enrichment\nList the top 20 genes");
        assert!(picked(&both, first) && picked(&both, second));
        assert_eq!(toggle(&both, first), second);
        assert_eq!(toggle(&both, second), first);
        // After typed text, on a line of its own; the typed text stays.
        let typed = toggle("Use the airway counts. \n\n", first);
        assert_eq!(typed, "Use the airway counts.\nRun pathway enrichment");
        assert_eq!(toggle(&typed, first), "Use the airway counts.");
    }

    /// A suggestion that was changed in the box is no longer picked: a
    /// pick adds it again and takes nothing out.
    #[test]
    fn a_changed_suggestion_is_not_picked_and_stays() {
        let first = "Run pathway enrichment";
        let edited = "Run pathway enrichment on the up genes";
        assert!(!picked(edited, first));
        assert_eq!(
            toggle(edited, first),
            "Run pathway enrichment on the up genes\nRun pathway enrichment"
        );
        // Words inside a line are not the suggestion's line either.
        assert!(!picked("Then Run pathway enrichment", first));
        assert!(picked("Hello\nRun pathway enrichment\nThanks", first));
        assert_eq!(
            toggle("Hello\nRun pathway enrichment\nThanks", first),
            "Hello\nThanks"
        );
        assert_eq!(toggle("Run pathway enrichment\nThanks", first), "Thanks");
        assert!(!picked("anything", ""));
    }

    proptest! {
        /// Picked and picked again gives the box back as it was, less
        /// its trailing blank space, for any text in the box and any
        /// one-line suggestion that isn't already a line of it; while
        /// picked, its chip shows so.
        #[test]
        fn a_pick_and_a_second_pick_give_the_box_back(
            text in "(\\PC{0,12}\n?){0,4}",
            suggestion in "[^\n]{1,20}",
        ) {
            let suggestion = suggestion.trim().to_owned();
            prop_assume!(!suggestion.is_empty());
            prop_assume!(!picked(text.trim_end(), &suggestion));
            let added = toggle(&text, &suggestion);
            prop_assert!(picked(&added, &suggestion));
            prop_assert!(added.starts_with(text.trim_end()));
            prop_assert_eq!(toggle(&added, &suggestion), text.trim_end());
        }
    }
}
