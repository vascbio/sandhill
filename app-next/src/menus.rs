//! The menu bar and the window's keys. Each project window puts its own
//! menus up while it has the focus, so File → Open Folder… acts on it.
//! Labels and keys follow `app/src/shell/main_menu.rs` and `app/src/main.rs`.

use std::sync::atomic::{AtomicU64, Ordering};

use nsh_core::desktop::MenuRole;
use nsh_core::element::desktop::{self, MenuItem};
use nsh_core::file_dialog::OpenDialog;
use nsh_core::prelude::*;

use crate::layout::Panel;
use crate::window::{Start, project_window};
use crate::workbench::Workbench;

/// Sets the menus for `wb`'s window now and whenever it takes the focus.
pub fn bind_window_keys(wb: &Workbench) {
    set_menus(wb);
    let wb = wb.clone();
    desktop::current_window().on_focus_change(move |focused| {
        if focused {
            set_menus(&wb);
        }
    });
}

fn set_menus(wb: &Workbench) {
    let open = wb.clone();
    let run_all = wb.clone();
    let save = wb.clone();
    let close = wb.clone();
    let l = wb.layout;
    desktop::set_application_menu(vec![
        MenuItem::submenu(
            "Sandhill Next",
            vec![
                MenuItem::role(MenuRole::About).label("About Sandhill Next"),
                MenuItem::separator(),
                settings_item(),
                MenuItem::separator(),
                MenuItem::role(MenuRole::Hide).label("Hide Sandhill Next"),
                MenuItem::role(MenuRole::HideOthers),
                MenuItem::role(MenuRole::ShowAll),
                MenuItem::separator(),
                MenuItem::role(MenuRole::Quit).label("Quit Sandhill Next"),
            ],
        ),
        MenuItem::submenu(
            "File",
            vec![
                MenuItem::new("Open Folder…")
                    .shortcut("mod+o")
                    .on_select(move || open_folder(&open)),
                MenuItem::separator(),
                MenuItem::new("Save")
                    .shortcut("mod+s")
                    .on_select(move || save.save()),
                MenuItem::separator(),
                MenuItem::new("Close Tab")
                    .shortcut("mod+w")
                    .on_select(move || close.close_file()),
                MenuItem::role(MenuRole::Close)
                    .label("Close Window")
                    .shortcut("shift+mod+w"),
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
                    .on_select(move || l.toggle_column(Panel::LeftTop)),
                MenuItem::new("AI Panel")
                    .shortcut("mod+i")
                    .on_select(move || l.toggle_column(Panel::Agents)),
                MenuItem::new("Console")
                    .shortcut("mod+j")
                    .on_select(move || crate::window::toggle_console(l)),
            ],
        ),
        MenuItem::submenu(
            "Run",
            vec![
                MenuItem::new("Run All")
                    .shortcut("alt+mod+r")
                    .on_select(move || {
                        if let Some(nb) = run_all.notebook.get_untracked() {
                            for c in nb
                                .cells
                                .iter()
                                .filter(|c| c.kind == crate::notebook::CellKind::Code)
                            {
                                run_all.run_cell(c.id.clone());
                            }
                        }
                    }),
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
            "Sandhill Next",
            vec![
                MenuItem::role(MenuRole::About).label("About Sandhill Next"),
                MenuItem::separator(),
                settings_item(),
                MenuItem::separator(),
                MenuItem::role(MenuRole::Hide).label("Hide Sandhill Next"),
                MenuItem::role(MenuRole::HideOthers),
                MenuItem::role(MenuRole::ShowAll),
                MenuItem::separator(),
                MenuItem::role(MenuRole::Quit).label("Quit Sandhill Next"),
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
                MenuItem::role(MenuRole::Close)
                    .label("Close Window")
                    .shortcut("shift+mod+w"),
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

/// File → Open Folder…: the system's folder dialog, then the folder as the
/// window's project.
pub fn open_folder(wb: &Workbench) {
    let wb = wb.clone();
    spawn(async move {
        let picked = pick_paths(OpenDialog::folders().button_label("Open")).await;
        match picked {
            Ok(Some(paths)) => {
                if let Some(path) = paths.into_iter().next() {
                    wb.open_project(path.to_string_lossy().into_owned());
                }
            }
            Ok(None) => {}
            Err(err) => wb
                .notice
                .set(Some(format!("Could not show the folder dialog: {err}"))),
        }
    });
}

/// Window → New Window: another project window, empty until a folder opens.
pub fn new_window() {
    static NEXT: AtomicU64 = AtomicU64::new(2);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    desktop::open_window(
        desktop::window()
            .id(format!("project-{n}"))
            .title("Sandhill Next")
            .default_size(size(px(1200.0), px(800.0)))
            .content(|| project_window(Start::default())),
    );
}
