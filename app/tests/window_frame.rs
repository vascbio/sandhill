//! The project window's frame (Juanjose's design, 2026-11-28,
//! `docs/design/xcode-layout-plan.md`): three flat columns at 2 : 5 : 3,
//! icon tabs at the top of the side columns (Files, Variables, Git, Kernels
//! and Packages on the left; the AI, Plots, the Viewer and Help on the
//! right), the title bar's capsules standing clear of the panes, and a
//! hidden column's room going to the editor. On nsh's headless driver, with
//! no window, whose screen is 1920 × 1080: the window first opens at a
//! 13-inch MacBook Air's screen size, 1470 × 956, centred (other screens are
//! `layout.rs`'s unit tests), with a test-owned sandhilld.
//!
//! Skips (with a message) when sandhilld isn't built.

#![cfg(target_os = "macos")]

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use nsh_core::geometry::{Bounds, Points, point, px, size};
use nsh_core::platform::Os;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

/// The workspace's own build of sandhilld (`cargo build -p sandhill-daemon`).
fn sandhilld() -> Option<PathBuf> {
    let path = std::env::var_os("SANDHILL_DAEMON")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/debug/sandhilld")
        });
    path.exists().then_some(path)
}

fn bounds(app: &Headless, selector: &str) -> Bounds<Points> {
    app.screen()
        .layout(selector)
        .unwrap()
        .unwrap_or_else(|| panic!("{selector} is laid out"))
        .bounds
}

/// Where a line between panes is: its mark takes no room, so it is found
/// among the laid-out nodes.
fn line_x(app: &Headless, id: &str) -> f32 {
    app.screen()
        .layout_nodes()
        .iter()
        .find(|n| n.test_id.as_deref() == Some(id))
        .map(|n| n.bounds.origin.x.0)
        .unwrap_or_else(|| panic!("the line {id}"))
}

/// The title bar's backdrop over each column: the left edge and width of
/// the column under it, the middle's between the side columns, and
/// nothing over a hidden one (Juanjose, 2026-11-29: "Match what's below").
fn title_follows_columns(app: &Headless) {
    let shown = |id: &str| {
        app.screen()
            .layout(&format!("id:{id}"))
            .ok()
            .flatten()
            .map(|n| (n.bounds.origin.x.0, n.bounds.size.width.0))
            .filter(|(_, w)| *w > 0.0)
    };
    let backdrop = bounds(app, "id:title-backdrop");
    let bar = bounds(app, "id:title-buttons");
    // The whole bar, its padding included, above the columns.
    assert_eq!(backdrop.origin.x.0, 0.0, "{backdrop:?}");
    assert!(
        backdrop.origin.y.0 <= bar.origin.y.0,
        "{backdrop:?} {bar:?}"
    );
    let width = backdrop.size.width.0;
    assert_eq!(shown("title-left"), shown("left-column"), "over the left");
    assert_eq!(
        shown("title-right"),
        shown("right-column"),
        "over the right"
    );
    let start = shown("left-column").map_or(0.0, |(x, w)| x + w);
    let end = shown("right-column").map_or(width, |(x, _)| x);
    let middle = (end > start).then_some((start, end - start));
    assert_eq!(shown("title-middle"), middle, "over the middle");
}

/// The left edge of each of `ids`, in order.
fn lefts(app: &Headless, ids: &[&str]) -> Vec<f32> {
    ids.iter()
        .map(|id| bounds(app, &format!("id:{id}")).origin.x.0)
        .collect()
}

#[test]
fn a_project_window_opens_in_flat_columns_2_5_3_with_icon_tabs() {
    let Some(exe) = sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let home = dir.path().join("home");
    let state = dir.path().join("state");
    let socket = state.join("sandhilld.sock");
    let project = dir.path().join("pbmc");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(project.join("scripts")).unwrap();
    std::fs::write(project.join("scripts/02_markers.R"), "library(Seurat)\n").unwrap();
    std::fs::write(project.join("README.md"), "# PBMC\n").unwrap();
    std::fs::create_dir_all(project.join("notebooks")).unwrap();
    std::fs::write(
        project.join("notebooks/01_pbmc3k.ipynb"),
        serde_json::json!({
            "cells": [{"cell_type": "code", "id": "load", "metadata": {}, "outputs": [],
                "execution_count": null, "source": "import scanpy as sc"}],
            "metadata": {"kernelspec": {"name": "python3", "language": "python"}},
            "nbformat": 4, "nbformat_minor": 5
        })
        .to_string(),
    )
    .unwrap();
    // Claude Code installed and never signed in here, whatever this
    // computer has: a stand-in that only says its version.
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let claude = bin.join("claude");
    std::fs::write(&claude, "#!/bin/sh\nprintf '1.0.0 (test CLI)\\n'\n").unwrap();
    std::fs::set_permissions(&claude, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    let search = std::env::join_paths([bin].into_iter().chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
    .unwrap();
    let mut serve = std::process::Command::new(&exe)
        .arg("--state-dir")
        .arg(&state)
        .arg("serve")
        .env("HOME", &home)
        .env("PATH", search)
        .env("CODEX_HOME", home.join("codex"))
        .env("CLAUDE_CONFIG_DIR", home.join("claude"))
        .env_remove("OPENAI_API_KEY")
        .env_remove("ANTHROPIC_API_KEY")
        .envs(common::daemon_env(dir.path(), false))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    support::wait_for_daemon(&socket, &mut serve);
    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&dir, &exe, false);
        std::env::set_var("SANDHILL_SOCKET", &socket);
        std::env::set_var("SANDHILL_STATE_DIR", &state);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();

    let mut config = EngineConfig::new(nsh_core::element::Root::of::<sandhill::App>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(1008.0), px(655.0));
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);

    app.wait_for_within("text:File → Open Folder… (⌘O) to open a project.", long)
        .unwrap();
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", long).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_gone("id:trust-folder", long).unwrap();
    app.wait_for_within("text:README.md", long).unwrap();

    // The window first opened at a 13-inch MacBook Air's screen size, in the
    // screen's middle (question 357).
    let main = app.window_state("main").unwrap().expect("the main window");
    let content = main.content_bounds;
    assert_eq!(
        (content.size.width.0, content.size.height.0),
        (1470.0, 956.0),
        "{main:?}"
    );
    assert_eq!(
        (main.bounds.origin.x.0, main.bounds.origin.y.0),
        (225.0, 62.0)
    );

    // Columns 2 : 5 : 3, edge to edge: 294, 735 and 441.
    let left = bounds(&app, "id:left-column");
    let right = bounds(&app, "id:right-column");
    assert_eq!(
        (left.origin.x.0, left.size.width.0),
        (0.0, 294.0),
        "{left:?}"
    );
    assert_eq!(
        (right.origin.x.0, right.size.width.0),
        (1029.0, 441.0),
        "{right:?}"
    );
    assert_eq!(line_x(&app, "split-left"), 294.0);
    assert_eq!(line_x(&app, "split-right"), 1029.0);
    title_follows_columns(&app);

    // The title bar's capsules stand 5 points clear of the panes' top line
    // (Juanjose, 2026-11-28: "leave some space between top capsule and
    // panes below"; 2026-11-29: "reduce the 8-point gap to 5").
    let capsule = bounds(&app, "id:device-capsule");
    let capsule_foot = capsule.origin.y.0 + capsule.size.height.0;
    let line = left.origin.y.0 - 1.0;
    assert_eq!(line - capsule_foot, 5.0, "{capsule:?} {left:?}");
    // As much room above them as below (after stage 1: "move all elements
    // on title bar down to keep up/down pading same hight").
    assert_eq!(capsule.origin.y.0, 5.0, "{capsule:?}");
    // The capsules a fifth taller than a control (after stage 2).
    assert_eq!(capsule.size.height.0, 30.0, "{capsule:?}");
    // The title bar's order (his design): the sidebar button after the
    // window's buttons, This Mac, a divider, then the project's capsule; at
    // the right, Home and one capsule with the Console's and the right
    // column's buttons, as high as the others.
    let sidebar = bounds(&app, "id:toggle-left");
    let divider = bounds(&app, "id:title-divider");
    let project_capsule = bounds(&app, "id:project-capsule-pbmc");
    let right_of = |b: Bounds<Points>| b.origin.x.0 + b.size.width.0;
    assert!(right_of(sidebar) <= capsule.origin.x.0, "{sidebar:?}");
    assert!(right_of(capsule) <= divider.origin.x.0, "{divider:?}");
    assert!(right_of(divider) <= project_capsule.origin.x.0);
    let pair = bounds(&app, "id:layout-capsule");
    assert_eq!(pair.size.height.0, 30.0, "{pair:?}");
    assert!(bounds(&app, "id:welcome").origin.x.0 < pair.origin.x.0);
    assert!(!app.screen().matches("id:toggle-editor").unwrap());

    // The icon tabs: a row 34 high at the default size, the tabs 32 by 26,
    // in the drawn order, the AI first on the right.
    let row = bounds(&app, "id:left-tabs");
    assert_eq!(row.size.height.0, 34.0);
    assert_eq!(bounds(&app, "id:right-tabs").size.height.0, 34.0);
    let tab = bounds(&app, "id:tab-files");
    assert_eq!(
        (tab.size.width.0, tab.size.height.0),
        (32.0, 26.0),
        "{tab:?}"
    );
    let left_order = lefts(
        &app,
        &[
            "tab-files",
            "tab-variables",
            "tab-git",
            "tab-kernels",
            "tab-packages",
        ],
    );
    assert!(left_order.windows(2).all(|w| w[0] < w[1]), "{left_order:?}");
    let right_order = lefts(&app, &["tab-ai", "tab-plots", "tab-viewer", "tab-help"]);
    assert!(
        right_order.windows(2).all(|w| w[0] < w[1]),
        "{right_order:?}"
    );
    assert!(right_order[0] > right.origin.x.0);

    // One pane shows at a time in each column: Files and the AI at first.
    app.wait_for_within("id:agents-pane", long).unwrap();
    app.press("id:tab-variables").unwrap();
    app.wait_for_within("text:No kernel running", long).unwrap();
    app.wait_for_gone("text:README.md", long).unwrap();
    app.press("id:tab-files").unwrap();
    app.wait_for_within("text:README.md", long).unwrap();
    // Files keeps its tools in the row naming it, under the icon tabs.
    app.wait_for_within("id:pane-head >> text:Files", long)
        .unwrap();
    app.wait_for_within("id:pane-head >> id:new-item", long)
        .unwrap();
    app.press("id:tab-help").unwrap();
    app.wait_for_gone("id:agents-pane", long).unwrap();
    app.press("id:tab-ai").unwrap();
    app.wait_for_within("id:agents-pane", long).unwrap();

    // The sidebar button hides the left column; the editor takes its room,
    // and the right column keeps its width.
    app.press("id:toggle-left").unwrap();
    app.wait_for_gone("id:left-tabs", long).unwrap();
    assert_eq!(line_x(&app, "split-right"), 1029.0);
    assert_eq!(bounds(&app, "id:right-column").size.width.0, 441.0);
    title_follows_columns(&app);
    app.press("id:toggle-left").unwrap();
    app.wait_for_within("id:left-tabs", long).unwrap();
    assert_eq!(bounds(&app, "id:left-column").size.width.0, 294.0);

    // Dragged narrower than its five icon tabs, the left column stops at
    // them.
    app.drag(
        "label:Left panes' width",
        point(px(-120.0), px(0.0)),
        nsh_testing::DragOptions::default(),
    )
    .unwrap();
    app.wait_until("the left column at its narrowest", long, |s| {
        s.layout("id:left-column")
            .ok()
            .flatten()
            .is_some_and(|n| n.bounds.size.width.0 == sandhill::layout::LEFT_MIN)
    })
    .unwrap();
    title_follows_columns(&app);
    // Dragged on past half of that, it hides and the editor takes its
    // room; the sidebar button shows it again at the width it had
    // (question 327).
    app.drag(
        "label:Left panes' width",
        point(px(-150.0), px(0.0)),
        nsh_testing::DragOptions::default(),
    )
    .unwrap();
    app.wait_for_gone("id:left-tabs", long).unwrap();
    assert_eq!(line_x(&app, "split-right"), 1029.0);
    app.press("id:toggle-left").unwrap();
    app.wait_for_within("id:left-tabs", long).unwrap();
    assert_eq!(
        bounds(&app, "id:left-column").size.width.0,
        sandhill::layout::LEFT_MIN
    );
    // The right column too: past half its narrowest it hides, and comes
    // back as wide as it was.
    app.drag(
        "label:Right panes' width",
        point(px(330.0), px(0.0)),
        nsh_testing::DragOptions::default(),
    )
    .unwrap();
    app.wait_for_gone("id:right-tabs", long).unwrap();
    app.press("id:toggle-right").unwrap();
    app.wait_for_within("id:right-tabs", long).unwrap();
    assert_eq!(bounds(&app, "id:right-column").size.width.0, 441.0);
    // The capsule's Console button hides the Console, Terminal and Jobs,
    // and brings them back.
    app.press("id:toggle-console").unwrap();
    app.wait_for_gone("id:console-head", long).unwrap();
    app.press("id:toggle-console").unwrap();
    app.wait_for_within("id:console-head", long).unwrap();

    // The editor's jump bar (question 325): as high as the icon tabs and in
    // line with them; the path below the project, then Run, the kernel and
    // Save, then file history, the outline and wrap, while there is room.
    app.press("text:scripts").unwrap();
    app.wait_for_within("text:02_markers.R", long).unwrap();
    app.press("text:02_markers.R").unwrap();
    app.wait_for_within("id:jump-file >> text:02_markers.R", long)
        .unwrap();
    let jump = bounds(&app, "id:jump-bar");
    let tabs = bounds(&app, "id:left-tabs");
    assert_eq!(
        (jump.origin.y.0, jump.size.height.0),
        (tabs.origin.y.0, tabs.size.height.0),
        "{jump:?} {tabs:?}"
    );
    // The open file is a tab of its own after the project's capsule, as
    // high as the capsules (his design; it was inside the capsule).
    let file_tab = bounds(&app, "id:file-tab-scripts/02_markers.R");
    assert!(
        file_tab.origin.x.0 >= right_of(bounds(&app, "id:project-capsule-pbmc")),
        "{file_tab:?}"
    );
    assert_eq!(file_tab.size.height.0, 30.0, "{file_tab:?}");
    // No path: the file's own name starts the bar (Juanjose after stage 2:
    // "do not show file path.").
    assert!(!app.screen().matches("id:jump-bar >> text:scripts").unwrap());
    app.wait_for_within("id:run-line >> text:Run", long)
        .unwrap();
    app.wait_for_within("id:kernel-picker", long).unwrap();
    app.wait_for_within("id:save >> text:Save", long).unwrap();
    for id in ["jump-history", "outline-button", "editor-wrap"] {
        app.wait_for_within(&format!("id:{id}"), long).unwrap();
    }
    // An R script can also run as a job, which waits under ⋯ even with
    // room.
    app.wait_for_within("id:jump-more", long).unwrap();
    // The file's chevron opens its outline.
    app.press("id:jump-file").unwrap();
    app.wait_for_within("id:outline-popup", long).unwrap();
    app.press_key("escape").unwrap();
    app.press("id:jump-file").unwrap();
    app.wait_for_gone("id:outline-popup", long).unwrap();

    // Short of room (the middle about 460 points) the bar folds: history,
    // the outline and wrap under ⋯, Save to its icon.
    app.drag(
        "label:Left panes' width",
        point(px(390.0), px(0.0)),
        nsh_testing::DragOptions::default(),
    )
    .unwrap();
    app.wait_until("the middle about 460 wide", long, |s| {
        s.layout("id:jump-bar")
            .ok()
            .flatten()
            .is_some_and(|n| n.bounds.size.width.0 < 470.0)
    })
    .unwrap();
    app.wait_for_within("id:jump-more", long).unwrap();
    app.wait_for_gone("id:jump-history", long).unwrap();
    app.wait_for_gone("id:save >> text:Save", long).unwrap();
    app.wait_for_within("id:save", long).unwrap();
    // A notebook's bar: its own name, Run All and its kernel, no folder.
    app.press("text:notebooks").unwrap();
    app.wait_for_within("text:01_pbmc3k.ipynb", long).unwrap();
    app.press("text:01_pbmc3k.ipynb").unwrap();
    app.wait_for_within("id:jump-file >> text:01_pbmc3k.ipynb", long)
        .unwrap();
    app.wait_for_within("id:run-all >> text:Run All", long)
        .unwrap();
    assert!(
        !app.screen()
            .matches("id:jump-bar >> text:notebooks")
            .unwrap()
    );

    // A double-click on a pane's top row fills the window below the title
    // bar with the pane; again, and the others come back (Juanjose after
    // stage 2, question 363). Presses on one view count as one double
    // click within half a second, so pairs are set apart.
    let apart = || std::thread::sleep(Duration::from_millis(600));
    let width_is = |id: &'static str, w: f32| {
        move |s: &nsh_testing::Screen| {
            s.layout(&format!("id:{id}"))
                .ok()
                .flatten()
                .is_some_and(|n| n.bounds.size.width.0 == w)
        }
    };
    // The left column's icon tabs, on an empty spot of their row.
    let left_before = bounds(&app, "id:left-column").size.width.0;
    let row = bounds(&app, "id:left-tabs");
    let spot = point(px(3.0), px(row.size.height.0 / 2.0));
    app.press_at("id:left-tabs", spot).unwrap();
    app.press_at("id:left-tabs", spot).unwrap();
    app.wait_until(
        "the left column fills the window",
        long,
        width_is("left-column", 1470.0),
    )
    .unwrap();
    app.wait_for_gone("id:jump-bar", long).unwrap();
    app.wait_for_gone("id:right-tabs", long).unwrap();
    title_follows_columns(&app);
    apart();
    app.press_at("id:left-tabs", spot).unwrap();
    app.press_at("id:left-tabs", spot).unwrap();
    app.wait_for_within("id:right-tabs", long).unwrap();
    assert_eq!(bounds(&app, "id:left-column").size.width.0, left_before);
    // An icon tab pressed twice is picked and fills the window; Escape
    // brings the others back.
    app.press("id:tab-plots").unwrap();
    app.press("id:tab-plots").unwrap();
    app.wait_until(
        "Plots fills the window",
        long,
        width_is("right-column", 1470.0),
    )
    .unwrap();
    title_follows_columns(&app);
    app.press_key("escape").unwrap();
    app.wait_for_within("id:left-tabs", long).unwrap();
    assert_eq!(bounds(&app, "id:right-column").size.width.0, 441.0);
    app.press("id:tab-ai").unwrap();
    // An ordinary project's AI tab doesn't say how to sign in, Claude Code
    // known by now as installed and not signed in: that is a guided
    // analysis's (Juanjose, 2026-11-29, question 390).
    app.wait_for_within("id:agent-start", long).unwrap();
    assert_eq!(app.screen().count("id:agent-sign-in").unwrap(), 0);
    // The editor's bar. Escape gives way to what opened after the editor
    // filled the window: the ☰ menu closes on the first, the others come
    // back on the second.
    apart();
    let bar = bounds(&app, "id:jump-bar");
    let spot = point(px(bar.size.width.0 / 2.0), px(bar.size.height.0 / 2.0));
    app.press_at("id:jump-bar", spot).unwrap();
    app.press_at("id:jump-bar", spot).unwrap();
    app.wait_until(
        "the editor fills the window",
        long,
        width_is("jump-bar", 1470.0),
    )
    .unwrap();
    app.wait_for_gone("id:console-head", long).unwrap();
    title_follows_columns(&app);
    app.press("id:main-menu").unwrap();
    app.wait_for_within("id:main-menu-list", long).unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:main-menu-list", long).unwrap();
    assert_eq!(bounds(&app, "id:jump-bar").size.width.0, 1470.0);
    app.press_key("escape").unwrap();
    app.wait_for_within("id:console-head", long).unwrap();
    // The Console's header; while it fills the window, a column's button
    // brings the others back with its column shown.
    apart();
    let head = bounds(&app, "id:console-head");
    let spot = point(px(head.size.width.0 / 2.0), px(head.size.height.0 / 2.0));
    app.press_at("id:console-head", spot).unwrap();
    app.press_at("id:console-head", spot).unwrap();
    app.wait_until("the Console fills the window", long, |s| {
        s.layout("id:console-panel")
            .ok()
            .flatten()
            .is_some_and(|n| n.bounds.size.width.0 == 1470.0 && n.bounds.size.height.0 > 800.0)
    })
    .unwrap();
    app.wait_for_gone("id:jump-bar", long).unwrap();
    app.press("id:toggle-left").unwrap();
    app.wait_for_within("id:jump-bar", long).unwrap();
    app.wait_for_within("id:left-tabs", long).unwrap();
    // View ▸ Fill the Window (⌃⌘↩) fills the pane in use, the editor here,
    // with the keyboard in it; Escape there brings the others back.
    app.press("id:file-tab-scripts/02_markers.R").unwrap();
    app.wait_for_within("id:jump-file >> text:02_markers.R", long)
        .unwrap();
    app.type_text("id:document", "").unwrap();
    app.press_key("ctrl+cmd+enter").unwrap();
    app.wait_until(
        "the editor fills the window",
        long,
        width_is("jump-bar", 1470.0),
    )
    .unwrap();
    // A field with its own use for Escape keeps it first: a selection in
    // the editor collapses and the editor still fills the window; the next
    // Escape brings the others back.
    app.press_key("shift+right").unwrap();
    app.press_key("escape").unwrap();
    assert_eq!(bounds(&app, "id:jump-bar").size.width.0, 1470.0);
    app.press_key("escape").unwrap();
    app.wait_for_within("id:left-tabs", long).unwrap();
    app.wait_for_within("id:console-head", long).unwrap();

    // Rendered Markdown fills the middle column, its 24-point margins
    // aside, up to GitHub's width (980 at the default size), and sits in
    // the middle once there's room left over, as when the editor fills
    // the window (Juanjose, 2026-11-29: "Fill the column, GitHub's cap",
    // "Centred"). README.md is one short heading: the page keeps its
    // width all the same.
    app.press("id:file-README.md").unwrap();
    app.wait_for_within("id:markdown-view", long).unwrap();
    app.press("id:markdown-view").unwrap();
    app.wait_for_within("id:markdown-page >> text:PBMC", long)
        .unwrap();
    // The page's width, and the room left and right of it inside the
    // margins.
    let sides = |s: &nsh_testing::Screen| {
        let b = |id: &str| s.layout(id).ok().flatten().map(|n| n.bounds);
        let (page, column) = (b("id:markdown-page")?, b("id:markdown-rendered")?);
        let left = page.origin.x.0 - (column.origin.x.0 + 24.0);
        let right = (column.origin.x.0 + column.size.width.0 - 24.0)
            - (page.origin.x.0 + page.size.width.0);
        Some((page.size.width.0, left, right))
    };
    // The left column is 570 wide by now (the steps above), so the middle
    // has 411 for text: the page fills it, with no room either side.
    let (width, left, right) = sides(app.screen()).unwrap();
    assert!(width < 980.0, "{width}");
    assert!(left.abs() < 0.5 && right.abs() < 0.5, "{left} {right}");
    // The editor is the pane in use (its bar's switch was pressed last).
    app.press_key("ctrl+cmd+enter").unwrap();
    app.wait_until(
        "the editor fills the window",
        long,
        width_is("jump-bar", 1470.0),
    )
    .unwrap();
    app.wait_until("the page at GitHub's width", long, |s| {
        sides(s).is_some_and(|(w, ..)| (w - 980.0).abs() < 0.5)
    })
    .unwrap();
    let (_, left, right) = sides(app.screen()).unwrap();
    assert!(left > 200.0 && (left - right).abs() < 1.0, "{left} {right}");
    app.press_key("escape").unwrap();
    app.wait_for_within("id:left-tabs", long).unwrap();
    app.press("id:markdown-view").unwrap();
    app.wait_for_gone("id:markdown-page", long).unwrap();

    // The Console's fold button folds it to its header, kept with the
    // project's panes.
    app.press("id:console-fold").unwrap();
    app.wait_until("the Console folded to its header", long, |s| {
        s.layout("id:console-panel")
            .ok()
            .flatten()
            .is_some_and(|n| (n.bounds.size.height.0 - 31.0).abs() < 1.5)
    })
    .unwrap();

    // The panes are saved for the project with their version and one tab
    // per side column.
    app.wait_until("the panes saved", long, |_| {
        std::fs::read_to_string(home.join(".sandhill/app/gpui.json")).is_ok_and(|t| {
            t.contains("\"leftTab\":\"files\"")
                && t.contains("\"version\":3")
                && t.contains("\"middle\":\"top\"")
        })
    })
    .unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
