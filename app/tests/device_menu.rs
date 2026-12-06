//! The device capsule's menu on nsh's headless driver, against a
//! test-owned sandhilld in its own state folder: the devices with open
//! projects, Open on Another Device… and the title bar's `+`, which open
//! Welcome on the device's page (stage 4 of
//! `docs/design/done/welcome-back-plan.md`), USAGE and its rings (one opens its details in the menu's place), the device's
//! header, Restart sandhilld (this Mac's running daemon offers it rather
//! than Reconnect and Disconnect), the sandhilld log, and the KERNELS list
//! once a kernel runs, with the Kernels tab's rows (what uses it, Shut down
//! asked in the row, Escape answering Cancel). Then Disconnect (through
//! the check aid, as this Mac's menu offers it only while connecting),
//! Connect, and Restart
//! sandhilld, all on the test's own daemon: the project and its document
//! come back each time. Its own file, so its own process (the test sets
//! HOME and the daemon's variables). A daemon Restart starts is in the
//! test's state folder, so the folder's clean-up stops it.
//!
//! Skips (with a message) when sandhilld isn't built; the KERNELS part
//! only when no Python kernel is installed.

#![cfg(target_os = "macos")]

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use nsh_testing::Headless;
use sandhill_proto::{FileOutputs, SessionInfo, client};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

fn daemon_probe<T>(
    socket: &Path,
    probe: impl AsyncFnOnce(&client::Client) -> client::Result<T>,
) -> anyhow::Result<T> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    Ok(runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(5), async {
            let client = client::Client::connect_unix(socket).await?;
            probe(&client).await
        })
        .await
    })??)
}

fn notebook_state(
    socket: &Path,
    notebook: &Path,
    failure: Option<&str>,
) -> (Vec<SessionInfo>, FileOutputs) {
    let state = daemon_probe(socket, async |client| {
        let sessions = client.list_sessions().await?;
        let notebook = client.file_outputs(notebook.to_str().unwrap()).await?;
        if failure.is_some() {
            eprintln!("Kernel state: {sessions:?}\nLast notebook output: {notebook:?}");
            for session in &sessions {
                let runs = client.session_runs(&session.id, Some(3)).await;
                eprintln!("Last Console runs for {}: {runs:?}", session.id);
            }
        }
        Ok((sessions, notebook))
    });
    if let Some(error) = failure {
        if let Err(err) = state {
            eprintln!("Could not read the notebook and kernel: {err:#}");
        }
        if let Ok(log) = std::fs::read_to_string(socket.with_file_name("sandhilld.log")) {
            let tail: Vec<_> = log.lines().rev().take(15).collect();
            for line in tail.into_iter().rev() {
                eprintln!("{line}");
            }
        }
        panic!("{error}");
    }
    state.expect("read the notebook and kernel")
}

#[test]
fn the_device_menu_measures_and_lists_the_device() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let python = support::python_kernel(&home).is_some();
    let state = dir.path().join("state");
    let socket = state.join("sandhilld.sock");
    let project = dir.path().join("project");
    std::fs::create_dir_all(project.join(".sandhill")).unwrap();
    std::fs::write(
        project.join(".sandhill/project.toml"),
        "[kernels]\nr = \"detect\"\npython = \"detect\"\n",
    )
    .unwrap();
    let notebook = project.join("first.ipynb");
    std::fs::write(
        &notebook,
        serde_json::json!({
            "cells": [
                {"cell_type": "code", "id": "hello", "metadata": {}, "outputs": [],
                 "execution_count": null, "source": "print('hello from the kernel')"}
            ],
            "metadata": {"kernelspec": {"name": "python3", "language": "python", "display_name": "Python 3"}},
            "nbformat": 4, "nbformat_minor": 5
        })
        .to_string(),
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
    let old_daemon = daemon_probe(&socket, async |client| client.ping().await).unwrap();
    // SAFETY: this test is the only one in its process that reads them.
    let checks = dir.path().join("checks");
    std::fs::create_dir_all(&checks).unwrap();
    unsafe {
        std::env::set_var("SANDHILL_CHECKS", &checks);
        std::env::set_var("HOME", &home);
        std::env::set_var("JUPYTER_PATH", home.join("jupyter"));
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

    // The project, opened from Welcome, where Sandhill starts.
    support::open_project(&mut app, &project, long);
    app.wait_for_within("text:first.ipynb", long).unwrap();
    support::trust_project(&mut app, long);
    if app
        .wait_for_within("id:settings-cancel", Duration::from_secs(5))
        .is_ok()
    {
        app.press("id:settings-cancel").unwrap();
    }

    // The menu: the devices with open projects (this Mac's row, with its
    // count, ticked), Open on Another Device…, USAGE and its rings once
    // measured, the header, the actions and the version (question Q725 of
    // `docs/design/done/welcome-back-plan.md`, as before 2026-12-01).
    app.press("id:device-capsule").unwrap();
    app.wait_for_within("id:device-menu", long).unwrap();
    app.wait_for_within(
        "id:device-rows >> id:device-local >> text:This Mac · 1 project",
        long,
    )
    .unwrap();
    app.wait_for_within("id:open-other-device >> text:Open on Another Device…", long)
        .unwrap();
    for gone in ["text:Devices", "text:Connect to Server…"] {
        assert!(
            !app.screen()
                .matches(&format!("id:device-menu >> {gone}"))
                .unwrap(),
            "{gone}"
        );
    }
    app.wait_for_within("id:device-usage >> text:Usage", long)
        .unwrap();
    // The rings come first (window.md, 2026-11-23), above the devices.
    let top = |screen: &nsh_testing::Screen, id: &str| {
        screen
            .layout_nodes()
            .iter()
            .find(|n| n.test_id.as_deref() == Some(id))
            .map(|n| n.bounds.origin.y.0)
            .unwrap_or_else(|| panic!("no {id}"))
    };
    let (usage_y, device_y) = (
        top(app.screen(), "device-usage"),
        top(app.screen(), "device-local"),
    );
    assert!(
        usage_y < device_y,
        "USAGE at {usage_y}, the devices at {device_y}"
    );
    for ring in ["usage-cpu", "usage-mem", "usage-disk"] {
        app.wait_for_within(&format!("id:{ring}"), long).unwrap();
    }
    app.wait_for_within("id:usage-cpu >> text:CPU", long)
        .unwrap();
    app.wait_for_within("id:usage-mem >> text:Memory", long)
        .unwrap();
    app.wait_for_within("id:device-usage >> text:/^Memory: .+ used$/", long)
        .unwrap();
    app.wait_for_within("id:device-header >> text:Running", long)
        .unwrap();
    app.wait_for_within("id:device-header >> text:/· sandhilld \\S+ · up /", long)
        .unwrap();
    app.wait_for_within("id:c-restart >> text:Restart sandhilld", long)
        .unwrap();
    for other in ["id:c-reconnect", "id:c-disconnect", "id:c-connect"] {
        assert_eq!(
            app.screen().matches(other),
            Ok(false),
            "this Mac's running daemon offers Restart sandhilld, not {other}"
        );
    }
    app.wait_for_within("id:c-resources >> text:Manage resources and storage…", long)
        .unwrap();
    app.wait_for_within("id:c-log >> text:Open the sandhilld log", long)
        .unwrap();
    app.wait_for_within("id:device-menu >> text:/^Sandhill \\d/", long)
        .unwrap();

    // A ring opens its details in the menu's place; Escape closes them.
    app.press("id:usage-cpu").unwrap();
    app.wait_for_within("id:res-pop", long).unwrap();
    app.wait_for_gone("id:device-menu", long).unwrap();
    app.wait_for_within("id:res-pop >> text:CPU", long).unwrap();
    app.wait_for_within("id:res-pop >> text:/cores$/", long)
        .unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:res-pop", long).unwrap();

    // The sandhilld log, read from the test's own daemon.
    app.press("id:device-capsule").unwrap();
    app.wait_for_within("id:c-log", long).unwrap();
    app.press("id:c-log").unwrap();
    app.wait_for_within("id:log-card", long).unwrap();
    app.wait_for_gone("id:device-menu", long).unwrap();
    app.wait_for_within("id:log-card >> text:sandhilld log on This Mac", long)
        .unwrap();
    app.wait_for_gone("id:log-card >> text:Loading…", long)
        .unwrap();
    app.wait_for_within("id:log-text", long).unwrap();
    app.press("id:log-close").unwrap();
    app.wait_for_gone("id:log-card", long).unwrap();

    // Open on Another Device…: Welcome, on this device's page; then the
    // title bar's `+` does the same (stage 4 of
    // `docs/design/done/welcome-back-plan.md`).
    let welcome_on_this_mac = |app: &mut Headless| {
        for _ in 0..100 {
            if app
                .window_state("welcome")
                .unwrap()
                .is_some_and(|s| s.visible)
            {
                break;
            }
            app.wait(Duration::from_millis(100)).unwrap();
        }
        let state = app.window_state("welcome").unwrap();
        assert!(state.as_ref().is_some_and(|s| s.visible), "{state:?}");
        // This Mac's page lists the project, open.
        app.wait_for_within(
            &format!("id:welcome-page >> id:project-{}", project.display()),
            long,
        )
        .unwrap();
        app.press_window_close("welcome").unwrap();
    };
    app.press("id:device-capsule").unwrap();
    app.wait_for_within("id:open-other-device", long).unwrap();
    app.press("id:open-other-device").unwrap();
    app.wait_for_gone("id:device-menu", long).unwrap();
    welcome_on_this_mac(&mut app);
    app.press("id:new-project").unwrap();
    welcome_on_this_mac(&mut app);
    assert!(!app.screen().matches("id:plus-list").unwrap());

    // A running kernel shows under KERNELS, with the document using it.
    let mut original = None;
    if python {
        app.press("text:first.ipynb").unwrap();
        app.wait_for_within("id:run-0", long).unwrap();
        app.press("id:run-0").unwrap();
        app.wait_for_within("text:hello from the kernel", Duration::from_secs(120))
            .unwrap();
        app.press("id:device-capsule").unwrap();
        app.wait_for_within("id:device-kernels >> text:Kernels", long)
            .unwrap();
        app.wait_for_within("id:device-kernels >> text:/^Python/", long)
            .unwrap();
        // The notebook using it (and the Console, which joins it), in the
        // row the left column's Kernels tab had (Juanjose, 2026-11-29:
        // "move the kernels tab in the left column to the device
        // capsule"); the tab itself is gone.
        app.wait_for_within("id:device-kernels >> id:kernel-row-python3", long)
            .unwrap();
        app.wait_for_within(
            "id:kernel-row-python3 >> text:/^· first\\.ipynb(, Console)?$/",
            long,
        )
        .unwrap();
        assert!(!app.screen().matches("id:tab-kernels").unwrap());
        // Its Shut down asks in its row; Escape answers Cancel and keeps
        // the menu.
        app.press("id:kernel-stop-python3").unwrap();
        app.wait_for_within("id:device-kernels >> text:/^Shut down .+\\?$/", long)
            .unwrap();
        app.wait_for_within("id:k-stop", long).unwrap();
        app.press_key("escape").unwrap();
        app.wait_for_gone("id:k-stop", long).unwrap();
        app.wait_for_within("id:kernel-row-python3", long).unwrap();
        assert!(app.screen().matches("id:device-menu").unwrap());
        app.press_key("escape").unwrap();
        app.wait_for_gone("id:device-menu", long).unwrap();
    } else {
        eprintln!("skipping the KERNELS part: python3 cannot import ipykernel");
    }

    // Disconnect: the daemon stays, the menu offers Connect, and usage
    // isn't measured.
    std::fs::write(checks.join("commands"), "device-menu disconnect\n").unwrap();
    app.press("id:device-capsule").unwrap();
    app.wait_for_within("id:device-header >> text:Disconnected", long)
        .unwrap();
    app.wait_for_within("id:c-connect >> text:Connect", long)
        .unwrap();
    app.wait_for_gone("id:device-usage", long).unwrap();
    app.wait_for_gone("id:c-restart", long).unwrap();
    assert!(serve.try_wait().unwrap().is_none(), "the daemon goes on");
    // The window empties, as today's: no document, no files.
    if python {
        app.wait_for_gone("id:run-0", long).unwrap();
    }
    app.wait_for_gone("text:first.ipynb", long).unwrap();

    // Connect: running again, the project and its document back.
    app.press("id:c-connect").unwrap();
    app.wait_for_gone("id:device-menu", long).unwrap();
    app.press("id:device-capsule").unwrap();
    app.wait_for_within("id:device-header >> text:Running", long)
        .unwrap();
    app.wait_for_within("id:c-restart", long).unwrap();
    app.wait_for_within("id:usage-cpu", long).unwrap();
    if python {
        app.wait_for_within("id:device-kernels >> text:/^Python/", long)
            .unwrap();
        // The document came back on the new connection, in its kernel.
        app.press_key("escape").unwrap();
        app.wait_for_gone("id:device-menu", long).unwrap();
        app.wait_for_within("id:run-0", long).unwrap();
        app.press("id:run-0").unwrap();
        app.wait_for_within("text:Output [2]", long).unwrap();
        let (sessions, outputs) = notebook_state(&socket, &notebook, None);
        let session = &outputs.cells[0].session;
        original = Some(
            sessions
                .into_iter()
                .find(|info| &info.id == session)
                .unwrap(),
        );
        app.press("id:device-capsule").unwrap();
        app.wait_for_within("id:c-restart", long).unwrap();
    }

    // Restart sandhilld: the test's own daemon stops, a new one starts in
    // its state folder, and the window connects to it.
    let hold_restore = checks.join("hold-notebook-restore");
    if original.is_some() {
        std::fs::write(&hold_restore, "").unwrap();
    }
    app.press("id:c-restart").unwrap();
    app.wait_for_gone("id:device-menu", long).unwrap();
    let first = std::cell::RefCell::new(serve);
    app.wait_until("the test's daemon stopped", long, |_| {
        first
            .borrow_mut()
            .try_wait()
            .is_ok_and(|status| status.is_some())
    })
    .unwrap();
    let mut serve = first.into_inner();
    if let Some(original) = &original {
        // Slow the notebook's return while the daemon has already adopted
        // the kernel. The old and half-restored notebooks must never
        // accept a Run that could be lost or sent to a new kernel.
        app.wait_until("the notebook is restoring its kernel", long, |_| {
            hold_restore.with_extension("waiting").is_file()
        })
        .unwrap();
        app.wait_for_within("id:opening-bar", long).unwrap();
        assert_eq!(app.screen().matches("id:run-0"), Ok(false));
        let (sessions, _) = notebook_state(&socket, &notebook, None);
        let adopted = sessions.iter().find(|info| info.id == original.id).unwrap();
        assert_eq!(adopted.status, sandhill_proto::SessionStatus::Running);
        assert_eq!(
            adopted.pid, original.pid,
            "kept the original Python process"
        );
        std::fs::remove_file(&hold_restore).unwrap();
    }
    app.press("id:device-capsule").unwrap();
    app.wait_for_within("id:device-header >> text:Running", long)
        .unwrap();
    let new_daemon = daemon_probe(&socket, async |client| client.ping().await).unwrap();
    assert!(
        new_daemon.started_ms > old_daemon.started_ms,
        "the running daemon was replaced"
    );
    app.wait_for_within("id:usage-cpu", long).unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:device-menu", long).unwrap();
    if let Some(original) = original {
        // Kernels outlive their daemon: the new one takes them back, and
        // the document runs in its kernel again.
        app.wait_for_within("id:run-0", long).unwrap();
        let failure = app
            .press("id:run-0")
            .and_then(|()| app.wait_for_within("text:Output [3]", long))
            .err();
        if failure.is_some() {
            std::fs::write(
                checks.join("commands"),
                "device-menu disconnect\nfile-tabs\n",
            )
            .unwrap();
            let log = checks.join("log");
            let _ = app.wait_until(
                "the app reports which kernel it is using",
                Duration::from_secs(2),
                |_| std::fs::read_to_string(&log).is_ok_and(|text| text.contains("file-tabs:")),
            );
            eprintln!("{}", std::fs::read_to_string(log).unwrap_or_default());
        }
        let (sessions, outputs) = notebook_state(&socket, &notebook, failure.as_deref());
        let cell = &outputs.cells[0];
        assert_eq!(
            cell.session, original.id,
            "continued the same Python session"
        );
        assert_eq!(cell.execution_count, Some(3));
        assert_eq!(
            sessions
                .iter()
                .filter(|info| info.status == sandhill_proto::SessionStatus::Running)
                .count(),
            1
        );
    }

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
    // This Mac's link was applied once, on its own attempt, by the
    // runtime check (`sandhill_proto::checks`).
    assert!(
        sandhill_proto::checks::checked("only the latest connect attempt for a server is applied")
            > 0
    );
}
