//! Stop in a Claude Code conversation (`docs/design/agent-stop-edit-plan.md`,
//! section 16; Juanjose, 2026-12-16, S1 A, S2 A): the turn ends as stopped
//! when Claude Code's own record says it was interrupted, the box takes the
//! next message, a second Stop at once sends no second Escape, and a turn
//! still going a while after Stop gets its line under the box. Against a
//! fresh home, an isolated daemon and a stand-in Claude Code that, like
//! 2.1.351, runs no hook when it is stopped. It never contacts a provider.

#![cfg(target_os = "macos")]

use std::{os::unix::fs::PermissionsExt as _, path::Path, process::Stdio, time::Duration};

use nsh_core::{
    element::Root,
    geometry::{px, size},
    platform::Os,
};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

const FIRST: &str = "Add BRCA1 after EGFR in notes.txt, then wait 60 seconds in the shell.";
const NEXT: &str = "List every message I have sent you.";
const NOT_STOPPED: &str = "Claude Code hasn't stopped yet.";

fn config<C: nsh_core::element::Component>() -> EngineConfig
where
    C::Props: Default,
{
    let mut config = EngineConfig::new(Root::of::<C>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(2560.0), px(1440.0));
    config
}

/// A stand-in Claude Code. Each message begins a turn whose step runs
/// until an Escape; an Escape is noted in `escapes`, and only while
/// `stops` exists does it stop: it writes Claude Code's interrupt line in
/// its record and nothing else, as 2.1.351 does. The next message, typed
/// in as Sandhill types it, is noted in `received` and begins the next
/// turn.
fn stand_in(bin: &Path, daemon: &Path, socket: &Path) {
    let script = format!(
        r#"#!/bin/sh
D='{daemon}'
S='{socket}'
F='{bin}'
R="$F/record.jsonl"
case "$1" in
  --version) printf '2.1.351 (Claude Code)\n'; exit 0 ;;
  --help) printf 'Usage: claude [options] [prompt]\n  --mcp-config --settings --append-system-prompt --model --effort --permission-mode --resume\n'; exit 0 ;;
  auth) printf '{{"loggedIn":true,"authMethod":"claude.ai","email":"stand-in@example.org","subscriptionType":"team","orgId":"org-1"}}\n'; exit 0 ;;
esac
for a; do text=$a; done
hook() {{ printf '%s' "$1" | "$D" --socket "$S" terminal-event hook >/dev/null 2>&1; }}
M='"session_id":"stop-test","permission_mode":"acceptEdits","transcript_path":"'$R'"'
hook '{{"hook_event_name":"SessionStart","source":"startup","model":"claude-opus-5-5",'"$M"'}}'
n=1
while :; do
  T="turn-$n"
  printf '{{"type":"user","promptId":"%s","message":{{"role":"user","content":"%s"}}}}\n' "$T" "$text" >> "$R"
  hook '{{"hook_event_name":"UserPromptSubmit","prompt_id":"'$T'","prompt":"'"$text"'",'"$M"'}}'
  hook '{{"hook_event_name":"PreToolUse","prompt_id":"'$T'","tool_use_id":"b'$n'","tool_name":"Bash","tool_input":{{"command":"sleep 60","description":"Wait 60 seconds"}},'"$M"'}}'
  stty raw -echo
  while :; do
    c=$(dd bs=1 count=1 2>/dev/null | od -An -c | tr -d ' ')
    if [ "$c" = '033' ]; then
      echo esc >> "$F/escapes"
      if [ -f "$F/stops" ]; then
        printf '{{"type":"user","promptId":"%s","message":{{"role":"user","content":[{{"type":"text","text":"[Request interrupted by user for tool use]"}}]}}}}\n' "$T" >> "$R"
        printf '  Interrupted - What should Claude do instead?\r\n'
        break
      fi
    fi
  done
  stty -raw icrnl -echo
  IFS= read -r line || exit 0
  text=$(printf '%s' "$line" | tr -d '\033' | sed 's/\[20[01]~//g')
  printf '%s\n' "$text" >> "$F/received"
  n=$((n+1))
done
"#,
        daemon = daemon.display(),
        socket = socket.display(),
        bin = bin.display(),
    );
    let claude = bin.join("claude");
    std::fs::write(&claude, script).unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o700)).unwrap();
}

fn escapes(bin: &Path) -> usize {
    std::fs::read_to_string(bin.join("escapes"))
        .unwrap_or_default()
        .lines()
        .count()
}

/// The round button once it says `label` (Send, or Stop while a turn runs).
fn wait_round(app: &mut Headless, label: &str, wait: Duration) {
    app.wait_until(&format!("the round button to say {label}"), wait, |s| {
        s.accessibility(Some("id:agent-send"))
            .ok()
            .flatten()
            .and_then(|button| button.label)
            .as_deref()
            == Some(label)
    })
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
}

#[test]
fn stop_ends_a_claude_code_turn_when_claude_code_says_so() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first");
        return;
    };
    let temp = common::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let home = root.join("home");
    let project = root.join("project");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let bin = root.join("bin");
    for folder in [&home, &project, &bin] {
        std::fs::create_dir_all(folder).unwrap();
    }
    stand_in(&bin, &exe, &socket);
    std::fs::write(bin.join("stops"), "").unwrap();
    std::fs::write(
        project.join("notes.txt"),
        "Genes to look at:\n- TP53\n- EGFR\n",
    )
    .unwrap();
    let search = std::env::join_paths([bin.clone()].into_iter().chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
    .unwrap();
    let log = std::fs::File::create(root.join("daemon.log")).unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("PATH", search)
            .env("CODEX_HOME", home.join("codex"))
            .env("CLAUDE_CONFIG_DIR", home.join("claude"))
            .env_remove("OPENAI_API_KEY")
            .env_remove("ANTHROPIC_API_KEY")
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
        std::env::set_var("SANDHILL_APPEARANCE", "light");
        std::env::set_var("SANDHILL_TEST_STOP_LINE_MS", "1500");
    }
    support::settings_already_asked(&home, &project);
    // Codex turned off: Claude Code is the pane's agent.
    let settings = home.join(sandhill_proto::APP_PATH).join("gpui.json");
    let mut saved: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
    saved["agentsOff"] = serde_json::json!(["codex"]);
    std::fs::write(&settings, saved.to_string()).unwrap();
    sandhill::init().unwrap();
    sandhill::agents::notify::record_instead();

    let mut app = Headless::start(config::<sandhill::App>()).unwrap();
    let wait = Duration::from_secs(45);
    app.wait_for_within("id:welcome-sidebar", wait).unwrap();
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", wait).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_within("id:agent-composer", wait).unwrap();

    // Stop during a step: Claude Code says so only in its record, and the
    // turn ends as stopped, with Edit and Resend and Remove under it
    // (greyed until Q1415's B was built, S2 A).
    app.type_text("id:agent-composer", FIRST).unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("text:Wait 60 seconds", wait)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    wait_round(&mut app, "Stop", wait);
    app.press("id:agent-send").unwrap();
    app.wait_for_within("text:/Stopped after/", wait)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.wait_for_within(
        "id:agent-take-out >> text:This turn stays until you choose.",
        wait,
    )
    .unwrap();
    wait_round(&mut app, "Send", wait);
    assert_eq!(escapes(&bin), 1);

    // The box takes the next message, and it reaches Claude Code.
    std::fs::remove_file(bin.join("stops")).unwrap();
    app.type_text("id:agent-composer", NEXT).unwrap();
    app.press("id:agent-send").unwrap();
    app.wait_until("the next message to reach Claude Code", wait, |_| {
        std::fs::read_to_string(bin.join("received")).is_ok_and(|r| r.contains(NEXT))
    })
    .unwrap();

    // This time Claude Code doesn't stop. Two quick presses send one
    // Escape; a while after, the line under the box (S1 A).
    wait_round(&mut app, "Stop", wait);
    app.press("id:agent-send").unwrap();
    app.press("id:agent-send").unwrap();
    app.wait_for_within(&format!("id:agent-problem >> text:/{NOT_STOPPED}/"), wait)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    assert_eq!(escapes(&bin), 2);
    wait_round(&mut app, "Stop", wait);

    // Stop again, past the two seconds, and Claude Code stops: the turn
    // ends and the line goes.
    std::thread::sleep(Duration::from_millis(800));
    std::fs::write(bin.join("stops"), "").unwrap();
    app.press("id:agent-send").unwrap();
    wait_round(&mut app, "Send", wait);
    app.wait_for_gone(&format!("text:/{NOT_STOPPED}/"), wait)
        .unwrap();
    assert_eq!(escapes(&bin), 3);

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
