//! A project window: the title bar, and the three columns under it (the
//! side panes and the file tree on the left, the editor and the Console in
//! the middle, the AI pane on the right). A straight port of
//! `app/src/view.rs`, `view/top_bar.rs`, `view/layout.rs`,
//! `shell/pane_sizes.rs` and `welcome/trust.rs`.
//!
//! The frames, strips, sizes and pane buttons are here; what each side
//! pane shows is `panes.rs`'s, and the editor's `cells.rs`'s.

use nsh_core::element::desktop;
use nsh_core::geometry::{Axis, Points};
use nsh_core::prelude::*;

use crate::icons::{icon, picture};
use crate::layout::{BottomTab, ConsoleTab, Layout, Panel, Split, TopTab};
use crate::look::{self, palette};
use crate::panes::{self, Tab};
use crate::workbench::{SaveAnswer, Workbench};

/// One project's view in the main window (`shell.rs`): its title bar, its
/// columns and its cards. The window itself, its glass and its menus are
/// the shell's.
pub fn project_view(wb: &Workbench) -> View {
    let p = palette();
    view()
        .bg(look::wall)
        .text_color(p.text)
        .font_family(look::UI_FONT)
        .text_size(move || px(look::chrome()))
        .child(title_bar(wb))
        .child(columns(wb))
        .child(panes::side::plots::zoom(wb))
        .child(crate::other_app::warning(wb))
        .child(main_menu(wb))
        .child(crate::editor::popups::hover_box(wb))
        .child(crate::editor::language::signature::hint_box(wb))
        .child(crate::panes::files::archive::cards(wb))
        .child(crate::panes::import::cards(wb))
        .child(crate::quick::view::cards(wb))
        .child(trust_card(wb))
        .child(save_card(wb))
        .child(crate::welcome::project_settings::card(wb))
        .child(crate::panes::packages::irkernel::card(wb))
        .child(notice(wb))
}

// ---- Title bar ---------------------------------------------------------

fn title_bar(wb: &Workbench) -> View {
    let l = wb.layout;
    let welcome = wb.clone();
    let search = wb.clone();
    let menu = wb.main_menu;
    view()
        .flex_row()
        .items_center()
        .h(px(look::TITLE_BAR))
        .pt(px(look::GAP_4))
        .pl(px(look::TITLE_BAR_LEFT))
        .pr(px(look::GAP_6))
        .gap(px(look::GAP_6))
        .window_drag(true)
        .child(crate::shell::device_capsule(wb))
        .child(restricted_chip(wb))
        .child(crate::shell::project_capsules(wb))
        .child(view().flex_1())
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_none()
                .px(px(look::GAP_2))
                .child(dynamic(|| {
                    // The theme it switches to.
                    let dark = nsh_core::element::dark();
                    look::icon_button(
                        if dark { "theme.light" } else { "theme.dark" },
                        true,
                        || false,
                    )
                    .test_id("theme")
                    .tooltip(look::tip(if dark {
                        "Switch to the light theme"
                    } else {
                        "Switch to the dark theme"
                    }))
                    .on_press(move || toggle_appearance(dark))
                }))
                .child(
                    look::icon_button("welcome", true, || false)
                        .test_id("welcome")
                        .tooltip(look::tip("Welcome"))
                        .on_press(move || show_welcome(&welcome)),
                )
                .child(
                    look::icon_button("sidebar.left", true, move || l.show_files.get())
                        .test_id("toggle-files")
                        .tooltip(look::tip("Show or hide the left panes"))
                        .on_press(move || l.toggle_column(Panel::LeftTop)),
                )
                .child(
                    look::icon_button("sidebar.middle", true, move || l.show_middle.get())
                        .test_id("toggle-editor")
                        .tooltip(look::tip("Show or hide the editor"))
                        .on_press(move || l.toggle_column(Panel::Editor)),
                )
                .child(
                    look::icon_button("chat", true, move || l.show_agents.get())
                        .test_id("toggle-agents")
                        .tooltip(look::tip("Show or hide the AI pane"))
                        .on_press(move || l.toggle_column(Panel::Agents)),
                )
                .child(look::capsule_divider())
                .child(
                    look::icon_button("search", true, || false)
                        .test_id("palette")
                        .tooltip(look::tip("Go to a file or run a command ⌘K"))
                        .on_press(move || {
                            search.notice.set(Some(
                                "Go to File or Command comes with the editor's phase.".into(),
                            ))
                        }),
                )
                .child(
                    look::icon_button("menu", true, move || menu.get())
                        .test_id("main-menu")
                        .tooltip(look::tip("Menu"))
                        .on_press(move || menu.update(|m| *m = !*m)),
                ),
        )
}

/// The title bar's theme button: light to dark and back, kept for next
/// time in the settings both apps share.
fn toggle_appearance(dark: bool) {
    let next = if dark { "light" } else { "dark" };
    crate::settings::save_appearance(Some(next));
    set_color_scheme(if dark {
        Appearance::Light
    } else {
        Appearance::Dark
    });
}

/// The title bar's Welcome button: brings Welcome up beside the project
/// windows (`docs/decisions/window.md`).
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
                .cursor_pointer()
                .test_id("restricted-chip")
                .tooltip(look::tip(
                    "Restricted Mode: nothing starts in this folder until you trust it",
                ))
                .on_press(move || asking.set(true))
                .child(icon("lock", look::ICON_SMALL, p.warn))
                .child(
                    text("Restricted")
                        .text_size(move || px(look::small()))
                        .text_color(p.text),
                )
        },
    )
    .into_element()
}

/// A project capsule's documents, after a divider: for the project in
/// front, the open document's tab, led by its icon, its close button after
/// the label (unsaved, a dot that turns into the cross under the pointer);
/// for the others, the document's icon alone.
pub fn document_tabs(wb: &Workbench, picked: bool) -> AnyElement {
    view()
        .flex_row()
        .items_center()
        // The Guide leads them, in a guided project (`guide`).
        .child(crate::guide::tab(wb, picked))
        .child(document_tab(wb, picked))
        // A Git diff's tab, after the document's (`panes/git/diff.rs`).
        .child(crate::panes::git::diff::tab(wb, picked))
        .into_element()
}

fn document_tab(wb: &Workbench, picked: bool) -> AnyElement {
    let wb = wb.clone();
    let open = wb.open_file;
    let diff_shown = wb.git.diff_shown;
    let guide = wb.guide;
    dynamic(move || {
        let close_wb = wb.clone();
        let dirty = wb.dirty;
        open.get().map(|file| {
            let label = file.rsplit('/').next().unwrap_or(&file).to_string();
            let lead = picture(&crate::icons::file_icon(&file), look::ICON_LARGE);
            let tab = if picked {
                look::tab_with_icon(
                    &label,
                    !diff_shown.get() && !guide.selected.get(),
                    Some(lead.into_element()),
                )
                .on_press(move || {
                    diff_shown.set(false);
                    guide.selected.set(false);
                })
                .pr(px(3.0))
                .child(tab_close(dirty).on_press(move || close_wb.close_file()))
            } else {
                view()
                    .flex_row()
                    .items_center()
                    .px(px(5.0))
                    .gap(px(3.0))
                    .child(lead)
                    .child(
                        dirty
                            .get()
                            .then(|| look::dot(palette().muted).size(px(4.0))),
                    )
            };
            view()
                .flex_row()
                .items_center()
                .child(look::capsule_divider())
                .child(tab)
        })
    })
}

/// A tab's close button (`app/src/look.rs` `close_circle`): a 16 px
/// circle with a muted cross; with unsaved changes, a dot that turns into
/// the cross under the pointer.
fn tab_close(dirty: Signal<bool>) -> View {
    let p = palette();
    view()
        .relative()
        .group()
        .size(px(16.0))
        .flex_none()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
        .test_id("close-tab")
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
        )
}

/// "Save changes to x?" before a document with unsaved changes closes, in
/// the style of today's close card: Cancel first, then Don't Save and the
/// primary Save. Escape cancels.
fn save_card(wb: &Workbench) -> AnyElement {
    let p = palette();
    let asking = wb.asking_save;
    let wb = wb.clone();
    when(
        move || asking.with(Option::is_some),
        move || {
            let (save, discard, cancel) = (wb.clone(), wb.clone(), wb.clone());
            let esc = wb.clone();
            let cancel_button = wb.clone();
            let saving = wb.saving;
            on_key("escape", move |_| esc.answer_save(SaveAnswer::Cancel));
            let name = wb
                .open_file
                .get_untracked()
                .map(|f| f.rsplit('/').next().unwrap_or(&f).to_string())
                .unwrap_or_default();
            let file = wb.open_file.get_untracked().unwrap_or_default();
            view()
                .absolute()
                .inset_0()
                .items_center()
                .justify_center()
                .bg(p.shadow.opacity(0.35))
                .on_press(move || cancel.answer_save(SaveAnswer::Cancel))
                .child(
                    view()
                        .w(px(380.0))
                        .max_w(relative(0.95))
                        .p(px(20.0))
                        .gap(px(look::GAP_12))
                        .rounded(px(look::RADIUS))
                        .bg(p.panel)
                        .border_1()
                        .border_color(p.glass_edge)
                        .shadow_lg()
                        .on_press(|| {})
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(look::GAP_12))
                                .child(picture(&crate::icons::file_icon(&file), look::ICON_LARGE))
                                .child(
                                    text(format!("Save changes to {name}?"))
                                        .flex_1()
                                        .text_size(move || px(look::title()))
                                        .font_weight(FontWeight::SEMIBOLD),
                                ),
                        )
                        .child(
                            text("Your changes are lost if you don't save them.")
                                .text_color(p.muted),
                        )
                        .child(
                            view()
                                .flex_row()
                                .justify_end()
                                .gap(px(look::GAP_8))
                                .child(button("Cancel", false).test_id("save-cancel").on_press(
                                    move || cancel_button.answer_save(SaveAnswer::Cancel),
                                ))
                                .child(
                                    button("Don't Save", false)
                                        .test_id("save-discard")
                                        .on_press(move || discard.answer_save(SaveAnswer::Discard)),
                                )
                                .child(dynamic(move || {
                                    let s = save.clone();
                                    button(if saving.get() { "Saving…" } else { "Save" }, true)
                                        .test_id("save-save")
                                        .on_press(move || s.answer_save(SaveAnswer::Save))
                                })),
                        ),
                )
        },
    )
    .into_element()
}

/// The title bar's menu (`app/src/shell/main_menu.rs`): opening a
/// project and the middle column's panes. Outside clicks and Escape close
/// it.
fn main_menu(wb: &Workbench) -> AnyElement {
    let p = palette();
    let open = wb.main_menu;
    let wb = wb.clone();
    when(
        move || open.get(),
        move || {
            let l = wb.layout;
            let folder = wb.clone();
            let project_wb = wb.clone();
            on_key("escape", move |_| open.set(false));
            let row = |id: &str, symbol: Option<&str>, label: &str, keys: &str| {
                let p = palette();
                view()
                    .flex_row()
                    .items_center()
                    .h(px(look::row() - 4.0))
                    .px(px(look::GAP_8))
                    .gap(px(look::GAP_8))
                    .rounded(px(look::CONTROL_RADIUS))
                    .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
                    .test_id(id)
                    .child(
                        view()
                            .w(px(look::ICON))
                            .flex_none()
                            .child(symbol.map(|s| icon(s, look::ICON, p.muted))),
                    )
                    .child(
                        text(label.to_string())
                            .flex_1()
                            .text_size(move || px(look::small())),
                    )
                    .child(
                        text(keys.to_string())
                            .text_size(move || px(look::small()))
                            .text_color(p.faint),
                    )
            };
            let check = move |on: bool| on.then_some("check");
            view()
                .absolute()
                .inset_0()
                .on_press(move || open.set(false))
                .child(
                    view()
                        .absolute()
                        .top(px(look::TITLE_BAR))
                        .right(px(look::GAP_6))
                        .w(px(260.0))
                        .p(px(look::GAP_4))
                        .rounded(px(look::RADIUS))
                        .bg(p.panel)
                        .border_1()
                        .border_color(p.glass_edge)
                        .shadow_lg()
                        .child(
                            row("mm-open", Some("folder"), "Open project…", "⌘O").on_press(
                                move || {
                                    open.set(false);
                                    crate::menus::open_folder(&folder);
                                },
                            ),
                        )
                        .child(view().h(px(1.0)).my(px(look::GAP_4)).bg(p.line))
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
                        }))
                        // A guided project's layout and its Guide tab.
                        .child(crate::guide::menu_rows(&wb, open, row))
                        // The project's own: its settings, and closing it.
                        .child(dynamic(move || {
                            let settings_wb = project_wb.clone();
                            let close_wb = project_wb.clone();
                            project_wb.project.with(Option::is_some).then(|| {
                                view()
                                    .child(view().h(px(1.0)).my(px(look::GAP_4)).bg(p.line))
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
                        })),
                )
        },
    )
    .into_element()
}

/// View → Console (⌘J): the pane under the editor, shown or hidden.
pub fn toggle_console(l: Layout) {
    if !l.show_middle.get_untracked() {
        l.show_middle.set(true);
        l.show_console.set(true);
    } else {
        l.show_console.update(|s| *s = !*s);
    }
    l.maximized.set(None);
}

// ---- Columns -----------------------------------------------------------

/// The size of the window this view is in. `window()` is the app's first
/// window's (Welcome's, when the app starts on it); each project window
/// reads its own, where the platform reports it.
fn own_size(this: &Option<desktop::WindowRef>) -> Size<Points> {
    this.as_ref()
        .and_then(|w| w.state())
        .map(|s| s.content_bounds.size)
        .filter(|s| s.width.0 > 0.0)
        .unwrap_or_else(window)
}

fn columns(wb: &Workbench) -> View {
    let l = wb.layout;
    let this = wb.window.borrow().clone();
    effect(move || {
        let w = own_size(&this);
        l.window.set((w.width.0, w.height.0));
    });
    let widths = computed(move || l.widths(l.window.get().0));
    view()
        .flex_1()
        .flex_row()
        .min_h(px(0.0))
        .pt(px(look::GAP))
        .px(px(look::EDGE))
        .pb(px(look::EDGE))
        // Escape gives a maximized pane back (today's `view.rs`), bound
        // only while one is: the newest binding wins in nsh, so a menu,
        // card or popup opened over it still takes Escape first.
        .child(when(
            move || l.maximized.get().is_some(),
            move || {
                on_key("escape", move |_| l.maximized.set(None));
                view().absolute()
            },
        ))
        .child(left_column(wb, widths))
        .child(splitter(l, Split::Files, move || {
            l.maximized.get().is_none()
                && l.show_files.get()
                && (l.show_middle.get() || l.show_agents.get())
        }))
        .child(middle_column(wb))
        .child(splitter(l, Split::Agents, move || {
            l.maximized.get().is_none() && l.show_agents.get() && l.show_middle.get()
        }))
        .child(
            look::side_pane()
                .relative()
                .h_full()
                .style_with(move |s| {
                    if !l.visible(Panel::Agents) {
                        s.hidden()
                    } else if l.maximized.get().is_some() {
                        s.flex_1()
                    } else {
                        s.w(px(widths.get().2)).flex_none()
                    }
                })
                .child(panes::agents_body(wb)),
        )
}

fn left_column(wb: &Workbench, widths: Memo<(f32, f32, f32)>) -> View {
    let l = wb.layout;
    let top = signal(Tab::Top(TopTab::default()));
    let bottom = signal(Tab::Bottom(BottomTab::default()));
    // The layout's tabs follow the frames' (others pick tabs through them).
    effect(move || {
        if let Tab::Top(t) = top.get() {
            l.top_tab.set(t);
        }
    });
    effect(move || top.set(Tab::Top(l.top_tab.get())));
    effect(move || {
        if let Tab::Bottom(t) = bottom.get() {
            l.bottom_tab.set(t);
        }
    });
    effect(move || bottom.set(Tab::Bottom(l.bottom_tab.get())));
    view()
        .h_full()
        .style_with(move |s| {
            if !l.visible(Panel::LeftTop) && !l.visible(Panel::LeftBottom) {
                s.hidden()
            } else if l.maximized.get().is_some() {
                s.flex_1()
            } else {
                s.w(px(widths.get().0)).flex_none()
            }
        })
        .child(
            look::side_pane()
                .relative()
                .style_with(move |s| {
                    if !l.visible(Panel::LeftTop) {
                        s.hidden()
                    } else if l.maximized.get() == Some(Panel::LeftTop) {
                        s.flex_1()
                    } else {
                        s.h(px(l.variables_height(l.window.get().1))).flex_none()
                    }
                })
                .child(side_frame(
                    wb,
                    Panel::LeftTop,
                    vec![
                        ("Variables", "tab-variables", Tab::Top(TopTab::Variables)),
                        ("Kernels", "tab-kernels", Tab::Top(TopTab::Kernels)),
                        ("Help", "tab-help", Tab::Top(TopTab::Help)),
                        ("Packages", "tab-packages", Tab::Top(TopTab::Packages)),
                    ],
                    top,
                )),
        )
        .child(splitter(l, Split::Variables, move || {
            l.maximized.get().is_none()
        }))
        .child(
            look::side_pane()
                .relative()
                .flex_1()
                .min_h(move || px(look::strip()))
                .style_when(move || !l.visible(Panel::LeftBottom), |s| s.hidden())
                .child(side_frame(
                    wb,
                    Panel::LeftBottom,
                    vec![
                        ("Files", "tab-files", Tab::Bottom(BottomTab::Files)),
                        ("Git", "tab-git", Tab::Bottom(BottomTab::Git)),
                        ("Plots", "tab-plots", Tab::Bottom(BottomTab::Plots)),
                        ("Viewer", "tab-viewer", Tab::Bottom(BottomTab::Viewer)),
                    ],
                    bottom,
                )),
        )
}

fn middle_column(wb: &Workbench) -> View {
    let l = wb.layout;
    let diff_shown = wb.git.diff_shown;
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
        .style_when(
            move || !l.visible(Panel::Editor) && !l.visible(Panel::Console),
            |s| s.hidden(),
        )
        .child(
            look::pane()
                .flex_1()
                .min_h(move || px(look::strip()))
                .style_when(
                    move || !l.visible(Panel::Editor) || diff_shown.get() || guide_shown.get(),
                    |s| s.hidden(),
                )
                .child(panes::side::data::editor(wb, crate::cells::editor_pane(wb))),
        )
        // The Guide takes the document's place while it is active.
        .child(crate::guide::view_in_editor(wb))
        // A Git diff takes the document's place while its tab is picked.
        .child(
            crate::panes::git::diff::view_in_editor(wb)
                .style_when(move || !l.visible(Panel::Editor), |s| s.hidden()),
        )
        .child(splitter(l, Split::Console, move || {
            l.maximized.get().is_none() && l.show_console.get()
        }))
        .child(
            look::side_pane()
                .relative()
                .style_with(move |s| {
                    if !l.visible(Panel::Console) {
                        s.hidden()
                    } else if l.maximized.get() == Some(Panel::Console) {
                        s.flex_1()
                    } else {
                        s.h(px(l.console_height(l.window.get().1))).flex_none()
                    }
                })
                .child(side_frame(
                    wb,
                    Panel::Console,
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

/// A side pane's strip and body. Each tab's body is made the first time
/// its tab is picked and kept while another is shown, so a pane keeps its
/// state (a terminal, a scroll position) across tabs. A collapsed pane
/// shows only its strip; a strip floats over its body or stacks above it
/// as the tab's kind says ([`panes::floats`]).
fn side_frame(
    wb: &Workbench,
    panel: Panel,
    tabs: Vec<(&'static str, &'static str, Tab)>,
    picked: Signal<Tab>,
) -> View {
    let l = wb.layout;
    let collapsed = computed(move || l.collapsed(panel));
    let floating = computed(move || panes::floats(picked.get()) && !collapsed.get());
    let mut track = look::capsule(look::tab_track())
        .gap(px(1.0))
        .flex_shrink(1.0);
    for (label, id, tab) in tabs.iter().copied() {
        track = track.child(
            view()
                .test_id(id)
                .on_press(move || {
                    picked.set(tab);
                    l.reveal(panel);
                })
                .child(dynamic(move || look::tab(label, picked.get() == tab))),
        );
    }
    let strip = strip_row(false)
        .z_index(1)
        .style_when(
            move || floating.get(),
            |s| s.absolute().top(px(0.0)).left(px(0.0)).right(px(0.0)),
        )
        // Crowded, the tabs give way and scroll sideways; the tools keep
        // their size (today's pane_sizes.rs).
        .child(
            scroll()
                .horizontal()
                .flex_shrink(1.0)
                .min_w(px(0.0))
                .child(track),
        )
        .child({
            let wb = wb.clone();
            dynamic(move || {
                if collapsed.get() {
                    view().flex_1()
                } else {
                    panes::strip_tools(&wb, picked.get())
                }
            })
        })
        .child(panel_buttons(wb, panel));
    let mut body = view()
        .flex_1()
        .min_h(px(0.0))
        .style_when(move || collapsed.get(), |s| s.hidden());
    for (_, _, tab) in tabs {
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
                        Tab::Top(t) => panes::top_body(&wb, t),
                        Tab::Bottom(t) => panes::bottom_body(&wb, t),
                        Tab::Console(t) => panes::console_body(&wb, t),
                        Tab::Agents => panes::agents_body(&wb),
                    })
                })),
        );
    }
    view().flex_1().min_h(px(0.0)).child(strip).child(body)
}

/// A pane's strip: `strip()` high, its items 4 apart, a hairline under, on
/// the bar's backdrop (the pane's surface at 82%).
pub fn strip_row(solid: bool) -> View {
    view()
        .flex_row()
        .items_center()
        .flex_none()
        .h(move || px(look::strip()))
        .px(px(look::GAP_4))
        .gap(px(look::GAP_4))
        .overflow_hidden()
        .border_b(px(0.5))
        .border_b_color(palette().glass_edge)
        .bg(look::bar_bg(solid))
}

/// A pane strip's buttons at its right: collapse to the strip, fill the
/// column (each showing what a click does, or the split to go back to),
/// and fill the window. The AI pane has only the last.
pub fn panel_buttons(wb: &Workbench, panel: Panel) -> AnyElement {
    let l = wb.layout;
    dynamic(move || {
        let maximized = l.maximized.get();
        let mut row = view().flex_row().items_center().flex_none();
        if maximized.is_none() && panel != Panel::Agents {
            let collapsed = l.collapsed(panel);
            let expanded = l.expanded(panel);
            let button = |fill: bool, restore: bool| {
                let (symbol, tip) = if restore {
                    ("window.restore", "Restore pane heights")
                } else if fill {
                    ("window.maximize", "Fill the column")
                } else {
                    ("window.minimize", "Collapse to title row")
                };
                look::icon_button(symbol, false, || false)
                    .test_id(&format!("panel-{}-{fill}", panel.id()))
                    .tooltip(look::tip(tip))
                    .on_press(move || l.toggle(panel, fill))
            };
            row = row
                .child(button(false, collapsed))
                .child(button(true, expanded));
        }
        let max = maximized == Some(panel);
        row.child(
            look::icon_button(
                if max { "pane.restore" } else { "pane.maximize" },
                false,
                || false,
            )
            .test_id(&format!("maximize-{}", panel.id()))
            .tooltip(look::tip(if max {
                "Restore"
            } else {
                "Maximize to the window"
            }))
            .on_press(move || l.maximize(panel)),
        )
    })
    .into_element()
}

/// A gap between panes that can be dragged: an accent line shows under the
/// pointer and while it is dragged.
fn splitter(l: Layout, split: Split, shown: impl Fn() -> bool + 'static) -> View {
    let p = palette();
    let across = matches!(split, Split::Variables | Split::Console);
    let line = view()
        .rounded(px(1.0))
        .bg(p.accent)
        .opacity(0.0)
        .group_hover(|s| s.opacity(0.8))
        .group_active(|s| s.opacity(0.8));
    let line = if across {
        line.h(px(2.0)).w(relative(0.4))
    } else {
        line.w(px(2.0)).h(relative(0.4))
    };
    let handle = nsh_base::resize_handle()
        .axis(if across {
            Axis::Vertical
        } else {
            Axis::Horizontal
        })
        .accessibility_label(match split {
            Split::Files => "Left panes' width",
            Split::Agents => "AI pane's width",
            Split::Variables => "Variables' height",
            Split::Console => "Console's height",
        })
        .on_drag_start(move || l.drag_start(split))
        .on_drag_move(move |by: &Points| l.drag_move(split, by.0))
        .on_drag_end(move |_: &Points| l.drag_end())
        .child(line);
    // The handle straddles its holder's leading edge: the holder sits in
    // the middle of the gap.
    let holder = view().absolute().child(handle);
    let holder = if across {
        holder
            .left(px(0.0))
            .right(px(0.0))
            .top(px(look::GAP / 2.0))
            .h(px(0.0))
    } else {
        holder
            .top(px(0.0))
            .bottom(px(0.0))
            .left(px(look::GAP / 2.0))
            .w(px(0.0))
    };
    let gap = view().relative().flex_none().z_index(2);
    let gap = if across {
        gap.h(px(look::GAP)).w_full()
    } else {
        gap.w(px(look::GAP)).h_full()
    };
    gap.test_id(&format!("split-{split:?}").to_lowercase())
        .style_when(move || !shown(), |s| s.hidden())
        .child(holder)
}

// ---- Trust and notices -------------------------------------------------

/// What a pane shows in place of its content in Restricted Mode, with the
/// way back (`app/src/welcome/trust.rs` `restricted_note`); `content`
/// otherwise. Panes whose strip floats over their content start below it.
pub fn restricted_or(
    wb: &Workbench,
    what: &'static str,
    floating: bool,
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
            .pt(px(if floating {
                look::strip() + look::PANE_PAD_Y
            } else {
                look::PANE_PAD_Y
            }))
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
                .bg(p.shadow.opacity(0.35))
                .on_press(move || {
                    if !saving.get_untracked() {
                        asking.set(false)
                    }
                })
                .child(
                    view()
                        .w(px(380.0))
                        .max_w(relative(0.95))
                        .p(px(20.0))
                        .gap(px(look::GAP_12))
                        .rounded(px(look::RADIUS))
                        .bg(p.panel)
                        .border_1()
                        .border_color(p.glass_edge)
                        .shadow_lg()
                        // A click on the card is not outside it.
                        .on_press(|| {})
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(look::GAP_12))
                                .child(picture(&project_icon, look::ICON_LARGE))
                                .child(
                                    view()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .gap(px(look::GAP_2))
                                        .child(
                                            text(format!("Trust {name}?"))
                                                .text_size(move || px(look::title()))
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
    let p = palette();
    let b = view()
        .flex_row()
        .items_center()
        .h(move || px(look::control_card()))
        .px(px(12.0))
        .rounded(px(look::CONTROL_RADIUS))
        .cursor_pointer();
    if primary {
        b.bg(p.accent).child(
            text(label.to_string())
                .text_size(move || px(look::small()))
                .text_color(look::primary_text()),
        )
    } else {
        b.border_1()
            .border_color(p.line)
            .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
            .child(text(label.to_string()).text_size(move || px(look::small())))
    }
}

fn notice(wb: &Workbench) -> AnyElement {
    let p = palette();
    let note = wb.notice;
    when(
        move || note.with(Option::is_some),
        move || {
            view()
                .absolute()
                .bottom(px(16.0))
                .left(px(0.0))
                .right(px(0.0))
                .items_center()
                .child(
                    look::pane()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .px(px(12.0))
                        .py(px(8.0))
                        .child(
                            text(move || note.get().unwrap_or_default())
                                .text_size(move || px(look::small())),
                        )
                        .child(view().on_press(move || note.set(None)).child(icon(
                            "close",
                            look::ICON_SMALL,
                            p.muted,
                        ))),
                )
        },
    )
    .into_element()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_trust_card_says_where_the_folder_is() {
        let home = std::env::var("HOME").unwrap();
        assert_eq!(super::place(&format!("{home}/work/proj")), "~/work");
        assert_eq!(super::place("/data/proj"), "/data");
        assert_eq!(super::place("/proj"), "/");
    }
}
