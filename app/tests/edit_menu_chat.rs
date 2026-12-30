//! The menu bar's Edit ▸ Cut, Copy and Select All in the chat box (the
//! message box under a conversation): they do what ⌘X, ⌘C and ⌘A do there.
//! Cut and Copy are macOS's (greyed out, or copying the conversation's
//! selected text) with nothing selected in the box, and Paste is always
//! macOS's: the box hears its paste. A script's code selected before the
//! chat box takes the keyboard is not what the box's Copy copies. With
//! Settings in front, its menus stay up while the box's items change
//! (agents turned off there); the main window's come back with it.
//!
//! The chat box's editor takes the keyboard through a hidden native input
//! that holds no text, so macOS's own items acted on that empty input
//! (`src/editor/edit_menu.rs`).
//!
//! Against a fresh home, an isolated daemon and a Codex stand-in; nothing
//! is sent, and it never contacts a provider. The words are about human
//! marker genes.

use std::{process::Stdio, time::Duration};

use nsh_core::platform::Idiom;
use nsh_testing::Headless;

use crate::{common, support};

use support::menu_bar::{
    ALL_MACOS, MenuBar, NONE_SELECTED, SELECTED, choose, choose_and_copy, choose_from, menu_item,
    wait_items, watch_menu_bar,
};

const SCRIPT: &str = "genes <- c(\"CD3E\", \"MS4A1\", \"CD14\")\nlength(genes)\n";
const MESSAGE: &str = "Which of CD3E, MS4A1 and CD14 mark human T cells?";
/// Under the chat box while its agent is turned off.
const AGENT_OFF: &str = "text:This agent is off. Older conversations can still be read.";

#[test]
fn edit_menu_in_the_chat_box() {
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
    // A Codex stand-in ahead of any real one: the box is Codex's, and
    // nothing here reaches a provider.
    support::fake_codex(&bin.join("codex"), &python);
    let search = std::env::join_paths([bin.clone()].into_iter().chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
    .unwrap();
    std::fs::write(
        project.join(".sandhill/project.toml"),
        "[kernels]\npython = \"python3\"\n",
    )
    .unwrap();
    std::fs::write(project.join("genes.R"), SCRIPT).unwrap();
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

    let mut config = support::app_config(1650.0, 962.0);
    // A desktop: a click outside a text field ends its editing.
    config.environment.idiom = Idiom::Desktop;
    let mut app = Headless::start(config).unwrap();
    let bar = watch_menu_bar(&mut app);
    let wait = Duration::from_secs(60);
    app.wait_for_within("id:welcome-sidebar", wait).unwrap();
    app.on_open_dialog(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", wait).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_within("id:agent-composer", wait).unwrap();

    // The empty box: Select All is the box's, Cut and Copy macOS's.
    app.press("id:agent-box-text").unwrap();
    wait_items(&mut app, &bar, "the empty chat box", NONE_SELECTED);
    app.type_text("id:agent-composer", MESSAGE).unwrap();
    app.wait_for_gone("id:agent-box-hint", wait).unwrap();
    wait_items(&mut app, &bar, "a message typed", NONE_SELECTED);

    // Edit ▸ Select All selects the message; Copy copies what ⌘C copies,
    // the message.
    choose(&mut app, &bar, "Select All");
    wait_items(&mut app, &bar, "the message selected", SELECTED);
    app.set_clipboard(Some("before".into()));
    app.press_key("mod+c").unwrap();
    app.wait_until("⌘C in the chat box", wait, |s| {
        s.clipboard() != Some("before")
    })
    .unwrap();
    let keys = app.screen().clipboard().unwrap().to_string();
    assert_eq!(keys, MESSAGE, "⌘C in the chat box");
    choose_and_copy(&mut app, &bar, "Copy", &keys);

    // Edit ▸ Cut takes the message out, as ⌘X: the box is empty, and Cut
    // and Copy go back to macOS's. The message is typed again, the caret
    // after it.
    choose_and_copy(&mut app, &bar, "Cut", MESSAGE);
    app.wait_for_within("id:agent-box-hint", wait).unwrap();
    wait_items(&mut app, &bar, "the message cut", NONE_SELECTED);
    app.type_text("id:agent-composer", MESSAGE).unwrap();
    app.wait_for_gone("id:agent-box-hint", wait).unwrap();
    wait_items(&mut app, &bar, "the message typed again", NONE_SELECTED);

    // The script takes the keyboard: its own items, its code selected.
    // Then a press in the chat box: the box's items (a caret there), and
    // its Copy copies the message, not the script.
    app.wait_for_within("text:genes.R", wait).unwrap();
    app.press("text:genes.R").unwrap();
    app.wait_for_within("id:document", wait).unwrap();
    app.press("id:document >> text:length(genes)").unwrap();
    choose(&mut app, &bar, "Select All");
    wait_items(&mut app, &bar, "the script selected", SELECTED);
    choose_and_copy(&mut app, &bar, "Copy", SCRIPT);
    app.press("id:agent-box-text").unwrap();
    wait_items(
        &mut app,
        &bar,
        "the chat box after the script",
        NONE_SELECTED,
    );

    // Keys the box has no use for, which nsh hands on to the app's own
    // since 0.11.1: Find's do nothing in the script behind it. Escape
    // brings the other panes back around the AI pane filling the window,
    // though the box took the keyboard after that
    // (docs/decisions/window.md).
    for key in ["mod+f", "alt+mod+f", "mod+g", "shift+mod+g"] {
        app.press_key(key).unwrap();
        app.wait(Duration::from_millis(100)).unwrap();
        assert!(
            !app.screen().matches("id:find-query").unwrap(),
            "{key} in the chat box opened Find in the script"
        );
    }
    app.press("id:tab-ai").unwrap();
    support::second_click(&mut app, "id:tab-ai");
    app.wait_for_gone("id:left-tabs", wait).unwrap();
    app.press("id:agent-box-text").unwrap();
    wait_items(&mut app, &bar, "the filled chat box", NONE_SELECTED);
    app.press_key("escape").unwrap();
    app.wait_for_within("id:left-tabs", wait).unwrap();
    choose(&mut app, &bar, "Select All");
    wait_items(&mut app, &bar, "the message selected again", SELECTED);
    choose_and_copy(&mut app, &bar, "Copy", MESSAGE);

    // Settings in front, the message still selected: the menu bar is
    // Settings'. Closed, the main window in front puts its menus back, the
    // message still selected.
    let settings_bar = |bar: &MenuBar| {
        menu_item(bar, "File", "Connect to Server…").is_some()
            && menu_item(bar, "File", "New File…").is_none()
    };
    let open_settings = |app: &mut Headless| {
        choose_from(app, &bar, "Sandhill", "Settings…");
        app.wait_for_within("text:Code font", wait).unwrap();
        let seen = bar.clone();
        app.wait_until("Settings' menus", wait, move |_| settings_bar(&seen))
            .unwrap();
    };
    let close_settings = |app: &mut Headless| {
        app.press_window_close("welcome").unwrap();
        let main = app.window_state("main").unwrap().expect("the main window");
        assert!(main.visible && main.focused, "{main:?}");
        let seen = bar.clone();
        app.wait_until("the main window's menus", wait, move |_| {
            menu_item(&seen, "File", "New File…").is_some()
        })
        .unwrap();
    };
    open_settings(&mut app);
    close_settings(&mut app);
    wait_items(&mut app, &bar, "the main window in front again", SELECTED);

    // Turning both agents off in Settings greys the box's Cut (with only
    // Codex off, the box goes to Claude Code), and on again brings it
    // back. The main window's menus follow only once it is in front
    // again: Settings' stay up (the Mac has one menu bar).
    open_settings(&mut app);
    app.press("id:page-accounts").unwrap();
    let claude = "id:welcome-agent-claude >> role:switch[Claude Code]";
    let codex = "id:welcome-agent-codex >> role:switch[Codex]";
    // Each switch is pressed once the page shows it again: it reads the
    // agents again after each change.
    let flip = |app: &mut Headless, switch: &str| {
        app.wait_for_within(switch, wait).unwrap();
        app.press(switch).unwrap();
    };
    flip(&mut app, claude);
    flip(&mut app, codex);
    app.wait_for_within(AGENT_OFF, wait).unwrap();
    assert!(
        settings_bar(&bar),
        "the agents turned off with Settings in front: the main window's menus took the bar"
    );
    flip(&mut app, codex);
    app.wait_for_gone(AGENT_OFF, wait).unwrap();
    flip(&mut app, claude);
    app.wait_for_within(claude, wait).unwrap();
    assert!(
        settings_bar(&bar),
        "the agents turned on again with Settings in front: the main window's menus took the bar"
    );

    // Back in front: the box gave up the keyboard while it couldn't be
    // edited, so the items are macOS's, as the keys are. A press in it
    // gives it back, the message still selected.
    close_settings(&mut app);
    wait_items(
        &mut app,
        &bar,
        "the main window after the agents were off",
        ALL_MACOS,
    );
    app.press("id:agent-box-text").unwrap();
    wait_items(&mut app, &bar, "the chat box pressed again", SELECTED);
    choose_and_copy(&mut app, &bar, "Copy", MESSAGE);

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
