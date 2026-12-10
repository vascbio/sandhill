//! Save as One File…'s card, the question for the same file opened again,
//! and the lines under the session's actions (Juanjose, Q1220-Q1225;
//! `crate::quick::one_file`).

use nsh_core::prelude::*;

use super::{card_title, gp, line, over_window, reveal, small_button};
use crate::icons::icon;
use crate::look;
use crate::quick::one_file::{and_list, day_words, opened_line, size_words};
use crate::welcome::widgets::{self, Kind, Size};
use crate::workbench::Workbench;

/// The file's icon as Finder shows it (Q1220), from the brand build.
fn session_icon() -> String {
    use base64::Engine as _;
    static URL: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    URL.get_or_init(|| {
        let png = include_bytes!("../../../assets/icon/session-128.png");
        format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(png)
        )
    })
    .clone()
}

/// Where a copy opened from one file came from (Q1222), and what a newer
/// Sandhill's file left out (Q1224), with the warning mark then.
pub(super) fn opened_note(from: &sandhill_proto::OpenedFrom, kept: bool) -> View {
    let p = gp();
    let warn = !from.left_out.is_empty();
    view()
        .flex_row()
        .items_start()
        .gap(px(look::GAP_8))
        .w_full()
        .p(px(look::GAP_8))
        .rounded(px(look::CONTROL_RADIUS))
        .bg(p.ink(look::ROW_HOVER))
        .child(if warn {
            icon("warning", look::icon_small, p.warn)
        } else {
            icon("folder", look::icon_small, p.muted)
        })
        .child(
            line(opened_line(from, kept), if warn { p.text } else { p.muted })
                .flex_1()
                .min_w(px(0.0)),
        )
        .test_id("quick-opened-from")
}

/// "Saved PSA ELISA.sandhill-session in Desktop.", with Show in Finder.
pub(super) fn saved_line(path: &str) -> View {
    let p = gp();
    let file = crate::panes::files::names::base_name(path).to_string();
    let folder = std::path::Path::new(path)
        .parent()
        .map(|f| crate::panes::files::names::base_name(&f.to_string_lossy()).to_string())
        .unwrap_or_default();
    let at = path.to_string();
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_8))
        .child(
            line(format!("Saved {file} in {folder}."), p.muted)
                .flex_1()
                .min_w(px(0.0)),
        )
        .child(small_button(
            "Show in Finder",
            Kind::Plain,
            true,
            move || reveal(at.clone()),
        ))
}

/// A row of What goes in: a tick, what, and a word on it.
fn goes_in(what: &str, detail: String) -> View {
    let p = gp();
    view()
        .flex_row()
        .items_start()
        .gap(px(look::GAP_8))
        .child(icon("check", look::icon_small, p.ok))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .child(line(what, p.text).font_weight(FontWeight::SEMIBOLD))
                .child(line(detail, p.muted)),
        )
}

fn label(s: &str) -> Text {
    line(s, gp().muted)
}

/// Save as One File… (Q1220, Q1221): the file's name and folder, what
/// goes in and its size, and its icon as Finder shows it.
pub(super) fn save_card(wb: &Workbench) -> AnyElement {
    let p = gp();
    let Some(Some((saving, inputs))) =
        wb.with_quick_untracked(|q| q.one_file.clone().map(|s| (s, q.inputs)))
    else {
        return view().into_element();
    };
    let busy = saving.busy;
    let tables = saving.size.as_ref().map_or(0, |s| s.tables);
    let rows = view()
        .gap(px(look::GAP_8))
        .child(goes_in(
            "The tables",
            match tables {
                0 => "as typed or read in".to_string(),
                1 => "1 table, as typed or read in".to_string(),
                n => format!("{n} tables, as typed or read in"),
            },
        ))
        .child(goes_in(
            "What we know",
            "each answer, each test’s and each figure’s settings, the figure pages".into(),
        ))
        .child(goes_in(
            "The results",
            "the comparisons and the figures, as files that open without R".into(),
        ))
        .child(goes_in(
            "The steps and scripts",
            "steps.R and scripts/, to run again in R".into(),
        ));
    let size = match &saving.size {
        Some(size) => format!(
            "{}. The same plain files as the folder (TSV, JSON, R, PDF and PNG), in a zip under its own name.",
            size_words(size.bytes)
        ),
        None => "Measuring…".to_string(),
    };
    let file = format!(
        "{}.{}",
        inputs
            .map(|i| i.one_file_name.get())
            .unwrap_or_default()
            .trim(),
        sandhill_proto::SESSION_FILE_EXTENSION
    );
    let (save, cancel, change) = (wb.clone(), wb.clone(), wb.clone());
    let escape = wb.clone();
    on_key("escape", move |_| escape.one_file_cancel());
    let mut card = view()
        .w(px(look::CARD_FORM_WIDTH))
        .child(card_title("Save as One File"))
        .child(line(
            "The session packed into one file to send: Sandhill opens it again with a double-click. The session’s folder stays as it is.",
            p.muted,
        ))
        .child(
            view()
                .gap(px(look::GAP_4))
                .child(label("Name"))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(look::GAP_8))
                        .child(inputs.map(|i| {
                            let submit = wb.clone();
                            widgets::field(i.one_file_name, "Session")
                                .flex_1()
                                .on_submit(move |_: &str| submit.one_file_save())
                                .test_id("quick-one-file-name")
                        }))
                        .child(label(".sandhill-session")),
                ),
        )
        .child(
            view().gap(px(look::GAP_4)).child(label("In")).child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_8))
                    .child(
                        line(saving.parent.clone(), p.text)
                            .flex_1()
                            .min_w(px(0.0))
                            .number_of_lines(1),
                    )
                    .child(small_button("Change…", Kind::Plain, !busy, move || {
                        change.one_file_change_folder()
                    })),
            ),
        )
        .child(
            view()
                .gap(px(look::GAP_8))
                .child(label("What goes in"))
                .child(rows)
                .child(line(size, p.muted)),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_12))
                .child(image(session_icon()).size(px(48.0)).flex_none())
                .child(line(file, p.text).flex_1().min_w(px(0.0))),
        );
    if let Some(error) = saving.error {
        card = card.child(line(error, p.err));
    }
    let buttons = view()
        .flex_row()
        .justify_end()
        .gap(px(look::GAP_8))
        .child(widgets::enabled(
            widgets::button("Cancel", None, Kind::Plain, Size::Card)
                .on_press(move || cancel.one_file_cancel()),
            !busy,
        ))
        .child(widgets::enabled(
            widgets::button(
                if busy { "Saving…" } else { "Save" },
                None,
                Kind::Primary,
                Size::Card,
            )
            .on_press(move || save.one_file_save())
            .test_id("quick-one-file-save"),
            !busy && saving.size.is_some(),
        ));
    let backdrop = wb.clone();
    view()
        .absolute()
        .inset_0()
        .child(over_window(card.child(buttons)))
        .on_press(move || backdrop.one_file_cancel())
        .into_element()
}

/// The same file opened again while its copy changed since (Q1223): Go to
/// the Copy, or Open the File Again beside it.
pub(super) fn again_card(wb: &Workbench) -> AnyElement {
    let p = gp();
    let Some(Some(again)) = wb.with_quick_untracked(|q| q.again.clone()) else {
        return view().into_element();
    };
    let name = wb.quick_name();
    let file = crate::panes::files::names::base_name(&again.file).to_string();
    let what = if again.changed.is_empty() {
        "it".to_string()
    } else {
        and_list(&again.changed)
    };
    let detail = format!(
        "You opened this file on {}, and its copy has changed since: {what}.",
        day_words(&again.opened_on)
    );
    let choice = |title: &str, words: String| {
        view()
            .gap(px(look::GAP_2))
            .child(line(title, p.text).font_weight(FontWeight::SEMIBOLD))
            .child(line(words, p.muted))
    };
    let (go, fresh, cancel) = (wb.clone(), wb.clone(), wb.clone());
    let escape = wb.clone();
    on_key("escape", move |_| escape.again_go());
    let card = view()
        .w(px(look::CARD_FORM_WIDTH))
        .child(card_title(format!("{name} is open already")))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_12))
                .child(image(session_icon()).size(px(40.0)).flex_none())
                .child(line(file, p.text).flex_1().min_w(px(0.0))),
        )
        .child(line(detail, p.muted))
        .child(choice(
            "Go to the Copy",
            "Your copy, with its changes. The file is not read again.".into(),
        ))
        .child(choice(
            "Open the File Again",
            format!(
                "A fresh copy of the file as it was sent, beside the one you changed; it is named {}.",
                again.fresh
            ),
        ))
        .child(
            view()
                .flex_row()
                .justify_end()
                .gap(px(look::GAP_8))
                .child(
                    widgets::button("Cancel", None, Kind::Plain, Size::Card)
                        .on_press(move || cancel.again_go()),
                )
                .child(
                    widgets::button("Open the File Again", None, Kind::Plain, Size::Card)
                        .on_press(move || fresh.again_open_fresh())
                        .test_id("quick-again-fresh"),
                )
                .child(
                    widgets::button("Go to the Copy", None, Kind::Primary, Size::Card)
                        .on_press(move || go.again_go())
                        .test_id("quick-again-go"),
                ),
        );
    let backdrop = wb.clone();
    view()
        .absolute()
        .inset_0()
        .child(over_window(card))
        .on_press(move || backdrop.again_go())
        .into_element()
}
