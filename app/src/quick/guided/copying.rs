//! The tables drawn in a step's page, selected and copied (Juanjose,
//! 2026-12-16, "向导分析里的表格可以选择和复制";
//! `docs/decisions/editor-and-kernels.md`, Data explorer). A drag selects
//! across the cells as on a web page, a Shift-click extends it, ⌘A takes
//! the whole table once it was pressed, and ⌘C copies what is selected: a
//! tab between cells and a line for each row, which Excel and Prism paste
//! as cells (nsh's selectable view joins them so; [`pasted`] then gives
//! numbers and missing values as the data explorer's copy does). Right-click
//! ▸ Copy Whole Table takes every row with the column names. The tables a step
//! opens are the data explorer's and copy as it does
//! (`panes/side/data/copy.rs`).
//!
//! A cell that shows a control says what it copies as ([`copied`]), and
//! the control's own words stay out (`select_none`), so that every row
//! copies as many cells as the column names.

use std::time::Duration;

use nsh_core::element::desktop::{MenuItem, popup_menu_at};
use nsh_core::keymap::{OverFocused, When};
use nsh_core::prelude::*;

use crate::look;

/// A minus sign before a digit as the hyphen Excel and Prism read: the
/// pages draw "−0.13" and "−3 to 5".
fn plain_minus(cell: &str) -> String {
    let mut plain = String::with_capacity(cell.len());
    let mut chars = cell.chars().peekable();
    while let Some(c) = chars.next() {
        let negative = c == '−' && chars.peek().is_some_and(char::is_ascii_digit);
        plain.push(if negative { '-' } else { c });
    }
    plain
}

/// The texts selected, as a spreadsheet takes them: numbers it reads
/// ([`plain_minus`]), and an empty cell where a dash stands for no value.
fn pasted(selected: &str) -> String {
    rows_text(cells(selected)).unwrap_or_else(|| selected.to_string())
}

/// [`pasted`] for the whole table: every row as wide as the column names.
/// The selection ends at the last text that shows something, so the last
/// row comes without the empty cells at its end; a row that says one thing
/// across the table ("Controls") is filled up too.
fn pasted_whole(selected: &str) -> String {
    let mut rows = cells(selected);
    let width = rows.first().map_or(0, Vec::len);
    for row in &mut rows {
        if row.len() < width {
            row.resize(width, String::new());
        }
    }
    rows_text(rows).unwrap_or_else(|| selected.to_string())
}

fn rows_text(rows: Vec<Vec<String>>) -> Option<String> {
    sandhill_daemon::tables::copy_text(&rows).ok()
}

/// The selected texts' rows and cells, each as a spreadsheet takes it.
fn cells(selected: &str) -> Vec<Vec<String>> {
    selected
        .split('\n')
        .map(|row| {
            row.split('\t')
                .map(|cell| match cell {
                    "–" | "—" => String::new(),
                    _ => plain_minus(cell),
                })
                .collect()
        })
        .collect()
}

/// `table` with its texts selectable and the right-click menu that copies
/// them.
pub(crate) fn copies(table: View) -> View {
    let area = element_ref();
    let selected = signal(String::new());
    // ⌘C while this table holds the window's selection: a selection made
    // anywhere else empties `selected`.
    let holds = computed(move || selected.with(|text| !text.is_empty()));
    effect(move || {
        if !holds.get() {
            return;
        }
        let once = KeyOptions {
            when: When::NotEditing,
            repeat: false,
            over_focused: OverFocused::Always,
            ..Default::default()
        };
        on_key_with("mod+c", once, move |_| {
            drop(set_clipboard_text(selected.with_untracked(|s| pasted(s))))
        });
    });
    // Copy Whole Table selects the table, then takes the text that
    // selection reports: the same text ⌘A and ⌘C give.
    let whole = signal(false);
    table
        .element_ref(&area)
        .selectable(true)
        .selection_color(look::text_highlight)
        .on_text_selection_change(move |event: &TextSelectionEvent| {
            selected.set(event.text.clone());
            if whole.get_untracked() && !event.text.is_empty() {
                whole.set(false);
                drop(set_clipboard_text(pasted_whole(&event.text)));
            }
        })
        .on_context_menu(move |event: &ContextMenuEvent| {
            let text = selected.get_untracked();
            let copy = MenuItem::new("Copy")
                .shortcut("mod+c")
                .disabled(text.is_empty());
            drop(popup_menu_at(
                vec![
                    copy.on_select(move || drop(set_clipboard_text(pasted(&text)))),
                    MenuItem::new("Copy Whole Table").on_select(move || {
                        // Cleared first: a table selected whole already
                        // reports nothing when it is selected again.
                        area.clear_selection();
                        whole.set(true);
                        area.select_all();
                        // A table with nothing to select reports nothing:
                        // the next drag in it must not copy by itself.
                        set_timeout(Duration::from_secs(1), move || whole.set(false));
                    }),
                ],
                event.page_position,
            ));
        })
}

/// What a cell copies as when it shows a control (a tick, a field, a row
/// of buttons): its value, drawn nowhere and read by nobody else. It goes
/// after the control in the cell.
pub(crate) fn copied(words: impl IntoReactive<SharedString>) -> View {
    view()
        .absolute()
        .inset_0()
        .justify_center()
        .overflow_hidden()
        .opacity(0.0)
        .pointer_events(PointerEvents::None)
        .accessibility_elements_hidden(true)
        .test_id("copied")
        .child(text(words).text_size(move || px(look::small())))
}

/// What a typed-in cell copies as: what its field holds now.
pub(crate) fn typed(value: Signal<String>) -> View {
    copied(move || SharedString::from(value.get().trim().to_string()))
}

/// A tick as a copy says it.
pub(crate) fn yes_no(on: bool) -> View {
    copied(if on { "Yes" } else { "No" })
}

/// For the pages' tests: right-click ▸ Copy Whole Table on the table
/// around `inside`, and what it put on the test's own clipboard, a line for
/// each row with its cells between " | ".
#[cfg(test)]
pub(crate) fn whole_table(app: &mut nsh_testing::Headless, inside: &str) -> Vec<String> {
    app.set_clipboard(None);
    app.right_click(inside)
        .unwrap_or_else(|e| panic!("{inside}: {e}"));
    app.choose_menu_item("Copy Whole Table")
        .unwrap_or_else(|e| panic!("{inside}: {e}"));
    app.screen()
        .clipboard()
        .unwrap_or_else(|| panic!("{inside}: nothing was copied"))
        .split('\n')
        .map(|row| row.replace('\t', " | "))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use nsh_core::geometry::point;
    use nsh_testing::{DragOptions, Headless};
    use proptest::prelude::*;

    use super::*;
    use crate::quick::guided::reads::view::{cell, cell_text, table_box, table_row};

    #[test]
    fn a_copy_reads_as_numbers_and_empty_cells() {
        assert_eq!(
            pasted("Gene\tShift\tM\nTBP\t−0.13\t–\nGAPDH\t−3 to −1\t—"),
            "Gene\tShift\tM\nTBP\t-0.13\t\nGAPDH\t-3 to -1\t"
        );
        // The whole table's rows are as wide as its column names.
        assert_eq!(
            pasted_whole("Sample\tGroup\tPeaks\nControls\tnone\nK562_2\tK562"),
            "Sample\tGroup\tPeaks\nControls\tnone\t\nK562_2\tK562\t"
        );
        // A minus between words, and a dash inside a text, stay.
        assert_eq!(pasted("Later − first\tA–B"), "Later − first\tA–B");
        assert_eq!(pasted("say \"hi\"\tx"), "\"say \"\"hi\"\"\"\tx");
    }

    proptest! {
        /// A copy keeps its rows and columns whatever its cells hold.
        #[test]
        fn a_copy_keeps_every_cell_in_its_place(
            (rows, columns) in (1..5usize, 2..5usize),
            cells in prop::collection::vec("(TP53|−|–|—|-|[0-9]{1,3}| |é|\\.){0,4}", 20),
        ) {
            let table: Vec<Vec<String>> = (0..rows)
                .map(|r| cells[r * columns..(r + 1) * columns].to_vec())
                .collect();
            let text = table.iter().map(|r| r.join("\t")).collect::<Vec<_>>().join("\n");
            let copy = pasted(&text);
            let back: Vec<Vec<&str>> = copy.split('\n').map(|r| r.split('\t').collect()).collect();
            prop_assert_eq!(back.len(), rows);
            for (row, was) in back.iter().zip(&table) {
                prop_assert_eq!(row.len(), columns);
                for (cell, was) in row.iter().zip(was) {
                    if was == "–" || was == "—" {
                        prop_assert_eq!(*cell, "");
                    } else {
                        prop_assert_eq!(cell.replace('-', "−"), was.replace('-', "−"));
                    }
                }
            }
        }
    }

    static OPENED: AtomicUsize = AtomicUsize::new(0);

    /// Two tables: a row of the first opens something when pressed, as the
    /// image Guide's squares do.
    #[component]
    fn Page() -> impl IntoElement {
        let table = |id: &str, rows: [[&str; 3]; 3]| {
            let mut table = table_box().test_id(id);
            for (i, row) in rows.into_iter().enumerate() {
                let mut line = table_row(i == 0, false).test_id(&format!("{id}-{i}"));
                if i > 0 {
                    line = line.on_press(|| {
                        OPENED.fetch_add(1, Ordering::SeqCst);
                    });
                }
                for text in row {
                    line = line.child(cell(100.0).child(cell_text(text)));
                }
                table = table.child(line);
            }
            table
        };
        view()
            .size_full()
            .gap(px(20.0))
            .child(table(
                "first",
                [
                    ["Gene", "Shift", "M"],
                    ["TBP", "−0.13", "0.21"],
                    ["GAPDH", "+0.02", "–"],
                ],
            ))
            .child(table(
                "second",
                [
                    ["Sample", "Cells", "Share"],
                    ["P01", "39", "8%"],
                    ["P02", "41", "9%"],
                ],
            ))
    }

    #[test]
    fn a_drag_selects_across_the_cells_and_cmd_c_copies_them() {
        let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Page>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(600.0), px(400.0));
        let mut app = Headless::start(config).unwrap();
        app.wait_for_within("id:second", Duration::from_secs(5))
            .unwrap();
        let clipboard = |app: &Headless| app.screen().clipboard().map(str::to_string);
        // From past the end of a row's last cell up to before the first of
        // the row above: both rows, whole.
        let down = px(look::row());
        app.drag(
            "id:first-0 >> text:Gene",
            point(px(230.0), down),
            DragOptions::default(),
        )
        .unwrap();
        app.press_key("meta+c").unwrap();
        let copy = clipboard(&app).unwrap();
        assert!(copy.contains("Shift\tM\nTBP\t-0.13"), "{copy:?}");
        assert_eq!(OPENED.load(Ordering::SeqCst), 0, "a drag opens nothing");
        // A press still opens the row.
        app.press("id:first-1").unwrap();
        assert_eq!(OPENED.load(Ordering::SeqCst), 1);
        // Another table's selection takes ⌘C with it.
        app.drag(
            "id:second-1 >> text:P01",
            point(px(230.0), px(0.0)),
            DragOptions::default(),
        )
        .unwrap();
        app.press_key("meta+c").unwrap();
        let copy = clipboard(&app).unwrap();
        assert!(copy.contains("39") && !copy.contains("TBP"), "{copy:?}");
        // The whole table again and again: it is selected already then.
        for _ in 0..2 {
            assert_eq!(
                whole_table(&mut app, "id:first-0"),
                ["Gene | Shift | M", "TBP | -0.13 | 0.21", "GAPDH | +0.02 | "]
            );
        }
        // Copy takes what is selected.
        app.right_click("id:first-2").unwrap();
        app.choose_menu_item("Copy").unwrap();
        assert!(clipboard(&app).unwrap().starts_with("Gene\tShift"));
    }
}
