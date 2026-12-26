//! The Console as R's console (Juanjose, 2026-12-03: "use the regular
//! console input style instead of a input box."), with a real Ark kernel,
//! against a home and a daemon of the test's own: the prompt after the
//! output, `+` lines where R isn't finished (the kernel says, through the
//! daemon's is-complete call; while it is busy, the session's own R started
//! apart: Juanjose, 2026-12-17, Q1458 B), and the running mark in the
//! prompt's place while code runs, with Enter queueing what is typed
//! meanwhile once it is finished.
//!
//! Skips (with a message) without sandhilld, or without `ark` and `R` on
//! PATH.

use std::{
    process::Stdio,
    time::{Duration, Instant},
};

use nsh_core::prelude::*;
use nsh_testing::{DragOptions, Headless};
use serde_json::json;

use crate::{common, support};

/// How many lines the draft shows: the editor's height in code lines (20
/// points at the default code size).
fn draft_lines(screen: &nsh_testing::Screen) -> usize {
    screen
        .layout("id:console-input")
        .ok()
        .flatten()
        .map_or(0, |n| (n.bounds.size.height.0 / 20.0).round() as usize)
}

/// The draft: the prompt editor's text, as its input reports it.
fn draft(screen: &nsh_testing::Screen) -> String {
    screen
        .input_text("id:console-input")
        .unwrap()
        .unwrap_or_default()
        .to_owned()
}

/// Whether `line` stands over the prompt with both of them whole, between
/// the full Console's tabs and its end; else what is where.
fn whole(app: &mut Headless, line: &str, when: &str) -> Result<(), String> {
    let line = format!("id:console-transcript >> text:{line}");
    app.wait_for_within(&line, Duration::from_secs(60)).unwrap();
    app.wait(Duration::from_millis(500)).unwrap();
    let rows = |selector: &str| {
        let at = app.screen().layout(selector).unwrap().unwrap().bounds;
        (at.origin.y.0, (at.origin.y + at.size.height).0)
    };
    let (tabs, line) = (rows("id:console-head"), rows(&line));
    let (prompt, end) = (rows("id:console-input-box"), rows("id:console-transcript"));
    let kept = [tabs.1, line.0, line.1, prompt.0, prompt.1, end.1];
    let ordered = [(0, 1), (2, 3), (4, 5)];
    if ordered.iter().all(|&(a, b)| kept[a] <= kept[b] + 0.5) {
        Ok(())
    } else {
        Err(format!("{when}: tabs' end, line, prompt, end: {kept:?}"))
    }
}

/// Drags the Console's top edge until it is `height` points high.
fn drag_console(app: &mut Headless, height: f32) {
    let panel = app.screen().layout("id:console-panel").unwrap().unwrap();
    let by = panel.bounds.size.height.0 - height;
    app.drag(
        "label:Console's height",
        point(px(0.0), px(by)),
        DragOptions::default(),
    )
    .unwrap();
}

#[test]
fn the_console_prompt_continues_unfinished_r() {
    let Some(exe) = support::sandhilld() else {
        return;
    };
    let Some(ark) = support::ark() else {
        return;
    };
    let temp = common::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let home = root.join("home");
    let project = root.join("project");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let jupyter = root.join("jupyter");
    for folder in [&home, &project, &jupyter] {
        std::fs::create_dir_all(folder).unwrap();
    }
    support::write_kernelspec(
        &jupyter,
        "console-prompt-ark",
        json!({"argv": [ark, "--connection_file", "{connection_file}", "--session-mode", "notebook"],
               "display_name": "Console Prompt Ark", "language": "R", "env": {"RUST_LOG": "error"}}),
    );
    let log = std::fs::File::create(root.join("daemon.log")).unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("JUPYTER_PATH", &jupyter)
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

    let config = support::app_config(1650.0, 962.0);
    let mut app = Headless::start(config).unwrap();
    let wait = Duration::from_secs(60);
    let slow = Duration::from_secs(120);
    support::open_project(&mut app, &project, wait);
    support::trust_project(&mut app, wait);
    app.press("id:tab-console").unwrap();
    app.wait_for_within("id:console-empty >> text:No kernel running", wait)
        .unwrap();
    // No kernel, no prompt: it could run nothing.
    assert!(!app.screen().matches("id:console-input").unwrap());
    // Variables, the left column's second tab, says when the kernel is the
    // Console's (a draft is kept per session).
    app.press("id:tab-variables").unwrap();
    app.press("id:console-kernel").unwrap();
    app.wait_for_within("id:kernel-console-prompt-ark", wait)
        .unwrap();
    app.press("id:kernel-console-prompt-ark").unwrap();
    app.wait_for_within("id:console-input", wait).unwrap();
    app.wait_for_within("text:No variables yet.", slow).unwrap();

    // Finished code runs at Enter; its run keeps `>` before its code, and
    // the prompt follows its output.
    app.type_text("id:console-input", "1 + 1").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("id:console-runs >> text:[1] 2", slow)
        .unwrap();
    app.wait_for_within("id:console-runs >> id:console-prompt-mark", wait)
        .unwrap();
    // Once the run has finished (its output may come first).
    app.wait_for_within("id:console-input-box >> id:console-prompt-mark", wait)
        .unwrap();
    // `> `: the mark and one character's space before the code.
    let width = |selector: &str| {
        app.screen()
            .layout(selector)
            .unwrap()
            .unwrap()
            .bounds
            .size
            .width
            .0
    };
    let mark = width("id:console-input-box >> id:console-prompt-mark");
    let letter = width("id:console-input-box >> id:console-prompt-mark >> text:>");
    assert!((mark - 2.0 * letter).abs() < 1.0, "{mark} {letter}");

    // Unfinished code gets a `+` line at Enter, as R's console does, and
    // nothing runs; once finished, Enter runs all of it. Typed at once
    // after a run, while the kernel still reads the Variables list (the
    // daemon answers "unknown" then): Enter waits for the read. A binding
    // that takes 0.6 seconds to read makes that read last.
    app.type_text(
        "id:console-input",
        "makeActiveBinding(\"slow\", function() Sys.sleep(0.6), globalenv()); \"bound\"",
    )
    .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("id:console-runs >> text:[1] \"bound\"", slow)
        .unwrap();
    app.wait_for_within("id:console-input-box >> id:console-prompt-mark", wait)
        .unwrap();
    app.type_text("id:console-input", "total <- 1 +").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("id:console-input-box >> text:/^\\+/", wait)
        .unwrap();
    app.wait_until("two lines", wait, |s| draft_lines(s) == 2)
        .unwrap();
    assert!(
        !app.screen()
            .matches("id:console-runs >> text:/total <- 1/")
            .unwrap()
    );
    app.type_text("id:console-input", "2 +").unwrap();
    app.press_key("enter").unwrap();
    app.wait_until("a third line", wait, |s| draft_lines(s) == 3)
        .unwrap();
    app.type_text("id:console-input", "3").unwrap();
    app.press_key("enter").unwrap();
    app.wait_until("the sum ran", wait, |s| {
        draft_lines(s) == 1 && !s.matches("id:console-input-box >> text:/^\\+/").unwrap()
    })
    .unwrap();
    // Its run: `>` before its first line, `+` before the next two.
    app.wait_for_within("id:console-runs >> text:/total <- 1/", wait)
        .unwrap();
    let pluses = app
        .screen()
        .texts()
        .into_iter()
        .filter(|t| t.starts_with('+'))
        .count();
    assert_eq!(pluses, 2, "{:?}", app.screen().texts());
    app.type_text("id:console-input", "total").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("id:console-runs >> text:[1] 6", slow)
        .unwrap();

    // A read longer than Enter's second (Juanjose, 2026-12-17, Q1458 B): R
    // is still busy after it, and the session's own R, started apart and
    // running nothing, says the code isn't finished, long before the read
    // (five seconds) ends. Finished, it runs once the read has.
    app.type_text(
        "id:console-input",
        "rm(slow); makeActiveBinding(\"slower\", function() { Sys.sleep(5); 1 }, globalenv()); \"slower\"",
    )
    .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("id:console-runs >> text:[1] \"slower\"", slow)
        .unwrap();
    app.wait_for_within("id:console-input-box >> id:console-prompt-mark", wait)
        .unwrap();
    app.type_text("id:console-input", "later <- 10 +").unwrap();
    let pressed = Instant::now();
    app.press_key("enter").unwrap();
    app.wait_for_within("id:console-input-box >> text:/^\\+/", wait)
        .unwrap();
    let took = pressed.elapsed();
    assert!(took < Duration::from_millis(3500), "{took:?}");
    assert_eq!(draft(app.screen()).lines().next(), Some("later <- 10 +"));
    app.wait_until("two lines", wait, |s| draft_lines(s) == 2)
        .unwrap();
    assert!(
        !app.screen()
            .matches("id:console-runs >> text:/later <- 10/")
            .unwrap()
    );
    app.type_text("id:console-input", "1; rm(slower); later")
        .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("id:console-runs >> text:[1] 11", slow)
        .unwrap();

    // Typing after a press in old output goes to the prompt (Juanjose,
    // 2026-12-03, as in RStudio): a run's code takes the press, and a
    // letter typed there goes to the prompt, which then has the keys (its
    // Backspace takes the letter back).
    app.press("id:console-runs >> text:1 + 1").unwrap();
    app.press_key("q").unwrap();
    app.wait_until("q at the prompt", wait, |s| draft(s) == "q")
        .unwrap();
    app.press_key("backspace").unwrap();
    app.wait_until("the prompt's Backspace", wait, |s| draft(s).is_empty())
        .unwrap();
    // Copying, and the keys that move or extend a selection, stay with the
    // run's code (a single press: its caret's line is copied).
    app.wait(Duration::from_secs(1)).unwrap();
    app.press("id:console-runs >> text:1 + 1").unwrap();
    app.press_key("mod+c").unwrap();
    app.press_key("shift+right").unwrap();
    app.press_key("left").unwrap();
    assert!(
        app.screen()
            .clipboard()
            .is_some_and(|c| c.trim() == "1 + 1"),
        "{:?}",
        app.screen().clipboard()
    );
    assert_eq!(draft(app.screen()), "");
    // While the kernel asks a question, typing there goes to the answer.
    app.type_text("id:console-input", "sample <- readline(\"Sample? \")")
        .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("id:console-answer", slow).unwrap();
    app.press("id:console-runs >> text:1 + 1").unwrap();
    app.press_key("q").unwrap();
    app.wait_until("q in the answer", wait, |s| {
        s.input_text("id:console-answer").unwrap() == Some("q")
    })
    .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_gone("id:console-answer", slow).unwrap();

    // While code runs, the running mark stands in the prompt's place; what is
    // typed meanwhile is queued at Enter and runs after it, once finished:
    // unfinished, it gets its `+` line while the code still runs, the
    // session's own R saying so (Juanjose, 2026-12-17, Q1458 B).
    app.type_text("id:console-input", "Sys.sleep(6)").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("id:console-input-box >> id:console-busy", wait)
        .unwrap();
    app.type_text("id:console-input", "more <- 20 +").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("id:console-input-box >> text:/^\\+/", wait)
        .unwrap();
    assert!(
        app.screen()
            .matches("id:console-input-box >> id:console-busy")
            .unwrap()
    );
    assert!(
        !app.screen()
            .matches("id:console-runs >> text:/more <- 20/")
            .unwrap()
    );
    app.type_text("id:console-input", "2; more").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("id:console-runs >> text:[1] 22", slow)
        .unwrap();
    app.wait_for_gone("id:console-input-box >> id:console-busy", wait)
        .unwrap();
    assert!(
        app.screen()
            .matches("id:console-input-box >> id:console-prompt-mark")
            .unwrap()
    );

    // Minimized, the prompt line shows alone at the top of the transcript's
    // place (Juanjose, 2026-11-29), as before its parts were listed bottom
    // up.
    let top = |app: &Headless, selector: &str| {
        app.screen()
            .layout(selector)
            .unwrap()
            .unwrap()
            .bounds
            .origin
            .y
            .0
    };
    app.press("id:console-fold").unwrap();
    app.wait_for_gone("id:console-runs >> text:[1] 2", wait)
        .unwrap();
    let (line, place) = (
        top(&app, "id:console-input-box"),
        top(&app, "id:console-transcript"),
    );
    assert!((line - place).abs() < 1.0, "{line} {place}");
    app.press("id:console-fold").unwrap();
    app.wait_for_within("id:console-runs >> text:[1] 2", wait)
        .unwrap();

    // R stops with nothing running in it, and Enter is pressed before anybody
    // has noticed: the code didn't run and stands at the prompt still, also
    // at that of the R started next.
    app.type_text("id:console-input", "7 * 6").unwrap();
    support::recovery::signal_those(&root, "--session-mode", "-KILL");
    app.press_key("enter").unwrap();
    app.wait_for_within("text:No kernel running", wait).unwrap();
    app.wait_until("the code at the prompt", wait, |s| draft(s) == "7 * 6")
        .unwrap();
    // Whichever comes first, R's end or the run's refusal; and the line
    // above it pushes no code out of the full Console.
    app.wait_for_within("text:R has stopped, so this didn’t run.", wait)
        .unwrap();
    app.wait(Duration::from_millis(500)).unwrap();
    let bottom = |app: &Headless, selector: &str| {
        let at = app.screen().layout(selector).unwrap().unwrap().bounds;
        (at.origin.y + at.size.height).0
    };
    let (code, place) = (
        bottom(&app, "id:console-input-box"),
        bottom(&app, "id:console-transcript"),
    );
    assert!(code <= place + 1.0, "{code} {place}");
    assert!(
        app.screen()
            .matches("text:R has stopped, so this didn’t run.")
            .unwrap()
    );
    // The caret is at its end, as it was.
    app.type_text("id:console-input", " + 0").unwrap();
    app.wait_until("typed after it", wait, |s| draft(s) == "7 * 6 + 0")
        .unwrap();
    app.press("id:console-kernel").unwrap();
    app.wait_for_within("id:kernel-console-prompt-ark", wait)
        .unwrap();
    app.press("id:kernel-console-prompt-ark").unwrap();
    app.wait_for_within("text:No variables yet.", slow).unwrap();
    assert_eq!(draft(app.screen()), "7 * 6 + 0");
    app.type_text("id:console-input", "").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("id:console-runs >> text:[1] 42", slow)
        .unwrap();

    // A line over the prompt, whichever it is, pushes neither itself nor the
    // prompt out of a full Console (Juanjose, 2026-12-25): not as it comes,
    // and at no height that the pane can have.
    app.type_text("id:console-input", "cat(1:60, sep = \"\\n\")")
        .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("id:console-runs >> text:/59\n60/", slow)
        .unwrap();
    app.wait_for_gone("id:console-input-box >> id:console-busy", wait)
        .unwrap();
    support::recovery::signal_those(&root, "--session-mode", "-KILL");
    let mut wrong = Vec::new();
    wrong.extend(whole(&mut app, "The kernel stopped.", "R stops").err());
    app.type_text("id:console-input", "7 * 6").unwrap();
    app.press_key("enter").unwrap();
    let line = "Choose a kernel to run code in the Console.";
    wrong.extend(whole(&mut app, line, "Enter without R").err());
    // Asked for less than it can have, the pane stays at its lowest.
    drag_console(&mut app, 60.0);
    wrong.extend(whole(&mut app, line, "at its lowest").err());
    drag_console(&mut app, 400.0);
    drag_console(&mut app, 200.0);
    wrong.extend(whole(&mut app, line, "dragged lower").err());
    app.press("id:console-fold").unwrap();
    app.wait_for_gone("id:console-runs", wait).unwrap();
    app.press("id:console-fold").unwrap();
    wrong.extend(whole(&mut app, line, "opened again").err());
    drag_console(&mut app, 60.0);
    app.set_viewport(size(px(1650.0), px(480.0))).unwrap();
    wrong.extend(whole(&mut app, line, "in a low window").err());
    assert!(wrong.is_empty(), "{wrong:#?}");

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
