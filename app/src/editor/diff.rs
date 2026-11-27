//! Comparing two texts line by line (`app/src/editor/text_diff.rs`,
//! unchanged), and "edited since run": a code cell whose code differs from
//! the code that made its output says so on its run line, and a click shows
//! the removed and added lines (`app/src/editor/edited_run.rs`,
//! `cell_diff.rs`; editor-and-kernels.md, Juanjose 2026-11-18).

use std::time::Duration;

use similar::{Algorithm, ChangeTag, TextDiff};

/// Unchanged lines shown around a change.
const CONTEXT_LINES: usize = 2;
/// How long a comparison may take before a rougher one is shown; long files
/// that differ everywhere would otherwise hold up drawing.
const DEADLINE: Duration = Duration::from_millis(500);

/// One line of a comparison.
#[derive(Debug, Clone, PartialEq)]
pub enum DiffLine {
    Same(String),
    Removed(String),
    Added(String),
    /// Unchanged lines left out.
    Gap(usize),
}

/// The lines of `before` and `after`, removed, added or the same, with
/// long runs of unchanged lines left out. Removed lines come before the
/// lines that replace them.
pub fn diff(before: &str, after: &str) -> Vec<DiffLine> {
    fold_unchanged(every_line(before, after))
}

/// The lines of `before` and `after`, removed, added or the same, every
/// unchanged line kept ("Show unchanged lines").
pub fn every_line(before: &str, after: &str) -> Vec<DiffLine> {
    let old: Vec<&str> = before.lines().collect();
    let new: Vec<&str> = after.lines().collect();
    let compared = TextDiff::configure()
        .algorithm(Algorithm::Myers)
        .timeout(DEADLINE)
        .diff_slices(&old, &new);
    compared
        .iter_all_changes()
        .map(|change| {
            let text = change.value().to_string();
            match change.tag() {
                ChangeTag::Equal => DiffLine::Same(text),
                ChangeTag::Delete => DiffLine::Removed(text),
                ChangeTag::Insert => DiffLine::Added(text),
            }
        })
        .collect()
}

/// Leaves out unchanged lines further than [`CONTEXT_LINES`] from a change.
fn fold_unchanged(lines: Vec<DiffLine>) -> Vec<DiffLine> {
    let changed: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| !matches!(l, DiffLine::Same(_)))
        .map(|(i, _)| i)
        .collect();
    // `changed` is in order, so the nearest change is found by bisection.
    let near = |i: usize| {
        let at = changed.partition_point(|&c| c < i);
        let after = changed.get(at).is_some_and(|&c| c - i <= CONTEXT_LINES);
        let before = at > 0 && i - changed[at - 1] <= CONTEXT_LINES;
        after || before
    };
    let mut folded = Vec::new();
    let mut gap = 0;
    for (i, line) in lines.into_iter().enumerate() {
        if matches!(line, DiffLine::Same(_)) && !near(i) {
            gap += 1;
            continue;
        }
        if gap > 0 {
            folded.push(DiffLine::Gap(gap));
            gap = 0;
        }
        folded.push(line);
    }
    if gap > 0 {
        folded.push(DiffLine::Gap(gap));
    }
    folded
}

/// Whether `current` is the code that ran, `before`: the same text, or the
/// same lines once trailing whitespace is ignored, with only blank lines
/// added at the end.
pub fn same_code(current: &str, before: &str) -> bool {
    if current == before {
        return true;
    }
    let mut lines = current.split('\n');
    for old in before.trim_end().lines().map(str::trim_end) {
        match lines.next() {
            Some(line) if line.trim_end() == old => {}
            _ => return false,
        }
    }
    lines.all(|line| line.trim().is_empty())
}

// ---- "edited since run" ------------------------------------------------

use nsh_core::prelude::*;

use crate::look::motion::Moves as _;
use crate::look::{self, palette};

/// Rows of a comparison of a cell's code: removed on red, added on green,
/// unchanged muted, left-out runs as "⋯ n lines" (`cell_diff.rs`).
pub fn rows(lines: &[DiffLine]) -> View {
    let p = palette();
    let mut list = view().gap(px(0.0));
    for line in lines {
        let (mark, text_s, bg, color) = match line {
            DiffLine::Removed(t) => ("-", t.clone(), Some(p.err.opacity(0.12)), p.text),
            DiffLine::Added(t) => ("+", t.clone(), Some(p.ok.opacity(0.14)), p.text),
            DiffLine::Same(t) => (" ", t.clone(), None, p.muted),
            DiffLine::Gap(n) => (
                "",
                if *n == 1 {
                    "⋯ 1 line".to_string()
                } else {
                    format!("⋯ {n} lines")
                },
                None,
                p.faint,
            ),
        };
        let mut row = view()
            .flex_row()
            .px(px(look::GAP_8))
            .child(
                text(mark)
                    .w(move || px(look::icon()))
                    .flex_none()
                    .text_color(color),
            )
            .child(text(text_s).number_of_lines(1).text_color(color));
        if let Some(bg) = bg {
            row = row.bg(bg);
        }
        list = list.child(row);
    }
    list
}

/// The run line's "· edited since run", while `current` (the cell's code
/// now) differs from `ran` (the code that made the output); a click shows
/// what changed. Nothing while the cell runs, or when the code that ran is
/// unknown.
pub fn edited_label(
    current: Signal<String>,
    ran: impl Fn() -> Option<String> + 'static,
    busy: impl Fn() -> bool + 'static,
) -> AnyElement {
    let p = palette();
    let open = signal(false);
    let anchor = element_ref();
    let changed: std::rc::Rc<dyn Fn() -> Option<String>> = std::rc::Rc::new(move || {
        if busy() {
            return None;
        }
        let before = ran()?;
        current.with(|now| (!same_code(now, &before)).then_some(before))
    });
    let shows = changed.clone();
    when(
        move || shows().is_some(),
        move || {
            let changed = changed.clone();
            view()
                .child(
                    view()
                        .element_ref(&anchor)
                        .cursor_pointer()
                        .label("Edited since run".to_string())
                        .tooltip(look::tip(
                            "The code changed after this output was made. Run the cell to update it.",
                        ))
                        .test_id("edited-since-run")
                        .on_press(move || open.update(|o| *o = !*o))
                        .child(
                            text("· edited since run")
                                .text_size(move || px(look::small()))
                                .text_color(p.warn),
                        ),
                )
                .child(when(
                    move || open.get(),
                    move || {
                        let changed = changed.clone();
                        let lines = changed()
                            .map(|before| current.with(|now| diff(&before, now)))
                            .unwrap_or_default();
                        overlay()
                            .anchor(&anchor)
                            .placement(nsh_core::overlay::Placement::Bottom)
                            .align(nsh_core::overlay::Align::Start)
                            .offset(px(4.0))
                            .on_press_outside(move |_: &Point<Points>| open.set(false))
                            .child(
                                // The shared floating surface (the look
                                // refresh).
                                look::float_surface()
                                    .pops_in()
                                    .w(px(400.0))
                                    .p(px(6.0))
                                    .gap(px(4.0))
                                    .test_id("edited-diff")
                                    .child(
                                        view()
                                            .flex_row()
                                            .gap(px(look::GAP_12))
                                            .px(px(look::GAP_8))
                                            .child(
                                                text("- Code that ran")
                                                    .text_size(move || px(look::small()))
                                                    .text_color(p.muted),
                                            )
                                            .child(
                                                text("+ Current code")
                                                    .text_size(move || px(look::small()))
                                                    .text_color(p.muted),
                                            ),
                                    )
                                    .child(
                                        scroll().max_h(px(240.0)).child(
                                            rows(&lines)
                                                .font_family(look::mono_family)
                                                .text_size(move || px(look::small())),
                                        ),
                                    ),
                            )
                    },
                ))
        },
    )
    .into_element()
}

#[cfg(test)]
mod tests {
    use super::{DiffLine, diff};

    #[test]
    fn shows_what_changed() {
        use DiffLine::*;
        assert_eq!(
            diff("a\nb\nc", "a\nB\nc\nd"),
            vec![
                Same("a".into()),
                Removed("b".into()),
                Added("B".into()),
                Same("c".into()),
                Added("d".into()),
            ]
        );
        // Unchanged lines far from a change are left out.
        let before = "1\n2\n3\n4\n5\n6\n7\n8";
        let after = "1\n2\n3\n4\n5\n6\n7\nX";
        assert_eq!(
            diff(before, after),
            vec![
                Gap(5),
                Same("6".into()),
                Same("7".into()),
                Removed("8".into()),
                Added("X".into()),
            ]
        );
    }

    #[test]
    fn a_long_file_with_one_change_shows_just_that_change() {
        let before: String = (0..50_000).map(|i| format!("line {i}\n")).collect();
        let after = before.replace("line 25000\n", "line twenty-five thousand\n");
        let lines = diff(&before, &after);
        assert_eq!(lines.len(), 8, "{lines:?}");
        assert_eq!(lines[3], DiffLine::Removed("line 25000".into()));
        assert_eq!(
            lines[4],
            DiffLine::Added("line twenty-five thousand".into())
        );
    }
}
