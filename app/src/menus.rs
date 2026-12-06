//! The menu bar and the window's keys. The main window puts its menus up
//! while it has the focus, acting on the project in front; Welcome puts up
//! its own.
//! Labels and keys follow `app/src/shell/main_menu.rs` and `app/src/main.rs`.

use nsh_base::EditorCommand;
use nsh_core::desktop::MenuRole;
use nsh_core::element::desktop::{self, MenuItem};
use nsh_core::prelude::*;

use crate::layout::Panel;
use crate::workbench::Workbench;

/// The main window's menus: for the project in front, now, whenever the
/// window takes the focus, and whenever another project comes to the front.
pub fn bind_main_keys(shell: &crate::shell::Shell) {
    let window = desktop::current_window();
    let focus_shell = shell.clone();
    window.on_focus_change(move |focused| {
        if focused && let Some(wb) = focus_shell.front() {
            set_menus(&wb);
        }
    });
    let current = shell.current;
    let front_shell = shell.clone();
    let front_window = window.clone();
    effect(move || {
        let _ = current.get();
        let _ = front_shell.tick.get();
        let front = untracked(|| front_shell.front());
        // Edit ▸ Cut, Copy and Select All follow the data explorer's grid,
        // the code editors and the chat box as they take the keyboard and
        // give it up, and as text is selected (`edit_items`).
        if let Some(wb) = &front {
            let _ = wb.side.data.edit_menu();
            let _ = wb.code_editors.edit_menu();
        }
        // Only while the window has the focus: the Mac has one menu bar, and
        // the window in front keeps its own up (Settings', where turning an
        // agent off changes the chat box's Cut). Back in front, the window
        // puts its menus up as they are then (`on_focus_change` above).
        // Before the Mac reports the window, it puts them up.
        untracked(|| {
            if let Some(wb) = front
                && front_window.state().is_none_or(|state| state.focused)
            {
                set_menus(&wb);
            }
        })
    });
}

fn set_menus(wb: &Workbench) {
    let open = wb.clone();
    let start = wb.clone();
    let (new_file, new_folder) = (wb.clone(), wb.clone());
    let run_all = wb.clone();
    let save = wb.clone();
    let history = wb.clone();
    let close = wb.clone();
    let (guided, full) = (wb.clone(), wb.clone());
    let l = wb.layout;
    let [cut, copy, select_all] = edit_items(wb);
    desktop::set_application_menu(vec![
        MenuItem::submenu(
            "Sandhill",
            vec![
                MenuItem::role(MenuRole::About).label("About Sandhill"),
                MenuItem::separator(),
                settings_item(),
                MenuItem::separator(),
                MenuItem::role(MenuRole::Hide).label("Hide Sandhill"),
                MenuItem::role(MenuRole::HideOthers),
                MenuItem::role(MenuRole::ShowAll),
                MenuItem::separator(),
                MenuItem::role(MenuRole::Quit).label("Quit Sandhill"),
            ],
        ),
        MenuItem::submenu(
            "File",
            vec![
                MenuItem::new("New File…")
                    .shortcut("mod+n")
                    .on_select(move || {
                        crate::panes::files::start_new(
                            &new_file,
                            crate::panes::files::names::NewKind::File,
                            None,
                        )
                    }),
                MenuItem::new("New Folder…")
                    .shortcut("alt+mod+n")
                    .on_select(move || {
                        crate::panes::files::start_new(
                            &new_folder,
                            crate::panes::files::names::NewKind::Folder,
                            None,
                        )
                    }),
                MenuItem::separator(),
                MenuItem::new("Open Folder…")
                    .shortcut("mod+o")
                    .on_select(move || open_folder(&open)),
                // The Start page, or a Start tab beside the device's
                // projects, on the device in front; then the card that adds
                // a server (stage 5 of
                // `docs/design/done/welcome-to-main-window-plan.md`).
                MenuItem::new("Start an Analysis…")
                    .on_select(move || crate::welcome::start_page::start_an_analysis(&start.host)),
                MenuItem::new("Connect to Server…")
                    .on_select(crate::welcome::start_page::ask_server),
                MenuItem::separator(),
                MenuItem::new("Save")
                    .shortcut("mod+s")
                    .on_select(move || save.save()),
                // The open file's history (today's command list has it).
                MenuItem::new("File History…").on_select(move || {
                    if let Some(rel) = history.open_file.get_untracked() {
                        crate::editor::history::open(&history, &rel);
                    }
                }),
                MenuItem::separator(),
                MenuItem::new("Close Tab")
                    .shortcut("mod+w")
                    .on_select(move || {
                        // A Start tab beside projects closes; the Start
                        // page alone stays.
                        if crate::shell::is_start(&close) {
                            crate::shell::close_start(&close);
                            return;
                        }
                        // A Git diff in front closes first, as its tab's ×;
                        // then the data explorer, then the document.
                        if close.git.diff_shown.get_untracked() {
                            crate::panes::git::diff::close(&close);
                        } else if !close.side.data.close_active() {
                            close.close_file();
                        }
                    }),
                // An item of Sandhill's own, not AppKit's Close: nsh takes
                // the first menu with a window action for macOS's Window
                // menu, so a Close role here put the window list in File.
                // As the red button: the projects close one by one, then
                // Welcome comes back.
                MenuItem::new("Close Window")
                    .shortcut("shift+mod+w")
                    .on_select(crate::shell::close_pressed),
            ],
        ),
        MenuItem::submenu(
            "Edit",
            vec![
                MenuItem::role(MenuRole::Undo),
                MenuItem::role(MenuRole::Redo),
                MenuItem::separator(),
                cut,
                copy,
                MenuItem::role(MenuRole::Paste),
                select_all,
            ],
        ),
        MenuItem::submenu(
            "View",
            vec![
                MenuItem::new("Left Panel")
                    .shortcut("mod+b")
                    .on_select(move || l.toggle_column(Panel::Left)),
                // The right column holds the AI, Plots, the Viewer and Help
                // since Juanjose's design for the window (2026-11-28).
                MenuItem::new("Right Panel")
                    .shortcut("mod+i")
                    .on_select(move || l.toggle_column(Panel::Right)),
                MenuItem::new("Console")
                    .shortcut("mod+j")
                    .on_select(move || crate::window::toggle_console(l)),
                // The pane last clicked in fills the window below the title
                // bar, or the others come back (Juanjose after stage 2,
                // question 363; ⌘↩ runs and ⇧⌘↩ adds a line above).
                MenuItem::new("Fill the Window")
                    .shortcut("ctrl+cmd+enter")
                    .on_select(move || crate::window::fill_in_use(l)),
                // A guided project's two layouts (Juanjose, 2026-11-23), as
                // today's View menu has them; an ordinary project ignores
                // them.
                MenuItem::separator(),
                MenuItem::new("Guided Layout").on_select(move || guided.use_guided_layout(true)),
                MenuItem::new("Full Layout").on_select(move || full.use_guided_layout(false)),
            ],
        ),
        MenuItem::submenu(
            "Run",
            vec![
                MenuItem::new("Run All")
                    .shortcut("alt+mod+r")
                    .on_select(move || run_all.run_all()),
            ],
        ),
        MenuItem::submenu(
            "Window",
            vec![
                MenuItem::role(MenuRole::Minimize),
                MenuItem::role(MenuRole::Zoom),
                MenuItem::role(MenuRole::ToggleFullScreen),
                MenuItem::separator(),
                MenuItem::new("New Window").on_select(new_window),
            ],
        ),
    ]);
}

/// Edit ▸ Cut, Copy and Select All. macOS's items send their actions to
/// the view that has the keyboard, which knows only selected text, so
/// Sandhill's own panes and nsh's editors never heard them.
///
/// - While a data explorer grid has the keyboard in the window in front,
///   Copy and Select All are the explorer's, acting as ⌘C and ⌘A do there
///   and greyed out when there is no block to copy or no row to select.
/// - While a code editor has it (a script, a cell, the Quarto page, the
///   Console's prompt or runs) or the chat box does, Select All is the
///   editor's, and so are Cut and Copy while text is selected in it, as
///   ⌘A, ⌘X and ⌘C (`editor/edit_menu.rs`).
///
/// Otherwise they are macOS's, for the text that has the keyboard (fields,
/// text selected around an editor such as a conversation's messages),
/// which also greys them out.
fn edit_items(wb: &Workbench) -> [MenuItem; 3] {
    if let Some(edit) = wb.side.data.edit_menu() {
        return explorer_items(wb, edit);
    }
    if let Some(edit) = wb.code_editors.edit_menu() {
        let editors = wb.code_editors;
        // The editor may have given the keyboard up since the menu was
        // made (the menu follows a moment later): the item then sends
        // macOS's action, for the text that has the keyboard now.
        let item = move |label: &str, key: &str, role: MenuRole, command: EditorCommand| {
            MenuItem::new(label).shortcut(key).on_select(move || {
                if !editors.run(command) {
                    desktop::perform_menu_role(role);
                }
            })
        };
        // With nothing selected, Cut and Copy stay macOS's: greyed out,
        // unless text selected around the editor can be copied (the
        // conversation above the chat box).
        return [
            if edit.cut {
                item("Cut", "mod+x", MenuRole::Cut, EditorCommand::Cut)
            } else {
                MenuItem::role(MenuRole::Cut)
            },
            if edit.copy {
                item("Copy", "mod+c", MenuRole::Copy, EditorCommand::Copy)
            } else {
                MenuItem::role(MenuRole::Copy)
            },
            item(
                "Select All",
                "mod+a",
                MenuRole::SelectAll,
                EditorCommand::SelectAll,
            ),
        ];
    }
    [
        MenuItem::role(MenuRole::Cut),
        MenuItem::role(MenuRole::Copy),
        MenuItem::role(MenuRole::SelectAll),
    ]
}

/// The explorer's Copy and Select All, with macOS's Cut
/// ([`edit_items`]).
fn explorer_items(wb: &Workbench, edit: crate::panes::side::data::EditMenu) -> [MenuItem; 3] {
    // The grid may have given the keyboard up since the menu was made (the
    // menu follows a moment later): the key or the item then goes to
    // macOS's action, for the text that has the keyboard now.
    let copies = wb.clone();
    let selects = wb.side.data.clone();
    [
        MenuItem::role(MenuRole::Cut),
        MenuItem::new("Copy")
            .shortcut("mod+c")
            .disabled(!edit.copy)
            .on_select(move || {
                if !copies.side.data.menu_copy(&copies) {
                    desktop::perform_menu_role(MenuRole::Copy);
                }
            }),
        MenuItem::new("Select All")
            .shortcut("mod+a")
            .disabled(!edit.select_all)
            .on_select(move || {
                if !selects.menu_select_all() {
                    desktop::perform_menu_role(MenuRole::SelectAll);
                }
            }),
    ]
}

/// Sandhill → Settings… (⌘,): Welcome's General page; there is no
/// separate settings window (Juanjose, 2026-11-15).
fn settings_item() -> MenuItem {
    MenuItem::new("Settings…")
        .shortcut("mod+,")
        .on_select(|| crate::welcome::show_page(crate::welcome::Page::General))
}

/// The Settings window's menus, put up while it has the focus: File →
/// Open Folder… on the device chosen in Settings (opening in the main
/// window), Connect to Server…, Close Window, which hides it while the
/// main window is open and else asks to quit, and Window → New Window.
pub fn bind_welcome_keys() {
    set_welcome_menus();
    desktop::current_window().on_focus_change(|focused| {
        if focused {
            set_welcome_menus();
        }
    });
}

fn set_welcome_menus() {
    desktop::set_application_menu(vec![
        MenuItem::submenu(
            "Sandhill",
            vec![
                MenuItem::role(MenuRole::About).label("About Sandhill"),
                MenuItem::separator(),
                settings_item(),
                MenuItem::separator(),
                MenuItem::role(MenuRole::Hide).label("Hide Sandhill"),
                MenuItem::role(MenuRole::HideOthers),
                MenuItem::role(MenuRole::ShowAll),
                MenuItem::separator(),
                MenuItem::role(MenuRole::Quit).label("Quit Sandhill"),
            ],
        ),
        MenuItem::submenu(
            "File",
            vec![
                MenuItem::new("Open Folder…")
                    .shortcut("mod+o")
                    .on_select(|| {
                        if let Some(w) = crate::welcome::Welcome::current() {
                            w.pick_folder(w.selected_host.get_untracked());
                        }
                    }),
                MenuItem::new("Connect to Server…").on_select(|| {
                    if let Some(w) = crate::welcome::Welcome::current() {
                        w.ask_server();
                    }
                }),
                MenuItem::separator(),
                // Sandhill's own, as the main window's (see there).
                MenuItem::new("Close Window")
                    .shortcut("shift+mod+w")
                    .on_select(crate::welcome::close_pressed),
            ],
        ),
        MenuItem::submenu(
            "Edit",
            vec![
                MenuItem::role(MenuRole::Undo),
                MenuItem::role(MenuRole::Redo),
                MenuItem::separator(),
                MenuItem::role(MenuRole::Cut),
                MenuItem::role(MenuRole::Copy),
                MenuItem::role(MenuRole::Paste),
                MenuItem::role(MenuRole::SelectAll),
            ],
        ),
        MenuItem::submenu(
            "Window",
            vec![
                MenuItem::role(MenuRole::Minimize),
                MenuItem::role(MenuRole::Zoom),
                MenuItem::separator(),
                MenuItem::new("New Window").on_select(new_window),
            ],
        ),
    ]);
}

/// File → Open Folder… (⌘O) and the ☰ menu's Open project…: Open Folder… on
/// the device in front.
pub fn open_folder(wb: &Workbench) {
    // Open Folder… on the device in front (stage 3 of
    // `docs/design/done/welcome-to-main-window-plan.md`): this Mac's folder
    // window, or Sandhill's chooser on a server, as the Start page's
    // button and the `+` list do.
    crate::welcome::start_page::open_folder(&wb.host);
}

/// Window → New Window, in both windows' Window menus: Welcome, as it was
/// left; projects open in the one main window (stage 3 of
/// `docs/design/welcome-back-plan.md`, as before 2026-12-01).
pub fn new_window() {
    crate::welcome::show();
}
