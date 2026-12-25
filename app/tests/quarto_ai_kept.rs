//! What an agent changed in a Quarto page stays, with Keep and Undo under its
//! chunk, until one is pressed: beside other tabs, over a save, and with the
//! document closed, renamed and opened again
//! (`docs/design/done/quarto-page-plan.md`, phase 3). A tab behind can be read
//! and not changed, and nothing goes over a file that changed on disk.
//!
//! The counts are made up and name human genes. Skips (with a message)
//! without `sandhilld` or a Python with ipykernel (`SANDHILL_TEST_PYTHON`,
//! else `tests/.venv`).

#![cfg(target_os = "macos")]

use std::time::{Duration, SystemTime};

use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::document::write_later;
use support::left::SOON;
use support::quarto_agent::{self, COUNTS, REPORT, TOP};

/// The closed document `from` renamed to `to` in Files, and opened.
fn opens_renamed(page: &mut quarto_agent::Page, from: &str, to: &str) {
    page.s.rename(from, to);
    page.s.lists(to, from);
    page.s.say(&format!("open {to}"));
    page.s.wait_for(quarto_agent::PAGE);
}

#[test]
fn what_an_agent_changed_stays_until_kept_or_undone() {
    let dir = common::tempdir().unwrap();
    let documents = [("report.qmd", REPORT)];
    let Some(mut page) = quarto_agent::start(&dir, "claude", &documents, |_| Some(())) else {
        return;
    };
    page.s.wait_for("id:run-line-counts");
    let with = json!({"file": "report.qmd", "cell": "chunk-2", "old_code": TOP,
                      "code": "print(\"highest:\", max(counts))", "run": false});
    let changed = REPORT.replace("print(\"top:\"", "print(\"highest:\"");
    let answer = page.call("edit_cell", &with);
    assert!(!answer.error, "{}", answer.text);
    page.becomes("changed", &changed);
    page.s.wait_for("id:agent-change");
    // Another tab in front: it can be read there, and not changed.
    page.s.say("open other.txt");
    page.s.wait_for("id:document >> text:nothing here");
    let read = page.call("read_cells", &json!({"file": "report.qmd"}));
    assert!(read.text.contains("highest:"), "{}", read.text);
    let behind = json!({"file": "report.qmd", "cell": "counts", "old_code": COUNTS, "code": "1"});
    let answer = page.call("edit_cell", &behind);
    assert!(
        answer.error && answer.text.contains("tab"),
        "{}",
        answer.text
    );
    page.s.say("open report.qmd");
    page.s
        .wait_for("id:agent-change >> text:Claude Code changed this cell · +1 −1");
    page.becomes("back in front", &changed);

    page.saves("report.qmd", &changed);
    page.s.wait_for("id:agent-change");
    for how in ["opened again", "opened a third time"] {
        page.close("report.qmd");
        page.gone(quarto_agent::PAGE);
        page.s.say("open report.qmd");
        page.s.wait_for(quarto_agent::PAGE);
        page.s.wait_for("id:agent-change");
        let state = page.changes();
        assert!(state.contains("chunk-2 by Claude"), "{how}: {state}");
    }
    page.close("report.qmd");
    page.gone(quarto_agent::PAGE);
    opens_renamed(&mut page, "report.qmd", "renamed.qmd");
    page.s.wait_for("id:agent-change");
    page.close("renamed.qmd");
    page.gone(quarto_agent::PAGE);
    opens_renamed(&mut page, "renamed.qmd", "report.qmd");
    page.s.wait_for("id:agent-change");
    page.press("id:agent-undo");
    page.becomes("Undo after opening", REPORT);
    page.gone("id:agent-change");
    page.s.app.type_text(quarto_agent::PAGE, "").unwrap();
    page.s.keys("mod+z", 1);
    page.becomes("its ⌘Z", &changed);
    page.press("id:agent-keep");
    page.gone("id:agent-change");
    page.close("report.qmd");
    page.gone(quarto_agent::PAGE);
    page.s.say("open report.qmd");
    page.s.wait_for(quarto_agent::PAGE);
    page.s.wait_for("id:run-line-counts");
    page.s.app.wait(Duration::from_millis(1000)).unwrap();
    assert!(!page.s.shows("id:agent-change"), "kept, and there again");

    // A deleted chunk's line is there again too, and its Undo.
    let with = json!({"file": "report.qmd", "cell": "counts", "old_code": COUNTS});
    let answer = page.call("delete_cell", &with);
    assert!(!answer.error, "{}", answer.text);
    page.s.wait_for("id:agent-deleted");
    page.gone("id:run-line-counts");
    let without = page.text();
    page.s.app.type_text(quarto_agent::PAGE, "").unwrap();
    page.saves("report.qmd", &without);
    page.close("report.qmd");
    page.gone(quarto_agent::PAGE);
    opens_renamed(&mut page, "report.qmd", "renamed.qmd");
    page.s.wait_for("id:agent-deleted");
    page.close("renamed.qmd");
    page.gone(quarto_agent::PAGE);
    // Back again, by another program.
    let at = |name: &str| page.project.join(name);
    std::fs::rename(at("renamed.qmd"), at("report.qmd")).unwrap();
    page.s.say("open report.qmd");
    page.s.wait_for(quarto_agent::PAGE);
    page.press("id:agent-deleted-undo");
    page.becomes("a deleted chunk back after opening", &changed);
    page.gone("id:agent-deleted");
    page.s.app.type_text(quarto_agent::PAGE, "").unwrap();
    page.s.keys("mod+z", 1);
    page.becomes("its ⌘Z", &without);
    page.s.wait_for("id:agent-deleted");
    page.s.keys("mod+shift+z", 1);
    page.becomes("back by ⇧⌘Z", &changed);
    page.gone("id:agent-deleted");
    page.saves("report.qmd", &changed);

    // Shown as cells and as a page again: Undo is still there.
    let highest = "print(\"highest:\", max(counts))";
    let with = json!({"file": "report.qmd", "cell": "chunk-2", "old_code": highest,
                      "code": TOP, "run": false});
    let answer = page.call("edit_cell", &with);
    assert!(!answer.error, "{}", answer.text);
    page.s.wait_for("id:agent-change");
    page.choose("Show as Cells");
    page.gone(quarto_agent::PAGE);
    page.s.wait_for("id:agent-change");
    page.choose("Show as Page");
    page.s.wait_for(quarto_agent::PAGE);
    page.press("id:agent-undo");
    page.becomes("Undo after the cell view", &changed);
    page.saves("report.qmd", &changed);

    // Changed on disk under the page: nothing goes over it, while the page
    // is about to read it again and beside unsaved text.
    let outside = changed.replace("## The end", "## The end, by hand");
    let file = page.project.join("report.qmd");
    let mut later = SystemTime::now();
    let with = json!({"file": "report.qmd", "cell": "counts", "old_code": COUNTS, "code": "1"});
    let hold = page.s.checks.join("hold-disk-change");
    std::fs::write(&hold, "").unwrap();
    write_later(&file, &outside, &mut later);
    let held = hold.with_extension("waiting");
    support::wait_outside(&mut page.s.app, "the change read", SOON, || held.is_file());
    page.refuses("edit_cell", &with, &["changed on disk", "reading it again"]);
    std::fs::remove_file(&hold).unwrap();
    page.becomes("the change", &outside);
    page.go_to("## The end, by hand", 0);
    page.type_text("Mine ");
    page.becomes(
        "typed",
        &outside.replace("## The end, by", "Mine ## The end, by"),
    );
    let theirs = outside.replace("by hand", "by another hand");
    write_later(&file, &theirs, &mut later);
    page.s.wait_for("id:on-disk-reload");
    let says = ["changed on disk", "Reload or Keep Mine"];
    page.refuses("edit_cell", &with, &says);
    assert_eq!(page.on_disk("report.qmd"), theirs);
}
