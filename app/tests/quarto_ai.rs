//! An agent working in a Quarto page (`docs/design/done/quarto-page-plan.md`,
//! phase 3), with the Claude Code stand-in, Sandhill's real tools and a real
//! Python kernel (`quarto_ai_codex.rs`: Codex, `.Rmd` and R;
//! `quarto_ai_kept.rs`: after a save and opening again):
//!
//! - it reads the page as it is, unsaved text and the caret too;
//! - a change is one edit of the page, which one ⌘Z takes back; the file on
//!   disk stays as it was, the caret and the lines in view where they were;
//! - it changes only the chunk it named, as it read it: what was typed
//!   since, a twin and a deleted chunk are refused, and nothing is written;
//! - chunks it adds go under the one before, in order;
//! - Keep and Undo under the chunk leave what was typed since alone; a
//!   deleted chunk comes back with its result.
//!
//! The counts are made up and name human genes. Skips (with a message)
//! without `sandhilld` or a Python with ipykernel (`SANDHILL_TEST_PYTHON`,
//! else `tests/.venv`).

#![cfg(target_os = "macos")]

use std::time::Duration;

use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::quarto_agent::{self, COUNTS, Page, REPORT, TOP};

/// Reading the page, and a change of the chunk it named.
fn changes(page: &mut Page) {
    // Typed and not saved: the agent reads it, and where the caret is.
    page.go_to("print(sum(counts.values()))", 27);
    page.type_text("\n# checked by hand");
    let typed = REPORT.replace("values()))\n", "values()))\n# checked by hand\n");
    page.becomes("typed", &typed);
    let read = page.call("read_cells", &json!({"file": "report.qmd"}));
    assert!(!read.error, "{}", read.text);
    for part in [
        "# checked by hand",
        "not saved",
        "chunk-2 (line 19)",
        "counts (line 10)",
    ] {
        assert!(read.text.contains(part), "{part:?} in {}", read.text);
    }

    // The chunk isn't as an agent read it before that.
    let old = json!({"file": "report.qmd", "cell": "counts", "old_code": COUNTS, "code": "1"});
    page.refuses(
        "edit_cell",
        &old,
        &["Nothing was changed", "# checked by hand"],
    );
    // Nor named without its code, with the id of another one, or by code
    // two chunks have.
    let bare = json!({"file": "report.qmd", "cell": "chunk-2", "code": "1"});
    page.refuses("edit_cell", &bare, &["old_code", TOP]);
    let other = json!({"file": "report.qmd", "cell": "chunk-3", "old_code": TOP, "code": "1"});
    page.refuses("edit_cell", &other, &["chunk-2 (line 19) now, not chunk-3"]);
    let twin = json!({"file": "report.qmd", "cell": "chunk-3", "old_code": "x = 1", "code": "1"});
    page.refuses("edit_cell", &twin, &["more than one chunk", "`line`"]);

    // As it is: one edit in the page, run, and nothing written to disk.
    let now = format!("{COUNTS}\n# checked by hand");
    let doubled = now.replace("sum(counts.values())", "2 * sum(counts.values())");
    let with = json!({"file": "report.qmd", "cell": "counts", "old_code": now,
                      "code": doubled, "run": true});
    let before = page.s.doc();
    let answer = page.call("edit_cell", &with);
    assert!(!answer.error, "{}", answer.text);
    assert!(answer.text.contains("22"), "{}", answer.text);
    let edited = typed.replace("print(sum(", "print(2 * sum(");
    page.becomes("the agent's change", &edited);
    page.ran("id:result-counts-0 >> text:22");
    let after = page.s.doc();
    assert_eq!((after.line, after.column), (before.line, before.column));
    assert_eq!(page.on_disk("report.qmd"), REPORT);
    assert!(after.dirty);
    let card = "id:agent-change >> text:Claude Code changed this cell · +1 −1";
    page.s.wait_for(card);
    // One ⌘Z, and its Keep and Undo with it; ⇧⌘Z brings both back.
    page.s.app.type_text(quarto_agent::PAGE, "").unwrap();
    page.s.keys("mod+z", 1);
    page.becomes("one ⌘Z", &typed);
    page.gone("id:agent-change");
    page.s.keys("shift+mod+z", 1);
    page.becomes("⇧⌘Z", &edited);
    page.s.wait_for(card);
    // Undo takes back the agent's line, and leaves what is typed after.
    page.go_to("# checked by hand", 17);
    page.type_text(" twice");
    page.press("id:agent-undo");
    let back = typed.replace("by hand", "by hand twice");
    page.becomes("Undo", &back);
    page.gone("id:agent-change");
    page.s.keys("mod+z", 1);
    page.becomes(
        "Undo taken back",
        &edited.replace("by hand", "by hand twice"),
    );
    page.s.wait_for(card);
    // A line of the agent's own the user changed is not taken from them.
    page.go_to("print(2 * sum(counts.values()))", 7);
    page.type_text("0");
    let own = edited
        .replace("by hand", "by hand twice")
        .replace("2 * sum", "20 * sum");
    page.becomes("typed on the agent's line", &own);
    page.press("id:agent-undo");
    page.s
        .wait_for("text:/You changed the same lines after Claude Code did/");
    page.becomes("Undo refused", &own);
    page.press("id:agent-keep");
    page.gone("id:agent-change");
    page.s.app.type_text(quarto_agent::PAGE, "").unwrap();
    page.s.keys("mod+z", 20);
    page.becomes("everything taken back", REPORT);
    assert!(!page.s.doc().dirty);
}

/// Chunks added at the caret and deleted, and what stands under them.
fn adds(page: &mut Page) {
    page.go_to("Between the chunks.", 7);
    let top = "Between the chunks.\n";
    let one = "\n```{python}\nfirst = 1\n```\n";
    let two = "\n```{python}\nsecond = 2\n```\n";
    let add = |code: &str| json!({"file": "report.qmd", "code": code, "run": false});
    let answers = page.calls(&[
        ("add_cell", add("first = 1")),
        ("add_cell", add("second = 2")),
    ]);
    for answer in &answers {
        assert!(!answer.error, "{}", answer.text);
        assert!(answer.text.contains("unsaved"), "{}", answer.text);
    }
    let added = REPORT.replace(top, &format!("{top}{one}{two}"));
    page.becomes("two chunks, in order", &added);
    assert_eq!(page.caret_line(), "Between the chunks.");
    page.s.wait_for("text:Claude Code added this cell >> nth=1");
    let state = page.changes();
    assert!(
        state.contains("chunk-2 by Claude") && state.contains("chunk-3 by Claude"),
        "{state}"
    );
    // The one below them is the fourth now, and an agent that says the
    // second changes nothing.
    let old = json!({"file": "report.qmd", "cell": "chunk-2", "old_code": TOP, "code": "1"});
    page.refuses("edit_cell", &old, &["chunk-4 (line 26) now, not chunk-2"]);
    // Undo on the first takes it out as it came.
    page.press("id:agent-undo >> nth=0");
    page.becomes(
        "the first one out",
        &REPORT.replace(top, &format!("{top}{two}")),
    );
    page.press("id:agent-undo >> nth=0");
    page.becomes("both out", REPORT);
    page.s.app.type_text(quarto_agent::PAGE, "").unwrap();
    page.s.keys("mod+z", 4);
    page.becomes("everything taken back", REPORT);

    // A reply's code, by the menu of its block: a chunk where the caret is,
    // the user's own and so without Keep and Undo.
    let with = json!({"file": "report.qmd", "cell": "chunk-2"});
    let read = page.call("read_cells", &with);
    assert!(!read.text.contains("label: counts"), "{}", read.text);
    page.s.wait_for("id:agents-pane >> text:/^print..top/");
    page.go_to("Between the chunks.", 7);
    page.s.say("agent code 1 Add Cell Below");
    let own = format!("{top}\n```{{python}}\n{TOP}\n```\n");
    page.becomes("the reply's code", &REPORT.replace(top, &own));
    assert!(!page.s.shows("id:agent-change"));
    page.s.keys("mod+z", 1);
    page.becomes("its ⌘Z", REPORT);

    // Deleted: a line where it was, and Undo with its result.
    page.press("id:run-line-counts >> id:chunk-run");
    page.ran("id:result-counts-0 >> text:11");
    let with = json!({"file": "report.qmd", "cell": "counts", "old_code": COUNTS});
    let answer = page.call("delete_cell", &with);
    assert!(!answer.error, "{}", answer.text);
    page.s
        .wait_for("id:agent-deleted >> text:Claude Code deleted this cell");
    page.s.wait_for("id:agent-deleted >> text:/counts = /");
    page.gone("id:result-counts-0");
    assert!(!page.text().contains("label: counts"));
    page.press("id:agent-deleted-undo");
    page.becomes("the chunk back", REPORT);
    page.ran("id:result-counts-0 >> text:11");
    page.gone("id:agent-deleted");
    // ⌘Z takes that back, and once more the deletion itself.
    page.s.app.type_text(quarto_agent::PAGE, "").unwrap();
    page.s.keys("mod+z", 1);
    page.s.wait_for("id:agent-deleted");
    page.gone("id:result-counts-0");
    page.s.keys("mod+z", 1);
    page.becomes("the deletion taken back", REPORT);
    page.gone("id:agent-deleted");
    page.ran("id:result-counts-0 >> text:11");
    // OK lets it go.
    let answer = page.call("delete_cell", &with);
    assert!(!answer.error, "{}", answer.text);
    page.press("id:agent-deleted-ok");
    page.gone("id:agent-deleted");
    page.s.app.type_text(quarto_agent::PAGE, "").unwrap();
    page.s.keys("mod+z", 1);
    page.becomes("back by ⌘Z all the same", REPORT);
    // One the agent deleted and ⌘Z brought back, then deleted by hand: no
    // line says that the agent did.
    let answer = page.call("delete_cell", &with);
    assert!(!answer.error, "{}", answer.text);
    page.s.wait_for("id:agent-deleted");
    page.s.app.type_text(quarto_agent::PAGE, "").unwrap();
    page.s.keys("mod+z", 1);
    page.becomes("back once more", REPORT);
    page.gone("id:agent-deleted");
    page.go_to("```{python}", 0);
    page.s.keys("shift+down", 5);
    page.s.keys("backspace", 1);
    page.gone("id:result-counts-0");
    page.s.app.wait(Duration::from_millis(600)).unwrap();
    assert!(!page.s.shows("id:agent-deleted"));
    page.s.keys("mod+z", 1);
    page.becomes("back by hand", REPORT);
}

/// Far down a long document: the page goes to the chunk the agent changed
/// and lights it, as General says it does; the caret stays. Changes not
/// saved are nowhere when the document opens again.
fn goes_there(page: &mut Page) {
    page.s.say("open long.qmd");
    page.s.wait_for("id:quarto-page >> text:/^Text 3$/");
    page.go_to("Text 30", 3);
    page.s.wait_for("id:quarto-page >> text:/^Text 30$/");
    page.gone("id:quarto-page >> text:/^Text 5$/");
    let code = "import math\nfor n in range(3):\n    print(n)";
    let with = json!({"file": "long.qmd", "cell": "chunk-5", "old_code": "n5 = 5",
                      "code": code, "run": false});
    let answer = page.call("edit_cell", &with);
    assert!(!answer.error, "{}", answer.text);
    let lit = page.changes();
    page.s
        .wait_for("id:quarto-page >> text:/^import math$/ >> nth=0");
    assert!(lit.contains("lit Some(\"chunk-5\")"), "{lit}");
    assert_eq!(page.caret_line(), "Text 30");
    page.close("long.qmd");
    page.s.wait_for("id:run-line-counts");
    page.s.say("open long.qmd");
    page.s.wait_for("id:quarto-page >> text:/^Text 3$/");
    page.becomes("as on disk", &quarto_agent::long("python"));
    page.s.app.wait(Duration::from_millis(600)).unwrap();
    assert!(!page.s.shows("id:agent-change"));
    page.close("long.qmd");
    page.s.wait_for("id:run-line-counts");
}

#[test]
fn an_agent_works_in_a_quarto_page() {
    let dir = common::tempdir().unwrap();
    let long = quarto_agent::long("python");
    let documents = [("report.qmd", REPORT), ("long.qmd", long.as_str())];
    let Some(mut page) = quarto_agent::start(&dir, "claude", &documents, |_| Some(())) else {
        return;
    };
    page.s.wait_for("id:run-line-counts");
    changes(&mut page);
    adds(&mut page);
    goes_there(&mut page);
}
