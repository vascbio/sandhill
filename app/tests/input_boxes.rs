//! The AI pane's message box and the Console's input, as drawn
//! (`docs/design/ui/look-refresh/plan-page.html`), at the largest
//! Interface size: the empty box is compact with the hint under its
//! placeholder, the boxes' top edges draw nothing, and the Console's empty
//! state paints nothing behind its words. Against a fresh home, an isolated
//! daemon and a Codex stand-in; it never contacts a provider.

#![cfg(target_os = "macos")]

use std::{process::Stdio, time::Duration};

use nsh_core::{
    NodeId, PasteEvent,
    geometry::{Bounds, Points, point, px},
};
use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

fn bounds(app: &Headless, selector: &str) -> Bounds<Points> {
    app.screen()
        .layout(selector)
        .unwrap()
        .unwrap_or_else(|| panic!("{selector} is not on screen"))
        .bounds
}

/// The views inside `selector` that paint something (a background seen
/// with any opacity, in a view not hidden), but those in or under a view
/// with a test id in `except`.
fn painted_inside(
    app: &Headless,
    selector: &str,
    except: &[&str],
) -> Vec<(NodeId, Option<String>)> {
    let screen = app.screen();
    let top = screen.id(selector).unwrap();
    let nodes = screen.layout_nodes();
    let inside = |mut id: NodeId| loop {
        if id == top {
            return true;
        }
        match nodes.iter().find(|n| n.id == id) {
            Some(n) if n.test_id.as_deref().is_some_and(|t| except.contains(&t)) => {
                return false;
            }
            Some(n) => id = n.parent,
            None => return false,
        }
    };
    nodes
        .iter()
        .filter(|n| n.id != top && !n.hidden && inside(n.id))
        .filter(|n| {
            screen
                .view_style(&format!("view:{}", n.id))
                .ok()
                .flatten()
                .is_some_and(|s| s.background_color.is_some() && s.effective_opacity > 0.0)
        })
        .map(|n| (n.id, n.test_id.as_deref().map(str::to_owned)))
        .collect()
}

#[test]
fn the_boxes_are_compact_and_their_edges_draw_nothing() {
    let (Some(exe), Some(python)) = (support::sandhilld(), common::python()) else {
        return;
    };
    let temp = common::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let home = root.join("home");
    let project = root.join("project");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let bin = root.join("bin");
    let codex = bin.join("codex");
    for folder in [&home, &project, &bin] {
        std::fs::create_dir_all(folder).unwrap();
    }
    support::fake_codex(&codex, &python);
    let search = std::env::join_paths([bin.clone()].into_iter().chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
    .unwrap();
    std::fs::write(project.join("analysis.R"), "x <- 1\n").unwrap();
    std::fs::write(
        project.join("long.py"),
        format!("values = [{}]\nprint(values)\n", "1234, ".repeat(60)),
    )
    .unwrap();
    std::fs::write(
        project.join("cells.ipynb"),
        serde_json::json!({
            "cells": [{"cell_type": "code", "id": "one", "metadata": {}, "execution_count": null,
                       "source": "x = 1", "outputs": []}],
            "metadata": {"kernelspec": {"name": "python3", "language": "python"}},
            "nbformat": 4, "nbformat_minor": 5
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        project.join("notes.qmd"),
        "# Notes\n\n```{r}\ny <- 2\n```\n",
    )
    .unwrap();
    let log = std::fs::File::create(root.join("daemon.log")).unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("PATH", search)
            .env("CODEX_HOME", home.join("codex"))
            .env_remove("OPENAI_API_KEY")
            .envs(common::daemon_env(temp.path(), false))
            .stdin(Stdio::null())
            .stderr(log),
        &socket,
    );
    // This is the only test in its process.
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&temp, &exe, &state, false);
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "dark");
    }
    let app_dir = home.join(sandhill_proto::APP_PATH);
    std::fs::create_dir_all(&app_dir).unwrap();
    std::fs::write(
        app_dir.join("gpui.json"),
        r#"{"fonts":{"interfaceSize":18,"codeSize":18}}"#,
    )
    .unwrap();
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();

    let config = support::app_config(1650.0, 1200.0);
    // Tall enough for the panes' least heights at Interface size 18.
    let mut app = Headless::start(config).unwrap();
    let wait = Duration::from_secs(45);
    app.wait_for_within("id:welcome-sidebar", wait).unwrap();
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", wait).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_within("id:agent-box-hint", wait).unwrap();

    let near = |a: f32, b: f32| (a - b).abs() <= 1.0;

    // The window opens with the Console minimized (Juanjose, 2026-11-29):
    // its tab bar and one input line of code at size 18 (26 points), with
    // 7 above and below it, under the line over the Console. Its fold
    // button opens it for the checks below.
    app.wait_for_within("id:console-input", wait).unwrap();
    let panel = bounds(&app, "id:console-panel");
    let head = bounds(&app, "id:console-head");
    assert!(
        near(
            panel.size.height.0,
            1.0 + head.size.height.0 + 7.0 + 26.0 + 7.0
        ),
        "{panel:?} {head:?}"
    );
    assert!(!app.screen().matches("id:console-empty").unwrap());
    app.press("id:console-fold").unwrap();
    app.wait_for_within("id:console-empty", wait).unwrap();

    // Interface text is spaced 1.35 (the Text design), in a pane and in a
    // tooltip, which floats over the window.
    let spacing = |app: &Headless, selector: &str| {
        let style = app.screen().span_style(selector).unwrap();
        (
            style.line_height_multiple,
            style.line_height.0,
            style.font_size.0,
        )
    };
    // At Interface size 18: a tab's label 17 on 23-point lines (the
    // Console's text tabs; the side columns' tabs are icons), a tooltip's
    // small text 16 on 22.
    let tab = spacing(&app, "id:tab-console >> text:Console");
    assert_eq!(tab.0, 1.35, "{tab:?}");
    assert!(near(tab.1, 17.0 * 1.35) && tab.2 == 17.0, "{tab:?}");
    app.hover("id:console-fold").unwrap();
    app.wait_for_within("text:Fold the Console", wait).unwrap();
    let tip = spacing(&app, "text:Fold the Console");
    assert_eq!(tip.0, 1.35, "{tip:?}");
    assert!(near(tip.1, 16.0 * 1.35) && tip.2 == 16.0, "{tip:?}");
    // The message box's text is the reading size, spaced as interface
    // text (the design's message box: 14 on 19 at the default size).
    let composer = spacing(&app, "id:agent-composer >> text:/Ask Codex/");
    assert!(composer.0 == 1.35 && composer.2 == 18.0, "{composer:?}");

    // Menus float on one surface (the shared rules): white in light, as the
    // headless driver draws (`#1C1C1C` in dark); the main menu and the
    // device menu alike (they were the panel's grey).
    app.press("id:main-menu").unwrap();
    app.wait_for_within("id:main-menu-list", wait).unwrap();
    let surface = |app: &Headless, selector: &str| {
        app.screen()
            .view_style(selector)
            .unwrap()
            .and_then(|s| s.background_color)
    };
    assert_eq!(surface(&app, "id:main-menu-list"), Some(0xFFFFFFFF));
    app.press("id:mm-middle").unwrap();
    app.wait_for_gone("id:main-menu-list", wait).unwrap();
    app.press("id:main-menu").unwrap();
    app.press("id:mm-middle").unwrap();
    app.wait_for_gone("id:main-menu-list", wait).unwrap();
    app.press("id:device-capsule").unwrap();
    app.wait_for_within("id:device-menu", wait).unwrap();
    assert_eq!(surface(&app, "id:device-menu"), Some(0xFFFFFFFF));
    app.press("id:device-capsule").unwrap();
    app.wait_for_gone("id:device-menu", wait).unwrap();

    // KokonutUI's card in its tray (Juanjose, 2026-12-18, Q1468; Studio
    // choice C's 16-point corners and 12 points before): the card's corners
    // the tray's 22 less its 4 of room, 14 points above the text and 16
    // beside it, and the hint on the tray's line over the card.
    let style = app.screen().view_style("id:agent-box").unwrap().unwrap();
    assert_eq!(style.corner_radii, [px(18.0); 4]);
    let tray = app
        .screen()
        .view_style("id:agent-box-tray")
        .unwrap()
        .unwrap();
    assert_eq!(tray.corner_radii, [px(22.0); 4]);
    let (text, composer, hint, card) = (
        bounds(&app, "id:agent-box-text"),
        bounds(&app, "id:agent-composer"),
        bounds(&app, "id:agent-box-hint"),
        bounds(&app, "id:agent-box"),
    );
    assert!(
        near(composer.origin.y.0, text.origin.y.0 + 14.0)
            && near(composer.origin.x.0, text.origin.x.0 + 16.0),
        "{composer:?} {text:?}"
    );
    assert!(
        hint.origin.y.0 + hint.size.height.0 <= card.origin.y.0,
        "{hint:?} over {card:?}"
    );
    // Compact: no taller than its contents (at least 44 points).
    assert!(
        near(
            text.size.height.0,
            (composer.origin.y.0 + composer.size.height.0 - text.origin.y.0).max(44.0)
        ),
        "{text:?} {composer:?}"
    );
    // Two lines grow it by their own height, and a long message stops at
    // the box's most.
    // (Pasted: a typed Return would send.)
    app.paste("id:agent-composer", &PasteEvent::new("one\ntwo"))
        .unwrap();
    app.wait_for_gone("id:agent-box-hint", wait).unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    let two = bounds(&app, "id:agent-box-text");
    assert!(
        two.size.height.0 >= 14.0 + 2.0 * composer.size.height.0 - 1.0,
        "{two:?} {composer:?}"
    );
    app.paste("id:agent-composer", &PasteEvent::new("\nmore".repeat(20)))
        .unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let long = bounds(&app, "id:agent-box-text");
    assert!(long.size.height.0 <= 196.5, "{long:?}");
    assert!(
        bounds(&app, "id:agent-model").origin.y.0 >= long.origin.y.0 + long.size.height.0,
        "the pills stay under the text"
    );
    app.press_key("mod+a").unwrap();
    app.press_key("backspace").unwrap();
    app.wait_for_within("id:agent-box-hint", wait).unwrap();

    // The message box's top edge draws nothing, at rest, under the pointer
    // and after a drag (Juanjose saw a coloured bar there stay lit). The
    // Console has no box to drag since its prompt follows the output
    // (Juanjose, 2026-12-03).
    assert!(!app.screen().matches("id:console-input-grip").unwrap());
    let grip = "id:agent-box-grip";
    assert_eq!(painted_inside(&app, grip, &[]), [], "at rest");
    app.hover(grip).unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    assert_eq!(painted_inside(&app, grip, &[]), [], "hovered");
    app.drag(grip, point(px(0.0), px(-30.0)), Default::default())
        .unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    assert_eq!(painted_inside(&app, grip, &[]), [], "dragged");
    // Back down to its least.
    app.drag(grip, point(px(0.0), px(60.0)), Default::default())
        .unwrap();

    // The empty Console paints nothing behind its words but its buttons.
    app.wait_for_within("id:console-empty >> id:choose-kernel", wait)
        .unwrap();
    assert_eq!(
        painted_inside(
            &app,
            "id:console-empty",
            &["choose-kernel", "start-offered-kernel"]
        ),
        []
    );

    // With no kernel the empty state shows alone: a prompt there could run
    // nothing.
    assert!(!app.screen().matches("id:console-input").unwrap());

    // The Console's prompt (Juanjose, 2026-12-03: "use the regular console
    // input style instead of a input box."), here minimized, where it shows
    // without a kernel: no box, nothing painted around it, its line 7
    // points under the tab bar's and 7 over the pane's foot; `>` at the
    // pane's 12 points, in the code font at its size (18 here), bold and
    // green (his note: “Use green bold ">"”; Light's, as the headless
    // driver draws, as the menus above); the code right
    // after `> `, and a text field's caret, one em tall in the middle of
    // the line.
    app.press("id:console-fold").unwrap();
    app.wait_for_within("id:console-input", wait).unwrap();
    assert_eq!(
        painted_inside(&app, "id:console-input-box", &["console-input"]),
        []
    );
    let pane = bounds(&app, "id:console-panel");
    let head = bounds(&app, "id:console-head");
    app.type_text("id:agent-composer", "").unwrap();
    app.wait_for_within("id:rich-editor-caret", wait).unwrap();
    let box_caret = bounds(&app, "id:rich-editor-caret");
    app.type_text("id:console-input", "").unwrap();
    app.wait_for_within("id:console-input >> id:editor-caret", wait)
        .unwrap();
    let (frame, input, caret, mark) = (
        bounds(&app, "id:console-input-box"),
        bounds(&app, "id:console-input"),
        bounds(&app, "id:console-input >> id:editor-caret"),
        bounds(&app, "id:console-input-box >> id:console-prompt-mark"),
    );
    // A code line is 1.43 times the code size (18 here): 26 points.
    let line = (18.0f32 * 1.43).round();
    assert!(near(input.size.height.0, line), "{input:?}");
    assert!(
        near(input.origin.y.0, head.origin.y.0 + head.size.height.0 + 7.0)
            && near(
                frame.origin.y.0 + frame.size.height.0,
                input.origin.y.0 + line + 7.0
            )
            && near(
                frame.origin.y.0 + frame.size.height.0,
                pane.origin.y.0 + pane.size.height.0
            ),
        "{frame:?} {input:?} {head:?} {pane:?}"
    );
    let style = app
        .screen()
        .span_style("id:console-input-box >> id:console-prompt-mark >> text:/^>/")
        .unwrap();
    assert_eq!(style.font_weight, 700, "{style:?}");
    assert_eq!(style.font_size, px(18.0), "{style:?}");
    let green = style.color.0 >> 8;
    let channel = |c: u32, shift: u32| ((c >> shift) & 0xff) as i32;
    for shift in [16, 8, 0] {
        assert!(
            (channel(green, shift) - channel(0x15803D, shift)).abs() <= 2,
            "{:08x}",
            style.color.0
        );
    }
    assert!(near(mark.origin.x.0, pane.origin.x.0 + 12.0), "{mark:?}");
    // `> ` is two of the code font's characters wide.
    assert!(mark.size.width.0 > 1.5 * 18.0 * 0.5, "{mark:?}");
    assert!(near(input.origin.x.0, mark.origin.x.0 + mark.size.width.0));
    assert!(near(caret.size.height.0, 18.0), "{caret:?}");
    // As wide as the message box's (1.5 points on whole device pixels).
    assert_eq!(
        caret.size.width, box_caret.size.width,
        "{caret:?} {box_caret:?}"
    );
    assert!(
        near(
            caret.origin.y.0 + caret.size.height.0 / 2.0,
            input.origin.y.0 + line / 2.0
        ),
        "{caret:?} {input:?}"
    );
    assert!(
        near(
            caret.origin.x.0 + caret.size.width.0 / 2.0,
            mark.origin.x.0 + mark.size.width.0
        ),
        "{caret:?} {mark:?}"
    );
    // One caret wherever code is typed (Juanjose, 2026-11-26): a script with
    // long lines, a notebook cell and a Quarto page (2026-12-04) have the
    // Console's thin caret, one em tall in the middle of its line: the code
    // size, 18 here; on a page's heading, which is larger (Q601 B), its own
    // (26), and the code size again in the chunk under it.
    for (file, editor, em) in [
        ("long.py", "id:document", 18.0),
        ("cells.ipynb", "id:cell-0", 18.0),
        ("notes.qmd", "id:quarto-page", 26.0),
    ] {
        app.press(&format!("text:{file}")).unwrap();
        app.wait_for_within(editor, wait).unwrap();
        app.type_text(editor, "").unwrap();
        let at = format!("{editor} >> id:editor-caret");
        app.wait_for_within(&at, wait).unwrap();
        let caret = bounds(&app, &at);
        assert!(near(caret.size.height.0, em), "{file}: {caret:?}");
        assert_eq!(caret.size.width, box_caret.size.width, "{file}: {caret:?}");
    }
    let page = "id:quarto-page";
    app.press(&format!("{page} >> text:y <- 2")).unwrap();
    let tall = |app: &Headless| {
        let caret = bounds(app, &format!("{page} >> id:editor-caret"));
        caret.size.height.0
    };
    let end = std::time::Instant::now() + wait;
    while !near(tall(&app), 18.0) {
        let now = tall(&app);
        assert!(std::time::Instant::now() < end, "in the chunk: {now}");
        app.wait(Duration::from_millis(50)).unwrap();
    }
    app.type_text("id:console-input", "").unwrap();
    // Two lines, minimized: still one line high, the caret's in view, and
    // the panel keeps its height (the draft grows with its lines when the
    // panel is open; `headless.rs`).
    app.paste(
        "id:console-input",
        &PasteEvent::new("first_line <- 1\nsecond_line <- 2"),
    )
    .unwrap();
    app.wait_for_within("id:console-input >> text:second_line <- 2", wait)
        .unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let (input, second) = (
        bounds(&app, "id:console-input"),
        bounds(&app, "id:console-input >> text:second_line <- 2"),
    );
    assert!(near(input.size.height.0, line), "{input:?}");
    assert!(
        near(second.origin.y.0, input.origin.y.0),
        "{second:?} {input:?}"
    );
    assert_eq!(bounds(&app, "id:console-panel"), pane);

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
