//! An open Quarto page and an open notebook follow changes made to their
//! files on disk, as scripts do (Juanjose, 2026-12-24;
//! `app/src/on_disk.rs`), with a real Python kernel, a home and a daemon of
//! the test's own:
//!
//! - with no unsaved edits the change is taken up by itself: the caret and
//!   the lines in view stay, each result stays with its own chunk or cell,
//!   and ⌘Z takes the change back;
//! - the result of a chunk that went that way waits for it, also after the
//!   page was closed;
//! - with unsaved edits nothing is overwritten: Reload or Keep Mine, and a
//!   save asks first;
//! - a notebook's outputs changed on disk are the ones the next save
//!   writes; a file that is no notebook any more is said, not shown;
//! - a file deleted on disk says so.
//!
//! The results are made up and name human genes. Skips (with a message)
//! without `sandhilld` or a Python with ipykernel (`SANDHILL_TEST_PYTHON`,
//! else `tests/.venv`).

#![cfg(target_os = "macos")]

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use nsh_core::PasteEvent;
use serde_json::{Value, json};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::document::{document_until, unsaved, write_later};
use support::left::{self, LONG, SOON, Screen};

const RUN: Duration = Duration::from_secs(120);
const PAGE: &str = "id:quarto-page";
const LINE: &str = "id:on-disk";

fn chunk(gene: &str) -> String {
    format!("```{{python}}\nprint('ran', '{gene}')\n```\n")
}

/// A page with a chunk for each gene, text before each, and 60 lines more.
fn report(genes: &[&str]) -> String {
    let mut text = "---\njupyter: python3\n---\n\n".to_string();
    for gene in genes {
        text += &format!("About {gene}.\n\n{}\n", chunk(gene));
    }
    text + &(1..=60).map(|n| format!("Note {n}\n")).collect::<String>()
}

struct Open {
    s: Screen,
    project: PathBuf,
    /// When a file was changed last.
    at: SystemTime,
}

impl Open {
    fn path(&self, file: &str) -> PathBuf {
        self.project.join(file)
    }

    fn on_disk(&self, file: &str) -> String {
        fs::read_to_string(self.path(file)).unwrap()
    }

    /// Another program writes `text` to `file`.
    fn outside(&mut self, file: &str, text: &str) {
        write_later(&self.project.join(file), text, &mut self.at);
    }

    fn until(&mut self, what: &str, done: impl Fn(&mut Self) -> bool) {
        let end = Instant::now() + SOON;
        while !done(self) {
            let texts = self.s.app.screen().texts();
            assert!(Instant::now() < end, "{what}: never; {texts:?}");
            self.s.app.wait(Duration::from_millis(100)).unwrap();
        }
    }

    fn becomes(&mut self, what: &str, text: &str, dirty: bool) {
        document_until(&self.s.checks, &mut self.s.sent, what, |d| {
            d.text == text && d.dirty == dirty
        });
    }

    fn press(&mut self, selector: &str) {
        self.s.wait_for(selector);
        self.s.app.wait(Duration::from_millis(300)).unwrap();
        self.s.app.press(selector).unwrap();
    }

    /// The line over the document says `words`.
    fn told(&mut self, words: &str) {
        self.s.wait_for(&format!("{LINE} >> text:{words}"));
    }

    fn quiet(&mut self) {
        self.s.app.wait_for_gone(LINE, SOON).unwrap();
    }

    /// Two checks go by, and nothing is said.
    fn stays_quiet(&mut self) {
        let end = Instant::now() + Duration::from_millis(2500);
        while Instant::now() < end {
            self.s.app.wait(Duration::from_millis(250)).unwrap();
            assert!(!self.s.shows(LINE));
        }
    }

    fn saves(&mut self, file: &str, wanted: &str) {
        self.s.say("save");
        // One deleted on disk is made again by it.
        self.until("the save", |open| {
            fs::read_to_string(open.path(file)).is_ok_and(|text| text == wanted)
        });
        self.until("saved", |open| {
            !unsaved(&open.s.checks, &mut open.s.sent, file)
        });
    }

    fn close(&mut self, file: &str) {
        self.s.say(&format!("close-tab {file}"));
        self.s.app.wait(Duration::from_millis(300)).unwrap();
        self.s.say("close-answer discard");
        let gone = self.s.app.wait_for_gone(&format!("id:close-{file}"), LONG);
        gone.unwrap();
    }
}

// ---- a page -----------------------------------------------------------

impl Open {
    /// The caret to the end of the line that is `line`, by keys.
    fn go_to(&mut self, line: &str) {
        let doc = self.s.doc().text;
        let row = doc.lines().position(|l| l == line);
        let row = row.unwrap_or_else(|| panic!("no line {line:?} in {doc}"));
        self.s.app.type_text(PAGE, "").unwrap();
        self.s.keys("mod+up", 1);
        self.s.keys("down", row);
        self.s.keys("mod+right", 1);
    }

    fn run_chunk(&mut self, gene: &str) {
        self.go_to(&format!("print('ran', '{gene}')"));
        self.s.keys("shift+enter", 1);
        let ran = self.s.app.wait_for_within(&format!("text:ran {gene}"), RUN);
        ran.unwrap_or_else(|err| panic!("{gene} never ran: {err}"));
    }

    fn open_page(&mut self, file: &str) {
        self.s.say(&format!("open {file}"));
        self.s
            .wait_for(&format!("{PAGE} >> text:/^About / >> nth=0"));
        self.s.wait_for("id:chunk-run >> nth=0");
    }

    /// The chunk at each place shows that gene's result, or none.
    fn shows(&mut self, genes: &[Option<&str>]) {
        for (n, gene) in (1..).zip(genes) {
            let result = format!("id:result-chunk-{n}-0");
            match gene {
                Some(gene) => self.s.wait_for(&format!("{result} >> text:ran {gene}")),
                None => {
                    self.s.wait_for(&format!("id:run-line-chunk-{n}"));
                    assert!(!self.s.shows(&result), "chunk {n} shows a result");
                }
            }
        }
    }

    /// Down the page: each gene's code, and its own result under it or no
    /// result (the ids of the blocks are those they were made with).
    fn beside(&mut self, genes: &[(&str, bool)]) {
        self.top();
        let line = |gene: &str| format!("text:print('ran', '{gene}')");
        for (gene, ran) in genes {
            self.s.wait_for(&line(gene));
            if *ran {
                self.s.wait_for(&format!("text:ran {gene}"));
            }
        }
        self.s.app.wait(Duration::from_millis(400)).unwrap();
        let texts = genes.iter().flat_map(|(gene, ran)| {
            let result = ran.then(|| format!("text:ran {gene}"));
            [Some(line(gene)), result].into_iter().flatten()
        });
        let at: Vec<f32> = texts.map(|text| self.s.at(&text).unwrap()[0]).collect();
        assert!(at.is_sorted_by(|a, b| a < b), "{genes:?} are at {at:?}");
        let shown = self.s.app.screen().count("text:/^ran /").unwrap();
        let ran = genes.iter().filter(|(_, ran)| *ran).count();
        assert_eq!(shown, ran, "{genes:?}");
    }

    fn top(&mut self) {
        self.s.app.type_text(PAGE, "").unwrap();
        self.s.keys("mod+up", 1);
    }
}

fn a_page(open: &mut Open) {
    const FILE: &str = "report.qmd";
    let first = report(&["TP53", "EGFR", "KLK3"]);
    open.open_page(FILE);
    for gene in ["TP53", "EGFR", "KLK3"] {
        open.run_chunk(gene);
    }

    // One chunk more, one gone and a line changed, all above the view: the
    // caret and what is in view stay, and each result with its chunk.
    open.go_to("Note 40");
    let note = format!("{PAGE} >> text:/^Note 40$/");
    open.s.wait_for(&note);
    open.s.app.wait(Duration::from_millis(500)).unwrap();
    let (was, at) = (open.s.doc(), open.s.at(&note).unwrap());
    let second = report(&["MYC", "TP53", "KLK3"]).replace("About KLK3.", "About KLK3, again.");
    open.outside(FILE, &second);
    open.becomes("the change", &second, false);
    open.s.app.wait(Duration::from_millis(500)).unwrap();
    let now = open.s.doc();
    let line = |doc: &support::document::Doc| {
        let line = doc.text.lines().nth(doc.line as usize).unwrap();
        (line.to_owned(), doc.column)
    };
    assert_eq!(line(&now), line(&was), "the caret");
    let moved = (open.s.at(&note).unwrap()[0] - at[0]).abs();
    assert!(moved < 1.0, "the lines in view moved by {moved}");
    assert!(!open.s.shows(LINE) && !unsaved(&open.s.checks, &mut open.s.sent, FILE));
    let after = [("MYC", false), ("TP53", true), ("KLK3", true)];
    let before = [("TP53", true), ("EGFR", true), ("KLK3", true)];
    open.beside(&after);

    // ⌘Z takes it back, with the result of the chunk that went.
    open.s.keys("mod+z", 1);
    open.becomes("⌘Z", &first, true);
    open.beside(&before);
    open.s.keys("shift+mod+z", 1);
    open.becomes("⇧⌘Z", &second, false);

    // Closed so, opened and closed again: the result of the chunk that went
    // on disk waits for it.
    for _ in 0..2 {
        open.close(FILE);
        open.open_page(FILE);
        open.shows(&[None, Some("TP53"), Some("KLK3")]);
    }
    open.close(FILE);
    open.outside(FILE, &first);
    open.open_page(FILE);
    open.shows(&[Some("TP53"), Some("EGFR"), Some("KLK3")]);
    open.outside(FILE, &second);
    open.becomes("the change again", &second, false);
    // And back while the page is open.
    open.outside(FILE, &first);
    open.becomes("taken back on disk", &first, false);
    open.beside(&before);
    open.outside(FILE, &second);
    open.becomes("the change a third time", &second, false);
    open.beside(&after);

    // Unsaved edits are kept, and stay with Keep Mine.
    open.go_to("About TP53.");
    open.s.app.type_text(PAGE, " Mine").unwrap();
    let mine = second.replace("About TP53.", "About TP53. Mine");
    open.becomes("typed", &mine, true);
    let theirs = second.replace("Note 3\n", "Note 3, theirs\n");
    open.outside(FILE, &theirs);
    open.told("report.qmd changed on disk.");
    open.becomes("mine", &mine, true);
    open.press("id:on-disk-keep");
    open.quiet();
    open.becomes("mine kept", &mine, true);
    open.saves(FILE, &mine);
    open.stays_quiet();

    // Reload puts the file's text in their place; ⌘Z brings them back.
    open.s.app.type_text(PAGE, " again").unwrap();
    let mine = mine.replace("Mine", "Mine again");
    open.becomes("typed again", &mine, true);
    open.outside(FILE, &theirs);
    open.press("id:on-disk-reload");
    open.quiet();
    open.becomes("theirs", &theirs, false);
    open.beside(&after);
    // The whole text pasted over, its chunks on the lines they were on.
    let pasted = theirs.replace("Note 60", "Note 60, pasted");
    let pasted = pasted.replace("---\njupyter", "---\n# pasted\njupyter");
    let pasted = pasted.replacen("---\n\n", "---\n", 1);
    open.s.keys("mod+a", 1);
    let paste = PasteEvent::new(pasted.clone());
    open.s.app.paste(PAGE, &paste).unwrap();
    open.becomes("pasted", &pasted, true);
    open.s.app.wait(Duration::from_millis(600)).unwrap();
    open.beside(&after);
    open.s.keys("mod+z", 1);
    open.becomes("the paste taken back", &theirs, false);
    open.beside(&after);
    open.s.app.type_text(PAGE, "").unwrap();
    open.s.keys("mod+z", 1);
    open.becomes("mine back", &mine, true);

    // A save over a change asks in the same line.
    let more = format!("{theirs}More.\n");
    open.outside(FILE, &more);
    open.s.say("save");
    open.s.wait_for("id:on-disk-save-over");
    assert_eq!(open.on_disk(FILE), more);
    open.press("id:on-disk-save-over");
    open.until("saved over", |open| open.on_disk(FILE) == mine);
    open.quiet();

    // Deleted on disk.
    fs::remove_file(open.path(FILE)).unwrap();
    open.told("report.qmd was deleted on disk.");
    open.press("id:on-disk-keep");
    open.quiet();
    open.saves(FILE, &mine);
    open.beside(&after);
    open.close(FILE);
}

/// An R Markdown document with Windows line ends, in R: taken up, typed in
/// and saved byte for byte.
fn r_markdown(open: &mut Open) {
    const FILE: &str = "counts.Rmd";
    open.open_page(FILE);
    let changed =
        "# Counts\r\n\r\n```{r}\r\ncounts <- 1:3\r\nsum(counts)\r\n```\r\n\r\nAbout it.\r\n";
    open.outside(FILE, changed);
    open.becomes("the change", &changed.replace("\r\n", "\n"), false);
    open.go_to("About it.");
    open.s.app.type_text(PAGE, " Mine").unwrap();
    open.saves(FILE, &changed.replace("it.", "it. Mine"));
    open.close(FILE);
}

// ---- a notebook -------------------------------------------------------

const CELLS: &str = "genes.ipynb";

fn cell(id: &str, source: &str, printed: &str) -> Value {
    let outputs = match printed {
        "" => json!([]),
        text => json!([{"output_type": "stream", "name": "stdout", "text": text}]),
    };
    json!({"cell_type": "code", "id": id, "metadata": {}, "execution_count": null,
           "source": source, "outputs": outputs})
}

fn notebook(cells: &[Value], note: &str) -> String {
    let nb = json!({"cells": cells, "nbformat": 4, "nbformat_minor": 5,
        "metadata": {"note": note, "kernelspec": {"name": "python3", "language": "python",
                                                  "display_name": "Test Python"}}});
    serde_json::to_string_pretty(&nb).unwrap()
}

impl Open {
    fn notebook(&self) -> Value {
        serde_json::from_str(&self.on_disk(CELLS)).unwrap()
    }

    fn cell_shows(&mut self, index: usize, code: &str) {
        let shown = format!("id:cell-{index} >> text:{code}");
        self.until(&shown, |open| open.s.shows(&shown));
    }

    /// How many cells say "edited since run".
    fn edited(&self) -> usize {
        self.s.app.screen().count("id:edited-since-run").unwrap()
    }

    fn type_in(&mut self, index: usize, line: &str, text: &str) {
        let cell = format!("id:cell-{index}");
        self.s.app.press(&format!("{cell} >> text:{line}")).unwrap();
        self.s.keys("mod+right", 1);
        self.s.app.type_text(&cell, text).unwrap();
    }

    fn unsaved(&mut self) -> bool {
        unsaved(&self.s.checks, &mut self.s.sent, CELLS)
    }

    /// Where the line over the cells is, below the bar over it.
    fn under_the_bar(&self) {
        let [bar, _] = self.s.at("id:jump-history").expect("the bar");
        let [line, _] = self.s.at(LINE).expect("the line");
        assert!(
            line > bar + 20.0,
            "the bar at {bar} covers the line at {line}"
        );
    }
}

fn a_notebook(open: &mut Open) {
    let (tp53, egfr) = ("print('ran', 'TP53')", "print('ran', 'EGFR')");
    let first = [
        cell("one", tp53, ""),
        cell("two", egfr, ""),
        cell("three", "len('KLK3')", "4 by Jupyter\n"),
    ];
    open.outside(CELLS, &notebook(&first, "first"));
    open.s.say(&format!("open {CELLS}"));
    open.cell_shows(2, "len('KLK3')");
    for (index, gene) in ["TP53", "EGFR"].iter().enumerate() {
        open.s
            .app
            .type_text(&format!("id:cell-{index}"), "")
            .unwrap();
        open.s.keys("shift+enter", 1);
        let ran = open.s.app.wait_for_within(&format!("text:ran {gene}"), RUN);
        ran.unwrap_or_else(|err| panic!("{gene} never ran: {err}"));
    }

    // A cell more above, the first one's code changed, the last one run
    // again by Jupyter and other metadata: the caret stays in its cell, and
    // each cell has its own result.
    open.s
        .app
        .press(&format!("id:cell-1 >> text:{egfr}"))
        .unwrap();
    open.s.keys("mod+right", 1);
    let changed = "print('ran', 'TP53', 'again')";
    let second = [
        cell("zero", "gene = 'MYC'", ""),
        cell("one", changed, ""),
        cell("two", egfr, ""),
        cell("three", "len('KLK3')", "4 by Jupyter, again\n"),
    ];
    open.outside(CELLS, &notebook(&second, "second"));
    open.cell_shows(1, changed);
    open.s.wait_for("text:/4 by Jupyter, again/");
    assert!(open.s.shows("text:ran TP53") && open.s.shows("text:ran EGFR"));
    assert_eq!(
        open.edited(),
        1,
        "only the changed cell is edited since run"
    );
    assert!(!open.s.shows(LINE) && !open.unsaved());
    open.s.app.wait(Duration::from_millis(300)).unwrap();
    open.s.keys("x", 1);
    open.cell_shows(2, &format!("{egfr}x"));
    open.s.keys("backspace", 1);
    open.cell_shows(2, egfr);
    assert!(!open.unsaved());

    // ⌘Z takes all of it back, ⇧⌘Z does it again.
    open.s.keys("mod+z", 1);
    open.until("⌘Z", |open| {
        open.s.shows(&format!("id:cell-0 >> text:{tp53}")) && !open.s.shows("id:cell-3")
    });
    assert!(open.unsaved());
    open.s.app.type_text("id:cell-0", "").unwrap();
    open.s.keys("shift+mod+z", 1);
    open.cell_shows(1, changed);
    assert!(!open.unsaved());

    // What a save writes has the file's own outputs and metadata.
    open.type_in(3, "len('KLK3')", " + 1");
    open.s.say("save");
    open.until("the save", |open| !open.unsaved());
    let saved = open.notebook();
    assert_eq!(saved["metadata"]["note"], "second");
    assert!(
        saved["cells"][3]
            .to_string()
            .contains("4 by Jupyter, again")
    );
    assert!(saved["cells"][3].to_string().contains("len('KLK3') + 1"));

    // Another program changes the cell typed in: the caret stays with its
    // text, and ⌘Z takes back the change, then what was typed before it.
    let mine = open.on_disk(CELLS);
    let theirs = mine.replace("len('KLK3') + 1", "# theirs\\nlen('KLK3') + 1");
    assert_ne!(mine, theirs);
    open.outside(CELLS, &theirs);
    open.cell_shows(3, "# theirs");
    open.s.app.wait(Duration::from_millis(300)).unwrap();
    open.s.keys("x", 1);
    open.cell_shows(3, "len('KLK3') + 1x");
    open.s.keys("backspace", 1);
    open.cell_shows(3, "/^len\\('KLK3'\\) \\+ 1$/");
    assert!(!open.unsaved());
    for (key, code, unsaved) in [
        ("mod+z", "/^len\\('KLK3'\\) \\+ 1$/", true),
        ("mod+z", "/^len\\('KLK3'\\)$/", true),
        ("shift+mod+z", "/^len\\('KLK3'\\) \\+ 1$/", true),
        ("shift+mod+z", "# theirs", false),
    ] {
        open.s.app.type_text("id:cell-3", "").unwrap();
        open.s.keys(key, 1);
        open.cell_shows(3, code);
        open.until("theirs or not", |open| {
            open.s.shows("id:cell-3 >> text:# theirs") != unsaved
        });
        assert_eq!(open.unsaved(), unsaved, "{key} to {code}");
    }
    open.outside(CELLS, &mine);
    open.until("as it was", |open| {
        !open.s.shows("id:cell-3 >> text:# theirs")
    });
    assert!(!open.unsaved());

    // A cell run after a change on disk: ⌘Z takes back the change, not the
    // result made since.
    let late = "print('ran', 'TP53', 'late')";
    open.outside(CELLS, &mine.replace(changed, late));
    open.cell_shows(1, late);
    open.s.app.type_text("id:cell-1", "").unwrap();
    open.s.keys("shift+enter", 1);
    let ran = open.s.app.wait_for_within("text:ran TP53 late", RUN);
    ran.unwrap();
    for (key, code, edited) in [
        ("mod+z", changed, 1),
        ("shift+mod+z", late, 0),
        ("mod+z", changed, 1),
    ] {
        open.s.app.type_text("id:cell-1", "").unwrap();
        open.s.keys(key, 1);
        open.cell_shows(1, code);
        assert!(open.s.shows("text:ran TP53 late"), "lost by {key}");
        assert_eq!(open.edited(), edited, "{key}");
    }
    open.s.say("save");
    open.until("the save after ⌘Z", |open| !open.unsaved());
    let saved = &open.notebook()["cells"][1];
    assert!(saved["source"].to_string().contains("again"), "{saved}");
    assert!(open.s.shows("text:ran TP53 late"));

    // Only its outputs changed, beside unsaved text: said, under the bar,
    // and Keep Mine writes over them.
    open.type_in(0, "gene = 'MYC'", "  # mine");
    let theirs = [
        cell("zero", "gene = 'MYC'", "theirs\n"),
        cell("one", changed, ""),
        cell("two", egfr, ""),
        cell("three", "len('KLK3') + 1", "5 by Jupyter\n"),
    ];
    open.outside(CELLS, &notebook(&theirs, "theirs"));
    open.told("genes.ipynb changed on disk.");
    open.under_the_bar();
    open.cell_shows(0, "gene = 'MYC'  # mine");
    open.press("id:on-disk-keep");
    open.quiet();
    assert!(open.unsaved());
    open.s.say("save");
    open.until("mine saved", |open| {
        open.notebook()["metadata"]["note"] == "second"
    });

    // Reload, and ⌘Z.
    open.type_in(0, "gene = 'MYC'  # mine", ", too");
    open.outside(CELLS, &notebook(&theirs, "theirs"));
    open.press("id:on-disk-reload");
    open.quiet();
    open.s.wait_for("text:/5 by Jupyter/");
    open.cell_shows(0, "gene = 'MYC'");
    assert!(!open.unsaved());
    open.s.app.type_text("id:cell-0", "").unwrap();
    open.s.keys("mod+z", 1);
    open.cell_shows(0, "gene = 'MYC'  # mine, too");
    assert!(open.unsaved());
    open.s.say("save");
    open.until("saved after ⌘Z", |open| !open.unsaved());
    let saved = open.notebook();
    assert_eq!(saved["metadata"]["note"], "second");
    assert!(saved["cells"][0].to_string().contains("# mine, too"));

    // What is typed, written by another program too: nothing is unsaved,
    // and the caret stays.
    open.type_in(1, changed, "#");
    let same = open.on_disk(CELLS).replace("'again')", "'again')#");
    assert!(open.unsaved());
    open.outside(CELLS, &same);
    open.until("the same text", |open| !open.unsaved());
    open.stays_quiet();
    open.s.keys("x", 1);
    open.cell_shows(1, &format!("{changed}#x"));
    open.s.keys("backspace", 1);
    assert!(!open.unsaved());

    // No notebook any more: said, and nothing on screen is lost.
    let good = open.on_disk(CELLS);
    open.outside(CELLS, "{\"cells\": [");
    open.told("genes.ipynb changed on disk.");
    open.cell_shows(0, "gene = 'MYC'  # mine, too");
    open.outside(CELLS, &good);
    open.quiet();
    open.stays_quiet();
    assert!(!open.unsaved());
    fs::remove_file(open.path(CELLS)).unwrap();
    open.told("genes.ipynb was deleted on disk.");
    open.press("id:on-disk-close");
    // Its kernel is asked about, as at any closing.
    open.s.wait_for("id:close-card");
    open.s.say("close-answer discard");
    let gone = open.s.app.wait_for_gone(&format!("id:close-{CELLS}"), LONG);
    gone.unwrap();
}

#[test]
fn open_documents_follow_their_files() {
    let Some(exe) = support::sandhilld() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (home, project) = (root.join("home"), root.join("project"));
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&project).unwrap();
    if support::python_kernel(&home).is_none() {
        return;
    }
    let write = |file: &str, text: &str| fs::write(project.join(file), text).unwrap();
    write("other.txt", "nothing here\n");
    write("report.qmd", &report(&["TP53", "EGFR", "KLK3"]));
    write(
        "counts.Rmd",
        "# Counts\r\n\r\n```{r}\r\ncounts <- 1:3\r\n```\r\n\r\nAbout it.\r\n",
    );
    let (s, mut serve) = left::start(&dir, &root, &exe, &project);
    let at = SystemTime::now();
    let mut open = Open { s, project, at };
    a_notebook(&mut open);
    a_page(&mut open);
    r_markdown(&mut open);
    drop(open);
    let _ = serve.kill();
    let _ = serve.wait();
}
