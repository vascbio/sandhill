//! Codex in an R Markdown page (`docs/design/quarto-page-plan.md`, phase 3;
//! `quarto_ai.rs`: Claude Code and `.qmd`), with its stand-in, Sandhill's
//! real tools, and Ark for the chunks; the file has Windows line ends:
//!
//! - Fix and Explain under a chunk's error, Ask AI in its run line, # and
//!   Ask AI About Selection name the chunk, whose code and result go with
//!   the message as they are when it is sent, wherever the chunk moved;
//! - Explain this document is a new conversation that only reads;
//! - a reply's code goes in as a chunk at the caret;
//! - the lines a change added and removed are counted in the conversation,
//!   and are taken back with its message's turn, in the page;
//! - a save keeps the file's line ends.
//!
//! The counts are made up and name human genes. Skips (with a message)
//! without `sandhilld`, a Python for the stand-in, or R with Ark.

#![cfg(target_os = "macos")]

use std::time::{Duration, Instant};

use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::left::LONG;
use support::quarto_agent::{self, PAGE, Page};

const REPORT: &str = "---
title: Counts
jupyter: page-test-ark
---

Counts of three genes, made up.

```{r counts}
counts <- c(TP53 = 3, EGFR = 8, KLK3 = 5)
sum(counts)
```

```{r}
countz
```

```{r}
max(counts)
```

The end.
";

fn runs_and_asks(page: &mut Page) {
    page.press("id:run-line-counts >> id:chunk-run");
    page.ran("id:result-counts-0 >> text:/16/");
    page.press("id:run-line-chunk-2 >> id:chunk-run");
    page.ran("id:result-chunk-2-0 >> text:/countz/");

    // Fix: the chunk, its code and its error go with the message.
    assert!(!page.s.shows("id:run-line-counts >> id:cell-fix"));
    page.press("id:cell-fix");
    let fix = page.message(&["Fix the error in chunk 2 of counts.Rmd", "`chunk-2`"]);
    assert!(fix.contains("object 'countz' not found"), "{fix}");
    assert!(!fix.contains("KLK3"), "{fix}");
    page.press("id:cell-explain");
    page.message(&[
        "Explain the error in chunk 2 of counts.Rmd",
        "object 'countz' not found",
    ]);

    // Ask AI in the run line. Then the chunk moves, and its code changes:
    // what goes with the message is the chunk as it is when it is sent.
    page.press("id:run-line-chunk-3 >> id:chunk-ask");
    page.s
        .wait_for("id:agents-pane >> text:/counts.Rmd › chunk 3/");
    page.go_to("Counts of three genes, made up.", 31);
    page.type_text("\n\n```{r}\nnames(1)\n```");
    page.s
        .wait_for("id:agents-pane >> text:/counts.Rmd › chunk 4/");
    page.go_to("max(counts)", 11);
    page.type_text(" + 1");
    page.say("What is this for?");
    let asked = page.message(&["What is this for?"]);
    assert!(asked.contains("`chunk-4`"), "{asked}");
    assert!(asked.contains("max(counts) + 1"), "{asked}");
    assert!(!asked.contains("countz"), "{asked}");

    // Some of its code selected.
    page.go_to("max(counts) + 1", 0);
    page.s.keys("shift+right", 11);
    page.s
        .app
        .right_click(&format!("{PAGE} >> text:/max/ >> nth=0"))
        .unwrap();
    page.s
        .app
        .choose_menu_item("Ask AI About Selection")
        .unwrap();
    page.s
        .wait_for("id:agents-pane >> text:/counts.Rmd › chunk 4:/");
    page.say("And this?");
    let asked = page.message(&["And this?"]);
    assert!(
        asked.contains("max(counts)") && !asked.contains("+ 1"),
        "{asked}"
    );

    // Deleted before the message goes: its code goes, and nothing of the
    // chunk that has its id now.
    page.press("id:run-line-chunk-1 >> id:chunk-ask");
    page.s
        .wait_for("id:agents-pane >> text:/counts.Rmd › chunk 1/");
    page.s.app.type_text(PAGE, "").unwrap();
    page.s.keys("mod+z", 40);
    page.becomes("everything typed taken back", REPORT);
    page.say("Was it needed?");
    let asked = page.message(&["Was it needed?"]);
    assert!(
        asked.contains("deleted since") && asked.contains("names(1)"),
        "{asked}"
    );
    assert!(!asked.contains("countz"), "{asked}");
}

fn explains(page: &mut Page) {
    page.choose("Explain this document");
    let asked = page.message(&["Explain this document: counts.Rmd"]);
    assert!(asked.contains("read_cells"), "{asked}");
    page.choose("Improve this document");
    let asked = page.message(&["Improve this document: counts.Rmd"]);
    assert!(asked.contains("edit_cell"), "{asked}");
    // The # menu, once the document is named with @, by what a chunk holds.
    page.s.say("agent attach counts.Rmd");
    page.s.say("agent mention #max(");
    let end = Instant::now() + LONG;
    loop {
        let (checks, sent) = (&page.s.checks, &mut page.s.sent);
        let items = support::document::check(checks, sent, "agent items", " [");
        if items.contains("[\"counts.Rmd: chunk 3\"]") {
            break;
        }
        assert!(Instant::now() < end, "{items}");
        page.s.app.wait(Duration::from_millis(200)).unwrap();
    }
    page.s.say("agent pick 1");
    page.say("The highest?");
    let asked = page.message(&["The highest?"]);
    assert!(
        asked.contains("`chunk-3`") && asked.contains("max(counts)"),
        "{asked}"
    );
}

/// The lines counted in the conversation, and the turn taken back.
fn counts_and_takes_back(page: &mut Page) {
    page.go_to("The end.", 8);
    page.type_text(" Typed.");
    let typed = REPORT.replace("The end.", "The end. Typed.");
    let fixed = typed.replace("countz", "counts");
    let edit = json!({"file": "counts.Rmd", "cell": "chunk-2", "old_code": "countz",
                      "code": "counts\nlength(counts)", "run": false});
    let add =
        json!({"file": "counts.Rmd", "after": "counts", "code": "names(counts)", "run": false});
    let answers = page.calls(&[("edit_cell", edit), ("add_cell", add)]);
    assert!(answers.iter().all(|answer| !answer.error), "{answers:?}");
    let one = "sum(counts)\n```\n\n```{r}\nnames(counts)\n```\n";
    let both = fixed
        .replace("sum(counts)\n```\n", one)
        .replace("```{r}\ncounts\n```", "```{r}\ncounts\nlength(counts)\n```");
    page.becomes("changed and added", &both);
    let state = page.changes();
    let kept = ["chunk-2 by Codex", "chunk-3 by Codex"];
    assert!(kept.iter().all(|kept| state.contains(kept)), "{state}");
    page.s
        .wait_for("id:agent-change >> text:Codex changed this cell · +2 −1");
    // The conversation's card counts both.
    page.s
        .wait_for("id:agents-pane >> id:agent-made-file >> text:+3");

    page.s.keys("mod+s", 1);
    let crlf = both.replace('\n', "\r\n");
    let end = Instant::now() + LONG;
    while page.on_disk("counts.Rmd") != crlf {
        assert!(Instant::now() < end, "{:?}", page.on_disk("counts.Rmd"));
        page.s.app.wait(Duration::from_millis(100)).unwrap();
    }

    // A change of another chunk, and typing after it. Its message sent
    // again as another puts the chunk back in the page, and nothing on disk.
    let code = "counts <- c(TP53 = 3, EGFR = 8, KLK3 = 5)\nsum(counts)";
    let edit = json!({"file": "counts.Rmd", "cell": "counts", "old_code": code,
                      "code": code.replace("sum(counts)", "sum(counts > 4)"), "run": false});
    let answer = page.call("edit_cell", &edit);
    assert!(!answer.error, "{}", answer.text);
    let changed = both.replace("sum(counts)", "sum(counts > 4)");
    page.becomes("the second change", &changed);
    page.go_to("The end. Typed.", 15);
    page.type_text(" More.");
    page.becomes("typed after it", &changed.replace("Typed.", "Typed. More."));
    let card = "id:agent-change >> text:Codex changed this cell · +1 −1";
    page.s.wait_for(card);
    page.s.say("agent edit 4");
    page.s
        .wait_for("id:agent-versions-edit-files >> text:/Also put back counts.Rmd/");
    page.s.app.clear("id:agent-versions-edit-text").unwrap();
    let text = "id:agent-versions-edit-text";
    page.s.app.type_text(text, "Leave it as it was").unwrap();
    page.press("id:agent-versions-edit-send");
    page.message(&["Leave it as it was"]);
    page.becomes(
        "the change taken back",
        &both.replace("Typed.", "Typed. More."),
    );
    page.gone(card);
    assert_eq!(page.on_disk("counts.Rmd"), crlf);
    assert!(page.s.doc().dirty);
}

/// With "Follow the AI's edits" off: a chunk above grows and one is
/// added there, and the lines in view stay where they are.
fn stands(page: &mut Page) {
    page.s.say("open long.Rmd");
    page.s.wait_for("id:quarto-page >> text:/^Text 3$/");
    let line = "id:quarto-page >> text:/^Text 30$/";
    page.go_to("Text 30", 3);
    page.s.wait_for(line);
    page.s.app.wait(Duration::from_millis(600)).unwrap();
    let was = page.s.at(line).unwrap();
    let still = |page: &mut Page, how: &str| {
        page.s.app.wait(Duration::from_millis(600)).unwrap();
        let now = page.s.at(line);
        let now = now.unwrap_or_else(|| panic!("{how}: out of view"));
        assert!((now[0] - was[0]).abs() < 1.5, "{how}: {was:?} to {now:?}");
        assert_eq!(page.caret_line(), "Text 30", "{how}");
    };
    let with = json!({"file": "long.Rmd", "cell": "chunk-5", "old_code": "n5 = 5",
                      "code": "for (n in 1:3) {\n  print(n)\n}\n# and\n# more", "run": false});
    let answer = page.call("edit_cell", &with);
    assert!(!answer.error, "{}", answer.text);
    still(page, "a chunk above grew");
    let with = json!({"file": "long.Rmd", "after": "chunk-7", "after_code": "n7 = 7",
                      "code": "added <- 1", "run": false});
    let answer = page.call("add_cell", &with);
    assert!(!answer.error, "{}", answer.text);
    still(page, "a chunk added above");
    page.s.keys("mod+z", 2);
    page.becomes("both taken back", &quarto_agent::long("r"));
}

#[test]
fn codex_works_in_an_r_markdown_page() {
    let Some(ark) = support::ark() else {
        eprintln!("skipping: needs R with Ark");
        return;
    };
    let dir = common::tempdir().unwrap();
    let windows = REPORT.replace('\n', "\r\n");
    let long = quarto_agent::long("r");
    let documents = [("counts.Rmd", windows.as_str()), ("long.Rmd", &long)];
    let page = quarto_agent::start(&dir, "codex", &documents, |home| {
        support::write_kernelspec(
            &home.join("jupyter"),
            "page-test-ark",
            json!({"argv": [ark, "--connection_file", "{connection_file}",
                            "--session-mode", "notebook"],
                   "display_name": "Page Test R", "language": "R",
                   "env": {"RUST_LOG": "error"}}),
        );
        let app = home.join(sandhill_proto::APP_PATH);
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(app.join("gpui.json"), r#"{"followAgent": false}"#).unwrap();
        Some(())
    });
    let Some(mut page) = page else { return };
    page.s.wait_for("id:run-line-counts");
    runs_and_asks(&mut page);
    explains(&mut page);
    counts_and_takes_back(&mut page);
    stands(&mut page);
}
