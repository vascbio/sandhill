//! The model and effort popup (Juanjose, 2026-11-27: built as drawn on
//! `docs/design/ui/model-picker-2/picker-page.html`), opened from the
//! model pill and from "/model", against a fresh home, an isolated daemon
//! and a Codex stand-in that lists models with five, six, four, three and
//! no levels, and an older Sol. It never contacts a provider.

#![cfg(target_os = "macos")]

use std::{os::unix::fs::PermissionsExt as _, path::Path, process::Stdio, time::Duration};

use nsh_core::{
    element::Root,
    geometry::{Bounds, Points, point, px, size},
    platform::Os,
};
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, TouchAction, TouchPointer};
use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

/// Codex's model list (`model/list`'s `data`): GPT-6.2-Sol is its default
/// and stops at Max, GPT-6.1 Terra comes with a space, GPT-6.1-Sol is an
/// older Sol, one model has no levels and one is hidden.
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
            "gpt-6.1-sol",
            "GPT-6.1-Sol",
            &["low", "medium", "high", "xhigh", "max"],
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
    // A 27-inch display's screen: the main window opens at two thirds of
    // it (1707 × 960), its right column 512 wide, where the model pill
    // shows the model's name and level.
    config.viewport = size(px(2560.0), px(1440.0));
    config
}

fn bounds(app: &Headless, selector: &str) -> Bounds<Points> {
    app.screen()
        .layout(selector)
        .unwrap()
        .unwrap_or_else(|| panic!("no {selector}"))
        .bounds
}

// Send a pointer down and up on a passive view, which has no press action
// of its own. The popup's outside-press listener still sees the pointer.
fn tap(app: &mut Headless, target: &str, x: f32, y: f32) {
    app.touch(&[TouchPointer::new(
        1,
        vec![
            TouchAction::Down {
                target: target.into(),
                position: Some(point(px(x), px(y))),
            },
            TouchAction::Up,
        ],
    )])
    .unwrap();
}

#[test]
fn the_model_popup_has_a_page_per_agent_and_a_row_of_dots_per_model() {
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
    for folder in [&home, &project, &bin, &project.join(".sandhill")] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let codex = bin.join("codex");
    support::fake_codex(&codex, &python);
    let claude = bin.join("claude");
    std::fs::write(&claude, "#!/bin/sh\nprintf '1.0.0 (test CLI)\\n'\n").unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o700)).unwrap();
    let search =
        std::env::join_paths([bin.as_path(), Path::new("/usr/bin"), Path::new("/bin")]).unwrap();
    // A second Codex account, and a third signed out; a second Claude
    // Code account.
    let accounts = home.join(sandhill_proto::ACCOUNTS_PATH);
    for (kind, slug, name) in [
        ("codex", "lab", "Lab"),
        ("codex", "teaching", "Teaching"),
        ("claude", "lab", "Lab"),
    ] {
        std::fs::create_dir_all(accounts.join(kind).join(slug)).unwrap();
        write_json(
            &accounts.join(kind).join(slug).join("account.json"),
            json!({"id": format!("{kind}:{slug}"), "kind": kind, "name": name,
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
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("PATH", search)
            .env("CODEX_HOME", home.join("codex"))
            .env("CLAUDE_CONFIG_DIR", home.join("claude"))
            .env("FAKE_CODEX_MODELS", codex_models().to_string())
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
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", wait).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_within("id:agent-composer", wait).unwrap();

    // A new conversation's code goes to the Console; the pill names the
    // model as Claude's are named, with its level in words.
    app.wait_for_within("id:agent-code-target >> text:Console", wait)
        .unwrap();
    let pill = |app: &Headless, words: &str| {
        app.screen()
            .matches(&format!("id:agent-model >> text:{words}"))
            .unwrap()
    };

    // The pill opens Codex's page: its tab beside Claude Code's, the
    // levels' names across the top, the newest of each family.
    app.press("id:agent-model").unwrap();
    app.wait_for_within("id:model-picker", wait).unwrap();
    let popup = bounds(&app, "id:agent-model-popup");
    let model = bounds(&app, "id:agent-model");
    let popup_bottom = popup.origin.y.0 + popup.size.height.0;
    assert!(
        (popup_bottom - model.origin.y.0).abs() <= 1.0,
        "model popup must touch its button: popup {popup:?}, model {model:?}"
    );
    // The model trigger still toggles the popup itself.
    app.press("id:agent-model").unwrap();
    app.wait_for_gone("id:model-picker", wait).unwrap();
    app.press("id:agent-model").unwrap();
    app.wait_for_within("id:model-picker", wait).unwrap();
    app.wait_for_within("label:Astra 6.2", wait).unwrap();
    for (kind, words) in [("codex", "Codex"), ("claude", "Claude Code")] {
        assert!(
            app.screen()
                .matches(&format!("id:model-picker-tab-{kind} >> text:{words}"))
                .unwrap(),
            "{words}"
        );
    }
    // No plate under the picked tab: its words and mark say it, as before
    // KokonutUI's restyle (Juanjose, 2026-12-19).
    assert!(
        !app.screen()
            .matches("id:model-picker-tabs >> id:tab-pill")
            .unwrap()
    );
    for words in ["Sol 6.2", "Astra 6.2", "Terra 6.1", "Luna 5.6", "Mini 5.6"] {
        assert!(
            app.screen().matches(&format!("label:{words}")).unwrap(),
            "{words}"
        );
    }
    // Strongest family first: Astra above Sol (Juanjose, 2026-11-27), Sol
    // above Terra, Luna, then Mini, which Sandhill doesn't rank.
    let top = |app: &Headless, words: &str| {
        let selector = format!("id:agent-model-option >> text:{words}");
        app.screen()
            .layout(&selector)
            .unwrap()
            .unwrap()
            .bounds
            .origin
            .y
            .0
    };
    let tops: Vec<f32> = ["Astra 6.2", "Sol 6.2", "Terra 6.1", "Luna 5.6", "Mini 5.6"]
        .iter()
        .map(|words| top(&app, words))
        .collect();
    assert!(tops.windows(2).all(|pair| pair[0] < pair[1]), "{tops:?}");
    for level in [
        "None",
        "Minimal",
        "Low",
        "Medium",
        "High",
        "Extra high",
        "Max",
    ] {
        assert!(
            app.screen()
                .matches(&format!("id:model-picker-level >> text:{level}"))
                .unwrap(),
            "{level}"
        );
    }
    assert!(!app.screen().shows("GPT-6.1 Terra"));
    assert!(!app.screen().shows("GPT-6.2-Sol"));
    assert!(!app.screen().shows("Hidden Model"));
    // Sol 6.2 starts at its own level, Medium.
    assert!(pill(&app, "Sol 6.2") && pill(&app, "Medium"));

    // The editor extends to the right of the popup. Click there, then
    // type without asking the test driver to focus the editor.
    let editor = bounds(&app, "id:agent-composer");
    let popup = bounds(&app, "id:agent-model-popup");
    let exposed = editor.origin + point(editor.size.width - px(8.0), editor.size.height * 0.5);
    assert!(!popup.contains(&exposed), "{exposed:?} is under {popup:?}");
    app.press_at("id:agent-composer", exposed - editor.origin)
        .unwrap();
    app.wait_for_gone("id:model-picker", wait).unwrap();
    app.press_key("a").unwrap();
    app.wait_until("the editor took the next key", wait, |s| {
        s.input_text("id:agent-composer") == Ok(Some("a"))
    })
    .unwrap();
    app.press_key("backspace").unwrap();
    for target in ["id:agent-box-line", "id:agent-box-tray"] {
        app.press("id:agent-model").unwrap();
        app.wait_for_within("id:model-picker", wait).unwrap();
        // The hint's far right and the tray's right margin are exposed.
        let view = bounds(&app, target);
        let offset = point(view.size.width - px(2.0), px(4.0));
        let popup = bounds(&app, "id:agent-model-popup");
        assert!(
            !popup.contains(&(view.origin + offset)),
            "{target} is covered"
        );
        tap(&mut app, target, offset.x.0, offset.y.0);
        app.wait_for_gone("id:model-picker", wait).unwrap();
    }
    app.press("id:agent-model").unwrap();
    app.wait_for_within("id:model-picker", wait).unwrap();
    // Six levels, three, none: a dot only where a model has the level.
    assert!(app.screen().matches("label:Astra 6.2 Minimal").unwrap());
    assert!(app.screen().matches("label:Luna 5.6 High").unwrap());
    assert!(!app.screen().matches("label:Luna 5.6 Extra high").unwrap());
    assert!(app.screen().shows("Codex sets its own effort."));
    // The older Sol is folded under Older models.
    assert!(!app.screen().matches("label:Sol 6.1").unwrap());
    app.wait_for_within("id:model-picker-older >> text:Older models", wait)
        .unwrap();

    // A click on a dot picks the model at that level; the popup stays
    // open and the pill changes.
    app.press("label:Astra 6.2 Minimal").unwrap();
    app.wait_until("the pill says Astra 6.2 Minimal", wait, |s| {
        s.matches("id:agent-model >> text:Astra 6.2") == Ok(true)
            && s.matches("id:agent-model >> text:Minimal") == Ok(true)
    })
    .unwrap();
    assert!(app.screen().matches("id:model-picker").unwrap());
    // A click on a name keeps the level when the model has it, else its
    // own: Luna has no Minimal, so Medium.
    app.press("label:Luna 5.6").unwrap();
    app.wait_until("the pill says Luna 5.6 Medium", wait, |s| {
        s.matches("id:agent-model >> text:Luna 5.6") == Ok(true)
            && s.matches("id:agent-model >> text:Medium") == Ok(true)
    })
    .unwrap();
    // A model with no levels: no level in the pill.
    app.press("id:model-picker-own-effort").unwrap();
    app.wait_for_within("id:agent-model >> text:Mini 5.6", wait)
        .unwrap();
    assert!(!pill(&app, "Medium"));

    // Older models opens in place; a chosen older model keeps its row
    // when they fold.
    app.press("id:model-picker-older").unwrap();
    app.wait_for_within("label:Sol 6.1", wait).unwrap();
    app.press("label:Sol 6.1 High").unwrap();
    app.wait_for_within("id:agent-model >> text:Sol 6.1", wait)
        .unwrap();
    app.press("id:model-picker-older").unwrap();
    app.wait_until("Older models folded", wait, |s| {
        s.matches("label:Sol 6.1 High") == Ok(true) && s.matches("label:Sol 6.1 Low") == Ok(true)
    })
    .unwrap();
    assert!(app.screen().matches("label:Sol 6.1").unwrap());

    // The account row opens the accounts in a menu of their own; the
    // popup stays open behind it, and choosing one closes only the menu.
    app.wait_for_within("id:agent-account >> text:Codex account", wait)
        .unwrap();
    app.press("id:agent-account").unwrap();
    app.wait_for_within("id:model-picker-accounts", wait)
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
    // The popup stays open behind the menu: its tabs show.
    assert!(app.screen().matches("id:model-picker-tab-codex").unwrap());
    assert!(
        !app.screen()
            .shows("Switching keeps this conversation: it resumes on the other account.")
    );
    app.press("id:model-picker-accounts >> label:Lab").unwrap();
    app.wait_for_gone("id:model-picker-accounts", wait).unwrap();
    app.wait_for_within("id:model-picker-tab-codex", wait)
        .unwrap();
    app.wait_for_within("id:agent-account >> text:Lab", wait)
        .unwrap();
    // Escape closes the menu alone, then the popup.
    app.press("id:agent-account").unwrap();
    app.wait_for_within("id:model-picker-accounts", wait)
        .unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:model-picker-accounts", wait).unwrap();
    assert!(app.screen().matches("id:model-picker").unwrap());
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:model-picker", wait).unwrap();

    // Mode and @ keep the message-box anchor used before the model-specific
    // anchor was added. Their popup edges stay aligned with the tray.
    let tray = bounds(&app, "id:agent-box-tray");
    app.press("id:agent-mode").unwrap();
    app.wait_for_within("id:agent-mode-popup", wait).unwrap();
    let mode_popup = bounds(&app, "id:agent-mode-popup");
    assert!(
        (mode_popup.origin.x.0 - tray.origin.x.0).abs() <= 1.0,
        "mode popup moved horizontally: tray {tray:?}, popup {mode_popup:?}"
    );
    assert!(
        (mode_popup.origin.y.0 + mode_popup.size.height.0 - tray.origin.y.0).abs() <= 1.0,
        "mode popup moved vertically: tray {tray:?}, popup {mode_popup:?}"
    );
    app.press("id:agent-mode").unwrap();
    app.wait_for_gone("id:agent-mode-popup", wait).unwrap();
    app.press("id:agent-mode").unwrap();
    app.wait_for_within("id:agent-mode-popup", wait).unwrap();
    app.press("id:agent-composer").unwrap();
    app.wait_for_gone("id:agent-mode-popup", wait).unwrap();
    app.type_text("id:agent-composer", "@").unwrap();
    app.wait_for_within("id:agent-mention-popup", wait).unwrap();
    let mention_popup = bounds(&app, "id:agent-mention-popup");
    assert!(
        (mention_popup.origin.x.0 + mention_popup.size.width.0
            - (tray.origin.x.0 + tray.size.width.0))
            .abs()
            <= 1.0,
        "mention popup moved horizontally: tray {tray:?}, popup {mention_popup:?}"
    );
    assert!(
        (mention_popup.origin.y.0 + mention_popup.size.height.0 - tray.origin.y.0).abs() <= 1.0,
        "mention popup moved vertically: tray {tray:?}, popup {mention_popup:?}"
    );
    tap(&mut app, "id:agent-box-tray", 2.0, 4.0);
    assert!(app.screen().matches("id:agent-mention-popup").unwrap());
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:agent-mention-popup", wait).unwrap();

    // Claude Code's page: Fable 5.2 leads, nine older; another agent's
    // model starts a new conversation with it.
    app.press("id:agent-model").unwrap();
    app.wait_for_within("id:model-picker", wait).unwrap();
    app.press("id:model-picker-tab-claude").unwrap();
    app.wait_for_within("label:Fable 5.2", wait).unwrap();
    assert!(app.screen().matches("label:Older models · 9").unwrap());
    assert!(!app.screen().matches("label:Fable 5.1").unwrap());
    // Its own account row (Juanjose, 2026-11-27: "every"): choosing an
    // account for Claude Code, not in use, sets the one it uses next; the
    // new conversation stays with Codex.
    app.wait_for_within("id:agent-account >> text:Claude Code account", wait)
        .unwrap();
    app.press("id:agent-account").unwrap();
    app.wait_for_within("id:model-picker-accounts >> text:Lab", wait)
        .unwrap();
    assert!(!app.screen().shows("Teaching"));
    app.press("id:model-picker-accounts >> label:Lab").unwrap();
    app.wait_for_gone("id:model-picker-accounts", wait).unwrap();
    app.wait_for_within("id:agent-account >> text:Lab", wait)
        .unwrap();
    // Still Codex's Sol 6.1, picked above.
    assert!(pill(&app, "Sol 6.1"));
    app.press("label:Sonnet 5.5 High").unwrap();
    app.wait_until("Sonnet 5.5 High picked", wait, |s| {
        s.matches("id:agent-model >> text:Sonnet 5.5") == Ok(true)
            && s.matches("id:agent-model >> text:High") == Ok(true)
    })
    .unwrap();
    app.wait_for_within("id:agent-account >> text:Claude Code account", wait)
        .unwrap();
    app.press("id:model-picker-tab-codex").unwrap();
    app.wait_for_within("label:Sol 6.2 Max", wait).unwrap();
    app.press("label:Sol 6.2 Max").unwrap();
    app.wait_until("Sol 6.2 Max picked", wait, |s| {
        s.matches("id:agent-model >> text:Sol 6.2") == Ok(true)
            && s.matches("id:agent-model >> text:Max") == Ok(true)
    })
    .unwrap();
    // Return before any arrow closes, as a Mac menu does.
    app.press_key("enter").unwrap();
    app.wait_for_gone("id:model-picker", wait).unwrap();

    // "/model" opens the popup with the ring on the chosen model: ↑ goes
    // to Astra 6.2, above Sol (Max is past its last level, so Extra high),
    // ← to High, and Return picks it and closes.
    app.type_text("id:agent-composer", "/mod").unwrap();
    app.wait_for_within("id:agent-mention-item", wait).unwrap();
    assert!(
        app.screen()
            .matches("id:agent-mention-item >> text:Model")
            .unwrap()
    );
    app.press_key("enter").unwrap();
    app.wait_for_within("id:model-picker", wait).unwrap();
    assert!(!app.screen().matches("id:agent-refs").unwrap());
    app.press_key("up").unwrap();
    app.press_key("left").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_gone("id:model-picker", wait).unwrap();
    assert!(pill(&app, "Astra 6.2") && pill(&app, "High"));
    // The box kept the caret and nothing was sent.
    assert!(!app.screen().matches("id:agent-transcript").unwrap());

    // In a Codex conversation, Claude Code's page is faint and says why,
    // with its own account row; the accounts say what switching does.
    app.type_text("id:agent-composer", "Say hello").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("text:Local agent reply.", wait)
        .unwrap();
    app.wait_for_within("id:agent-context", wait).unwrap();
    app.press("id:agent-context").unwrap();
    app.wait_for_within("id:agent-context-popup", wait).unwrap();
    app.press("id:agent-context").unwrap();
    app.wait_for_gone("id:agent-context-popup", wait).unwrap();
    app.press("id:agent-context").unwrap();
    app.wait_for_within("id:agent-context-popup", wait).unwrap();
    tap(&mut app, "id:agent-box-tray", 2.0, 4.0);
    app.wait_for_gone("id:agent-context-popup", wait).unwrap();
    app.press("id:agent-model").unwrap();
    app.wait_for_within("id:model-picker", wait).unwrap();
    app.press("id:model-picker-tab-claude").unwrap();
    app.wait_for_within(
        "text:Claude Code needs a new conversation; this one is with Codex.",
        wait,
    )
    .unwrap();
    app.wait_for_within("id:agent-account >> text:Claude Code account", wait)
        .unwrap();
    app.press("id:model-picker-tab-codex").unwrap();
    app.wait_for_within("id:agent-account", wait).unwrap();
    app.press("id:agent-account").unwrap();
    app.wait_for_within(
        "text:Switching keeps this conversation: it resumes on the other account.",
        wait,
    )
    .unwrap();
    app.press_key("escape").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:model-picker", wait).unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}

fn write_json(path: &Path, value: serde_json::Value) {
    std::fs::write(path, value.to_string()).unwrap();
}
