//! The menu bar and the window's keys. The main window puts its menus up
//! while it has the focus, acting on the project in front; Welcome puts up
//! its own.
//! Labels and keys follow `app/src/shell/main_menu.rs` and `app/src/main.rs`.

use nsh_core::desktop::MenuRole;
use nsh_core::element::desktop::{self, MenuItem};
use nsh_core::file_dialog::OpenDialog;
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
    effect(move || {
        let _ = current.get();
        let _ = front_shell.tick.get();
        untracked(|| {
            if let Some(wb) = front_shell.front() {
                set_menus(&wb);
            }
        })
    });
}

fn set_menus(wb: &Workbench) {
    let open = wb.clone();
    let (new_file, new_folder) = (wb.clone(), wb.clone());
    let run_all = wb.clone();
    let save = wb.clone();
    let history = wb.clone();
    let close = wb.clone();
    let (guided, full) = (wb.clone(), wb.clone());
    let l = wb.layout;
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
                MenuItem::new("Close Window")
                    .shortcut("shift+mod+w")
                    .on_select(|| {
                        if let Some(shell) = crate::shell::Shell::current_shell() {
                            shell.close_all();
                        }
                    }),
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

/// Sandhill → Settings… (⌘,): Welcome's General page; there is no
/// separate settings window (Juanjose, 2026-11-15).
fn settings_item() -> MenuItem {
    MenuItem::new("Settings…")
        .shortcut("mod+,")
        .on_select(|| crate::welcome::show_page(crate::welcome::Page::General))
}

/// Welcome's menus, put up while it has the focus: File → Open Folder…
/// opens on the device selected in Welcome.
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

/// File → Open Folder…: the system's folder dialog, then the folder as a
/// project of the main window; on the Start page, Open Folder… on its device.
pub fn open_folder(wb: &Workbench) {
    // On the Start page: Open Folder… on its device (Sandhill's chooser on
    // a server), as its own button does.
    if crate::shell::is_start(wb) {
        crate::welcome::start_page::open_folder(&wb.host);
        return;
    }
    let wb = wb.clone();
    // The project window's owner: the menus are made again as projects
    // and focus change (`crate::tasks`).
    wb.clone().task(async move {
        let picked = crate::checks::pick_paths(OpenDialog::folders().button_label("Open")).await;
        match picked {
            Ok(Some(paths)) => {
                if let Some(path) = paths.into_iter().next() {
                    crate::shell::open_from_menu(&wb, path.to_string_lossy().into_owned());
                }
            }
            Ok(None) => {}
            Err(err) => wb
                .notice
                .problem(format!("Could not show the folder dialog: {err}")),
        }
    });
}

/// Window → New Window: Welcome, as today's (`show_welcome`); projects
/// open in the one main window.
pub fn new_window() {
    crate::welcome::show();
}
