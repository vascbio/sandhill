//! A project window: the title bar, and the three columns under it, flat
//! and edge to edge (Juanjose's design, 2026-11-28,
//! `docs/design/xcode-layout-plan.md`): Files, Variables, Git and Packages
//! by icon tabs on the left, the editor and the Console in the
//! middle, the AI, the Viewer and Help by icon tabs on the right.
//!
//! The frames, bars, sizes and pane buttons are here; what each pane shows
//! is `panes.rs`'s, and the editor's `cells.rs`'s.

use std::time::{Duration, Instant};

use nsh_core::element::{StyleRefinement, desktop};
use nsh_core::geometry::{Axis, Bounds, Points};
use nsh_core::prelude::*;

use crate::icons::{icon, picture};
use crate::layout::{ConsoleTab, Layout, LeftTab, Panel, RightTab, Split};
use crate::look::liquid::{self, Part, Sheet};
use crate::look::motion::Eases as _;
use crate::look::motion::Moves as _;
use crate::look::{self, Floats as _, palette};
use crate::panes::{self, Tab};
use crate::workbench::{SaveAnswer, Workbench};

/// One project's view in the main window (`shell.rs`): its title bar, its
/// columns and its cards. The window itself, its glass and its menus are
/// the shell's.
pub fn project_view(wb: &Workbench) -> View {
    let p = palette();
    view()
        .bg(look::wall_under_columns)
        .text_color(p.text)
        .font_family(look::UI_FONT)
        .text_size(move || px(look::body()))
        .line_height(look::interface_line())
        .child(grounds(wb))
        .child(title_bar(wb))
        .child(columns(wb))
        .child(column_line(wb))
        .child(fill_keys(wb.layout))
        .child(crate::plot_window::window(wb))
        .child(main_menu(wb))
        .child(crate::editor::popups::hover_box(wb))
        .child(crate::editor::language::signature::hint_box(wb))
        .child(crate::panes::import::cards(wb))
        .child(crate::quick::view::cards(wb))
        .child(trust_card(wb))
        .child(crate::guide::start_again::card(wb))
        // A Guide figure's Options… (Juanjose, 2026-12-15).
        .child(crate::quick::guided::figure_options::view::dialog(wb))
        // Statistics and graphs' Options… (Q1378).
        .child(crate::quick::measure::view::options::dialog(wb))
        // Western blot's blot for a figure (Q1378).
        .child(crate::quick::guided::blots::answer_pages::dialog(wb))
        // The image Guide's SuperPlots (Q1378).
        .child(crate::quick::guided::images::view::compare::dialog(wb))
        .child(save_card(wb))
        .child(crate::linked_save::card(wb))
        .child(crate::welcome::project_settings::card(wb))
        .child(crate::panes::packages::irkernel::card(wb))
        .child(crate::device_menu::log_dialog(wb))
        .child(crate::welcome::folder_dialog::render_open(
            wb.project_chooser,
        ))
        .child(crate::notices::stack(wb))
}

// ---- The columns' Liquid Glass -----------------------------------------

/// The columns' grounds on Liquid Glass, behind the title bar and the
/// columns, the window's whole height: the left column's sheet, and one
/// under the middle and the right column together (Juanjose, 2026-12-31,
/// Q1729), so that no seam shows between those two. They take the columns'
/// own room, as the title bar's backdrop does ([`title_backdrop`]). Nothing
/// without Liquid Glass, where each column has its own ground.
fn grounds(wb: &Workbench) -> View {
    let l = wb.layout;
    let widths = column_widths(l);
    view()
        .absolute()
        .inset_0()
        .flex_row()
        .pointer_events(PointerEvents::None)
        // Behind the columns, which stand behind the title bar.
        .z_index(-2)
        .test_id("grounds")
        .style_when(|| !liquid::on(), |s| s.hidden())
        .child(
            view()
                .h_full()
                .test_id("ground-left")
                .style_with(left_room(l, widths))
                .child(liquid::ground(Sheet::Left).absolute().inset_0()),
        )
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .h_full()
                .test_id("ground-rest")
                .style_when(
                    move || !middle_shown(l) && !l.visible(Panel::Right),
                    |s| s.hidden(),
                )
                .child(liquid::ground(Sheet::Middle).absolute().inset_0()),
        )
}

/// The thin line between the middle and the right column on Liquid Glass,
/// from the window's top to its foot, while both show (Juanjose,
/// 2026-12-31, Q1729): the two stand on one sheet.
fn column_line(wb: &Workbench) -> View {
    let l = wb.layout;
    let widths = column_widths(l);
    view()
        .absolute()
        .top(px(0.0))
        .bottom(px(0.0))
        .right(move || px(widths.get().2 - look::HAIRLINE))
        .w(px(look::HAIRLINE))
        .pointer_events(PointerEvents::None)
        .bg(palette().line)
        .test_id("column-line")
        .style_when(
            move || !(liquid::on() && l.visible(Panel::Editor) && l.visible(Panel::Right)),
            |s| s.hidden(),
        )
}

// ---- Title bar ---------------------------------------------------------

/// What is behind the title bar's contents: above each column, that
/// column's background (Juanjose, 2026-11-29: "Match what's below", as
/// Finder's top follows what is under it): Finder's sidebar above the
/// side columns, the middle's surface above the middle. It takes the
/// columns' own room ([`left_room`], [`right_room`], [`middle_shown`]), so
/// it follows them as they hide, are dragged or fill the window; colour
/// only, behind the bar's contents and its gaps.
fn title_backdrop(wb: &Workbench) -> View {
    let l = wb.layout;
    let widths = column_widths(l);
    let front = in_front(wb);
    view()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .right(px(0.0))
        .bottom(px(0.0))
        .flex_row()
        .test_id("title-backdrop")
        .child(
            look::side_pane(move || front.get())
                .h_full()
                .test_id("title-left")
                .style_with(left_room(l, widths)),
        )
        .child(
            look::pane()
                .flex_1()
                .min_w(px(0.0))
                .h_full()
                .test_id("title-middle")
                .style_when(move || !middle_shown(l), |s| s.hidden()),
        )
        .child(
            look::side_pane(move || front.get())
                .h_full()
                .test_id("title-right")
                .style_with(right_room(l, widths)),
        )
}

fn title_bar(wb: &Workbench) -> View {
    let l = wb.layout;
    let search = wb.clone();
    let menu = wb.main_menu;
    let menu_anchor = element_ref();
    let widths = column_widths(l);
    let over_left = title_left(l, widths);
    view()
        .relative()
        .flex_row()
        .items_center()
        // The bar's contents centred, as much room above as below them
        // before the panes (Juanjose, 2026-11-28); all of it moves the
        // window.
        .h(px(look::TITLE_AREA))
        .pt(px(look::TITLE_PAD))
        .pb(px(look::TITLE_PAD))
        .pr(px(look::GAP_6))
        .window_drag(true)
        .child(title_backdrop(wb))
        // Over the left column: the window's buttons and the sidebar button
        // at its start, the device's capsule at its end against the
        // column's edge, no divider (Juanjose, 2026-11-29: "this mac capsule
        // is next to the splitter instead of the traffic lights. do not show
        // space splitter between this mac and the project capsules").
        .child(title_left_block(wb, over_left))
        // Over the middle: the projects and the open files (and Restricted,
        // about the project in front), never past the line between the
        // middle and right columns (Juanjose, 2026-12-16: "所有胶囊保持在
        // 中间栏内"); then the buttons. Clipped at that line as a last
        // resort; the room reaches the bar's top and bottom, so a raised
        // tab's shadow and a focus ring are never cut.
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_1()
                .min_w(px(0.0))
                .h(px(look::TITLE_AREA))
                .overflow_hidden()
                .pl(px(look::GAP_6))
                // With the + it is the bar's 6 points short of the line
                // (`shell::project_capsules`), as the projects start 6
                // points after the left one.
                .pr(px(look::GAP_2))
                .gap(px(look::GAP_6))
                .test_id("title-projects")
                .child(restricted_chip(wb))
                .child(crate::shell::project_capsules(wb)),
        )
        // Plain icon buttons, no capsule around any (Juanjose, 2026-11-29:
        // "Do not use the capsule style for the buttons above the right
        // column"; Home went to the ☰ menu's Welcome): the Console's and
        // the right column's, then search and the menu, two groups set
        // apart by space as before.
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_none()
                .gap(px(TITLE_GROUP_GAP))
                .pl(px(look::GAP_6))
                .pr(px(look::GAP_2))
                // Over the right column it is as wide as the column (less
                // the bar's own 6 points at the window's edge), the
                // buttons at its end, so the projects' room ends at the
                // line. Without the right column, or with it in the
                // middle's place, the buttons take only their own room.
                .style_with(move |s| {
                    if l.visible(Panel::Right) && middle_shown(l) {
                        s.min_w(px((widths.get().2 - look::GAP_6).max(0.0)))
                            .justify_end()
                    } else {
                        s
                    }
                })
                .test_id("title-buttons")
                // The layout capsule and the AI usage at the start of the
                // part over the right column (Juanjose, 2026-12-16, U1–U8;
                // the capsule 2026-12-21, Q1542, Q1543;
                // `agents/title_usage.rs`).
                .child(crate::agents::title_usage::bar(
                    wb,
                    move || l.visible(Panel::Right),
                    move || l.visible(Panel::Right) && middle_shown(l),
                    move || title_room(widths.get().2),
                ))
                .child(
                    title_group()
                        .test_id("layout-buttons")
                        .child(
                            layout_toggle("bottom")
                                .test_id("toggle-console")
                                .tooltip(look::tip("Show or hide the Console"))
                                .on_press(move || toggle_console(l)),
                        )
                        .child(
                            layout_toggle("right")
                                .test_id("toggle-right")
                                .tooltip(look::tip("Show or hide the right panes"))
                                .on_press(move || l.toggle_column(Panel::Right)),
                        ),
                )
                .child(
                    title_group()
                        .child(
                            look::icon_button("search", true, || false)
                                .style_with(liquid::round())
                                .test_id("palette")
                                .tooltip(look::tip("Go to a file or run a command ⌘K"))
                                .on_press(move || {
                                    search.notice.notice(
                                        "Go to File or Command comes with the editor's phase.",
                                    )
                                }),
                        )
                        .child(
                            look::icon_button("menu", true, move || menu.get())
                                .style_with(liquid::round())
                                .element_ref(&menu_anchor)
                                .test_id("main-menu")
                                .tooltip(look::tip("Menu"))
                                .on_press(move || menu.update(|m| *m = !*m)),
                        ),
                )
                // The device menu, when the ☰ menu's device row opened it:
                // under the ☰ button.
                .child(crate::shell::Shell::current_shell().map(|shell| {
                    crate::shell::device_menu_overlay(&shell, wb, menu_anchor, Align::End, true)
                })),
        )
}

/// How wide the title bar's part over the left column is (tracked): the
/// left column's width, so its right edge is the line between the left
/// column and the one after it, This Mac against it and the projects after
/// it. `None` while the left column is hidden (by its button, a drag, or
/// another pane filling the window): the device capsule hides with it. While the
/// left column is the only one on screen (it fills the window, or the
/// others are hidden) there is no line: the part keeps the width the
/// column has beside the middle, where the line comes back.
pub fn title_left(l: Layout, widths: Memo<(f32, f32, f32)>) -> Memo<Option<f32>> {
    computed(move || {
        if !l.visible(Panel::Left) {
            return None;
        }
        if l.visible(Panel::Editor) || l.visible(Panel::Console) || l.visible(Panel::Right) {
            return Some(widths.get().0);
        }
        let width = l.window.get().0;
        Some(
            crate::layout::column_widths_least(
                width,
                (true, true, l.show_right.get()),
                l.left_width.get(),
                l.right_part.get(),
                crate::layout::left_min(),
            )
            .0,
        )
    })
}

/// How far This Mac stands from the left column's edge: the title bar's
/// gap, as far as the projects stand after it (no line is drawn there
/// since Juanjose, 2026-11-29: "remove the grey vertical grey lines
/// between column panes").
pub const DEVICE_TO_LINE: f32 = look::GAP_6;

/// The title bar's part over the left column (Juanjose, 2026-11-29): from
/// the window's edge, the room for its buttons and the sidebar button;
/// at its end the device's capsule, [`DEVICE_TO_LINE`] from the column's
/// line, which cuts its name short, then shows only its logo and dot,
/// then steps aside rather than reach the sidebar button. No divider: the
/// columns' backdrops meet there. With the left column hidden only the
/// sidebar button stays, and the projects follow it.
fn title_left_block(wb: &Workbench, over_left: Memo<Option<f32>>) -> View {
    let l = wb.layout;
    let shown = move || over_left.get().is_some();
    view()
        .flex_row()
        .items_center()
        .flex_none()
        .h_full()
        .pl(px(look::TITLE_BAR_LEFT))
        .gap(px(look::GAP_6))
        .overflow_hidden()
        .test_id("title-left-block")
        .style_with(move |s| match over_left.get() {
            Some(w) => s.w(px(w)).pr(px(DEVICE_TO_LINE)),
            None => s,
        })
        // The sidebar button follows the window's buttons (Juanjose's
        // design for the window, 2026-11-28).
        .child(
            layout_toggle("left")
                .test_id("toggle-left")
                .tooltip(look::tip("Show or hide the left panes"))
                .on_press(move || l.toggle_column(Panel::Left)),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_end()
                .flex_1()
                .min_w(px(0.0))
                .style_when(move || !shown(), |s| s.hidden())
                .child(crate::shell::device_capsule(wb, over_left)),
        )
}

/// The space between the title bar's groups of buttons, and between the
/// buttons of a group.
const TITLE_GROUP_GAP: f32 = 10.0;
const TITLE_BUTTON_GAP: f32 = 2.0;

/// What the title bar's part over a right column `right` wide leaves for
/// the layout capsule and the AI usage: the part (the column less the
/// bar's 6 points at the window's edge), less its own room at its ends
/// and its two groups of two buttons, set apart.
fn title_room(right: f32) -> f32 {
    right
        - look::GAP_6
        - (look::GAP_6 + look::GAP_2)
        - 2.0 * TITLE_GROUP_GAP
        - 2.0 * (2.0 * look::control_card() + TITLE_BUTTON_GAP)
}

fn title_group() -> View {
    view()
        .flex_row()
        .items_center()
        .flex_none()
        .gap(px(TITLE_BUTTON_GAP))
}

/// A title-bar button that shows or hides `column`, in Apple's look
/// (Juanjose, 2026-12-06): a window with a sidebar or a panel along the
/// bottom, the same icon and colour shown or hidden, as search and the
/// menu beside it; the column appearing or going is the only sign.
fn layout_toggle(column: &'static str) -> View {
    look::icon_button(&format!("layout.{column}"), true, || false).style_with(liquid::round())
}

/// The ☰ menu's Appearance row, with what is chosen at its right; it opens
/// System, Light and Dark under it, the chosen one checked.
fn appearance_rows(menu: Signal<bool>) -> AnyElement {
    let p = palette();
    let choices = signal(false);
    dynamic(move || {
        let _ = crate::settings::changed();
        let chosen = crate::settings::appearance();
        let name = match chosen.as_deref() {
            Some("light") => "Light",
            Some("dark") => "Dark",
            _ => "System",
        };
        let showing = choices.get();
        let mut rows = view().gap(px(look::GAP_2)).child(
            look::menu_row(Some("theme.dark"), "Appearance", Some(name), false)
                .test_id("mm-appearance")
                .child(look::turned_at(
                    "main-menu-appearance",
                    showing,
                    1.0,
                    icon("chevron.right", look::icon_small, p.muted),
                ))
                .on_press(move || choices.update(|c| *c = !*c)),
        );
        if showing {
            for (label, theme) in [
                ("System", None),
                ("Light", Some("light")),
                ("Dark", Some("dark")),
            ] {
                let picked = chosen.as_deref() == theme;
                rows = rows.child(
                    look::menu_row(picked.then_some("check"), label, None, false)
                        .pl(move || px(look::GAP_6 + look::icon() + look::icon_gap()))
                        .test_id(&format!("mm-appearance-{}", label.to_lowercase()))
                        .on_press(move || {
                            menu.set(false);
                            choose_appearance(theme);
                        }),
                );
            }
        }
        rows
    })
    .into_element()
}

/// The ☰ menu's Appearance: System, Light or Dark, kept for next time in
/// the settings both apps share (as General's Theme).
fn choose_appearance(theme: Option<&str>) {
    crate::settings::save_appearance(theme);
    set_color_scheme(match theme {
        Some("light") => Appearance::Light,
        Some("dark") => Appearance::Dark,
        _ => Appearance::System,
    });
}

/// The ☰ menu's Welcome: brings Welcome up as it was left, beside the
/// main window (stage 4 of `docs/design/done/welcome-back-plan.md`, as before
/// 2026-12-01).
pub fn show_welcome(_wb: &Workbench) {
    crate::welcome::show();
}

/// The title bar's mark of Restricted Mode; it asks again.
fn restricted_chip(wb: &Workbench) -> AnyElement {
    let p = palette();
    let restricted = wb.restricted_signal();
    let asking = wb.asking_trust;
    when(
        move || restricted.get(),
        move || {
            view()
                .flex_row()
                .items_center()
                .flex_none()
                .h(move || px(look::control_row()))
                .px(px(look::GAP_8))
                .gap(px(look::GAP_4))
                .rounded_full()
                .bg(p.warn.opacity(0.16))
                .hover(move |s| s.bg(p.warn.opacity(0.26)))
                .test_id("restricted-chip")
                .tooltip(look::tip(
                    "Restricted Mode: nothing starts in this folder until you trust it",
                ))
                .on_press(move || asking.set(true))
                .child(icon("lock", look::icon_small, p.warn))
                .child(
                    text("Restricted")
                        .text_size(move || px(look::small()))
                        .text_color(p.text),
                )
        },
    )
    .into_element()
}

/// A project capsule's documents, after a divider (`document_tab`).
pub fn document_tabs(wb: &Workbench, picked: bool) -> AnyElement {
    if picked {
        // At their own width while they fit, else folded into one capsule
        // (`title_tabs`).
        return crate::title_tabs::strip(wb);
    }
    tabs_row(wb, false).into_element()
}

/// The project in front's tabs at their own width (`picked`), or another
/// project's as small icons inside its capsule.
pub(crate) fn tabs_row(wb: &Workbench, picked: bool) -> View {
    view()
        .flex_row()
        .items_center()
        .gap(px(if picked { look::GAP_2 } else { 0.0 }))
        .flex_shrink(if picked { 1.0 } else { 0.0 })
        .test_id(if picked { "file-tabs" } else { "capsule-files" })
        // The Guide leads them, in a guided project (`guide`).
        .child(crate::guide::tab(wb, picked))
        // The Signal of a Bulk ATAC-seq analysis, beside the Guide
        // (`panes/signal`).
        .child(crate::panes::signal::tab(wb, picked))
        .child(crate::panes::pipeline_map::tab(wb, picked))
        .child(document_tab(wb, picked))
        // A Git diff's tab, after the document's (`panes/git/diff.rs`).
        .child(crate::panes::git::diff::tab(wb, picked))
}

/// A file's tab name: its file name, or its sample's stand-in name while a
/// positive line is set with the group names hidden (tracked).
pub(crate) fn file_tab_label(wb: &Workbench, rel: &str) -> String {
    wb.project_path()
        .and_then(|p| wb.images_hidden_names(&p))
        .and_then(|names| wb.images.hidden_tab_name(rel, &names))
        .unwrap_or_else(|| rel.rsplit('/').next().unwrap_or(rel).to_string())
}

/// Brings `rel`'s document in front of the Guide, the Signal, the
/// Pipeline map and a Git diff, as its tab does.
pub(crate) fn show_file(wb: &Workbench, rel: String) {
    wb.git.diff_shown.set(false);
    wb.guide.selected.set(false);
    wb.signal.inner().shown.set(false);
    wb.pipeline_map.shown.set(false);
    wb.open_file(rel);
}

/// The project's open documents (today's `top_bar.rs`). In the project in
/// front, one tab each: its icon and name; the shown one, or one with
/// unsaved changes, has its close button after the name (a dot that turns
/// into the cross under the pointer when unsaved), the others show it
/// over their icon under the pointer. In the other projects, one icon per
/// kind of file, with how many when several and a dot when unsaved.
fn document_tab(wb: &Workbench, picked: bool) -> AnyElement {
    let wb = wb.clone();
    let (tabs, open, parked_dirty, dirty) = (wb.tabs, wb.open_file, wb.parked_dirty, wb.dirty);
    let diff_shown = wb.git.diff_shown;
    let guide = wb.guide;
    let signal_shown = wb.signal.inner().shown;
    let map_shown = wb.pipeline_map.shown;
    let p = palette();
    // One ref per file, kept by this lasting scope, so the pill outside the
    // rebuilt tabs slides from one to the next (Juanjose, 2026-11-26).
    let owner = Owner::current();
    let refs = std::rc::Rc::new(std::cell::RefCell::new(std::collections::HashMap::<
        String,
        ElementRef,
    >::new()));
    let ref_of = move |rel: &str| -> ElementRef {
        *refs
            .borrow_mut()
            .entry(rel.to_string())
            .or_insert_with(|| owner.run(element_ref))
    };
    let pill_ref = ref_of.clone();
    // The samples' stand-in names while a positive line is set with the
    // group names hidden: an analysis field's tab names its sample so.
    let hidden_wb = wb.clone();
    let hidden = computed(move || {
        hidden_wb
            .project_path()
            .and_then(|p| hidden_wb.images_hidden_names(&p))
    });
    let front = computed(move || {
        if diff_shown.get() || guide.selected.get() || signal_shown.get() || map_shown.get() {
            return None;
        }
        open.get().filter(|rel| tabs.with(|t| t.contains(rel)))
    });
    let tabs_row = dynamic(move || {
        let list = tabs.get();
        if list.is_empty() {
            return None;
        }
        let shown = open.get();
        let is_dirty = move |rel: &str| {
            if shown_is(open, rel) {
                dirty.get()
            } else {
                parked_dirty.with(|d| d.contains(rel))
            }
        };
        // Inside another project's capsule, its file icons follow a
        // divider; the project in front's tabs stand on their own after its
        // capsule (Juanjose's design for the window, 2026-11-28).
        let mut row = view()
            .flex_row()
            .items_center()
            .gap(px(if picked { look::GAP_2 } else { 0.0 }))
            // Crowded, the tabs give way and cut their names short, so the
            // title bar's buttons keep their room (as drawn).
            .flex_shrink(if picked { 1.0 } else { 0.0 })
            .child((!picked).then(look::capsule_divider));
        if picked {
            for rel in list {
                let label = hidden
                    .with(|h| {
                        h.as_ref()
                            .and_then(|names| wb.images.hidden_tab_name(&rel, names))
                    })
                    .unwrap_or_else(|| rel.rsplit('/').next().unwrap_or(&rel).to_string());
                let front = shown.as_deref() == Some(rel.as_str())
                    && !diff_shown.get()
                    && !guide.selected.get()
                    && !signal_shown.get()
                    && !map_shown.get();
                let unsaved = is_dirty(&rel);
                let (show, close) = (wb.clone(), wb.clone());
                let (show_rel, close_rel) = (rel.clone(), rel.clone());
                let unsaved_signal = signal(unsaved);
                let close_button = tab_close(unsaved_signal)
                    .test_id(&format!("close-{rel}"))
                    .on_press(move || {
                        close.close_tab(close_rel.clone());
                    });
                let icon_pic =
                    picture(&crate::icons::file_icon(&rel), look::icon).test_id("tab-picture");
                let trailing = front || unsaved;
                let lead = if trailing {
                    icon_pic.into_element()
                } else {
                    // The close button over the icon, under the pointer;
                    // the slot is the picture's size, so the name sits the
                    // icon gap from it (the close circle centred over it).
                    view()
                        .relative()
                        .size(move || px(look::icon()))
                        .items_center()
                        .justify_center()
                        .child(view().group_hover(|s| s.opacity(0.0)).child(icon_pic))
                        .child(
                            close_button
                                .clone()
                                .absolute()
                                .top(move || px((look::icon() - 16.0) / 2.0))
                                .left(move || px((look::icon() - 16.0) / 2.0))
                                .opacity(0.0)
                                .group_hover(|s| s.opacity(1.0)),
                        )
                        .into_element()
                };
                let mut tab = look::pill_tab_with_icon(&label, front, Some(lead))
                    .h(move || px(look::title_tab_h()))
                    .flex_shrink(1.0)
                    // A long name is cut short (`title_tabs`).
                    .max_w(px(look::TITLE_TAB_MAX))
                    .group()
                    .element_ref(&ref_of(&rel))
                    .test_id(&format!("file-tab-{rel}"))
                    .tooltip(look::tip(&rel))
                    .on_press(move || show_file(&show, show_rel.clone()));
                if trailing {
                    tab = tab.pr(px(3.0)).child(close_button);
                }
                row = row.child(tab);
            }
        } else {
            // One icon per kind, as today's `collapsed_file_groups`.
            let mut groups: Vec<(String, Vec<String>)> = Vec::new();
            for rel in list {
                let key = crate::icons::file_icon(&rel);
                match groups.iter_mut().find(|(k, _)| *k == key) {
                    Some((_, files)) => files.push(rel),
                    None => groups.push((key, vec![rel])),
                }
            }
            for (key, files) in groups {
                let unsaved = files.iter().any(|f| is_dirty(f));
                let count = (files.len() > 1).then(|| files.len().to_string());
                row = row.child(
                    view()
                        .flex_row()
                        .items_center()
                        .px(px(5.0))
                        .gap(px(3.0))
                        .tooltip(look::tip(&files.join("\n")))
                        .child(picture(&key, look::icon))
                        .child(count.map(|c| {
                            text(c)
                                .text_size(move || px(look::label()))
                                .text_color(p.muted)
                        }))
                        .child(unsaved.then(|| look::dot(p.muted).size(px(4.0)))),
                );
            }
        }
        Some(row)
    });
    if !picked {
        return tabs_row.into_element();
    }
    view()
        .relative()
        .flex_row()
        .items_center()
        .flex_shrink(1.0)
        .child(
            look::tab_pill(move || front.get().map(|rel| pill_ref(&rel)), || 0.0)
                .style_with(liquid::skin(Part::Raised)),
        )
        .child(tabs_row)
        .into_element()
}

fn shown_is(open: Signal<Option<String>>, rel: &str) -> bool {
    open.with(|o| o.as_deref() == Some(rel))
}

/// A tab's close button (`app/src/look.rs` `close_circle`): a 16 px
/// circle with a muted cross; with unsaved changes, a dot that turns into
/// the cross under the pointer.
/// The circle a file tab's close button shows.
const TAB_CLOSE_CIRCLE: f32 = 16.0;
/// How far a file tab's close button answers: 20 points, as every close
/// button does (Juanjose, 2026-11-26).
const TAB_CLOSE_AREA: f32 = 20.0;

/// A file tab's close button: today's 16-point circle (a dot while unsaved
/// that turns into the cross under the pointer), answering presses in a
/// 20-point area around it; its margins give the extra room back, so the
/// tab keeps its width and look.
pub(crate) fn tab_close(dirty: Signal<bool>) -> View {
    let p = palette();
    view()
        .group()
        .size(px(TAB_CLOSE_AREA))
        .m(px(-(TAB_CLOSE_AREA - TAB_CLOSE_CIRCLE) / 2.0))
        .flex_none()
        .items_center()
        .justify_center()
        // The keyboard's ring, round around the circle (Q961).
        .focus_visible(|s| look::focus_ring(s).rounded_full())
        .test_id("close-tab")
        .child(
            view()
                .relative()
                .size(px(TAB_CLOSE_CIRCLE))
                .items_center()
                .justify_center()
                .rounded_full()
                .group_hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
                .child(
                    look::dot(p.muted)
                        .absolute()
                        .size(px(6.0))
                        .style_when(move || !dirty.get(), |s| s.hidden())
                        .group_hover(|s| s.opacity(0.0)),
                )
                .child(
                    view()
                        .opacity(0.0)
                        .style_when(move || !dirty.get(), |s| s.opacity(1.0))
                        .group_hover(|s| s.opacity(1.0))
                        .child(look::close_cross()),
                ),
        )
}

/// The shown document's kernel, when it runs: its id, its name, whether
/// it is running code, and what else uses it (the Console).
fn shown_kernel(wb: &Workbench) -> Option<(String, String, bool, Vec<String>)> {
    let crate::workbench::Session::Ready(id) = wb.session.get_untracked() else {
        return None;
    };
    let info = wb.kernels_pane.sessions.with_untracked(|all| {
        all.iter()
            .find(|s| s.id == id && s.status != sandhill_proto::SessionStatus::Ended)
            .cloned()
    });
    let busy = info.as_ref().is_some_and(|s| s.pending_runs > 0);
    let name = wb.document_kernel().unwrap_or_default();
    let label = wb
        .kernels
        .with_untracked(|k| {
            k.iter()
                .find(|k| k.name == name)
                .map(|k| k.display_name.clone())
        })
        .or_else(|| info.map(|s| s.kernel))
        .unwrap_or_else(|| "its kernel".into());
    let mut others = Vec::new();
    if wb
        .bottom
        .console
        .kernel()
        .is_some_and(|(console, _)| console == id)
    {
        others.push("Console".to_string());
    }
    Some((id, label, busy, others))
}

/// The open file's names an AI conversation may use: relative to the
/// project, and in full.
fn file_names(wb: &Workbench, rel: &str) -> Vec<String> {
    let mut names = vec![rel.to_string()];
    if let Some(full) = wb.join(rel) {
        names.push(full);
    }
    names
}

/// Whether running AI conversations are about open file `rel`.
pub fn conversations_about(wb: &Workbench, rel: &str) -> bool {
    let names = file_names(wb, rel);
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    !wb.agents.running_about(&names).is_empty()
}

/// Whether closing the shown file asks: its kernel runs, or AI
/// conversations about it do (Juanjose, 2026-11-15).
pub fn close_asks(wb: &Workbench) -> bool {
    shown_kernel(wb).is_some()
        || wb
            .open_file
            .get_untracked()
            .is_some_and(|rel| conversations_about(wb, &rel))
}

/// The card shown before the shown document closes (today's close card,
/// Juanjose 2026-11-15, `docs/design/done/close-file-plan.md`): "Close x?",
/// what still runs, a tick to shut its kernel down and one per AI
/// conversation about it to stop (none ticked, so closing keeps
/// background work), then Cancel, Don't Save (with unsaved changes) and
/// Save and Close (or Close). Opening another file while one has unsaved
/// changes asks "Save changes to x?" the same way. Escape cancels. A
/// linked data file's card takes its place while it asks; its answer
/// carries this one on (`crate::linked_save`).
fn save_card(wb: &Workbench) -> AnyElement {
    let p = palette();
    let asking = wb.asking_save;
    let linked = wb.linked.shown;
    let wb = wb.clone();
    when(
        move || asking.with(Option::is_some) && linked.with(Option::is_none),
        move || {
            let (save, discard, cancel) = (wb.clone(), wb.clone(), wb.clone());
            let esc = wb.clone();
            let cancel_button = wb.clone();
            let saving = wb.saving;
            look::on_escape(move || esc.answer_save(SaveAnswer::Cancel));
            let closing = asking.with_untracked(|a| a.as_deref() == Some(""));
            let dirty = wb.dirty.get_untracked();
            let name = wb
                .open_file
                .get_untracked()
                .map(|f| f.rsplit('/').next().unwrap_or(&f).to_string())
                .unwrap_or_default();
            let file = wb.open_file.get_untracked().unwrap_or_default();
            let kernel = closing.then(|| shown_kernel(&wb)).flatten();
            let conversations = if closing {
                let names = file_names(&wb, &file);
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                wb.agents.running_about(&names)
            } else {
                Vec::new()
            };
            let kernel_ticked = signal(false);
            let stop_ticked = signal(std::collections::HashSet::<String>::new());
            // What was ticked stops once the file has closed, not before (a
            // failed save keeps it open, and nothing stops). The ticks are
            // read as the button is pressed: the card is gone by then.
            let stop = {
                let wb = wb.clone();
                let kernel = kernel.as_ref().map(|k| k.0.clone());
                move || {
                    let session = kernel.clone().filter(|_| kernel_ticked.get_untracked());
                    let terminals = stop_ticked.get_untracked();
                    let daemon = wb.daemon();
                    wb.after_close(move || {
                        let Some(daemon) = daemon else {
                            return;
                        };
                        if let Some(session) = session {
                            daemon.fire(sandhill_proto::Call::Shutdown { session });
                        }
                        for terminal in terminals {
                            // Stopped, not forgotten: it stays in the AI pane.
                            daemon.fire(sandhill_proto::Call::StopTerminal { terminal });
                        }
                    });
                }
            };
            let (stop_save, stop_discard) = (stop.clone(), stop);
            let title = if closing {
                format!("Close {name}?")
            } else {
                format!("Save changes to {name}?")
            };
            let reason = match (kernel.is_some(), conversations.len()) {
                (false, 0) => "Your changes are lost if you don't save them.".to_string(),
                (true, 0) => "Its kernel is still running.".to_string(),
                (false, 1) => "An AI conversation about it is still running.".to_string(),
                (false, n) => format!("{n} AI conversations about it are still running."),
                (true, 1) => {
                    "Its kernel and an AI conversation about it are still running.".to_string()
                }
                (true, n) => {
                    format!("Its kernel and {n} AI conversations about it are still running.")
                }
            };
            let mut ticks = view().gap(px(look::GAP_8));
            if let Some((_, label, busy, others)) = &kernel {
                let note = match (busy, others.is_empty()) {
                    (true, true) => Some("Running code now".to_string()),
                    (true, false) => Some(format!(
                        "Running code now · also used by {}",
                        others.join(", ")
                    )),
                    (false, false) => Some(format!("Also used by {}", others.join(", "))),
                    (false, true) => None,
                };
                let label = format!("Shut down {label}");
                ticks = ticks.child(
                    view()
                        .gap(px(2.0))
                        .test_id("close-kernel")
                        .child(dynamic(move || {
                            crate::welcome::widgets::checkbox(
                                kernel_ticked.get(),
                                &label,
                                move |on| kernel_ticked.set(on),
                            )
                        }))
                        .child(note.map(|n| {
                            text(n)
                                .pl(px(22.0))
                                .text_size(move || px(look::small()))
                                .text_color(p.muted)
                        })),
                );
            }
            for c in conversations {
                let label = format!("Stop \u{201c}{}\u{201d}", c.title);
                let note = format!(
                    "{} · {}",
                    c.agent,
                    if c.working { "working" } else { "waiting" }
                );
                let id = c.id.clone();
                ticks = ticks.child(
                    view()
                        .gap(px(2.0))
                        .child(dynamic(move || {
                            let id = id.clone();
                            let on = stop_ticked.with(|t| t.contains(&id));
                            crate::welcome::widgets::checkbox(on, &label, move |on| {
                                stop_ticked.update(|t| {
                                    if on {
                                        t.insert(id.clone());
                                    } else {
                                        t.remove(&id);
                                    }
                                })
                            })
                        }))
                        .child(
                            text(note)
                                .pl(px(22.0))
                                .text_size(move || px(look::small()))
                                .text_color(p.muted),
                        ),
                );
            }
            view()
                .absolute()
                .inset_0()
                .items_center()
                .justify_center()
                .bg(p.scrim)
                .on_press(move || cancel.answer_save(SaveAnswer::Cancel))
                .child(
                    view()
                        .w(px(look::CARD_WIDTH))
                        .max_w(relative(0.95))
                        .p(px(look::CARD_PAD))
                        .gap(px(look::GAP_12))
                        .on_float()
                        .rises_in()
                        .test_id("close-card")
                        .on_press(|| {})
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(look::GAP_12))
                                .child(picture(&crate::icons::file_icon(&file), look::icon_large))
                                .child(
                                    text(title)
                                        .flex_1()
                                        .text_size(move || px(look::title()))
                                        .line_height(look::title_line())
                                        .font_weight(FontWeight::SEMIBOLD),
                                ),
                        )
                        .child(text(reason).text_color(p.muted))
                        .child(ticks)
                        .child(
                            view()
                                .flex_row()
                                .justify_end()
                                .gap(px(look::GAP_8))
                                .child(button("Cancel", false).test_id("save-cancel").on_press(
                                    move || cancel_button.answer_save(SaveAnswer::Cancel),
                                ))
                                .child(dirty.then(|| {
                                    let stop = stop_discard.clone();
                                    button("Don't Save", false)
                                        .test_id("save-discard")
                                        .on_press(move || {
                                            stop();
                                            discard.answer_save(SaveAnswer::Discard)
                                        })
                                }))
                                .child({
                                    let s = save.clone();
                                    let stop = stop_save.clone();
                                    // Its words change in place (Q1504 A).
                                    button_saying(
                                        move || {
                                            match (saving.get(), dirty, closing) {
                                                (true, ..) => "Saving…",
                                                (false, true, true) => "Save and Close",
                                                (false, true, false) => "Save",
                                                (false, false, _) => "Close",
                                            }
                                            .to_string()
                                        },
                                        true,
                                    )
                                    .test_id("save-save")
                                    .on_press(move || {
                                        stop();
                                        s.answer_save(if dirty {
                                            SaveAnswer::Save
                                        } else {
                                            SaveAnswer::Discard
                                        })
                                    })
                                }),
                        ),
                )
        },
    )
    .into_element()
}

/// The title bar's menu (`app/src/shell/main_menu.rs`): opening a
/// project and the middle column's panes. Outside clicks and Escape close
/// it.
pub(crate) fn main_menu(wb: &Workbench) -> AnyElement {
    let open = wb.main_menu;
    let wb = wb.clone();
    when(
        move || open.get(),
        move || {
            let l = wb.layout;
            let folder = wb.clone();
            let welcome = wb.clone();
            let project_wb = wb.clone();
            on_key("escape", move |_| open.set(false));
            let row = |id: &str, symbol: Option<&str>, label: &str, keys: &str| {
                look::menu_row(symbol, label, (!keys.is_empty()).then_some(keys), false).test_id(id)
            };
            let check = move |on: bool| on.then_some("check");
            view()
                .absolute()
                .inset_0()
                .on_press(move || open.set(false))
                .child(
                    // The floating surface and its menu rows (Juanjose,
                    // 2026-11-26; the shared rules).
                    look::menu()
                        .test_id("main-menu-list")
                        .absolute()
                        // Under the menu button.
                        .top(px(look::TITLE_AREA - look::TITLE_PAD + look::GAP_4))
                        .right(px(look::GAP_6))
                        .w(px(260.0))
                        .on_press(|| {})
                        .child(
                            row("mm-open", Some("folder"), "Open project…", "⌘O").on_press(
                                move || {
                                    open.set(false);
                                    crate::menus::open_folder(&folder);
                                },
                            ),
                        )
                        // Welcome with the house, as it was left (stage 4 of
                        // `docs/design/done/welcome-back-plan.md`).
                        .child(row("mm-welcome", Some("welcome"), "Welcome", "").on_press(
                            move || {
                                open.set(false);
                                show_welcome(&welcome);
                            },
                        ))
                        .child(device_row(&wb, open))
                        // The panes' rows.
                        .child(
                            view()
                                .gap(px(look::GAP_2))
                                .child(look::menu_separator())
                                .child(dynamic(move || {
                                    row("mm-middle", check(l.show_middle.get()), "Show editor", "")
                                        .on_press(move || {
                                            open.set(false);
                                            l.toggle_column(Panel::Editor);
                                        })
                                }))
                                .child(dynamic(move || {
                                    row(
                                        "mm-console",
                                        check(l.show_middle.get() && l.show_console.get()),
                                        "Show console",
                                        "⌘J",
                                    )
                                    .on_press(move || {
                                        open.set(false);
                                        toggle_console(l);
                                    })
                                })),
                        )
                        // A guided project's layout and its Guide tab.
                        .child(crate::guide::menu_rows(&wb, open, row))
                        // The project's own: its settings, and closing it.
                        .child(dynamic(move || {
                            let settings_wb = project_wb.clone();
                            let close_wb = project_wb.clone();
                            project_wb.project.with(Option::is_some).then(|| {
                                view()
                                    .gap(px(look::GAP_2))
                                    .child(look::menu_separator())
                                    .child(
                                        row(
                                            "mm-settings",
                                            Some("settings"),
                                            "Project settings…",
                                            "",
                                        )
                                        .on_press(
                                            move || {
                                                open.set(false);
                                                crate::welcome::project_settings::show(
                                                    &settings_wb,
                                                );
                                            },
                                        ),
                                    )
                                    .child(
                                        row("mm-close", Some("close"), "Close project", "")
                                            .on_press(move || {
                                                open.set(false);
                                                crate::shell::close_project(&close_wb);
                                            }),
                                    )
                            })
                        }))
                        // The theme, moved here from the title bar (Juanjose,
                        // 2026-11-26, question 16); General has it too.
                        .child(look::menu_separator())
                        .child(appearance_rows(open)),
                )
        },
    )
    .into_element()
}

/// The widest a Linux device's version is in the ☰ menu's device row
/// ("Rocky Linux 9.4 (Blue Onyx)" is cut short), so the device's name keeps
/// its room in the menu's width.
const DEVICE_VERSION_WIDEST: f32 = 110.0;

/// The ☰ menu's device row: the device's name and logo, as its capsule
/// shows them, opening the same device menu under the ☰ button (Juanjose,
/// 2026-11-29: another way into it, shown always, the capsule being hidden
/// with the left column).
fn device_row(wb: &Workbench, menu: Signal<bool>) -> AnyElement {
    let p = palette();
    let (host, system, wb) = (wb.host.clone(), wb.system, wb.clone());
    dynamic(move || {
        let mark = crate::shell::device_mark(&host, &system.get());
        // A Linux device's version beside its name (Juanjose, 2026-12-15),
        // cut short before the name: the label takes what the row leaves.
        let version = crate::device_menu::device_version(&wb);
        look::menu_row(Some(mark), &crate::welcome::host_label(&host), None, false)
            .test_id("mm-device")
            .child(version.map(|version| {
                text(version)
                    .max_w(px(DEVICE_VERSION_WIDEST))
                    .min_w(px(0.0))
                    .number_of_lines(1)
                    .text_overflow(nsh_core::EllipsizeMode::Tail)
                    .text_size(move || px(look::small()))
                    .text_color(p.muted)
                    .test_id("mm-device-version")
            }))
            .child(icon("chevron.right", look::icon_small, p.muted))
            .on_press(move || {
                menu.set(false);
                if let Some(shell) = crate::shell::Shell::current_shell() {
                    crate::shell::open_device_menu_at_main(&shell);
                }
            })
    })
    .into_element()
}

/// View → Console (⌘J): the pane under the editor, shown or hidden.
/// The capsule's Console button, ⌘J and the ☰ menu's Show console: the
/// Console, Terminal and Jobs hidden, or shown again (with the middle). As
/// the column buttons, it follows what is on screen while a pane fills the
/// window.
pub fn toggle_console(l: Layout) {
    let on = untracked(|| l.visible(Panel::Console));
    batch(|| {
        l.unfill();
        if on {
            l.show_console.set(false);
        } else {
            l.show_middle.set(true);
            l.show_console.set(true);
        }
    });
}

// ---- Columns -----------------------------------------------------------

/// The size of the window this view is in. `window()` is the app's first
/// window's (Welcome's, when the app starts on it); each project window
/// reads its own, where the platform reports it.
fn own_size(this: &Option<desktop::WindowRef>) -> Size<Points> {
    reported_size(this).unwrap_or_else(window)
}

/// The size that the window this view is in reports itself, once it does.
fn reported_size(this: &Option<desktop::WindowRef>) -> Option<Size<Points>> {
    this.as_ref()
        .and_then(|w| w.state())
        .map(|s| s.content_bounds.size)
        .filter(|s| s.width.0 > 0.0)
}

/// The columns' widths in this window (tracked).
fn column_widths(l: Layout) -> Memo<(f32, f32, f32)> {
    computed(move || l.widths(l.window.get().0))
}

/// The left column's room: none while it is hidden, the whole row while
/// it is the only column, else its width. The title bar's backdrop above
/// it takes the same ([`title_backdrop`]).
fn left_room(
    l: Layout,
    widths: Memo<(f32, f32, f32)>,
) -> impl Fn(StyleRefinement) -> StyleRefinement + 'static {
    move |s| {
        if !l.visible(Panel::Left) {
            s.hidden()
        } else if !l.visible(Panel::Editor) && !l.visible(Panel::Right) {
            s.flex_1()
        } else {
            s.w(px(widths.get().0)).flex_none()
        }
    }
}

/// The right column's room: none while it is hidden, the middle's room
/// too while the middle is hidden, else its width.
fn right_room(
    l: Layout,
    widths: Memo<(f32, f32, f32)>,
) -> impl Fn(StyleRefinement) -> StyleRefinement + 'static {
    move |s| {
        if !l.visible(Panel::Right) {
            s.hidden()
        } else if !l.visible(Panel::Editor) {
            // The middle's room, when it is hidden.
            s.flex_1()
        } else {
            s.w(px(widths.get().2)).flex_none()
        }
    }
}

/// Whether the middle column shows: the editor, the Console or both. It
/// takes what room the side columns leave.
fn middle_shown(l: Layout) -> bool {
    l.visible(Panel::Editor) || l.visible(Panel::Console)
}

/// Keeps `wb`'s layout told of its window's size (the columns).
pub(crate) fn keep_window_size(wb: &Workbench) {
    let l = wb.layout;
    let this = wb.window.borrow().clone();
    let sized = this.clone();
    effect(move || {
        let w = own_size(&sized);
        l.window.set((w.width.0, w.height.0));
    });
    // Widths saved as shares of the window are read once, so only against
    // this window's own size, never another's (Welcome's is the app's first).
    effect(move || {
        if l.old_shares.get().is_some()
            && let Some(own) = reported_size(&this)
        {
            l.carry_over(own.width.0);
        }
    });
}

fn columns(wb: &Workbench) -> View {
    let l = wb.layout;
    keep_window_size(wb);
    let widths = column_widths(l);
    view()
        .flex_1()
        .flex_row()
        .min_h(px(0.0))
        // The panes' top line, under the title bar's room.
        .border_t(px(look::HAIRLINE))
        .border_t_color(palette().line)
        // On Liquid Glass they reach the window's top, behind the title bar,
        // and what scrolls passes under its capsules; their first rows stand
        // where they do elsewhere.
        .style_with(|s| {
            if liquid::on() {
                s.mt(px(-look::TITLE_AREA))
                    .z_index(-1)
                    .border_t_color(look::clear())
            } else {
                s
            }
        })
        .child(left_column(wb, widths))
        // A line stays while it is dragged, even after the drag has hidden
        // its column, so dragging back shows the column again.
        .child(splitter(l, Split::Left, move || {
            (l.visible(Panel::Left) || l.dragging.get() == Some(Split::Left))
                && (l.visible(Panel::Editor) || l.visible(Panel::Right))
        }))
        .child(middle_column(wb))
        .child(splitter(l, Split::Right, move || {
            (l.visible(Panel::Right) || l.dragging.get() == Some(Split::Right))
                && l.visible(Panel::Editor)
        }))
        .child(right_column(wb, widths))
}

/// Remembers `panel` as the one in use when a click inside it ends: View ▸
/// Fill the Window fills it.
fn in_use(l: Layout, panel: Panel) -> impl Fn(&MouseEvent) + 'static {
    move |_: &MouseEvent| {
        if l.in_use.get_untracked() != panel {
            l.in_use.set(panel);
        }
    }
}

/// A double-click on a pane's top row (where nothing else answers it)
/// fills the window with the pane, or brings the others back (Juanjose
/// after stage 2, question 363).
pub fn fills_on_double_click(l: Layout, panel: Panel) -> impl Fn(&PressEvent) + 'static {
    move |e: &PressEvent| {
        // A third click doesn't undo it.
        if e.clicks == 2 {
            l.fill(panel);
        }
    }
}

/// Longer than a double click takes.
const DOUBLE_CLICK: Duration = Duration::from_secs(5);

/// Whether `press` is the second of a double click that began before the
/// button under it `came`: on the one that stood there, so it isn't meant
/// for this one. The Mac counts the clicks, by its own double-click time and
/// by the place; a third in a row is meant. A button that was there all
/// along takes a second click: the first may only have brought the window
/// forward.
pub fn began_before(press: &PressEvent, came: Instant) -> bool {
    press.clicks == 2 && came.elapsed() < DOUBLE_CLICK
}

/// `press` for a button that comes where the one just pressed stood, as Stop
/// does where Run was: a double click on that one stops nothing (Juanjose,
/// 2026-12-25). To be called as the button is made.
pub fn not_by_double_click(press: impl Fn() + 'static) -> impl Fn(&PressEvent) + 'static {
    let came = Instant::now();
    move |e: &PressEvent| {
        if !began_before(e, came) {
            press();
        }
    }
}

/// The pane View ▸ Fill the Window fills: the one last clicked in while it
/// shows, else the editor; while a pane fills the window, the others come
/// back.
pub fn fill_in_use(l: Layout) {
    if l.filled.get_untracked().is_some() {
        l.unfill();
        return;
    }
    let panel = l.in_use.get_untracked();
    let panel = if untracked(|| l.visible(panel)) {
        panel
    } else {
        Panel::Editor
    };
    l.fill(panel);
}

/// Escape brings the other panes back around a pane filling the window,
/// once nothing opened after it (a popup, a menu, a question) or a field
/// with a use for the key (a completion list, a selection) takes it first.
fn fill_keys(l: Layout) -> AnyElement {
    when(
        move || l.filled.get().is_some(),
        move || {
            on_key_with(
                "escape",
                KeyOptions {
                    when: nsh_core::keymap::When::Always,
                    ..Default::default()
                },
                move |_| l.unfill(),
            );
            view().absolute()
        },
    )
    .into_element()
}

/// A side column's tab, mirrored both ways with the layout's (others pick
/// tabs through the layout).
fn side_tab(
    get: impl Fn() -> Tab + Copy + 'static,
    set: impl Fn(Tab) + Copy + 'static,
) -> Signal<Tab> {
    let picked = signal(untracked(get));
    effect(move || set(picked.get()));
    effect(move || picked.set(get()));
    picked
}

/// Whether this project's window is in front (has the keyboard focus); in
/// front until the window reports. The side columns' opaque sidebar
/// follows it with Glass off, as AppKit's material does with Glass on.
fn in_front(wb: &Workbench) -> Memo<bool> {
    let this = wb.window.borrow().clone();
    computed(move || {
        this.as_ref()
            .and_then(|w| w.state())
            .is_none_or(|s| s.focused)
    })
}

/// The left column as Finder's sidebar, no line at its edge: Files,
/// Variables, Git and Packages by icon tabs (Juanjose, 2026-11-28,
/// question 322; 2026-11-29: "left and right column of sandhill the same
/// left background pane settings of finder"; Kernels moved to the device
/// menu the same day).
fn left_column(wb: &Workbench, widths: Memo<(f32, f32, f32)>) -> View {
    let l = wb.layout;
    let picked = side_tab(
        move || Tab::Left(l.left_tab.get()),
        move |tab| {
            if let Tab::Left(t) = tab {
                l.left_tab.set(t);
            }
        },
    );
    let front = in_front(wb);
    look::side_pane(move || front.get())
        .relative()
        .h_full()
        .test_id("left-column")
        .on_mouse_up(in_use(l, Panel::Left))
        .style_with(left_room(l, widths))
        .child(icon_frame(
            wb,
            vec![
                ("folder", "tab-files", Tab::Left(LeftTab::Files)),
                ("outline", "tab-variables", Tab::Left(LeftTab::Variables)),
                ("git.branch", "tab-git", Tab::Left(LeftTab::Git)),
                ("package", "tab-packages", Tab::Left(LeftTab::Packages)),
            ],
            picked,
        ))
}

/// The right column as Finder's sidebar, like the left, no line at its
/// edge (Juanjose, 2026-11-29: "remove the grey vertical grey lines
/// between column panes"; the backgrounds set the columns apart): the AI,
/// the Viewer and Help by icon tabs (question 324; Plots went on
/// 2026-12-07, question 847;
/// Juanjose, 2026-11-29, replacing his note after stage 2 that gave it
/// Welcome's page).
fn right_column(wb: &Workbench, widths: Memo<(f32, f32, f32)>) -> View {
    let l = wb.layout;
    let picked = side_tab(
        move || Tab::Right(l.right_tab.get()),
        move |tab| {
            if let Tab::Right(t) = tab {
                l.right_tab.set(t);
            }
        },
    );
    let front = in_front(wb);
    look::side_pane(move || front.get())
        .relative()
        .h_full()
        .test_id("right-column")
        .on_mouse_up(in_use(l, Panel::Right))
        .style_with(right_room(l, widths))
        .child(icon_frame(
            wb,
            vec![
                ("chat", "tab-ai", Tab::Right(RightTab::Ai)),
                ("viewer", "tab-viewer", Tab::Right(RightTab::Viewer)),
                ("help", "tab-help", Tab::Right(RightTab::Help)),
            ],
            picked,
        ))
}

fn middle_column(wb: &Workbench) -> View {
    let l = wb.layout;
    let diff_shown = wb.git.diff_shown;
    let signal_shown = wb.signal.inner().shown;
    let map_shown = wb.pipeline_map.shown;
    let guide_wb = wb.clone();
    let guide_shown = computed(move || guide_wb.guide_active());
    let console = signal(Tab::Console(ConsoleTab::default()));
    effect(move || {
        if let Tab::Console(t) = console.get() {
            l.console_tab.set(t);
        }
    });
    effect(move || console.set(Tab::Console(l.console_tab.get())));
    view()
        .flex_1()
        .min_w(px(0.0))
        .h_full()
        .style_when(move || !middle_shown(l), |s| s.hidden())
        .child(
            look::pane()
                .flex_1()
                .min_h(move || px(look::side_bar()))
                .on_mouse_up(in_use(l, Panel::Editor))
                .style_when(
                    move || {
                        !l.visible(Panel::Editor)
                            || diff_shown.get()
                            || guide_shown.get()
                            || signal_shown.get()
                            || map_shown.get()
                    },
                    |s| s.hidden(),
                )
                .child(panes::side::data::editor(wb, crate::cells::editor_pane(wb))),
        )
        // The Guide takes the document's place while it is active.
        .child(
            crate::guide::view_in_editor(wb)
                .on_mouse_up(in_use(l, Panel::Editor))
                .style_with(liquid::below_title),
        )
        // The Signal takes the document's place while its tab is picked.
        .child(
            crate::panes::signal::view_in_editor(wb)
                .on_mouse_up(in_use(l, Panel::Editor))
                .style_with(liquid::below_title),
        )
        // The pipeline's map, and the popups of its stations.
        .child(
            crate::panes::pipeline_map::view_in_editor(wb)
                .on_mouse_up(in_use(l, Panel::Editor))
                .style_with(liquid::below_title),
        )
        .child(crate::panes::pipeline_map::popups(wb))
        // A Git diff takes the document's place while its tab is picked.
        .child(
            crate::panes::git::diff::view_in_editor(wb)
                .on_mouse_up(in_use(l, Panel::Editor))
                .style_with(liquid::below_title)
                .style_when(move || !l.visible(Panel::Editor), |s| s.hidden()),
        )
        // Folded, the Console's line stays: dragged up, it opens again.
        .child(splitter(l, Split::Console, move || {
            l.visible(Panel::Editor) && l.visible(Panel::Console)
        }))
        .child(
            look::pane()
                .relative()
                .border_t(px(look::HAIRLINE))
                .border_t_color(palette().line)
                .test_id("console-panel")
                .on_mouse_up(in_use(l, Panel::Console))
                .style_with(move |s| {
                    if !l.visible(Panel::Console) {
                        s.hidden()
                    } else if !l.visible(Panel::Editor) {
                        liquid::below_title(s.flex_1())
                    } else {
                        s.h(px(l.console_height(l.window.get().1))).flex_none()
                    }
                })
                .child(console_frame(
                    wb,
                    vec![
                        ("Console", "tab-console", Tab::Console(ConsoleTab::Console)),
                        (
                            "Terminal",
                            "tab-terminal",
                            Tab::Console(ConsoleTab::Terminal),
                        ),
                        ("Jobs", "tab-jobs", Tab::Console(ConsoleTab::Jobs)),
                    ],
                    console,
                )),
        )
}

/// A tab's body, made the first time its tab is picked and kept while
/// another shows, so a pane keeps its state (a terminal, a scroll position)
/// across tabs.
fn tab_bodies(wb: &Workbench, tabs: &[Tab], picked: Signal<Tab>) -> View {
    let mut body = view().flex_1().min_h(px(0.0));
    for &tab in tabs {
        let shown = computed(move || picked.get() == tab);
        let made = signal(false);
        effect(move || {
            if shown.get() {
                made.set(true);
            }
        });
        let wb = wb.clone();
        body = body.child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .style_when(move || !shown.get(), |s| s.hidden())
                .child(dynamic(move || {
                    made.get().then(|| match tab {
                        Tab::Left(t) => panes::left_body(&wb, t),
                        Tab::Right(t) => panes::right_body(&wb, t),
                        Tab::Console(t) => panes::console_body(&wb, t),
                    })
                })),
        );
    }
    body
}

/// A side column's frame: its icon tabs at the top in one track across the
/// column, as Xcode's (Juanjose, 2026-11-29: "use xcode's style of tabs in
/// left and right columns"; they were grouped tightly in the middle,
/// 2026-11-28), the picked one's inner capsule sliding to it, the picked
/// one naming its pane; under them, for a pane with tools, a row with its
/// tools, naming the pane only when the tab is too narrow to (Juanjose,
/// 2026-12-20); then the picked pane. The bar stands above the pane's body (Juanjose after stage 3,
/// question 380; [`panes::floats`]) and has no colour of its own, so the
/// column's sidebar shows (2026-11-29).
fn icon_frame(
    wb: &Workbench,
    tabs: Vec<(&'static str, &'static str, Tab)>,
    picked: Signal<Tab>,
) -> View {
    let p = palette();
    let l = wb.layout;
    let column = match tabs.first().map(|t| t.2) {
        Some(Tab::Right(_)) => Panel::Right,
        _ => Panel::Left,
    };
    let floating = computed(move || panes::floats(picked.get()));
    let refs: Vec<(Tab, ElementRef)> = tabs.iter().map(|t| (t.2, element_ref())).collect();
    let pill_refs = refs.clone();
    // The room between the track's insets, as laid out (a filled column
    // too): it decides whether the picked tab's name shows.
    let inner = signal(0.0_f32);
    let count = tabs.len();
    let track_ref = element_ref();
    let mut track = look::icon_tab_track(move || {
        let now = picked.get();
        pill_refs.iter().find(|(t, _)| *t == now).map(|(_, r)| *r)
    })
    .test_id(match column {
        Panel::Right => "right-track",
        _ => "left-track",
    })
    .element_ref(&track_ref)
    .on_layout(move |b: &Bounds<Points>| {
        let room = b.size.width.0 - 2.0 * look::ICON_TAB_INSET;
        if (room - inner.get_untracked()).abs() > 0.25 {
            inner.set(room);
        }
    });
    // A new pick, by a press or from elsewhere (a menu, a shortcut, Ask
    // AI): the tabs' widths change on the plate's spring with it, so the
    // other icons move along instead of jumping (none with Reduce Motion).
    // The width of `tab` picked and named, or none when the track has too
    // little room for its name.
    let named_w = move |tab: Tab| {
        let (whole, short) = look::icon_tab_name_widths(panes::name(tab));
        look::icon_tab_named_w(inner.get(), count, whole, short)
    };
    let was = std::cell::Cell::new(untracked(|| picked.get()));
    effect(move || {
        let now = picked.get();
        if was.replace(now) != now
            && let Some(slide) = look::motion::tab_slide()
        {
            track_ref.animate_layout(slide);
        }
    });
    for ((symbol, id, tab), (_, r)) in tabs.iter().copied().zip(refs) {
        let name = panes::name(tab);
        let doing = (tab == Tab::Right(RightTab::Ai)).then(|| ai_doing(wb, picked));
        let on = computed(move || picked.get() == tab);
        // The picked tab's width with its name, while the track has room
        // for at least the name's first letters.
        let named = computed(move || on.get().then(|| named_w(tab)).flatten());
        // Each tab an even share of the track, its icon in the middle; the
        // picked one at least as wide as its name needs.
        track = track.child(
            view()
                .relative()
                .flex_1()
                .min_w(move || px(named.get().unwrap_or_else(look::icon_tab_w)))
                .test_id(id)
                .element_ref(&r)
                .role(AccessibilityRole::Tab)
                .label(name.to_string())
                .tooltip(look::tip(name))
                // The keyboard's ring, round as the inner capsule.
                .focus_visible(|s| look::focus_ring(s).rounded_full())
                .on_press(move |e: &PressEvent| {
                    picked.set(tab);
                    fills_on_double_click(l, column)(e);
                })
                .child(icon_tab(
                    symbol,
                    name,
                    on,
                    computed(move || named.get().is_some()),
                    doing.map(ai_dot),
                )),
        );
    }
    let row_id = match tabs.first().map(|t| t.2) {
        Some(Tab::Right(_)) => "right-tabs",
        _ => "left-tabs",
    };
    let tabs_row = view()
        .flex_row()
        .items_center()
        .flex_none()
        .test_id(row_id)
        .on_press(fills_on_double_click(l, column))
        .h(move || px(look::side_bar()))
        .px(px(look::GAP_6))
        .overflow_hidden()
        .border_b(px(look::HAIRLINE))
        .border_b_color(p.line)
        .style_when(move || floating.get(), liquid::no_line)
        .child(track);
    // The pane's name shows once: on its picked tab, not again in the row
    // of its tools, unless the column is too narrow for the tab to show it,
    // when the row names the pane (Juanjose, 2026-12-20). Before the track
    // is laid out neither shows it.
    let row_names = computed(move || inner.get() > 0.0 && named_w(picked.get()).is_none());
    let head = {
        let wb = wb.clone();
        dynamic(move || {
            let tab = picked.get();
            panes::has_head(tab).then(|| {
                pane_head_row()
                    .test_id("pane-head")
                    // The screen reader still hears whose tools these are.
                    .role(AccessibilityRole::Toolbar)
                    .label(panes::name(tab).to_string())
                    .child(
                        text(panes::name(tab))
                            .test_id("pane-head-name")
                            .text_size(move || px(look::label()))
                            .number_of_lines(1)
                            .style_when(move || !row_names.get(), |s| s.hidden()),
                    )
                    .child(panes::tools(&wb, tab))
            })
        })
    };
    let bar = view()
        .flex_none()
        .z_index(1)
        .bg(look::bar_bg(false))
        .style_with(liquid::below_title)
        .style_when(
            move || floating.get(),
            |s| s.absolute().top(px(0.0)).left(px(0.0)).right(px(0.0)),
        )
        .child(liquid::scroll_edge(
            move || floating.get(),
            liquid::Edge::Side,
        ))
        .child(tabs_row)
        .child(head);
    let all: Vec<Tab> = tabs.iter().map(|t| t.2).collect();
    view()
        .flex_1()
        .min_h(px(0.0))
        .child(bar)
        .child(tab_bodies(wb, &all, picked))
}

/// What an agent is doing, for the AI tab's dot.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AgentDoing {
    Nothing,
    Working,
    Waiting,
}

/// The AI tab's dot while another tab of the right column shows: an agent
/// waits for you (the warning colour) or works (the busy colour)
/// (Juanjose's design for the window, 2026-11-28, question 324).
fn ai_doing(wb: &Workbench, picked: Signal<Tab>) -> Memo<AgentDoing> {
    let agents = wb.agents.clone();
    let wb = wb.clone();
    computed(move || {
        if picked.get() == Tab::Right(RightTab::Ai) {
            AgentDoing::Nothing
        } else if agents.any_waiting() || crate::quick::guided::ai_work::waiting(&wb) {
            AgentDoing::Waiting
        } else if agents.any_working() {
            AgentDoing::Working
        } else {
            AgentDoing::Nothing
        }
    })
}

fn ai_dot(doing: Memo<AgentDoing>) -> View {
    let p = palette();
    // At the icon's top right corner, a little outside it: the running mark
    // while an agent works (Juanjose, 2026-12-18; a cyan dot before), the
    // warning colour's dot while one waits for you.
    view()
        .absolute()
        .top(px(-2.0))
        .right(px(-4.0))
        .size(px(6.0))
        .test_id("ai-dot")
        .child(dynamic(move || match doing.get() {
            AgentDoing::Working => look::motion::running_dot(6.0),
            _ => view().size(px(6.0)).rounded_full().bg(p.warn),
        }))
        .style_when(move || doing.get() == AgentDoing::Nothing, |s| s.hidden())
}

/// An icon tab: its share of the track, the inner capsule's height, its
/// icon at the title bar's size in the middle, muted; in the text colour
/// while picked (the inner capsule behind it shows that) or pointed at, on
/// the hover wash, as round as the inner capsule (the shared rules).
/// While picked and `named`, its pane's `name` follows the icon at the
/// label size (Juanjose, 2026-12-20), cut short with an ellipsis when the
/// tab is narrower ([`look::icon_tab_named_w`]). Built once and restyled
/// as the pick changes, so a switch moves its icon and name smoothly with
/// the tab's width. `badge` sits at the icon's corner (the AI tab's dot).
fn icon_tab(
    symbol: &'static str,
    name: &'static str,
    on: Memo<bool>,
    named: Memo<bool>,
    badge: Option<View>,
) -> View {
    let p = palette();
    // The hover wash, only on a tab that isn't picked.
    let wash = view()
        .absolute()
        .top(px(0.0))
        .bottom(px(0.0))
        .left(px(0.0))
        .right(px(0.0))
        .rounded_full()
        .group_hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
        .style_when(move || on.get(), |s| s.hidden());
    // Muted, in the text colour under the pointer or while picked.
    let mark = view()
        .relative()
        .flex_none()
        .items_center()
        .justify_center()
        .child(
            view()
                .group_hover(|s| s.opacity(0.0))
                .style_when(move || on.get(), |s| s.opacity(0.0))
                .child(icon(symbol, look::icon_large, p.muted)),
        )
        .child(
            view()
                .absolute()
                .opacity(0.0)
                .group_hover(|s| s.opacity(1.0))
                .style_when(move || on.get(), |s| s.opacity(1.0))
                .child(icon(symbol, look::icon_large, p.text)),
        )
        .child(badge);
    // The name opens out from the icon's side: kept in the row, no room
    // and no gap before it while the tab isn't named, so a switch moves
    // the icon over as the name's room grows, on the tab's spring, and the
    // name fades in as the plate comes. The tab itself names it for the
    // screen reader and in its tooltip.
    let words = view()
        .test_id("tab-name")
        .flex_shrink(1.0)
        .min_w(px(0.0))
        .overflow_hidden()
        .ml(move || px(if named.get() { look::icon_gap() } else { 0.0 }))
        .style_when(move || !named.get(), |s| s.max_w(px(0.0)))
        .bind_motion(&look::motion::fades_in_when(move || named.get()))
        .child(
            text(name)
                .text_size(move || px(look::label()))
                .text_color(p.text)
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .accessibility_elements_hidden(true)
                // The tab losing its name drops it at once, so no letter
                // stays behind while its room closes.
                .style_when(move || !named.get(), |s| s.opacity(0.0)),
        );
    view()
        .relative()
        .flex_row()
        .items_center()
        .justify_center()
        .px(px(look::TAB_PAD))
        .h(move || px(look::icon_tab_h() - 2.0 * look::ICON_TAB_INSET))
        .rounded_full()
        // A tab growing for its name shows it as the room comes.
        .overflow_hidden()
        .group()
        .child(wash)
        .child(mark)
        .child(words)
}

/// The Console panel (Juanjose's design, 2026-11-28, question 323): its
/// header holds the Console, Terminal and Jobs as tabs, the picked one's
/// tools (the Console's kernel picker, restart, shut down, interrupt, ⋯)
/// and the fold button, which minimizes the three to the header and the
/// Console's input line (Juanjose, 2026-11-29; `Layout::minimize_console`).
/// The header is solid and stands above its body (question 380;
/// [`panes::floats`]).
fn console_frame(
    wb: &Workbench,
    tabs: Vec<(&'static str, &'static str, Tab)>,
    picked: Signal<Tab>,
) -> View {
    let l = wb.layout;
    let p = palette();
    let folded = computed(move || l.console_folded());
    let floating = computed(move || panes::floats(picked.get()) && !folded.get());
    // One raised pill behind the tabs slides to the picked one (Juanjose,
    // 2026-11-26; the tabs themselves only change their text colour).
    let refs: Vec<(Tab, ElementRef)> = tabs.iter().map(|t| (t.2, element_ref())).collect();
    let pill_refs = refs.clone();
    let mut track = look::capsule(look::tab_track())
        .style_with(liquid::skin(Part::Track))
        .relative()
        .gap(px(1.0))
        .flex_shrink(1.0)
        .child(look::tab_pill(
            move || {
                let now = picked.get();
                pill_refs.iter().find(|(t, _)| *t == now).map(|(_, r)| *r)
            },
            || (look::tab_track() - look::tab_h()) / 2.0,
        ));
    for ((label, id, tab), (_, r)) in tabs.iter().copied().zip(refs) {
        let console = wb.bottom.console.clone();
        // A memo, so the output streaming in doesn't draw the tab again.
        let console_running = computed(move || console.running());
        track = track.child(
            view()
                .test_id(id)
                .element_ref(&r)
                .on_press(move |e: &PressEvent| {
                    picked.set(tab);
                    l.reveal(Panel::Console);
                    fills_on_double_click(l, Panel::Console)(e);
                })
                .child(dynamic(move || {
                    let shown = picked.get() == tab;
                    // The Console tab carries the running mark and the time while
                    // the Terminal or Jobs is in front (Juanjose, 2026-12-07,
                    // Q926 B); in front, the prompt has them.
                    let running = (tab == Tab::Console(ConsoleTab::Console) && !shown)
                        .then(|| console_running.get())
                        .filter(|running| running.busy());
                    match running {
                        Some(running) => look::pill_tab_around(
                            label,
                            shown,
                            Some(look::motion::spinner(look::icon_small).into_element()),
                            running.since().map(|since| {
                                look::motion::time_since(move || Some(since), |t| t)
                                    .text_size(move || px(look::label()))
                                    .text_color(palette().running)
                                    .test_id("console-tab-time")
                                    .into_element()
                            }),
                        ),
                        None => look::pill_tab(label, shown),
                    }
                })),
        );
    }
    let fold = look::icon_button("chevron.down", false, || false)
        .test_id("console-fold")
        .tooltip(dynamic(move || {
            look::tip(if folded.get() {
                "Unfold the Console"
            } else {
                "Fold the Console"
            })
        }))
        // Its chevron points up while folded: where the Console comes back,
        // turning in 0.2 s (Q1504 A).
        .rotate(move || {
            Radians(if folded.get() {
                std::f32::consts::PI
            } else {
                0.0
            })
        })
        .eases(look::motion::CONTROL_MS)
        .on_press(move || l.fold_console());
    let head = view()
        .flex_row()
        .items_center()
        .flex_none()
        .h(move || px(look::pane_head()))
        .pl(px(look::GAP_8))
        .pr(px(look::GAP_6))
        .gap(px(look::GAP_4))
        .overflow_hidden()
        .z_index(1)
        .bg(look::bar_bg(true))
        .border_b(px(look::HAIRLINE))
        .border_b_color(p.line)
        .test_id("console-head")
        .on_press(fills_on_double_click(l, Panel::Console))
        .style_when(
            move || floating.get(),
            |s| {
                liquid::no_line(s)
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .right(px(0.0))
            },
        )
        // Crowded, what the tab in front put in the bar gives way first:
        // the Console kernel picker's name (`console::tools`), the
        // terminals' tabs, which fold into one capsule (`terminals::tools`;
        // Juanjose, 2026-12-14, Q1356). Then these tabs scroll sideways;
        // the buttons keep their size (today's pane_sizes.rs).
        .child(
            scroll()
                .horizontal()
                .test_id("console-tabs")
                .flex_shrink(1.0)
                .min_w(px(0.0))
                .child(track),
        )
        // Minimized too, the tab bar keeps its buttons (Juanjose,
        // 2026-11-29). The Terminal's "+" and tabs stand here while it is
        // in front (2026-12-14, Q1354).
        .child({
            let wb = wb.clone();
            dynamic(move || panes::tools(&wb, picked.get()))
        })
        .child(fold);
    let all: Vec<Tab> = tabs.iter().map(|t| t.2).collect();
    view()
        .flex_1()
        .min_h(px(0.0))
        // What the transcript passes under, a view of its own: the strip
        // clips what is in it.
        .child(
            view()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .right(px(0.0))
                .h(move || px(look::pane_head()))
                .z_index(1)
                .pointer_events(PointerEvents::None)
                .child(liquid::scroll_edge(
                    move || floating.get(),
                    liquid::Edge::Middle,
                )),
        )
        .child(head)
        // Minimized, the Console shows its prompt line alone
        // (`console::pane`); the Terminal and Jobs have no such line.
        .child(tab_bodies(wb, &all, picked).style_when(
            move || folded.get() && picked.get() != Tab::Console(ConsoleTab::Console),
            |s| s.hidden(),
        ))
}

/// A pane's strip: `strip()` high, its items 4 apart, a hairline under. It
/// stands above its content, with no colour of its own, so the surface it
/// is on shows: the middle column's, or an explored table's own window's.
pub fn strip_row() -> View {
    view()
        .flex_row()
        .items_center()
        .flex_none()
        .h(move || px(look::strip()))
        .px(px(look::GAP_4))
        .gap(px(look::GAP_4))
        .overflow_hidden()
        .border_b(px(0.5))
        .border_b_color(palette().line)
        .bg(look::clear())
}

/// The row under a side column's icon tabs that holds its pane's tools
/// (Files, Git, Packages; naming the pane only while its tab is too narrow
/// to, Juanjose, 2026-12-20), and the AI's conversation row
/// (Juanjose's design for the window, 2026-11-28): 30 high at the default
/// size, a line under it.
pub fn pane_head_row() -> View {
    view()
        .flex_row()
        .items_center()
        .flex_none()
        .h(move || px(look::pane_head()))
        .pl(px(look::PANE_PAD_X))
        .pr(px(look::GAP_4))
        .gap(px(look::GAP_4))
        .overflow_hidden()
        .border_b(px(look::HAIRLINE))
        .border_b_color(palette().line)
        .style_with(liquid::no_line)
}

/// A bar that takes the editor's bar's place (the Guide's header, a Git
/// diff's): as high as the side columns' icon tabs, a line under it, the
/// middle column's surface.
pub fn editor_bar_row() -> View {
    view()
        .flex_row()
        .items_center()
        .flex_none()
        .h(move || px(look::side_bar()))
        .pl(px(look::PANE_PAD_X))
        .pr(px(look::GAP_6))
        .gap(px(look::GAP_4))
        .overflow_hidden()
        .border_b(px(look::HAIRLINE))
        .border_b_color(palette().line)
        .bg(look::bar_bg(true))
}

/// An edge between panes that can be dragged: a handle straddling it, with
/// an accent line under the pointer and while it is dragged. It takes no
/// room: the edge is a side column's, drawn with no line since Juanjose,
/// 2026-11-29 ("remove the grey vertical grey lines between column
/// panes"), or the Console's top, which keeps its line.
fn splitter(l: Layout, split: Split, shown: impl Fn() -> bool + 'static) -> View {
    let across = split == Split::Console;
    let line = view()
        .test_id(&format!("split-{split:?}-line").to_lowercase())
        .rounded(px(1.0))
        .bg(look::accent_mark)
        .opacity(0.0)
        .group_hover(|s| s.opacity(0.8))
        .group_active(|s| s.opacity(0.8));
    let line = if across {
        line.h(px(2.0)).w_full()
    } else {
        line.w(px(2.0)).h_full()
    };
    let handle = nsh_base::resize_handle()
        .axis(if across {
            Axis::Vertical
        } else {
            Axis::Horizontal
        })
        .accessibility_label(match split {
            Split::Left => "Left panes' width",
            Split::Right => "Right panes' width",
            Split::Console => "Console's height",
        })
        .on_drag_start(move || l.drag_start(split))
        .on_drag_move(move |by: &Points| l.drag_move(split, by.0))
        .on_drag_end(move |_: &Points| l.drag_end())
        .child(line);
    // The handle straddles its holder's leading edge, which is the line.
    let holder = view().absolute().child(handle);
    let holder = if across {
        holder.left(px(0.0)).right(px(0.0)).top(px(0.0)).h(px(0.0))
    } else {
        holder.top(px(0.0)).bottom(px(0.0)).left(px(0.0)).w(px(0.0))
    };
    let mark = view().relative().flex_none().z_index(2);
    let mark = if across {
        mark.h(px(0.0)).w_full()
    } else {
        mark.w(px(0.0)).h_full()
    };
    mark.test_id(&format!("split-{split:?}").to_lowercase())
        .style_when(move || !shown(), |s| s.hidden())
        .child(holder)
}

// ---- Trust and notices -------------------------------------------------

/// What a pane shows in place of its content in Restricted Mode, with the
/// way back (`app/src/welcome/trust.rs` `restricted_note`); `content`
/// otherwise. It starts below the bar floating over its tab's pane.
pub fn restricted_or(
    wb: &Workbench,
    what: &'static str,
    tab: Tab,
    content: impl Fn() -> AnyElement + 'static,
) -> AnyElement {
    let p = palette();
    let restricted = wb.restricted_signal();
    let asking = wb.asking_trust;
    dynamic(move || {
        if !restricted.get() {
            return content();
        }
        view()
            .flex_1()
            .px(px(look::PANE_PAD_X))
            .pt(move || px(panes::bar_over(tab) + look::PANE_PAD_Y))
            .pb(px(look::PANE_PAD_Y))
            .gap(px(look::GAP_8))
            .child(
                text(restricted_text(what))
                    .text_size(move || px(look::small()))
                    .text_color(p.muted),
            )
            .child(
                view().flex_row().child(
                    button("Trust Folder…", false)
                        .test_id(&format!("trust-from-{what}"))
                        .on_press(move || asking.set(true)),
                ),
            )
            .into_element()
    })
    .into_element()
}

/// "Restricted Mode: trust this folder to run code."
pub fn restricted_text(what: &str) -> String {
    format!("Restricted Mode: trust this folder to {what}.")
}

/// The question asked the first time a folder is opened, and again from
/// Restricted Mode (today's card, `app/src/welcome/trust.rs`): the
/// project's icon and "Trust x?" with where it is, one sentence, and two
/// full-width buttons. Escape or a click outside keeps Restricted Mode;
/// Return trusts.
fn trust_card(wb: &Workbench) -> AnyElement {
    let p = palette();
    let wb = wb.clone();
    let asking = wb.asking_trust;
    when(
        move || asking.get(),
        move || {
            let wb = wb.clone();
            let trust = wb.clone();
            let enter = wb.clone();
            let saving = wb.trust_saving;
            let error = wb.trust_error;
            let (name, path) = wb
                .project
                .with_untracked(|p| p.as_ref().map(|p| (p.name.clone(), p.path.clone())))
                .unwrap_or_default();
            // The device's one name and the project's chosen icon, as
            // today's card has (`host_label`, Juanjose, 2026-11-15).
            let device = crate::welcome::host_label(&wb.host);
            let project_icon = crate::welcome::project_icon(&wb.host, &path);
            on_key("escape", move |_| {
                if !saving.get_untracked() {
                    asking.set(false)
                }
            });
            on_key("enter", move |_| enter.trust());
            view()
                .absolute()
                .inset_0()
                .items_center()
                .justify_center()
                .bg(p.scrim)
                .on_press(move || {
                    if !saving.get_untracked() {
                        asking.set(false)
                    }
                })
                .child(
                    view()
                        .w(px(look::CARD_WIDTH))
                        .max_w(relative(0.95))
                        .p(px(look::CARD_PAD))
                        .gap(px(look::GAP_12))
                        .on_float()
                        .rises_in()
                        // A click on the card is not outside it.
                        .on_press(|| {})
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(look::GAP_12))
                                .child(picture(&project_icon, look::icon_large))
                                .child(
                                    view()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .gap(px(look::GAP_2))
                                        .child(
                                            text(format!("Trust {name}?"))
                                                .text_size(move || px(look::title()))
.line_height(look::title_line())
                                                .font_weight(FontWeight::SEMIBOLD),
                                        )
                                        .child(
                                            text(format!("{device} · in {}", place(&path)))
                                                .text_size(move || px(look::small()))
                                                .text_color(p.muted),
                                        ),
                                ),
                        )
                        .child(text("Trusting it lets R, Python, the Terminal, Git and AI agents run code its files set up. Restricted Mode only shows its files.").text_color(p.muted))
                        .child(dynamic(move || {
                            error.get().map(|e| text(e).text_color(p.err))
                        }))
                        .child(
                            view()
                                .gap(px(look::GAP_8))
                                .child(
                                    view().flex_row().child(dynamic(move || {
                                        let t = trust.clone();
                                        button(
                                            if saving.get() { "Trusting…" } else { "Trust Folder" },
                                            true,
                                        )
                                        .flex_1()
                                        .justify_center()
                                        .test_id("trust-folder")
                                        .on_press(move || t.trust())
                                    })),
                                )
                                .child(
                                    button("Open in Restricted Mode", false)
                                        .justify_center()
                                        .test_id("trust-restricted")
                                        .on_press(move || {
                                            if !saving.get_untracked() {
                                                asking.set(false)
                                            }
                                        }),
                                ),
                        ),
                )
        },
    )
    .into_element()
}

/// The folder `project` is in, the home folder as `~`.
fn place(project: &str) -> String {
    let parent = match project.trim_end_matches('/').rsplit_once('/') {
        Some(("", _)) | None => "/".to_string(),
        Some((parent, _)) => parent.to_string(),
    };
    if let Some(home) = std::env::var_os("HOME")
        && let Some(rest) = parent.strip_prefix(home.to_string_lossy().trim_end_matches('/'))
        && (rest.is_empty() || rest.starts_with('/'))
    {
        return format!("~{rest}");
    }
    parent
}

/// A labelled button, as Kit's look has it: 26 high, round 6.
pub fn button(label: &str, primary: bool) -> View {
    button_with(None, label, primary)
}

/// The red verb of a question asked in a row (the shared rules: Cancel,
/// then the verb, red only when it removes or stops something): white on
/// the red buttons' own deeper red in both appearances (`look::danger_fill`).
/// Made with what it does, as a double click that began before it came does
/// nothing (`welcome::widgets::red_button`).
pub fn danger_button(label: &str, act: impl Fn() + 'static) -> View {
    labelled(None, label, look::ButtonKind::Danger).on_press(not_by_double_click(act))
}

/// [`button`] led by an icon (a kernel's language, a file's kind).
pub fn button_with(lead: Option<AnyElement>, label: &str, primary: bool) -> View {
    let kind = if primary {
        look::ButtonKind::Primary
    } else {
        look::ButtonKind::Plain
    };
    labelled(lead, label, kind)
}

/// The one labelled button (`look::button_look`, Juanjose, 2026-12-08,
/// Q963): plain ones filled as Welcome's, a pressed look for every kind.
fn labelled(lead: Option<AnyElement>, label: &str, kind: look::ButtonKind) -> View {
    labelled_with(
        lead,
        text(label.to_string())
            .text_size(move || px(look::label()))
            .text_color(move || look::button_label(kind)),
        kind,
    )
}

/// [`button`] whose words change while it shows (Save turning Saving…):
/// the new rise into place as the old rise out (Juanjose, 2026-12-18,
/// Q1504 A; `look::changing_words`).
pub fn button_saying(words: impl Fn() -> String + 'static, primary: bool) -> View {
    let kind = if primary {
        look::ButtonKind::Primary
    } else {
        look::ButtonKind::Plain
    };
    labelled_with(
        None,
        look::changing_words(words, move |t| {
            t.text_size(move || px(look::label()))
                .text_color(move || look::button_label(kind))
        }),
        kind,
    )
}

/// [`labelled`] with its words made already.
fn labelled_with(
    lead: Option<AnyElement>,
    words: impl IntoElement,
    kind: look::ButtonKind,
) -> View {
    let b = view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .h(move || px(look::control_card()))
        .px(px(12.0))
        .rounded(px(look::CONTROL_RADIUS))
        .focus_visible(look::focus_ring)
        .child(lead)
        .child(words);
    look::button_look(b, kind)
}

/// A double click on a button that Stop takes the place of, on a clock that
/// stands still: for each place that has one.
#[cfg(test)]
pub(crate) mod double_click_tests {
    use std::time::{Duration, SystemTime};

    use nsh_core::prelude::*;
    use nsh_engine::EngineConfig;
    use nsh_testing::Headless;

    /// `C` drawn, once it shows `first`.
    pub(crate) fn start<C: nsh_core::element::Component>(first: &str) -> Headless
    where
        C::Props: Default,
    {
        let mut config = EngineConfig::new(nsh_testing::windowed_root::<C>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(400.0), px(200.0));
        config.clock = nsh_core::time::Clock::manual(SystemTime::now());
        let mut app = Headless::start(config).unwrap();
        app.wait_for_within(first, Duration::from_secs(10)).unwrap();
        app.pause_clock().unwrap();
        app
    }

    /// A press on `selector` that the Mac counted as `clicks` in a row (0:
    /// the keyboard's). The test tool counts anew on every button.
    pub(crate) fn click_counted(app: &mut Headless, selector: &str, clicks: u32) {
        let button = app.screen().id(selector).unwrap();
        app.engine().control().dispatch_event(
            button,
            nsh_core::EventKind::Press,
            nsh_core::EventPayload::Press(nsh_core::PressEvent {
                clicks,
                ..Default::default()
            }),
        );
        app.settle();
    }

    /// `C` shows the button `start`, then `stop` in its place, and says
    /// "started N, stopped N".
    pub(crate) fn stops_only_when_meant<C: nsh_core::element::Component>(
        start: &str,
        stop: &str,
    ) -> Headless
    where
        C::Props: Default,
    {
        let mut app = self::start::<C>(start);
        app.press(start).unwrap();
        said(&app, "started 1, stopped 0");
        app.press(stop).unwrap();
        said(&app, "started 1, stopped 0");
        // Elsewhere on it, so a click of its own: Stop is meant.
        app.press_at(stop, point(px(3.0), px(3.0))).unwrap();
        said(&app, "started 1, stopped 1");
        app
    }

    pub(crate) fn said(app: &Headless, words: &str) {
        assert!(
            app.shows(words),
            "not {words:?}: {:?}",
            app.screen().texts()
        );
    }
}

/// A file tab's close button answers in a 20-point area and keeps the
/// tab's width and look (Juanjose, 2026-11-26).
#[cfg(test)]
mod tab_close_tests {
    use std::time::Duration;

    use nsh_core::prelude::*;
    use nsh_engine::EngineConfig;
    use nsh_testing::Headless;

    use super::{TAB_CLOSE_AREA, TAB_CLOSE_CIRCLE, tab_close};

    #[component]
    fn Tab() -> impl IntoElement {
        let closed = signal(0u32);
        view()
            .p(px(20.0))
            .gap(px(10.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .child(view().test_id("before").size(px(10.0)))
                    .child(
                        tab_close(signal(true))
                            .test_id("close")
                            .on_press(move || closed.update(|n| *n += 1)),
                    )
                    .child(view().test_id("after").size(px(10.0))),
            )
            .child(dynamic(move || text(format!("closed {}", closed.get()))))
    }

    #[test]
    fn the_close_button_answers_in_20_points_without_widening_the_tab() {
        let mut config = EngineConfig::new(nsh_testing::windowed_root::<Tab>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(300.0), px(200.0));
        let mut app = Headless::start(config).unwrap();
        app.wait_for_within("text:closed 0", Duration::from_secs(5))
            .unwrap();
        let bounds = |sel: &str| app.screen().layout(sel).unwrap().unwrap().bounds;
        let (close, before, after) = (bounds("id:close"), bounds("id:before"), bounds("id:after"));
        // It answers in 20 points...
        assert_eq!(
            (close.size.width.0, close.size.height.0),
            (TAB_CLOSE_AREA, TAB_CLOSE_AREA),
            "{close:?}"
        );
        // ...centred on its 16-point circle, which still takes 16 points of
        // the tab, so the tab is as wide as before.
        let edge = before.origin.x.0 + before.size.width.0;
        let room = (TAB_CLOSE_AREA - TAB_CLOSE_CIRCLE) / 2.0;
        assert!(
            (close.origin.x.0 - (edge - room)).abs() < 0.01,
            "{close:?} {before:?}"
        );
        assert!(
            (after.origin.x.0 - (edge + TAB_CLOSE_CIRCLE)).abs() < 0.01,
            "{after:?}"
        );
        // A press near its corner, outside the circle, closes the tab.
        app.press_at("id:close", nsh_core::geometry::point(px(1.0), px(1.0)))
            .unwrap();
        app.wait_for_within("text:closed 1", Duration::from_secs(5))
            .unwrap();
    }
}

#[cfg(test)]
mod tests {
    /// Only the second click of a double click that began before the button
    /// came does nothing: not a key's press (0), a first or a third click,
    /// nor a second one on a button that was there already.
    #[test]
    fn a_double_click_stops_at_the_button_it_began_on() {
        use std::time::{Duration, Instant};
        let press = |clicks| nsh_core::PressEvent {
            clicks,
            ..Default::default()
        };
        let now = Instant::now();
        let began = [0, 1, 2, 3].map(|clicks| super::began_before(&press(clicks), now));
        assert_eq!(began, [false, false, true, false]);
        let long_ago = now.checked_sub(Duration::from_secs(60)).unwrap();
        assert!(!super::began_before(&press(2), long_ago));
    }

    #[test]
    fn the_trust_card_says_where_the_folder_is() {
        let home = std::env::var("HOME").unwrap();
        assert_eq!(super::place(&format!("{home}/work/proj")), "~/work");
        assert_eq!(super::place("/data/proj"), "/data");
        assert_eq!(super::place("/proj"), "/");
    }
}
