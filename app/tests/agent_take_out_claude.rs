//! After Stop in a Claude Code conversation, the turn taken out through
//! Claude Code's rewind menu by keys, and taken out again whenever
//! Sandhill starts Claude Code again (Juanjose, 2026-12-16, Q1415 B;
//! `docs/design/agent-stop-edit-plan.md`, section 17); and an edited
//! message, or one sent again after Stop, made a version from a copy of
//! the session (2026-12-18, Q1512; `docs/design/ai-branches-plan.md`).
//! Against a fresh home, an isolated daemon and a stand-in Claude Code that
//! draws 2.1.351's menu and, like it, forgets a rewind when it starts again
//! unless a message was sent after it. It never contacts a provider.

#![cfg(target_os = "macos")]

use std::{path::Path, process::Stdio, time::Duration};

use nsh_core::{
    element::Root,
    geometry::{px, size},
    platform::Os,
};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use serde_json::Value;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

const HELLO: &str = "Say hello";
const TIDY: &str = "Tidy the notes, then wait";
const BRIEF: &str = "Tidy the notes briefly";
const COUNT: &str = "Count the genes, then wait";
const BYE: &str = "Say bye";
const SHORT: &str = "Tidy the notes in one line";
const COUNTED: &str = "Count the genes";
const BROUGHT_BACK: &str =
    "Claude Code brought back the turn you took out; take it out again from its row.";

fn config<C: nsh_core::element::Component>() -> EngineConfig
where
    C::Props: Default,
{
    let mut config = EngineConfig::new(Root::of::<C>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(2560.0), px(1440.0));
    config
}

/// What the stand-in has in mind now.
fn mind(bin: &Path) -> Value {
    std::fs::read_to_string(bin.join("state.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null)
}

fn messages(bin: &Path) -> Vec<String> {
    mind(bin)["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

/// What a session's conversation file holds.
fn remembered(bin: &Path, file: &str) -> Vec<String> {
    std::fs::read_to_string(bin.join(file))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn starts(bin: &Path) -> Vec<Vec<String>> {
    std::fs::read_to_string(bin.join("starts.jsonl"))
        .unwrap_or_default()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

/// The keys the stand-in read, in order.
fn keys(bin: &Path) -> Vec<String> {
    std::fs::read_to_string(bin.join("keys.jsonl"))
        .unwrap_or_default()
        .lines()
        .map(|l| {
            let [kind, value]: [String; 2] = serde_json::from_str(l).unwrap();
            if kind == "char" || kind == "paste" {
                value
            } else {
                kind
            }
        })
        .collect()
}

/// What the stand-in saw and the conversation's entries, for a failure.
fn told(bin: &Path, terminals: &Path) -> String {
    let chats: Vec<String> = std::fs::read_dir(terminals)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|dir| std::fs::read_to_string(dir.path().join("chat.jsonl")).ok())
        .collect();
    format!(
        "keys {:?}\nmind {}\nstarts {:?}\nchat {}",
        keys(bin),
        mind(bin),
        starts(bin)
            .iter()
            .map(|a| (a.iter().any(|x| x == "--resume"), a.last().cloned()))
            .collect::<Vec<_>>(),
        chats.join("\n")
    )
}

/// Waits for a condition on files, looking every 100 ms: the harness's
/// own waits look again only when the screen changes.
fn poll(
    app: &mut Headless,
    what: &str,
    wait: Duration,
    mut done: impl FnMut() -> bool,
) -> Result<(), String> {
    let start = std::time::Instant::now();
    while start.elapsed() < wait {
        if done() {
            return Ok(());
        }
        app.wait(Duration::from_millis(100)).unwrap();
    }
    Err(format!("{what} never happened in {} ms", wait.as_millis()))
}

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

fn box_text(app: &mut Headless) -> String {
    app.press("id:agent-composer").unwrap();
    app.press_key("mod+a").unwrap();
    app.press_key("mod+c").unwrap();
    app.screen().clipboard().unwrap_or_default().to_owned()
}

fn send(app: &mut Headless, text: &str, wait: Duration) {
    app.clear("id:agent-composer").unwrap();
    app.type_text("id:agent-composer", text).unwrap();
    wait_round(app, "Send", wait);
    app.press("id:agent-send").unwrap();
}

/// Sends `text`, which runs a step, and stops it.
fn send_and_stop(app: &mut Headless, text: &str, wait: Duration) {
    send(app, text, wait);
    wait_round(app, "Stop", wait);
    app.press("id:agent-send").unwrap();
    app.wait_for_within(
        "id:agent-take-out >> text:This turn stays until you choose.",
        wait,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
}

/// Ends the stand-in as an idle retirement or Stop All would, and waits
/// until the daemon and the app know.
fn end_claude(app: &mut Headless, bin: &Path, terminals: &Path, wait: Duration) {
    let pid = std::fs::read_to_string(bin.join("pid")).unwrap();
    let ended = std::process::Command::new("/bin/kill")
        .args(["-TERM", pid.trim()])
        .status()
        .unwrap();
    assert!(ended.success());
    poll(app, "Claude Code to end", wait, || {
        std::fs::read_dir(terminals)
            .into_iter()
            .flatten()
            .flatten()
            .any(|dir| dir.path().join("exit.json").exists())
    })
    .unwrap_or_else(|err| {
        let ps = std::process::Command::new("/bin/ps")
            .args(["-o", "pid,ppid,stat,command", "-p", pid.trim()])
            .output()
            .unwrap();
        let files: Vec<_> = std::fs::read_dir(terminals)
            .into_iter()
            .flatten()
            .flatten()
            .flat_map(|d| std::fs::read_dir(d.path()).into_iter().flatten().flatten())
            .map(|f| f.path())
            .collect();
        panic!("{err}\n{}\n{files:?}", String::from_utf8_lossy(&ps.stdout))
    });
    app.wait(Duration::from_millis(1500)).unwrap();
}

#[test]
fn claude_code_takes_turns_out_by_keys_and_again_when_it_starts_again() {
    let (Some(exe), Some(python)) = (support::sandhilld(), common::python()) else {
        eprintln!("skipping: build sandhilld and install Python first");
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
    common::write_python_script(
        &bin.join("claude"),
        &python,
        include_str!("fixtures/fake-claude-rewind.py"),
    );
    std::fs::write(
        bin.join("claude.json"),
        serde_json::json!({"daemon": exe, "socket": socket}).to_string(),
    )
    .unwrap();
    std::fs::write(project.join("notes.txt"), "Genes to look at:\n- TP53\n").unwrap();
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
    }
    support::settings_already_asked(&home, &project);
    // Codex turned off: Claude Code is the pane's agent.
    let settings = home.join(sandhill_proto::APP_PATH).join("gpui.json");
    let mut saved: Value =
        serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
    saved["agentsOff"] = serde_json::json!(["codex"]);
    std::fs::write(&settings, saved.to_string()).unwrap();
    sandhill::init().unwrap();
    sandhill::agents::notify::record_instead();

    let mut app = Headless::start(config::<sandhill::App>()).unwrap();
    let wait = Duration::from_secs(45);
    let terminals = state.join("terminals");
    app.wait_for_within("id:welcome-sidebar", wait).unwrap();
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", wait).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_within("id:agent-composer", wait).unwrap();

    send(&mut app, HELLO, wait);
    poll(&mut app, "Claude Code to answer", wait, || {
        messages(&bin) == [HELLO]
    })
    .unwrap();

    // Stop, then Remove: Sandhill opens Claude Code's rewind menu, goes up
    // to the stopped message, restores the conversation and clears Claude
    // Code's input line; nothing goes in the box.
    send_and_stop(&mut app, TIDY, wait);
    app.press("id:agent-take-out-remove").unwrap();
    app.wait_for_within("id:agent-take-out-confirm", wait)
        .unwrap();
    app.press("id:agent-take-out-confirm").unwrap();
    app.wait_for_gone(&format!("id:agent-transcript >> text:{TIDY}"), wait)
        .unwrap_or_else(|err| {
            panic!(
                "{err}\n{:?}\n{}",
                app.screen().texts(),
                told(&bin, &terminals)
            )
        });
    assert!(
        app.screen()
            .matches("id:agent-taken-out >> text:Took out the stopped turn.")
            .unwrap()
    );
    assert_eq!(messages(&bin), [HELLO]);
    assert_eq!(mind(&bin)["input"], "");
    assert_eq!(
        mind(&bin)["chose"],
        serde_json::json!(["Restore conversation"])
    );
    let pressed = keys(&bin);
    let opened = pressed.iter().position(|k| k == "/rewind").unwrap();
    assert_eq!(
        pressed[opened..opened + 5],
        ["/rewind", "enter", "up", "enter", "enter"]
    );
    assert_eq!(pressed.last().map(String::as_str), Some("clear"));
    assert_eq!(box_text(&mut app), "");

    // Claude Code ends with nothing sent since: it would have the turn
    // back. The next message starts it again without the message, the
    // turn is taken out again first, then the message goes.
    end_claude(&mut app, &bin, &terminals, wait);
    send(&mut app, BRIEF, wait);
    poll(
        &mut app,
        "the next message to reach Claude Code",
        wait,
        || messages(&bin) == [HELLO, BRIEF],
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}\n{:?}", messages(&bin), app.screen().texts()));
    let all = starts(&bin);
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(all[1].iter().any(|a| a == "--resume"));
    assert!(!all[1].iter().any(|a| a == BRIEF), "{:?}", all[1]);
    assert_eq!(
        mind(&bin)["chose"],
        serde_json::json!(["Restore conversation"])
    );

    // Stop and Remove again: nothing goes in the box.
    send_and_stop(&mut app, COUNT, wait);
    app.press("id:agent-take-out-remove").unwrap();
    app.wait_for_within("id:agent-take-out-confirm", wait)
        .unwrap();
    app.press("id:agent-take-out-confirm").unwrap();
    app.wait_for_gone(&format!("id:agent-transcript >> text:{COUNT}"), wait)
        .unwrap();
    poll(&mut app, "the turn to leave Claude Code", wait, || {
        messages(&bin) == [HELLO, BRIEF]
    })
    .unwrap();
    assert_eq!(box_text(&mut app), "");

    // Started again, its menu not as expected: said plainly, the turn
    // shows again with its row, and the message stays in the box.
    std::fs::write(bin.join("odd"), "").unwrap();
    end_claude(&mut app, &bin, &terminals, wait);
    send(&mut app, BYE, wait);
    app.wait_for_within(&format!("text:{BROUGHT_BACK}"), wait)
        .unwrap_or_else(|err| {
            panic!(
                "{err}\n{:?}\n{}",
                app.screen().texts(),
                told(&bin, &terminals)
            )
        });
    app.wait_for_within("text:Your message wasn't sent.", wait)
        .unwrap();
    assert_eq!(messages(&bin), [HELLO, BRIEF, COUNT]);
    assert_eq!(mind(&bin)["escapes_at_prompt"], 0);
    assert!(
        app.screen()
            .matches(&format!("id:agent-transcript >> text:{COUNT}"))
            .unwrap()
    );
    assert!(app.screen().matches("id:agent-take-out-remove").unwrap());
    assert_eq!(box_text(&mut app), BYE);

    // Edit on an earlier message makes a version (2026-12-18, Q1512):
    // Claude Code resumes a copy of the session (`--fork-session`),
    // Sandhill takes the message and the turns after it out of the copy by
    // its rewind menu's keys, then sends the new words. The conversation
    // it came from keeps them.
    std::fs::remove_file(bin.join("odd")).unwrap();
    end_claude(&mut app, &bin, &terminals, wait);
    let before = starts(&bin).len();
    app.clear("id:agent-composer").unwrap();
    app.hover(&format!("id:agent-transcript >> text:{BRIEF}"))
        .unwrap();
    app.press("id:agent-message-edit").unwrap();
    app.wait_for_within(
        "id:agent-versions-edit >> text:Sending makes version 2. Version 1 stays.",
        wait,
    )
    .unwrap();
    app.clear("id:agent-versions-edit-text").unwrap();
    app.type_text("id:agent-versions-edit-text", SHORT).unwrap();
    app.press("id:agent-versions-edit-send").unwrap();
    poll(
        &mut app,
        "the version's message to reach Claude Code",
        wait,
        || messages(&bin) == [HELLO, SHORT],
    )
    .unwrap_or_else(|err| {
        panic!(
            "{err}\n{:?}\n{}",
            app.screen().texts(),
            told(&bin, &terminals)
        )
    });
    let started = starts(&bin);
    assert_eq!(started.len(), before + 1);
    let last = started.last().unwrap();
    assert!(last.iter().any(|a| a == "--resume"));
    assert!(last.iter().any(|a| a == "--fork-session"));
    assert!(!last.iter().any(|a| a == SHORT));
    assert_eq!(remembered(&bin, "memory.json"), [HELLO, BRIEF, COUNT]);
    assert_eq!(remembered(&bin, "memory-fork-1.json"), [HELLO, SHORT]);
    app.wait_for_within("id:agent-versions >> text:2/2", wait)
        .unwrap();
    assert_eq!(box_text(&mut app), "");

    // Stop, then Edit and Resend, in the version: the stopped turn stays
    // as version 1 of its message, and the words sent again are version 2.
    send_and_stop(&mut app, COUNT, wait);
    app.press("id:agent-take-out-resend").unwrap();
    app.wait_for_within("id:agent-versions-edit-text", wait)
        .unwrap();
    app.clear("id:agent-versions-edit-text").unwrap();
    app.type_text("id:agent-versions-edit-text", COUNTED)
        .unwrap();
    app.press("id:agent-versions-edit-send").unwrap();
    poll(
        &mut app,
        "the message sent again to reach Claude Code",
        wait,
        || messages(&bin) == [HELLO, SHORT, COUNTED],
    )
    .unwrap_or_else(|err| {
        panic!(
            "{err}\n{:?}\n{}",
            app.screen().texts(),
            told(&bin, &terminals)
        )
    });
    assert_eq!(
        remembered(&bin, "memory-fork-1.json"),
        [HELLO, SHORT, COUNT]
    );
    assert_eq!(
        remembered(&bin, "memory-fork-2.json"),
        [HELLO, SHORT, COUNTED]
    );
    app.wait_for_within(&format!("id:agent-sent >> text:{COUNTED}"), wait)
        .unwrap();
    // Both messages where it parts have their arrows: the edited one and
    // the one sent again.
    app.wait_until("two messages with versions", wait, |s| {
        s.count("id:agent-versions-count-here").unwrap_or(0) == 2
    })
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
