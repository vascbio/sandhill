//! ⌘Z after an earlier version of a notebook is restored brings back the
//! results the restore cleared, and leaves those of cells run since
//! (2026-12-25), as after a change on disk (`documents_on_disk.rs`), with a
//! real Python kernel, a home and a daemon of the test's own:
//!
//! - a cell run since the restore keeps its new result through ⌘Z and ⇧⌘Z;
//!   one not run since has the one it had;
//! - one still at work at the restore shows its whole result after ⌘Z;
//! - cells the version has at other places keep theirs;
//! - on a Quarto page, where an unlabelled chunk is named by its
//!   place, no result shows under other code.
//!
//! The results are made up and name human genes. Skips (with a message)
//! without `sandhilld` or a Python with ipykernel (`SANDHILL_TEST_PYTHON`,
//! else `tests/.venv`).

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use serde_json::json;

use crate::{common, support};

use support::document::{unsaved, write_later};
use support::left::{self, Screen};

const RUN: Duration = Duration::from_secs(120);

struct Open {
    s: Screen,
    project: PathBuf,
}

/// Prints "ran `gene` `how`".
fn code(gene: &str, how: &str) -> String {
    format!("print('ran', '{gene}', '{how}')")
}

fn notebook(cells: &[(&str, String)]) -> String {
    let cell = |(id, source): &(&str, String)| {
        json!({"cell_type": "code", "id": id, "metadata": {}, "execution_count": null,
               "source": source, "outputs": []})
    };
    let nb = json!({"cells": cells.iter().map(cell).collect::<Vec<_>>(),
        "nbformat": 4, "nbformat_minor": 5,
        "metadata": {"kernelspec": {"name": "python3", "language": "python",
                                    "display_name": "Test Python"}}});
    serde_json::to_string_pretty(&nb).unwrap()
}

impl Open {
    fn open(&mut self, file: &str, text: &str) {
        fs::write(self.project.join(file), text).unwrap();
        self.s.say(&format!("open {file}"));
    }

    fn shows(&mut self, index: usize, code: &str) {
        self.s.wait_for(&format!("id:cell-{index} >> text:{code}"));
    }

    fn run(&mut self, index: usize) {
        let cell = format!("id:cell-{index}");
        self.s.app.type_text(&cell, "").unwrap();
        self.s.keys("shift+enter", 1);
    }

    fn ran(&mut self, result: &str) {
        let shown = format!("text:ran {result}");
        let ran = self.s.app.wait_for_within(&shown, RUN);
        ran.unwrap_or_else(|err| panic!("{result}: {err}"));
    }

    /// Replaces the code of cell `index`.
    fn write(&mut self, index: usize, code: &str) {
        let cell = format!("id:cell-{index}");
        self.s.app.type_text(&cell, "").unwrap();
        self.s.keys("mod+a", 1);
        self.s.app.type_text(&cell, code).unwrap();
        self.shows(index, code);
    }

    fn save(&mut self, file: &str) {
        self.s.say("save");
        let (checks, sent) = (self.s.checks.clone(), &mut self.s.sent);
        support::wait_outside(&mut self.s.app, "the save", RUN, || {
            !unsaved(&checks, sent, file)
        });
    }

    /// Restores the version `file` was opened with.
    fn restore(&mut self, file: &str) {
        self.s.say(&format!("history {file}"));
        self.s.wait_for("text:Opened >> nth=0");
        // The newest first.
        let opened = self.s.app.screen().count("text:Opened").unwrap();
        let first = format!("text:Opened >> nth={}", opened - 1);
        self.s.app.press(&first).unwrap();
        // The version, not the one it showed first.
        self.s.app.wait(Duration::from_millis(500)).unwrap();
        self.s.app.press("id:history-restore").unwrap();
        self.s.app.wait_for_gone("id:history-restore", RUN).unwrap();
    }

    /// ⌘Z or ⇧⌘Z in cell `index`, which then holds `code`.
    fn undo(&mut self, keys: &str, index: usize, code: &str) {
        let cell = format!("id:cell-{index}");
        self.s.app.type_text(&cell, "").unwrap();
        self.s.keys(keys, 1);
        self.shows(index, code);
        self.s.app.wait(Duration::from_millis(300)).unwrap();
    }

    /// The results on screen, in order: "TP53 once".
    fn results(&self) -> Vec<String> {
        let screen = self.s.app.screen();
        let mut ran: Vec<(f32, String)> = screen
            .texts()
            .iter()
            .flat_map(|text| text.lines())
            .filter_map(|text| text.strip_prefix("ran "))
            .filter_map(|text| Some((self.s.at(&format!("text:ran {text}"))?[0], text.to_owned())))
            .collect();
        ran.sort_by(|a, b| a.0.total_cmp(&b.0));
        ran.into_iter().map(|(_, text)| text).collect()
    }

    fn edited(&self) -> usize {
        self.s.app.screen().count("id:edited-since-run").unwrap()
    }
}

/// ⌘Z of a restore after its cells ran, or not.
fn a_notebook(open: &mut Open) {
    const FILE: &str = "genes.ipynb";
    let (once, again) = (code("TP53", "once"), code("TP53", "again"));
    let (early, late) = (
        code("MYC", "early"),
        format!("import time; time.sleep(3); {}", code("MYC", "late")),
    );
    let cells = [
        ("one", once.clone()),
        ("two", code("EGFR", "first")),
        ("three", early.clone()),
    ];
    open.open(FILE, &notebook(&cells));
    open.shows(2, &early);
    open.write(0, &again);
    open.write(2, &late);
    for (index, result) in ["TP53 again", "EGFR first"].iter().enumerate() {
        open.run(index);
        open.ran(result);
    }
    open.save(FILE);

    // Cleared where the code changes, and given back.
    open.restore(FILE);
    open.shows(0, &once);
    assert_eq!(open.results(), ["EGFR first"]);
    open.undo("mod+z", 0, &again);
    assert_eq!(open.results(), ["TP53 again", "EGFR first"]);
    open.undo("shift+mod+z", 0, &once);
    assert_eq!(open.results(), ["EGFR first"]);

    // Run since, through each step.
    open.run(0);
    open.ran("TP53 once");
    for (keys, code, edited) in [
        ("mod+z", &again, 1),
        ("shift+mod+z", &once, 0),
        ("mod+z", &again, 1),
    ] {
        open.undo(keys, 0, code);
        assert_eq!(open.results(), ["TP53 once", "EGFR first"], "{keys}");
        assert_eq!(open.edited(), edited, "{keys}");
    }

    // At work when the version is restored, done by ⌘Z.
    open.run(2);
    open.s.app.wait(Duration::from_millis(500)).unwrap();
    open.restore(FILE);
    open.shows(2, &early);
    open.s.app.wait(Duration::from_secs(4)).unwrap();
    open.undo("mod+z", 2, &late);
    assert_eq!(open.results(), ["TP53 once", "EGFR first", "MYC late"]);
    assert_eq!(open.edited(), 1);
}

/// The version has a cell more above: each cell keeps its own result.
fn at_other_places(open: &mut Open) {
    const FILE: &str = "places.ipynb";
    let (one, two) = (("one", code("TP53", "once")), ("two", code("EGFR", "once")));
    let zero = ("zero", "gene = 'KLK3'".to_owned());
    let first = notebook(&[zero, one.clone(), two.clone()]);
    open.open(FILE, &first);
    open.shows(2, &two.1);
    let mut at = SystemTime::now();
    write_later(&open.project.join(FILE), &notebook(&[one, two]), &mut at);
    open.s.app.wait_for_gone("id:cell-2", RUN).unwrap();
    for (index, result) in ["TP53 once", "EGFR once"].iter().enumerate() {
        open.run(index);
        open.ran(result);
    }
    open.restore(FILE);
    open.shows(0, "gene = 'KLK3'");
    assert_eq!(open.results(), ["TP53 once", "EGFR once"]);
}

/// An unlabelled Quarto chunk is named by its place.
fn quarto_page(open: &mut Open) {
    const FILE: &str = "report.qmd";
    let page = |genes: &[&str]| {
        let chunk = |gene: &&str| format!("```{{python}}\n{}\n```\n\n", code(gene, "once"));
        let chunks: String = genes.iter().map(chunk).collect();
        format!("---\njupyter: python3\n---\n\n{chunks}")
    };
    open.open(FILE, &page(&["TP53", "EGFR"]));
    open.s.wait_for("id:quarto-page");
    let mut at = SystemTime::now();
    let now = page(&["MYC", "TP53", "EGFR"]);
    write_later(&open.project.join(FILE), &now, &mut at);
    let myc = "text:print('ran', 'MYC', 'once')";
    let tp53 = "text:print('ran', 'TP53', 'once')";
    open.s.wait_for(myc);
    open.s.wait_for("text:/^#3$/");
    open.s.app.press(myc).unwrap();
    open.s.keys("shift+enter", 1);
    open.ran("MYC once");
    assert_eq!(open.s.app.screen().count("text:/^print/").unwrap(), 3);

    // The first chunk is TP53's there: its result is not MYC's.
    open.restore(FILE);
    open.s.app.wait_for_gone("text:ran MYC once", RUN).unwrap();
    open.s.app.wait_for_gone(myc, RUN).unwrap();
    open.s.app.press(tp53).unwrap();
    open.s.keys("shift+enter", 1);
    open.ran("TP53 once");
    for (keys, back) in [("mod+z", true), ("shift+mod+z", false)] {
        open.s.app.type_text("id:quarto-page", "").unwrap();
        open.s.keys(keys, 1);
        if back {
            open.s.wait_for(myc);
        } else {
            open.s.app.wait_for_gone(myc, RUN).unwrap();
            // The result blocks follow the text after the page rereads it.
            open.s.app.wait_for_gone("text:ran MYC once", RUN).unwrap();
        }
        open.s.wait_for(tp53);
        open.ran("TP53 once");
        if back {
            open.ran("MYC once");
            assert_eq!(open.results(), ["MYC once", "TP53 once"]);
        } else {
            assert_eq!(open.results(), ["TP53 once"]);
        }
    }
}

#[test]
fn results_of_cells_run_since_a_restore_stay() {
    let Some(exe) = support::sandhilld() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    // As the daemon names it (/var is /private/var).
    let root = dir.path().canonicalize().unwrap();
    let (home, project) = (root.join("home"), root.join("restored"));
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&project).unwrap();
    if support::python_kernel(&home).is_none() {
        return;
    }
    fs::write(project.join("other.txt"), "nothing here\n").unwrap();
    let (s, mut serve) = left::start(&dir, &root, &exe, &project);
    let mut open = Open { s, project };
    a_notebook(&mut open);
    at_other_places(&mut open);
    quarto_page(&mut open);
    drop(open);
    let _ = serve.kill();
    let _ = serve.wait();
}
