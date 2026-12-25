//! The Files pane's actions, the Viewer and the CSV question on nsh's
//! headless driver, with a test-owned sandhilld and a home folder of the
//! test's own: New File and New Folder (a bad name refused in the pane),
//! Rename and Duplicate from the right-click menu, Compress to .zip, the
//! stack of problems and notices at the bottom right (a broken zip's
//! problem stays until its ×, the compression's notice goes by itself and
//! shows below it, the newest at the bottom), an HTML file shown in the
//! Viewer, and a CSV asking how to open it, answered
//! View as text. With a Python kernel and pandas, Variables' Import reads
//! the CSV through the one import card into a Console session. The
//! device menu's kernels shut that session down after asking in its row.
//! Move to Trash is left out: it would use this Mac's Trash.
//!
//! Skips (with a message) when sandhilld isn't built.

#![cfg(target_os = "macos")]

use std::process::Stdio;
use std::time::Duration;

use nsh_testing::Headless;
use sandhill_proto::skips;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

#[test]
fn files_actions_the_viewer_and_the_csv_question() {
    let Some(exe) = support::sandhilld() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let python = support::find_python_kernel(&home);
    let state = dir.path().join("state");
    let socket = state.join("sandhilld.sock");
    let project = dir.path().join("project");
    std::fs::create_dir_all(project.join("data")).unwrap();
    std::fs::write(project.join("data/counts.csv"), "gene,count\nCD3E,12\n").unwrap();
    std::fs::write(project.join("a.txt"), "some words\n").unwrap();
    std::fs::write(project.join("bad.zip"), "not a zip").unwrap();
    std::fs::write(
        project.join("report.html"),
        "<!doctype html><title>Report</title><h1>A report</h1>",
    )
    .unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("JUPYTER_PATH", home.join("jupyter"))
            .envs(common::daemon_env(dir.path(), false))
            .stdin(Stdio::null())
            .stderr(Stdio::null()),
        &socket,
    );
    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        // Settings (the tree's sort, questions asked) go to the test's home.
        std::env::set_var("HOME", &home);
        support::set_daemon(&dir, &exe, &state, false);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();

    let config = support::app_config(1400.0, 900.0);
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);

    app.wait_for_within("id:welcome-sidebar", long).unwrap();
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("text:a.txt", long).unwrap();
    app.wait_for_within("id:trust-folder", long).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_gone("id:trust-folder", long).unwrap();
    // The project settings question, if this Mac's kernels make it worth
    // asking, is put off.
    if app
        .wait_for_within("text:Not now", Duration::from_secs(5))
        .is_ok()
    {
        app.press("text:Not now").unwrap();
        app.wait_for_gone("text:Not now", long).unwrap();
    }

    // New File from the strip's + menu: named in the tree, made on disk.
    app.press("id:new-item").unwrap();
    app.wait_for_within("id:nm-File", long).unwrap();
    app.press("id:nm-File").unwrap();
    app.wait_for_within("id:name-field", long).unwrap();
    app.type_text("id:name-field", "notes.txt\n").unwrap();
    app.wait_until("the new file made", long, |_| {
        project.join("notes.txt").exists()
    })
    .unwrap();
    app.wait_for_gone("id:name-field", long).unwrap();
    app.wait_for_within("id:file-notes.txt", long).unwrap();

    // A name that can't be used is said in the pane and the field stays.
    app.press("id:new-item").unwrap();
    app.press("id:nm-Folder").unwrap();
    app.wait_for_within("id:name-field", long).unwrap();
    app.type_text("id:name-field", "a:b\n").unwrap();
    app.wait_for_within("id:files-problem", long).unwrap();
    assert!(app.shows("A name can't contain \\ : * ? \" < > |"));
    app.clear("id:name-field").unwrap();
    app.wait_for_gone("id:files-problem", long).unwrap();
    app.type_text("id:name-field", "results\n").unwrap();
    app.wait_until("the new folder made", long, |_| {
        project.join("results").is_dir()
    })
    .unwrap();
    app.wait_for_within("id:file-results", long).unwrap();

    // These actions must be in the visible part of the menu, even though
    // the headless driver can find rows clipped by its scroll view.
    for target in ["id:file-a.txt", "id:file-results"] {
        app.right_click(target).unwrap();
        app.wait_for_within("id:files-row-menu", long).unwrap();
        let screen = app.screen();
        for id in ["id:tm-rename", "id:tm-dup", "id:tm-reveal", "id:tm-delete"] {
            let row = screen.layout(id).unwrap().unwrap();
            assert!(
                !row.hidden && !row.clipped,
                "{id} is hidden when opening the menu for {target}"
            );
        }
        app.press_key("escape").unwrap();
        app.wait_for_gone("id:files-row-menu", long).unwrap();
    }

    app.right_click("id:file-results").unwrap();
    app.press("id:tm-reveal").unwrap();
    let reveal = nsh_core::file_dialog::FileRequest::RevealPath(project.join("results"));
    app.wait_until("the folder sent to Finder", long, |screen| {
        screen.file_requests().contains(&reveal)
    })
    .unwrap();

    // Rename from the right-click menu.
    app.right_click("id:file-a.txt").unwrap();
    app.wait_for_within("id:tm-rename", long).unwrap();
    assert!(app.shows("Move to Trash"));
    assert!(app.shows("Compress to .gz (bgzip)"));
    app.press("id:tm-rename").unwrap();
    app.wait_for_within("id:name-field", long).unwrap();
    app.clear("id:name-field").unwrap();
    app.type_text("id:name-field", "b.txt\n").unwrap();
    app.wait_until("the file renamed", long, |_| {
        project.join("b.txt").exists() && !project.join("a.txt").exists()
    })
    .unwrap();
    // The rename field also shows "b.txt" while the Files list catches up.
    app.wait_for_within("id:file-b.txt", long).unwrap();

    // Duplicate, then Compress to .zip, beside the original.
    app.right_click("id:file-b.txt").unwrap();
    app.press("id:tm-dup").unwrap();
    app.wait_until("the copy made", long, |_| {
        project.join("b copy.txt").exists()
    })
    .unwrap();
    // A zip that isn't one: its problem shows at the bottom right.
    app.right_click("id:file-bad.zip").unwrap();
    app.press("id:tm-extract").unwrap();
    let problem = "text:/^Could not finish extracting bad\\.zip/";
    app.wait_for_within(problem, long).unwrap();
    app.wait_for_gone("id:archive-card", long).unwrap();
    app.right_click("id:file-b.txt").unwrap();
    app.press("id:tm-zip").unwrap();
    app.wait_until("the zip made", long, |_| {
        std::fs::read_dir(&project).unwrap().flatten().any(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.ends_with(".zip") && name != "bad.zip"
        })
    })
    .unwrap();
    assert!(project.join("b.txt").exists(), "the original stays");
    // Its notice shows under the problem: the newest is at the bottom.
    app.wait_for_within("text:/^Compressed b\\.txt to /", long)
        .unwrap();
    let top = |app: &Headless, selector: &str| {
        app.screen()
            .layout(selector)
            .unwrap()
            .unwrap()
            .bounds
            .origin
            .y
    };
    assert!(top(&app, "id:notice-card") > top(&app, "id:problem-card"));
    // Each card floats (white in light, as the headless driver draws)
    // with a small mark of its kind (Juanjose, 2026-11-26).
    for (card, mark) in [
        ("id:problem-card", "id:problem-mark"),
        ("id:notice-card", "id:notice-mark"),
    ] {
        let style = app.screen().view_style(card).unwrap().unwrap();
        assert_eq!(style.background_color, Some(0xFFFFFFFF), "{card}");
        assert!(
            app.screen().matches(&format!("{card} >> {mark}")).unwrap(),
            "{mark}"
        );
    }
    // The stack is as tall as its cards: the pane under it still takes
    // the pointer above them.
    let bounds =
        |app: &Headless, selector: &str| app.screen().layout(selector).unwrap().unwrap().bounds;
    let (stack, problem_card, notice_card) = (
        bounds(&app, "id:notices-scroll"),
        bounds(&app, "id:problem-card"),
        bounds(&app, "id:notice-card"),
    );
    assert!((stack.origin.y.0 - problem_card.origin.y.0).abs() <= 2.0);
    let bottom = notice_card.origin.y.0 + notice_card.size.height.0;
    assert!((stack.origin.y.0 + stack.size.height.0 - bottom).abs() <= 2.0);
    // Above the AI's message box, which goes on taking the pointer (Q1835),
    // and at the window's bottom while another tab shows.
    let end =
        |b: nsh_core::geometry::Bounds<nsh_core::geometry::Points>| b.origin.y.0 + b.size.height.0;
    let tray = "id:agent-box-tray";
    let (stack, above) = (end(stack), bounds(&app, tray).origin.y.0);
    assert!(
        (above - 12.0..above).contains(&stack),
        "the notices end at {stack}, the message box starts at {above}"
    );
    let window = end(bounds(&app, "id:right-column"));
    app.press("id:tab-viewer").unwrap();
    app.wait_until("the notices at the window's bottom", long, |s| {
        let stack = s.layout("id:notices-scroll").unwrap();
        stack.is_some_and(|stack| (window - end(stack.bounds) - 12.0).abs() <= 2.0)
    })
    .unwrap();
    app.press("id:tab-ai").unwrap();
    app.wait_until("the notices above the message box again", long, |s| {
        let at = |name: &str| s.layout(name).unwrap().map(|n| n.bounds);
        let there = at("id:notices-scroll").zip(at(tray));
        there.is_some_and(|(stack, tray)| end(stack) < tray.origin.y.0)
    })
    .unwrap();
    // The notice goes by itself; the problem stays until its ×.
    app.wait_for_gone("id:notice-card", Duration::from_secs(15))
        .unwrap();
    assert!(app.screen().matches(problem).unwrap(), "a problem stays");
    app.press("id:dismiss-problem").unwrap();
    app.wait_for_gone("id:problem-card", long).unwrap();

    // An HTML file opens in the Viewer.
    app.press("text:report.html").unwrap();
    app.wait_for_within("id:viewer-title", long).unwrap();
    app.wait_for_within("text:1 of 1", long).unwrap();
    app.wait_for_within("id:viewer-page", long).unwrap();
    app.press("id:viewer-close").unwrap();
    app.wait_for_within(
        "text:Web pages shown from the Console (plotly, DT, leaflet, Shiny…), Quarto previews and HTML files appear here.",
        long,
    )
    .unwrap();

    // A CSV asks how to open it; View as text opens it in the editor.
    app.press("id:tab-files").unwrap();
    app.press("text:data").unwrap();
    app.wait_for_within("text:counts.csv", long).unwrap();
    app.press("text:counts.csv").unwrap();
    app.wait_for_within("id:csv-question", long).unwrap();
    app.wait_for_within("text:View as text", long).unwrap();
    app.wait_for_within("text:Import into a live session", long)
        .unwrap();
    app.wait_for_within("text:data · 19 B · Comma-separated", long)
        .unwrap();
    app.press("id:csv-open").unwrap();
    app.wait_for_gone("id:csv-question", long).unwrap();
    app.wait_until("the CSV open as text", long, |screen| {
        screen
            .texts()
            .iter()
            .filter(|t| **t == "counts.csv")
            .count()
            >= 2
    })
    .unwrap();

    // Variables' Import: a way to read, the file from the Open window, then
    // the import card, whose Import runs in the Console's session.
    if let Some(python) = python {
        app.press("id:tab-console").unwrap();
        app.press("id:console-kernel").unwrap();
        app.wait_for_within("id:kernel-python3", long).unwrap();
        app.press("id:kernel-python3").unwrap();
        app.press("id:tab-variables").unwrap();
        app.wait_for_within("text:No variables yet.", Duration::from_secs(120))
            .unwrap();
        app.wait_for_within("id:variables-import", Duration::from_secs(120))
            .unwrap();
        let import_csv = |app: &mut Headless| {
            app.on_pick_paths(vec![project.join("data/counts.csv")])
                .unwrap();
            app.press("id:variables-import").unwrap();
            app.choose_menu_item("From text (pandas)… · pd.read_csv()")
                .unwrap();
            app.wait_for_within("id:import-card", long).unwrap();
            app.wait_for_within("text:From text (pandas) into Python", long)
                .unwrap();
            app.wait_for_within("id:import-run", long).unwrap();
            app.press("id:import-run").unwrap();
            app.wait_for_gone("id:import-card", long).unwrap();
        };
        if support::python_has_pandas(&python, &home) {
            import_csv(&mut app);
            app.wait_for_within("text:counts", Duration::from_secs(120))
                .unwrap();
            app.wait_for_within("text:DataFrame", long).unwrap();
        } else {
            skips::part("the CSV as a DataFrame", skips::python_packages("pandas"));
            app.type_text("id:console-input", "counts = 1").unwrap();
            app.press_key("enter").unwrap();
            app.wait_for_within("id:var-counts", long).unwrap();
        }

        // A second import would replace counts. Its error must be visible
        // even when another tab had covered the Console.
        app.press("id:tab-jobs").unwrap();
        app.wait_for_gone("id:console-input", long).unwrap();
        import_csv(&mut app);
        app.wait_for_within(
            "text:/ValueError: Import would replace an existing variable/",
            Duration::from_secs(15),
        )
        .unwrap();

        // The device menu's kernels (the left column's Kernels tab until
        // Juanjose, 2026-11-29): the running kernel, what uses it, and Shut
        // down asked in its row. The Console's input has the keyboard.
        app.type_text("id:console-input", "").unwrap();
        app.press("id:device-capsule").unwrap();
        app.wait_for_within("id:device-kernels >> id:kernel-row-python3", long)
            .unwrap();
        app.wait_for_within("id:kernel-row-python3 >> text:· Console", long)
            .unwrap();
        app.press("id:kernel-stop-python3").unwrap();
        app.wait_for_within("id:k-stop", long).unwrap();
        app.press("id:k-stop").unwrap();
        app.wait_for_within("id:device-kernels >> text:No kernels running", long)
            .unwrap();
        // Escape closes the menu even while the Console's input has the
        // keyboard (Juanjose, 2026-11-29; it kept Escape before).
        app.press_key("escape").unwrap();
        app.wait_for_gone("id:device-menu", long).unwrap();
    } else {
        let why = skips::python_packages("ipykernel");
        skips::part("the CSV import and the kernel's stop", why);
    }

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
