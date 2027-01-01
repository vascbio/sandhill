//! A web page in the Viewer in Dark (Juanjose, 2026-12-21, "Do it"), on
//! nsh's headless driver with a home and a daemon of the test's own: a
//! page that sets no background and one that sets its own, each opened
//! from the file tree.
//!
//! - In Dark the page has white under it, a browser's canvas: one that
//!   sets no background reads (its black text disappeared on the dark
//!   column).
//! - The page with its own background has the same white under it, which
//!   that background paints over, so it shows as it did. WebKit paints the
//!   page and the headless driver runs no WebKit: what the page draws over
//!   the white is in the before and after pictures
//!   (`docs/design/ui/viewer-white-page/`), not here.
//! - Switched to Light, nothing is under the page: the column shows
//!   through, as before; switched back to Dark, white again.
//!
//! And Reload (Juanjose, 2026-12-31, W64), on the same pages. WebKit is told
//! to read the page again in the view it is in, which reads the files it
//! names too and keeps the reader's place. What WebKit then does was seen in
//! real windows; what it is told, and when, is here ([`reloads`]).
//!
//! Skips (with a message) when sandhilld isn't built.

use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nsh_core::element::codes::WEBVIEW_TERMINATED;
use nsh_core::platform::ColorScheme;
use nsh_core::{
    Command, EventKind, EventPayload, MountItem, NativeProps, NodeId, PayloadValue, WebSource,
};
use nsh_testing::Headless;

use crate::{common, support};

/// Sets the appearance the headless driver draws in, as the Mac's own
/// setting does (it draws Light otherwise, whatever Sandhill asks).
fn appearance(app: &mut Headless, scheme: ColorScheme) {
    let step = if scheme == ColorScheme::Dark {
        "setColorScheme(dark)"
    } else {
        "setColorScheme(light)"
    };
    app.set_environment(step, |env| env.color_scheme = scheme)
        .unwrap();
}

/// What is under the Viewer's page, `0xRRGGBBAA`, once its view shows.
fn backing(app: &mut Headless, wait: Duration) -> Option<u32> {
    app.wait_for_within("id:viewer-page", wait).unwrap();
    app.screen()
        .view_style("id:viewer-page")
        .unwrap()
        .expect("the Viewer's page")
        .background_color
}

#[test]
fn a_viewer_page_has_white_under_it_in_dark_only() {
    let Some(exe) = support::sandhilld() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let home = root.join("home");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let project = root.join("airway");
    for folder in [&home, &project] {
        std::fs::create_dir_all(folder).unwrap();
    }
    std::fs::write(
        project.join("plain.html"),
        "<!doctype html><meta charset=\"utf-8\"><title>samples</title>\
         <h3>GSE52778: airway smooth muscle, dexamethasone</h3>\
         <table><tr><th>Run</th><th>Treatment</th></tr>\
         <tr><td>SRR1039508</td><td>untreated</td></tr>\
         <tr><td>SRR1039509</td><td>dexamethasone</td></tr></table>",
    )
    .unwrap();
    std::fs::write(
        project.join("styled.html"),
        "<!doctype html><meta charset=\"utf-8\"><title>genes</title>\
         <style>body{background:#14213d;color:#e5e5e5}</style>\
         <h3>GSE52778: changed genes</h3><p>DUSP1 2.94</p>",
    )
    .unwrap();
    support::settings_already_asked(&home, &project);
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .envs(common::daemon_env(dir.path(), false))
            .stdin(Stdio::null())
            .stderr(Stdio::null()),
        &socket,
    );
    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&dir, &exe, &state, false);
        std::env::set_var("SANDHILL_GLASS", "0");
        std::env::set_var("SANDHILL_APPEARANCE", "dark");
    }
    sandhill::init().unwrap();

    let mut app = Headless::start(support::app_config(1650.0, 962.0)).unwrap();
    let addresses = Addresses::default();
    let told = addresses.clone();
    app.observe(move |_, batch| {
        for item in &batch.items {
            if let MountItem::NativeProps {
                id,
                props: NativeProps::WebView(web),
            } = item
                && let WebSource::Uri(address) = &web.source
            {
                told.lock().unwrap().insert(*id, address.to_string());
            }
        }
    });
    let wait = Duration::from_secs(60);
    support::open_project(&mut app, &project, wait);
    support::trust_project(&mut app, wait);
    appearance(&mut app, ColorScheme::Dark);
    app.press("id:tab-files").unwrap();

    // A page with no background: white under it.
    app.wait_for_within("text:plain.html", wait).unwrap();
    app.press("text:plain.html").unwrap();
    app.wait_for_within("text:1 of 1", wait).unwrap();
    assert_eq!(
        backing(&mut app, wait),
        Some(0xFFFFFFFF),
        "plain.html in Dark"
    );

    // A page with its own background: the same white, painted over.
    app.press("text:styled.html").unwrap();
    app.wait_for_within("text:2 of 2", wait).unwrap();
    assert_eq!(
        backing(&mut app, wait),
        Some(0xFFFFFFFF),
        "styled.html in Dark"
    );

    // Light: nothing under either; the column shows through.
    appearance(&mut app, ColorScheme::Light);
    until(&mut app, "the page clear in Light", wait, |c| {
        c.is_none_or(|c| c & 0xFF == 0)
    });
    app.press("id:viewer-back").unwrap();
    app.wait_for_within("text:1 of 2", wait).unwrap();
    let light = backing(&mut app, wait);
    assert!(
        light.is_none_or(|c| c & 0xFF == 0),
        "plain.html in Light: {light:08X?}"
    );

    // Dark again: white again.
    appearance(&mut app, ColorScheme::Dark);
    until(&mut app, "the page white in Dark again", wait, |c| {
        c == Some(0xFFFFFFFF)
    });

    reloads(&mut app, &addresses, &project, serve.id() as i32);

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}

/// Waits until what is under the Viewer's page, as the screen shows it,
/// is as `done` wants, `wait` at most.
fn until(app: &mut Headless, what: &str, wait: Duration, done: impl Fn(Option<u32>) -> bool) {
    let start = std::time::Instant::now();
    loop {
        let now = app
            .screen()
            .view_style("id:viewer-page")
            .ok()
            .flatten()
            .and_then(|s| s.background_color);
        if done(now) {
            return;
        }
        assert!(start.elapsed() < wait, "{what}: {now:08X?}");
        app.wait(Duration::from_millis(100)).unwrap();
    }
}

/// The address each web view was last given.
type Addresses = Arc<Mutex<HashMap<NodeId, String>>>;

/// The Viewer's page, told what WebKit tells it.
struct Page<'a> {
    app: &'a mut Headless,
    view: NodeId,
    address: String,
}

impl Page<'_> {
    fn tell(&mut self, event: EventKind, said: EventPayload) {
        let control = self.app.engine().control();
        control.dispatch_event(self.view, event, said);
        self.app.wait(Duration::from_millis(50)).unwrap();
    }

    /// The page at `address` has loaded.
    fn loaded(&mut self, address: &str) {
        let now = vec![("url", PayloadValue::Str(address.into()))];
        self.tell(EventKind::Load, EventPayload::Map(now));
    }

    fn press_reload(&mut self) {
        self.app.clear_commands();
        self.app.press("id:viewer-reload").unwrap();
    }

    /// What WebKit was told since the last press on Reload, once it was told
    /// something.
    fn told(&mut self, what: &str) -> Vec<Command> {
        let end = Instant::now() + LONG;
        loop {
            let sent = self.sent();
            if !sent.is_empty() {
                return sent;
            }
            assert!(Instant::now() < end, "{what}: nothing was read again");
            self.app.wait(Duration::from_millis(50)).unwrap();
        }
    }

    fn sent(&self) -> Vec<Command> {
        let to_page = |(view, command): &(NodeId, Command)| {
            let reads = matches!(command, Command::Reload | Command::Load(_));
            (*view == self.view && reads).then(|| command.clone())
        };
        self.app
            .screen()
            .commands()
            .iter()
            .filter_map(to_page)
            .collect()
    }

    /// The line over the page says `words`, or is gone.
    fn says(&mut self, words: Option<&str>, what: &str) {
        let end = Instant::now() + LONG;
        loop {
            let screen = self.app.screen();
            let done = match words {
                Some(words) => screen.matches(&format!("id:viewer-said >> text:{words}")),
                None => screen.matches("id:viewer-said").map(|there| !there),
            };
            if done.unwrap() {
                return;
            }
            let texts = screen.texts();
            assert!(Instant::now() < end, "{what}: not {words:?} in {texts:?}");
            self.app.wait(Duration::from_millis(50)).unwrap();
        }
    }

    /// The page is in the view it was in: it was not made anew.
    fn stays(&self, what: &str) {
        let now = self.app.screen().id("id:viewer-page");
        assert_eq!(now, Ok(self.view), "{what}: the page was made anew");
    }
}

const LONG: Duration = Duration::from_secs(60);

/// Reload, with `plain.html` in front and `styled.html` after it. `daemon`
/// is held still to have an answer on its way while another page is shown.
fn reloads(app: &mut Headless, addresses: &Addresses, project: &Path, daemon: i32) {
    let view = app.screen().id("id:viewer-page").unwrap();
    let address = addresses.lock().unwrap()[&view].clone();
    assert!(address.ends_with("/plain.html"), "{address}");
    let (plain, other) = (
        project.join("plain.html"),
        address.replace("plain.html", "styled.html"),
    );
    let html = std::fs::read(&plain).unwrap();
    let mut page = Page {
        app,
        view,
        address: address.clone(),
    };
    let reload = vec![Command::Reload];

    // WebKit reloads nothing where no page has loaded yet.
    page.press_reload();
    let told = page.told("a page that never loaded");
    assert!(
        matches!(&told[..], [Command::Load(load)] if load.src == page.address),
        "a page that never loaded: {told:?}"
    );
    page.loaded(&address);

    page.press_reload();
    assert_eq!(page.told("a loaded page"), reload);
    page.loaded(&address);
    page.stays("Reload");

    // A place in the page is still the page.
    page.loaded(&format!("{address}#runs"));
    page.press_reload();
    page.app.press("id:viewer-reload").unwrap();
    page.app.press("id:viewer-reload").unwrap();
    let told = page.told("pressed three times");
    assert!(told.iter().all(|c| *c == Command::Reload), "{told:?}");
    page.loaded(&address);
    page.says(None, "a page that could be read");

    // The file is gone: the page stays, and a line says why.
    std::fs::remove_file(&plain).unwrap();
    page.press_reload();
    page.says(Some(GONE), "the file is gone");
    page.app.press("id:viewer-reload").unwrap();
    page.app.wait(Duration::from_millis(500)).unwrap();
    assert_eq!(
        page.sent(),
        [],
        "the page was given up for a file that is gone"
    );
    page.stays("the file is gone");
    // Written again, it is read again, and the line goes as it has loaded.
    std::fs::write(&plain, &html).unwrap();
    page.press_reload();
    assert_eq!(page.told("the file is back"), reload);
    page.loaded(&address);
    page.says(None, "the file is back");

    // Written once more just as it was read: it may show half of it.
    let written_again = |page: &mut Page, more: &str| {
        page.press_reload();
        page.told("before the file is written again");
        page.loaded(&address);
        std::fs::write(&plain, [&html[..], more.as_bytes()].concat()).unwrap();
        page.says(Some(WRITTEN), "written again meanwhile");
    };
    written_again(&mut page, "<p>FKBP5 3.1</p>");
    page.press_reload();
    page.told("the whole file");
    page.loaded(&address);
    page.says(None, "the whole file");

    // A link was followed: what was said of the file goes, and that page is
    // read again, whatever became of the file.
    written_again(&mut page, "<p>FKBP5 3.1, DUSP1 2.9</p>");
    page.loaded(&other);
    page.says(None, "behind a link");
    std::fs::remove_file(&plain).unwrap();
    page.press_reload();
    assert_eq!(page.told("a page behind a link"), reload);
    page.loaded(&address);
    std::fs::write(&plain, &html).unwrap();

    // What WebKit could not do is said when Reload was pressed, not for a
    // link that leads nowhere.
    let failed = || EventPayload::Error {
        message: "The server is away.".into(),
    };
    page.tell(EventKind::Error, failed());
    page.app.wait(Duration::from_millis(300)).unwrap();
    page.says(None, "a link that leads nowhere");
    page.press_reload();
    page.told("before the error");
    page.tell(EventKind::Error, failed());
    page.says(
        Some("The page could not be loaded again: The server is away."),
        "an error",
    );
    page.press_reload();
    assert_eq!(page.told("after an error"), reload);
    page.loaded(&address);
    page.says(None, "after an error");

    // WebKit's process for the page ended (a very large page).
    let ended = vec![
        ("message", PayloadValue::Str("it ended".into())),
        ("code", PayloadValue::Str(WEBVIEW_TERMINATED.into())),
    ];
    page.tell(EventKind::Error, EventPayload::Map(ended));
    page.says(Some(ENDED), "the page's process ended");
    page.press_reload();
    assert_eq!(page.told("after its process ended"), reload);
    page.loaded(&address);
    page.says(None, "after its process ended");

    // Another page is shown before the answer: it is left alone.
    // SAFETY: plain signals to this test's own daemon.
    unsafe { libc::kill(daemon, libc::SIGSTOP) };
    page.press_reload();
    page.app.press("id:viewer-next").unwrap();
    page.app.wait_for_within("text:2 of 2", LONG).unwrap();
    unsafe { libc::kill(daemon, libc::SIGCONT) };
    page.app.wait(Duration::from_millis(800)).unwrap();
    let sent = page.app.screen().commands();
    let reads = |(_, c): &&(NodeId, Command)| matches!(c, Command::Reload | Command::Load(_));
    assert_eq!(sent.iter().find(reads), None, "another page was reloaded");

    // A page that could not be shown is asked for again.
    let late = project.join("late.html");
    std::fs::write(&late, &html).unwrap();
    page.app.wait_for_within("text:late.html", LONG).unwrap();
    unsafe { libc::kill(daemon, libc::SIGSTOP) };
    page.app.press("text:late.html").unwrap();
    page.app.wait_for_within("text:3 of 3", LONG).unwrap();
    std::fs::remove_file(&late).unwrap();
    unsafe { libc::kill(daemon, libc::SIGCONT) };
    page.app
        .wait_for_within("text:/^The page could not be shown: /", LONG)
        .unwrap();
    std::fs::write(&late, &html).unwrap();
    page.app.press("id:viewer-reload").unwrap();
    page.app.wait_for_within("id:viewer-page", LONG).unwrap();
}

const GONE: &str = "The page's file isn't there any more, so the page stays as it was.";
const WRITTEN: &str =
    "The page's file changed again just after it was loaded. Reload shows it as it is now.";
const ENDED: &str = "The page stopped. Reload loads it again.";
