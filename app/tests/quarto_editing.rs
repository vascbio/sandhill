//! Writing and running code in a Quarto page (`docs/design/quarto-page-plan.md`,
//! phase 2), with a real Python kernel, stand-ins for the Python language
//! servers (`fixtures/language-server.py`), and a home and a daemon of the
//! test's own:
//!
//! - ⌘↵ runs the statement at the caret, or the selection, with its result
//!   under the chunk and the lines it ran named, three of them before the
//!   kernel has started too; between the chunks it is the editor's own key;
//! - ⋯ runs the chunks above or from here down, and folds a result; the fold
//!   arrow hides a chunk's results with its lines;
//! - Insert Chunk, taken back by one ⌘Z;
//! - the outline, from the whole text;
//! - completion, the signature hint, the explanation box, F1 and problems in
//!   a chunk, and none of them in the text around it or in a chunk of
//!   another language.
//!
//! Skips (with a message) without `sandhilld` or a Python with ipykernel
//! (`SANDHILL_TEST_PYTHON`, else `tests/.venv`).

#![cfg(target_os = "macos")]

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::left::{self, LONG, Screen};

const RUN: Duration = Duration::from_secs(120);

const REPORT: &str = r##"---
title: "Gene counts"
jupyter: python3
---

# Counts

Counts of three genes (made up,

```{python}
#| label: counts
counts = [3, 8, 5]
total = sum(
    counts
)
print("total:", total)
```

Between the chunks.

```{python}
#| label: top
name = "undefined_gene"
print("top:", max(counts))
```

```{r}
#| label: in-r
undefined_gene <- summary(
```

## The end
"##;

const PAGE: &str = "id:quarto-page";

struct Page {
    s: Screen,
}

impl Page {
    fn text(&mut self) -> String {
        self.s.doc().text
    }

    /// The caret on `line`, `column` units in, by keys.
    fn go_to(&mut self, line: &str, column: usize) {
        let text = self.text();
        let row = text.lines().position(|l| l == line);
        let row = row.unwrap_or_else(|| panic!("no line {line:?} in {text}"));
        self.s.app.type_text(PAGE, "").unwrap();
        self.s.keys("mod+up", 1);
        self.s.keys("down", row);
        self.s.keys("right", column);
    }

    fn type_text(&mut self, text: &str) {
        self.s.app.type_text(PAGE, text).unwrap();
    }

    /// `selector` shows within a run's time.
    fn ran(&mut self, selector: &str) {
        let found = self.s.app.wait_for_within(selector, RUN);
        found.unwrap_or_else(|err| panic!("{err}\n{:?}", self.s.app.screen().texts()));
    }

    fn gone(&mut self, selector: &str) {
        let gone = self.s.app.wait_for_gone(selector, LONG);
        gone.unwrap_or_else(|err| panic!("{err}\n{:?}", self.s.app.screen().texts()));
    }

    fn until(&mut self, what: &str, done: impl Fn(&str) -> bool) {
        let end = Instant::now() + LONG;
        loop {
            let text = self.text();
            if done(&text) {
                return;
            }
            assert!(Instant::now() < end, "{what}: {text}");
            self.s.app.wait(Duration::from_millis(100)).unwrap();
        }
    }

    /// The caret's line now.
    fn line(&mut self) -> String {
        let doc = self.s.doc();
        doc.text.lines().nth(doc.line as usize).unwrap().to_string()
    }

    /// `items` chosen from the ⋯ of the chunk labelled `label`.
    fn choose(&mut self, label: &str, item: &str) {
        let more = format!("id:run-line-{label} >> id:chunk-more");
        self.s.wait_for(&more);
        self.s.app.press(&more).unwrap();
        self.s.app.choose_menu_item(item).unwrap();
    }

    /// Clear All Results.
    fn clear(&mut self) {
        self.s.app.press("id:jump-more").unwrap();
        self.s.app.choose_menu_item("Clear All Results").unwrap();
        self.gone("id:result-counts-0");
        self.gone("id:result-top-0");
    }
}

fn start(dir: &common::TempDir, exe: &Path) -> Option<(Page, std::process::Child)> {
    let root = dir.path().canonicalize().unwrap();
    let (home, project) = (root.join("home"), root.join("project"));
    let bin = project.join(".venv/bin");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&bin).unwrap();
    let python = support::python_kernel(&home)?;
    for server in ["ty", "ruff"] {
        common::write_python_script(
            &bin.join(server),
            &python,
            include_str!("fixtures/language-server.py"),
        );
    }
    fs::write(project.join("other.txt"), "nothing here\n").unwrap();
    fs::write(project.join("report.qmd"), REPORT).unwrap();
    let (s, serve) = left::start(dir, &root, exe, &project);
    let mut page = Page { s };
    page.s.app.press("text:report.qmd").unwrap();
    page.s.wait_for("id:run-line-counts");
    Some((page, serve))
}

/// ⌘↵, ⋯ and the folds.
fn runs(page: &mut Page) {
    // Three statements sent while the kernel is still to start: each runs,
    // in order, and the last one's result stands.
    page.go_to("counts = [3, 8, 5]", 0);
    page.s.keys("mod+enter", 3);
    page.ran("id:result-counts-0 >> text:total: 16");
    assert_eq!(page.line(), "print(\"total:\", total)");
    page.s.wait_for("id:run-line-counts >> text:Line 16");
    assert!(!page.s.shows("id:edited-since-run"));
    // A statement over several lines, from any of them.
    page.go_to("    counts", 2);
    page.s.keys("mod+enter", 1);
    page.ran("id:run-line-counts >> text:Lines 13–15");
    page.gone("id:result-counts-0");
    assert_eq!(page.line(), "print(\"total:\", total)");
    // The lines follow the chunk.
    page.go_to("Between the chunks.", 0);
    page.s.keys("mod+enter", 1);
    page.until("⌘↵ between the chunks", |text| {
        text == REPORT.replace("the chunks.\n", "the chunks.\n\n")
    });
    page.s.keys("mod+z", 1);
    page.go_to("# Counts", 0);
    page.type_text("\n\n");
    page.s.wait_for("id:run-line-counts >> text:Lines 15–17");
    page.s.keys("mod+z", 20);
    page.until("everything taken back", |text| text == REPORT);
    page.s.wait_for("id:run-line-counts >> text:Lines 13–15");
    // Also when the chunk itself grew above them, but not once they changed.
    page.go_to("counts = [3, 8, 5]", 0);
    page.type_text("\n");
    page.s.wait_for("id:run-line-counts >> text:Lines 14–16");
    page.s.keys("mod+z", 20);
    page.until("everything taken back", |text| text == REPORT);
    page.go_to("    counts", 10);
    page.type_text(" ");
    page.gone("id:run-line-counts >> text:Lines 13–15");
    page.s.keys("mod+z", 20);
    page.until("everything taken back", |text| text == REPORT);
    // A selection runs as it is, and the caret stays.
    page.go_to("print(\"top:\", max(counts))", 14);
    page.s.keys("shift+right", "max(counts)".len());
    page.s.keys("mod+enter", 1);
    page.ran("id:result-top-0 >> text:8");
    page.s.wait_for("id:run-line-top >> text:Line 24");

    // ⋯: the chunks above, then this one and those below.
    page.clear();
    page.choose("in-r", "Run Chunks Above");
    page.ran("id:result-counts-0 >> text:total: 16");
    page.ran("id:result-top-0 >> text:top: 8");
    assert!(!page.s.shows("id:result-in-r-0"));
    page.clear();
    page.choose("top", "Run This Chunk and Below");
    page.ran("id:result-top-0 >> text:top: 8");
    page.ran("id:run-line-in-r >> text:/^failed after/");
    assert!(!page.s.shows("id:result-counts-0"));

    // Folded to its run line, and shown again.
    page.choose("top", "Fold Result");
    page.gone("id:result-top-0");
    page.s.wait_for("id:run-line-top >> id:chunk-unfold");
    page.s.app.press("id:chunk-unfold").unwrap();
    page.s.wait_for("id:result-top-0 >> text:top: 8");
    page.gone("id:chunk-unfold");
    page.choose("top", "Fold Result");
    page.gone("id:result-top-0");
    page.choose("top", "Unfold Result");
    page.s.wait_for("id:result-top-0");
    // The fold arrow: the chunk's lines, and its results with them.
    page.go_to("```{python}", 0);
    page.go_to("#| label: top", 0);
    page.s.keys("cmd+alt+[", 1);
    page.gone("id:run-line-top");
    page.gone("id:result-top-0");
    page.s.wait_for("id:run-line-counts");
    page.s.keys("cmd+alt+]", 1);
    page.s.wait_for("id:result-top-0 >> text:top: 8");
    page.until("nothing typed", |text| text == REPORT);
}

/// Insert Chunk and the outline.
fn shapes(page: &mut Page) {
    let new = "Between the chunks.\n\n```{python}\n\n```\n\n```{python}\n#| label: top";
    let with = REPORT.replace("Between the chunks.\n\n```{python}\n#| label: top", new);
    page.go_to("Between the chunks.", 4);
    page.s.keys("alt+mod+i", 1);
    page.until("Insert Chunk", |text| text == with);
    let doc = page.s.doc();
    let above = doc.text.lines().nth(doc.line as usize - 1).unwrap();
    assert_eq!((page.line().as_str(), above), ("", "```{python}"));
    page.s.keys("mod+z", 1);
    page.until("one ⌘Z", |text| text == REPORT);
    page.s.app.press("id:jump-more").unwrap();
    page.s.app.choose_menu_item("Insert Chunk").unwrap();
    page.until("Insert Chunk in ⋯", |text| text != REPORT);
    page.s.keys("mod+z", 1);
    page.until("one ⌘Z", |text| text == REPORT);

    page.s.app.press("id:outline-button").unwrap();
    for title in ["Counts", "counts", "top", "in-r"] {
        page.s.wait_for(&format!("id:outline-{title}"));
    }
    page.s.app.press("id:outline-The end").unwrap();
    page.gone("id:outline-popup");
    assert_eq!(page.line(), "## The end");
}

/// Completion, the signature hint, the explanation box, F1 and problems.
fn language(page: &mut Page) {
    // The problem is in the Python chunk, not in R's, and stays at its word
    // when the page above it grows.
    let marked = "text:Undefined name in Python";
    for _ in 0..2 {
        page.s.app.hover("text:name = \"undefined_gene\"").unwrap();
        page.s.wait_for(marked);
        page.s.app.hover("text:undefined_gene <- summary(").unwrap();
        page.gone(marked);
        page.go_to("Between the chunks.", 0);
        page.type_text("\n");
        page.s.app.wait(Duration::from_millis(900)).unwrap();
    }
    page.s.keys("mod+z", 2);
    page.until("the lines taken back", |text| text == REPORT);

    // Completion replaces the name typed in its chunk and nothing else.
    page.go_to("print(\"top:\", max(counts))", 24);
    page.s.keys("tab", 1);
    page.s.wait_for("text:counts_checked");
    page.s.keys("enter", 1);
    page.until("the completion", |text| {
        text == REPORT.replace("max(counts)", "max(counts_checked)")
    });
    page.s.keys("mod+z", 1);
    page.until("one ⌘Z", |text| text == REPORT);
    // In the text around the chunks Tab offers nothing.
    page.go_to("# Counts", 8);
    page.s.keys("tab", 1);
    page.s.app.wait(Duration::from_millis(1500)).unwrap();
    assert!(!page.s.shows("text:Counts_checked"));
    page.s.keys("mod+z", 1);
    page.until("the tab taken back", |text| text == REPORT);

    // The signature hint goes when the caret leaves the chunk.
    let hint = "id:signature-hint";
    page.go_to("name = \"undefined_gene\"", 23);
    page.type_text("\nmade_up(");
    page.s.wait_for(hint);
    page.type_text("3, ");
    page.go_to("Between the chunks.", 5);
    page.gone(hint);
    page.type_text("(as made_up(");
    page.s.app.wait(Duration::from_millis(1500)).unwrap();
    assert!(!page.s.shows(hint), "a hint between the chunks");
    page.s.keys("mod+z", 20);
    page.until("everything taken back", |text| text == REPORT);

    // The explanation box: the name's own, and none for R's.
    let row = |line: &str| REPORT.lines().position(|l| l == line).unwrap();
    page.go_to("# Counts", 0);
    let total = row("total = sum(");
    page.s.say(&format!("hover 0 {total} 2"));
    page.s.wait_for("id:hover-box >> text:total is made up");
    let r = row("undefined_gene <- summary(");
    page.s.say(&format!("hover 0 {r} 2"));
    page.gone("id:hover-box");
    page.s.app.wait(Duration::from_millis(3500)).unwrap();
    assert!(!page.s.shows("id:hover-box"));

    // A new line lines up under a call's argument in a chunk, not in text.
    page.go_to("print(\"top:\", max(counts))", 13);
    page.s.keys("enter", 1);
    page.until("the argument's line", |text| {
        text.contains("print(\"top:\",\n       max(counts))\n")
    });
    page.s.keys("mod+z", 1);
    page.go_to("Counts of three genes (made up,", 31);
    page.s.keys("enter", 1);
    page.type_text("x");
    page.until("a line of text", |text| text.contains("(made up,\nx\n"));
    page.s.keys("mod+z", 20);
    page.until("everything taken back", |text| text == REPORT);

    // F1: Help on the name, from the kernel of the chunk's language.
    page.go_to("print(\"top:\", max(counts))", 16);
    page.s.keys("f1", 1);
    page.ran(r"text:/^max\(iterable/");
    page.go_to("undefined_gene <- summary(", 20);
    page.s.keys("f1", 1);
    page.s
        .wait_for("text:Choose an R kernel in the Console to read Help.");
}

#[test]
fn code_is_written_and_run_in_a_quarto_page() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let Some((mut page, mut serve)) = start(&dir, &exe) else {
        eprintln!("skipping: the test Python cannot import ipykernel");
        return;
    };
    runs(&mut page);
    shapes(&mut page);
    language(&mut page);
    let saved = dir.path().join("project/report.qmd");
    assert_eq!(fs::read_to_string(saved).unwrap(), REPORT);

    drop(page);
    let _ = serve.kill();
    let _ = serve.wait();
}
