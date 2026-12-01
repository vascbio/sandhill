//! The main window's Start page (stage 2 of
//! `docs/design/done/welcome-to-main-window-plan.md`, drawn in
//! `docs/design/ui/welcome-move/`): what the main window shows while no
//! project is open, in place of an empty project. It uses the whole window
//! below the title bar, on the middle column's surface (question 428): Start
//! on the left, the crane above Start an Analysis (questions 429 and 430),
//! then Open Folder…; Recent on the right. Below 900 points of window width
//! the two stack, Start above Recent. A step of Start an Analysis (its own
//! data's steps, a study in GEO, Explore a Table) takes the page's width, as
//! Welcome's page column, until its Back.
//!
//! It is a view over the app's list of devices (`crate::devices`), as
//! Welcome is (`Welcome::start_view`): Recent, Start an Analysis, Explore a
//! Table and Open Folder… are Welcome's own, drawn here. A link to any
//! other page (R and Python, Resources and Storage...) opens Welcome.
//!
//! Underneath it is the entry an empty project was, with its own link to
//! the device: its device capsule and menu work as they did, and a project
//! opened from the page takes the entry's place (`crate::shell`).

use nsh_core::prelude::*;
use sandhill_link::LOCAL;

use super::start_analysis::{self, Stage};
use super::widgets::{self, OnStartPage, wp};
use super::{Page, Welcome, brand_icon, file_url_path, projects, ready};
use crate::look::{self, palette};
use crate::shell::Shell;
use crate::workbench::Workbench;

/// The Start page for `wb`'s device, over the whole main window.
pub fn page(shell: &Shell, wb: &Workbench) -> View {
    // Boxes and choices drawn here take the page's stronger line.
    provide_context(OnStartPage);
    let w = Welcome::start_view();
    // The device in front: Open Folder… opens there, and a study in GEO
    // starts there.
    w.selected_host.set(wb.host.clone());
    // Recent reads the list of devices, which connects what Welcome does.
    w.devices.start();
    // Its sides stack in a narrow window, and Recent reaches its foot.
    crate::window::keep_window_size(wb);
    w.refresh();
    let drop_w = w.clone();
    view()
        .absolute()
        .inset_0()
        .flex_col()
        .bg(palette().content)
        .text_color(palette().text)
        .test_id("start-page")
        // Folders dragged from Finder open as projects on this Mac, and
        // tables in Explore a Table, as on Welcome.
        .on_file_drop(move |e: &FileDropEvent| dropped(&drop_w, &e.uris))
        .child(title_bar(shell, wb))
        .child(body(&w, wb))
        .child(crate::window::main_menu(wb))
        // The device menu's Open the sandhilld log.
        .child(crate::device_menu::log_dialog(wb))
}

/// Files dropped on the page: folders open as projects on this Mac; else
/// tables (and archives of them) open in Explore a Table.
fn dropped(w: &Welcome, uris: &[String]) {
    let (folders, files): (Vec<String>, Vec<String>) = uris
        .iter()
        .filter_map(|uri| file_url_path(uri))
        .partition(|path| std::path::Path::new(path).is_dir());
    if !folders.is_empty() {
        w.open_projects_at(LOCAL.to_string(), folders);
    } else if !files.is_empty() {
        crate::quick::welcome::quick_open(w, files);
    }
}

// ---- The title bar -----------------------------------------------------------

/// The title bar while the Start page is alone: the window's buttons, the
/// device's capsule right after them (there is no left column to stand
/// over), and ☰ at the right; +, search and the column buttons come back
/// with a project. The middle column's surface across, as the page.
fn title_bar(shell: &Shell, wb: &Workbench) -> View {
    let menu = wb.main_menu;
    let anchor = element_ref();
    // Room enough for the capsule's name: it has no column edge to keep to.
    let over_left = computed(|| Some(f32::MAX));
    view()
        .relative()
        .flex_row()
        .items_center()
        .flex_none()
        .h(px(look::TITLE_AREA))
        .pt(px(look::TITLE_PAD))
        .pb(px(look::TITLE_PAD))
        .pl(px(look::TITLE_BAR_LEFT))
        .pr(px(look::GAP_6))
        .border_b(px(1.0))
        .border_b_color(palette().line)
        .window_drag(true)
        .test_id("start-title-bar")
        .child(crate::shell::device_capsule(wb, over_left))
        // Beside the device's projects (a Start tab): their capsules, the
        // Start tab's and +; alone, none.
        .child({
            let (shell, wb) = (shell.clone(), wb.clone());
            dynamic(move || {
                shell.has_projects(&wb.host).then(|| {
                    view()
                        .flex_row()
                        .items_center()
                        .min_w(px(0.0))
                        .flex_shrink(1.0)
                        .pl(px(look::GAP_6))
                        .child(crate::shell::project_capsules(&wb))
                })
            })
        })
        .child(view().flex_1())
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_none()
                .pr(px(look::GAP_2))
                .child(
                    look::icon_button("menu", true, move || menu.get())
                        .element_ref(&anchor)
                        .test_id("main-menu")
                        .tooltip(look::tip("Menu"))
                        .on_press(move || menu.update(|m| *m = !*m)),
                )
                // The device menu, when the ☰ menu's device row opened it.
                .child(crate::shell::device_menu_overlay(
                    shell,
                    wb,
                    anchor,
                    Align::End,
                    true,
                )),
        )
}

// ---- The page ----------------------------------------------------------------

/// Whether a step of Start an Analysis shows, which takes the page's width:
/// its own data's steps, a study in GEO, or Explore a Table (tracked).
fn on_a_step(w: &Welcome) -> bool {
    w.page.get() == Page::Explore
        || start_analysis::geo::active()
        || start_analysis::setup().stage.get() != Stage::Question
}

fn body(w: &Welcome, wb: &Workbench) -> AnyElement {
    let l = wb.layout;
    let stacked = computed(move || l.window.get().0 < look::START_STACK_BELOW);
    let step_w = w.clone();
    let step = computed(move || on_a_step(&step_w));
    // At least the window's height, so Recent's footnote sits at its foot.
    let tall = move || (l.window.get().1 - look::TITLE_AREA - 2.0 * look::START_PAD).max(0.0);
    let sides_w = w.clone();
    scroll()
        .flex_1()
        .min_h(px(0.0))
        .w_full()
        .element_ref(&w.content_scroll)
        .test_id("start-scroll")
        .child(
            view()
                .w_full()
                .p(px(look::START_PAD))
                .child(dynamic(move || {
                    sides(&sides_w, stacked.get(), step.get(), tall)
                })),
        )
        .into_element()
}

/// Start and Recent side by side, centred; stacked in a narrow window; a
/// step alone, as wide as Welcome's page column.
fn sides(w: &Welcome, stacked: bool, step: bool, tall: impl Fn() -> f32 + Copy + 'static) -> View {
    let start = start_side(w, step);
    if step {
        return view()
            .w_full()
            .items_center()
            .min_h(move || px(tall()))
            .child(
                view()
                    .w_full()
                    .max_w(px(look::START_STEP_MAX))
                    .test_id("start-side")
                    .child(start)
                    .child(problem_line(w)),
            );
    }
    let recent = recent_side(w);
    if stacked {
        let side = || view().w_full().max_w(px(look::START_RECENT_MAX));
        return view()
            .w_full()
            .items_center()
            .gap(px(look::START_SIDES_GAP))
            .child(side().test_id("start-side").child(start))
            .child(side().test_id("recent-side").child(recent));
    }
    view()
        .w_full()
        .flex_row()
        .justify_center()
        .items_start()
        .gap(px(look::START_SIDES_GAP))
        .child(
            view()
                .w(px(look::START_SIDE))
                .flex_none()
                .test_id("start-side")
                .child(start),
        )
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .max_w(px(look::START_RECENT_MAX))
                .min_h(move || px(tall()))
                .test_id("recent-side")
                .child(recent),
        )
}

/// The Start side: the crane, R and Python's set-up row until it is chosen,
/// the line about an install cut off part way, Start an Analysis (or its
/// step, or Explore a Table), and Open Folder….
fn start_side(w: &Welcome, step: bool) -> View {
    let p = wp();
    let content_w = w.clone();
    let mut side = view().w_full().gap(px(look::GAP_12));
    if !step {
        side = side.child(brand()).child(set_up_row(w));
    }
    side = side
        .child(ready::interrupted_notice(w))
        .child(dynamic(move || {
            if content_w.page.get() == Page::Explore {
                crate::quick::welcome::page(&content_w)
            } else {
                start_analysis::page(&content_w)
            }
        }));
    if step {
        return side;
    }
    let host = w.selected_host.get_untracked();
    let open = w.clone();
    let open_host = host.clone();
    side.child(
        view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .mt(px(look::GAP_4))
            .gap(px(look::GAP_8))
            .child(
                // The main window's own Button (Juanjose, 2026-11-30, question
                // 437), as everywhere else in the window.
                crate::window::button_with(
                    Some(crate::icons::icon("folder", look::icon, p.text).into_element()),
                    "Open Folder…",
                    false,
                )
                .test_id("start-open-folder")
                .on_press(move || open.pick_folder(open_host.clone())),
            )
            .child(
                (host == LOCAL)
                    .then(|| widgets::small("or drag folders here from Finder", p.muted)),
            ),
    )
}

/// The crane, "Sandhill" and the version, and the line under them, above
/// Start an Analysis (question 430).
fn brand() -> View {
    let p = wp();
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_12))
        .pb(px(look::GAP_6))
        .test_id("start-brand")
        .child(image(brand_icon()).size(px(look::START_CRANE)).flex_none())
        .child(
            view()
                .child(
                    view()
                        .flex_row()
                        .items_end()
                        .gap(px(5.0))
                        .child(
                            text("Sandhill")
                                .text_size(move || px(look::title()))
                                .line_height(look::title_line())
                                .font_weight(FontWeight::SEMIBOLD),
                        )
                        .child(
                            text(env!("CARGO_PKG_VERSION"))
                                .text_size(move || px(look::label()))
                                .text_color(p.muted),
                        ),
                )
                .child(widgets::small("Elegance in discovery.", p.muted)),
        )
}

/// R and Python's own row, in the words it has today, until a choice of
/// where they come from is made (Set up later included; question 431).
/// Set Up… opens R and Python's set-up in Welcome, on its first step.
fn set_up_row(w: &Welcome) -> AnyElement {
    let w = w.clone();
    dynamic(move || {
        let p = wp();
        ready::first_setup_waits(&w).then(|| {
            widgets::list_box().test_id("start-set-up-row").child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_12))
                    .px(px(look::GAP_12))
                    .py(px(look::GAP_8))
                    .min_h(move || px(look::row()))
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(0.0))
                            .gap(px(look::GAP_2))
                            .child(text("Set up R and Python"))
                            .child(widgets::small(
                                "Choose where they come from and which kits to install.",
                                p.muted,
                            )),
                    )
                    .child(
                        crate::window::button("Set Up…", false)
                            .test_id("start-set-up")
                            .on_press(super::set_up_r_and_python),
                    ),
            )
        })
    })
    .into_element()
}

/// The Recent side: Recent, or what will show there; a problem under the
/// list; the footnote at its foot.
fn recent_side(w: &Welcome) -> View {
    let p = wp();
    let (list_w, rest_w) = (w.clone(), w.clone());
    view()
        .w_full()
        .flex_1()
        .gap(px(look::GAP_12))
        .child(dynamic(move || projects::recent_page(&list_w)))
        .child(problem_line(w))
        .child(dynamic(move || {
            if projects::recent_now(&rest_w).is_empty() {
                look::empty_state(
                    "Nothing here yet",
                    "Tables you explore, and projects you open, pin or run, show here.",
                    Vec::new(),
                )
                .min_h(px(160.0))
                .test_id("start-recent-empty")
                .into_element()
            } else {
                view()
                    .flex_1()
                    .gap(px(look::GAP_12))
                    .child(view().flex_1().min_h(px(16.0)))
                    .child(widgets::small(
                        "Kernels keep running after you close a project. Reopening it reattaches to them and restores your tabs.",
                        p.muted,
                    ))
                    .into_element()
            }
        }))
}

/// The page's problem (a folder that couldn't open, a row that couldn't be
/// removed), in red.
fn problem_line(w: &Welcome) -> AnyElement {
    let problem = w.problem;
    dynamic(move || {
        problem
            .get()
            .map(|message| text(message).text_color(wp().err).test_id("start-problem"))
    })
    .into_element()
}

// ---- From elsewhere ----------------------------------------------------------

/// Open Folder… on a device (the Start page's button, ⌘O, the ☰ menu's
/// Open project…, the `+` list): this Mac's folder window, or Sandhill's
/// chooser on a server.
pub fn open_folder(host: &str) {
    Welcome::start_view().pick_folder(host.to_string());
}

/// The This Mac menu's Connect to Server…: the card over the main window.
pub fn ask_server() {
    Welcome::start_view().ask_server();
}

/// Start an Analysis… (the `+` list, the File menu, the Guide's link, a
/// link that asked Welcome for it before stage 5): the device's Start tab,
/// or its Start page, on Start an Analysis, the main window in front.
pub fn start_an_analysis(host: &str) {
    let w = Welcome::start_view();
    if let Some(shell) = Shell::current_shell() {
        shell.open_start(host);
    }
    crate::shell::focus_main();
    w.show_page(Page::Analysis);
}

/// What the Start page's view puts over the main window, wherever it is
/// asked from (the Start page, the `+` list, the This Mac menu): a row's
/// menu, its cards (Connect to Server, Change Icon, Open Folder on a server
/// still connecting) and Sandhill's chooser for a server's folders. Drawn
/// once, as children of the main window's root (as Welcome draws its own).
pub fn overlays() -> [AnyElement; 3] {
    let w = Welcome::start_view();
    [
        super::menus(&w),
        super::dialogs(&w),
        super::folder_dialog::render(&w),
    ]
}

/// Folders dropped anywhere on the main window open as projects on this Mac
/// (the Start page also sends other files to Explore a Table).
pub fn dropped_on_window(uris: &[String]) {
    let folders: Vec<String> = uris
        .iter()
        .filter_map(|uri| file_url_path(uri))
        .filter(|path| std::path::Path::new(path).is_dir())
        .collect();
    if !folders.is_empty() {
        Welcome::start_view().open_projects_at(LOCAL.to_string(), folders);
    }
}

// ---- The check aid -----------------------------------------------------------

/// The Start page's commands for the check aid (`start …`, `src/checks.rs`),
/// each doing what its click does:
/// - `state`: logs whether the page shows, its device, Start's page (Start an
///   Analysis or Explore a Table), whether a step shows, and Recent's groups;
/// - `row HOST PATH`: a Recent row's press; `menu HOST PATH`: its ⋯ menu;
///   `pin HOST PATH`: its star;
/// - `choice own-data|table|geo`: one of "What do you have?"'s choices;
///   `back`: back to the question;
/// - `open-folder`: Open Folder… on the device in front;
/// - `drop PATH…` (separated by `|`): files dropped on the page;
/// - `set-up`: the Set up R and Python row's Set Up…;
/// - `plus`: the title bar's `+` (its list open or closed); `plus-state`:
///   logs the list's (host, folder) for the device in front;
/// - `tab`: the `+` list's Start an Analysis… (the device's Start tab);
/// - `device-menu`: the device capsule's menu, open or closed;
///   `devices-state`: logs its device rows;
/// - `choose HOST`: a device row's press;
/// - `close`: closes the menu or dialog over the page.
pub async fn check(line: &str) -> Result<String, String> {
    let (cmd, arg) = line.split_once(' ').unwrap_or((line, ""));
    let arg = arg.trim();
    let w = Welcome::start_view();
    let two = |arg: &str| -> Result<(String, String), String> {
        arg.split_once(' ')
            .map(|(a, b)| (a.to_string(), b.trim().to_string()))
            .ok_or_else(|| format!("expected HOST PATH: {arg:?}"))
    };
    match cmd {
        "state" => {
            let shows = Shell::current_shell()
                .and_then(|s| s.front())
                .is_some_and(|wb| crate::shell::is_start(&wb));
            let groups = untracked(|| projects::recent_now(&w).listed());
            return Ok(format!(
                ": shows {shows}, device {}, page {:?}, step {}, recent {groups:?}",
                w.selected_host.get_untracked(),
                w.page.get_untracked(),
                untracked(|| on_a_step(&w)),
            ));
        }
        "row" => {
            let (host, path) = two(arg)?;
            w.open_row(host, path);
        }
        "menu" => {
            let (host, path) = two(arg)?;
            w.show_project_menu(host, path, point(px(620.0), px(220.0)));
        }
        "pin" => {
            let (host, path) = two(arg)?;
            let on = !w
                .pinned
                .get_untracked()
                .get(&host)
                .is_some_and(|p| p.contains(&path));
            w.set_pin(&host, &path, on);
        }
        "choice" => match arg {
            "own-data" => start_analysis::setup().stage.set(Stage::Kind),
            "table" => w.show_page(Page::Explore),
            "geo" => start_analysis::geo::start(&w),
            other => return Err(format!("no choice {other:?}")),
        },
        "back" => {
            start_analysis::setup().back(Stage::Question);
            w.show_page(Page::Analysis);
        }
        "open-folder" => w.pick_folder(w.selected_host.get_untracked()),
        "drop" => {
            let uris = arg
                .split('|')
                .map(|p| format!("file://{}", p.trim()))
                .collect::<Vec<_>>();
            dropped(&w, &uris);
        }
        "set-up" => super::set_up_r_and_python(),
        "plus" => {
            let shell = Shell::current_shell().ok_or("the main window is not open")?;
            shell.plus.update(|o| *o = !*o);
        }
        "plus-state" => {
            let shell = Shell::current_shell().ok_or("the main window is not open")?;
            let front = untracked(|| shell.device()).unwrap_or_else(|| LOCAL.to_string());
            let listed = untracked(|| projects::recent_now(&w).plus_listed(&front));
            return Ok(format!(
                ": front {front}, open {}, rows {listed:?}",
                shell.plus.get_untracked()
            ));
        }
        "tab" => {
            let shell = Shell::current_shell().ok_or("the main window is not open")?;
            let front = untracked(|| shell.device()).unwrap_or_else(|| LOCAL.to_string());
            start_an_analysis(&front);
        }
        "device-menu" => {
            let shell = Shell::current_shell().ok_or("the main window is not open")?;
            shell.device_menu_at_main.set(false);
            shell.device_menu.update(|o| *o = !*o);
        }
        "devices-state" => {
            let shell = Shell::current_shell().ok_or("the main window is not open")?;
            return Ok(format!(": {}", crate::device_menu::rows_state(&shell)));
        }
        "choose" => {
            let shell = Shell::current_shell().ok_or("the main window is not open")?;
            crate::device_menu::choose_device(&shell, arg);
        }
        "close" => {
            w.close_dialog();
            w.menu.set(None);
            w.folder.set(None);
        }
        other => return Err(format!("unknown Start page command {other:?}")),
    }
    Ok(String::new())
}
