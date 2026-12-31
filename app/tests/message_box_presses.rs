//! Presses on the message box's row of pills (the model pill, Stop and
//! Send) land while a conversation's reports stream in a few milliseconds
//! apart: the row keeps its parts and only what they show follows the
//! reports. Before, every report and every key typed made the row again,
//! and a press that reached a pill just replaced was lost (the full test
//! run lost a press on Send that way). So do the cards' buttons in the
//! conversation, a conversation that begins leaves the list of
//! conversations open, and Send waits for the turn of the message just sent
//! (Juanjose, 2026-12-25). Against a fresh home, an isolated
//! daemon and a Codex stand-in; it never contacts a provider.

use std::{
    path::Path,
    process::Stdio,
    time::{Duration, Instant},
};

use nsh_core::{
    element::Root,
    geometry::{px, size},
    platform::Os,
};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;

use crate::{common, support};

fn config<C: nsh_core::element::Component>() -> EngineConfig
where
    C::Props: Default,
{
    let mut config = EngineConfig::new(Root::of::<C>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(1650.0), px(962.0));
    config
}

#[test]
fn presses_land_while_reports_stream_in() {
    let (Some(exe), Some(python)) = (support::sandhilld(), common::python()) else {
        return;
    };
    let temp = common::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let home = root.join("home");
    let project = root.join("project");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let bin = root.join("bin");
    for folder in [&home, &project, &bin, &project.join(".sandhill")] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let codex = bin.join("codex");
    support::fake_codex(&codex, &python);
    let search = std::env::join_paths([bin.clone()].into_iter().chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
    .unwrap();
    std::fs::write(
        project.join(".sandhill/project.toml"),
        "[kernels]\npython = \"python3\"\n",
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
    // For whatever should appear. A press that lands shows, however long a
    // slow Mac takes to draw it; a lost one never does.
    let wait = Duration::from_secs(45);
    app.wait_for_within("id:welcome-sidebar", wait).unwrap();
    app.on_open_dialog(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", wait).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_within("id:agent-composer", wait).unwrap();

    // The header's buttons keep their views, whatever comes and goes beside
    // them: a press on Conversations as a turn began or ended reached the
    // button next to it.
    let buttons = ["id:agent-new", "id:agent-history"];
    let header = |app: &Headless| buttons.map(|b| app.screen().id(b).unwrap());
    let first = header(&app);
    let stay = |app: &Headless, when: &str| {
        assert_eq!(header(app), first, "the header's buttons moved {when}");
    };

    // The list of conversations, opened just after the first message went,
    // stays open as that conversation begins: the daemon is held still until
    // the list shows, and Codex is slow to start.
    let slow = bin.join("slow-start");
    std::fs::write(&slow, "").unwrap();
    app.type_text("id:agent-composer", "Stream reports")
        .unwrap();
    let daemon = serve.id() as i32;
    // SAFETY: plain signals to this test's own daemon.
    unsafe { libc::kill(daemon, libc::SIGSTOP) };
    app.press_key("enter").unwrap();
    app.press("id:agent-history").unwrap();
    app.wait_for_within("id:agent-history-search", wait)
        .unwrap();
    unsafe { libc::kill(daemon, libc::SIGCONT) };
    app.wait_for_within("id:agent-history-item", wait)
        .unwrap_or_else(|err| {
            panic!(
                "the list closed by itself: {err}\n{:?}",
                app.screen().texts()
            )
        });
    stay(&app, "as the list opened");
    app.press("id:agent-history").unwrap();
    app.wait_for_within("id:agent-composer", wait).unwrap();

    // Until that message's turn shows, Send takes no press: one would reach
    // the Stop that takes its place, and stop the turn just begun.
    app.type_text("id:agent-composer", "Say more").unwrap();
    assert_eq!(
        app.screen().enabled("id:agent-send"),
        Ok(false),
        "Send can be pressed before the last message's turn shows"
    );
    std::fs::remove_file(&slow).unwrap();
    app.wait_for_within("label:Stop", wait).unwrap();
    stay(&app, "as a turn began");
    app.clear("id:agent-composer").unwrap();

    // The turn runs while Codex's reports stream in.
    app.wait_for_within("id:agent-context", wait).unwrap();

    // The box keeps its parts while the reports move the ring: each pill
    // is the same view, showing what changed. How full the conversation is
    // reads "46% of context" on the tray's line (Juanjose, 2026-12-18,
    // Q1468).
    let pills = [
        "id:agent-add",
        "id:agent-mode",
        "id:agent-code-target",
        "id:agent-context",
        "id:agent-model",
        "id:agent-send",
    ];
    let views = |app: &Headless| pills.map(|pill| app.screen().id(pill).unwrap());
    let before = views(&app);
    // Each report is waited for by itself, and no time is set for them all:
    // a slow Mac takes long over a hundred.
    for percents in [15, 10] {
        for _ in 0..percents {
            next_report(&mut app, &state, ring);
        }
        assert_eq!(
            views(&app),
            before,
            "the row of pills was made again while the ring reached {:?}",
            ring(&app)
        );
    }

    // Each press on the model pill opens or closes its popup.
    for round in 0..5 {
        app.press("id:agent-model").unwrap();
        app.wait_for_within("id:model-picker", wait)
            .unwrap_or_else(|err| panic!("round {round}: the press to open was lost: {err}"));
        app.press("id:agent-model").unwrap();
        app.wait_for_gone("id:model-picker", wait)
            .unwrap_or_else(|err| panic!("round {round}: the press to close was lost: {err}"));
    }

    // Stop stops the turn, and turns back into Send in place; the reports
    // go on.
    let stop = app.screen().id("id:agent-send").unwrap();
    support::click(&mut app, "id:agent-send");
    app.wait_for_within("label:Send", wait)
        .unwrap_or_else(|err| panic!("the press on Stop was lost: {err}"));
    assert_eq!(
        app.screen().id("id:agent-send").unwrap(),
        stop,
        "Stop was made again as Send"
    );
    stay(&app, "as a turn ended");
    stays(&mut app, &state, "id:agent-take-out-resend", ring);

    // An answer shows a moment before its turn ends, and until then the
    // button is Stop.
    let ended = |app: &mut Headless| {
        app.wait_for_within("label:Send", wait)
            .unwrap_or_else(|err| panic!("the turn never ended: {err}"));
    };

    // Send sends what was just typed, each time; typing doesn't make the
    // row again either.
    for (n, words) in ["Say hello", "Say hello again", "One more"]
        .iter()
        .enumerate()
    {
        ended(&mut app);
        let send = app.screen().id("id:agent-send").unwrap();
        app.type_text("id:agent-composer", words).unwrap();
        assert_eq!(
            app.screen().id("id:agent-send").unwrap(),
            send,
            "typing {words:?} made Send again"
        );
        support::click(&mut app, "id:agent-send");
        app.wait_until(&format!("reply {}", n + 1), wait, |s| {
            s.count("text:Local agent reply.") == Ok(n + 1)
        })
        .unwrap_or_else(|err| panic!("the press on Send for {words:?} was lost: {err}"));
    }

    // The buttons of the conversation's cards stay the same views too, and
    // take their presses: a suggestion for the project notes, a failed
    // turn, a question.
    let say = |app: &mut Headless, words: &str| {
        ended(app);
        app.type_text("id:agent-composer", words).unwrap();
        app.press_key("enter").unwrap();
    };
    say(&mut app, "Note the dexamethasone comparison");
    stays(&mut app, &state, "id:agent-notes-add", ring);
    app.press("id:agent-notes-dismiss").unwrap();
    app.wait_for_gone("id:agent-notes-card", wait)
        .unwrap_or_else(|err| panic!("the press on Dismiss was lost: {err}"));
    say(&mut app, "Fail this turn");
    stays(&mut app, &state, "id:agent-try-again", ring);
    say(&mut app, "Install apeglm");
    stays(&mut app, &state, "id:agent-ask-main", ring);
    app.press("id:agent-ask-main").unwrap();
    app.wait_for_within("text:Installed apeglm.", wait)
        .unwrap_or_else(|err| panic!("the press on Allow once was lost: {err}"));

    say(&mut app, "Ask me a question");
    app.wait_for_within("id:agent-question-option", wait)
        .unwrap();
    support::above_message_box(&mut app, "id:agent-question-option", wait);
    app.press("id:agent-question-option").unwrap();
    stays(&mut app, &state, "id:agent-answer-question", ring);
    app.press("id:agent-answer-question").unwrap();
    app.wait_for_within("text:Got your answer: Bar", wait)
        .unwrap_or_else(|err| panic!("the press on Answer was lost: {err}"));

    // A step stays as the next one comes.
    say(
        &mut app,
        "Page tool notes_read {} | notes_read {} | notes_read {}",
    );
    let steps = |app: &mut Headless, n: usize| {
        app.wait_until(&format!("{n} steps"), wait, |s| {
            s.count("id:agent-step") == Ok(n)
        })
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
        app.screen().id("id:agent-step >> nth=0").unwrap()
    };
    let first = steps(&mut app, 1);
    let next = || std::fs::write(bin.join("go-on"), "").unwrap();
    next();
    assert_eq!(steps(&mut app, 2), first, "the first step was made again");
    next();
    app.wait_for_within("label:Send", wait).unwrap();

    // And in what opens from the pane: how full the conversation is, the
    // modes, and the list of conversations.
    for (opens, button) in [
        ("id:agent-context", "id:ctx-compact"),
        ("id:agent-mode", "id:agent-mode-item >> nth=0"),
    ] {
        app.press(opens).unwrap();
        stays(&mut app, &state, button, ring);
        app.press(opens).unwrap();
        app.wait_for_gone(button, wait).unwrap();
    }
    app.press("id:agent-history").unwrap();
    stays(&mut app, &state, "id:agent-history-item", |_| kept(&state));
    app.press("id:agent-history-item").unwrap();
    app.wait_for_gone("id:agent-history-search", wait)
        .unwrap_or_else(|err| panic!("the press on the conversation was lost: {err}"));

    // The reports stop.
    app.type_text("id:agent-composer", "Stop streaming")
        .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("text:Quiet now.", wait).unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}

/// What stands at `selector` is still the same view after a few more
/// reports: one made again with each loses a press that comes just then.
/// `used` says what the last report told; the daemon's record is in `state`.
fn stays(
    app: &mut Headless,
    state: &Path,
    selector: &str,
    used: impl Fn(&Headless) -> Option<String>,
) {
    let wait = Duration::from_secs(45);
    app.wait_for_within(selector, wait)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    let before = app.screen().id(selector).unwrap();
    for _ in 0..3 {
        next_report(app, state, &used);
    }
    assert_eq!(
        app.screen().id(selector).unwrap(),
        before,
        "{selector} was made again as reports came in"
    );
}

/// Waits until `used` tells something new: a report came, and shows.
fn next_report(app: &mut Headless, state: &Path, used: impl Fn(&Headless) -> Option<String>) {
    let wait = Duration::from_secs(45);
    let (last, start) = (used(app), Instant::now());
    while used(app) == last {
        assert!(
            start.elapsed() < wait,
            "no report came for {wait:?}: {last:?} shown, {:?} in the record",
            kept(state)
        );
        app.wait(Duration::from_millis(20)).unwrap();
    }
}

/// How full the tray's line says the conversation is.
fn ring(app: &Headless) -> Option<String> {
    let mut said = app.screen().texts().into_iter();
    said.find(|text| text.ends_with("% of context"))
        .map(str::to_owned)
}

/// The tokens of the last report the daemon kept, where no line says how
/// full the conversation is.
fn kept(state: &Path) -> Option<String> {
    let folder = std::fs::read_dir(state.join("terminals")).ok()?;
    let mut reports = folder.flatten().filter_map(|conversation| {
        let report = std::fs::read(conversation.path().join("agent.json")).ok()?;
        let report: serde_json::Value = serde_json::from_slice(&report).ok()?;
        Some(report["status"]["last"]["input"].as_u64()?.to_string())
    });
    reports.next()
}
