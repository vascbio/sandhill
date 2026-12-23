//! A document left for another tab, or another project, and come back to is
//! as it was left (Juanjose, 2026-12-23): on nsh's headless driver with a
//! daemon and home of the test's own, for each kind of file that has the
//! code editor (an R script, Markdown, plain text, a CSV as text, a Quarto
//! page, a notebook):
//!
//! - its caret, its selection, how far it is scrolled, its unsaved text, its
//!   folded code, and everything ⌘Z and ⇧⌘Z step through;
//! - also when its tab shows for less than a moment on the way, and after
//!   many switches, with no step of undo lost or added;
//! - rendered Markdown where it was scrolled, and its source too;
//! - a file changed on disk meanwhile follows the rules for that
//!   (`open_file_on_disk.rs`): taken up as one more step of undo, or said
//!   over the editor when there are unsaved edits;
//! - a tab closed forgets it all.
//!
//! What was lost is gathered and told together at the end. Skips (with a
//! message) when sandhilld isn't built.

#![cfg(target_os = "macos")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant, SystemTime};

use base64::Engine as _;
use nsh_core::geometry::px;
use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::document::{Doc, check, document, document_until, unsaved, write_later};

const LONG: Duration = Duration::from_secs(60);
const SOON: Duration = Duration::from_secs(10);
const GENES: [&str; 10] = [
    "TP53", "EGFR", "MYC", "KRAS", "BRCA1", "CDKN1A", "MDM2", "GAPDH", "ACTB", "DUSP1",
];

/// One kind of file: a block for each gene, whose "inside" lines fold.
struct Kind {
    file: &'static str,
    /// Its editor (a notebook's first cell), and what scrolls.
    editor: &'static str,
    page: &'static str,
    folds: bool,
}

const fn text_file(file: &'static str, folds: bool) -> Kind {
    Kind {
        file,
        editor: "id:document",
        page: "id:document",
        folds,
    }
}

const KINDS: [Kind; 6] = [
    text_file("de.R", true),
    text_file("notes.md", true),
    text_file("sizes.txt", true),
    text_file("table.csv", false),
    Kind {
        file: "report.qmd",
        editor: "id:quarto-page",
        page: "id:quarto-page",
        folds: true,
    },
    Kind {
        file: "cells.ipynb",
        editor: "id:cell-0",
        page: "id:cells",
        folds: false,
    },
];

/// A gene's block in `file`: six rows after the lines that fold.
fn block(file: &str, gene: &str) -> String {
    let lines = |before: &str, word: &str, n: usize| -> String {
        (1..=n)
            .map(|i| format!("{before}{word} {gene} {i}\n"))
            .collect()
    };
    match file.rsplit_once('.').unwrap().1 {
        "R" | "ipynb" => format!(
            "count_{gene} <- function(x) {{\n{}}}\n{}",
            lines("  # ", "inside", 3),
            lines("# ", "row", 6)
        ),
        "md" => format!(
            "## {gene}\n{}{}",
            lines("", "inside", 3),
            lines("", "row", 6)
        ),
        "txt" => format!(
            "{gene}\n{}{}",
            lines("  ", "inside", 3),
            lines("", "row", 6)
        ),
        "csv" => lines("", "row", 9),
        "qmd" => format!(
            "```{{python}}\ndef count_{gene}(x):\n{}```\n\n{}\n",
            lines("  # ", "inside", 3),
            lines("", "row", 6)
        ),
        other => unreachable!("{other}"),
    }
}

fn contents(file: &str) -> String {
    let blocks = GENES.iter().map(|gene| block(file, gene));
    if !file.ends_with(".ipynb") {
        return blocks.collect();
    }
    let cells: Vec<_> = blocks
        .zip(GENES)
        .map(|(code, gene)| {
            let code = code.trim_end();
            serde_json::json!({"id": gene, "cell_type": "code", "metadata": {},
                "execution_count": null, "outputs": outputs(gene), "source": code})
        })
        .collect();
    serde_json::json!({
        "cells": cells, "nbformat": 4, "nbformat_minor": 5,
        "metadata": {"kernelspec": {"name": "ir", "display_name": "R", "language": "R"}}
    })
    .to_string()
}

/// A picture 600 points wide and 700 high.
const PICTURE: &str = "iVBORw0KGgoAAAANSUhEUgAAAlgAAAK8AQAAAAAbyPzlAAAA0ElEQVR42u3MMQEAAAwCIPtHMaUl9g0CkN6Jy+VyuVwul8vlcrlcLpfL5XK5XC6Xy+VyuVwul8vlcrlcLpfL5XK5XC6Xy+VyuVwul8vlcrlcLpfL5XK5XC6Xy+VyuVwul8vlcrlcLpfL5XK5XC6Xy+VyuVwul8vlcrlcLpfL5XK5XC6Xy+VyuVwul8vlcrlcLpfL5XK5XC6Xy+VyuVwul8vlcrlcLpfL5XK5XC6Xy+VyuVwul8vlcrlcLpfL5XK5XC6Xy+VyuVwul8vlcrneXAPyQjdBqI5cxAAAAABJRU5ErkJggg==";

/// What the first cells of the notebook drew and wrote.
fn outputs(gene: &str) -> serde_json::Value {
    match gene {
        "TP53" => serde_json::json!([{"output_type": "display_data", "metadata": {},
            "data": {"image/png": PICTURE}}]),
        "EGFR" => serde_json::json!([{"output_type": "stream", "name": "stdout",
            "text": "ENSG00000146648\n".repeat(60)}]),
        _ => serde_json::json!([]),
    }
}

/// The app, and what the check aid was asked.
struct Screen {
    app: Headless,
    checks: PathBuf,
    sent: String,
}

/// How a document stands: what the check aid says, and where one of its
/// lines is on screen.
struct Stands {
    doc: Doc,
    line: String,
    at: Option<[f32; 2]>,
}

impl Screen {
    fn wait_for(&mut self, selector: &str) {
        let found = self.app.wait_for_within(selector, LONG);
        found.unwrap_or_else(|err| panic!("{err}\n{:?}", self.app.screen().texts()));
    }

    fn say(&mut self, command: &str) {
        check(
            &self.checks,
            &mut self.sent,
            command,
            &format!("did: {command}"),
        );
    }

    fn doc(&mut self) -> Doc {
        document(&self.checks, &mut self.sent)
    }

    fn keys(&mut self, keys: &str, times: usize) {
        for _ in 0..times {
            self.app.press_key(keys).unwrap();
        }
    }

    /// The notebook's cell `index` has the frame of the selected one.
    fn selected(&self, index: usize) -> bool {
        let frame = |index: usize| {
            let frame = format!("id:cell-frame-{index}");
            let style = self.app.screen().view_style(&frame).unwrap();
            style.expect("a cell's frame").border_colors
        };
        // The last cell is never selected here.
        frame(index) != frame(GENES.len() - 1)
    }

    fn shows(&self, selector: &str) -> bool {
        self.app.screen().matches(selector).unwrap()
    }

    fn at(&self, selector: &str) -> Option<[f32; 2]> {
        let bounds = self.app.screen().layout(selector).unwrap()?.bounds;
        Some([bounds.origin.y.0, bounds.origin.x.0])
    }

    fn stands(&mut self, page: &str, line: &str) -> Stands {
        Stands {
            doc: self.doc(),
            line: line.to_string(),
            at: self.at(&format!("{page} >> text:/{line}/ >> nth=0")),
        }
    }

    /// The document `kind` shows as `left`, or how it differs, once it had
    /// `SOON` to.
    fn compare(&mut self, kind: &Kind, left: &Stands, how: &str, lost: &mut Vec<String>) {
        self.wait_for(kind.editor);
        let end = Instant::now() + SOON;
        loop {
            let now = self.stands(kind.page, &left.line);
            let (a, b) = (&now.doc, &left.doc);
            let near = |a: f32, b: f32| (a - b).abs() < 1.0;
            let mut wrong = Vec::new();
            if (a.line, a.column) != (b.line, b.column) {
                wrong.push(format!(
                    "the caret at {}:{}, not {}:{}",
                    a.line, a.column, b.line, b.column
                ));
            }
            let moved = match (now.at, left.at) {
                (Some(a), Some(b)) => !near(a[0], b[0]) || !near(a[1], b[1]),
                _ => true,
            };
            if !near(a.scroll, b.scroll) || moved {
                wrong.push(format!(
                    "scrolled to {} with {:?} at {:?}, not {} with it at {:?}",
                    a.scroll, left.line, now.at, b.scroll, left.at
                ));
            }
            if a.undo != b.undo {
                wrong.push(format!("can undo: {}, not {}", a.undo, b.undo));
            }
            if a.dirty != b.dirty || a.text != b.text {
                wrong.push("the unsaved text".into());
            }
            if wrong.is_empty() {
                return;
            }
            if Instant::now() > end {
                lost.push(format!("{} {how}: {}", kind.file, wrong.join("; ")));
                return;
            }
            self.app.wait(Duration::from_millis(200)).unwrap();
        }
    }
}

/// Folds, edits, selects and scrolls `kind`'s document, leaves it each way
/// and says what was lost.
fn leave_and_come_back(s: &mut Screen, kind: &Kind, lost: &mut Vec<String>) {
    let Kind { file, editor, .. } = *kind;
    let on = |text: &str| format!("{editor} >> text:/{text}$/");
    s.say(&format!("open {file}"));
    if file.ends_with(".csv") {
        support::open_csv_as_text(&mut s.app, LONG);
    }
    s.wait_for(&on("row TP53 1"));
    let original = s.doc().text;

    // EGFR's lines folded; two edits above them, and three letters selected.
    if kind.folds {
        s.app.press(&on("inside EGFR 1")).unwrap();
        s.keys("cmd+alt+[", 1);
        s.app
            .wait_for_gone(&on("inside EGFR 1"), SOON)
            .unwrap_or_else(|err| panic!("{file}: EGFR never folded: {err}"));
    }
    // By keys: the driver takes no press on the rows once some are folded.
    s.app.type_text(editor, "").unwrap();
    let go_to = |s: &mut Screen, row: usize| {
        let row = format!("row TP53 {row}");
        let line = original.lines().position(|l| l.ends_with(&row)).unwrap();
        s.keys("cmd+up", 1);
        s.keys("down", line);
    };
    for (row, typed) in [(2, "FIRST"), (4, "SECOND")] {
        go_to(s, row);
        s.keys("cmd+right", 1);
        s.app.type_text(editor, typed).unwrap();
        s.wait_for(&on(&format!("row TP53 {row}{typed}")));
    }
    go_to(s, 6);
    s.keys("shift+right", 3);
    // The caret out of view, which must not be scrolled back to.
    // Past the notebook's picture and its long output.
    let far = if file.ends_with(".ipynb") {
        1700.0
    } else {
        900.0
    };
    s.app.scroll(kind.page, px(far)).unwrap();
    s.app.wait(Duration::from_millis(500)).unwrap();
    let line = GENES
        .iter()
        .map(|gene| format!("row {gene} 3"))
        .find(|line| {
            // Between the bars and the window's foot.
            s.at(&format!("{} >> text:/{line}/ >> nth=0", kind.page))
                .is_some_and(|[y, _]| (150.0..800.0).contains(&y))
        })
        .expect("a line on screen");
    let left = s.stands(kind.page, &line);
    assert!(left.doc.undo && left.doc.dirty, "{file} was not edited");
    assert!(!line.contains("TP53"), "{file} did not scroll");

    // Another project's body only covers this one's.
    s.app.press("id:project-capsule-elsewhere").unwrap();
    s.app.wait_for_gone(editor, LONG).unwrap();
    s.app.press("id:project-capsule-airway").unwrap();
    s.compare(kind, &left, "after another project", lost);

    let tab = format!("id:file-tab-{file}");
    for _ in 0..6 {
        s.app.press("id:file-tab-other.txt").unwrap();
        s.wait_for("text:/^nothing here$/");
        s.app.press(&tab).unwrap();
        s.wait_for(editor);
    }
    s.compare(kind, &left, "after another tab", lost);

    // Shown and left again at once, before its editor is drawn.
    s.app.press("id:file-tab-other.txt").unwrap();
    s.wait_for("text:/^nothing here$/");
    s.sent += &format!("open {file}\nopen other.txt\nopen {file}\nopen other.txt\n");
    s.say(&format!("open {file}"));
    s.compare(kind, &left, "after passing it quickly", lost);

    // Typing goes over the letters selected.
    s.app.type_text(editor, "ZZ").unwrap();
    let selected = left.doc.text.lines().nth(left.doc.line as usize).unwrap();
    let over = left
        .doc
        .text
        .replace(selected, &format!("ZZ{}", &selected[3..]));
    let now = s.doc().text;
    if now != over {
        lost.push(format!("{file}: the selection"));
    }
    if kind.folds && s.shows(&on("inside EGFR 1")) {
        lost.push(format!("{file}: the folded lines"));
    }
    // Every step back to the text as it was opened, and forward again.
    s.keys("cmd+z", 1);
    let mut steps = 0;
    while s.doc().undo && steps < 20 {
        s.keys("cmd+z", 1);
        steps += 1;
    }
    if steps != 2 || s.doc().text != original {
        lost.push(format!("{file}: undo ({steps} steps back, not 2)"));
    }
    if s.doc().dirty {
        lost.push(format!("{file}: unsaved with every edit taken back"));
    }
    s.keys("shift+cmd+z", 2);
    if s.doc().text != left.doc.text {
        lost.push(format!("{file}: redo"));
    }

    // Closed, it forgets.
    let mut most = 0;
    while s.doc().undo && most < 20 {
        s.keys("cmd+z", 1);
        most += 1;
    }
    if s.doc().dirty {
        // Its undo was lost above: the file as it was, to go on.
        s.say("close-tab other.txt");
        s.say(&format!("close-tab {file}"));
        s.say("close-answer discard");
        s.say("open other.txt");
        return;
    }
    s.say(&format!("close-tab {file}"));
    s.app.wait_for_gone(&tab, LONG).unwrap();
    s.say(&format!("open {file}"));
    if file.ends_with(".csv") {
        support::open_csv_as_text(&mut s.app, LONG);
    }
    s.wait_for(&on("row TP53 1"));
    s.app.wait(Duration::from_millis(500)).unwrap();
    let again = s.doc();
    let new = (again.line, again.column, again.undo, again.dirty) == (0, 0, false, false);
    assert!(
        new && again.scroll < 1.0,
        "{file} opened again as it was closed"
    );
    assert!(!kind.folds || s.shows(&on("inside EGFR 1")), "{file}");
    // With every kind's tab open, the first would be out of the bar.
    s.say(&format!("close-tab {file}"));
    s.app.wait_for_gone(&tab, LONG).unwrap();
}

/// Rendered Markdown is where it was scrolled, and so is its source.
fn rendered(s: &mut Screen, lost: &mut Vec<String>) {
    const PAGE: &str = "id:markdown-rendered";
    let heading = "text:/^MYC$/ >> nth=0";
    s.say("open reading.md");
    s.wait_for("id:document >> text:/TP53/ >> nth=0");
    // Deeper than its lines would reach were they not wrapped.
    s.app.scroll("id:document", px(3000.0)).unwrap();
    s.app.wait(Duration::from_millis(300)).unwrap();
    let source = s.doc().scroll;
    assert!(source > 2000.0, "wrapped, it scrolls only to {source}");
    s.app.press("id:file-tab-other.txt").unwrap();
    s.wait_for("text:/^nothing here$/");
    s.app.press("id:file-tab-reading.md").unwrap();
    s.wait_for("id:document");
    s.app.wait(Duration::from_millis(500)).unwrap();
    let back = s.doc().scroll;
    if (back - source).abs() >= 1.0 {
        lost.push(format!("wrapped lines: scrolled to {back}, not {source}"));
        s.app.scroll("id:document", px(source - back)).unwrap();
        s.app.wait(Duration::from_millis(300)).unwrap();
    }
    s.say("rendered");
    s.wait_for(PAGE);
    s.app.wait(Duration::from_millis(500)).unwrap();
    s.app.scroll(PAGE, px(1200.0)).unwrap();
    s.app.wait(Duration::from_millis(500)).unwrap();
    let left = s.at(&format!("{PAGE} >> {heading}")).expect("the heading");
    s.app.press("id:file-tab-other.txt").unwrap();
    s.wait_for("text:/^nothing here$/");
    s.app.press("id:file-tab-reading.md").unwrap();
    s.wait_for(PAGE);
    let end = Instant::now() + SOON;
    let mut now = None;
    while Instant::now() < end {
        now = s.at(&format!("{PAGE} >> {heading}"));
        if now.is_some_and(|now| (now[0] - left[0]).abs() < 1.0) {
            break;
        }
        s.app.wait(Duration::from_millis(200)).unwrap();
    }
    if now.is_none_or(|now| (now[0] - left[0]).abs() >= 1.0) {
        lost.push(format!("rendered Markdown: MYC at {now:?}, not {left:?}"));
    }
    s.say("rendered");
    s.app.wait_for_gone(PAGE, LONG).unwrap();
    s.app.wait(Duration::from_millis(500)).unwrap();
    let back = s.doc().scroll;
    if (back - source).abs() >= 1.0 {
        lost.push(format!(
            "Markdown's source: scrolled to {back}, not {source}"
        ));
    }
}

/// Two notebooks and rendered Markdown, gone between with nothing on the
/// way: each page keeps its place, though the next one scrolls too, and a
/// notebook its selected cell. A version restored in a notebook is still
/// taken back by ⌘Z.
fn pages_in_turn(s: &mut Screen, lost: &mut Vec<String>) {
    const PAGES: [(&str, &str, f32); 3] = [
        ("cells.ipynb", "id:cells", 1700.0),
        ("second.ipynb", "id:cells", 700.0),
        ("reading.md", "id:markdown-rendered", 2000.0),
    ];
    let words = |file: &str, gene: &str| match file {
        "reading.md" => format!("text:/^{gene}$/ >> nth=0"),
        _ => format!("text:/row {gene} 3/ >> nth=0"),
    };
    let mut left = Vec::new();
    for (file, page, far) in PAGES {
        // Opened anew, at its top.
        s.say(&format!("close-tab {file}"));
        s.say(&format!("open {file}"));
        if file == "reading.md" {
            s.wait_for("id:document");
            s.say("rendered");
        } else {
            s.wait_for("id:cell-4 >> text:/row/ >> nth=0");
            s.app.type_text("id:cell-4", "").unwrap();
        }
        s.wait_for(page);
        s.app.wait(Duration::from_millis(500)).unwrap();
        s.app.scroll(page, px(far)).unwrap();
        s.app.wait(Duration::from_millis(500)).unwrap();
        let (line, at) = GENES
            .iter()
            .map(|gene| format!("{page} >> {}", words(file, gene)))
            .find_map(|line| {
                let at = s.at(&line)?;
                (150.0..800.0).contains(&at[0]).then_some((line, at))
            })
            .unwrap_or_else(|| panic!("{file}: nothing on screen"));
        left.push((file, line, at));
    }
    // Twice round: what the first return left is what the second finds.
    for round in 1..=2 {
        for (file, line, at) in &left {
            s.app.press(&format!("id:file-tab-{file}")).unwrap();
            let end = Instant::now() + SOON;
            let mut now = s.at(line);
            while now.is_none_or(|now| (now[0] - at[0]).abs() >= 1.0) && Instant::now() < end {
                s.app.wait(Duration::from_millis(200)).unwrap();
                now = s.at(line);
            }
            if now.is_none_or(|now| (now[0] - at[0]).abs() >= 1.0) {
                lost.push(format!(
                    "{file}, round {round}: {line} at {now:?}, not {at:?}"
                ));
            }
            if file.ends_with(".ipynb") && !(s.selected(4) && !s.selected(3) && !s.selected(9)) {
                lost.push(format!("{file}, round {round}: its selected cell"));
            }
        }
    }

    // The version it was opened with, restored over a saved edit.
    s.app.press("id:file-tab-second.ipynb").unwrap();
    s.wait_for("id:cell-4");
    s.app.type_text("id:cell-4", "MINE").unwrap();
    s.wait_for("id:cell-4 >> text:/MINE/ >> nth=0");
    s.say("save");
    document_until(&s.checks, &mut s.sent, "the save", |d| !d.dirty);
    s.say("history second.ipynb");
    s.wait_for("text:Opened");
    s.app.press("text:Opened >> nth=0").unwrap();
    s.wait_for("id:history-diff");
    s.app.press("id:history-restore").unwrap();
    s.wait_for("id:cell-4");
    s.app
        .wait_for_gone("id:cell-4 >> text:/MINE/", LONG)
        .unwrap();
    s.app.press("id:file-tab-other.txt").unwrap();
    s.wait_for("text:/^nothing here$/");
    s.app.press("id:file-tab-second.ipynb").unwrap();
    s.wait_for("id:cell-4");
    s.app.type_text("id:cell-4", "").unwrap();
    s.keys("cmd+z", 1);
    if s.app
        .wait_for_within("id:cell-4 >> text:/MINE/ >> nth=0", SOON)
        .is_err()
    {
        lost.push("second.ipynb: ⌘Z of the version restored".into());
    }
    // As the first part does: with all their tabs, one is out of the bar.
    s.say("save");
    document_until(&s.checks, &mut s.sent, "the save", |d| !d.dirty);
    for (file, _, _) in PAGES {
        s.say(&format!("close-tab {file}"));
        let tab = format!("id:file-tab-{file}");
        s.app.wait_for_gone(&tab, LONG).unwrap();
    }
}

/// A file changed on disk while another tab showed.
fn changed_meanwhile(s: &mut Screen, project: &Path, lost: &mut Vec<String>) {
    let file = project.join("disk.R");
    let mut at = SystemTime::now();
    let first = contents("disk.R");
    s.say("open disk.R");
    s.wait_for("id:document >> text:/row TP53 1$/");
    // An edit saved: nothing unsaved, one step to take back.
    s.app.press("id:document >> text:/row EGFR 2$/").unwrap();
    s.keys("cmd+right", 1);
    s.app.type_text("id:document", "MINE").unwrap();
    s.say("save");
    let mine = first.replace("row EGFR 2\n", "row EGFR 2MINE\n");
    support::wait_outside(&mut s.app, "the save", SOON, || {
        fs::read_to_string(&file).unwrap() == mine
    });
    document_until(&s.checks, &mut s.sent, "the save", |d| !d.dirty);
    let caret = s.doc();

    s.app.press("id:file-tab-other.txt").unwrap();
    s.wait_for("text:/^nothing here$/");
    let theirs = format!("# theirs\n{mine}");
    write_later(&file, &theirs, &mut at);
    s.app.press("id:file-tab-disk.R").unwrap();
    let taken = document_until(&s.checks, &mut s.sent, "the change", |d| d.text == theirs);
    assert!(!taken.dirty && !s.shows("id:on-disk"));
    if (taken.line, taken.column) != (caret.line + 1, caret.column) {
        lost.push(format!(
            "disk.R: the caret at {}, not with its line",
            taken.line
        ));
    }
    // ⌘Z takes the change back, then the edit from before the switch.
    s.app.type_text("id:document", "").unwrap();
    s.keys("cmd+z", 1);
    assert_eq!(s.doc().text, mine);
    s.keys("cmd+z", 1);
    if s.doc().text != first {
        lost.push("disk.R: the undo from before its change on disk".into());
    }
    s.keys("shift+cmd+z", 2);

    // With unsaved edits it is said, and nothing is overwritten.
    s.app.type_text("id:document", "UNSAVED").unwrap();
    let edited = s.doc();
    assert!(edited.dirty && edited.text.contains("UNSAVED"));
    s.app.press("id:file-tab-other.txt").unwrap();
    s.wait_for("text:/^nothing here$/");
    write_later(&file, &format!("# again\n{theirs}"), &mut at);
    s.app.press("id:file-tab-disk.R").unwrap();
    s.wait_for("id:on-disk-reload");
    let now = s.doc();
    assert_eq!(now.text, edited.text);
    assert!(unsaved(&s.checks, &mut s.sent, "disk.R"));
    if (now.line, now.column) != (edited.line, edited.column) {
        lost.push("disk.R: the caret beside the unsaved edits".into());
    }
    s.app.press("id:on-disk-keep").unwrap();
    s.app.wait_for_gone("id:on-disk", LONG).unwrap();
}

#[test]
fn a_document_is_as_it_was_left_after_another_tab() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    // As the daemon names it (/var is /private/var).
    let root = dir.path().canonicalize().unwrap();
    let (home, state) = (root.join("home"), root.join("state"));
    let (checks, project) = (root.join("checks"), root.join("airway"));
    let elsewhere = root.join("elsewhere");
    for folder in [&home, &checks, &project, &elsewhere] {
        fs::create_dir_all(folder).unwrap();
    }
    for kind in &KINDS {
        fs::write(project.join(kind.file), contents(kind.file)).unwrap();
    }
    fs::write(project.join("disk.R"), contents("disk.R")).unwrap();
    fs::write(project.join("second.ipynb"), contents("second.ipynb")).unwrap();
    fs::write(project.join("other.txt"), "nothing here\n").unwrap();
    let methods = "GSE52778: airway cells, dexamethasone against untreated. ".repeat(12);
    let reading: String = GENES
        .iter()
        .map(|gene| format!("## {gene}\n\n{methods}\n\n{methods}\n\n"))
        .collect();
    let reading = format!("![Volcano](volcano.png)\n\n{reading}");
    fs::write(project.join("reading.md"), reading).unwrap();
    let picture = base64::engine::general_purpose::STANDARD.decode(PICTURE);
    fs::write(project.join("volcano.png"), picture.unwrap()).unwrap();
    support::settings_already_asked(&home, &project);
    support::settings_already_asked(&home, &elsewhere);
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .envs(common::daemon_env(dir.path(), false))
            .stdin(Stdio::null())
            .stderr(Stdio::null()),
        &state.join("sandhilld.sock"),
    );
    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        std::env::set_var("SANDHILL_CHECKS", &checks);
        support::set_daemon(&dir, &exe, &state, false);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    sandhill::init().unwrap();

    let mut app = Headless::start(support::app_config(1650.0, 962.0)).unwrap();
    support::open_project(&mut app, &project, LONG);
    support::trust_project(&mut app, LONG);
    // Until the project is there, ⌘O does nothing.
    app.wait_for_within("text:other.txt", LONG).unwrap();
    app.wait(Duration::from_millis(500)).unwrap();
    app.on_pick_paths(vec![elsewhere]).unwrap();
    app.press_key("mod+o").unwrap();
    support::trust_project(&mut app, LONG);
    app.press("id:project-capsule-airway").unwrap();
    let mut s = Screen {
        app,
        checks,
        sent: String::new(),
    };
    s.say("open other.txt");
    s.wait_for("text:/^nothing here$/");

    let mut lost = Vec::new();
    for kind in &KINDS {
        leave_and_come_back(&mut s, kind, &mut lost);
    }
    rendered(&mut s, &mut lost);
    pages_in_turn(&mut s, &mut lost);
    changed_meanwhile(&mut s, &project, &mut lost);
    assert!(lost.is_empty(), "lost:\n{}", lost.join("\n"));

    drop(s);
    let _ = serve.kill();
    let _ = serve.wait();
}
