//! The accent follows the theme colour of System Settings → Appearance
//! while Sandhill is open (Juanjose, 2026-12-20: "改成跟着这个设置变"): a
//! colour picked there reaches what already shows at once, on the same
//! views, nothing made again; with none, the ink. The Mac's colour comes
//! in through the window's environment, as the Mac host writes it when
//! AppKit posts `NSSystemColorsDidChangeNotification`; here the test
//! writes it, with AppKit's own shades (`look::MAC_ACCENTS`). On nsh's
//! headless driver, against a test-owned sandhilld and a temporary home.
//!
//! Skips when sandhilld is missing. A file of its own, so its `HOME` is its
//! own process's.

#![cfg(target_os = "macos")]

use std::{process::Stdio, time::Duration};

use nsh_core::prelude::AdaptiveColor;
use nsh_testing::Headless;
use sandhill::look;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

/// The view's background, `0xRRGGBBAA`.
fn background(app: &Headless, selector: &str) -> Option<u32> {
    app.screen()
        .view_style(selector)
        .unwrap()
        .unwrap_or_else(|| panic!("no {selector}"))
        .background_color
}

/// `0xRRGGBB` as the screen keeps it, opaque.
fn opaque(c: u32) -> u32 {
    (c << 8) | 0xFF
}

/// A theme colour of `look::MAC_ACCENTS`, its Light shade as drawn.
fn drawn(name: &str) -> (AdaptiveColor, u32) {
    let (_, light, dark) = look::MAC_ACCENTS
        .into_iter()
        .find(|(n, ..)| *n == name)
        .unwrap();
    let mac = look::both(light, dark);
    (mac, look::rgb_hex(look::readable(mac.light)))
}

#[test]
fn the_accent_follows_the_macs_theme_colour_at_once() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let home = dir.path().join("home");
    let state = dir.path().join("state");
    let socket = state.join("sandhilld.sock");
    let bin = dir.path().join("bin");
    for folder in [&home, &bin] {
        std::fs::create_dir_all(folder).unwrap();
    }
    // No agent of this Mac's.
    let search = std::env::join_paths([bin.clone(), "/usr/bin".into(), "/bin".into()]).unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("PATH", search)
            .env("CODEX_HOME", home.join("codex"))
            .env("CLAUDE_CONFIG_DIR", home.join("claude"))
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
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
        std::env::remove_var("SANDHILL_CHECKS");
    }
    sandhill::init().unwrap();

    let mut app = Headless::start(support::app_config(1008.0, 655.0)).unwrap();
    let long = Duration::from_secs(60);
    app.wait_for_within("id:welcome-sidebar", long).unwrap();
    app.press("id:page-general").unwrap();
    // Glass is on: its switch's track is the accent.
    let glass = "role:switch[Glass]";
    app.wait_for_within(glass, long)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    let switch = app.screen().id(glass).unwrap();
    assert_eq!(
        background(&app, glass),
        Some(opaque(look::ACCENT.0)),
        "with no theme colour, the ink"
    );

    // Purple, then yellow, then none again: each reaches the same switch.
    for (name, picked) in [
        ("purple", Some(drawn("purple"))),
        ("yellow", Some(drawn("yellow"))),
        ("none", None),
    ] {
        app.set_environment(name, |e| e.accent_color = picked.map(|(mac, _)| mac))
            .unwrap();
        let want = opaque(picked.map_or(look::ACCENT.0, |(_, shade)| shade));
        app.wait_until(&format!("the switch turns {name}"), long, |s| {
            s.view_style(glass)
                .ok()
                .flatten()
                .is_some_and(|style| style.background_color == Some(want))
        })
        .unwrap_or_else(|err| panic!("{err}: {:08X?} for {want:08X}", background(&app, glass)));
        assert_eq!(
            app.screen().id(glass).unwrap(),
            switch,
            "the page was made again for {name}"
        );
    }

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
