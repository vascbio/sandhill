//! The model and effort popup (Juanjose, 2026-11-27: direction B of
//! `docs/design/ui/model-picker/picker-page.html`), opened from the model
//! pill and from "/model", against a fresh home, an isolated daemon and a
//! Codex stand-in that lists models with five, six, four, three and no
//! levels. It never contacts a provider.

#![cfg(target_os = "macos")]

use std::{
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

use nsh_core::{
    element::Root,
    geometry::{px, size},
    platform::Os,
};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

fn sandhilld() -> Option<PathBuf> {
    let path = std::env::var_os("SANDHILL_DAEMON")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/debug/sandhilld")
        });
    path.exists().then_some(path)
}

fn python() -> Option<PathBuf> {
    let result = Command::new("python3")
        .args(["-c", "import sys; print(sys.executable)"])
        .output()
        .ok()?;
    result
        .status
        .success()
        .then(|| PathBuf::from(String::from_utf8_lossy(&result.stdout).trim()))
}

/// Codex's model list (`model/list`'s `data`): GPT-6.2-Sol is its default
/// and stops at Max, GPT-6.1 Terra comes with a space, one model has no
/// levels and one is hidden.
fn codex_models() -> serde_json::Value {
    let model = |id: &str, name: &str, efforts: &[&str], default: bool| {
        json!({"id": id, "model": id, "displayName": name, "isDefault": default,
            "defaultReasoningEffort": if efforts.is_empty() { None } else { Some("medium") },
            "supportedReasoningEfforts": efforts.iter()
                .map(|e| json!({"reasoningEffort": e})).collect::<Vec<_>>()})
    };
    let mut hidden = model("gpt-hidden", "Hidden Model", &["low"], false);
    hidden["hidden"] = json!(true);
    json!([
        model(
            "gpt-6.2-sol",
            "GPT-6.2-Sol",
            &["low", "medium", "high", "xhigh", "max"],
            true
        ),
        model(
            "gpt-6.2-astra",
            "GPT-6.2-Astra",
            &["none", "minimal", "low", "medium", "high", "xhigh"],
            false
        ),
        model(
            "gpt-6.1-terra",
            "GPT-6.1 Terra",
            &["low", "medium", "high", "xhigh"],
            false
        ),
        model(
            "gpt-5.6-luna",
            "GPT-5.6-Luna",
            &["low", "medium", "high"],
            false
        ),
        model("gpt-5.6-mini", "GPT-5.6-Mini", &[], false),
        hidden,
    ])
}

fn config<C: nsh_core::element::Component>() -> EngineConfig
where
    C::Props: Default,
{
    let mut config = EngineConfig::new(Root::of::<C>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(1650.0), px(962.0));
    config
}

/// Waits until `selector` matches `n` views.
fn wait_count(app: &mut Headless, selector: &str, n: usize, wait: Duration) {
    app.wait_until(&format!("{n} views of {selector}"), wait, |s| {
        s.count(selector) == Ok(n)
    })
    .unwrap();
}

/// The level the check is on, in the levels column.
fn checked_level(app: &Headless) -> Option<&'static str> {
    [
        "None",
        "Minimal",
        "Low",
        "Medium",
        "High",
        "Extra high",
        "Max",
    ]
    .into_iter()
    .find(|name| {
        app.screen()
            .matches(&format!(
                "id:model-picker-levels >> label:{name} >> id:agent-effort-check"
            ))
            .unwrap()
    })
}

#[test]
fn the_model_popup_lists_models_beside_their_levels() {
    let (Some(exe), Some(python)) = (sandhilld(), python()) else {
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
    for folder in [&home, &project, &bin, &project.join(".sandhill")] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let codex = bin.join("codex");
    std::fs::write(
        &codex,
        format!(
            "#!{}\n{}",
            python.display(),
            include_str!("fixtures/fake-codex.py")
        ),
    )
    .unwrap();
    std::fs::set_permissions(&codex, std::fs::Permissions::from_mode(0o700)).unwrap();
    let claude = bin.join("claude");
    std::fs::write(&claude, "#!/bin/sh\nprintf '1.0.0 (test CLI)\\n'\n").unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o700)).unwrap();
    let search = std::env::join_paths([bin.clone()].into_iter().chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
    .unwrap();
    // Favourites: Opus 5.5 and one Codex no longer offers.
    let app_folder = home.join(sandhill_proto::APP_PATH);
    std::fs::create_dir_all(&app_folder).unwrap();
    write_json(
        &app_folder.join("gpui.json"),
        json!({"favouriteModels": ["claude:claude-opus-5-5", "codex:gpt-5.5-sol"]}),
    );
    // A second Codex account, and a third signed out.
    let accounts = home.join(sandhill_proto::ACCOUNTS_PATH);
    for (slug, name) in [("lab", "Lab"), ("teaching", "Teaching")] {
        std::fs::create_dir_all(accounts.join("codex").join(slug)).unwrap();
        write_json(
            &accounts.join("codex").join(slug).join("account.json"),
            json!({"id": format!("codex:{slug}"), "kind": "codex", "name": name,
                "method": "login", "default": false}),
        );
    }
    write_json(
        &accounts.join("snapshots.json"),
        json!({"codex:teaching": {"signed_in": false}}),
    );
    std::fs::write(
        project.join(".sandhill/project.toml"),
        "[kernels]\npython = \"python3\"\n",
    )
    .unwrap();
    let log = std::fs::File::create(root.join("daemon.log")).unwrap();
    let mut serve = Command::new(&exe)
        .arg("--state-dir")
        .arg(&state)
        .arg("serve")
        .env("HOME", &home)
        .env("PATH", search)
        .env("CODEX_HOME", home.join("codex"))
        .env("CLAUDE_CONFIG_DIR", home.join("claude"))
        .env("FAKE_CODEX_MODELS", codex_models().to_string())
        .env_remove("OPENAI_API_KEY")
        .env_remove("ANTHROPIC_API_KEY")
        .stdin(Stdio::null())
        .stderr(log)
        .spawn()
        .unwrap();
    support::wait_for_daemon(&socket, &mut serve);
    // This is the only test in its process.
    unsafe {
        std::env::set_var("HOME", &home);
        std::env::set_var("SANDHILL_DAEMON", &exe);
        std::env::set_var("SANDHILL_SOCKET", &socket);
        std::env::set_var("SANDHILL_STATE_DIR", &state);
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();

    let mut app = Headless::start(config::<sandhill::App>()).unwrap();
    let wait = Duration::from_secs(45);
    app.wait_for_within("text:File → Open Folder… (⌘O) to open a project.", wait)
        .unwrap();
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", wait).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_within("id:agent-composer", wait).unwrap();

    // The pill opens one list: Favorites, then Claude Code and Codex,
    // each model in its agent's order, beside the chosen model's levels.
    app.press("id:agent-model").unwrap();
    app.wait_for_within("id:model-picker", wait).unwrap();
    app.wait_for_within("id:model-picker-models >> text:GPT-6.2-Astra", wait)
        .unwrap();
    let list = "id:model-picker-models";
    for words in ["Favorites", "Claude Code", "Codex", "Opus 5.5", "Haiku 5.5"] {
        assert!(
            app.screen()
                .matches(&format!("{list} >> text:{words}"))
                .unwrap(),
            "{words}"
        );
    }
    // Codex's name with a space is written like its ID; the hidden model
    // isn't offered.
    assert!(
        app.screen()
            .matches(&format!("{list} >> text:GPT-6.1-Terra"))
            .unwrap()
    );
    assert!(!app.screen().shows("GPT-6.1 Terra"));
    assert!(!app.screen().shows("Hidden Model"));
    // Codex starts with GPT-6.2-Sol: "Default", and the check on it with
    // nothing picked; it stops at Max.
    assert!(
        app.screen()
            .matches(&format!("{list} >> text:Default"))
            .unwrap()
    );
    wait_count(&mut app, "id:agent-effort-option", 5, wait);
    assert_eq!(checked_level(&app), Some("Medium"));
    assert!(
        app.screen()
            .matches("id:model-picker-levels >> text:Max")
            .unwrap()
    );
    // A favourite Codex no longer offers: its ID, faint, "Not offered now";
    // it can't be picked.
    assert!(
        app.screen()
            .matches(&format!("{list} >> text:Not offered now"))
            .unwrap()
    );
    assert!(
        app.screen()
            .matches(&format!("{list} >> text:gpt-5.5-sol"))
            .unwrap()
    );
    app.press("label:gpt-5.5-sol").ok();
    wait_count(&mut app, "id:agent-effort-option", 5, wait);
    // The account row names the account; it opens the accounts in place.
    app.wait_for_within("id:agent-account >> text:Codex account", wait)
        .unwrap();
    assert!(
        app.screen()
            .matches("id:agent-account >> text:Default")
            .unwrap()
    );

    // Picking a model keeps the popup open with its levels: six, three,
    // and none.
    app.press("label:GPT-6.2-Astra").unwrap();
    wait_count(&mut app, "id:agent-effort-option", 6, wait);
    assert!(app.screen().matches("id:model-picker").unwrap());
    assert!(
        app.screen()
            .matches("id:model-picker-levels >> text:Minimal")
            .unwrap()
    );
    app.press("label:GPT-5.6-Luna").unwrap();
    wait_count(&mut app, "id:agent-effort-option", 3, wait);
    app.press("label:GPT-5.6-Mini").unwrap();
    app.wait_for_within("text:Codex sets its own effort.", wait)
        .unwrap();
    wait_count(&mut app, "id:agent-effort-option", 0, wait);
    // The pill shows no bars for a model with no levels.
    assert!(
        !app.screen()
            .matches("id:agent-model >> id:agent-effort-ticks")
            .unwrap()
    );
    // A level's pick closes the popup; the pill's bars show it.
    app.press("label:GPT-6.2-Sol").unwrap();
    wait_count(&mut app, "id:agent-effort-option", 5, wait);
    app.press("label:High").unwrap();
    app.wait_for_gone("id:model-picker", wait).unwrap();
    app.wait_for_within("id:agent-model >> id:agent-effort-ticks", wait)
        .unwrap();
    app.press("id:agent-model").unwrap();
    app.wait_for_within("id:model-picker", wait).unwrap();
    wait_count(&mut app, "id:agent-effort-option", 5, wait);
    assert_eq!(checked_level(&app), Some("High"));

    // A star adds a favourite without picking it; the star takes it off.
    let terra = "id:agent-model-option >> text:GPT-6.1-Terra";
    assert_eq!(app.screen().count(terra).unwrap(), 1);
    let stars = app.screen().count("id:agent-toggle-favourite").unwrap();
    let middle = |app: &Headless, selector: &str| {
        let b = app.screen().layout(selector).unwrap().unwrap().bounds;
        b.origin.y.0 + b.size.height.0 / 2.0
    };
    let star = (0..stars)
        .find(|i| {
            (middle(&app, &format!("id:agent-toggle-favourite >> nth={i}")) - middle(&app, terra))
                .abs()
                < 4.0
        })
        .expect("GPT-6.1-Terra's star");
    app.hover(terra).unwrap();
    app.press(&format!("id:agent-toggle-favourite >> nth={star}"))
        .unwrap();
    wait_count(&mut app, terra, 2, wait);
    assert_eq!(checked_level(&app), Some("High"));
    let saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(app_folder.join("gpui.json")).unwrap()).unwrap();
    assert!(
        saved["favouriteModels"]
            .as_array()
            .unwrap()
            .contains(&json!("codex:gpt-6.1-terra"))
    );

    // The account row opens the accounts in place: the one used checked,
    // the one for new chats named, one signed out faint; back returns.
    app.press("id:agent-account").unwrap();
    app.wait_for_within("id:model-picker-accounts >> text:Codex accounts", wait)
        .unwrap();
    for words in [
        "Lab",
        "Teaching",
        "Default for new chats",
        "Sign in on Agents",
        "Manage Accounts…",
    ] {
        assert!(
            app.screen()
                .matches(&format!("id:model-picker-accounts >> text:{words}"))
                .unwrap(),
            "{words}"
        );
    }
    assert!(
        !app.screen()
            .shows("Switching keeps this conversation: it resumes on the other account.")
    );
    app.press("id:agent-accounts-back").unwrap();
    app.wait_for_within("id:model-picker-models", wait).unwrap();
    // Escape closes, keeping what was picked.
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:model-picker", wait).unwrap();

    // "/model" opens the popup (no chip), the keyboard on the chosen model:
    // ↓ and Return pick the next model and stay; → goes to its levels, ↓
    // and Return pick a level and close.
    app.type_text("id:agent-composer", "/mod").unwrap();
    app.wait_for_within("id:agent-mention-item", wait).unwrap();
    assert!(
        app.screen()
            .matches("id:agent-mention-item >> text:model")
            .unwrap()
    );
    app.press_key("enter").unwrap();
    app.wait_for_within("id:model-picker", wait).unwrap();
    assert!(!app.screen().matches("id:agent-refs").unwrap());
    wait_count(&mut app, "id:agent-effort-option", 5, wait);
    app.press_key("down").unwrap();
    app.press_key("enter").unwrap();
    wait_count(&mut app, "id:agent-effort-option", 6, wait);
    assert!(app.screen().matches("id:model-picker").unwrap());
    app.press_key("right").unwrap();
    app.press_key("down").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_gone("id:model-picker", wait).unwrap();
    // The box kept the caret and nothing was sent.
    assert!(!app.screen().matches("id:agent-transcript").unwrap());
    app.press("id:agent-model").unwrap();
    app.wait_for_within("id:model-picker", wait).unwrap();
    wait_count(&mut app, "id:agent-effort-option", 6, wait);
    // GPT-6.2-Astra (the model after Sol), at the level after Medium.
    assert_eq!(checked_level(&app), Some("High"));

    // The list opens with the chosen model in view: the last of Codex's.
    app.press("label:GPT-5.6-Mini").unwrap();
    app.wait_for_within("text:Codex sets its own effort.", wait)
        .unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:model-picker", wait).unwrap();
    app.press("id:agent-model").unwrap();
    app.wait_for_within("id:model-picker", wait).unwrap();
    app.wait_for_within("id:agent-model-check", wait).unwrap();
    let bounds = |app: &Headless, selector: &str| {
        app.screen()
            .layout(selector)
            .unwrap()
            .unwrap_or_else(|| panic!("{selector}"))
            .bounds
    };
    let shown = bounds(&app, "id:model-picker-models");
    let check = bounds(&app, "id:agent-model-check");
    assert!(
        check.origin.y.0 >= shown.origin.y.0
            && check.origin.y.0 + check.size.height.0 <= shown.origin.y.0 + shown.size.height.0,
        "{check:?} in {shown:?}"
    );

    // Another agent's model starts a new conversation with it.
    app.press("label:Sonnet 5.5").unwrap();
    app.wait_for_within("id:agent-account >> text:Claude Code account", wait)
        .unwrap();
    wait_count(&mut app, "id:agent-effort-option", 5, wait);
    app.press("label:GPT-6.2-Sol").unwrap();
    app.wait_for_within("id:agent-account >> text:Codex account", wait)
        .unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:model-picker", wait).unwrap();

    // In a Codex conversation, Claude Code's models are faint and say why;
    // the accounts say what switching does.
    app.type_text("id:agent-composer", "Say hello").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("text:Local agent reply.", wait)
        .unwrap();
    // The row of pills is made again with each report of the conversation
    // (the context ring joins it, Stop turns back into Send), and a press
    // that reaches a pill just replaced is lost: once the turn has ended,
    // press until the popup shows.
    app.wait_for_within("id:agent-context", wait).unwrap();
    app.wait_for_within("label:Send", wait).unwrap();
    open_popup(&mut app);
    app.wait_for_within(
        "text:Claude Code needs a new conversation; this one is with Codex.",
        wait,
    )
    .unwrap();
    app.press("label:Haiku 5.5").ok();
    app.wait_for_within("id:agent-account >> text:Codex account", wait)
        .unwrap();
    assert!(app.screen().matches("id:model-picker").unwrap());
    app.press("id:agent-account").unwrap();
    app.wait_for_within(
        "text:Switching keeps this conversation: it resumes on the other account.",
        wait,
    )
    .unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:model-picker", wait).unwrap();

    drop(app);
    support::stop_app_daemons(&state);
    let _ = serve.kill();
    let _ = serve.wait();
}

/// Presses the model pill until the popup shows, three times at most: a
/// press can reach a row of pills that the conversation's latest report
/// has just replaced, and is then lost (not a second press that closes it:
/// each is made only while the popup isn't showing).
fn open_popup(app: &mut Headless) {
    for _ in 0..3 {
        if !app.screen().matches("id:model-picker").unwrap() {
            app.press("id:agent-model").unwrap();
        }
        if app
            .wait_for_within("id:model-picker", Duration::from_secs(5))
            .is_ok()
        {
            return;
        }
    }
    panic!("the model popup didn't open");
}

fn write_json(path: &Path, value: serde_json::Value) {
    std::fs::write(path, value.to_string()).unwrap();
}
