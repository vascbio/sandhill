//! A web page under a notebook cell in Dark (Juanjose, 2026-12-21, "Do
//! it", after the Viewer's), on nsh's headless driver with a home and a
//! daemon of the test's own: a notebook opened from the file tree, its
//! two cells' saved outputs web pages (HTML that runs a script, as an
//! htmlwidget's does), one that sets no background and one that sets its
//! own. No kernel runs: the outputs are as the notebook saved them.
//!
//! - In Dark each page has white under it, a browser's canvas: one that
//!   sets no background reads (its black text disappeared on the dark
//!   middle column).
//! - The page with its own background has the same white under it, which
//!   that background paints over, so it shows as it did. WebKit paints the
//!   page and the headless driver runs no WebKit: what the page draws over
//!   the white is in the before and after pictures
//!   (`docs/design/ui/cell-white-page/`), not here.
//! - Switched to Light, nothing is under either page: the column shows
//!   through, as before; switched back to Dark, white again.
//!
//! Then, with a third page that the daemon serves as a file, as R's viewer
//! has it: once a link in a page was followed there is a way back, which
//! makes the page anew (Juanjose, 2026-12-25). What WebKit says when it goes
//! somewhere is said by hand.
//!
//! Skips (with a message) when sandhilld isn't built.

use std::process::Stdio;
use std::time::Duration;

use nsh_core::platform::ColorScheme;
use nsh_core::{EventKind, EventPayload, PayloadValue};
use nsh_testing::Headless;

use crate::{common, support};

/// The page under the cell whose notebook id is `cell`.
fn page(cell: &str) -> String {
    format!("id:outputs-{cell} >> id:page")
}

/// Sets the appearance the headless driver draws in, as the Mac's own
/// setting does (it draws Light otherwise, whatever Sandhill asks).
fn appearance(app: &mut Headless, scheme: ColorScheme) {
    let step = if scheme == ColorScheme::Dark {
        "setColorScheme(dark)"
    } else {
        "setColorScheme(light)"
    };
    app.set_environment(step, |env| env.color_scheme = scheme)
        .unwrap();
}

/// What is under a cell's page, `0xRRGGBBAA`, as the screen shows it now.
fn backing(app: &Headless, cell: &str) -> Option<u32> {
    app.screen()
        .view_style(&page(cell))
        .unwrap()
        .unwrap_or_else(|| panic!("no page under {cell}"))
        .background_color
}

/// Waits until what is under both cells' pages is as `done` wants, `wait`
/// at most.
fn until(app: &mut Headless, what: &str, wait: Duration, done: impl Fn(Option<u32>) -> bool) {
    let start = std::time::Instant::now();
    loop {
        let now = ["plain", "styled"].map(|cell| backing(app, cell));
        if now.iter().all(|c| done(*c)) {
            return;
        }
        assert!(start.elapsed() < wait, "{what}: {now:08X?}");
        app.wait(Duration::from_millis(100)).unwrap();
    }
}

/// A notebook's code cell with one saved output, the web page `html`.
fn cell_with_page(id: &str, html: &str) -> serde_json::Value {
    cell_with(
        id,
        serde_json::json!({"text/html": html, "text/plain": "<widget>"}),
    )
}

fn cell_with(id: &str, data: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "cell_type": "code", "id": id, "metadata": {}, "execution_count": 1,
        "source": format!("{id}_widget()"),
        "outputs": [{"output_type": "display_data", "metadata": {}, "data": data}]
    })
}

/// The page under `cell` says what WebKit does when it goes to `address`.
fn goes(app: &mut Headless, cell: &str, event: EventKind, address: &str) {
    let view = app.screen().id(&page(cell)).unwrap();
    let said = vec![("url", PayloadValue::Str(address.into()))];
    let control = app.engine().control();
    control.dispatch_event(view, event, EventPayload::Map(said));
    app.wait(Duration::from_millis(300)).unwrap();
}

#[test]
fn a_cells_page_has_white_under_it_in_dark_only() {
    let Some(exe) = support::sandhilld() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let home = root.join("home");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let project = root.join("airway");
    for folder in [&home, &project] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let table = project.join("table.html");
    std::fs::write(&table, "<html><body>DUSP1 2.94</body></html>").unwrap();
    let notebook = serde_json::json!({
        "nbformat": 4, "nbformat_minor": 5,
        "metadata": {"kernelspec": {"name": "python3", "language": "python", "display_name": "Python 3"}},
        "cells": [
            cell_with_page(
                "plain",
                "<script>/* a widget */</script>\
                 <h3>GSE52778: airway smooth muscle, dexamethasone</h3>\
                 <table><tr><th>Run</th><th>Treatment</th></tr>\
                 <tr><td>SRR1039508</td><td>untreated</td></tr>\
                 <tr><td>SRR1039509</td><td>dexamethasone</td></tr></table>",
            ),
            cell_with_page(
                "styled",
                "<script>/* a widget */</script>\
                 <style>body{background:#14213d;color:#e5e5e5}</style>\
                 <h3>GSE52778: changed genes</h3><p>DUSP1 2.94</p>",
            ),
            cell_with(
                "served",
                serde_json::json!({
                    "application/vnd.sandhill.page+json": {"path": table, "title": "DUSP1"},
                    "text/plain": "<widget>"
                }),
            ),
        ]
    });
    std::fs::write(project.join("pages.ipynb"), notebook.to_string()).unwrap();
    support::settings_already_asked(&home, &project);
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .envs(common::daemon_env(dir.path(), false))
            .stdin(Stdio::null())
            .stderr(Stdio::null()),
        &socket,
    );
    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&dir, &exe, &state, false);
        std::env::set_var("SANDHILL_GLASS", "0");
        std::env::set_var("SANDHILL_APPEARANCE", "dark");
    }
    sandhill::init().unwrap();

    let mut app = Headless::start(support::app_config(1650.0, 962.0)).unwrap();
    let wait = Duration::from_secs(60);
    support::open_project(&mut app, &project, wait);
    support::trust_project(&mut app, wait);
    appearance(&mut app, ColorScheme::Dark);
    app.press("id:tab-files").unwrap();
    app.wait_for_within("text:pages.ipynb", wait).unwrap();
    app.press("text:pages.ipynb").unwrap();
    app.wait_for_within(&page("plain"), wait).unwrap();
    app.wait_for_within(&page("styled"), wait).unwrap();

    // Dark: white under both, the page with its own background painting
    // over it.
    for cell in ["plain", "styled"] {
        assert_eq!(backing(&app, cell), Some(0xFFFFFFFF), "{cell} in Dark");
    }

    // Light: nothing under either; the column shows through.
    appearance(&mut app, ColorScheme::Light);
    until(&mut app, "the pages clear in Light", wait, |c| {
        c.is_none_or(|c| c & 0xFF == 0)
    });

    // Dark again: white again.
    appearance(&mut app, ColorScheme::Dark);
    until(&mut app, "the pages white in Dark again", wait, |c| {
        c == Some(0xFFFFFFFF)
    });

    // A link followed in a page: its HTML has no address of its own, a file
    // has the daemon's.
    let served = "http://127.0.0.1:8790/pages/a1/table.html";
    for (cell, own) in [("plain", "about:blank"), ("served", served)] {
        let back = format!("id:outputs-{cell} >> id:result-back");
        app.wait_for_within(&page(cell), wait).unwrap();
        let first = app.screen().id(&page(cell)).unwrap();
        for (event, address) in [
            (EventKind::LoadStart, own.to_string()),
            (EventKind::Load, own.to_string()),
            (EventKind::Load, format!("{own}#dusp1")),
        ] {
            goes(&mut app, cell, event, &address);
            assert!(
                !app.screen().matches(&back).unwrap(),
                "{cell}: back from {address}"
            );
        }
        goes(
            &mut app,
            cell,
            EventKind::LoadStart,
            "https://example.org/DUSP1",
        );
        app.wait_for_within(&back, wait).unwrap();
        app.press(&back).unwrap();
        app.wait_for_gone(&back, wait).unwrap();
        let now = app.screen().id(&page(cell)).unwrap();
        assert_ne!(now, first, "{cell}: the page is the one that was left");
    }

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
