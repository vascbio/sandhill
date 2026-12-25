//! A document with unsaved work in its editor (folds, edits, a selection, a
//! scroll), and whether it still stands so after something took its place:
//! for each kind of file with the code editor.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

use nsh_core::geometry::px;
use nsh_testing::Headless;

use super::document::{Doc, check, document};

pub const LONG: Duration = Duration::from_secs(60);
pub const SOON: Duration = Duration::from_secs(10);
pub const GENES: [&str; 10] = [
    "TP53", "EGFR", "MYC", "KRAS", "BRCA1", "CDKN1A", "MDM2", "GAPDH", "ACTB", "DUSP1",
];

/// One kind of file: a block for each gene, whose "inside" lines fold.
pub struct Kind {
    pub file: &'static str,
    /// Its editor (a notebook's first cell), and what scrolls.
    pub editor: &'static str,
    pub page: &'static str,
    pub folds: bool,
}

const fn text_file(file: &'static str, folds: bool) -> Kind {
    Kind {
        file,
        editor: "id:document",
        page: "id:document",
        folds,
    }
}

pub const KINDS: [Kind; 6] = [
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
pub fn block(file: &str, gene: &str) -> String {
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

pub fn contents(file: &str) -> String {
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
pub const PICTURE: &str = "iVBORw0KGgoAAAANSUhEUgAAAlgAAAK8AQAAAAAbyPzlAAAA0ElEQVR42u3MMQEAAAwCIPtHMaUl9g0CkN6Jy+VyuVwul8vlcrlcLpfL5XK5XC6Xy+VyuVwul8vlcrlcLpfL5XK5XC6Xy+VyuVwul8vlcrlcLpfL5XK5XC6Xy+VyuVwul8vlcrlcLpfL5XK5XC6Xy+VyuVwul8vlcrlcLpfL5XK5XC6Xy+VyuVwul8vlcrlcLpfL5XK5XC6Xy+VyuVwul8vlcrlcLpfL5XK5XC6Xy+VyuVwul8vlcrlcLpfL5XK5XC6Xy+VyuVwul8vlcrneXAPyQjdBqI5cxAAAAABJRU5ErkJggg==";

/// What the first cells of the notebook drew and wrote.
pub fn outputs(gene: &str) -> serde_json::Value {
    match gene {
        "TP53" => serde_json::json!([{"output_type": "display_data", "metadata": {},
            "data": {"image/png": PICTURE}}]),
        "EGFR" => serde_json::json!([{"output_type": "stream", "name": "stdout",
            "text": "ENSG00000146648\n".repeat(60)}]),
        _ => serde_json::json!([]),
    }
}

/// The app, and what the check aid was asked.
pub struct Screen {
    pub app: Headless,
    pub checks: PathBuf,
    pub sent: String,
}

/// How a document stands: what the check aid says, and where one of its
/// lines is on screen.
pub struct Stands {
    pub doc: Doc,
    pub line: String,
    pub at: Option<[f32; 2]>,
}

impl Screen {
    pub fn wait_for(&mut self, selector: &str) {
        let found = self.app.wait_for_within(selector, LONG);
        found.unwrap_or_else(|err| panic!("{err}\n{:?}", self.app.screen().texts()));
    }

    pub fn say(&mut self, command: &str) {
        check(
            &self.checks,
            &mut self.sent,
            command,
            &format!("did: {command}"),
        );
    }

    /// Renames `rel` to `name` in Files.
    pub fn rename(&mut self, rel: &str, name: &str) {
        for command in [
            &format!("files-rename {rel}"),
            &format!("files-name {name}"),
            "files-commit",
        ] {
            self.say(command);
        }
    }

    /// Until Files lists `name` and not `gone`: a rename has ended.
    pub fn lists(&mut self, name: &str, gone: &str) {
        let end = Instant::now() + LONG;
        loop {
            let rows = check(&self.checks, &mut self.sent, "files-rows", "files-rows: ");
            let rows = rows.split_once("files-rows: ").unwrap().1;
            let has = |name: &str| rows.split(" | ").any(|row| row.trim() == name);
            if has(name) && !has(gone) {
                return;
            }
            assert!(Instant::now() < end, "{name} is not listed: {rows}");
            self.app.wait(Duration::from_millis(100)).unwrap();
        }
    }

    pub fn doc(&mut self) -> Doc {
        document(&self.checks, &mut self.sent)
    }

    pub fn keys(&mut self, keys: &str, times: usize) {
        for _ in 0..times {
            self.app.press_key(keys).unwrap();
        }
    }

    /// The notebook's cell `index` has the frame of the selected one.
    pub fn selected(&self, index: usize) -> bool {
        let frame = |index: usize| {
            let frame = format!("id:cell-frame-{index}");
            let style = self.app.screen().view_style(&frame).unwrap();
            style.expect("a cell's frame").border_colors
        };
        // The last cell is never selected here.
        frame(index) != frame(GENES.len() - 1)
    }

    pub fn shows(&self, selector: &str) -> bool {
        self.app.screen().matches(selector).unwrap()
    }

    pub fn at(&self, selector: &str) -> Option<[f32; 2]> {
        let bounds = self.app.screen().layout(selector).unwrap()?.bounds;
        Some([bounds.origin.y.0, bounds.origin.x.0])
    }

    pub fn stands(&mut self, page: &str, line: &str) -> Stands {
        Stands {
            doc: self.doc(),
            line: line.to_string(),
            at: self.at(&format!("{page} >> text:/{line}/ >> nth=0")),
        }
    }

    /// The document `kind` shows as `left`, or how it differs, once it had
    /// `SOON` to.
    pub fn compare(&mut self, kind: &Kind, left: &Stands, how: &str, lost: &mut Vec<String>) {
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

/// How a document was left, and its text as it was opened.
pub struct Left {
    pub stands: Stands,
    pub original: String,
}

/// Opens `kind`'s document, folds, edits (two steps of undo), selects and
/// scrolls it.
pub fn work_in(s: &mut Screen, kind: &Kind) -> Left {
    let Kind { file, editor, .. } = *kind;
    let on = |text: &str| format!("{editor} >> text:/{text}$/");
    s.say(&format!("open {file}"));
    if file.ends_with(".csv") {
        super::open_csv_as_text(&mut s.app, LONG);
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
    Left {
        stands: left,
        original,
    }
}

/// Typing goes over what was selected in `kind`'s document, its folds are
/// closed, and every step of undo and redo is there. Ends with every edit
/// but the typing done again.
pub fn goes_on(s: &mut Screen, kind: &Kind, left: &Left, lost: &mut Vec<String>) {
    let Kind { file, editor, .. } = *kind;
    let on = |text: &str| format!("{editor} >> text:/{text}$/");
    let Left {
        stands: left,
        original,
    } = left;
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
    if steps != 2 || s.doc().text != *original {
        lost.push(format!("{file}: undo ({steps} steps back, not 2)"));
    }
    if s.doc().dirty {
        lost.push(format!("{file}: unsaved with every edit taken back"));
    }
    s.keys("shift+cmd+z", 2);
    if s.doc().text != left.doc.text {
        lost.push(format!("{file}: redo"));
    }
}

/// The app on `project` (made by the caller, under `root`), trusted, with
/// its own daemon and home.
pub fn start(
    dir: &crate::common::TempDir,
    root: &Path,
    exe: &Path,
    project: &Path,
) -> (Screen, Child) {
    start_with(dir, root, exe, project, &[])
}

/// The same, in Restricted Mode.
pub fn start_restricted(
    dir: &crate::common::TempDir,
    root: &Path,
    exe: &Path,
    project: &Path,
) -> (Screen, Child) {
    opened(dir, root, exe, project, &[], false)
}

/// The same, `env` said to its daemon too.
pub fn start_with(
    dir: &crate::common::TempDir,
    root: &Path,
    exe: &Path,
    project: &Path,
    env: &[(&str, &str)],
) -> (Screen, Child) {
    opened(dir, root, exe, project, env, true)
}

fn opened(
    dir: &crate::common::TempDir,
    root: &Path,
    exe: &Path,
    project: &Path,
    env: &[(&str, &str)],
    trusted: bool,
) -> (Screen, Child) {
    let (home, state, checks) = (root.join("home"), root.join("state"), root.join("checks"));
    for folder in [&home, &checks] {
        fs::create_dir_all(folder).unwrap();
    }
    super::settings_already_asked(&home, project);
    let serve = super::start_daemon(
        super::daemon_command(exe, &state)
            .env("HOME", &home)
            .env("JUPYTER_PATH", home.join("jupyter"))
            .envs(crate::common::daemon_env(dir.path(), false))
            .envs(env.iter().copied())
            .stdin(Stdio::null())
            .stderr(Stdio::null()),
        &state.join("sandhilld.sock"),
    );
    // SAFETY: a test of these is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        std::env::set_var("JUPYTER_PATH", home.join("jupyter"));
        std::env::set_var("SANDHILL_CHECKS", &checks);
        super::set_daemon(dir, exe, &state, false);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    sandhill::init().unwrap();
    let mut app = Headless::start(super::app_config(1650.0, 962.0)).unwrap();
    super::open_project(&mut app, project, LONG);
    if trusted {
        super::trust_project(&mut app, LONG);
    } else {
        app.wait_for_within("id:trust-folder", LONG).unwrap();
        app.press("text:Open in Restricted Mode").unwrap();
    }
    // Until the project is there, a key does nothing.
    app.wait_for_within("text:other.txt", LONG).unwrap();
    app.wait(Duration::from_millis(500)).unwrap();
    let screen = Screen {
        app,
        checks,
        sent: String::new(),
    };
    (screen, serve)
}
