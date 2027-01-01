//! Web pages and HTML widgets under a Quarto page's chunks
//! (`docs/design/done/quarto-page-plan.md`, phase 4), with a real Python kernel,
//! a home and a daemon of the test's own. The test Python has no plotly,
//! altair or pandas: chunks send what those send, by hand. The headless
//! driver runs no WebKit, so the check aid says when a page has loaded, and
//! what is told here is that a page's view stays
//! the same one: a web view keeps what the reader did in it as long as it
//! is there (the real windows are in the plan).
//!
//! - A page starts once it is on screen, not before.
//! - It is the same view through typing, a chunk typed above it by hand,
//!   another chunk's run, a save, scrolling away and back, a folded result
//!   and a folded heading, and hidden while out of view.
//! - Six are alive at most; one the reader pressed in stays when others
//!   are let go, and one let go starts again when it is back on screen.
//! - Scrolling past pages starts none, and one still being read as the
//!   reader goes on waits for them.
//! - A chunk run again has a new page.
//!
//! In a folder that isn't trusted there is no page:
//! `quarto_web_restricted.rs`. Skips without `sandhilld` or a Python with
//! ipykernel (`SANDHILL_TEST_PYTHON`, else `tests/.venv`).

use std::collections::HashMap;
use std::fs;
use std::time::{Duration, Instant};

use nsh_core::geometry::px;
use nsh_core::{Command, EventKind, EventPayload, NodeId, PayloadValue};
use nsh_testing::{LayoutNode, TouchAction, TouchPointer};

use crate::{common, support};

use support::document::check;
use support::left::{GENES, LONG, Screen, start};
use support::web::kept;

const PAGE: &str = "id:quarto-page";
const RUN: Duration = Duration::from_secs(120);
/// A page that has loaded and is this long in view is kept when it is left
/// (`live::SETTLE`).
const SETTLED: Duration = Duration::from_millis(1300);

/// What a chunk sends: an HTML page, a plotly figure as data, a page as
/// altair's, and a pandas Styler's table, in turn.
fn sends(n: usize, gene: &str) -> String {
    let bundle = match n % 4 {
        0 => format!(
            "{{'text/html': '<html><head><title>{gene}</title></head><body><script>1</script></body></html>'}}"
        ),
        1 => format!(
            "{{'application/vnd.plotly.v1+json': {{'data': [{{'y': [3, 8]}}], 'layout': {{'title': '{gene}'}}}}}}"
        ),
        2 => format!(
            "{{'text/html': '<div id=\"altair-viz-{gene}\"></div><script>1</script>', 'text/plain': 'alt.Chart(...)'}}"
        ),
        _ => format!(
            "{{'text/html': '<style type=\"text/css\">#T_1 td {{color: red}}</style><table id=\"T_1\"><tr><td>{gene}</td></tr></table>', 'text/plain': '<pandas.io.formats.style.Styler>'}}"
        ),
    };
    format!("from IPython.display import display\ndisplay({bundle}, raw=True)")
}

/// A section for each gene: a chunk whose result is a page, and text.
/// TP53's has no label, so its id changes as chunks come above it.
fn document() -> String {
    let mut text = String::from("---\ntitle: \"Pages\"\njupyter: python3\n---\n\nFirst line.\n\n");
    text.push_str("```{python}\n#| label: plain\nprint('counts', 3 + 8)\n```\n\n");
    for (n, gene) in GENES.iter().enumerate() {
        let label = match n {
            0 => String::new(),
            _ => format!("#| label: {gene}\n"),
        };
        let code = sends(n, gene);
        text += &format!("## {gene}\n\n```{{python}}\n{label}{code}\n```\n\n");
        text += &format!("Words about {gene}.\n\n").repeat(8);
    }
    text
}

struct Pages {
    s: Screen,
}

/// The blocks of `gene`'s chunk are named by the id the chunk had when they
/// were made: TP53's is the second chunk at first.
fn named(gene: &str) -> &str {
    if gene == "TP53" { "chunk-2" } else { gene }
}

/// The page under `gene`'s chunk, on screen.
fn page_of(gene: &str) -> String {
    format!("id:result-{}-0 >> id:page", named(gene))
}

impl Pages {
    fn until(&mut self, what: &str, done: impl Fn(&Screen) -> bool) {
        let end = Instant::now() + LONG;
        while !done(&self.s) {
            let texts = self.s.app.screen().texts();
            assert!(Instant::now() < end, "{what}: {texts:?}");
            self.s.app.wait(Duration::from_millis(50)).unwrap();
        }
    }

    /// The view of `gene`'s page, once it is on screen.
    fn view(&mut self, gene: &str) -> NodeId {
        self.s.wait_for(&page_of(gene));
        self.s.app.screen().id(&page_of(gene)).unwrap()
    }

    /// The page `id` says what WebKit does when it goes to `address`.
    fn goes(&mut self, id: NodeId, event: EventKind, address: &str) {
        let said = vec![("url", PayloadValue::Str(address.into()))];
        let control = self.s.app.engine().control();
        control.dispatch_event(id, event, EventPayload::Map(said));
        self.s.app.wait(Duration::from_millis(300)).unwrap();
    }

    /// The pages on screen have loaded, and stay there until they are kept.
    fn settle(&mut self) {
        let end = Instant::now() + LONG;
        loop {
            self.s.say("pages-loaded");
            let asked = "pages-settle";
            let left = check(&self.s.checks, &mut self.s.sent, asked, "pages-settle: ");
            if left.contains("pages-settle: 0 left") {
                return;
            }
            assert!(Instant::now() < end, "{left}");
            self.s.app.wait(Duration::from_millis(100)).unwrap();
        }
    }

    /// Every page there is, with the result it is in, and whether it is
    /// hidden.
    fn pages(&self) -> Vec<(String, NodeId, bool)> {
        let nodes = self.s.app.screen().layout_nodes();
        let by_id: HashMap<NodeId, _> = nodes.iter().map(|n| (n.id, n)).collect();
        let result = |mut id: NodeId| loop {
            let node = by_id.get(&id)?;
            match node.test_id.as_deref() {
                Some(name) if name.starts_with("result-") => return Some(name.to_string()),
                _ => id = node.parent,
            }
        };
        let page = |n: &&LayoutNode| n.test_id.as_deref() == Some("page");
        nodes
            .iter()
            .filter(page)
            .filter_map(|n| Some((result(n.id)?, n.id, n.hidden)))
            .collect()
    }

    /// `gene`'s page, out of view or not: its view, and whether it is
    /// hidden.
    fn page(&self, gene: &str) -> Option<(NodeId, bool)> {
        let result = format!("result-{}-0", named(gene));
        let page = self.pages().into_iter().find(|p| p.0 == result)?;
        Some((page.1, page.2))
    }

    /// `gene`'s heading near the top of the page, or as near as the text
    /// goes, with its web page on screen under it.
    fn show(&mut self, gene: &str) {
        let title = format!("## {gene}");
        let line = self.s.doc().text.lines().position(|l| l == title).unwrap();
        // The caret there brings it into view.
        self.s.say(&format!("caret 0 {line} 0"));
        let heading = format!("{PAGE} >> text:/^{title}$/");
        self.s.wait_for(&heading);
        self.s.app.wait(Duration::from_millis(60)).unwrap();
        let [y, _] = self.s.at(&heading).unwrap();
        let _ = self.s.app.scroll(PAGE, px(y - 160.0));
        self.s.app.wait(Duration::from_millis(60)).unwrap();
        let [y, _] = self.s.at(&heading).unwrap();
        assert!((100.0..600.0).contains(&y), "{gene} is at {y}");
    }
}

#[test]
fn a_page_stays_as_the_reader_left_it() {
    let Some(exe) = support::sandhilld() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let home = root.join("home");
    fs::create_dir_all(&home).unwrap();
    if support::python_kernel(&home).is_none() {
        return;
    }
    let project = root.join("project");
    fs::create_dir_all(&project).unwrap();
    let text = document();
    fs::write(project.join("pages.qmd"), &text).unwrap();
    fs::write(project.join("other.txt"), "GAPDH\n").unwrap();
    kept(&project, &text, "DUSP1");
    let (s, mut serve) = start(&dir, &root, &exe, &project);
    let mut p = Pages { s };
    p.s.app.press("text:pages.qmd").unwrap();
    p.s.wait_for(PAGE);
    p.s.wait_for("id:run-line-plain");

    let first = p.view("TP53");
    let (here, away) = (Some((first, false)), Some((first, true)));
    // The next one is below the screen: its place says it loads.
    p.settle();
    assert_eq!(p.page("EGFR"), None, "it started before it was on screen");
    // One that is still being read as the reader goes on (the daemon is held
    // still) starts afresh once they are back, however long they waited.
    let daemon = serve.id() as i32;
    // SAFETY: plain signals to this test's own daemon.
    unsafe { libc::kill(daemon, libc::SIGSTOP) };
    p.show("DUSP1");
    p.s.app.wait(SETTLED).unwrap();
    assert_eq!(p.page("DUSP1"), None, "there before it was read");
    p.show("TP53");
    unsafe { libc::kill(daemon, libc::SIGCONT) };
    p.s.app.wait(Duration::from_millis(800)).unwrap();
    assert_eq!(p.page("DUSP1"), None, "made out of view");
    // So does one that is read and has not loaded yet.
    p.show("DUSP1");
    p.view("DUSP1");
    p.s.app.wait(SETTLED).unwrap();
    p.show("TP53");
    assert_eq!(p.page("DUSP1"), None, "kept before it had loaded");
    p.show("DUSP1");
    p.view("DUSP1");
    // Left as soon as it has loaded, it isn't kept; after a while it is. (On
    // a busy Mac getting away may take that while.)
    let from = Instant::now();
    p.s.say("pages-loaded");
    p.show("TP53");
    if from.elapsed() < Duration::from_secs(1) {
        assert_eq!(p.page("DUSP1"), None, "kept before it had settled");
    }
    p.show("DUSP1");
    let dusp1 = p.view("DUSP1");
    p.settle();
    p.show("TP53");
    assert_eq!(p.page("DUSP1"), Some((dusp1, true)), "not kept");
    // Typing in the text above it.
    p.s.app.press("text:First line.").unwrap();
    p.s.app.type_text(PAGE, "Counts of ").unwrap();
    p.s.app.wait(Duration::from_millis(800)).unwrap();
    assert_eq!(p.page("TP53"), here, "typing");
    // Another chunk's run.
    p.s.app.press("id:run-line-plain >> id:chunk-run").unwrap();
    p.s.app.wait_for_within("text:counts 11", RUN).unwrap();
    assert_eq!(p.page("TP53"), here, "another chunk's run");
    // A chunk typed above by hand, which gives every later one another id
    // and has the next one's lines until its closing fence is there.
    p.s.app.press("text:/Counts of/").unwrap();
    p.s.keys("cmd+left", 1);
    for line in ["```{python}", "print('GAPDH')", "```", ""] {
        p.s.app.type_text(PAGE, line).unwrap();
        p.s.app.press_key("enter").unwrap();
        p.s.app.wait(Duration::from_millis(700)).unwrap();
    }
    p.s.wait_for("id:run-line-chunk-2 >> text:#3");
    assert_eq!(p.page("TP53"), here, "a chunk added above");
    p.s.app.press_key("cmd+s").unwrap();
    p.until("saved", |_| {
        fs::read_to_string(project.join("pages.qmd")).is_ok_and(|now| now.contains("'GAPDH'"))
    });
    p.s.app.wait(Duration::from_millis(500)).unwrap();
    assert_eq!(p.page("TP53"), here, "a save");

    // Folded away, and open again.
    let more = "id:run-line-chunk-2 >> id:chunk-more";
    p.s.wait_for(more);
    p.s.app.press(more).unwrap();
    p.s.app.choose_menu_item("Fold Result").unwrap();
    p.s.wait_for("id:run-line-chunk-2 >> id:chunk-unfold");
    assert_eq!(p.page("TP53"), away, "folded");
    p.s.app
        .press("id:run-line-chunk-2 >> id:chunk-unfold")
        .unwrap();
    p.s.app.wait_for_gone("id:chunk-unfold", LONG).unwrap();
    assert_eq!(p.page("TP53"), here, "a folded result");
    // Its heading, with all that is under it.
    let heading = format!("{PAGE} >> text:/^## TP53$/");
    p.s.app.press(&heading).unwrap();
    p.s.keys("cmd+alt+[", 1);
    p.until("the heading folded", |s| !s.shows("id:run-line-chunk-2"));
    assert_eq!(p.page("TP53"), away, "in a fold");
    p.s.keys("cmd+alt+]", 1);
    // Its run line is made again, so by the chunk's id now.
    p.s.wait_for("id:run-line-chunk-3");
    assert_eq!(p.page("TP53"), here, "a folded heading");

    // Pressed in, then out of view: hidden, and there.
    let finger = |target: &str| {
        let target = target.to_owned();
        let down = TouchAction::Down {
            target,
            position: None,
        };
        [TouchPointer::new(1, vec![down, TouchAction::Up])]
    };
    p.s.app.touch(&finger(&page_of("TP53"))).unwrap();
    let mut seen: Vec<(&str, NodeId)> = Vec::new();
    for gene in &GENES[1..] {
        p.show(gene);
        let view = p.view(gene);
        p.settle();
        seen.push((gene, view));
        assert!(p.pages().len() <= 6, "alive: {:?}", p.pages());
    }
    assert_eq!(p.pages().len(), 6);
    assert_eq!(p.page("TP53"), away, "the page pressed in was let go");
    p.show("TP53");
    assert_eq!(p.page("TP53"), here, "scrolled away and back");
    // The first of the others was let go: another page, as it first was.
    p.show("EGFR");
    assert_ne!(p.view("EGFR"), seen[0].1, "EGFR's page was never let go");

    // Past them all, resting nowhere: no page starts.
    let there: Vec<_> = p.pages().into_iter().map(|page| page.1).collect();
    // In one go: the driver's own scroll rests on its way.
    for y in (1000..8000).step_by(500) {
        p.s.sent += &format!("editor-scroll 0 0 {y}\n");
    }
    p.s.say("editor-scroll 0 0 0");
    let new: Vec<_> = (p.pages().into_iter())
        .filter(|page| !there.contains(&page.1))
        .collect();
    assert!(new.is_empty(), "started while they only went by: {new:?}");

    // Open in the Viewer shows its column, hidden until then.
    let width = |s: &Screen| {
        let page = s.app.screen().layout(PAGE).unwrap().unwrap();
        page.bounds.size.width.0
    };
    let beside = width(&p.s);
    p.s.say("column right");
    p.until("the column hides", |s| width(s) > beside + 100.0);
    p.show("EGFR");
    p.s.app
        .press("id:result-EGFR-0 >> id:result-open-viewer")
        .unwrap();
    p.until("the Viewer's column", |s| width(s) < beside + 1.0);
    // Its Reload leaves a result given as text alone: there is no file to
    // read again, and WebKit would show it empty.
    p.s.wait_for("id:viewer-page");
    p.s.app.clear_commands();
    p.s.app.press("id:viewer-reload").unwrap();
    p.s.app.wait(Duration::from_millis(500)).unwrap();
    let told = p.s.app.screen().sent(&Command::Reload);
    assert!(!told, "the Viewer reloaded a result given as text");

    // Once a link in it was followed, there is a way back, which makes the
    // result anew and runs nothing. A place in the same page needs none.
    p.show("EGFR");
    let linked = p.view("EGFR");
    let back = "id:result-EGFR-0 >> id:result-back";
    for (event, address) in [
        (EventKind::LoadStart, "about:blank"),
        (EventKind::Load, "about:blank"),
        (EventKind::Load, "about:blank#exons"),
    ] {
        p.goes(linked, event, address);
        assert!(!p.s.shows(back), "a way back from {address}");
    }
    p.goes(linked, EventKind::LoadStart, "https://example.org/EGFR");
    p.s.wait_for(back);
    p.s.app.press(back).unwrap();
    p.until("the result again", |s| {
        let page = s.app.screen().id(&page_of("EGFR"));
        page.is_ok_and(|page| page != linked) && !s.shows(back)
    });

    // Run again, each kind of page is a new one.
    p.show("TP53");
    p.s.app
        .press("id:run-line-chunk-3 >> id:chunk-run")
        .unwrap();
    p.until("a new page after a run", |s| {
        // Made again, so by the chunk's id now.
        let page = s.app.screen().id("id:result-chunk-3-0 >> id:page");
        page.is_ok_and(|page| page != first)
    });
    for (gene, title) in [("EGFR", "plotly"), ("MYC", "Page"), ("KRAS", "Page")] {
        p.show(gene);
        let run = format!("id:run-line-{gene} >> id:chunk-run");
        p.s.wait_for(&run);
        p.s.app.press(&run).unwrap();
        let ran = format!("id:run-line-{gene} >> text:/^Output/");
        p.s.app.wait_for_within(&ran, RUN).unwrap();
        p.s.wait_for(&page_of(gene));
        let name = format!("id:result-{gene}-0 >> text:{title}");
        p.s.wait_for(&name);
    }
    drop(p);
    let _ = serve.kill();
    let _ = serve.wait();
}
