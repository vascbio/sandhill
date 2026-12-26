//! An R Markdown page with a real R kernel (`docs/design/done/quarto-page-plan.md`,
//! phase 2): `.Rmd` is as good as `.qmd`, and R as Python
//! (`quarto_editing.rs`). Ark answers for the chunks, options and labels in
//! the fence included:
//!
//! - ⌘↵ runs the statement at the caret, a pipe over several lines whole;
//! - problems, completion, the signature hint, the explanation box and F1 in
//!   a chunk;
//! - ⌥- types ` <- ` in a chunk and what the Mac types in the text;
//! - a result folded is folded when another tab was in front, and the caret,
//!   the unsaved text and ⌘Z are as they were;
//! - Run All, pressed before anybody noticed that R had stopped, starts it
//!   again and runs every chunk there.
//!
//! The counts are made up and name human genes. Skips (with a message)
//! without `sandhilld`, or R with Ark.

use std::fs;
use std::time::{Duration, Instant};

use sandhill_proto::{Call, SessionInfo, SessionRuns, SessionStatus};

use crate::{common, support};

use support::guide_world::try_call;
use support::left::{self, LONG, Screen};
use support::recovery::signal_those;

const RUN: Duration = Duration::from_secs(120);
const PAGE: &str = "id:quarto-page";

const REPORT: &str = "---
title: Counts
---

Counts of three genes, made up.

```{r counts, echo=FALSE}
counts <- c(TP53 = 3, EGFR = 8, KLK3 = 5)
sorted <- counts |>
  sort() |>
  rev()
head(names(sorted),
  3)
```

```{r}
countz
```

The end.
";

fn text_until(s: &mut Screen, what: &str, done: impl Fn(&str) -> bool) {
    let end = Instant::now() + LONG;
    loop {
        let text = s.doc().text;
        if done(&text) {
            return;
        }
        assert!(Instant::now() < end, "{what}: {text}");
        s.app.wait(Duration::from_millis(100)).unwrap();
    }
}

fn ran(s: &mut Screen, selector: &str) {
    let found = s.app.wait_for_within(selector, RUN);
    found.unwrap_or_else(|err| panic!("{err}\n{:?}", s.app.screen().texts()));
}

/// The caret on `line`, `column` units in, by keys.
fn go_to(s: &mut Screen, line: &str, column: usize) {
    let text = s.doc().text;
    let row = text.lines().position(|l| l == line);
    let row = row.unwrap_or_else(|| panic!("no line {line:?} in {text}"));
    s.app.type_text(PAGE, "").unwrap();
    s.keys("mod+up", 1);
    s.keys("down", row);
    s.keys("right", column);
}

#[test]
fn an_r_markdown_page_is_written_and_run() {
    let (Some(exe), Some(ark)) = (support::sandhilld(), support::ark()) else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (home, project) = (root.join("home"), root.join("project"));
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&project).unwrap();
    support::write_kernelspec(
        &home.join("jupyter"),
        "page-test-ark",
        serde_json::json!({"argv": [ark, "--connection_file", "{connection_file}",
                                    "--session-mode", "notebook"],
                           "display_name": "Page Test R", "language": "R",
                           "env": {"RUST_LOG": "error"}}),
    );
    fs::write(project.join("other.txt"), "nothing here\n").unwrap();
    let report = REPORT.replace("title: Counts", "title: Counts\njupyter: page-test-ark");
    fs::write(project.join("counts.Rmd"), &report).unwrap();
    let (mut s, mut serve) = left::start(&dir, &root, &exe, &project);
    s.app.press("text:counts.Rmd").unwrap();
    s.wait_for("id:run-line-counts");

    // Statement by statement, the pipe from its middle.
    go_to(&mut s, "counts <- c(TP53 = 3, EGFR = 8, KLK3 = 5)", 0);
    s.keys("mod+enter", 1);
    go_to(&mut s, "  sort() |>", 4);
    s.keys("mod+enter", 1);
    ran(&mut s, "id:run-line-counts >> text:Lines 10–12");
    s.keys("mod+enter", 1);
    ran(
        &mut s,
        r#"id:result-counts-0 >> text:/"EGFR" "KLK3" "TP53"/"#,
    );
    s.wait_for("id:run-line-counts >> text:Lines 13–14");
    // The run started the kernel, and Ark finds the problem below with
    // nothing typed: it is asked again once the kernel has a moment.
    let end = Instant::now() + LONG;
    while !s.shows("text:/No symbol named .countz/") {
        assert!(Instant::now() < end, "Ark never found the problem");
        s.app.hover("text:The end.").unwrap();
        s.app.wait(Duration::from_millis(500)).unwrap();
        s.app.hover("text:countz").unwrap();
        s.app.wait(Duration::from_millis(500)).unwrap();
    }
    s.app.hover("text:The end.").unwrap();
    // The caret is past the call that ran: no hint of it over the code.
    assert!(!s.shows("id:signature-hint"));

    // Ark's completion, over the name typed on a line after it.
    s.keys("enter", 1);
    // Letter by letter, as by hand: the list waits for the third.
    for letter in ["m", "e", "d", "i"] {
        s.app.type_text(PAGE, letter).unwrap();
        s.app.wait(Duration::from_millis(120)).unwrap();
    }
    s.wait_for("text:/^median/");
    s.keys("escape", 1);
    s.app.type_text(PAGE, "an(").unwrap();
    s.wait_for("id:signature-hint");
    go_to(&mut s, "The end.", 0);
    s.app.wait_for_gone("id:signature-hint", LONG).unwrap();
    // The explanation box and F1.
    let row = s
        .doc()
        .text
        .lines()
        .position(|l| l == "head(names(sorted),");
    s.say(&format!("hover 0 {} 7", row.unwrap()));
    s.wait_for("id:hover-box");
    go_to(&mut s, "head(names(sorted),", 7);
    s.keys("f1", 1);
    ran(&mut s, "text:/The Names of an Object/");

    // R's assignment, in a chunk only.
    go_to(&mut s, "  3)", 4);
    s.app.type_text(PAGE, "\ntop").unwrap();
    s.keys("alt+-", 1);
    text_until(&mut s, "⌥- in a chunk", |text| {
        text.contains("\n  top <- \n")
    });
    go_to(&mut s, "The end.", 0);
    s.keys("alt+-", 1);
    s.app.wait(Duration::from_millis(500)).unwrap();
    assert!(!s.doc().text.contains("<- The end."));

    // Folded, and left for another tab.
    s.app.press("id:run-line-counts >> id:chunk-more").unwrap();
    s.app.choose_menu_item("Fold Result").unwrap();
    s.app.wait_for_gone("id:result-counts-0", LONG).unwrap();
    go_to(&mut s, "  3)", 2);
    let left = s.doc();
    s.app.press("text:other.txt").unwrap();
    s.wait_for("text:/^nothing here$/");
    s.app.press("id:file-tab-counts.Rmd").unwrap();
    s.wait_for("id:run-line-counts >> id:chunk-unfold");
    assert!(!s.shows("id:result-counts-0"));
    let back = s.doc();
    assert_eq!((back.line, back.column), (left.line, left.column));
    assert!(back.text == left.text && back.dirty && back.undo);
    s.app.type_text(PAGE, "").unwrap();
    s.keys("mod+z", 30);
    text_until(&mut s, "everything taken back", |text| text == report);
    assert_eq!(
        fs::read_to_string(project.join("counts.Rmd")).unwrap(),
        report
    );

    // R stops with nothing running in it, and Run All is pressed at once.
    let socket = root.join("state/sandhilld.sock");
    let call = |call| try_call(&socket, call).unwrap();
    let running = || {
        let sessions = call(Call::ListSessions);
        let sessions: Vec<SessionInfo> = serde_json::from_value(sessions).unwrap();
        let mut running = sessions.into_iter();
        running
            .find(|session| session.status == SessionStatus::Running)
            .map(|session| session.id)
    };
    let first = running().unwrap();
    signal_those(&root, "--session-mode", "-KILL");
    s.app.press("id:run-all").unwrap();
    let end = Instant::now() + RUN;
    loop {
        let next = running().filter(|session| *session != first);
        let ran: Vec<String> = next.map_or_else(Vec::new, |session| {
            let limit = None;
            let runs = call(Call::SessionRuns { session, limit });
            let runs: SessionRuns = serde_json::from_value(runs).unwrap();
            let ended = runs.runs.into_iter().filter(|run| run.status.is_some());
            ended.map(|run| run.code).collect()
        });
        if let [counts, countz] = ran.as_slice() {
            assert!(counts.starts_with("counts <- ") && countz.trim() == "countz");
            break;
        }
        assert!(Instant::now() < end, "{ran:?}");
        s.app.wait(Duration::from_millis(100)).unwrap();
    }
    ran(&mut s, "id:run-line-chunk-2 >> text:/failed/");

    drop(s);
    let _ = serve.kill();
    let _ = serve.wait();
}
