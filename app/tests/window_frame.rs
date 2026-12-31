//! The project window's frame (Juanjose's design, 2026-11-28,
//! `docs/design/xcode-layout-plan.md`): three flat columns, the left one 260
//! points and the rest 3 : 2 (Q1728), icon tabs in one track across the top
//! of each side column, as Xcode's
//! (Files, Variables, Git and Packages on the left; the AI, Plots, the
//! Viewer and Help on the right), the title bar's capsules standing clear
//! of the panes with This Mac against the left column's line and no
//! divider, plain buttons at its right with Welcome in the ☰ menu,
//! and a hidden column's room going to the editor. On nsh's headless driver, with
//! no window, whose screen is 1920 × 1080: the window first opens at a
//! 13-inch MacBook Air's screen size, 1470 × 956, centred (other screens are
//! `layout.rs`'s unit tests), with a test-owned sandhilld. The window is on
//! Liquid Glass (which this driver doesn't draw), its columns' sheets and
//! the line between the middle and the right one where the columns are, and
//! at the end General's switches for them.
//!
//! Skips (with a message) when sandhilld isn't built.

use std::process::Stdio;
use std::time::Duration;

use nsh_core::geometry::{Bounds, Points, point, px, size};
use nsh_testing::Headless;

use crate::{common, support};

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

/// The hover and drag mark fills its pane edge, including when the Console
/// is folded. Compare the actual indicator with the panes, not its hit area.
fn splitter_lines(app: &Headless) {
    // Allow a point for centering an even stroke on an odd-width handle.
    for side in ["left", "right"] {
        let column = bounds(app, &format!("id:{side}-column"));
        let line = bounds(app, &format!("id:split-{side}-line"));
        let edge = column.origin.x.0
            + if side == "left" {
                column.size.width.0
            } else {
                0.
            };
        assert_eq!(
            (line.origin.y, line.size.height),
            (column.origin.y, column.size.height),
            "{side}"
        );
        assert_eq!(line.size.width, px(2.));
        assert!(
            (line.origin.x.0 + 1. - edge).abs() <= 1.,
            "{side}: {line:?} vs {column:?}"
        );
    }
    let console = bounds(app, "id:console-panel");
    let line = bounds(app, "id:split-console-line");
    assert_eq!(
        (line.origin.x, line.size.width),
        (console.origin.x, console.size.width)
    );
    assert_eq!(line.size.height, px(2.));
    assert!(
        (line.origin.y.0 + 1. - console.origin.y.0).abs() <= 1.,
        "{line:?} vs {console:?}"
    );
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

/// Liquid Glass under the columns, from the window's top to its foot: the
/// left column's sheet, one under the middle and the right column together,
/// and a thin line where those two meet (Juanjose, 2026-12-31, Q1729).
fn glass_follows_columns(app: &mut Headless) {
    let main = app.window_state("main").unwrap().expect("the main window");
    let window = main.content_bounds.size;
    let shown = |id: &str| {
        app.screen()
            .layout(&format!("id:{id}"))
            .ok()
            .flatten()
            .map(|n| n.bounds)
            .filter(|b| b.size.width.0 > 0.0)
    };
    let across = |b: Bounds<Points>| (b.origin.x.0, b.size.width.0);
    let (left, right) = (shown("left-column"), shown("right-column"));
    let start = left.map_or(0.0, |b| b.origin.x.0 + b.size.width.0);
    let rest = (window.width.0 > start).then_some((start, window.width.0 - start));
    assert_eq!(shown("glass-left").map(across), left.map(across));
    assert_eq!(shown("glass-middle").map(across), rest);
    let line = right.map(|b| b.origin.x.0).filter(|x| *x > start);
    assert_eq!(shown("column-line").map(|b| b.origin.x.0), line);
    for id in ["glass-left", "glass-middle", "column-line"] {
        let Some(b) = shown(id) else { continue };
        assert_eq!((b.origin.y.0, b.size.height), (0.0, window.height), "{id}");
    }
}

/// No line between the columns (Juanjose, 2026-11-29: "remove the grey
/// vertical grey lines between column panes"): a side column's content
/// reaches its edge, with no point of it kept for a line, so the side
/// columns' and the middle's backgrounds meet there; the edges still drag
/// (their handles, `split-left` and `split-right`, on them).
fn no_column_lines(app: &Headless) {
    for (column, row) in [("left-column", "left-tabs"), ("right-column", "right-tabs")] {
        let Some(c) = app
            .screen()
            .layout(&format!("id:{column}"))
            .unwrap()
            .filter(|n| n.bounds.size.width.0 > 0.0)
        else {
            continue;
        };
        let r = bounds(app, &format!("id:{row}"));
        assert_eq!(
            (r.origin.x.0, r.size.width.0),
            (c.bounds.origin.x.0, c.bounds.size.width.0),
            "{column}: {r:?} {c:?}"
        );
    }
}

/// No divider drawn in the title bar: the columns' backdrops meet at the
/// line (Juanjose, 2026-11-29: "do not show space splitter between this
/// mac and the project capsules").
fn no_divider(app: &Headless) {
    assert!(!app.screen().matches("id:title-divider").unwrap());
}

/// This Mac against the line between the left column and the one after it
/// (Juanjose, 2026-11-29: "this mac capsule is next to the splitter instead
/// of the traffic lights"): its right edge 6 points before the column's
/// edge, as the projects start 6 after it; clear of the sidebar button; no
/// divider, and no line between the columns.
fn mac_against_the_line(app: &Headless) {
    let left = bounds(app, "id:left-column");
    let edge = left.origin.x.0 + left.size.width.0;
    assert_eq!(line_x(app, "split-left"), edge, "the line's handle");
    let capsule = bounds(app, "id:device-capsule");
    assert_eq!(
        capsule.origin.x.0 + capsule.size.width.0,
        edge - 6.0,
        "{capsule:?} {left:?}"
    );
    let sidebar = bounds(app, "id:toggle-left");
    assert!(
        sidebar.origin.x.0 + sidebar.size.width.0 + 6.0 <= capsule.origin.x.0,
        "{sidebar:?} {capsule:?}"
    );
    let projects = bounds(app, "id:title-projects");
    assert_eq!(projects.origin.x.0, edge, "{projects:?}");
    let project = bounds(app, "id:project-capsule-pbmc");
    assert_eq!(project.origin.x.0, edge + 6.0, "{project:?}");
    no_divider(app);
    no_column_lines(app);
}

/// With the left column hidden, the device capsule hides too, and the
/// projects follow the sidebar button.
fn device_hidden_with_the_left_column(app: &mut Headless) {
    let long = Duration::from_secs(60);
    app.wait_for_gone("id:device-capsule", long).unwrap();
    no_divider(app);
    let sidebar = bounds(app, "id:toggle-left");
    let projects = bounds(app, "id:title-projects");
    assert_eq!(
        projects.origin.x.0,
        sidebar.origin.x.0 + sidebar.size.width.0,
        "{projects:?} {sidebar:?}"
    );
    let capsule = bounds(app, "id:project-capsule-pbmc");
    assert_eq!(capsule.origin.x.0, projects.origin.x.0 + 6.0, "{capsule:?}");
    no_column_lines(app);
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

/// Of a side column's icon tabs `tabs`, `picked` names its pane after its
/// icon and is at least its even `share`; the others show their icons
/// alone and are as wide as each other; the plate spans `picked`
/// (Juanjose, 2026-12-20).
fn even_but_the_picked(app: &mut Headless, tabs: &[&str], picked: &str, share: f32) {
    let long = Duration::from_secs(60);
    app.wait_until(&format!("{picked} named"), long, |s| {
        s.layout(&format!("id:{picked} >> id:tab-name"))
            .ok()
            .flatten()
            .is_some_and(|n| n.bounds.size.width.0 > 0.0)
    })
    .unwrap();
    let mine = bounds(app, &format!("id:{picked}"));
    assert!(mine.size.width.0 >= share - 1.0, "{picked} {mine:?}");
    let others: Vec<f32> = tabs
        .iter()
        .filter(|id| **id != picked)
        .map(|id| {
            assert_eq!(name_width(app, id), 0.0, "{id} shows its icon alone");
            bounds(app, &format!("id:{id}")).size.width.0
        })
        .collect();
    assert!(
        others.windows(2).all(|w| (w[0] - w[1]).abs() <= 1.0),
        "{others:?}"
    );
    assert!(
        others.iter().all(|w| *w <= mine.size.width.0 + 1.0),
        "{others:?} {mine:?}"
    );
    let pill = app
        .screen()
        .layout_nodes()
        .iter()
        .filter(|n| n.test_id.as_deref() == Some("tab-pill"))
        .map(|n| n.bounds)
        .find(|b| {
            (b.origin.y.0 - mine.origin.y.0).abs() <= 0.5
                && b.origin.x.0 < mine.origin.x.0 + mine.size.width.0
                && b.origin.x.0 + b.size.width.0 > mine.origin.x.0
        })
        .expect("the plate behind the picked tab");
    assert_eq!(
        (pill.origin.x.0, pill.size.width.0),
        (mine.origin.x.0, mine.size.width.0),
        "{pill:?} {mine:?}"
    );
}

/// The left edge of each of `ids`, in order.
fn lefts(app: &Headless, ids: &[&str]) -> Vec<f32> {
    ids.iter()
        .map(|id| bounds(app, &format!("id:{id}")).origin.x.0)
        .collect()
}

/// A notebook of 20 parts, each a heading and a code cell, for
/// [`nothing_behind_the_strip`].
fn long_notebook() -> String {
    let cells: Vec<serde_json::Value> = (0..20)
        .flat_map(|n| {
            [
                serde_json::json!({"cell_type": "markdown", "id": format!("h{n}"),
                    "metadata": {}, "source": format!("# Part {n}")}),
                serde_json::json!({"cell_type": "code", "id": format!("c{n}"),
                    "metadata": {}, "outputs": [], "execution_count": null,
                    "source": format!("part_{n} = {n}\nneedle = part_{n}")}),
            ]
        })
        .collect();
    serde_json::json!({
        "cells": cells,
        "metadata": {"kernelspec": {"name": "python3", "language": "python"}},
        "nbformat": 4, "nbformat_minor": 5
    })
    .to_string()
}

/// A notebook's cells pass under its strip, and on Liquid Glass under the
/// title bar too (Juanjose, 2026-12-31, Q1730). What is gone to stops under
/// the strip, not behind it: a heading picked in the outline, and a match
/// found further up. The first cell begins under it.
fn nothing_behind_the_strip(app: &mut Headless, look: &str) {
    let long = Duration::from_secs(60);
    app.press("id:file-notebooks/02_long.ipynb").unwrap();
    app.wait_for_within("id:text-cell-0", long).unwrap();
    // Without the right column the bar has room for the outline's button.
    app.press("id:toggle-right").unwrap();
    app.wait_for_within("id:outline-button", long).unwrap();
    let foot = |s: &nsh_testing::Screen, id: &str| {
        let at = s.layout(&format!("id:{id}")).ok().flatten()?.bounds;
        Some(at.origin.y.0 + at.size.height.0)
    };
    let top = |s: &nsh_testing::Screen, id: &str| {
        let at = s.layout(&format!("id:{id}")).ok().flatten()?;
        Some(at.bounds.origin.y.0)
    };
    // Under the strip, by no more than a cell's own margins.
    let just_under = move |s: &nsh_testing::Screen, id: &str, bar: &str| {
        top(s, id)
            .zip(foot(s, bar))
            .is_some_and(|(top, foot)| (0.0..24.0).contains(&(top - foot)))
    };
    // Also when its tab comes back from another, never scrolled.
    for came in ["opened", "back"] {
        app.wait_until(&format!("the first cell, {came}, {look}"), long, |s| {
            just_under(s, "text-cell-0", "jump-bar")
        })
        .unwrap();
        app.press("id:file-README.md").unwrap();
        app.wait_for_gone("id:text-cell-0", long).unwrap();
        app.press("id:file-notebooks/02_long.ipynb").unwrap();
        app.wait_for_within("id:text-cell-0", long).unwrap();
    }
    let go = |app: &mut Headless, title: &str, cell: &str| {
        app.press("id:outline-button").unwrap();
        app.wait_for_within(&format!("id:outline-{title}"), long)
            .unwrap();
        app.press(&format!("id:outline-{title}")).unwrap();
        app.wait_until(&format!("{title} under the strip, {look}"), long, |s| {
            just_under(s, cell, "jump-bar")
        })
        .unwrap();
    };
    go(app, "Part 12", "text-cell-24");
    go(app, "Part 3", "text-cell-6");
    // Back up from match to match, each comes into view at the top.
    app.press_key("mod+f").unwrap();
    app.wait_for_within("id:find-query", long).unwrap();
    // It keeps what was looked for last.
    if app.screen().input_text("id:find-query").unwrap() != Some("needle") {
        app.type_text("id:find-query", "needle").unwrap();
    }
    app.wait_for_within("text:/ of 20$/", long).unwrap();
    for _ in 0..40 {
        app.press("id:find-previous").unwrap();
        if app.screen().shows("8 of 20") {
            break;
        }
    }
    app.wait_for_within("text:8 of 20", long).unwrap();
    app.wait_until(
        &format!("the match under the find bar, {look}"),
        long,
        |s| {
            let line = s.layout("text:needle = part_7").ok().flatten();
            line.zip(foot(s, "find-close"))
                .is_some_and(|(line, foot)| line.bounds.origin.y.0 >= foot)
        },
    )
    .unwrap();
    app.press("id:find-close").unwrap();
    app.wait_for_gone("id:find-query", long).unwrap();
    go(app, "Part 0", "text-cell-0");
    app.press("id:toggle-right").unwrap();
}

/// General's rows for Liquid Glass, with the project's window behind
/// Welcome: a column switched off is solid at once, and Welcome's part on
/// the same sheet with it, Restore Defaults puts it back on glass, and Glass
/// off takes the sheets, the line and the capsules' glass away.
fn glass_in_general(app: &mut Headless) {
    let long = Duration::from_secs(60);
    app.press("id:page-general").unwrap();
    app.wait_for_within("id:general-glass-left", long).unwrap();
    app.wait_for_within("id:general-glass-middle", long)
        .unwrap();
    let ground = |s: &nsh_testing::Screen, id: &str| {
        s.view_style(&format!("id:{id}"))
            .ok()
            .flatten()
            .and_then(|style| style.background_color)
    };
    // The window isn't the one in use now: its tint is laid on as a colour.
    // So is that of a capsule standing on it.
    for id in ["glass-left", "glass-middle", "device-capsule"] {
        let laid = ground(app.screen(), id).map(|c| c & 0xFF);
        assert!(laid.is_some_and(|a| a > 0x80 && a < 0xFF), "{id}: {laid:?}");
    }
    // Welcome's page stands on the middle column's sheet too, and is solid
    // with it; its sidebar, on the left one's, stays on glass.
    app.press("role:switch[Middle and right columns]").unwrap();
    app.wait_until("the middle is solid, Welcome's page too", long, |s| {
        ["glass-middle", "welcome-glass-middle"]
            .iter()
            .all(|id| ground(s, id) == Some(0xFFFFFFFF))
            && ground(s, "welcome-glass-left") != Some(0xFFFFFFFF)
    })
    .unwrap();
    app.press("id:general-glass-restore").unwrap();
    app.wait_until("the middle is glass again", long, |s| {
        ground(s, "glass-middle").is_some_and(|c| c & 0xFF < 0xFF)
    })
    .unwrap();
    app.screen()
        .layout("id:general-glass-floats")
        .unwrap()
        .expect("a slider for menus, buttons and cards");
    app.press("role:switch[Glass]").unwrap();
    app.wait_until("the capsule's own wash is back", long, |s| {
        ground(s, "device-capsule") == Some(0x0A0A0A0E)
    })
    .unwrap();
    for id in [
        "glass-left",
        "glass-middle",
        "welcome-glass-left",
        "welcome-glass-middle",
        "column-line",
    ] {
        app.wait_until(&format!("{id} goes with Glass"), long, |s| {
            s.layout(&format!("id:{id}"))
                .ok()
                .flatten()
                .is_none_or(|n| n.bounds.size.width.0 == 0.0)
        })
        .unwrap();
    }
}

#[test]
fn a_project_window_opens_in_flat_columns_with_icon_tabs() {
    let Some(exe) = support::sandhilld() else {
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
    std::fs::write(project.join("notebooks/02_long.ipynb"), long_notebook()).unwrap();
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
        // Glass is on as Sandhill comes, on a Mac with Liquid Glass.
        std::env::remove_var("SANDHILL_GLASS");
        std::env::set_var("SANDHILL_LIQUID", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();

    let config = support::app_config(1008.0, 655.0);
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);

    app.wait_for_within("id:welcome-sidebar", long).unwrap();
    app.on_open_dialog(vec![project.clone()]).unwrap();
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

    // The left column 260 points and the rest 3 : 2, edge to edge: 260, 726
    // and 484 (Juanjose, 2026-12-31, Q1728).
    let left = bounds(&app, "id:left-column");
    let right = bounds(&app, "id:right-column");
    assert_eq!(
        (left.origin.x.0, left.size.width.0),
        (0.0, 260.0),
        "{left:?}"
    );
    assert_eq!(
        (right.origin.x.0, right.size.width.0),
        (986.0, 484.0),
        "{right:?}"
    );
    assert_eq!(line_x(&app, "split-left"), 260.0);
    assert_eq!(line_x(&app, "split-right"), 986.0);
    title_follows_columns(&app);
    glass_follows_columns(&mut app);
    splitter_lines(&app);

    // The title bar's capsules stand 5 points clear of the panes' top line
    // (Juanjose, 2026-11-28: "leave some space between top capsule and
    // panes below"; 2026-11-29: "reduce the 8-point gap to 5").
    let capsule = bounds(&app, "id:device-capsule");
    let capsule_foot = capsule.origin.y.0 + capsule.size.height.0;
    // On Liquid Glass the columns reach up behind the title bar, and their
    // first rows stand where the panes' top line is elsewhere.
    assert!(left.origin.y.0 <= 1.0, "{left:?}");
    let line = bounds(&app, "id:left-tabs").origin.y.0 - 1.0;
    assert_eq!(line - capsule_foot, 5.0, "{capsule:?} {left:?}");
    // As much room above them as below (after stage 1: "move all elements
    // on title bar down to keep up/down pading same hight"), so the title
    // bar is 5 + 28 + 5 = 38.
    assert_eq!(capsule.origin.y.0, 5.0, "{capsule:?}");
    assert_eq!(line, 38.0, "{left:?}");
    // The capsules a fifth taller than a control, less 2 points
    // (2026-11-29: "Reduce the capsule height by 2px").
    assert_eq!(capsule.size.height.0, 28.0, "{capsule:?}");
    // The title bar's order (his design): the sidebar button after the
    // window's buttons; This Mac at the left column's end against the line
    // between the left and middle columns (2026-11-29), no divider; then
    // the project's capsule over the middle.
    let sidebar = bounds(&app, "id:toggle-left");
    let right_of = |b: Bounds<Points>| b.origin.x.0 + b.size.width.0;
    assert!(right_of(sidebar) < capsule.origin.x.0, "{sidebar:?}");
    mac_against_the_line(&app);
    // The device's name shows in full at this width.
    app.wait_for_within("id:device-capsule >> text:This Mac", long)
        .unwrap();
    // At the right, plain icon buttons: no Home (the ☰ menu has Welcome
    // in its place) and no capsule around the Console's and the right column's
    // (2026-11-29).
    assert!(!app.screen().matches("id:welcome").unwrap());
    assert!(!app.screen().matches("id:layout-capsule").unwrap());
    let buttons = lefts(
        &app,
        &["toggle-console", "toggle-right", "palette", "main-menu"],
    );
    assert!(buttons.windows(2).all(|w| w[0] < w[1]), "{buttons:?}");
    // 2 apart in a group, 10 between the groups.
    let gap = |a: &str, b: &str| {
        bounds(&app, &format!("id:{b}")).origin.x.0 - right_of(bounds(&app, &format!("id:{a}")))
    };
    assert_eq!(gap("toggle-console", "toggle-right"), 2.0);
    assert_eq!(gap("toggle-right", "palette"), 10.0);
    assert_eq!(gap("palette", "main-menu"), 2.0);
    let group = app
        .screen()
        .view_style("id:layout-buttons")
        .unwrap()
        .unwrap();
    assert_eq!(group.background_color, None, "{group:?}");
    assert!(!app.screen().matches("id:toggle-editor").unwrap());

    // The icon tabs, as Xcode's (2026-11-29: "use xcode's style of tabs in
    // left and right columns"): a row 34 high at the default size, one
    // track across each column inside its 6-point margins, the tabs
    // sharing it evenly, in the drawn order, the AI first on the right.
    // Kernels is no longer one: it is in the device menu.
    let row = bounds(&app, "id:left-tabs");
    assert_eq!(row.size.height.0, 34.0);
    assert_eq!(bounds(&app, "id:right-tabs").size.height.0, 34.0);
    assert!(!app.screen().matches("id:tab-kernels").unwrap());
    for (column, track_name, tabs) in [
        (
            left,
            "left-track",
            &["tab-files", "tab-variables", "tab-git", "tab-packages"][..],
        ),
        (
            right,
            "right-track",
            &["tab-ai", "tab-viewer", "tab-help"][..],
        ),
    ] {
        let track = bounds(&app, &format!("id:{track_name}"));
        // Inside the column's 6-point margins; no line at its edge takes a
        // point any more (2026-11-29).
        assert_eq!(track.origin.x.0, column.origin.x.0 + 6.0, "{track:?}");
        assert_eq!(track.size.width.0, column.size.width.0 - 12.0, "{track:?}");
        assert_eq!(track.size.height.0, 26.0, "{track:?}");
        let order = lefts(&app, tabs);
        assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
        // Even shares, each on whole points, but for the picked tab (the
        // first here), which names its pane after its icon and takes the
        // room that needs (Juanjose, 2026-12-20): the others show their
        // icons alone and share the rest evenly.
        let share = (track.size.width.0 - 4.0) / tabs.len() as f32;
        even_but_the_picked(&mut app, tabs, tabs[0], share);
        for id in tabs {
            let tab = bounds(&app, &format!("id:{id}"));
            assert_eq!(tab.size.height.0, 22.0, "{id} {tab:?}");
        }
        // The first tab 2 inside the track's start, the last 2 inside its
        // end.
        let first = bounds(&app, &format!("id:{}", tabs[0]));
        let last = bounds(&app, &format!("id:{}", tabs[tabs.len() - 1]));
        assert!((first.origin.x.0 - track.origin.x.0 - 2.0).abs() <= 0.5);
        assert!((right_of(track) - right_of(last) - 2.0).abs() <= 1.0);
    }
    // The picked tab's inner capsule is the picked tab's box.
    let pill = app
        .screen()
        .layout_nodes()
        .iter()
        .filter(|n| n.test_id.as_deref() == Some("tab-pill"))
        .map(|n| n.bounds)
        .find(|b| {
            b.origin.x.0 < left.size.width.0
                && b.origin.y.0 > row.origin.y.0
                && b.origin.y.0 < row.origin.y.0 + row.size.height.0
        })
        .expect("the left column's inner capsule");
    let files = bounds(&app, "id:tab-files");
    assert_eq!(
        (pill.origin.x.0, pill.size.width.0, pill.size.height.0),
        (files.origin.x.0, files.size.width.0, 22.0),
        "{pill:?} {files:?}"
    );

    // A window at its narrowest, 720 points, with both side columns: the
    // sides give way together and the left column is 154 points, too
    // narrow for This Mac's logo and dot beside the sidebar button, so the
    // capsule steps aside rather than be cut off; the projects stay after
    // the line.
    app.set_viewport(size(px(720.0), px(956.0))).unwrap();
    app.wait_until("the left column at 154", long, |s| {
        s.layout("id:left-column")
            .ok()
            .flatten()
            .is_some_and(|n| n.bounds.size.width.0 == 154.0)
    })
    .unwrap();
    app.wait_for_gone("id:device-capsule", long).unwrap();
    let narrow = bounds(&app, "id:left-column");
    no_divider(&app);
    // Too narrow for the picked tab's name: Files shows its icon alone,
    // the four sharing the track evenly, and still names its pane to the
    // screen reader.
    let track = bounds(&app, "id:left-track");
    let names = ["tab-files", "tab-variables", "tab-git", "tab-packages"];
    for id in names {
        assert_eq!(name_width(&app, id), 0.0, "{id}");
        let tab = bounds(&app, &format!("id:{id}"));
        let share = (track.size.width.0 - 4.0) / 4.0;
        assert!((tab.size.width.0 - share).abs() <= 1.0, "{id} {tab:?}");
    }
    assert!(app.screen().matches("id:tab-files").unwrap());
    assert!(app.screen().matches("label:Files").unwrap());
    // With the tab too narrow to name Files, the row of its tools does
    // (Juanjose, 2026-12-20).
    assert!(row_name_width(&app) > 0.0, "the row names Files");
    assert_eq!(
        bounds(&app, "id:title-projects").origin.x.0,
        right_of(narrow)
    );
    // Wide again, it comes back with its name.
    app.set_viewport(size(px(1470.0), px(956.0))).unwrap();
    app.wait_for_within("id:device-capsule >> text:This Mac", long)
        .unwrap();
    assert_eq!(bounds(&app, "id:left-column").size.width.0, 260.0);
    mac_against_the_line(&app);

    // One pane shows at a time in each column: Files and the AI at first.
    app.wait_for_within("id:agents-pane", long).unwrap();
    app.press("id:tab-variables").unwrap();
    app.wait_for_within("text:No kernel running", long).unwrap();
    app.wait_for_gone("text:README.md", long).unwrap();
    // The name goes with the pick: Variables names its pane, Files is an
    // icon again, and the plate spans Variables.
    let left_tabs = ["tab-files", "tab-variables", "tab-git", "tab-packages"];
    let track = bounds(&app, "id:left-track");
    let share = (track.size.width.0 - 4.0) / 4.0;
    even_but_the_picked(&mut app, &left_tabs, "tab-variables", share);
    app.press("id:tab-help").unwrap();
    app.wait_for_gone("id:agents-pane", long).unwrap();
    let track = bounds(&app, "id:right-track");
    let share = (track.size.width.0 - 4.0) / 3.0;
    even_but_the_picked(
        &mut app,
        &["tab-ai", "tab-viewer", "tab-help"],
        "tab-help",
        share,
    );
    app.press("id:tab-ai").unwrap();
    app.wait_for_within("id:agents-pane", long).unwrap();
    app.press("id:tab-files").unwrap();
    app.wait_for_within("text:README.md", long).unwrap();
    // Files keeps its tools in the row under the icon tabs, at its right
    // as before; the row doesn't repeat the name its tab shows (Juanjose,
    // 2026-12-20), but still names the pane to the screen reader.
    app.wait_for_within("id:pane-head >> id:new-item", long)
        .unwrap();
    assert!(name_width(&app, "tab-files") > 0.0);
    assert_eq!(row_name_width(&app), 0.0, "the row repeats Files");
    let row = bounds(&app, "id:pane-head");
    assert_eq!(row.size.height.0, 30.0, "{row:?}");
    let refresh = bounds(&app, "id:pane-head >> id:refresh-files");
    assert!(
        right_of(row) - right_of(refresh) <= 8.0,
        "{row:?} {refresh:?}"
    );
    assert!(app.screen().matches("role:toolbar[Files]").unwrap());
    app.press("id:tab-help").unwrap();
    app.wait_for_gone("id:agents-pane", long).unwrap();
    app.press("id:tab-ai").unwrap();
    app.wait_for_within("id:agents-pane", long).unwrap();

    // The sidebar button hides the left column; the editor takes its room,
    // and the right column keeps its width.
    app.press("id:toggle-left").unwrap();
    app.wait_for_gone("id:left-tabs", long).unwrap();
    assert_eq!(line_x(&app, "split-right"), 986.0);
    assert_eq!(bounds(&app, "id:right-column").size.width.0, 484.0);
    title_follows_columns(&app);
    glass_follows_columns(&mut app);
    device_hidden_with_the_left_column(&mut app);
    app.press("id:toggle-left").unwrap();
    app.wait_for_within("id:left-tabs", long).unwrap();
    assert_eq!(bounds(&app, "id:left-column").size.width.0, 260.0);
    mac_against_the_line(&app);

    // Dragged narrower than its narrowest, the left column stops there.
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
    glass_follows_columns(&mut app);
    // This Mac follows the line. Its name is left out there, its logo and
    // dot staying against the line.
    mac_against_the_line(&app);
    app.wait_for_gone("id:device-name", long).unwrap();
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
    assert_eq!(line_x(&app, "split-right"), 986.0);
    device_hidden_with_the_left_column(&mut app);
    app.press("id:toggle-left").unwrap();
    app.wait_for_within("id:left-tabs", long).unwrap();
    assert_eq!(
        bounds(&app, "id:left-column").size.width.0,
        sandhill::layout::LEFT_MIN
    );
    mac_against_the_line(&app);
    // The right column too: past half its narrowest it hides, and comes
    // back as wide as it was.
    app.drag(
        "label:Right panes' width",
        point(px(400.0), px(0.0)),
        nsh_testing::DragOptions::default(),
    )
    .unwrap();
    app.wait_for_gone("id:right-tabs", long).unwrap();
    app.press("id:toggle-right").unwrap();
    app.wait_for_within("id:right-tabs", long).unwrap();
    assert_eq!(bounds(&app, "id:right-column").size.width.0, 484.0);
    // The capsule's Console button hides the Console, Terminal and Jobs,
    // and brings them back.
    app.press("id:toggle-console").unwrap();
    app.wait_for_gone("id:console-head", long).unwrap();
    app.press("id:toggle-console").unwrap();
    app.wait_for_within("id:console-head", long).unwrap();

    // The editor's jump bar (question 325): as high as the icon tabs and in
    // line with them; Run, the kernel and Save, then file history, the
    // outline and wrap, while there is room.
    app.press("text:scripts").unwrap();
    app.wait_for_within("text:02_markers.R", long).unwrap();
    app.press("text:02_markers.R").unwrap();
    app.wait_for_within("id:file-tab-scripts/02_markers.R", long)
        .unwrap();
    app.wait_for_within("id:jump-bar >> id:run-line", long)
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
    assert_eq!(file_tab.size.height.0, 28.0, "{file_tab:?}");
    // No path (Juanjose after stage 2: "do not show file path.") and no
    // name: the title bar's tab names the file (Juanjose, 2026-11-29: "do
    // not show the file names in the left corner of the editor.").
    assert!(!app.screen().matches("id:jump-bar >> text:scripts").unwrap());
    assert!(
        !app.screen()
            .matches("id:jump-bar >> text:02_markers.R")
            .unwrap()
    );
    assert!(!app.screen().matches("id:jump-file").unwrap());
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
    // The outline button opens the outline, under the bar's start, and
    // closes it again.
    app.press("id:outline-button").unwrap();
    app.wait_for_within("id:outline-popup", long).unwrap();
    let popup = bounds(&app, "id:outline-popup");
    let jump = bounds(&app, "id:jump-bar");
    assert!(
        popup.origin.x.0 - jump.origin.x.0 < 20.0,
        "{popup:?} {jump:?}"
    );
    app.press_key("escape").unwrap();
    app.press("id:outline-button").unwrap();
    app.wait_for_gone("id:outline-popup", long).unwrap();

    // Short of room (the middle about 460 points) the bar folds: history,
    // the outline and wrap under ⋯. Save keeps its word there now that the
    // bar names no file (it showed as its icon while the name took room).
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
    // Everything fits a while longer beside a kernel with a shorter name
    // than "Choose a kernel" ("R 4.6.2 · Ark"), where the Mac has one.
    for _ in 0..5 {
        app.wait(Duration::from_millis(200)).unwrap();
        if !app.screen().matches("id:jump-history").unwrap() {
            break;
        }
        app.drag(
            "label:Left panes' width",
            point(px(20.0), px(0.0)),
            nsh_testing::DragOptions::default(),
        )
        .unwrap();
    }
    app.wait_for_gone("id:jump-history", long).unwrap();
    app.wait_for_within("id:save >> text:Save", long).unwrap();
    // A notebook's bar: Run All and its kernel, no name or folder.
    app.press("text:notebooks").unwrap();
    app.wait_for_within("text:01_pbmc3k.ipynb", long).unwrap();
    app.press("text:01_pbmc3k.ipynb").unwrap();
    app.wait_for_within("id:run-all >> text:Run All", long)
        .unwrap();
    assert!(
        !app.screen()
            .matches("id:jump-bar >> text:01_pbmc3k.ipynb")
            .unwrap()
    );
    assert!(
        !app.screen()
            .matches("id:jump-bar >> text:notebooks")
            .unwrap()
    );

    // A double-click on a pane's top row fills the window below the title
    // bar with the pane; again, and the others come back (Juanjose after
    // stage 2, question 363). Presses on one view count as one double
    // click within half a second, so pairs are set apart; the second of a
    // pair says that it is one, however long the first took on a slow Mac.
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
    support::second_click(&mut app, "id:left-tabs");
    app.wait_until(
        "the left column fills the window",
        long,
        width_is("left-column", 1470.0),
    )
    .unwrap();
    app.wait_for_gone("id:jump-bar", long).unwrap();
    app.wait_for_gone("id:right-tabs", long).unwrap();
    title_follows_columns(&app);
    glass_follows_columns(&mut app);
    // No line while the left column fills the window: This Mac stays where
    // the line comes back.
    let capsule = bounds(&app, "id:device-capsule");
    assert_eq!(
        capsule.origin.x.0 + capsule.size.width.0,
        left_before - 6.0,
        "{capsule:?}"
    );
    no_divider(&app);
    apart();
    app.press_at("id:left-tabs", spot).unwrap();
    support::second_click(&mut app, "id:left-tabs");
    app.wait_for_within("id:right-tabs", long).unwrap();
    assert_eq!(bounds(&app, "id:left-column").size.width.0, left_before);
    mac_against_the_line(&app);
    // An icon tab pressed twice is picked and fills the window; Escape
    // brings the others back.
    app.press("id:tab-viewer").unwrap();
    support::second_click(&mut app, "id:tab-viewer");
    app.wait_until(
        "the Viewer fills the window",
        long,
        width_is("right-column", 1470.0),
    )
    .unwrap();
    title_follows_columns(&app);
    glass_follows_columns(&mut app);
    // The left column is off screen: the device capsule with it.
    device_hidden_with_the_left_column(&mut app);
    app.press_key("escape").unwrap();
    app.wait_for_within("id:left-tabs", long).unwrap();
    assert_eq!(bounds(&app, "id:right-column").size.width.0, 484.0);
    mac_against_the_line(&app);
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
    support::second_click(&mut app, "id:jump-bar");
    app.wait_until(
        "the editor fills the window",
        long,
        width_is("jump-bar", 1470.0),
    )
    .unwrap();
    app.wait_for_gone("id:console-head", long).unwrap();
    title_follows_columns(&app);
    glass_follows_columns(&mut app);
    device_hidden_with_the_left_column(&mut app);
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
    support::second_click(&mut app, "id:console-head");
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
    app.wait_for_within("id:jump-bar >> id:run-line", long)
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

    // The window opened with the Console minimized (Juanjose, 2026-11-29):
    // the line over it, its 30-point tab bar and one 20-point input line
    // with 7 above and below. Its fold button opens it and minimizes it
    // again, kept with the project's panes.
    let console_is = |h: f32| {
        move |s: &nsh_testing::Screen| {
            s.layout("id:console-panel")
                .ok()
                .flatten()
                .is_some_and(|n| (n.bounds.size.height.0 - h).abs() < 0.5)
        }
    };
    app.wait_until("the Console minimized", long, console_is(65.0))
        .unwrap();
    app.press("id:console-fold").unwrap();
    app.wait_until("the Console open", long, |s| {
        s.layout("id:console-panel")
            .ok()
            .flatten()
            .is_some_and(|n| n.bounds.size.height.0 > 200.0)
    })
    .unwrap();
    splitter_lines(&app);
    app.press("id:console-fold").unwrap();
    app.wait_until("the Console minimized", long, console_is(65.0))
        .unwrap();

    // The panes are saved for the project with their version and one tab
    // per side column.
    app.wait_until("the panes saved", long, |_| {
        std::fs::read_to_string(home.join(".sandhill/app/gpui.json")).is_ok_and(|t| {
            t.contains("\"leftTab\":\"files\"")
                && t.contains("\"version\":4")
                && t.contains("\"middle\":\"top\"")
        })
    })
    .unwrap();

    // The ☰ menu's device row (Juanjose, 2026-11-29): the device's name
    // and logo, opening the same device menu, under the ☰ button, shown
    // always; the menu wide enough for a kernel's Shut down question.
    app.press("id:main-menu").unwrap();
    app.wait_for_within("id:mm-device >> text:This Mac", long)
        .unwrap();
    let welcome_row = bounds(&app, "id:mm-welcome");
    assert!(bounds(&app, "id:mm-device").origin.y.0 > welcome_row.origin.y.0);
    app.press("id:mm-device").unwrap();
    app.wait_for_gone("id:main-menu-list", long).unwrap();
    app.wait_for_within("id:device-menu", long).unwrap();
    let device_menu = bounds(&app, "id:device-menu");
    let button = bounds(&app, "id:main-menu");
    let right_of = |b: Bounds<Points>| b.origin.x.0 + b.size.width.0;
    assert!(
        device_menu.origin.y.0 >= button.origin.y.0 + button.size.height.0,
        "{device_menu:?} {button:?}"
    );
    assert!(
        (right_of(device_menu) - right_of(button)).abs() <= 1.0,
        "{device_menu:?} {button:?}"
    );
    assert_eq!(device_menu.size.width.0, 420.0);
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:device-menu", long).unwrap();
    // With the left column hidden This Mac hides; the row still opens it.
    app.press("id:toggle-left").unwrap();
    app.wait_for_gone("id:device-capsule", long).unwrap();
    app.press("id:main-menu").unwrap();
    app.wait_for_within("id:mm-device", long).unwrap();
    app.press("id:mm-device").unwrap();
    app.wait_for_within("id:device-menu", long).unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:device-menu", long).unwrap();
    app.press("id:toggle-left").unwrap();
    app.wait_for_within("id:device-capsule", long).unwrap();

    nothing_behind_the_strip(&mut app, "on Liquid Glass");

    // The ☰ menu's Welcome, with the house, brings Welcome up, as the
    // title bar's house button did (stage 4 of
    // `docs/design/done/welcome-back-plan.md`).
    app.press("id:main-menu").unwrap();
    app.wait_for_within("id:main-menu-list", long).unwrap();
    let open = bounds(&app, "id:mm-open");
    let welcome = bounds(&app, "id:mm-welcome");
    assert!(welcome.origin.y.0 > open.origin.y.0, "after Open project…");
    app.wait_for_within("id:mm-welcome >> text:Welcome", long)
        .unwrap();
    app.press("id:mm-welcome").unwrap();
    app.wait_for_gone("id:main-menu-list", long).unwrap();
    app.wait_for_within("id:welcome-sidebar", long).unwrap();
    let welcome = app
        .window_state("welcome")
        .unwrap()
        .expect("Welcome is open");
    assert!(welcome.visible, "{welcome:?}");
    glass_in_general(&mut app);
    nothing_behind_the_strip(&mut app, "with Glass off");

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
