//! Claude Code's status line reaches Sandhill through `sandhilld
//! terminal-event status`. Sandhill asks an agent about its sign-in or quota
//! only on Refresh or a finished sign-in (docs/decisions/agents.md, Juanjose,
//! 2026-11-14), so a status line with limits must not run the CLI. A
//! stand-in `claude` that records every run checks it; no real CLI runs.

use crate::common;

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const DAEMON: &str = env!("CARGO_BIN_EXE_sandhilld");

#[test]
fn a_status_line_with_limits_asks_the_agent_nothing() {
    let dir = common::tempdir().unwrap();
    let home = dir.path().join("home");
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    let ran = dir.path().join("claude-ran");
    let claude = bin.join("claude");
    std::fs::write(
        &claude,
        format!(
            "#!/bin/sh\necho \"$@\" >> '{}'\necho '{{\"loggedIn\": true, \"email\": \"a@example.test\"}}'\n",
            ran.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o700)).unwrap();

    let input = serde_json::json!({
        "model": {"id": "claude-test", "display_name": "Test"},
        "context_window": {"used_percentage": 42, "context_window_size": 200000},
        "rate_limits": {"five_hour": {"used_percentage": 38}, "seven_day": {"used_percentage": 12}},
        "version": "9.9.9",
    });
    let mut child = Command::new(DAEMON)
        .args(["terminal-event", "status"])
        .env_clear()
        .env("HOME", &home)
        .envs(common::daemon_env(home.parent().unwrap(), false))
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "terminal-event status didn't finish"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(status.success());
    assert!(
        !ran.exists(),
        "the status line ran claude: {}",
        std::fs::read_to_string(&ran).unwrap_or_default()
    );
}
