//! The Console's completion with real kernels, against a home and a daemon
//! of the test's own: the list while typing and on Tab, which keys accept
//! and close it, for Python (the kernel answers) and R with Ark (Ark's
//! language server answers: Ark gives the kernel's own completion request
//! nothing, which left the Console without a list, 2026-11-26).
//!
//! Skips (with a message) the kernels that aren't installed: Python needs
//! `ipykernel`, R needs `ark` and `R` on PATH.

#![cfg(target_os = "macos")]

use std::{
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

/// R's path, when IRkernel is installed for it.
fn irkernel() -> Option<PathBuf> {
    let found = Command::new("Rscript")
        .args([
            "-e",
            "cat(file.path(R.home('bin'), 'R'), find.package('IRkernel'))",
        ])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&found.stdout).to_string();
    let r = text.split_whitespace().next()?;
    (found.status.success() && text.split_whitespace().count() == 2).then(|| PathBuf::from(r))
}

/// Ark, when R is installed too.
fn ark() -> Option<PathBuf> {
    let r = Command::new("R")
        .arg("--version")
        .stdout(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    let found = Command::new("which").arg("ark").output().ok()?;
    (r && found.status.success())
        .then(|| PathBuf::from(String::from_utf8_lossy(&found.stdout).trim()))
}

fn kernelspec(jupyter: &Path, name: &str, spec: serde_json::Value) {
    let dir = jupyter.join("kernels").join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("kernel.json"), spec.to_string()).unwrap();
}

/// Starts kernel `name` in the Console from its picker and waits until it
/// runs code.
fn start(app: &mut Headless, name: &str, ready: &str, check: &str, wait: Duration) {
    app.press("id:console-kernel").unwrap();
    app.wait_for_within(&format!("id:kernel-{name}"), wait)
        .unwrap();
    app.press(&format!("id:kernel-{name}")).unwrap();
    ready_to_type(app, ready, check, wait);
}

/// Waits until the Console's new kernel runs code: `ready` typed, `check`
/// shown.
fn ready_to_type(app: &mut Headless, ready: &str, check: &str, wait: Duration) {
    app.wait_for_within("id:console-input", wait).unwrap();
    // The input belongs to the session once it is the Console's (a draft
    // is kept per session): Variables then shows the new kernel's, empty
    // (the capsule names a kernel already while it starts).
    app.wait_for_within("text:No variables yet.", Duration::from_secs(120))
        .unwrap();
    app.type_text("id:console-input", ready).unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within(&format!("text:{check}"), Duration::from_secs(120))
        .unwrap();
}

/// Waits for the signature hint after a call's `(`. When the completion
/// list opened too, the two never cover each other (Juanjose saw the hint drawn
/// over the list): the Console's prompt follows its output, so its list
/// opens as in scripts (Juanjose, 2026-12-03), under the line with the
/// hint over it, or over the line near the window's foot, the hint waiting
/// for it; either way the hint shows once Escape closes the list.
fn hint_after_list(app: &mut Headless, wait: Duration) {
    let (hint, list) = ("id:signature-hint", "id:editor-completion");
    app.wait_until("the hint or the list", wait, |s| {
        s.matches(hint).unwrap() || s.matches(list).unwrap()
    })
    .unwrap();
    app.wait(Duration::from_millis(600)).unwrap();
    apart(app);
    if app.screen().matches(list).unwrap() {
        let place = |selector: &str| app.screen().layout(selector).unwrap().unwrap().bounds;
        if place(list).origin.y.0 < place("id:console-input").origin.y.0 {
            assert!(
                !app.screen().matches(hint).unwrap(),
                "the hint waits while the list opens over the Console's line"
            );
        }
        // The list and its documentation share one floating surface
        // (white in light, as the headless driver draws).
        let surface = app.screen().view_style(list).unwrap().unwrap();
        assert_eq!(surface.background_color, Some(0xFFFFFFFF), "{surface:?}");
        app.press_key("escape").unwrap();
        app.wait_for_gone(list, wait).unwrap();
    }
    app.wait_for_within(hint, wait).unwrap();
}

/// The signature hint and the completion list, when both show, don't
/// meet.
fn apart(app: &Headless) {
    let place = |selector: &str| {
        app.screen()
            .layout(selector)
            .ok()
            .flatten()
            .map(|l| l.bounds)
    };
    if let (Some(a), Some(b)) = (place("id:signature-hint"), place("id:editor-completion")) {
        let meet = a.origin.x.0 < b.origin.x.0 + b.size.width.0
            && b.origin.x.0 < a.origin.x.0 + a.size.width.0
            && a.origin.y.0 < b.origin.y.0 + b.size.height.0
            && b.origin.y.0 < a.origin.y.0 + a.size.height.0;
        assert!(!meet, "the hint {a:?} covers the list {b:?}");
    }
}

#[test]
fn console_completes_with_python_and_ark() {
    let Some(exe) = sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let (python, ark, irkernel) = (common::python_with_ipykernel(), ark(), irkernel());
    if python.is_none() && ark.is_none() && irkernel.is_none() {
        eprintln!("skipping: no Python with ipykernel, R with Ark or R with IRkernel");
        return;
    }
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
    // Kernels of the test's own, named so no other kernel on this Mac
    // shares their names.
    if let Some(python) = &python {
        kernelspec(
            &jupyter,
            "console-test-python",
            json!({"argv": [python, "-m", "ipykernel_launcher", "-f", "{connection_file}"],
                   "display_name": "Console Test Python", "language": "python"}),
        );
    }
    if let Some(ark) = &ark {
        kernelspec(
            &jupyter,
            "console-test-ark",
            json!({"argv": [ark, "--connection_file", "{connection_file}", "--session-mode", "notebook"],
                   "display_name": "Console Test Ark", "language": "R", "env": {"RUST_LOG": "error"}}),
        );
    }
    if let Some(r) = &irkernel {
        kernelspec(
            &jupyter,
            "console-test-ir",
            json!({"argv": [r, "--slave", "-e", "IRkernel::main()", "--args", "{connection_file}"],
                   "display_name": "Console Test IRkernel", "language": "R"}),
        );
    }
    std::fs::write(project.join("notes.txt"), "a file\n").unwrap();
    // The project's Python, offered by the empty panes.
    if python.is_some() {
        std::fs::create_dir_all(project.join(".sandhill")).unwrap();
        std::fs::write(
            project.join(".sandhill/project.toml"),
            "[kernels]\npython = \"console-test-python\"\n",
        )
        .unwrap();
    }
    let log = std::fs::File::create(root.join("daemon.log")).unwrap();
    let mut serve = Command::new(&exe)
        .arg("--state-dir")
        .arg(&state)
        .arg("serve")
        .env("HOME", &home)
        .env("JUPYTER_PATH", &jupyter)
        .envs(common::daemon_env(temp.path(), false))
        .stdin(Stdio::null())
        .stderr(log)
        .spawn()
        .unwrap();
    support::wait_for_daemon(&socket, &mut serve);
    // This is the only test in its process.
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&temp, &exe, false);
        std::env::set_var("SANDHILL_SOCKET", &socket);
        std::env::set_var("SANDHILL_STATE_DIR", &state);
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();

    let mut config = EngineConfig::new(Root::of::<sandhill::App>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(1650.0), px(962.0));
    let mut app = Headless::start(config).unwrap();
    let wait = Duration::from_secs(60);
    app.wait_for_within("id:start-page", wait).unwrap();
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", wait).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_gone("id:trust-folder", wait).unwrap();
    app.press("id:tab-console").unwrap();
    // With no kernel, the editor, Variables and the Console say what is
    // missing and offer the next step (Juanjose, 2026-11-26).
    app.wait_for_within("id:editor-empty >> text:Nothing open", wait)
        .unwrap();
    app.wait_for_within("id:editor-new-notebook", wait).unwrap();
    // The left column opens on Files; Variables is its second icon tab.
    app.press("id:tab-variables").unwrap();
    app.wait_for_within("id:variables-empty >> text:No kernel running", wait)
        .unwrap();
    app.wait_for_within("id:console-empty >> text:No kernel running", wait)
        .unwrap();
    // Choose Kernel… opens the Console's picker.
    // It is the one kernel picker: new kernels by language, named with
    // the language's mark, or, with none, "No kernels found" and an offer
    // of R and Python.
    app.press("id:variables-empty >> id:choose-kernel").unwrap();
    app.wait_for_within("id:console-kernel-menu", wait).unwrap();
    if python.is_some() {
        app.wait_for_within("id:console-kernel-menu >> text:New Python kernel", wait)
            .unwrap();
    } else {
        app.wait_for_within(
            "id:console-kernel-menu >> id:kernel-menu-r-and-python",
            wait,
        )
        .unwrap();
    }
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:console-kernel-menu", wait).unwrap();

    if python.is_some() {
        // Both panes offer the project's Python after its settings arrive.
        app.wait_for_within(
            "id:variables-empty >> id:start-offered-kernel >> text:/^Start Python /",
            wait,
        )
        .unwrap();
        app.wait_for_within(
            "id:console-empty >> id:start-offered-kernel >> text:/^Start Python /",
            wait,
        )
        .unwrap();
        app.press("id:console-empty >> id:start-offered-kernel")
            .unwrap();
        ready_to_type(
            &mut app,
            "import os; word = 'text'; print('python ' + 'ready')",
            "python ready",
            wait,
        );
        app.wait_for_gone("id:console-empty", wait).unwrap();
        app.wait_for_gone("id:variables-empty", wait).unwrap();
        // At the narrowest window (720 points) the Console's header has no
        // room to spare: the kernel picker's name gives way, down to its dot
        // and chevron, then the tabs scroll sideways; nothing is drawn over
        // the tabs (the title bar thread saw the picker's name over Console,
        // Terminal and Jobs, 2026-11-29), and the buttons and the fold
        // button stay whole in the header.
        let edges = |s: &nsh_testing::Screen, id: &str| {
            let b = s.layout(&format!("id:{id}")).unwrap().unwrap().bounds;
            (b.origin.x.0, b.origin.x.0 + b.size.width.0)
        };
        let wide = edges(app.screen(), "console-kernel");
        app.set_viewport(size(px(720.0), px(962.0))).unwrap();
        app.wait_until("the picker shortened", wait, |s| {
            let (left, right) = edges(s, "console-kernel");
            right - left < wide.1 - wide.0 - 20.0
        })
        .unwrap();
        let s = app.screen();
        let tabs = edges(s, "console-tabs");
        let picker = edges(s, "console-kernel");
        let head = edges(s, "console-head");
        let fold = edges(s, "console-fold");
        assert!(tabs.1 <= picker.0 + 0.5, "{tabs:?} {picker:?}");
        assert!(
            picker.1 - picker.0 >= 40.0,
            "the dot and chevron stay: {picker:?}"
        );
        assert!(fold.1 <= head.1 + 0.5, "{fold:?} {head:?}");
        assert!(s.matches("id:console-tabs >> id:tab-console").unwrap());
        app.set_viewport(size(px(1650.0), px(962.0))).unwrap();
        app.wait_until("the picker's name back", wait, |s| {
            let (left, right) = edges(s, "console-kernel");
            (right - left - (wide.1 - wide.0)).abs() < 1.0
        })
        .unwrap();
        // The picker lists the running session first, then new kernels.
        app.press("id:console-kernel").unwrap();
        app.wait_for_within("id:console-kernel-menu >> text:Live sessions", wait)
            .unwrap();
        app.wait_for_within("id:console-kernel-menu >> text:New Python kernel", wait)
            .unwrap();
        app.press_key("escape").unwrap();
        app.wait_for_gone("id:console-kernel-menu", wait).unwrap();
        // After `.` the list opens at once; Return takes the item, not
        // the line (an accepted function gets its `()`).
        app.type_text("id:console-input", "os.getc").unwrap();
        app.wait_for_within("text:getcwd", wait).unwrap();
        app.press_key("enter").unwrap();
        app.wait_for_within(r"id:console-input >> text:/^os\.getcwd(\(\))?$/", wait)
            .unwrap();
        app.wait_for_gone("text:getcwd", wait).unwrap();
        app.press_key("mod+a").unwrap();
        app.press_key("backspace").unwrap();
        // Escape closes the list; Tab opens it again at once, and takes
        // the item.
        app.type_text("id:console-input", "word.upp").unwrap();
        app.wait_for_within("text:upper", wait).unwrap();
        app.press_key("escape").unwrap();
        app.wait_for_gone("text:upper", wait).unwrap();
        app.press_key("tab").unwrap();
        app.wait_for_within("text:upper", wait).unwrap();
        app.press_key("tab").unwrap();
        app.wait_for_within(r"id:console-input >> text:/^word\.upper(\(\))?$/", wait)
            .unwrap();
        app.wait_for_gone("text:upper", wait).unwrap();
        if app
            .screen()
            .matches("id:console-input >> text:word.upper")
            .unwrap()
        {
            app.type_text("id:console-input", "()").unwrap();
        }
        app.press_key("mod+right").unwrap();
        // With the list closed, Return runs the line.
        app.type_text("id:console-input", " == 'TEXT'").unwrap();
        app.press_key("enter").unwrap();
        app.wait_for_within("text:True", wait).unwrap();
        // Up still walks the history.
        app.press_key("up").unwrap();
        app.wait_for_within("id:console-input >> text:word.upper() == 'TEXT'", wait)
            .unwrap();
        app.press_key("mod+a").unwrap();
        app.press_key("backspace").unwrap();
        // The signature hint goes when its line runs with the caret still
        // in the call (Juanjose saw it stay over the emptied input), on
        // Escape (and stays closed for that call), when the caret leaves
        // the call, and when the input loses the focus.
        let hint = "id:signature-hint";
        app.type_text("id:console-input", "abs(").unwrap();
        hint_after_list(&mut app, wait);
        // Code, a point under the code size (14 by default).
        let size = app
            .screen()
            .span_style("id:signature-hint >> text:/^abs/")
            .unwrap()
            .font_size;
        assert_eq!(size, px(13.0));
        // Over the prompt's line, not on it.
        let place =
            |app: &Headless, selector: &str| app.screen().layout(selector).unwrap().unwrap().bounds;
        let (shown, input) = (place(&app, hint), place(&app, "id:console-input-box"));
        assert!(
            shown.origin.y.0 + shown.size.height.0 <= input.origin.y.0 + 0.5,
            "{shown:?} {input:?}"
        );
        app.type_text("id:console-input", "-3").unwrap();
        app.wait_for_within(r"id:console-input >> text:/^abs\(-3\)?$/", wait)
            .unwrap();
        apart(&app);
        if app.screen().matches("id:editor-completion").unwrap() {
            app.press_key("escape").unwrap();
        }
        app.wait_for_within(hint, wait).unwrap();
        app.press_key("enter").unwrap();
        app.wait_for_gone(hint, wait).unwrap();
        app.wait_for_within("text:3", wait).unwrap();
        // Escape closes the hint and nothing else: the Console stays
        // open (an open completion list takes the first Escape).
        app.type_text("id:console-input", "abs(").unwrap();
        hint_after_list(&mut app, wait);
        app.press_key("escape").unwrap();
        app.wait_for_gone(hint, wait).unwrap();
        assert!(
            app.screen().matches("id:console-input").unwrap(),
            "the Console stays open"
        );
        app.type_text("id:console-input", "-1, ").unwrap();
        app.wait(Duration::from_millis(800)).unwrap();
        assert!(!app.screen().matches(hint).unwrap(), "closed for this call");
        app.press_key("mod+a").unwrap();
        app.press_key("backspace").unwrap();
        app.type_text("id:console-input", "abs(").unwrap();
        hint_after_list(&mut app, wait);
        app.press_key("mod+left").unwrap();
        app.wait_for_gone(hint, wait).unwrap();
        app.press_key("mod+right").unwrap();
        app.press_key("left").unwrap();
        app.press_key("backspace").unwrap();
        app.type_text("id:console-input", "(").unwrap();
        hint_after_list(&mut app, wait);
        app.type_text("id:agent-composer", "").unwrap();
        app.wait_for_gone(hint, wait).unwrap();
        // Switching the bottom pane to the Terminal takes it too.
        app.type_text("id:console-input", "").unwrap();
        app.press_key("mod+a").unwrap();
        app.press_key("backspace").unwrap();
        app.type_text("id:console-input", "abs(").unwrap();
        hint_after_list(&mut app, wait);
        app.press("id:tab-terminal").unwrap();
        app.wait_for_gone(hint, wait).unwrap();
        app.press("id:tab-console").unwrap();
        app.wait_for_within("id:console-input", wait).unwrap();
        app.type_text("id:console-input", "").unwrap();
        app.press_key("mod+a").unwrap();
        app.press_key("backspace").unwrap();
    } else {
        eprintln!("skipping Python: no python3 with ipykernel");
    }

    if ark.is_some() {
        // A hint open over Python's line goes when the Console changes to
        // another kernel (Juanjose saw Python's hint stay over R's empty
        // input), and the completion list with it.
        let hinted = python.is_some();
        if hinted {
            app.type_text("id:console-input", "abs(").unwrap();
            hint_after_list(&mut app, wait);
        }
        app.press("id:console-kernel").unwrap();
        app.wait_for_within("id:kernel-console-test-ark", wait)
            .unwrap();
        app.press("id:kernel-console-test-ark").unwrap();
        if hinted {
            app.wait_for_gone("id:signature-hint", wait).unwrap();
            assert!(!app.screen().matches("id:editor-completion").unwrap());
        }
        ready_to_type(
            &mut app,
            "samples <- data.frame(condition_label = 7); cat('r', 'ready\\n')",
            "r ready",
            wait,
        );
        // Ark's language server sees the live session: `$` lists the
        // data frame's columns at once.
        app.type_text("id:console-input", "samples$con").unwrap();
        app.wait_for_within("text:condition_label", wait).unwrap();
        app.press_key("tab").unwrap();
        app.wait_for_within("id:console-input >> text:samples$condition_label", wait)
            .unwrap();
        app.press_key("enter").unwrap();
        app.wait_for_within("text:[1] 7", wait).unwrap();
        // After `::` too, and Tab reopens a closed list.
        app.type_text("id:console-input", "base::paste").unwrap();
        app.wait_for_within("text:paste0", wait).unwrap();
        app.press_key("escape").unwrap();
        app.wait_for_gone("text:paste0", wait).unwrap();
        app.press_key("tab").unwrap();
        app.wait_for_within("text:paste0", wait).unwrap();
        app.press_key("escape").unwrap();
    } else {
        eprintln!("skipping R: no ark (with R) on PATH");
    }

    if irkernel.is_some() {
        start(
            &mut app,
            "console-test-ir",
            "cat('ir', 'ready\\n')",
            "ir ready",
            wait,
        );
        // IRkernel answers itself; after `library(` the session's
        // installed packages are offered too.
        app.type_text("id:console-input", "library(sta").unwrap();
        app.wait_for_within("text:stats4", wait).unwrap();
        app.press_key("escape").unwrap();
        app.wait_for_gone("text:stats4", wait).unwrap();
    } else {
        eprintln!("skipping IRkernel: R without IRkernel");
    }

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
