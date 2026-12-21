//! The normal AI pane and Welcome entry points against a fresh home,
//! an isolated daemon and a Codex stand-in. It never contacts a provider.

#![cfg(target_os = "macos")]

use std::{os::unix::fs::PermissionsExt as _, path::Path, process::Stdio, time::Duration};

use nsh_core::{
    element::Root,
    geometry::{point, px, size},
    platform::Os,
};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use serde_json::{Value, json};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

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

/// Presses Send once the agent's last turn has ended. While a turn runs the
/// round button is Stop, and the agent's answer shows before the turn's end
/// arrives: a press in between stopped the turn instead of sending, and the
/// next answer never came (2 runs in 5 failed this way).
fn send(app: &mut Headless, wait: Duration) {
    app.wait_until("the agent's turn to end", wait, |s| {
        s.accessibility(Some("id:agent-send"))
            .ok()
            .flatten()
            .and_then(|button| button.label)
            .as_deref()
            == Some("Send")
    })
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.press("id:agent-send").unwrap();
}

#[test]
fn project_chat_and_welcome_use_an_isolated_daemon() {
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
    let codex = bin.join("codex");
    let approval_ready = root.join("approval-ready");
    for folder in [&home, &project, &bin] {
        std::fs::create_dir_all(folder).unwrap();
    }
    support::fake_codex(&codex, &python);
    let claude = bin.join("claude");
    std::fs::write(&claude, "#!/bin/sh\nprintf '1.0.0 (test CLI)\\n'\n").unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o700)).unwrap();
    let search = std::env::join_paths([bin.clone()].into_iter().chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
    .unwrap();
    let has_kernel = support::interpreter_probe(&python, &["-IB", "-c", "import ipykernel"], &home)
        .is_some_and(|output| output.status.success());
    let jupyter = root.join("jupyter");
    let kernel = jupyter.join("kernels/python3");
    if has_kernel {
        std::fs::create_dir_all(&kernel).unwrap();
        write_json(
            &kernel.join("kernel.json"),
            json!({"argv": [python, "-m", "ipykernel_launcher", "-f", "{connection_file}"], "display_name": "Test Python", "language": "python"}),
        );
    }
    std::fs::create_dir(project.join(".sandhill")).unwrap();
    std::fs::write(
        project.join(".sandhill/project.toml"),
        "[kernels]\npython = \"python3\"\n",
    )
    .unwrap();
    let old = project.join(".sandhill/agents/42");
    std::fs::create_dir_all(&old).unwrap();
    write_json(
        &old.join("conversation.json"),
        json!({"id":"42", "kind":"retired-agent", "title":"Old conversation",
            "created_ms":1, "updated_ms":2,
            "options":{"model":"old-model", "account":"retired-agent:old"}}),
    );
    let saved = [
        json!({"kind":"prompt", "turn":"old", "text":"An earlier question"}),
        json!({"kind":"text", "turn":"old", "message":"reply", "index":0, "text":"Saved"}),
        json!({"kind":"text", "turn":"old", "message":"reply", "index":1, "text":" "}),
        json!({"kind":"text", "turn":"old", "message":"reply", "index":2, "text":"reply."}),
    ]
    .into_iter()
    .enumerate()
    .map(|(seq, event)| format!("{}\n", json!({"seq":seq, "event":event})))
    .collect::<String>();
    std::fs::write(old.join("chat.jsonl"), &saved).unwrap();
    write_json(
        &project.join("sample.ipynb"),
        json!({
            "cells": [{"cell_type":"code","id":"first","metadata":{},"outputs":[],"execution_count":null,"source":"x = 1"}],
            "metadata":{"kernelspec":{"name":"python3","language":"python","display_name":"Test Python"}},
            "nbformat":4,"nbformat_minor":5
        }),
    );
    let log = std::fs::File::create(root.join("daemon.log")).unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("PATH", search)
            // The conversation's Codex lists its models only after the first
            // turn, so the limits it reports in that turn come before
            // Sandhill asks who is signed in: the order that lost the
            // allowance line on GitHub's Mac (2026-12-06).
            .env("FAKE_CODEX_MODELS_AFTER_FIRST_TURN", "1")
            .env("FAKE_CODEX_APPROVAL_READY", &approval_ready)
            .env("JUPYTER_PATH", &jupyter)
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
    support::large_code_setting(&home);
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();
    // The notifications are recorded, never posted, and macOS is never
    // asked (Juanjose, 2026-12-13, Q1305–Q1307).
    sandhill::agents::notify::record_instead();

    let mut app = Headless::start(config::<sandhill::App>()).unwrap();
    let wait = Duration::from_secs(45);
    app.wait_for_within("id:welcome-sidebar", wait).unwrap();
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", wait).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_within("id:agent-composer", wait).unwrap();
    app.press("id:agent-history").unwrap();
    app.wait_for_within("id:agent-history-item >> text:Read only", wait)
        .unwrap();
    app.press("id:agent-history-item").unwrap();
    app.wait_for_within("id:agent-transcript >> text:Saved reply.", wait)
        .unwrap();
    assert!(!app.screen().matches("id:agent-composer").unwrap());
    assert!(!app.screen().matches("id:agent-terminal-toggle").unwrap());
    assert_eq!(
        std::fs::read_to_string(old.join("chat.jsonl")).unwrap(),
        saved
    );
    app.press("id:agent-new").unwrap();
    app.wait_for_within("id:agent-composer", wait).unwrap();
    // Q1344: no heading or rows until there is something to ask about.
    assert!(!app.screen().matches("id:agent-starters").unwrap());
    assert!(!app.screen().shows("Start with"));
    app.press("text:sample.ipynb").unwrap();
    app.wait_for_within("id:agent-starter >> text:Look over", wait)
        .unwrap();
    assert_eq!(app.screen().count("id:agent-starter").unwrap(), 1);
    app.press("id:agent-starter").unwrap();
    app.wait_for_within("text:Look over sample.ipynb for problems.", wait)
        .unwrap();
    app.wait_for_within("id:agent-refs >> text:sample.ipynb", wait)
        .unwrap();
    assert!(app.screen().matches("id:agent-start").unwrap());
    assert!(!bin.join("messages.jsonl").exists());
    app.press("id:agent-remove-ref").unwrap();
    app.clear("id:agent-composer").unwrap();
    app.press("id:close-sample.ipynb").unwrap();
    app.wait_for_gone("id:agent-starters", wait).unwrap();
    // The empty box says what @, # and / do, and Send waits for words
    // (Juanjose, 2026-11-26).
    app.wait_for_within("id:agent-box-hint", wait).unwrap();
    let bounds =
        |app: &Headless, selector: &str| app.screen().layout(selector).unwrap().unwrap().bounds;
    let (hint, line, card) = (
        bounds(&app, "id:agent-box-hint"),
        bounds(&app, "id:agent-box-line"),
        bounds(&app, "id:agent-box"),
    );
    // On the tray's line over the card, as KokonutUI's (Juanjose,
    // 2026-12-18, Q1468; it was under "Ask Codex…").
    assert!(
        hint.origin.y.0 >= line.origin.y.0
            && hint.origin.y.0 + hint.size.height.0 <= line.origin.y.0 + line.size.height.0,
        "{hint:?} in {line:?}"
    );
    assert!(
        hint.origin.y.0 + hint.size.height.0 <= card.origin.y.0,
        "{hint:?} over {card:?}"
    );
    assert!(
        !app.screen()
            .shows("@ Files and variables   # Notebook cells   / Commands and skills   Enter Send")
    );
    assert!(!app.screen().enabled("id:agent-send").unwrap());
    // The model pill: the model's name and its level's (Juanjose,
    // 2026-11-27); a new conversation's code goes to the Console.
    app.wait_for_within("id:agent-model >> text:Medium", wait)
        .unwrap();
    app.wait_for_within("id:agent-code-target >> text:Console", wait)
        .unwrap();
    // This conversation puts its code in the file in front (the notebook
    // steps below), so it picks Code File.
    app.press("id:agent-code-target").unwrap();
    app.wait_for_within("id:agent-code-target >> text:Code File", wait)
        .unwrap();
    app.type_text("id:agent-composer", "x").unwrap();
    app.wait_for_gone("id:agent-box-hint", wait).unwrap();
    assert!(app.screen().enabled("id:agent-send").unwrap());
    // The line keeps its height while typing: the card doesn't move.
    assert_eq!(bounds(&app, "id:agent-box").origin.y, card.origin.y);
    app.press_key("backspace").unwrap();
    app.wait_for_within("id:agent-box-hint", wait).unwrap();
    // The model popup: a click on a dot picks the model at that level and
    // keeps it open; the pill changes at once; a second press on the pill
    // closes it (Juanjose, 2026-11-27).
    app.press("id:agent-model").unwrap();
    app.wait_for_within("label:Test Model Low", wait).unwrap();
    app.press("label:Test Model Low").unwrap();
    app.wait_for_within("id:agent-model >> text:Low", wait)
        .unwrap();
    assert!(app.screen().matches("id:model-picker").unwrap());
    app.press("label:Test Model Medium").unwrap();
    app.wait_for_within("id:agent-model >> text:Medium", wait)
        .unwrap();
    app.press("id:agent-model").unwrap();
    app.wait_for_gone("id:model-picker", wait).unwrap();

    app.type_text("id:agent-composer", "@sam").unwrap();
    app.wait_for_within("id:agent-mention-item", wait).unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("id:agent-refs", wait).unwrap();
    app.type_text("id:agent-composer", "#").unwrap();
    app.wait_for_within("id:agent-mention-item", wait).unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("text:sample.ipynb › cell 1", wait)
        .unwrap();
    app.type_text("id:agent-composer", "Say hello").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("text:Local agent reply.", wait)
        .unwrap();
    // The limits Codex reported by itself show in the title bar over the
    // right column (Juanjose, 2026-12-16, U1–U8): what is left of the one
    // closest to running out, and when it resets; no line under the box.
    app.wait_for_within("id:title-usage >> text:69%", wait)
        .unwrap();
    assert!(
        app.screen()
            .matches("id:title-usage >> text:/^2h (39|40)m$/")
            .unwrap()
    );
    assert!(!app.screen().matches("id:agent-allowance").unwrap());

    // The user's selectable message opens Sandhill's menu. Copy uses the
    // whole message without a selection and only the highlighted text with one.
    let message = "id:agent-transcript >> text:Say hello";
    // The message is written in after Codex starts its turn, so it can
    // follow the reply and the limits.
    app.wait_for_within(message, wait).unwrap();
    app.right_click(message).unwrap();
    app.choose_menu_item("Copy Message").unwrap();
    assert_eq!(app.screen().clipboard(), Some("Say hello"));
    app.type_text("id:agent-composer", "before after").unwrap();
    for _ in 0..6 {
        app.press_key("left").unwrap();
    }
    app.drag(message, point(px(-60.0), px(0.0)), Default::default())
        .unwrap();
    app.right_click(message).unwrap();
    app.choose_menu_item("Copy").unwrap();
    let picked = app.screen().clipboard().unwrap().to_owned();
    assert!(!picked.is_empty() && "Say hello".starts_with(&picked) && picked != "Say hello");
    app.right_click(message).unwrap();
    app.choose_menu_item("Send to Message Box").unwrap();
    // It puts the selection at the caret on a new line and focuses the box.
    app.press_key("mod+a").unwrap();
    app.press_key("mod+c").unwrap();
    assert_eq!(
        app.screen().clipboard(),
        Some(format!("before\n{picked} after").as_str())
    );
    app.press_key("backspace").unwrap();

    // The sent message, reply, and tool details follow the conversation's
    // text size even when General uses a much larger size for code editors.
    // Use one paste for the Markdown. Typing a bare newline through the
    // RichEditor's single-line keyboard sink presses Send.
    app.paste(
        "id:agent-composer",
        &nsh_core::PasteEvent::new(
            "Show me `mean(x)` with an example.\n\n```r\nsent_example <- 1\n```",
        ),
    )
    .unwrap();
    send(&mut app, wait);
    // The first message asks macOS whether Sandhill may notify (here only
    // recorded).
    assert!(sandhill::agents::notify::asked());
    let scoped = |needle: &str| format!("id:agent-transcript >> text:/{needle}/");
    app.wait_for_within(&scoped("to find the average"), wait)
        .unwrap();
    // Codex answered who is signed in before this turn began; the limits
    // it reported in the first turn are still shown.
    assert!(
        app.screen().matches("id:title-usage >> text:69%").unwrap(),
        "{:?}",
        app.screen().texts()
    );
    // Its steps fold into "Worked for …" once the reply is in (Juanjose,
    // 2026-11-26): a click opens them, in plain words, and a click on a
    // step shows its code and output.
    app.wait_for_within("id:agent-work >> text:/^Worked for /", wait)
        .unwrap();
    // How long it took, with fixed-width digits (look refresh step 21).
    let worked = app
        .screen()
        .span_style("id:agent-work >> text:/^Worked for /")
        .unwrap();
    assert_ne!(
        worked.font_variant.0 & nsh_core::FontVariant::TABULAR_NUMS,
        0
    );
    assert!(!app.screen().matches("text:/^Ran printf/").unwrap());
    // The thread through the steps' marks (Juanjose, 2026-12-18, Q1473,
    // after KokonutUI; it was a rail beside them) shows with them.
    assert!(!app.screen().matches("id:agent-step-thread").unwrap());
    app.press("id:agent-work").unwrap();
    app.wait_for_within("id:agent-steps >> id:agent-step-thread", wait)
        .unwrap();
    app.press("text:/^Ran printf/").unwrap();
    app.press("text:Edited analysis.R").unwrap();
    // A real line count: one line changed is +1 −1.
    app.wait_for_within("id:agent-steps >> text:+1", wait)
        .unwrap();
    app.wait_for_within("id:agent-steps >> text:−1", wait)
        .unwrap();
    // The turn ends with one card of what it made; Review shows the
    // changes in the editor's comparison view.
    app.wait_for_within("id:agent-made >> text:1 file changed", wait)
        .unwrap();
    assert_eq!(app.screen().count("id:agent-reply").unwrap(), 2);
    assert_eq!(app.screen().count("id:agent-made-review").unwrap(), 1);
    // Review is pressed once it is clear of the box's top edge, which can
    // be dragged: the headless screen doesn't scroll a conversation to its
    // end before laying it out, so it is scrolled there here.
    app.scroll("id:agent-transcript", px(2000.0)).unwrap();
    app.wait_until("Review is clear of the box", wait, |s| {
        let (Ok(Some(review)), Ok(Some(edge))) = (
            s.layout("id:agent-made-review"),
            s.layout("id:agent-box-grip"),
        ) else {
            return false;
        };
        review.bounds.origin.y.0 + review.bounds.size.height.0 <= edge.bounds.origin.y.0
    })
    .unwrap();
    app.press("id:agent-made-review").unwrap();
    app.wait_for_within("id:diff-body >> text:/new_value <- 2/", wait)
        .unwrap();
    app.wait_for_within("text:changed by Codex", wait).unwrap();
    app.press("id:diff-close").unwrap();
    app.wait_for_gone("id:diff-body", wait).unwrap();
    // Under the reply: Copy, Send to Message Box and the time.
    app.press("id:agent-reply-copy >> nth=1").unwrap();
    assert!(
        app.screen()
            .clipboard()
            .is_some_and(|text| text.starts_with("Use `mean(x)` to find the average."))
    );
    let prose = app
        .screen()
        .span_style(&scoped("to find the average"))
        .unwrap();
    assert_eq!(prose.font_size, px(15.0));
    for (scope, word) in [
        ("id:agent-sent-message", "mean\\(x\\)"),
        ("id:agent-sent-message", "sent_example"),
        ("id:agent-reply", "mean\\(x\\)"),
        ("id:agent-reply", "x <- c"),
        ("id:agent-step-detail", "^printf"),
        ("id:agent-step-detail", "^Sample output"),
        ("id:agent-step-detail", "^analysis\\.R$"),
        ("id:agent-step-detail", "new_value"),
    ] {
        // A point under the reading text (15 at this test's size).
        support::code_span(app.screen(), &format!("{scope} >> text:/{word}/"), 14.0);
    }

    app.press("id:agent-new").unwrap();
    app.press("id:agent-history").unwrap();
    // History (Juanjose, 2026-11-26): a search field, then the groups; each
    // row its name and when, then its agent, its file and its state.
    app.wait_for_within("id:agent-history-search", wait)
        .unwrap();
    app.wait_for_within("text:Today", wait).unwrap();
    app.wait_for_within("id:agent-history-state >> text:Done", wait)
        .unwrap();
    app.type_text("id:agent-history-search", "no such words")
        .unwrap();
    app.wait_for_within("text:No conversations match.", wait)
        .unwrap();
    app.clear("id:agent-history-search").unwrap();
    // Messages are searched too, not only names.
    app.type_text("id:agent-history-search", "AVERAGE").unwrap();
    app.wait_for_within("id:agent-history-item", wait).unwrap();
    app.clear("id:agent-history-search").unwrap();
    app.press("id:agent-history-item >> nth=0").unwrap();
    app.wait_for_within("text:Local agent reply.", wait)
        .unwrap();
    // The open conversation's row is raised as a selected row, and says so
    // to VoiceOver; the others aren't (Juanjose, 2026-12-13, Q1298).
    app.press("id:agent-history").unwrap();
    app.wait_for_within("id:agent-history-item", wait).unwrap();
    let selected = |app: &Headless, selector: &str| {
        app.screen().accessibility_state(selector).unwrap().selected
    };
    assert!(selected(&app, "id:agent-history-item >> nth=0"));
    assert!(!selected(&app, "id:agent-history-item >> nth=1"));
    app.press("id:agent-history").unwrap();
    app.wait_for_within("text:Local agent reply.", wait)
        .unwrap();
    // The mode menu marks the mode in use, and only it (Q1298).
    app.press("id:agent-mode").unwrap();
    app.wait_for_within("id:agent-mode-menu", wait).unwrap();
    let modes = app.screen().count("id:agent-mode-item").unwrap();
    assert_eq!(modes, 5, "Codex's own five modes");
    let chosen: Vec<String> = (0..modes)
        .map(|n| format!("id:agent-mode-item >> nth={n}"))
        .filter(|row| selected(&app, row))
        .filter_map(|row| {
            app.screen()
                .accessibility(Some(&row))
                .ok()
                .flatten()
                .and_then(|view| view.label)
                .map(|label| label.to_string())
        })
        .collect();
    assert_eq!(chosen, ["Default"]);
    app.press("id:agent-mode").unwrap();
    app.wait_for_gone("id:agent-mode-menu", wait).unwrap();
    assert!(
        std::fs::read_to_string(bin.join("messages.jsonl"))
            .unwrap()
            .contains("sample.ipynb")
    );

    if has_kernel {
        app.type_text("id:agent-composer", "Check the live kernel")
            .unwrap();
        send(&mut app, wait);
        app.wait_for_within("text:The live kernel printed 42.", wait)
            .unwrap();
        // A plot a run made shows in the turn's card, by its run.
        app.type_text("id:agent-composer", "Make a plot").unwrap();
        send(&mut app, wait);
        app.wait_for_within("text:Made a plot.", wait).unwrap();
        app.wait_for_within("id:agent-made >> text:1 plot", wait)
            .unwrap();
        app.wait_for_within("id:agent-made-plot", wait).unwrap();
        // The card comes in at the end, under the box, and the conversation
        // follows it there on the next screen: the plot is pressed once it
        // is clear of the box's top edge. Pressed as soon as it showed, the
        // press reached the edge now and then.
        app.wait_until("the plot is clear of the box", wait, |s| {
            let (Ok(Some(plot)), Ok(Some(edge))) = (
                s.layout("id:agent-made-plot"),
                s.layout("id:agent-box-grip"),
            ) else {
                return false;
            };
            plot.bounds.origin.y.0 + plot.bounds.size.height.0 <= edge.bounds.origin.y.0
        })
        .unwrap();
        // A click opens the plot, found by its run.
        app.press("id:agent-made-plot").unwrap();
        app.wait_for_within("id:plot-zoom-close", wait).unwrap();
        app.press("id:plot-zoom-close").unwrap();
        app.wait_for_gone("id:plot-zoom-close", wait).unwrap();
        app.press("text:sample.ipynb").unwrap();
        app.wait_for_within("id:cell-0", wait).unwrap();
        app.type_text("id:agent-composer", "Add to the open notebook")
            .unwrap();
        send(&mut app, wait);
        app.wait_for_within("text:Added a cell.", wait).unwrap();
        app.wait_for_within("text:from the agent", wait).unwrap();
        let saved: Value =
            serde_json::from_slice(&std::fs::read(project.join("sample.ipynb")).unwrap()).unwrap();
        assert_eq!(saved["cells"].as_array().unwrap().len(), 2);
        // Sandhill's edit_cell says only the cell's new code: its lines
        // added and removed come from the version file history kept before
        // the step (the window's save of the edit comes after it), and
        // show on the card, in the story and in Review alike.
        app.type_text("id:agent-composer", "Tidy the first cell")
            .unwrap();
        send(&mut app, wait);
        app.wait_for_within("text:Tidied the first cell.", wait)
            .unwrap();
        let last = |app: &Headless, id: &str| {
            let n = app.screen().count(&format!("id:{id}")).unwrap();
            format!("id:{id} >> nth={}", n - 1)
        };
        app.wait_for_within("id:agent-made-file >> text:sample.ipynb", wait)
            .unwrap();
        let card = last(&app, "agent-made-file");
        assert!(
            app.screen()
                .matches(&format!("{card} >> text:sample.ipynb"))
                .unwrap()
        );
        app.wait_for_within(&format!("{card} >> text:+3"), wait)
            .unwrap();
        app.wait_for_within(&format!("{card} >> text:−1"), wait)
            .unwrap();
        let work = last(&app, "agent-work");
        app.press(&work).unwrap();
        app.wait_for_within("text:Edited first in sample.ipynb", wait)
            .unwrap();
        app.wait_for_within("id:agent-steps >> text:+3", wait)
            .unwrap();
        let review = last(&app, "agent-made-review");
        app.press(&review).unwrap();
        app.wait_for_within("id:diff-body >> text:/y = x \\* 3/", wait)
            .unwrap();
        app.wait_for_within("id:diff-body >> text:x = 1", wait)
            .unwrap();
        app.press("id:diff-close").unwrap();
        app.wait_for_gone("id:diff-body", wait).unwrap();
    } else {
        eprintln!("skipping the live-kernel portion: Python has no ipykernel");
    }

    // Nothing so far was news: every wait and end happened in view.
    assert_eq!(shown_notices(), Vec::<(String, String)>::new());
    // An approval while the Viewer shows: a notification says so, in
    // History's words, and a click on it brings back the AI tab and the
    // conversation, its question in view (Q1305, Q1306).
    app.type_text("id:agent-composer", "Install apeglm")
        .unwrap();
    send(&mut app, wait);
    app.press("id:tab-viewer").unwrap();
    app.wait_for_within("text:/^Web pages shown from the Console/", wait)
        .unwrap();
    // A wait that starts while the conversation is visible is already
    // seen. Let the stand-in ask only after the Viewer is on screen.
    std::fs::write(approval_ready, b"").unwrap();
    app.wait_for_within("id:ai-dot", wait).unwrap();
    app.wait_until("the wait's notification", wait, |_| {
        !shown_notices().is_empty()
    })
    .unwrap();
    let notices = shown_notices();
    assert_eq!(notices.len(), 1, "{notices:?}");
    let (id, body) = &notices[0];
    assert!(id.starts_with("agent:local:"), "{id}");
    assert!(id.contains(":ask:"), "{id}");
    assert!(body.starts_with("Codex asks to run a command\n"), "{body}");
    // Pressed, as macOS reports a press to the app.
    app.engine().control().dispatch_event(
        nsh_core::ROOT_ID,
        nsh_core::EventKind::Notification,
        nsh_core::EventPayload::Map(vec![(
            nsh_core::notifications::NotificationEvent::PRESSED,
            nsh_core::PayloadValue::Str(id.clone()),
        )]),
    );
    app.wait_for_gone("id:ai-dot", wait).unwrap();
    app.wait_for_within("id:agent-ask >> text:Codex wants to run a command", wait)
        .unwrap();
    app.wait_for_within("id:agent-steps >> text:Waiting for you", wait)
        .unwrap();
    // While it waits, another tab of the right column shows a dot on the AI
    // tab (Juanjose's design for the window, 2026-11-28).
    app.press("id:tab-viewer").unwrap();
    app.wait_for_within("id:ai-dot", wait).unwrap();
    app.press("id:tab-ai").unwrap();
    app.wait_for_gone("id:ai-dot", wait).unwrap();
    // While it waits, the turn's line says so, and for how long
    // (Juanjose, 2026-12-13, Q1299: it read "Working for …").
    assert!(
        app.screen()
            .matches("id:agent-work >> text:/^Waiting for you · /")
            .unwrap()
    );
    app.press("id:agent-ask >> text:Allow once").unwrap();
    app.wait_for_within("text:Installed apeglm.", wait).unwrap();
    // Answered: its notification is taken off.
    app.wait_until("the notification taken off", wait, |_| {
        sandhill::agents::notify::recorded()
            .iter()
            .any(|act| matches!(act, sandhill::agents::notify::Act::Close(closed) if closed == id))
    })
    .unwrap();

    app.type_text("id:agent-composer", "Ask me a question")
        .unwrap();
    send(&mut app, wait);
    app.wait_for_within("text:Which chart?", wait).unwrap();
    // An option is a row holding its description; picked, it is tinted with
    // its check and says so, and a second press takes it back (Q1298).
    app.wait_for_within("id:agent-question-option >> text:Counts", wait)
        .unwrap();
    app.press("id:agent-question-option").unwrap();
    app.wait_for_within("id:agent-question-picked", wait)
        .unwrap();
    assert!(
        app.screen()
            .accessibility_state("id:agent-question-option")
            .unwrap()
            .selected
    );
    app.press("id:agent-question-option").unwrap();
    app.wait_for_gone("id:agent-question-picked", wait).unwrap();
    app.type_text("id:agent-other-answer", "A scatter plot")
        .unwrap();
    app.press("id:agent-answer-question").unwrap();
    app.wait_for_within("text:Got your answer: A scatter plot", wait)
        .unwrap();
    // Asked while its conversation was on screen: no notification.
    assert_eq!(shown_notices().len(), 1);

    // A failed turn says so in a plain sentence, the agent's own words under
    // Details; Try again puts its message back in the box and sends nothing
    // (Juanjose, 2026-12-13, Q1301).
    app.type_text("id:agent-composer", "Fail this turn")
        .unwrap();
    send(&mut app, wait);
    app.wait_for_within(
        "id:agent-error >> text:/^Codex lost its connection and couldn.t finish\\.$/",
        wait,
    )
    .unwrap();
    assert!(
        app.screen()
            .matches("id:agent-work >> text:/^Failed after /")
            .unwrap()
    );
    assert!(
        !app.screen()
            .matches("text:stream disconnected before completion")
            .unwrap()
    );
    app.press("id:agent-error-details").unwrap();
    app.wait_for_within("text:stream disconnected before completion", wait)
        .unwrap();
    let sent = || {
        std::fs::read_to_string(bin.join("messages.jsonl"))
            .unwrap()
            .lines()
            .count()
    };
    let before = sent();
    app.press("id:agent-try-again").unwrap();
    app.wait_for_within("id:agent-composer >> text:Fail this turn", wait)
        .unwrap();
    app.wait_for_gone("id:agent-box-hint", wait).unwrap();
    assert_eq!(sent(), before, "Try again sent nothing");

    // The usage in the title bar opens Welcome on Settings → Agents' Usage
    // tab, for this window's device (Juanjose, 2026-11-27; U6).
    app.press("id:title-usage").unwrap();
    app.wait_for_within("id:welcome-usage-page", wait).unwrap();
    let picked = |app: &Headless, selector: &str| {
        app.screen().accessibility_state(selector).unwrap().selected
    };
    assert!(picked(&app, "id:agents-tab-usage"));
    assert!(picked(&app, "id:device-tab-local"));
    // Agents' tabs, each the page it was.
    app.press("id:page-accounts").unwrap();
    for (tab, id, sample) in [
        ("agents", "welcome-agents-page", "Claude Code"),
        ("skills", "welcome-skills-page", "Suggested"),
        (
            "connectors",
            "welcome-connectors-page",
            "No connectors added. Add one from Suggested below.",
        ),
        ("usage", "welcome-usage-page", "Plan limits"),
    ] {
        app.press(&format!("id:agents-tab-{tab}")).unwrap();
        app.wait_for_within(&format!("id:{id}"), wait).unwrap();
        app.wait_for_within(&format!("text:{sample}"), wait)
            .unwrap();
    }
    app.press("text:30 days").unwrap();
    app.wait_for_within("text:Tokens by day", wait).unwrap();
    app.press("id:agents-tab-skills").unwrap();
    let skill = root.join("local-skill");
    std::fs::create_dir(&skill).unwrap();
    std::fs::write(
        skill.join("SKILL.md"),
        "---\nname: local-skill\ndescription: A local test skill\n---\nRead the sample text.\n",
    )
    .unwrap();
    app.on_pick_paths(vec![skill]).unwrap();
    app.press("text:Add from Folder or Zip…").unwrap();
    app.wait_for_within("text:Install Skills", wait).unwrap();
    app.wait_for_within("text:SKILL.md", wait).unwrap();
    app.press("text:Install").unwrap();
    app.wait_for_within("text:local-skill", wait).unwrap();
    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}

/// The notifications recorded as shown: their ids and words.
fn shown_notices() -> Vec<(String, String)> {
    sandhill::agents::notify::recorded()
        .into_iter()
        .filter_map(|act| match act {
            sandhill::agents::notify::Act::Show { id, body, .. } => Some((id, body)),
            sandhill::agents::notify::Act::Close(_) => None,
        })
        .collect()
}

fn write_json(path: &Path, value: Value) {
    std::fs::write(path, value.to_string()).unwrap();
}
