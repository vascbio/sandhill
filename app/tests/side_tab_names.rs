//! The side columns' picked icon tab names its pane after its icon
//! (Juanjose, 2026-12-20: "在左右边栏，如果标签被激活，标签显示题目文字"),
//! at General's largest Interface size, 18: the name follows the pick, and
//! as the left column is dragged narrower it shows whole, then cut short
//! with the other tabs at their narrowest, then not at all, the tab its
//! icon alone, never coming back on the way down; the row of a pane's
//! tools names the pane only while its tab can't. On nsh's headless
//! driver, with a test-owned sandhilld and a home of its own.
//!
//! Skips (with a message) when sandhilld isn't built.

#![cfg(target_os = "macos")]

use std::process::Stdio;
use std::time::Duration;

use nsh_core::geometry::{Bounds, Points, point, px};
use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

const LEFT: [&str; 4] = ["tab-files", "tab-variables", "tab-git", "tab-packages"];
const RIGHT: [&str; 3] = ["tab-ai", "tab-viewer", "tab-help"];

fn bounds(app: &Headless, selector: &str) -> Bounds<Points> {
    app.screen()
        .layout(selector)
        .unwrap()
        .unwrap_or_else(|| panic!("{selector} is laid out"))
        .bounds
}

fn width(app: &Headless, id: &str) -> f32 {
    bounds(app, &format!("id:{id}")).size.width.0
}

/// How wide the name after `tab`'s icon is drawn: none while it shows its
/// icon alone.
fn name_width(app: &Headless, tab: &str) -> f32 {
    app.screen()
        .layout(&format!("id:{tab} >> id:tab-name"))
        .unwrap()
        .map_or(0.0, |n| n.bounds.size.width.0)
}

/// How wide the name in the row of the picked pane's tools is drawn: none
/// while its tab names it.
fn row_name_width(app: &Headless) -> f32 {
    app.screen()
        .layout("id:pane-head >> id:pane-head-name")
        .unwrap()
        .map_or(0.0, |n| n.bounds.size.width.0)
}

/// Only `picked` of `tabs` names its pane.
fn named_alone(app: &Headless, tabs: &[&str], picked: &str) {
    for id in tabs {
        let w = name_width(app, id);
        if *id == picked {
            assert!(w > 0.0, "{id} names its pane");
        } else {
            assert_eq!(w, 0.0, "{id} shows its icon alone");
        }
    }
}

/// What the picked left tab shows at a width.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
enum Shows {
    IconAlone,
    Cut,
    Whole,
}

#[test]
fn the_picked_side_tab_names_its_pane_and_gives_way_when_narrow() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let home = dir.path().join("home");
    let state = dir.path().join("state");
    let socket = state.join("sandhilld.sock");
    let project = dir.path().join("airway");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("README.md"), "# Airway (GSE52778)\n").unwrap();
    std::fs::write(
        project.join("samples.csv"),
        "sample,cell,dex\nSRR1039508,N61311,untrt\nSRR1039509,N61311,trt\n",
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
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("PATH", search)
            .env("CODEX_HOME", home.join("codex"))
            .env("CLAUDE_CONFIG_DIR", home.join("claude"))
            .env_remove("OPENAI_API_KEY")
            .env_remove("ANTHROPIC_API_KEY")
            .envs(common::daemon_env(dir.path(), false))
            .stdin(Stdio::null())
            .stderr(Stdio::null()),
        &socket,
    );
    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&dir, &exe, &state, false);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::set_var("SANDHILL_GLASS", "0");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    // General's Interface size at its largest.
    let app_dir = home.join(sandhill_proto::APP_PATH);
    std::fs::create_dir_all(&app_dir).unwrap();
    std::fs::write(
        app_dir.join("gpui.json"),
        r#"{"fonts":{"interfaceSize":18,"codeSize":14,"version":2}}"#,
    )
    .unwrap();
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();

    let config = support::app_config(1008.0, 655.0);
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);

    app.wait_for_within("id:welcome-sidebar", long).unwrap();
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", long).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_gone("id:trust-folder", long).unwrap();
    app.wait_for_within("text:README.md", long).unwrap();

    // At the window's first size each column's picked tab names its pane,
    // the others show their icons; the name goes with the pick.
    app.wait_until("Files named", long, |s| {
        s.layout("id:tab-files >> id:tab-name")
            .ok()
            .flatten()
            .is_some_and(|n| n.bounds.size.width.0 > 0.0)
    })
    .unwrap();
    named_alone(&app, &LEFT, "tab-files");
    named_alone(&app, &RIGHT, "tab-ai");
    // The row of Files' tools doesn't repeat the name (2026-12-20).
    app.wait_for_within("id:pane-head >> id:new-item", long)
        .unwrap();
    assert_eq!(row_name_width(&app), 0.0, "the row repeats Files");
    app.press("id:tab-variables").unwrap();
    app.wait_until("Variables named", long, |s| {
        s.layout("id:tab-variables >> id:tab-name")
            .ok()
            .flatten()
            .is_some_and(|n| n.bounds.size.width.0 > 0.0)
    })
    .unwrap();
    named_alone(&app, &LEFT, "tab-variables");
    app.press("id:tab-viewer").unwrap();
    app.wait_until("Viewer named", long, |s| {
        s.layout("id:tab-viewer >> id:tab-name")
            .ok()
            .flatten()
            .is_some_and(|n| n.bounds.size.width.0 > 0.0)
    })
    .unwrap();
    named_alone(&app, &RIGHT, "tab-viewer");
    // The longest name, whole, with room to spare.
    let whole = name_width(&app, "tab-variables");

    // The left column dragged narrower, two points at a time, down to its
    // narrowest.
    let mut seen = Vec::new();
    let mut column = width(&app, "left-column");
    while column > sandhill::layout::LEFT_MIN {
        app.drag(
            "label:Left panes' width",
            point(px(-2.0), px(0.0)),
            nsh_testing::DragOptions::default(),
        )
        .unwrap();
        let was = column;
        app.wait_until("the left column narrower", long, |s| {
            s.layout("id:left-column")
                .ok()
                .flatten()
                .is_some_and(|n| n.bounds.size.width.0 < was)
        })
        .unwrap();
        // Let the tabs settle on the new width (the track's width decides
        // the name after it is laid out).
        app.wait(Duration::from_millis(50)).unwrap();
        column = width(&app, "left-column");
        let name = name_width(&app, "tab-variables");
        let picked = width(&app, "tab-variables");
        let others: Vec<f32> = LEFT
            .iter()
            .filter(|id| **id != "tab-variables")
            .map(|id| {
                assert_eq!(name_width(&app, id), 0.0, "{id} at {column}");
                width(&app, id)
            })
            .collect();
        assert!(
            others.windows(2).all(|w| (w[0] - w[1]).abs() <= 1.0),
            "at {column}: {others:?}"
        );
        let shows = if name == 0.0 {
            // The icon alone: the four share the track evenly.
            assert!((picked - others[0]).abs() <= 1.0, "at {column}");
            Shows::IconAlone
        } else if name + 0.5 < whole {
            Shows::Cut
        } else {
            Shows::Whole
        };
        if shows != Shows::IconAlone {
            assert!(
                picked + 1.0 >= others[0],
                "at {column}: {picked} {others:?}"
            );
        }
        seen.push((column, shows, others[0]));
    }
    assert_eq!(column, sandhill::layout::LEFT_MIN);
    // Whole, then cut, then the icon alone: never back on the way down.
    assert!(seen.windows(2).all(|w| w[1].1 <= w[0].1), "{seen:?}");
    assert_eq!(seen.first().map(|s| s.1), Some(Shows::Whole), "{seen:?}");
    assert_eq!(seen.last().map(|s| s.1), Some(Shows::IconAlone), "{seen:?}");
    // While it is cut, the other tabs are at their narrowest, all at one
    // width.
    let cut: Vec<f32> = seen
        .iter()
        .filter(|s| s.1 == Shows::Cut)
        .map(|s| s.2)
        .collect();
    assert!(!cut.is_empty(), "the name is cut on the way: {seen:?}");
    assert!(
        cut.windows(2).all(|w| (w[0] - w[1]).abs() <= 1.0),
        "{cut:?}"
    );
    // The right column keeps the Viewer's name throughout.
    named_alone(&app, &RIGHT, "tab-viewer");
    // At the narrowest, a pane with tools whose tab shows its icon alone is
    // named by the row of its tools instead, and the tab and the row say
    // it together never.
    for (tab, name) in [("tab-files", "Files"), ("tab-packages", "Packages")] {
        app.press(&format!("id:{tab}")).unwrap();
        app.wait_for_within(&format!("role:toolbar[{name}]"), long)
            .unwrap();
        app.wait_until(&format!("the row names {name}"), long, |s| {
            s.layout("id:pane-head >> id:pane-head-name")
                .ok()
                .flatten()
                .is_some_and(|n| n.bounds.size.width.0 > 0.0)
        })
        .unwrap();
        assert_eq!(name_width(&app, tab), 0.0, "{tab} shows its icon alone");
        app.wait_for_within(&format!("id:pane-head >> text:{name}"), long)
            .unwrap();
    }

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
