//! Pictures in an agent's answers (`docs/decisions/agents.md`, Pictures in
//! answers; Juanjose, 2026-12-31): a file of the project shows, however the
//! agent writes its address, once that is written whole; one that can't be
//! had, or is outside the project, is its name. A file made or drawn again
//! later shows as it is now, and what the reader looks at stays where it is.
//! A conversation opened from History shows them too.
//!
//! Before, an answer looked for no file from the project's folder: a gap
//! stood where its picture belonged, without even the name, and a file of
//! this Mac outside the project was shown.
//!
//! Against a fresh home, an isolated daemon and a Codex stand-in that writes
//! the answer piece by piece; it never contacts a provider. The project is
//! open through a link, as `/tmp` is one: the agent knows its folder by the
//! other name.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::time::Duration;

use nsh_core::geometry::{Bounds, Points, point, px, size};
use nsh_core::{Command, MountBatch, MountItem, ViewKind};
use nsh_testing::{Headless, Screen};

use crate::{common, support};

/// The conversation's scroll view and the column it scrolls.
const VIEW: &str = "id:agent-transcript";
const ITEMS: &str = "id:agent-transcript-items";
const LATEST: &str = "id:agent-latest";
const ASKED: &str = "Describe the figures";
const WAIT: Duration = Duration::from_secs(45);

/// Writes a picture, told from the others by its size.
fn draw(path: &Path, (width, height): (u32, u32)) {
    let picture = resvg::tiny_skia::Pixmap::new(width, height).unwrap();
    // In one go, as a plot is saved: never half of it.
    let whole = path.with_extension("part");
    std::fs::write(&whole, picture.encode_png().unwrap()).unwrap();
    std::fs::rename(whole, path).unwrap();
}

/// Whether a picture of this size has its place in the window.
fn shows(s: &Screen, (width, height): (u32, u32)) -> bool {
    let own = size(px(width as f32), px(height as f32));
    let mut nodes = s.layout_nodes().into_iter();
    nodes.any(|n| n.kind == ViewKind::Image && n.bounds.size == own)
}

fn wait_for_picture(app: &mut Headless, what: &str, own: (u32, u32)) {
    // The files are looked at once a second: the window may be idle until then.
    support::wait_outside_on(app, what, WAIT, |s| shows(s, own));
}

fn bounds(s: &Screen, selector: &str) -> Bounds<Points> {
    let layout = s.layout(selector).unwrap();
    layout.unwrap_or_else(|| panic!("no {selector}")).bounds
}

/// How far the column's end is below the top of the pane's foot, the message
/// box, which floats over the view on Liquid Glass: 0 at the end.
fn below_end(s: &Screen) -> f32 {
    let (foot, items) = (bounds(s, "id:agent-foot"), bounds(s, ITEMS));
    (items.origin.y.0 + items.size.height.0) - foot.origin.y.0
}

/// The reader scrolls `up` points from the end, and reads there: the line in
/// the middle, and where it is.
fn read_back(app: &mut Headless, up: f32) -> (u32, f32) {
    app.wait_until("the end in view", WAIT, |s| below_end(s).abs() < 1.0)
        .unwrap();
    app.wheel(VIEW, point(px(0.0), px(-up))).unwrap();
    app.wait_for_within(LATEST, WAIT).unwrap();
    app.wait(Duration::from_millis(500)).unwrap();
    let view = bounds(app.screen(), VIEW);
    let middle = view.origin.y.0 + view.size.height.0 / 2.0;
    let mut lines = (1..=60).map(|line| (line, line_top(app.screen(), line)));
    let read = lines.find(|(_, at)| *at > middle);
    read.unwrap_or_else(|| panic!("no line under {middle}"))
}

/// Draws the picture `file` again, `own` large, or for the first time, and
/// waits until it shows: the line the reader reads stays where it is, but for
/// a pixel of rounding, and so does Latest.
fn draw_above(app: &mut Headless, file: &Path, own: (u32, u32), (line, read): (u32, f32)) {
    draw(file, own);
    wait_for_picture(app, "a picture above", own);
    app.wait(Duration::from_millis(300)).unwrap();
    let now = line_top(app.screen(), line);
    assert!((now - read).abs() <= 1.0, "{own:?}: {read} to {now}");
    assert!(app.screen().matches(LATEST).unwrap(), "{own:?}: no Latest");
}

fn line_top(s: &Screen, line: u32) -> f32 {
    let line = format!("text:/Line {line} of the answer/");
    bounds(s, &line).origin.y.0
}

/// How often the picture `WEB` was asked for.
static ASKS: AtomicUsize = AtomicUsize::new(0);
const WEB: &str = "https://figures.invalid/x.png";

fn count_asks(batch: &MountBatch) {
    let of_web = |item: &&MountItem| matches!(item, MountItem::Command { command: Command::ImageInfo { uri, .. }, .. } if uri == WEB);
    ASKS.fetch_add(batch.items.iter().filter(of_web).count(), SeqCst);
}

/// Lets the stand-in write on.
struct Answer {
    steps: PathBuf,
    next: usize,
}

impl Answer {
    fn write(&mut self, piece: &str) {
        let draft = self.steps.join("next");
        std::fs::write(&draft, piece).unwrap();
        std::fs::rename(draft, self.steps.join(self.next.to_string())).unwrap();
        self.next += 1;
    }
}

#[test]
fn an_answer_shows_the_projects_pictures_and_the_names_of_the_others() {
    let (Some(exe), Some(python)) = (support::sandhilld(), common::python()) else {
        return;
    };
    let temp = common::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let home = root.join("home");
    let folder = root.join("data/project");
    let project = root.join("project");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let bin = root.join("bin");
    let mut answer = Answer {
        steps: root.join("reply-steps"),
        next: 0,
    };
    let figures = folder.join("figures");
    for folder in [
        &home,
        &bin,
        &folder.join(".sandhill"),
        &figures,
        &answer.steps,
    ] {
        std::fs::create_dir_all(folder).unwrap();
    }
    std::os::unix::fs::symlink(&folder, &project).unwrap();
    support::fake_codex(&bin.join("codex"), &python);
    let search = std::env::join_paths([bin.clone()].into_iter().chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
    .unwrap();
    std::fs::write(
        folder.join(".sandhill/project.toml"),
        "[kernels]\npython = \"python3\"\n",
    )
    .unwrap();
    // What each address leads to, and its size.
    let forms = [
        ("![Two](./figures/two.png)", "two.png", (42, 30)),
        ("![Three](<figures/three 3.png>)", "three 3.png", (43, 30)),
        ("![Four](figures/four%204.png)", "four 4.png", (44, 30)),
        ("![Five](figures/five 5.png)", "five 5.png", (45, 30)),
        ("![Six](figures/图六.png)", "图六.png", (46, 30)),
        ("![Seven](figures/图 七.png)", "图 七.png", (47, 30)),
        ("![Eight](figures/eight(8).png)", "eight(8).png", (48, 30)),
        ("![Nine](FOLDER/figures/nine.png)", "nine.png", (49, 30)),
        ("![Ten](file://FOLDER/figures/ten.png)", "ten.png", (50, 30)),
        (
            "<img src=\"figures/wide.png\" width=\"51\" alt=\"Eleven\">",
            "wide.png",
            (102, 60),
        ),
    ];
    for (_, file, own) in forms {
        draw(&figures.join(file), own);
    }
    draw(&figures.join("groups.png.png"), (41, 30));
    // What half of an address leads to.
    let half = (61, 30);
    draw(&figures.join("groups.png"), half);
    draw(&figures.join("twelve.png"), half);
    draw(&figures.join("twelve.png.png"), (52, 30));
    let outside = (62, 30);
    draw(&root.join("outside.png"), outside);
    draw(&home.join("outside.png"), outside);

    let log = std::fs::File::create(root.join("daemon.log")).unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("PATH", search)
            .env("CODEX_HOME", home.join("codex"))
            .env("CLAUDE_CONFIG_DIR", home.join("claude"))
            .env_remove("OPENAI_API_KEY")
            .env_remove("ANTHROPIC_API_KEY")
            .env("FAKE_CODEX_REPLY_STEPS", &answer.steps)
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
    support::open_project(&mut app, &project, WAIT);
    support::trust_project(&mut app, WAIT);
    app.set_viewport(size(px(1650.0), px(962.0))).unwrap();
    // What holds a picture's place until its copy is here isn't the picture.
    app.fail_images("data:image/gif*").unwrap();
    app.wait_for_within("id:agent-composer", WAIT).unwrap();
    app.type_text("id:agent-composer", ASKED).unwrap();
    app.press_key("enter").unwrap();

    // Between the agent's steps too, and it stays as the next step comes.
    let first = (40, 30);
    draw(&figures.join("first.png"), first);
    answer.write("Said: Look first:\n\n![First](figures/first.png)");
    answer.write("Read: samples.csv");
    wait_for_picture(&mut app, "a picture between steps", first);
    answer.write("Read: counts.csv");
    let steps = "id:agent-steps >> text:Read samples.csv and counts.csv";
    app.wait_for_within(steps, WAIT).unwrap();
    assert!(shows(app.screen(), first), "it went as the next step came");

    // Half of an address shows nothing and asks for nothing, not even for the
    // file that half of it names; the whole one shows its picture while the
    // answer goes on.
    answer.write("The cells fall into groups:\n\n![Groups](figures/groups.png");
    app.wait_for_within("text:The cells fall into groups:", WAIT)
        .unwrap();
    app.wait(Duration::from_millis(500)).unwrap();
    assert!(!shows(app.screen(), half), "half an address was fetched");
    let texts = app.screen().texts().join("\n");
    assert!(!texts.contains("figures/"), "half an address shows");
    answer.write(".png) and what they are.\n\n");
    app.wait_for_within("text:/and what they are/", WAIT)
        .unwrap();
    wait_for_picture(&mut app, "the first picture, as it is written", (41, 30));

    // Every way an agent writes an address.
    let folder = folder.display().to_string();
    for (address, file, own) in forms {
        answer.write(&format!(
            "- {} and words after it\n",
            address.replace("FOLDER", &folder)
        ));
        let shown = if file == "wide.png" { (51, 30) } else { own };
        wait_for_picture(&mut app, address, shown);
    }
    answer.write("\n![Twelve][twelve] by reference.\n\n[twelve]: figures/twelve.png");
    app.wait(Duration::from_millis(500)).unwrap();
    assert!(!shows(app.screen(), half), "half a reference was fetched");
    answer.write(".png\n\n");
    wait_for_picture(&mut app, "a picture by reference", (52, 30));

    // What can't be had is its name, among words too; code stays code.
    let outside_too = root.join("outside.png").display().to_string();
    for (address, name) in [
        ("![Gone](figures/gone.png)", "Gone"),
        ("![](figures/unnamed.png)", "unnamed.png"),
        (&format!("![Outside]({outside_too})"), "Outside"),
        (
            &format!("![A file]({outside_too})").replace("](", "](file://"),
            "A file",
        ),
        ("![Above](../outside.png)", "Above"),
        ("![Home](~/outside.png)", "Home"),
        ("![Table](data/counts.csv)", "Table"),
    ] {
        answer.write(&format!("See {address} here.\n\n"));
        app.wait_for_within(&format!("text:/See {name} here/"), WAIT)
            .unwrap_or_else(|err| panic!("{address}: {err}"));
    }
    // One of the web too, though it is told only once and its words go on.
    // It is asked for again with its words, as it was before 2026-12-31, and
    // not as the project's picture beside it comes.
    app.fail_images("https://figures.invalid/*").unwrap();
    app.observe(|_, batch| count_asks(batch));
    answer.write(&format!(
        "See ![Web]({WEB}) beside ![Later](figures/later.png) here"
    ));
    app.wait_for_within("text:Web", WAIT).unwrap();
    app.wait_for_within("text:/beside Later here/", WAIT)
        .unwrap();
    let asked = ASKS.load(SeqCst);
    answer.write(" and after it.\n\n");
    app.wait_for_within("text:/here and after it/", WAIT)
        .unwrap();
    assert!(app.screen().matches("text:Web").unwrap(), "its name went");
    let again = ASKS.load(SeqCst);
    assert!(again > asked, "not asked for again with its words");
    draw(&figures.join("later.png"), (54, 30));
    wait_for_picture(&mut app, "made later, beside the web's", (54, 30));
    assert!(app.screen().matches("text:Web").unwrap(), "its name went");
    assert_eq!(ASKS.load(SeqCst), again, "the web was asked once more");
    answer.write("Write `![Two](figures/two.png)` for it.\n\n");
    app.wait_for_within("text:/!.Two..figures.two.png. for it/", WAIT)
        .unwrap();
    assert!(!shows(app.screen(), half), "half an address was fetched");
    assert!(!shows(app.screen(), outside), "a file outside was shown");

    // Text enough to scroll. The reader reads back while the agent writes:
    // a picture drawn again, in other sizes, one that wasn't made yet when the
    // answer named it, and one between the steps show, and the line read stays
    // where it is.
    for n in 1..=60 {
        answer.write(&format!("Line {n} of the answer.\n\n"));
    }
    app.wait_for_within("text:/Line 60 of the answer/", WAIT)
        .unwrap();
    let read = read_back(&mut app, 400.0);
    for (n, (file, own)) in [
        ("groups.png.png", (41, 230)),
        ("gone.png", (53, 130)),
        ("first.png", (40, 130)),
        ("groups.png.png", (41, 80)),
    ]
    .into_iter()
    .enumerate()
    {
        answer.write(&format!("Line {} of the answer.\n\n", 61 + n));
        draw_above(&mut app, &figures.join(file), own, read);
    }
    // The turn ends: all as it was, but for its steps, which fold.
    answer.write("");
    app.wait_for_within("label:Send", Duration::from_secs(90))
        .unwrap();
    app.wait_for_gone("id:agent-steps", WAIT).unwrap();
    let (line, at) = read;
    let now = line_top(app.screen(), line);
    assert!((now - at).abs() <= 1.0, "the turn's end: {at} to {now}");
    for (_, _, own) in &forms[..9] {
        assert!(shows(app.screen(), *own), "{own:?} went with the turn");
    }

    // At the end, the end stays in view.
    let at_the_end = |app: &mut Headless, what: &str| {
        app.wait_until(what, WAIT, |s| below_end(s).abs() < 1.0)
            .unwrap_or_else(|err| panic!("{err}: {} below", below_end(app.screen())));
        assert!(!app.screen().matches(LATEST).unwrap(), "{what}: Latest");
    };
    app.press(LATEST).unwrap();
    app.wait_for_gone(LATEST, WAIT).unwrap();
    at_the_end(&mut app, "the end after Latest");
    draw(&figures.join("groups.png.png"), (41, 180));
    wait_for_picture(&mut app, "drawn again at the end", (41, 180));
    at_the_end(&mut app, "the end after a picture");
    // Two lines short of it the reader stays there, and Latest too: the end
    // doesn't take them along.
    let read = read_back(&mut app, 50.0);
    for own in [(41, 120), (41, 220)] {
        draw_above(&mut app, &figures.join("groups.png.png"), own, read);
    }

    // Another conversation, then this one again from History.
    app.press("id:agent-new").unwrap();
    app.wait_for_within("id:agent-composer", WAIT).unwrap();
    app.type_text("id:agent-composer", "Say hello").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("text:Local agent reply.", WAIT)
        .unwrap();
    assert!(!shows(app.screen(), (41, 220)), "the other conversation");
    app.press("id:agent-history").unwrap();
    let row = format!("id:agent-history-item >> text:{ASKED}");
    app.wait_for_within(&row, WAIT).unwrap();
    app.press(&row).unwrap();
    wait_for_picture(&mut app, "opened from History", (41, 220));
    wait_for_picture(&mut app, "opened from History", (53, 130));
    app.wait_for_within("text:/See Outside here/", WAIT)
        .unwrap();
    app.wait_until("its end", WAIT, |s| below_end(s).abs() < 1.0)
        .unwrap();
    assert!(!shows(app.screen(), outside), "a file outside was shown");

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
