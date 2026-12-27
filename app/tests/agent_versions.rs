//! Versions of a conversation (Juanjose, 2026-12-18, Q1510 C and
//! Q1511–Q1516 A; `docs/design/ai-branches-plan.md`): Ask Again under the
//! latest reply, an edited first message, ‹ 1/2 › where versions part,
//! faded while a turn runs, History's one row and its search, and Remove
//! Version… asked in the row. Against a fresh home, an isolated daemon
//! and the Codex stand-in, on GEO's GSE52778 (airway smooth muscle cells
//! from four human donors). It never contacts a provider.

use std::{os::unix::fs::PermissionsExt as _, process::Stdio, time::Duration};

use nsh_core::{
    element::Root,
    geometry::{px, size},
    platform::Os,
};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use serde_json::Value;

use crate::{common, support};

const HELLO: &str = "Say hello";
const ASK: &str = "How many samples and donors are in samples.csv?";
const FRENCH: &str = "Read samples.csv and list the donors";

fn config<C: nsh_core::element::Component>() -> EngineConfig
where
    C::Props: Default,
{
    let mut config = EngineConfig::new(Root::of::<C>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(2560.0), px(1440.0));
    config
}

fn lines(bin: &std::path::Path, name: &str) -> Vec<Value> {
    std::fs::read_to_string(bin.join(name))
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// The conversation's ⚙ menu, opened and done popping in: a press while
/// it grows can land beside the row.
fn open_actions(app: &mut Headless, wait: Duration) {
    app.press("id:agent-actions").unwrap();
    app.wait_for_within("id:agent-versions-remove-menu", wait)
        .unwrap();
    app.idle(Duration::from_millis(300)).unwrap();
}

/// What the round button says: Send, or Stop while a turn runs.
fn round(s: &nsh_testing::Screen) -> Option<String> {
    s.accessibility(Some("id:agent-send"))
        .ok()
        .flatten()
        .and_then(|button| button.label)
}

/// The round button once it says `label`.
fn press_round(app: &mut Headless, label: &str, wait: Duration) {
    app.wait_until(&format!("the round button to say {label}"), wait, |s| {
        round(s).as_deref() == Some(label) && s.enabled("id:agent-send") == Ok(true)
    })
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    support::click(app, "id:agent-send");
}

fn send(app: &mut Headless, text: &str, wait: Duration) {
    app.type_text("id:agent-composer", text).unwrap();
    press_round(app, "Send", wait);
}

/// Waits until `asked` shows as sent and `button` takes a press. Codex can
/// answer so soon that its reply shows a moment before the message and the
/// turn's end, and the buttons that change versions rest until the end.
fn ready(app: &mut Headless, asked: &str, button: &str, wait: Duration) {
    app.wait_for_within(&format!("id:agent-sent >> text:{asked}"), wait)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.wait_until(&format!("{button} to take a press"), wait, |s| {
        s.press_target(button).is_ok_and(|target| target.is_some())
    })
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
}

/// The arrows' counts down the conversation shown, as "1/2".
fn pagers(app: &mut Headless) -> Vec<String> {
    let screen = app.screen();
    let texts = screen.texts();
    texts
        .iter()
        .filter(|t| {
            t.split_once('/')
                .is_some_and(|(a, b)| a.parse::<usize>().is_ok() && b.parse::<usize>().is_ok())
        })
        .map(|t| t.to_string())
        .collect()
}

#[test]
fn versions_of_a_conversation_are_made_shown_found_and_removed() {
    let (Some(exe), Some(python)) = (support::sandhilld(), common::python()) else {
        return;
    };
    let temp = common::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let home = root.join("home");
    let project = root.join("airway");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let bin = root.join("bin");
    for folder in [&home, &project, &bin] {
        std::fs::create_dir_all(folder).unwrap();
    }
    support::fake_codex(&bin.join("codex"), &python);
    let claude = bin.join("claude");
    std::fs::write(&claude, "#!/bin/sh\nprintf '1.0.0 (test CLI)\\n'\n").unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o700)).unwrap();
    let search = std::env::join_paths([bin.clone()].into_iter().chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
    .unwrap();
    std::fs::write(
        project.join("samples.csv"),
        "run,cell,dex\nSRR1039508,N61311,untrt\nSRR1039509,N61311,trt\n\
         SRR1039512,N052611,untrt\nSRR1039513,N052611,trt\n",
    )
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
    sandhill::init().unwrap();

    let mut app = Headless::start(config::<sandhill::App>()).unwrap();
    let wait = Duration::from_secs(45);
    app.wait_for_within("id:welcome-sidebar", wait).unwrap();
    app.on_open_dialog(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", wait).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_within("id:agent-composer", wait).unwrap();

    send(&mut app, HELLO, wait);
    app.wait_for_within("text:Local agent reply.", wait)
        .unwrap();
    send(&mut app, ASK, wait);
    app.wait_until("two replies", wait, |s| {
        s.count("text:Local agent reply.").unwrap_or(0) == 2
    })
    .unwrap();
    ready(&mut app, ASK, "id:agent-reply-again", wait);
    // One version: no arrows; Ask Again only under the latest reply.
    assert!(!app.screen().matches("id:agent-versions").unwrap());
    assert_eq!(app.screen().count("id:agent-reply-again").unwrap(), 1);

    // Ask Again (Q1511): the latest message again, as version 2, from
    // Codex's thread copied through the turn before it.
    app.press("id:agent-reply-again").unwrap();
    app.wait_for_within("id:agent-versions >> text:2/2", wait)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    ready(&mut app, ASK, "id:agent-versions-previous", wait);
    let forks = lines(&bin, "forks.jsonl");
    assert_eq!(forks.len(), 1, "{forks:?}");
    assert_eq!(forks[0]["lastTurnId"], "test-turn-1");
    assert_eq!(
        app.screen()
            .count(&format!("id:agent-sent >> text:{ASK}"))
            .unwrap(),
        1
    );
    // ‹ shows version 1, the one asked first, and › comes back.
    app.press("id:agent-versions-previous").unwrap();
    app.wait_for_within("id:agent-versions >> text:1/2", wait)
        .unwrap();
    app.press("id:agent-versions-next").unwrap();
    app.wait_for_within("id:agent-versions >> text:2/2", wait)
        .unwrap();

    // The map (Q1510 C): a column at the conversation's right, "2
    // versions" in the title row, the message both share drawn once and
    // each version's own: six dots.
    app.wait_for_within("id:agent-versions-map", wait).unwrap();
    assert!(
        app.screen()
            .matches("id:agent-versions-title-count >> text:2 versions")
            .unwrap()
    );
    assert_eq!(app.screen().count("id:agent-versions-map-dot").unwrap(), 6);
    // Pointing at a dot shows its words (KokonutUI's card).
    app.hover(&format!("label:You asked: {HELLO}")).unwrap();
    app.wait_for_within(&format!("id:agent-versions-map-card >> text:{HELLO}"), wait)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    // A press on version 1's own message shows it, as ‹ does; on version
    // 2's, it comes back.
    app.press(&format!("label:You asked: {ASK} >> nth=0"))
        .unwrap();
    app.wait_for_within("id:agent-versions >> text:1/2", wait)
        .unwrap();
    app.press(&format!("label:You asked: {ASK} >> nth=1"))
        .unwrap();
    app.wait_for_within("id:agent-versions >> text:2/2", wait)
        .unwrap();
    // In a pane under 400 points the map leaves the conversation its
    // width: "2 versions" opens it in a popup, with each version's own
    // message beside it.
    app.set_viewport(size(px(1200.0), px(962.0))).unwrap();
    app.wait_for_gone("id:agent-versions-map", wait).unwrap();
    app.press("id:agent-versions-title-count").unwrap();
    app.wait_for_within("id:agent-versions-map-popup", wait)
        .unwrap();
    assert_eq!(
        app.screen().count("id:agent-versions-map-version").unwrap(),
        2
    );
    app.press(&format!(
        "id:agent-versions-map-version >> text:Version 1: {ASK}"
    ))
    .unwrap();
    app.wait_for_within("id:agent-versions >> text:1/2", wait)
        .unwrap();
    app.wait_for_gone("id:agent-versions-map-popup", wait)
        .unwrap();
    app.press("id:agent-versions-next").unwrap();
    app.wait_for_within("id:agent-versions >> text:2/2", wait)
        .unwrap();
    app.set_viewport(size(px(1470.0), px(956.0))).unwrap();
    app.wait_for_within("id:agent-versions-map", wait).unwrap();

    // While a turn runs, the arrows are faded and do nothing, and Ask
    // Again waits for the reply: a switch never leaves a version working
    // out of sight.
    send(&mut app, "Stream reports", wait);
    app.wait_until("the turn to run", wait, |s| round(s) == Some("Stop".into()))
        .unwrap();
    app.wait_for_within("id:agent-sent >> text:Stream reports", wait)
        .unwrap();
    for arrow in ["id:agent-versions-previous", "id:agent-versions-next"] {
        assert!(app.screen().matches(arrow).unwrap());
        assert_eq!(app.screen().press_target(arrow).unwrap(), None, "{arrow}");
    }
    assert!(!app.screen().matches("id:agent-reply-again").unwrap());
    press_round(&mut app, "Stop", wait);
    app.wait_until("the turn to stop", wait, |s| {
        round(s) == Some("Send".into())
    })
    .unwrap();
    assert!(
        app.screen()
            .press_target("id:agent-versions-previous")
            .unwrap()
            .is_some()
    );

    // The first message edited: a version with a new first message, which
    // Codex starts as a new thread.
    app.hover(&format!("id:agent-transcript >> text:{HELLO}"))
        .unwrap();
    app.press("id:agent-message-edit").unwrap();
    app.wait_for_within(
        "id:agent-versions-edit >> text:Sending makes version 2. Version 1 stays.",
        wait,
    )
    .unwrap();
    app.clear("id:agent-versions-edit-text").unwrap();
    app.type_text("id:agent-versions-edit-text", FRENCH)
        .unwrap();
    app.press("id:agent-versions-edit-send").unwrap();
    app.wait_for_within(&format!("id:agent-sent >> text:{FRENCH}"), wait)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.wait_for_within("id:agent-versions >> text:2/2", wait)
        .unwrap();
    // Codex started the version with a new first message as a new
    // thread, not a copy.
    assert_eq!(lines(&bin, "forks.jsonl").len(), 1);
    assert_eq!(pagers(&mut app), ["2/2"]);
    assert!(!app.screen().matches(&format!("text:{ASK}")).unwrap());

    // History: one row for the conversation, "3 versions" before its
    // state; a search finds words in any version and opens it.
    app.press("id:agent-history").unwrap();
    app.wait_for_within("id:agent-history-item", wait).unwrap();
    assert_eq!(app.screen().count("id:agent-history-item").unwrap(), 1);
    assert!(
        app.screen()
            .matches("id:agent-history-state >> text:3 versions ·")
            .unwrap()
    );
    app.type_text("id:agent-history-search", "Stream reports")
        .unwrap();
    app.wait_for_within("id:agent-history-item", wait).unwrap();
    app.press("id:agent-history-item").unwrap();
    app.wait_for_within(&format!("id:agent-sent >> text:{ASK}"), wait)
        .unwrap();
    app.wait_for_within("text:Stream reports", wait).unwrap();
    assert_eq!(pagers(&mut app), ["1/2", "2/2"]);

    // Remove Version… asks in the row under the message where the version
    // shown parts; Cancel keeps it, Remove takes it out and shows the one
    // beside it.
    open_actions(&mut app, wait);
    app.press("id:agent-versions-remove-menu").unwrap();
    app.wait_for_within(
        "id:agent-versions-remove >> text:Remove version 2 of this message?",
        wait,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.press("id:agent-versions-remove-cancel").unwrap();
    app.wait_for_gone("id:agent-versions-remove", wait).unwrap();
    open_actions(&mut app, wait);
    app.press("id:agent-versions-remove-menu").unwrap();
    app.wait_for_within("id:agent-versions-remove-confirm", wait)
        .unwrap();
    app.press("id:agent-versions-remove-confirm").unwrap();
    app.wait_for_gone("text:Stream reports", wait).unwrap();
    app.wait_for_within(&format!("id:agent-sent >> text:{ASK}"), wait)
        .unwrap();
    assert_eq!(pagers(&mut app), ["1/2"]);
    // History keeps its search: cleared, the conversation has two.
    app.press("id:agent-history").unwrap();
    app.wait_for_within("id:agent-history-search", wait)
        .unwrap();
    app.clear("id:agent-history-search").unwrap();
    app.wait_for_within("id:agent-history-state >> text:2 versions ·", wait)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
