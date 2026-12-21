//! A conversation opened from History shows its end, its newest message
//! and what that made, and follows it (`docs/decisions/agents.md`,
//! Following the newest output; Juanjose, 2026-12-21: "打开之前关闭的对话先显示
//! 最近一条消息的输出，目前是从第一条开始").
//!
//! Before, a History row's press asked for the scroll to the end under the
//! row, which went with History as it closed, so the scroll never came and
//! the conversation opened at its first message. The rows are pressed here
//! as a click presses them: one conversation while its reply still comes,
//! and one ended, long, with a plot under its last message.
//!
//! Against a fresh home, an isolated daemon and a Codex stand-in; it never
//! contacts a provider. The reply is about human marker genes.

#![cfg(target_os = "macos")]

use std::{path::PathBuf, process::Stdio, time::Duration};

use nsh_core::geometry::{Bounds, Points};
use nsh_testing::{Headless, Screen};
use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

/// The conversation's scroll view and the column it scrolls.
const VIEW: &str = "id:agent-transcript";
const ITEMS: &str = "id:agent-transcript-items";
const LATEST: &str = "id:agent-latest";
/// The long conversation's title in History, and the short one's.
const LONG: &str = "List human marker genes slowly";
const SHORT: &str = "Say hello";

fn bounds(s: &Screen, selector: &str) -> Option<Bounds<Points>> {
    s.layout(selector).ok().flatten().map(|l| l.bounds)
}

/// How far the column's end is below the view's: 0 at the end.
fn below_end(s: &Screen) -> Option<f32> {
    let (view, items) = (bounds(s, VIEW)?, bounds(s, ITEMS)?);
    Some((items.origin.y.0 + items.size.height.0) - (view.origin.y.0 + view.size.height.0))
}

/// At its end, following it (no Latest), and outgrowing the view: a
/// conversation that fits would be at its end opened anyhow.
fn at_end(s: &Screen) -> bool {
    let (Some(view), Some(items), Some(below)) = (bounds(s, VIEW), bounds(s, ITEMS), below_end(s))
    else {
        return false;
    };
    items.size.height.0 > view.size.height.0 + 300.0
        && below.abs() < 1.0
        && !s.matches(LATEST).unwrap_or(true)
}

/// Whether `selector` shows whole in the conversation, above the message
/// box's top edge.
fn in_view(s: &Screen, selector: &str) -> bool {
    let (Some(view), Some(edge), Some(it)) = (
        bounds(s, VIEW),
        bounds(s, "id:agent-box-grip"),
        bounds(s, selector),
    ) else {
        return false;
    };
    it.origin.y.0 >= view.origin.y.0 && it.origin.y.0 + it.size.height.0 <= edge.origin.y.0
}

/// Opens the conversation titled `title` from History with a press on its
/// row, as a click does.
fn open_from_history(app: &mut Headless, title: &str, wait: Duration) {
    app.press("id:agent-history").unwrap();
    let row = format!("id:agent-history-item >> text:{title}");
    app.wait_for_within(&row, wait).unwrap();
    app.press(&row).unwrap();
    app.wait_for_gone("id:agent-history-search", wait).unwrap();
}

/// Waits until the open conversation is at its end and following it, and
/// checks that it stays there.
fn opens_at_end(app: &mut Headless, what: &str, wait: Duration) {
    if let Err(err) = app.wait_until(&format!("{what}: at its end"), wait, at_end) {
        let s = app.screen();
        panic!(
            "{err}; {:?} below the end, Latest {:?}",
            below_end(s),
            s.matches(LATEST)
        );
    }
    app.wait(Duration::from_millis(500)).unwrap();
    assert!(at_end(app.screen()), "{what}: left its end");
}

/// Lets the stand-in send a batch of lines after the test's next step.
struct Reply {
    steps: PathBuf,
    next: usize,
    lines: usize,
}

impl Reply {
    fn send(&mut self, lines: usize) {
        let draft = self.steps.join("next");
        std::fs::write(&draft, lines.to_string()).unwrap();
        std::fs::rename(draft, self.steps.join(self.next.to_string())).unwrap();
        self.next += 1;
    }

    fn advance(&mut self, app: &mut Headless, lines: usize, wait: Duration) {
        self.send(lines);
        self.lines += lines;
        app.wait_for_within(&format!("text:/^Line {}: /", self.lines), wait)
            .unwrap();
    }
}

#[test]
fn a_conversation_opened_from_history_shows_its_end() {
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
    let mut reply = Reply {
        steps: root.join("reply-steps"),
        next: 0,
        lines: 1,
    };
    for folder in [
        &home,
        &project,
        &bin,
        &project.join(".sandhill"),
        &reply.steps,
    ] {
        std::fs::create_dir_all(folder).unwrap();
    }
    support::fake_codex(&bin.join("codex"), &python);
    let search = std::env::join_paths([bin.clone()].into_iter().chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
    .unwrap();
    // The plot comes from a kernel of the test's Python.
    let has_kernel = support::interpreter_probe(&python, &["-IB", "-c", "import ipykernel"], &home)
        .is_some_and(|output| output.status.success());
    let jupyter = root.join("jupyter");
    if has_kernel {
        let kernel = jupyter.join("kernels/python3");
        std::fs::create_dir_all(&kernel).unwrap();
        std::fs::write(
            kernel.join("kernel.json"),
            json!({"argv": [python, "-m", "ipykernel_launcher", "-f", "{connection_file}"],
                "display_name": "Test Python", "language": "python"})
            .to_string(),
        )
        .unwrap();
    } else {
        eprintln!("no ipykernel for the test's Python: the long conversation ends without a plot");
    }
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
            .env("JUPYTER_PATH", &jupyter)
            .env("CODEX_HOME", home.join("codex"))
            .env("CLAUDE_CONFIG_DIR", home.join("claude"))
            .env_remove("OPENAI_API_KEY")
            .env_remove("ANTHROPIC_API_KEY")
            .env("FAKE_CODEX_REPLY_STEPS", &reply.steps)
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

    let mut app = Headless::start(support::app_config(1650.0, 962.0)).unwrap();
    let wait = Duration::from_secs(45);
    app.wait_for_within("id:welcome-sidebar", wait).unwrap();
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", wait).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_within("id:agent-composer", wait).unwrap();

    // A long reply that is still coming.
    app.type_text("id:agent-composer", LONG).unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("id:agent-reply", wait).unwrap();
    reply.advance(&mut app, 60, wait);

    // Another conversation, then the long one again from History while its
    // reply still comes: its end, following what comes next.
    app.press("id:agent-new").unwrap();
    app.wait_for_within("id:agent-composer", wait).unwrap();
    app.type_text("id:agent-composer", SHORT).unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("text:Local agent reply.", wait)
        .unwrap();
    open_from_history(&mut app, LONG, wait);
    opens_at_end(&mut app, "opened while its reply comes", wait);
    assert!(
        in_view(app.screen(), &format!("text:/^Line {}: /", reply.lines)),
        "the newest line is not in view"
    );
    reply.advance(&mut app, 8, wait);
    opens_at_end(&mut app, "the reply going on", wait);

    // The reply ends, and a plot comes under the last message.
    reply.send(0);
    app.wait_for_within("text:/End of the list\\./", wait)
        .unwrap();
    app.wait_until("the turn to end", Duration::from_secs(90), |s| {
        s.accessibility(Some("id:agent-send"))
            .ok()
            .flatten()
            .and_then(|button| button.label)
            .as_deref()
            == Some("Send")
    })
    .unwrap();
    let last = if has_kernel {
        app.type_text("id:agent-composer", "Make a plot").unwrap();
        app.press("id:agent-send").unwrap();
        app.wait_for_within("text:Made a plot.", wait).unwrap();
        app.wait_for_within("id:agent-made-plot", wait).unwrap();
        "text:Made a plot."
    } else {
        "text:/End of the list\\./"
    };

    // The short one, then the long one from History: its end, the newest
    // message and the plot it made in view, above the message box.
    open_from_history(&mut app, SHORT, wait);
    app.wait_for_within("id:agent-transcript >> text:Local agent reply.", wait)
        .unwrap();
    open_from_history(&mut app, LONG, wait);
    opens_at_end(&mut app, "opened ended", wait);
    let s = app.screen();
    assert!(in_view(s, last), "the newest message is not in view");
    if has_kernel {
        assert!(in_view(s, "id:agent-made-plot"), "the plot is not in view");
    }

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
