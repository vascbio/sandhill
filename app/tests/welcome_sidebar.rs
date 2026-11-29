//! Welcome's sidebar as Juanjose chose it on 2026-11-27 (direction B of
//! `docs/design/ui/welcome-sidebar/sidebar-page.html`), on nsh's headless
//! driver against a test-owned sandhilld and a temporary home, with This
//! Mac and one saved server, lab-gpu, that isn't connected:
//! - Start, Devices and Settings: ten rows, none out of sight and nothing
//!   to scroll in a window 600 points high, the selected one raised;
//! - Settings → Agents with its four tabs beside the device tabs, each the
//!   old page below, the Agents row staying selected;
//! - Sandhill's Files opened from Resources and Storage, which stays
//!   selected, its title naming the device, and its Back;
//! - the device rule: every page about one device shows the device chosen
//!   in Welcome, and the links into Welcome land where the drawings' table
//!   says, with their device. A server window's "Open R and Python" shows
//!   the server's R and Python, also when Welcome wasn't open: the links
//!   window calls what the project windows' buttons call, with the device
//!   they would bring (a real server window can't be stood up here).
//!
//! Skips (with a message) when sandhilld isn't built. A file of its own,
//! so its `HOME` is its own process's.

#![cfg(target_os = "macos")]

use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use nsh_core::element::desktop;
use nsh_core::platform::Os;
use nsh_core::prelude::*;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use sandhill::welcome::{self, Page};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

/// The saved server. It is never connected: its automatic connection is
/// off, and `ssh` is a stand-in that fails.
const SERVER: &str = "lab-gpu";

/// The sidebar's rows, in order.
const ROWS: [&str; 10] = [
    "page-projects",
    "page-analysis",
    "page-ready",
    "device-local",
    "device-lab-gpu",
    "connect-server",
    "page-general",
    "page-accounts",
    "page-resources",
    "page-trusted",
];

fn sandhilld() -> Option<PathBuf> {
    let path = std::env::var_os("SANDHILL_DAEMON")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/debug/sandhilld")
        });
    path.exists().then_some(path)
}

/// A link into Welcome, as the button it stands for calls it.
fn link(id: &str, words: &str, go: fn()) -> View {
    view()
        .test_id(id)
        .cursor_pointer()
        .on_press(go)
        .child(text(words.to_string()))
}

/// The links into Welcome from project windows and their AI pane, each
/// with the device its button would bring.
fn links() -> impl IntoElement {
    view()
        .flex_col()
        .gap(px(4.0))
        // A server window: the lock's note and the kernel list's "Open R
        // and Python…" (`locked::open_r_and_python(&wb.host)`).
        .child(link(
            "server-r-and-python",
            "lab-gpu: Open R and Python",
            || sandhill::locked::open_r_and_python(SERVER),
        ))
        // The model popup's Manage Accounts… and the AI pane's Open Agents.
        .child(link("server-agents", "lab-gpu: Manage Accounts…", || {
            welcome::show_page_on(Page::Accounts, SERVER)
        }))
        // The AI pane's usage line.
        .child(link("server-usage", "lab-gpu: the usage line", || {
            welcome::show_page_on(Page::Usage, SERVER)
        }))
        // Explore a Table's Set Up an AI Helper…: This Mac's agents.
        .child(link("explore-ai-helper", "Set Up an AI Helper…", || {
            welcome::show_page_on(Page::Accounts, "local")
        }))
        // The title bar's + and the device menu's Open on Another Device….
        .child(link("server-device", "lab-gpu: its page", || {
            welcome::show_device(SERVER)
        }))
        // The device menu's Manage resources and storage… and Free up space.
        .child(link("server-resources", "lab-gpu: resources", || {
            welcome::show_device_resources(SERVER)
        }))
}

/// The app with only the links' window open: Welcome opens from a link.
#[component]
fn LinksApp() -> impl IntoElement {
    desktop::open_window(
        desktop::window()
            .id("links")
            .title("Links")
            .default_size(size(px(320.0), px(240.0)))
            .content(links),
    );
    view()
}

/// Whether a tab (the device tabs, Agents' tabs) is the picked one.
fn picked(app: &Headless, selector: &str) -> bool {
    app.screen()
        .accessibility_state(selector)
        .unwrap_or_else(|err| panic!("{selector}: {err}"))
        .selected
}

/// Whether a sidebar row is the raised, selected one (white in light, as
/// the headless driver draws).
fn raised(app: &Headless, id: &str) -> bool {
    app.screen()
        .view_style(&format!("id:welcome-sidebar >> id:{id}"))
        .unwrap()
        .unwrap_or_else(|| panic!("no row {id}"))
        .background_color
        == Some(0xFFFFFFFF)
}

/// The one sidebar row raised.
fn only_raised(app: &Headless, id: &str) {
    for row in ROWS {
        assert_eq!(raised(app, row), row == id, "{row} with {id} selected");
    }
}

fn top(app: &Headless, selector: &str) -> f32 {
    app.screen()
        .layout(selector)
        .unwrap()
        .unwrap_or_else(|| panic!("no {selector}"))
        .bounds
        .origin
        .y
        .0
}

/// Resources and Storage's Sandhill's Files → Open, once its reading is
/// done (the button waits while the page reads).
fn open_files(app: &mut Headless) {
    app.wait_until(
        "Resources and Storage has read",
        Duration::from_secs(60),
        |s| s.enabled("id:resources-files-open").unwrap_or(false),
    )
    .unwrap();
    app.press("id:resources-files-open").unwrap();
}

fn checked(app: &Headless, selector: &str) -> bool {
    app.screen()
        .accessibility_state(selector)
        .unwrap_or_else(|err| panic!("{selector}: {err}"))
        .checked
        == Some(nsh_core::Checked::True)
}

#[test]
fn the_sidebar_tabs_files_and_links_follow_the_chosen_device() {
    let Some(exe) = sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let home = root.join("home");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let app_dir = home.join(".sandhill/app");
    std::fs::create_dir_all(&app_dir).unwrap();
    // The first-run set-up was put off; lab-gpu is saved, not connected
    // by itself.
    std::fs::write(
        app_dir.join("gpui.json"),
        serde_json::json!({
            "environmentSetupDeferred": true,
            "serverAutoConnect": {SERVER: false},
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        app_dir.join("servers.json"),
        serde_json::json!([SERVER]).to_string(),
    )
    .unwrap();
    // `ssh` fails at once, so nothing here can reach a real server; it
    // leaves a mark when it is run.
    let ssh = root.join("ssh");
    let ssh_ran = root.join("ssh-ran");
    std::fs::write(
        &ssh,
        format!(
            "#!/bin/sh\ntouch '{}'\necho 'ssh: Could not resolve hostname (test stand-in)' >&2\nexit 255\n",
            ssh_ran.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut serve = std::process::Command::new(&exe)
        .arg("--state-dir")
        .arg(&state)
        .arg("serve")
        .env("HOME", &home)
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
        std::env::set_var("SANDHILL_SSH", &ssh);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::remove_var("SANDHILL_APPEARANCE");
        std::env::set_var("SANDHILL_GLASS", "1");
    }
    sandhill::init().unwrap();

    let mut config = EngineConfig::new(nsh_core::element::Root::of::<LinksApp>());
    config.environment.os = Os::MacOs;
    // A MacBook's: Welcome opens half the screen high, never under 600.
    config.viewport = size(px(1036.0), px(600.0));
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);

    // ---- A server window's "Open R and Python", Welcome not open yet ----
    app.wait_for_within("id:server-r-and-python", long).unwrap();
    app.press("id:server-r-and-python").unwrap();
    app.wait_for_within("id:device-tab-lab-gpu", long).unwrap();
    app.wait_for_within("text:lab-gpu isn't connected", long)
        .unwrap();
    assert!(picked(&app, "id:device-tab-lab-gpu"));
    assert!(!picked(&app, "id:device-tab-local"));

    // ---- The column: Start, Devices, Settings ----
    for heading in ["sidebar-start", "sidebar-devices", "sidebar-settings"] {
        app.wait_for_within(&format!("id:welcome-sidebar >> id:{heading}"), long)
            .unwrap();
    }
    app.wait_for_within("id:welcome-sidebar >> text:Settings", long)
        .unwrap();
    for gone in [
        "text:Manage",
        "text:On This Computer",
        "text:Skills",
        "text:Connectors",
        "text:Usage",
        "id:page-skills",
        "id:page-connectors",
        "id:page-usage",
        "id:page-footprint",
    ] {
        assert!(
            !app.screen()
                .matches(&format!("id:welcome-sidebar >> {gone}"))
                .unwrap(),
            "{gone} is still in the sidebar"
        );
    }
    let mut y = f32::MIN;
    for (i, id) in ROWS.iter().enumerate() {
        let at = top(&app, &format!("id:welcome-sidebar >> id:{id}"));
        assert!(at > y, "{id} is not below the row before it");
        y = at;
        // The headings sit before Recent, This Mac and General.
        let heading = match i {
            0 => Some("sidebar-start"),
            3 => Some("sidebar-devices"),
            6 => Some("sidebar-settings"),
            _ => None,
        };
        if let Some(heading) = heading {
            assert!(
                top(&app, &format!("id:{heading}")) < at,
                "{heading} over {id}"
            );
        }
    }
    // R and Python is the row selected, as the link opened it.
    only_raised(&app, "page-ready");

    // ---- 600 points high, two devices: every row shows, nothing scrolls ----
    let window = app
        .window_state("welcome")
        .unwrap()
        .expect("Welcome is open");
    assert_eq!(
        window.content_bounds.size.height.0, 600.0,
        "Welcome opens 600 high on a MacBook"
    );
    let sidebar = app
        .screen()
        .layout("id:welcome-sidebar")
        .unwrap()
        .unwrap()
        .bounds;
    for id in ROWS {
        let row = app
            .screen()
            .layout(&format!("id:welcome-sidebar >> id:{id}"))
            .unwrap()
            .unwrap();
        assert!(!row.clipped, "{id} is cut at 600 high: {row:?}");
        assert!(
            row.bounds.origin.y.0 + row.bounds.size.height.0
                <= sidebar.origin.y.0 + sidebar.size.height.0,
            "{id} is below the column's foot"
        );
    }
    // The column has no room to scroll at all.
    let first = top(&app, "id:page-projects");
    let scrolled = app.scroll("id:welcome-sidebar", px(200.0));
    assert!(
        scrolled
            .as_ref()
            .is_err_and(|e| e.contains("it is at 0 of 0")),
        "{scrolled:?}"
    );
    assert_eq!(top(&app, "id:page-projects"), first, "the column scrolled");

    // ---- The device rule: one device for every page about one device ----
    // R and Python's tab chooses This Mac…
    app.press("id:device-tab-local").unwrap();
    app.wait_until("R and Python shows This Mac", long, |s| {
        s.accessibility_state("id:device-tab-local")
            .is_ok_and(|a| a.selected)
    })
    .unwrap();
    app.wait_for_gone("text:lab-gpu isn't connected", long)
        .unwrap();
    // …and the server window's link brings the server again: before the
    // device rule, R and Python kept showing the device it showed last.
    app.press("id:server-r-and-python").unwrap();
    app.wait_for_within("text:lab-gpu isn't connected", long)
        .unwrap();
    assert!(picked(&app, "id:device-tab-lab-gpu"));
    assert!(!picked(&app, "id:device-tab-local"));
    // Agents shows the same device.
    app.press("id:page-accounts").unwrap();
    app.wait_for_within("text:Connect to lab-gpu to use this page.", long)
        .unwrap();
    assert!(picked(&app, "id:device-tab-lab-gpu"));
    assert!(picked(&app, "id:agents-tab-agents"));
    only_raised(&app, "page-accounts");

    // ---- Sandhill's Files, from Resources and Storage, and Back ----
    app.press("id:page-resources").unwrap();
    app.wait_for_within("id:resources-tick-lab-gpu", long)
        .unwrap();
    assert!(checked(&app, "id:resources-tick-lab-gpu"));
    assert!(!checked(&app, "id:resources-tick-local"));
    app.wait_for_within("text:Sandhill’s Files", long).unwrap();
    open_files(&mut app);
    app.wait_for_within("text:What Sandhill Has Put on lab-gpu", long)
        .unwrap();
    app.wait_for_within("id:footprint-not-connected", long)
        .unwrap();
    assert!(picked(&app, "id:device-tab-lab-gpu"));
    // Resources and Storage stays selected.
    only_raised(&app, "page-resources");
    // Its device tab chooses This Mac, named in the title.
    app.press("id:device-tab-local").unwrap();
    app.wait_for_within("text:What Sandhill Has Put on This Mac", long)
        .unwrap();
    app.wait_for_within("text:/^Sandhill's folder: /", long)
        .unwrap();
    assert!(picked(&app, "id:device-tab-local"));
    only_raised(&app, "page-resources");
    // Back returns to Resources and Storage.
    app.press("id:footprint-back").unwrap();
    app.wait_for_within("id:resources-files-open", long)
        .unwrap();
    app.wait_for_gone("id:footprint-title", long).unwrap();
    only_raised(&app, "page-resources");
    // The device chosen on the files page is R and Python's too.
    app.press("id:page-ready").unwrap();
    app.wait_for_within("id:device-tab-local", long).unwrap();
    assert!(picked(&app, "id:device-tab-local"));
    only_raised(&app, "page-ready");

    // ---- ⌘, and Sandhill → Settings… open Settings → General ----
    app.press_key("mod+,").unwrap();
    app.wait_for_within("text:Code font", long).unwrap();
    only_raised(&app, "page-general");

    // ---- Settings → Agents: four tabs beside the device tabs ----
    // The AI pane's usage line: the Usage tab, on the window's device.
    app.press("id:server-usage").unwrap();
    app.wait_for_within("text:Connect to lab-gpu to use this page.", long)
        .unwrap();
    assert!(picked(&app, "id:agents-tab-usage"));
    assert!(picked(&app, "id:device-tab-lab-gpu"));
    only_raised(&app, "page-accounts");
    // Manage Accounts… and Open Agents: the Agents tab, the window's device.
    app.press("id:server-agents").unwrap();
    app.wait_until("the Agents tab", long, |s| {
        s.accessibility_state("id:agents-tab-agents")
            .is_ok_and(|a| a.selected)
    })
    .unwrap();
    assert!(picked(&app, "id:device-tab-lab-gpu"));
    // Explore a Table's Set Up an AI Helper…: This Mac's agents.
    app.press("id:explore-ai-helper").unwrap();
    app.wait_for_within("id:welcome-agents-page", long).unwrap();
    assert!(picked(&app, "id:device-tab-local"));
    assert!(picked(&app, "id:agents-tab-agents"));
    app.wait_for_within(
        "text:Choose which agents Sandhill offers, and the accounts they run on.",
        long,
    )
    .unwrap();
    // The tabs, left of the device tabs on one row.
    let tab = app
        .screen()
        .layout("id:agents-tab-usage")
        .unwrap()
        .unwrap()
        .bounds;
    let device = app
        .screen()
        .layout("id:device-tab-local")
        .unwrap()
        .unwrap()
        .bounds;
    assert!(tab.origin.x.0 + tab.size.width.0 < device.origin.x.0);
    assert!((tab.center().y.0 - device.center().y.0).abs() < 2.0);
    // Each tab is its old page, under the one title, the row selected.
    for (tab, page, detail) in [
        (
            "skills",
            "welcome-skills-page",
            "Skills the agents can use.",
        ),
        (
            "connectors",
            "welcome-connectors-page",
            "Connectors the agents can use.",
        ),
        (
            "usage",
            "welcome-usage-page",
            "What the agents in Sandhill’s conversations used.",
        ),
        (
            "agents",
            "welcome-agents-page",
            "Choose which agents Sandhill offers, and the accounts they run on.",
        ),
    ] {
        app.press(&format!("id:agents-tab-{tab}")).unwrap();
        app.wait_for_within(&format!("id:{page}"), long).unwrap();
        app.wait_for_within(&format!("text:{detail}"), long)
            .unwrap();
        assert!(picked(&app, &format!("id:agents-tab-{tab}")));
        assert!(picked(&app, "id:device-tab-local"));
        only_raised(&app, "page-accounts");
    }

    // ---- The device's page and Resources and Storage, from the title bar
    // and the device menu ----
    app.press("id:server-device").unwrap();
    app.wait_until("lab-gpu's row selected", long, |s| {
        s.view_style("id:welcome-sidebar >> id:device-lab-gpu")
            .ok()
            .flatten()
            .is_some_and(|v| v.background_color == Some(0xFFFFFFFF))
    })
    .unwrap();
    // Resources and Storage open on This Mac…
    app.press("id:device-local").unwrap();
    app.press("id:page-resources").unwrap();
    app.wait_until("This Mac ticked", long, |s| {
        s.accessibility_state("id:resources-tick-local")
            .is_ok_and(|a| a.checked == Some(nsh_core::Checked::True))
    })
    .unwrap();
    app.wait_until("Resources and Storage has read", long, |s| {
        s.enabled("id:resources-read").unwrap_or(false)
    })
    .unwrap();
    // …then the server window's Manage resources and storage…: the server
    // is the one ticked.
    app.press("id:server-resources").unwrap();
    app.wait_until("lab-gpu ticked", long, |s| {
        s.accessibility_state("id:resources-tick-lab-gpu")
            .is_ok_and(|a| a.checked == Some(nsh_core::Checked::True))
    })
    .unwrap();
    assert!(!checked(&app, "id:resources-tick-local"));
    only_raised(&app, "page-resources");

    // ---- Sandhill's Files' What Sandhill Installed: that device's R and
    // Python ----
    app.press("id:device-local").unwrap();
    app.press("id:page-resources").unwrap();
    app.wait_for_within("id:resources-files-open", long)
        .unwrap();
    open_files(&mut app);
    app.wait_for_within("text:What Sandhill Has Put on This Mac", long)
        .unwrap();
    app.wait_for_within("text:What Sandhill Installed", long)
        .unwrap();
    app.press("text:What Sandhill Installed").unwrap();
    app.wait_until("R and Python's page", long, |s| {
        s.view_style("id:welcome-sidebar >> id:page-ready")
            .ok()
            .flatten()
            .is_some_and(|v| v.background_color == Some(0xFFFFFFFF))
    })
    .unwrap();
    assert!(picked(&app, "id:device-tab-local"));

    // ---- A server Sandhill was uninstalled from: its tab chooses it but
    // doesn't connect, which would install Sandhill there again; the
    // page's Connect stays the way to do that ----
    let settings = app_dir.join("gpui.json");
    let mut saved: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
    saved["uninstalledServers"] = serde_json::json!([SERVER]);
    std::fs::write(&settings, saved.to_string()).unwrap();
    app.press("id:page-resources").unwrap();
    open_files(&mut app);
    app.wait_for_within("text:What Sandhill Has Put on This Mac", long)
        .unwrap();
    let _ = std::fs::remove_file(&ssh_ran);
    app.press("id:device-tab-lab-gpu").unwrap();
    app.wait_for_within("text:What Sandhill Has Put on lab-gpu", long)
        .unwrap();
    app.wait_for_within(
        "id:footprint-not-connected >> text:This device isn't connected. Connect to see what Sandhill put here.",
        long,
    )
    .unwrap();
    app.wait_for_within("id:footprint-not-connected >> text:Connect", long)
        .unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    assert!(!ssh_ran.exists(), "the tab connected lab-gpu");
    assert!(
        !app.screen()
            .matches("id:footprint-not-connected >> text:Connecting…")
            .unwrap()
    );

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
