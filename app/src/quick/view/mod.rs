//! An explored table's part of the Guide (`app/src/view/quick.rs`): the
//! session's actions, its tables, What we know (the card), Make Plots, Find
//! Changed Genes and Find Enriched Pathways, and the cards over the window
//! (Keep, the archive checklist). The Guide tab's host (`crate::guide`)
//! draws the header and calls [`explored_guide`] when the project has no
//! guided analysis.

mod card;
pub mod differential;
mod make;
mod one_file;
pub mod options_dialog;
pub mod pathways;

use nsh_core::prelude::*;
use sandhill_proto::QuickTableKind;

use super::{KeepReason, Quick};
use crate::look::motion::Moves as _;
use crate::look::{self, Floats as _, Palette};
use crate::welcome::widgets::{self, Kind, Size, Tip as _};
use crate::workbench::Workbench;

pub(in crate::quick) use card::typed_cutoffs;
pub use card::{cutoffs_editor, symbols_line};

/// The width of a fact's name on the card.
pub const FACT_LABEL: f32 = 92.0;
/// Below this editor width the Guide's columns fold into one
/// (`look::GUIDE_FOLD`).
pub const GUIDE_FOLD: f32 = 760.0;
/// The left column of an explored table's Guide (`look::GUIDE_FACTS`).
pub const GUIDE_FACTS: f32 = 320.0;
/// A number field in the Guide (`look::GUIDE_NUMBER_FIELD`).
pub const GUIDE_NUMBER_FIELD: f32 = 72.0;
/// A text field in a Guide form (`look::GUIDE_FORM_FIELD`).
pub const GUIDE_FORM_FIELD: f32 = 240.0;

/// The Guide's palette: Welcome's, whose muted and faint read on solid
/// panes as today's Guide does.
pub(crate) fn gp() -> Palette {
    widgets::wp()
}

/// A small labelled button (Kit's `.small()`), faded and inert when not
/// `on`.
pub(crate) fn small_button(label: &str, kind: Kind, on: bool, act: impl Fn() + 'static) -> View {
    let b = widgets::button(label, None, kind, Size::Row);
    if on {
        b.on_press(act)
    } else {
        widgets::enabled(b, false)
    }
}

/// [`small_button`] for a Stop, which comes where Run was just pressed: a
/// double click there doesn't reach it.
pub(crate) fn stop_button(label: &str, on: bool, act: impl Fn() + 'static) -> View {
    let press = crate::window::not_by_double_click(act);
    let b = widgets::button(label, None, Kind::Plain, Size::Row);
    if on {
        b.on_press(press)
    } else {
        widgets::enabled(b, false)
    }
}

/// [`small_button`], red: what removes or stops something
/// (`widgets::red_button`).
pub(crate) fn red_button(label: &str, on: bool, act: impl Fn() + 'static) -> View {
    widgets::red_button(label, Size::Row, on, act)
}

/// A section's heading in the Guide.
pub(crate) fn heading(label: &str) -> Text {
    let p = gp();
    text(label.to_string())
        .text_size(move || px(look::group_heading()))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.muted)
        .pt(px(look::GAP_8))
}

/// Small text in a colour.
pub(crate) fn line(s: impl Into<String>, color: AdaptiveColor) -> Text {
    text(s.into())
        .text_size(move || px(look::small()))
        .text_color(color)
}

/// `words` in the room that a row has left for them, on one line that ends in
/// "…" when they are longer; the tooltip has the `whole`.
pub(crate) fn gives_way(words: Text, whole: String) -> Text {
    words
        .number_of_lines(1)
        .text_overflow(nsh_core::EllipsizeMode::Tail)
        .flex_shrink(1.0)
        .min_w(px(0.0))
        .tip(whole)
}

/// A field of the card's forms, at the small size.
pub(crate) fn field(value: Signal<String>, placeholder: &str) -> Input {
    widgets::field(value, placeholder).h(move || px(look::control_row()))
}

/// A picked-or-not pill (`Workbench::tab`, Kit's small tab).
pub(crate) fn pill(label: &str, picked: bool, act: impl Fn() + 'static) -> View {
    let p = gp();
    let t = look::tab(label, picked).on_press(act);
    if picked {
        t
    } else {
        t.hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
    }
}

/// The explored table's Guide body: one column when the editor is
/// narrow, else the facts beside what can be made. Redraws as the session
/// changes.
pub fn explored_guide(wb: &Workbench) -> AnyElement {
    let wb = wb.clone();
    dynamic(move || {
        let width = wb.layout.window.get().0;
        let editor = wb.layout.widths(width).1;
        let narrow = editor < GUIDE_FOLD;
        match wb.with_quick(Quick::clone) {
            Some(q) => body(&wb, &q, narrow),
            None => view().into_element(),
        }
    })
    .into_element()
}

fn scroll_column() -> Scroll {
    scroll().flex_1().min_w(px(0.0)).min_h(px(0.0))
}

fn padded(body: View) -> View {
    body.px(px(look::PANE_PAD_X)).py(px(look::PANE_PAD_Y))
}

fn body(wb: &Workbench, q: &Quick, narrow: bool) -> AnyElement {
    let p = gp();
    let facts = facts_column(wb, q);
    // A table typed in Sandhill: its page (the grid, Compare Groups and
    // the notes, with its footer) in place of what can be made.
    let width = wb.layout.window.get_untracked().0;
    let editor = wb.layout.widths(width).1;
    let beside =
        crate::quick::guided::view::notes_beside(editor - GUIDE_FACTS - 2.0 * look::PANE_PAD_X);
    // The page's middle column: the editor less the facts column (unless
    // narrow), the padding and, beside, the notes' share and its gap.
    let room = editor - 2.0 * look::PANE_PAD_X - if narrow { 0.0 } else { GUIDE_FACTS };
    let middle = if beside && !narrow {
        room * (1.0 - crate::quick::guided::view::GUIDE_NOTES_SHARE) - look::GAP_12
    } else {
        room
    };
    // A figure page shown (phase 5) takes the table's place.
    let page = wb
        .page_view(q, beside && !narrow)
        .or_else(|| wb.measure_page(q, beside && !narrow, middle));
    if let Some(page) = page {
        if narrow {
            return view()
                .flex_1()
                .min_h(px(0.0))
                .child(scroll().max_h(percentage(0.4)).child(padded(facts)))
                .child(page)
                .into_element();
        }
        return view()
            .flex_row()
            .flex_1()
            .min_h(px(0.0))
            .items_stretch()
            .child(
                scroll()
                    .flex_shrink_0()
                    .w(px(GUIDE_FACTS))
                    .bg(look::liquid::washed(p.chrome))
                    .border_r(px(look::HAIRLINE))
                    .border_r_color(p.line)
                    .child(padded(facts)),
            )
            .child(page)
            .into_element();
    }
    let make = make_column(wb, q);
    if narrow {
        return scroll_column()
            .child(padded(
                view().gap(px(look::GAP_12)).child(facts).child(make),
            ))
            .into_element();
    }
    view()
        .flex_row()
        .flex_1()
        .min_h(px(0.0))
        .items_stretch()
        .child(
            scroll()
                .flex_shrink_0()
                .w(px(GUIDE_FACTS))
                .bg(look::liquid::washed(p.chrome))
                .border_r(px(look::HAIRLINE))
                .border_r_color(p.line)
                .child(padded(facts)),
        )
        .child(scroll_column().child(padded(make)))
        .into_element()
}

/// The left column: actions, tables, readiness, problems, What we know.
fn facts_column(wb: &Workbench, q: &Quick) -> View {
    let p = gp();
    let ready = q.loaded_in.is_some() && q.busy.is_none();
    let mut actions = view()
        .flex_row()
        .flex_wrap()
        .gap(px(look::GAP_8))
        .child({
            // A table typed or pasted in Sandhill (statistics and graphs,
            // phase 1).
            let wb = wb.clone();
            small_button(
                "New Table…",
                Kind::Plain,
                q.busy.is_none() && q.archive_picker.is_none(),
                move || wb.quick_new_table(),
            )
            .test_id("quick-new-table")
        })
        .child({
            let wb = wb.clone();
            small_button(
                "Add Table…",
                Kind::Plain,
                q.busy.is_none() && q.archive_picker.is_none(),
                move || wb.quick_choose_tables(),
            )
        });
    match (wb.quick_unkept(), wb.quick_folder()) {
        (true, _) => {
            let wb = wb.clone();
            actions = actions.child(small_button(
                "Save Session…",
                Kind::Plain,
                q.keeping.is_none(),
                move || wb.quick_needs_folder(KeepReason::Save),
            ));
        }
        (false, Some(folder)) => {
            actions = actions.child(small_button(
                "Show in Finder",
                Kind::Plain,
                true,
                move || reveal(folder.clone()),
            ));
        }
        (false, None) => {}
    }
    let export = wb.clone();
    actions = actions.child(small_button(
        "Export…",
        Kind::Plain,
        ready && q.keeping.is_none(),
        move || export.quick_needs_folder(KeepReason::Export),
    ));
    // The session packed into one file to send (Q1217, Q1220).
    if q.record == super::GuideRecord::Table {
        let one = wb.clone();
        actions = actions.child(
            small_button(
                "Save as One File…",
                Kind::Plain,
                q.busy.is_none()
                    && q.keeping.is_none()
                    && q.one_file.is_none()
                    && !q.card.tables.is_empty(),
                move || one.one_file_ask(),
            )
            .test_id("quick-save-one-file"),
        );
    }
    let mut body = view().items_start().gap(px(look::GAP_8)).child(actions);
    if let Some(from) = &q.card.opened_from
        && (q.card.scratch || !from.left_out.is_empty())
    {
        body = body.child(one_file::opened_note(from, q.card.kept.is_some()));
    }
    if let Some(path) = &q.saved_as {
        body = body.child(one_file::saved_line(path));
    }
    if let Some(tables) = guide_tables(wb, q) {
        body = body.child(heading("Tables")).child(tables);
    }
    // The session's figure pages (statistics and graphs, phase 5): under
    // its tables, with New Figure Page once a table of measurements is in.
    let measured = q.card.tables.iter().any(|t| t.measure.is_some());
    if measured || !q.card.pages.is_empty() {
        let mut pages = view().items_start().min_w(px(0.0)).gap(px(look::GAP_2));
        for page in &q.card.pages {
            let shown = q.page.as_ref().is_some_and(|(n, _)| *n == page.name);
            let (wb, name) = (wb.clone(), page.name.clone());
            pages = pages.child(pill(&page.name, shown, move || wb.page_open(name.clone())));
        }
        let new = wb.clone();
        body = body.child(heading("Figure pages")).child(pages).child(
            small_button(
                "New Figure Page",
                Kind::Plain,
                q.loaded_in.is_some(),
                move || new.page_new(),
            )
            .test_id("quick-new-figure-page"),
        );
    }
    if q.not_ready {
        body = body.child(
            view()
                .gap(px(look::GAP_8))
                .items_start()
                .child(line(
                    "R isn't ready to explore tables on this Mac yet. Open R and Python in Welcome to see what's missing.",
                    p.warn,
                ))
                .child(small_button("Open R and Python", Kind::Plain, true, {
                    // The project's device: tables are explored on this Mac.
                    let host = wb.host.clone();
                    move || crate::welcome::show_page_on(crate::welcome::Page::Ready, &host)
                })),
        );
    }
    if !q.ai_ready {
        body = body.child(
            view()
                .gap(px(look::GAP_4))
                .items_start()
                .child(line(
                    "Everything here works without AI. To set up a helper, go to Settings, then Agents in Welcome.",
                    p.muted,
                ))
                .child(small_button("Set Up an AI Helper…", Kind::Plain, true, || {
                    crate::welcome::show_page_on(
                        crate::welcome::Page::Accounts,
                        sandhill_link::LOCAL,
                    )
                })),
        );
    }
    if let Some(busy) = &q.busy {
        body = body.child(line(busy.clone(), p.muted));
    }
    if let Some(error) = &q.error {
        // Install beside "Missing R packages" (Juanjose, 2026-12-16), as
        // a Guide step has it (`missing_packages`).
        let shown = line(error.clone(), p.err);
        body = body.child(
            if crate::missing_packages::named_missing(error).is_empty() {
                shown.into_element()
            } else {
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(look::GAP_8))
                    .child(shown.min_w(px(0.0)))
                    .child(crate::missing_packages::explore_button(
                        wb,
                        q.loaded_in.clone(),
                        error,
                    ))
                    .into_element()
            },
        );
    }
    // The install asked for beside it, as it goes and how it ended; it
    // stays once the line has gone ("Installed. Run it again."). The
    // column's own width: a folder's path or a command line that can't
    // wrap would widen the column past its edge.
    body = body.child(
        view()
            .w(px(GUIDE_FACTS - 2.0 * look::PANE_PAD_X))
            .overflow_hidden()
            .child(crate::missing_packages::explore_progress(wb)),
    );
    // A template's packages are also installed from R and Python.
    if q.error
        .as_deref()
        .is_some_and(|error| error.contains("Missing R packages"))
    {
        let host = wb.host.clone();
        body = body.child(small_button(
            "Open R and Python",
            Kind::Plain,
            true,
            move || crate::welcome::show_page_on(crate::welcome::Page::Ready, &host),
        ));
    }
    if let Some(path) = &q.exported {
        let at = path.clone();
        body = body.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(
                    line("Saved the workbook and methods.txt in results.", p.muted)
                        .max_w(px(GUIDE_FORM_FIELD)),
                )
                .child(small_button(
                    "Show in Finder",
                    Kind::Plain,
                    true,
                    move || reveal(at.clone()),
                )),
        );
    }
    // A figure page shown has no facts of its own (phase 5).
    let table = shown_table(q).filter(|_| q.page.is_none());
    if q.page.is_none() && (table.is_some() || q.card_read) {
        body = body.child(heading("What we know"));
        if let Some(suggestions) = card::suggestions(wb, q) {
            body = body.child(suggestions);
        }
    }
    if let Some(table) = table {
        body = body.child(card::card(wb, q, &table));
    }
    body
}

/// The right column: Make Plots, and Find Changed Genes or Find Enriched
/// Pathways for the table's kind, then what the last run said.
fn make_column(wb: &Workbench, q: &Quick) -> View {
    let p = gp();
    let mut make = view().items_start().gap(px(look::GAP_8));
    let Some(table) = shown_table(q) else {
        return make;
    };
    make = make
        .child(heading("Make Plots"))
        .child(make::make(wb, q, &table));
    match table.kind.usable() {
        Some(QuickTableKind::Counts) => {
            make = make
                .child(heading("Find Changed Genes"))
                .child(differential::find_changed_genes_below(wb, q, &table));
        }
        Some(QuickTableKind::Results) => {
            make = make
                .child(heading("Find Enriched Pathways"))
                .child(pathways::find_pathways(wb, q, &table));
        }
        _ => {}
    }
    if let Some(sentence) = &q.sentence {
        make = make.child(
            view()
                .p(px(look::GAP_8))
                .rounded(px(look::CONTROL_RADIUS))
                .bg(p.ink(look::ROW_HOVER))
                .child(line(sentence.clone(), p.text)),
        );
    }
    make
}

/// The card entry of the table shown.
pub(crate) fn shown_table(q: &Quick) -> Option<sandhill_proto::QuickCardTable> {
    let shown = q.shown.as_deref()?;
    q.card.tables.iter().find(|t| t.name == shown).cloned()
}

fn reveal(path: String) {
    crate::tasks::lasting(async move {
        let _ = reveal_path(std::path::PathBuf::from(path)).await;
    });
}

/// The session's tables and the tables made from them, as tabs: the one
/// the Data Explorer shows is picked.
fn guide_tables(wb: &Workbench, q: &Quick) -> Option<View> {
    let mut tables = view().items_start().min_w(px(0.0)).gap(px(look::GAP_2));
    let mut any = false;
    for table in &q.card.tables {
        let typed = table.measure.as_ref().is_some_and(|m| m.typed);
        if !typed && !q.tables.iter().any(|t| t.name == table.name) {
            continue;
        }
        any = true;
        let file = crate::panes::files::names::base_name(&table.file);
        let file = if typed {
            file.trim_end_matches(".tsv")
        } else {
            file
        };
        let label = match &table.sheet {
            Some(sheet) => format!("{file} · {sheet}"),
            None => file.to_string(),
        };
        let picked = q.viewing.as_deref() == Some(&table.name);
        let (wb, name) = (wb.clone(), table.name.clone());
        tables = tables.child(pill(&label, picked, move || wb.quick_pick(name.clone())));
    }
    for (output, _) in &q.outputs {
        any = true;
        let picked = q.viewing.as_deref() == Some(output);
        let (wb, name) = (wb.clone(), output.clone());
        tables = tables.child(pill(output, picked, move || {
            wb.quick_view_output(name.clone())
        }));
    }
    any.then_some(tables)
}

// ---- Cards over the window ------------------------------------------------------

/// A card over the project window, on the dimmed backdrop, as the trust
/// card is.
fn over_window(card: View) -> AnyElement {
    let p = gp();
    view()
        .absolute()
        .inset_0()
        .items_center()
        .justify_center()
        .bg(p.scrim)
        .child(
            card.max_w(relative(0.95))
                .p(px(look::CARD_PAD))
                .gap(px(look::GAP_12))
                .on_float()
                .rises_in()
                // A click on the card is not outside it.
                .on_press(|| {}),
        )
        .into_element()
}

fn card_title(s: impl Into<String>) -> Text {
    text(s.into())
        .text_size(move || px(look::title()))
        .line_height(look::title_line())
        .font_weight(FontWeight::SEMIBOLD)
}

/// The project window's cards for its session: "Keep the plots and steps
/// from …?" and the archive checklist.
pub fn cards(wb: &Workbench) -> AnyElement {
    let wb = wb.clone();
    dynamic(move || {
        let asking = wb.with_quick(|q| {
            (
                q.keeping.is_some(),
                q.archive_picker.is_some(),
                q.one_file.is_some(),
                q.again.is_some(),
            )
        });
        match asking {
            Some((true, ..)) if wb.project_chooser.with(Option::is_none) => keep_card(&wb),
            Some((false, true, ..)) => over_window(archive_card(&wb).w(px(look::CARD_FORM_WIDTH))),
            Some((false, false, true, _)) => one_file::save_card(&wb),
            Some((false, false, false, true)) => one_file::again_card(&wb),
            _ => view().into_element(),
        }
    })
    .into_element()
}

/// "Keep the plots and steps from de_results?" (Juanjose, 2026-11-19): where
/// and under which name, in the trust card's style. Asked on Save
/// Session…, Export…, and closing the project after making something;
/// nothing is made beside the tables before this.
fn keep_card(wb: &Workbench) -> AnyElement {
    let p = gp();
    let Some(Some((keeping, inputs))) =
        wb.with_quick_untracked(|q| q.keeping.clone().map(|k| (k, q.inputs)))
    else {
        return view().into_element();
    };
    let reason = keeping.reason;
    let title = format!("Keep the plots and steps from {}?", wb.quick_name());
    let detail = match reason {
        KeepReason::Close => {
            "Sandhill saves the results and steps.R in a folder with links to your tables. Your tables stay where they are. If you don't keep the session, nothing is left behind."
        }
        KeepReason::Export => {
            "Exported files go in a folder with the results, steps.R and links to your tables. Your tables stay where they are."
        }
        KeepReason::Save => {
            "Sandhill saves the results and steps.R in a folder with links to your tables. Your tables stay where they are. What you make next goes there too."
        }
    };
    let busy = keeping.busy;
    let wide = |b: View| b.w_full();
    let (keep, dont, cancel, change) = (wb.clone(), wb.clone(), wb.clone(), wb.clone());
    let mut buttons = view().gap(px(look::GAP_8)).child(wide(widgets::enabled(
        widgets::button(
            if busy { "Keeping…" } else { "Keep" },
            None,
            Kind::Primary,
            Size::Card,
        )
        .test_id("quick-keep-confirm")
        .on_press(move || keep.quick_keep()),
        !busy,
    )));
    if reason == KeepReason::Close {
        buttons = buttons.child(wide(widgets::enabled(
            widgets::button("Don't Keep", None, Kind::Plain, Size::Card)
                .on_press(move || dont.quick_dont_keep()),
            !busy,
        )));
    }
    buttons = buttons.child(wide(widgets::enabled(
        widgets::button("Cancel", None, Kind::Plain, Size::Card)
            .on_press(move || cancel.quick_cancel_keep()),
        !busy,
    )));
    let escape = wb.clone();
    on_key("escape", move |_| escape.quick_cancel_keep());
    let mut card = view()
        .w(px(look::CARD_FORM_WIDTH))
        .child(card_title(title))
        .child(line(detail, p.muted))
        .child(
            view()
                .gap(px(look::GAP_4))
                .child(line("Folder name", p.muted))
                .child(inputs.map(|i| {
                    let submit = wb.clone();
                    widgets::field(i.keep_name, super::placeholder::KEEP_NAME)
                        .on_submit(move |_: &str| submit.quick_keep())
                })),
        )
        .child(
            view()
                .gap(px(look::GAP_4))
                .child(line("In", p.muted))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(look::GAP_8))
                        .child(
                            line(keeping.parent.clone(), p.text)
                                .flex_1()
                                .min_w(px(0.0))
                                .number_of_lines(1),
                        )
                        .child(
                            small_button("Change…", Kind::Plain, !busy, move || {
                                change.quick_keep_change_folder()
                            })
                            .test_id("quick-keep-change"),
                        ),
                ),
        );
    if let Some(error) = keeping.error {
        card = card.child(line(error, p.err));
    }
    let backdrop = wb.clone();
    view()
        .absolute()
        .inset_0()
        .child(over_window(card.child(buttons)))
        .on_press(move || backdrop.quick_cancel_keep())
        .into_element()
}

/// The archive checklist (`ArchivePicker::render`): which tables of a ZIP
/// or TAR to copy, or to combine into one counts table. `wb` holds the
/// picker; Welcome has its own (`crate::quick::welcome`).
pub fn archive_card(wb: &Workbench) -> View {
    let Some(Some(picker)) = wb.with_quick_untracked(|q| q.archive_picker.clone()) else {
        return view();
    };
    let (tick, all, cancel, open, combine) =
        (wb.clone(), wb.clone(), wb.clone(), wb.clone(), wb.clone());
    archive_view(
        &picker,
        move |a, m, on| {
            tick.update_quick(|q| {
                if let Some(picker) = &mut q.archive_picker {
                    picker.tick(a, m, on)
                }
            })
        },
        move |on| {
            all.update_quick(|q| {
                if let Some(picker) = &mut q.archive_picker {
                    picker.tick_all(on)
                }
            })
        },
        move || cancel.update_quick(|q| q.archive_picker = None),
        move || open.quick_open_archive_selection(false),
        move || combine.quick_open_archive_selection(true),
    )
}

/// The checklist's drawing, shared by a session and Welcome.
pub fn archive_view(
    picker: &super::archive::ArchivePicker,
    tick: impl Fn(usize, usize, bool) + Clone + 'static,
    tick_all: impl Fn(bool) + 'static,
    cancel: impl Fn() + 'static,
    open: impl Fn() + 'static,
    combine: impl Fn() + 'static,
) -> View {
    let p = gp();
    let (total, selected, all_counts) = picker.stats();
    let sample_sheet = picker.sample_sheet;
    let open_ok = if sample_sheet {
        selected == 1
    } else {
        selected > 0 || !picker.tables.is_empty()
    };
    let can_combine = !sample_sheet && selected >= 2 && all_counts;
    let mut list = view().gap(px(look::GAP_8));
    for (a, archive) in picker.archives.iter().enumerate() {
        let name = crate::panes::files::names::base_name(&archive.path).to_owned();
        let mut group = view()
            .gap(px(look::GAP_4))
            .child(line(name, p.text).font_weight(FontWeight::SEMIBOLD));
        if archive.members.is_empty() {
            group = group.child(line("No tables found in this archive.", p.muted));
        }
        for (m, member) in archive.members.iter().enumerate() {
            let tick = tick.clone();
            group = group.child(widgets::checkbox(
                archive.checked[m],
                &member.name,
                move |on| tick(a, m, on),
            ));
        }
        list = list.child(group);
    }
    let mut head = view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(look::GAP_8))
        .child(line(format!("{selected} of {total} selected"), p.muted));
    if !sample_sheet && total > 1 {
        let all = selected == total;
        head = head.child(small_button(
            if all { "Clear Selection" } else { "Select All" },
            Kind::Plain,
            true,
            move || tick_all(!all),
        ));
    }
    let mut buttons = view()
        .flex_row()
        .flex_wrap()
        .justify_end()
        .gap(px(look::GAP_8))
        .child(small_button("Cancel", Kind::Plain, true, cancel))
        .child(small_button(
            if sample_sheet {
                "Import Sample Sheet"
            } else {
                "Open Tables"
            },
            Kind::Primary,
            open_ok,
            open,
        ));
    if can_combine {
        buttons = buttons.child(small_button(
            "Combine into One Counts Table",
            Kind::Plain,
            true,
            combine,
        ));
    }
    let mut card = view()
        .gap(px(look::GAP_8))
        .child(card_title(if sample_sheet {
            "Choose a Sample Sheet"
        } else {
            "Choose Tables from the Archive"
        }))
        .child(line(
            "Sandhill copies only the tables you choose. The archive stays as it is.",
            p.muted,
        ))
        .child(head)
        .child(scroll().max_h(px(look::row() * 8.0)).child(list));
    if can_combine {
        card = card.child(line(
            "To combine samples, Sandhill keeps only the genes found in every file.",
            p.muted,
        ));
    }
    card.child(buttons)
}

/// A tooltip saying what a disabled control still needs.
pub(crate) fn with_tip(v: View, tip: Option<String>) -> View {
    match tip {
        Some(tip) => v.tip(tip),
        None => v,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Guide's footer: Run, then Stop in its place.
    #[component]
    fn Footer() -> impl IntoElement {
        let (running, started, stopped) = (signal(false), signal(0), signal(0));
        view()
            .child(dynamic(move || {
                view().flex_row().justify_end().child(if running.get() {
                    stop_button("Stop", true, move || stopped.update(|n| *n += 1)).test_id("stop")
                } else {
                    small_button("Run", Kind::Primary, true, move || {
                        started.update(|n| *n += 1);
                        running.set(true);
                    })
                    .test_id("run")
                })
            }))
            .child(text(move || {
                format!("started {}, stopped {}", started.get(), stopped.get())
            }))
    }

    #[test]
    fn a_double_click_on_run_doesnt_reach_stop() {
        crate::window::double_click_tests::stops_only_when_meant::<Footer>("id:run", "id:stop");
    }
}
