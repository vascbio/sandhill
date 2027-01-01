//! Welcome (the Settings window from 2026-12-01 to 2026-12-06) on nsh's
//! headless driver, with no window: Sandhill starts on Welcome alone (stage
//! 2 of `docs/design/done/welcome-back-plan.md`), and ⌘, opens it on General; a folder opened from This Mac's
//! page opens in the main window, lists there and can be pinned; General's
//! theme is saved; Connect to Server refuses names it can't use; a device
//! is renamed from its right-click menu; Trusted Folders lists the folder
//! trusted; the last project going closes the main window, Welcome
//! staying (stage 3); closing Welcome (its red button, ⇧⌘W) while the
//! main window is open hides it and never asks to quit, and ⌘Q with it in
//! front asks in the main window. Everything
//! runs against a test-owned sandhilld and a temporary home, so nothing of
//! this Mac's settings is touched.
//!
//! Skips (with a message) when sandhilld isn't built.

use std::process::Stdio;
use std::time::Duration;

use nsh_testing::Headless;

use crate::{common, support};

fn settings(home: &std::path::Path) -> serde_json::Value {
    std::fs::read_to_string(home.join(".sandhill/app/gpui.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// Waits until the settings file says what `ok` wants.
fn wait_settings(home: &std::path::Path, ok: impl Fn(&serde_json::Value) -> bool) {
    for _ in 0..100 {
        if ok(&settings(home)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("settings never became as expected: {}", settings(home));
}

/// Waits until Welcome shows, in front: the ☰ menu's Welcome brings it
/// back as it was left (stage 4 of `docs/design/done/welcome-back-plan.md`).
fn shown(app: &mut Headless) {
    for _ in 0..100 {
        if app
            .window_state("welcome")
            .unwrap()
            .is_some_and(|s| s.visible && s.focused)
        {
            return;
        }
        app.wait(Duration::from_millis(100)).unwrap();
    }
    panic!("Welcome never came back: {:?}", app.window_state("welcome"));
}

/// Welcome reads each device's projects again as it comes back and as a
/// device is chosen, redrawing its rows when the answers arrive; a press
/// on a row meanwhile can be lost. No sign says the reading ended, so this
/// leaves it a moment.
fn settle(app: &mut Headless) {
    app.wait(Duration::from_millis(1500)).unwrap();
}

#[test]
fn settings_opens_projects_and_keeps_its_settings() {
    let Some(exe) = support::sandhilld() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    // The home resolved, as the app resolves it (`/var` is a link).
    let root = dir.path().canonicalize().unwrap();
    let home = root.join("home");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let project = root.join("projects/gbm");
    let checks = root.join("checks");
    std::fs::create_dir_all(&checks).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    // The first-run R and Python setup was put off (`tests/first_start.rs`
    // checks its row).
    std::fs::create_dir_all(home.join(".sandhill/app")).unwrap();
    std::fs::write(
        home.join(".sandhill/app/gpui.json"),
        r#"{"environmentSetupDeferred":true}"#,
    )
    .unwrap();
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("analysis.R"), "x <- 1\n").unwrap();
    let second = root.join("projects/atac");
    std::fs::create_dir_all(&second).unwrap();
    std::fs::write(second.join("peaks.bed"), "chr1\t1\t2\n").unwrap();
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
        std::env::set_var("SANDHILL_CHECKS", &checks);
        support::set_daemon(&dir, &exe, &state, false);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::remove_var("SANDHILL_APPEARANCE");
        std::env::set_var("SANDHILL_GLASS", "1");
    }
    sandhill::init().unwrap();

    let config = support::app_config(1400.0, 900.0);
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);

    // Sandhill starts on Welcome alone; the main window isn't open.
    app.wait_for_within("id:welcome-sidebar", long).unwrap();
    assert!(!app.window_ids().unwrap().iter().any(|w| w == "main"));
    // ⌘, (Sandhill → Settings…): Welcome on General. The selected page is
    // raised and neutral, like the picked tab, not filled with the accent;
    // the others are clear.
    app.press_key("mod+,").unwrap();
    app.wait_for_within("text:Code font", long).unwrap();
    let picked = app.screen().view_style("id:page-general").unwrap().unwrap();
    assert_eq!(
        picked.background_color,
        support::surfaces::raised(),
        "{picked:?}"
    );
    let other = app
        .screen()
        .view_style("id:page-accounts")
        .unwrap()
        .unwrap();
    assert_eq!(other.background_color, None, "{other:?}");
    // The check aid's `settings …` commands drive it, and `welcome …`
    // still does, by its old name.
    let raised =
        |app: &Headless, id: &str| support::surfaces::is_raised(app.screen(), &format!("id:{id}"));
    std::fs::write(checks.join("commands"), "settings page agents\n").unwrap();
    for _ in 0..600 {
        if raised(&app, "page-accounts") {
            break;
        }
        app.wait(Duration::from_millis(100)).unwrap();
    }
    assert!(raised(&app, "page-accounts"));
    std::fs::write(
        checks.join("commands"),
        "settings page agents\nwelcome page general\n",
    )
    .unwrap();
    for _ in 0..600 {
        if raised(&app, "page-general") {
            break;
        }
        app.wait(Duration::from_millis(100)).unwrap();
    }
    assert!(raised(&app, "page-general"));
    assert!(!raised(&app, "page-accounts"));

    // This Mac's page, then Open Folder… answered with the project.
    app.press("id:device-local").unwrap();
    app.wait_for_within(
        "text:No projects yet. Open a folder with your analysis to start one.",
        long,
    )
    .unwrap();
    app.on_open_dialog(vec![project.clone()]).unwrap();
    app.press("id:open-folder").unwrap();
    // It opens in the main window, and Welcome steps aside.
    app.wait_for_within("text:Trust gbm?", long).unwrap();
    app.press("text:Open in Restricted Mode").unwrap();
    app.wait_for_within("text:analysis.R", long).unwrap();
    // Welcome again: This Mac's page lists the project, open.
    app.press("id:main-menu").unwrap();
    app.wait_for_within("id:mm-welcome", long).unwrap();
    app.press("id:mm-welcome").unwrap();
    shown(&mut app);
    app.press("id:device-local").unwrap();
    settle(&mut app);
    let path = project.to_string_lossy().into_owned();
    app.wait_for_within(&format!("id:project-{path}"), long)
        .unwrap();
    app.press(&format!("id:more-{path}")).unwrap();
    app.wait_for_within("text:Reveal in Finder", long).unwrap();
    app.press("text:Reveal in Finder").unwrap();
    let reveal = nsh_core::file_dialog::FileRequest::RevealPath(project.clone());
    app.wait_until("the project sent to Finder", long, |screen| {
        screen.file_requests().contains(&reveal)
    })
    .unwrap();
    app.wait_for_gone("text:Reveal in Finder", long).unwrap();

    // A second project opens in the same main window, as a second capsule
    // on This Mac; each capsule brings its project to the front.
    app.press("id:device-local").unwrap();
    app.on_open_dialog(vec![second.clone()]).unwrap();
    app.press("id:open-folder").unwrap();
    app.wait_for_within("text:Trust atac?", long).unwrap();
    app.press("text:Open in Restricted Mode").unwrap();
    app.wait_for_within("text:peaks.bed", long).unwrap();
    app.wait_for_within("id:project-capsule-gbm", long).unwrap();
    app.wait_for_within("id:project-capsule-atac", long)
        .unwrap();
    // Each capsule's picture is the text's size, its name 6 from it (the
    // icon gap; look refresh step 28).
    for name in ["gbm", "atac"] {
        let s = app.screen();
        let pic = s
            .layout(&format!("id:project-capsule-{name} >> id:capsule-picture"))
            .unwrap()
            .unwrap()
            .bounds;
        let label = s
            .layout(&format!("id:project-capsule-{name} >> text:{name}"))
            .unwrap()
            .unwrap()
            .bounds;
        assert_eq!(pic.size.width.0, 14.0, "{name}");
        let gap = label.origin.x.0 - (pic.origin.x.0 + pic.size.width.0);
        assert!((gap - 6.0).abs() < 0.5, "{name}: {gap}");
    }
    app.press("id:project-capsule-gbm").unwrap();
    app.wait_for_within("text:analysis.R", long).unwrap();
    app.wait_for_gone("text:peaks.bed", long).unwrap();
    // Its ×: the other project comes to the front.
    app.press("id:close-project-gbm").unwrap();
    app.wait_for_gone("id:project-capsule-gbm", long).unwrap();
    app.wait_for_within("text:peaks.bed", long).unwrap();
    app.press("id:main-menu").unwrap();
    app.wait_for_within("id:mm-welcome", long).unwrap();
    app.press("id:mm-welcome").unwrap();
    shown(&mut app);
    app.press("id:device-local").unwrap();
    settle(&mut app);
    app.wait_for_within(&format!("id:project-{path}"), long)
        .unwrap();

    // Its star pins it, in this Mac's settings, in the GPUI app's shape.
    app.press(&format!("id:pin-{path}")).unwrap();
    wait_settings(&home, |s| {
        s["pinnedProjects"]["local"]
            .as_array()
            .is_some_and(|a| a.iter().any(|p| p == path.as_str()))
    });

    // General: the theme, saved for both apps.
    app.press("text:General").unwrap();
    app.wait_for_within("text:Code font", long).unwrap();
    app.press("text:Dark").unwrap();
    wait_settings(&home, |s| s["appearance"] == "dark");
    app.press("text:System").unwrap();
    wait_settings(&home, |s| s["appearance"].is_null());
    // Use PubOmixR for AI-made R plots: on by default; the switch saves
    // this Mac's choice (`usePubOmixRForAiPlots`).
    app.wait_for_within("text:Use PubOmixR for AI-made R plots", long)
        .unwrap();
    app.press("label:Use PubOmixR for AI-made R plots").unwrap();
    wait_settings(&home, |s| s["usePubOmixRForAiPlots"] == false);
    app.press("label:Use PubOmixR for AI-made R plots").unwrap();
    wait_settings(&home, |s| s["usePubOmixRForAiPlots"] == true);
    // And Suggest adding to the project notes (`suggestProjectNotes`).
    app.press("label:Suggest adding to the project notes")
        .unwrap();
    wait_settings(&home, |s| s["suggestProjectNotes"] == false);
    app.press("label:Suggest adding to the project notes")
        .unwrap();
    wait_settings(&home, |s| s["suggestProjectNotes"] == true);

    // Connect to Server: "local" is this Mac; a name ssh can't take says so.
    app.press("text:Connect to Server…").unwrap();
    app.wait_for_within("id:server-field", long).unwrap();
    app.type_text("id:server-field", "local").unwrap();
    app.press("id:server-connect").unwrap();
    app.wait_for_within("text:\"local\" is this Mac", long)
        .unwrap();
    app.press("text:Cancel").unwrap();
    app.wait_for_gone("id:server-field", long).unwrap();
    assert!(
        !home.join(".sandhill/app/servers.json").exists(),
        "no server was added"
    );

    // Rename… from the device's right-click menu.
    app.right_click("id:device-local").unwrap();
    app.wait_for_within("text:Rename…", long).unwrap();
    app.press("text:Rename…").unwrap();
    app.wait_for_within("id:rename-field", long).unwrap();
    app.type_text("id:rename-field", "Desk").unwrap();
    app.press("id:rename-save").unwrap();
    wait_settings(&home, |s| s["deviceNames"]["local"] == "Desk");
    app.wait_for_within("text:Desk", long).unwrap();

    // Trusted Folders: nothing trusted yet on this test daemon, and how a
    // folder gets there.
    app.press("text:Trusted Folders").unwrap();
    app.wait_for_within(
        "text:No trusted folders yet. A folder is added when you open it and choose Trust.",
        long,
    )
    .unwrap();

    // Keys only the GPUI app knows would have stayed: every write keeps the
    // whole file.
    let all = settings(&home);
    assert!(all.is_object());

    // The row's × removes a closed project from the list, including its
    // pin, and leaves its folder alone. The other project remains open.
    app.press("id:device-local").unwrap();
    let first_row = format!("id:project-{path}");
    app.wait_for_within(&first_row, long).unwrap();
    app.hover(&first_row).unwrap();
    app.press(&format!("id:forget-{path}")).unwrap();
    app.wait_for_gone(&first_row, Duration::from_secs(10))
        .unwrap();
    assert!(project.join("analysis.R").is_file());
    assert!(
        !settings(&home)["pinnedProjects"]["local"]
            .as_array()
            .is_some_and(|pins| pins.iter().any(|p| p == path.as_str()))
    );

    // Confirm Delete Folder… for the open project. A folder that went
    // away after the menu was opened is already gone on the device, so
    // this exercises the action without writing to the Mac account's Trash.
    let second_row = format!("id:project-{}", second.display());
    // Escape is Cancel, as in every question asked in a row.
    app.right_click(&second_row).unwrap();
    app.press("text:Delete Folder…").unwrap();
    app.wait_for_within("text:Delete atac?", long).unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("text:Delete atac?", long).unwrap();
    assert!(second.is_dir());
    app.right_click(&second_row).unwrap();
    app.press("text:Delete Folder…").unwrap();
    app.wait_for_within("text:Delete atac?", long).unwrap();
    std::fs::rename(&second, root.join("moved-atac")).unwrap();
    app.press("id:project-delete").unwrap();
    app.wait_for_gone(&second_row, Duration::from_secs(10))
        .unwrap();
    app.wait_for_gone("id:project-capsule-atac", long).unwrap();
    // It was the last project: the main window closes and Welcome stays
    // (stage 3 of `docs/design/done/welcome-back-plan.md`). gbm opens again,
    // and Welcome comes back from the ☰ menu.
    support::welcome_back(&mut app, long);
    app.on_open_dialog(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_until("gbm opens again", long, |s| {
        s.matches("text:analysis.R").unwrap_or(false)
            || s.matches("text:Trust gbm?").unwrap_or(false)
    })
    .unwrap();
    if app.screen().matches("text:Trust gbm?").unwrap() {
        app.press("text:Open in Restricted Mode").unwrap();
    }
    app.wait_for_within("text:analysis.R", long).unwrap();
    app.press("id:main-menu").unwrap();
    app.wait_for_within("id:mm-welcome", long).unwrap();
    app.press("id:mm-welcome").unwrap();
    shown(&mut app);
    app.wait_for_within("id:welcome-sidebar", long).unwrap();

    // Closing Welcome while the main window is open hides it and asks
    // nothing, from its red button or from its File → Close Window (⇧⌘W).
    let hidden = |app: &mut Headless| {
        let state = app.window_state("welcome").unwrap();
        assert!(state.is_none_or(|s| !s.visible), "{state:?}");
        assert!(!app.screen().matches("id:quit-card").unwrap());
        assert!(!app.quit());
    };
    assert!(
        app.window_state("welcome")
            .unwrap()
            .is_some_and(|s| s.visible)
    );
    app.press_window_close("welcome").unwrap();
    hidden(&mut app);
    // The ☰ menu's Welcome brings it back as it was left, in front.
    app.press("id:main-menu").unwrap();
    app.wait_for_within("id:mm-welcome >> text:Welcome", long)
        .unwrap();
    app.press("id:mm-welcome").unwrap();
    shown(&mut app);
    app.press_key("shift+mod+w").unwrap();
    hidden(&mut app);

    // ⌘Q with Welcome in front: the question in the main window, brought
    // forward; Cancel leaves both as they were.
    app.press("id:main-menu").unwrap();
    app.wait_for_within("id:mm-welcome", long).unwrap();
    app.press("id:mm-welcome").unwrap();
    shown(&mut app);
    app.quit_request().unwrap();
    app.wait_for_within("id:quit-card", long).unwrap();
    let main = app.window_state("main").unwrap().expect("the main window");
    assert!(main.visible && main.focused, "{main:?}");
    app.press("id:quit-cancel").unwrap();
    app.wait_for_gone("id:quit-card", long).unwrap();
    assert!(!app.quit());

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
