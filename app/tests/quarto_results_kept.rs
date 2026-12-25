//! The results of a Quarto page stay with their own chunks through saving,
//! closing and opening again (`docs/design/done/quarto-page-plan.md`, phase 2:
//! ids moved on save, results of deleted chunks let go on close), with a
//! real Python kernel, a home and a daemon of the test's own.
//!
//! The chunks have no labels, so each one's id is its place, `chunk-1`,
//! `chunk-2`…, and changes as chunks are written above it. What a page
//! shows is checked, and what the results folder keeps:
//!
//! - two chunks run, one written above them, saved and opened again;
//! - the same with the new chunk run under the first one's old id;
//! - one deleted and saved, taken back with ⌘Z, deleted for good;
//! - one deleted and the tab closed without saving: nothing is let go;
//! - an older version restored from File History;
//! - the file renamed, open and closed, to `.Rmd` and back, and by another
//!   program;
//! - a file with Windows line ends, saved with every one of them.
//!
//! The results are made up and name human genes. Skips (with a message)
//! without `sandhilld` or a Python with ipykernel (`SANDHILL_TEST_PYTHON`,
//! else `tests/.venv`).

#![cfg(target_os = "macos")]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use nsh_core::PasteEvent;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::left::{self, LONG, Screen};

const RUN: Duration = Duration::from_secs(120);

fn chunk(gene: &str) -> String {
    format!("```{{python}}\nprint('ran', '{gene}')\n```\n")
}

/// A page with a chunk for each gene, text before each and at its end.
fn page(genes: &[&str]) -> String {
    let mut text = "---\njupyter: python3\n---\n\n".to_string();
    for gene in genes {
        text += &format!("About {gene}.\n\n{}\n", chunk(gene));
    }
    text + "The end.\n"
}

struct Page<'a> {
    s: &'a mut Screen,
    path: PathBuf,
    file: String,
}

impl<'a> Page<'a> {
    fn of(s: &'a mut Screen, project: &Path, file: &str) -> Self {
        Page {
            s,
            path: project.join(file),
            file: file.to_string(),
        }
    }

    fn text(&self) -> String {
        fs::read_to_string(&self.path).unwrap()
    }

    fn open(&mut self) {
        if self.file.contains('/') {
            self.s.say(&format!("open {}", self.file));
        } else {
            self.s.app.press(&format!("text:{}", self.file)).unwrap();
        }
        self.s.wait_for("id:quarto-page >> text:/^About / >> nth=0");
        self.s.wait_for("id:chunk-run >> nth=0");
    }

    /// Closes the tab, with `answer` where it asks (about the kernel, which
    /// goes on, and about what isn't saved).
    fn close(&mut self, answer: &str) {
        let tab = format!("id:close-{}", self.file);
        self.s.app.press(&tab).unwrap();
        self.until("the tab closed", |page| {
            page.s.shows("id:close-card") || !page.s.shows("id:quarto-page")
        });
        if self.s.shows("id:close-card") {
            self.s.app.press(answer).unwrap();
        }
        self.s.app.wait_for_gone("id:quarto-page", LONG).unwrap();
    }

    /// Renames it in Files, open or closed.
    fn rename(&mut self, name: &str) {
        let open = self.s.shows("id:quarto-page");
        self.s.rename(&self.file, name);
        self.s.lists(name, &self.file);
        self.path.set_file_name(name);
        self.file = name.to_string();
        if open {
            self.s.wait_for(&format!("id:file-tab-{name}"));
            self.s.wait_for("id:quarto-page >> text:/^About / >> nth=0");
        }
    }

    /// The caret to the start of the line that is `line`, by keys.
    fn go_to(&mut self, line: &str) {
        let doc = self.s.doc().text;
        let row = doc.lines().position(|l| l == line);
        let row = row.unwrap_or_else(|| panic!("no line {line:?} in {doc}"));
        self.s.app.type_text("id:quarto-page", "").unwrap();
        self.s.keys("mod+up", 1);
        self.s.keys("down", row);
    }

    fn paste(&mut self, text: &str) {
        let text = PasteEvent::new(text.to_string());
        self.s.app.paste("id:quarto-page", &text).unwrap();
    }

    /// Runs the chunk of `gene` with ⇧↵ and waits for its result.
    fn run(&mut self, gene: &str) {
        self.go_to(&format!("print('ran', '{gene}')"));
        self.s.keys("shift+enter", 1);
        let ran = format!("text:ran {gene}");
        let found = self.s.app.wait_for_within(&ran, RUN);
        found.unwrap_or_else(|err| panic!("{gene} never ran: {err}"));
        // Its run is over.
        self.kept(&format!("{gene}'s run"), |kept| {
            kept.values().any(|v| v == gene)
        });
    }

    /// Deletes the chunk of `gene`.
    fn delete(&mut self, gene: &str) {
        self.go_to(&format!("print('ran', '{gene}')"));
        self.s.keys("up", 1);
        self.s.keys("shift+down", 3);
        self.s.keys("backspace", 1);
        let shown = format!("text:ran {gene}");
        self.s.app.wait_for_gone(&shown, LONG).unwrap();
    }

    fn save(&mut self) {
        let wanted = self.s.doc().text;
        self.s.keys("mod+s", 1);
        self.until("the save", |page| page.text() == wanted);
    }

    fn until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let end = Instant::now() + LONG;
        while !done(self) {
            assert!(Instant::now() < end, "{what}: never; {:?}", self.results());
            self.s.app.wait(Duration::from_millis(100)).unwrap();
        }
    }

    fn until_text(&mut self, what: &str, wanted: &str) {
        let end = Instant::now() + LONG;
        while self.s.doc().text != wanted {
            assert!(Instant::now() < end, "{what}: never");
            self.s.app.wait(Duration::from_millis(100)).unwrap();
        }
    }

    /// What the results folder keeps: each id's gene.
    fn results(&self) -> BTreeMap<String, String> {
        let name = self.path.file_name().unwrap().to_string_lossy();
        let folder = self.path.with_file_name(format!(".{name}.out"));
        let index = fs::read_to_string(folder.join("index.json")).unwrap_or_default();
        let index: serde_json::Value = serde_json::from_str(&index).unwrap_or_default();
        let cells = index["cells"].as_object().cloned().unwrap_or_default();
        cells
            .into_iter()
            .map(|(id, cell)| {
                let out = cell["outputs"][0]["text"].as_str().unwrap_or("nothing");
                (id, out.trim().trim_start_matches("ran ").to_string())
            })
            .collect()
    }

    fn kept(&mut self, what: &str, done: impl Fn(&BTreeMap<String, String>) -> bool) {
        self.until(what, |page| done(&page.results()));
    }

    /// The folder keeps `genes` under their places now, and nothing else.
    fn keeps(&mut self, what: &str, genes: &[(usize, &str)]) {
        let wanted: BTreeMap<String, String> = genes
            .iter()
            .map(|(n, gene)| (format!("chunk-{n}"), gene.to_string()))
            .collect();
        self.kept(what, |kept| *kept == wanted);
    }

    /// Down the page: each gene's code, then its own result.
    fn under_their_code(&mut self, genes: &[&str]) {
        let mut last = 0.0;
        for gene in genes {
            for text in [format!("print('ran', '{gene}')"), format!("ran {gene}")] {
                let at = self.s.at(&format!("text:{text}")).unwrap()[0];
                assert!(at > last, "{text} is not where it belongs");
                last = at;
            }
        }
    }

    /// Just opened: the chunk at each place shows its own gene's result, and
    /// those at `empty` none.
    fn shows(&mut self, genes: &[(usize, &str)], empty: &[usize]) {
        for (n, gene) in genes {
            self.s
                .wait_for(&format!("id:result-chunk-{n}-0 >> text:ran {gene}"));
        }
        for n in empty {
            self.s.wait_for(&format!("id:run-line-chunk-{n}"));
            let result = format!("id:result-chunk-{n}-0");
            assert!(!self.s.shows(&result), "chunk {n} shows a result");
        }
    }
}

#[test]
fn results_stay_with_their_own_chunks() {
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
    fs::write(project.join("other.txt"), "nothing here\n").unwrap();
    let genes = ["TP53", "EGFR", "KLK3"];
    let crlf = page(&["TP53", "EGFR"]).replace('\n', "\r\n");
    fs::write(project.join("above.qmd"), page(&["TP53", "EGFR"])).unwrap();
    fs::write(project.join("reused.Rmd"), page(&["TP53"])).unwrap();
    fs::write(project.join("deleted.qmd"), page(&genes)).unwrap();
    fs::write(project.join("restored.qmd"), page(&["TP53", "EGFR"])).unwrap();
    fs::write(project.join("renamed.qmd"), page(&["TP53", "EGFR"])).unwrap();
    fs::write(project.join("windows.qmd"), &crlf).unwrap();
    fs::create_dir(project.join("one")).unwrap();
    fs::write(project.join("one/inside.qmd"), page(&["TP53", "EGFR"])).unwrap();
    let (mut screen, mut serve) = left::start(&dir, &root, &exe, &project);

    // Two chunks run, and one written above them.
    let mut page = Page::of(&mut screen, &project, "above.qmd");
    page.open();
    page.run("TP53");
    page.run("EGFR");
    page.go_to("About TP53.");
    page.paste(&format!("{}\n", chunk("MYC")));
    page.save();
    page.keeps("moved on save", &[(2, "TP53"), (3, "EGFR")]);
    page.close("id:save-save");
    page.open();
    page.shows(&[(2, "TP53"), (3, "EGFR")], &[1]);
    page.close("id:save-save");

    // The new chunk runs under the id the first one had.
    let mut page = Page::of(&mut screen, &project, "reused.Rmd");
    page.open();
    page.run("TP53");
    page.go_to("About TP53.");
    page.paste(&format!("{}\n", chunk("MYC")));
    page.run("MYC");
    page.save();
    page.keeps("both kept", &[(1, "MYC"), (2, "TP53")]);
    page.close("id:save-save");
    page.open();
    page.shows(&[(1, "MYC"), (2, "TP53")], &[]);
    page.close("id:save-save");

    // The last two run, the first of them deleted.
    let mut page = Page::of(&mut screen, &project, "deleted.qmd");
    page.open();
    page.run("KLK3");
    page.run("EGFR");
    page.delete("EGFR");
    page.save();
    page.until("KLK3's id", |page| {
        page.results()
            .get("chunk-2")
            .is_some_and(|gene| gene == "KLK3")
    });
    // ⌘Z after the save brings it back with its result.
    page.s.keys("mod+z", 1);
    page.s.wait_for("text:ran EGFR");
    page.save();
    page.keeps("back", &[(2, "EGFR"), (3, "KLK3")]);
    page.close("id:save-save");
    page.open();
    page.shows(&[(2, "EGFR"), (3, "KLK3")], &[1]);

    // Deleted and closed without saving, the file still has it.
    page.delete("EGFR");
    page.close("id:save-discard");
    page.keeps("nothing let go", &[(2, "EGFR"), (3, "KLK3")]);
    page.open();
    page.shows(&[(2, "EGFR"), (3, "KLK3")], &[1]);

    // Deleted for good: its result goes when the page closes, not before.
    page.delete("EGFR");
    page.save();
    page.until("KLK3's id", |page| {
        page.results()
            .get("chunk-2")
            .is_some_and(|gene| gene == "KLK3")
    });
    let kept = page.results();
    assert!(kept.values().any(|gene| gene == "EGFR"), "{kept:?}");
    page.close("id:save-save");
    page.keeps("let go", &[(2, "KLK3")]);
    page.open();
    page.shows(&[(2, "KLK3")], &[1]);
    page.close("id:save-save");

    // An older version restored from File History over chunks written since.
    let mut page = Page::of(&mut screen, &project, "restored.qmd");
    page.open();
    page.run("TP53");
    page.run("EGFR");
    page.go_to("About TP53.");
    page.paste(&format!("{}\n", chunk("MYC")));
    page.run("MYC");
    page.save();
    page.keeps("three", &[(1, "MYC"), (2, "TP53"), (3, "EGFR")]);
    page.s.say("history restored.qmd");
    page.s.wait_for("text:Opened >> nth=0");
    page.s.app.press("text:Opened >> nth=0").unwrap();
    // The version, not the one it showed first.
    page.s.app.wait(Duration::from_millis(500)).unwrap();
    page.s.app.press("id:history-restore").unwrap();
    let before = crate::page(&["TP53", "EGFR"]);
    page.until("the restore", |page| page.s.shows("id:quarto-page"));
    page.until_text("the older version", &before);
    page.s.app.wait_for_gone("text:ran MYC", LONG).unwrap();
    page.shows(&[(1, "TP53"), (2, "EGFR")], &[]);
    page.save();
    page.close("id:save-save");
    page.keeps("the older version's", &[(1, "TP53"), (2, "EGFR")]);
    page.open();
    page.shows(&[(1, "TP53"), (2, "EGFR")], &[]);
    page.close("id:save-save");

    // Renamed while open: the results on screen stay, what runs after it is
    // kept with them under the new name, and all are there later.
    let mut page = Page::of(&mut screen, &project, "renamed.qmd");
    page.open();
    page.run("TP53");
    page.rename("after.qmd");
    page.shows(&[(1, "TP53")], &[2]);
    page.go_to("About TP53.");
    page.paste(&format!("{}\n", chunk("MYC")));
    page.run("MYC");
    page.under_their_code(&["MYC", "TP53"]);
    page.save();
    page.close("id:save-save");
    page.open();
    let ran = [(1, "MYC"), (2, "TP53")];
    page.shows(&ran, &[3]);
    page.keeps("under the new name", &ran);
    // To the other ending while open, which opens it anew.
    page.rename("after.Rmd");
    page.shows(&ran, &[3]);
    page.close("id:save-save");
    // Closed, back again; a new file with the name it had is empty.
    page.rename("again.qmd");
    fs::write(project.join("after.Rmd"), crate::page(&["EGFR"])).unwrap();
    page.open();
    page.shows(&ran, &[3]);
    page.close("id:save-save");
    let mut new = Page::of(&mut screen, &project, "after.Rmd");
    new.s.app.press("id:refresh-files").unwrap();
    new.open();
    new.shows(&[], &[1]);
    new.close("id:save-save");
    // The new one takes the name of a file deleted since, whose results
    // are kept apart, and said to be.
    fs::remove_file(project.join("again.qmd")).unwrap();
    new.rename("again.qmd");
    new.s
        .wait_for("text:/kept apart, in .again \\(earlier\\).qmd.out/");
    new.open();
    new.shows(&[], &[1]);
    new.close("id:save-save");
    let mut earlier = Page::of(&mut screen, &project, "again (earlier).qmd");
    earlier.keeps("the earlier file's", &ran);
    // Its folder renamed while it is open.
    let mut page = Page::of(&mut screen, &project, "one/inside.qmd");
    page.open();
    page.run("TP53");
    page.s.rename("one", "two");
    page.s.lists("two/", "one/");
    let mut page = Page::of(&mut screen, &project, "two/inside.qmd");
    page.shows(&[(1, "TP53")], &[2]);
    page.close("id:save-save");
    page.open();
    page.shows(&[(1, "TP53")], &[2]);
    page.keeps("in the renamed folder", &[(1, "TP53")]);
    page.close("id:save-save");
    // Renamed by another program while it is closed.
    fs::rename(project.join("above.qmd"), project.join("finder.Rmd")).unwrap();
    let mut page = Page::of(&mut screen, &project, "finder.Rmd");
    page.s.app.press("id:refresh-files").unwrap();
    page.open();
    page.shows(&[(2, "TP53"), (3, "EGFR")], &[1]);
    page.keeps("after another program's", &[(2, "TP53"), (3, "EGFR")]);
    page.close("id:save-save");
    // The same, with a new file under the old name before it was opened:
    // the results stay with the name. One shows under code that continues
    // its own, and says so; under quite other code none does.
    let inside = project.join("two/inside.qmd");
    fs::rename(&inside, project.join("two/moved.qmd")).unwrap();
    fs::write(&inside, crate::page(&["BRCA1", "EGFR"])).unwrap();
    let mut page = Page::of(&mut screen, &project, "two/inside.qmd");
    page.open();
    page.shows(&[], &[1, 2]);
    page.close("id:save-save");
    let edited = crate::page(&["TP53", "EGFR"]).replace("'TP53')", "'TP53', 'BRCA1')");
    fs::write(&inside, edited).unwrap();
    page.open();
    page.shows(&[(1, "TP53")], &[2]);
    page.s
        .wait_for("id:run-line-chunk-1 >> id:edited-since-run");
    page.close("id:save-save");

    // Windows line ends: only what was typed changes.
    let mut page = Page::of(&mut screen, &project, "windows.qmd");
    page.open();
    page.run("EGFR");
    page.go_to("About EGFR.");
    page.s.app.type_text("id:quarto-page", "All ").unwrap();
    page.s.keys("mod+s", 1);
    let typed = crlf.replace("About EGFR.", "All About EGFR.");
    page.until("the save", |page| page.text() != crlf);
    assert_eq!(page.text(), typed);
    page.close("id:save-save");
    page.open();
    page.shows(&[(2, "EGFR")], &[1]);

    drop(screen);
    let _ = serve.kill();
    let _ = serve.wait();
}
