//! The AI pane follows a conversation's newest output only while the
//! reader is at its end (Juanjose, 2026-12-15: "AI面板输出时会一直跳到最下面，
//! 滚动到上面的内容时，自动跳到最底部，没有办法一边看输出，一边让ai工作").
//!
//! At the end, the reply streaming in keeps the end in view. Scrolled up,
//! what the reader looks at stays where it is while the reply grows, and
//! Latest shows under it; Latest, or scrolling back to the end, follows
//! again, and so does the reader's own next message. (Opening a
//! conversation from History shows its end: `agent_open_end.rs`.)
//!
//! Before, every piece of the reply took the conversation back to its end.
//!
//! Against a fresh home, an isolated daemon and a Codex stand-in that
//! writes a long reply piece by piece; it never contacts a provider. The
//! reply is about human marker genes.

use std::{path::PathBuf, process::Stdio, time::Duration};

use nsh_core::geometry::{Bounds, Points, point, px};
use nsh_testing::Headless;

use crate::{common, support};

/// The conversation's scroll view and the column it scrolls.
const VIEW: &str = "id:agent-transcript";
const ITEMS: &str = "id:agent-transcript-items";
const LATEST: &str = "id:agent-latest";

fn bounds(app: &Headless, selector: &str) -> Bounds<Points> {
    app.screen()
        .layout(selector)
        .unwrap()
        .unwrap_or_else(|| panic!("no {selector}"))
        .bounds
}

/// How far the column's end is below the top of the pane's foot, the message
/// box, which floats over the view on Liquid Glass: 0 at the end.
fn gap(s: &nsh_testing::Screen) -> Option<f32> {
    let of = |id| s.layout(id).ok().flatten().map(|l| l.bounds);
    let (items, foot) = (of(ITEMS)?, of("id:agent-foot")?);
    Some(items.origin.y.0 + items.size.height.0 - foot.origin.y.0)
}

fn below_end(app: &Headless) -> f32 {
    gap(app.screen()).expect("the conversation and its foot")
}

fn at_end(s: &nsh_testing::Screen) -> bool {
    gap(s).is_some_and(|gap| gap.abs() < 1.0)
}

fn items_height(s: &nsh_testing::Screen) -> f32 {
    s.layout(ITEMS)
        .ok()
        .flatten()
        .map_or(0.0, |l| l.bounds.size.height.0)
}

/// Lets the stand-in send a batch after the test has performed its next
/// scroll or click. A slow screen cannot use up the rest of the stream.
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
        // Wait for the whole batch before measuring or scrolling again.
        app.wait_for_within(&format!("text:/^Line {}: /", self.lines), wait)
            .unwrap();
    }

    fn grows(&mut self, app: &mut Headless, more: f32, wait: Duration) {
        let from = items_height(app.screen());
        self.advance(app, 8, wait);
        let to = items_height(app.screen());
        assert!(to > from + more, "reply height went from {from} to {to}");
    }
}

#[test]
fn the_conversation_follows_its_end_only_while_the_reader_is_there() {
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
    let mut stream = Reply {
        steps: root.join("reply-steps"),
        next: 0,
        lines: 1,
    };
    for folder in [
        &home,
        &project,
        &bin,
        &project.join(".sandhill"),
        &stream.steps,
    ] {
        std::fs::create_dir_all(folder).unwrap();
    }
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
    let log = std::fs::File::create(root.join("daemon.log")).unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("PATH", search)
            .env("CODEX_HOME", home.join("codex"))
            .env("CLAUDE_CONFIG_DIR", home.join("claude"))
            .env_remove("OPENAI_API_KEY")
            .env_remove("ANTHROPIC_API_KEY")
            .env("FAKE_CODEX_REPLY_STEPS", &stream.steps)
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
        // The conversation passes under its bars and the message box, and
        // its end is the box's top; `agent_open_end` has them apart.
        std::env::set_var("SANDHILL_LIQUID", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();

    let mut app = Headless::start(support::app_config(1650.0, 962.0)).unwrap();
    let wait = Duration::from_secs(45);
    app.wait_for_within("id:welcome-sidebar", wait).unwrap();
    app.on_open_dialog(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", wait).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_within("id:agent-composer", wait).unwrap();

    app.type_text("id:agent-composer", "List human marker genes slowly")
        .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("id:agent-reply", wait).unwrap();

    // The conversation and the message box keep 20 points from the pane's
    // sides (Juanjose, 2026-12-15, Q1382; other panes keep 12): the box's
    // tray, its outer edge since KokonutUI's (2026-12-18, Q1468).
    let (pane, reply, message_box) = (
        bounds(&app, VIEW),
        bounds(&app, "id:agent-reply"),
        bounds(&app, "id:agent-box-tray"),
    );
    let right = |b: Bounds<Points>| b.origin.x.0 + b.size.width.0;
    assert_eq!(
        reply.origin.x.0 - pane.origin.x.0,
        20.0,
        "{reply:?} in {pane:?}"
    );
    assert_eq!(
        message_box.origin.x.0 - pane.origin.x.0,
        20.0,
        "{message_box:?}"
    );
    assert_eq!(right(pane) - right(message_box), 20.0, "{message_box:?}");
    // The title row's name lines up with the conversation's text (Q1385).
    let title = bounds(&app, "id:agent-title");
    assert_eq!(
        title.origin.x.0, reply.origin.x.0,
        "{title:?} over {reply:?}"
    );

    // A wheel turned up while the reply still fits moves nothing: the
    // conversation still follows its end once the reply outgrows it.
    let height = bounds(&app, VIEW).size.height.0;
    assert!(
        items_height(app.screen()) < height,
        "the reply outgrew the view before the wheel"
    );
    app.wheel(VIEW, point(px(0.0), px(-40.0))).unwrap();
    assert!(
        !app.screen().matches(LATEST).unwrap(),
        "Latest over a conversation that fits"
    );

    // At the end, the end stays in view while the reply grows past the
    // view's height.
    let view = app.screen().id(VIEW).unwrap();
    stream.advance(&mut app, 48, wait);
    assert!(items_height(app.screen()) > height + 600.0);
    for round in 0..3 {
        stream.grows(&mut app, 60.0, wait);
        app.wait_until(&format!("round {round}: the end in view"), wait, at_end)
            .unwrap_or_else(|err| panic!("{err}; {} below the end", below_end(&app)));
    }
    assert!(!app.screen().matches(LATEST).unwrap(), "Latest at the end");

    // Scrolled up, the conversation stays where the reader put it while
    // the reply grows, and Latest shows.
    app.scroll(VIEW, px(-300.0)).unwrap();
    let top = bounds(&app, ITEMS).origin.y.0;
    for round in 0..3 {
        stream.grows(&mut app, 90.0, wait);
        app.wait(Duration::from_millis(300)).unwrap();
        let now = bounds(&app, ITEMS).origin.y.0;
        assert!(
            (now - top).abs() < 0.5,
            "round {round}: the conversation moved from {top} to {now} while scrolled up"
        );
    }
    assert!(
        app.screen().matches(LATEST).unwrap(),
        "no Latest scrolled up"
    );
    assert_eq!(
        app.screen().id(VIEW).unwrap(),
        view,
        "the conversation's scroll view was made again"
    );

    // Latest goes to the end and follows it again.
    app.press(LATEST).unwrap();
    app.wait_until("Latest to reach the end", wait, at_end)
        .unwrap_or_else(|err| panic!("{err}; {} below the end", below_end(&app)));
    app.wait_for_gone(LATEST, wait).unwrap();
    for round in 0..2 {
        stream.grows(&mut app, 60.0, wait);
        app.wait_until(
            &format!("after Latest, round {round}: the end"),
            wait,
            at_end,
        )
        .unwrap_or_else(|err| panic!("{err}; {} below the end", below_end(&app)));
    }

    // The wheel turned up (a touchpad or a mouse): the same, the place
    // kept and Latest shown.
    app.wheel(VIEW, point(px(0.0), px(-200.0))).unwrap();
    app.wait_for_within(LATEST, wait).unwrap();
    let top = bounds(&app, ITEMS).origin.y.0;
    for round in 0..2 {
        stream.grows(&mut app, 90.0, wait);
        app.wait(Duration::from_millis(300)).unwrap();
        let now = bounds(&app, ITEMS).origin.y.0;
        assert!(
            (now - top).abs() < 0.5,
            "wheel, round {round}: the conversation moved from {top} to {now}"
        );
    }
    app.press(LATEST).unwrap();
    app.wait_until("Latest after the wheel: the end", wait, at_end)
        .unwrap_or_else(|err| panic!("{err}; {} below the end", below_end(&app)));
    app.wait_for_gone(LATEST, wait).unwrap();

    // Scrolled up a little, then back to the end by hand: following again.
    app.scroll(VIEW, px(-120.0)).unwrap();
    app.wait_for_within(LATEST, wait).unwrap();
    let top = bounds(&app, ITEMS).origin.y.0;
    stream.grows(&mut app, 60.0, wait);
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(
        (bounds(&app, ITEMS).origin.y.0 - top).abs() < 0.5,
        "a little scroll up was undone"
    );
    // Scroll down to the end by hand and follow the next batch.
    for _ in 0..20 {
        let left = below_end(&app);
        if left < 0.5 && !app.screen().matches(LATEST).unwrap() {
            break;
        }
        // At the end already: the view can't move, which is fine.
        let _ = app.scroll(VIEW, px(left.max(1.0)));
    }
    app.wait_for_gone(LATEST, wait).unwrap();
    stream.grows(&mut app, 60.0, wait);
    app.wait_until("scrolled back down: the end", wait, at_end)
        .unwrap_or_else(|err| panic!("{err}; {} below the end", below_end(&app)));

    // Scrolled up while the turn ends (its working row goes, the reply's
    // pieces become its whole text): the line the reader looks at stays.
    app.scroll(VIEW, px(-400.0)).unwrap();
    app.wait_for_within(LATEST, wait).unwrap();
    let view = bounds(&app, VIEW);
    let middle = view.origin.y.0 + view.size.height.0 / 2.0;
    let line_top = |app: &Headless, n| bounds(app, &format!("text:/^Line {n}: /")).origin.y.0;
    let mut lines = (1..=stream.lines).rev();
    let line = lines.find(|n| line_top(&app, *n) < middle).unwrap();
    let top = line_top(&app, line);
    stream.send(0);
    app.wait_for_within("label:Send", Duration::from_secs(90))
        .unwrap();
    app.wait(Duration::from_millis(500)).unwrap();
    let now = line_top(&app, line);
    assert!(
        (now - top).abs() < 0.5,
        "the turn's end moved line {line} from {top} to {now}"
    );

    // Scrolled up, the reader's own message goes back to the end and
    // follows it.
    assert!(
        app.screen().matches(LATEST).unwrap(),
        "no Latest after the turn"
    );
    app.type_text("id:agent-composer", "Say hello").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("text:Local agent reply.", wait)
        .unwrap();
    app.wait_until("the reader's message: the end", wait, at_end)
        .unwrap_or_else(|err| panic!("{err}; {} below the end", below_end(&app)));
    assert!(
        !app.screen().matches(LATEST).unwrap(),
        "Latest after sending"
    );

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
