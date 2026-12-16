//! Quarto documents as one page (`docs/design/quarto-page-plan.md`,
//! phase 1), with a real Python kernel, a home and a daemon of the test's
//! own.
//!
//! `report.qmd` is short enough to show whole: a saved result under its
//! chunk when the page opens, Run All, results following their chunks
//! through typing above them, Clear Result, ⇧↵ running the chunk at the
//! caret, a chunk deleted and brought back with ⌘Z, a labelled chunk cut
//! and pasted elsewhere, Select All and Copy giving the file exactly, Save
//! writing it exactly, ⋯ "Show as Cells" and back, and Clear All Results.
//! `kinds.qmd` has a table (Open in the Data Explorer), a web page (Open
//! in the Viewer), a picture followed by an error, and a missing
//! package's error with Install under it, each under its chunk at its
//! height. `rerun.qmd` asks for a rerun beside each chunk whose older
//! result has no clear owner.
//!
//! nsh draws an editor's blocks beside the rows in view only (and keeps
//! the line views it moved out of view), so the longer document is read
//! by moving the caret with keys, never by pressing a line out of view.
//!
//! The made-up results name human genes. Skips (with a message) without
//! `sandhilld` or a Python with ipykernel (`SANDHILL_TEST_PYTHON`, else
//! `tests/.venv`).

#![cfg(target_os = "macos")]

use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use nsh_core::PasteEvent;
use nsh_core::geometry::{px, size};
use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

const REPORT: &str = r##"---
title: "Gene results"
jupyter: python3
---

Made-up results for five human genes.

```{python}
#| label: genes
genes = ["TP53", "BRCA1", "EGFR", "MYC", "GAPDH"]
log2fc = [2.1, -1.4, 3.2, 0.8, 0.1]
print(len(genes), "genes")
```

The largest and smallest changes:

```{python}
#| label: top
print("top gene:", genes[log2fc.index(max(log2fc))])
```

```{python}
#| label: low
print("low gene:", genes[log2fc.index(min(log2fc))])
```
"##;

const INTRO: &str = "text:Made-up results for five human genes.";
const GENES_CODE: &str = r#"text:print(len(genes), "genes")"#;
const TOP_CODE: &str = r#"print("top gene:", genes[log2fc.index(max(log2fc))])"#;
const LOW_CODE: &str = r#"text:print("low gene:", genes[log2fc.index(min(log2fc))])"#;

const TP53_CHUNK: &str = "```{python}\nprint('TP53 counts:', [3, 8])\n```\n";

const COLLIDING_LABELS: &str = concat!(
    "```{python}\n#| label: setup\nprint('TP53 counts:', [3, 8])\n```\n\n",
    "Next gene.\n\n",
    "```{python}\n#| label: setup\nprint('GAPDH counts:', [5, 2])\n```\n\n",
    "End of counts.\n",
);

const RERUN_PAGE: &str = "```{python tp53}
TP53_counts = [3, 8]
print('TP53 counts:', TP53_counts)
```

```{python tp53}
TP53_counts = [3, 8]
print('TP53 counts:', TP53_counts)
```

```{python gapdh}
print('GAPDH counts:', [5, 2])
```

```{python brca1}
print('BRCA1 counts:', [7, 4])
```
";

/// One chunk of each other kind. The picture is a PNG made with the
/// standard library: the test Python has no plotting package.
const KINDS: &str = r##"---
title: "Result kinds"
jupyter: python3
---

The genes as a table:

```{python}
#| label: table
genes = ["TP53", "BRCA1", "EGFR", "MYC", "GAPDH"]
log2fc = [2.1, -1.4, 3.2, 0.8, 0.1]
class Results:
    def _repr_html_(self):
        cells = "<td>{}</td><td>{}</td>"
        rows = "".join(
            "<tr>" + cells.format(g, f) + "</tr>"
            for g, f in zip(genes, log2fc)
        )
        head = "<tr><th>gene</th><th>log2fc</th></tr>"
        return (
            '<table class="dataframe"><thead>' + head
            + "</thead><tbody>" + rows + "</tbody></table>"
        )
results = Results()
results
```

A page for the Viewer:

```{python}
#| label: browser
from IPython.display import HTML, display
script = "<script>document.body.textContent = 'TP53';</script>"
head = "<head><title>Gene browser</title></head>"
display(HTML("<html>" + head + "<body>" + script + "</body></html>"))
```

A picture, then a mistake:

```{python}
#| label: fails
import struct, zlib
from IPython.display import Image, display
def part(kind, data):
    crc = struct.pack(">I", zlib.crc32(kind + data))
    return struct.pack(">I", len(data)) + kind + data + crc
def png(w, h):
    row = b"\x00" + bytes([200, 60, 60]) * w
    head = struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)
    body = zlib.compress(row * h)
    parts = part(b"IHDR", head) + part(b"IDAT", body)
    return b"\x89PNG\r\n\x1a\n" + parts + part(b"IEND", b"")
display(Image(data=png(240, 120)))
raise ValueError("no such gene: NOTAGENE")
```

A package that isn't installed:

```{python}
#| label: missing
import sandhillnotapkg
```

End of the report.
"##;

/// The results folder as an earlier run left it.
fn saved_results(project: &Path, file: &str, cells: serde_json::Value) {
    let dir = project.join(format!(".{file}.out"));
    std::fs::create_dir_all(&dir).unwrap();
    let index = serde_json::json!({
        "sandhill_outputs": 1,
        "document": file,
        "cells": cells,
    });
    std::fs::write(dir.join("index.json"), index.to_string()).unwrap();
}

fn saved_cell(id: &str, code: &str, output: &str) -> serde_json::Value {
    serde_json::json!({
        "code": code,
        "language": "python",
        "kernel": "python3",
        "run": format!("earlier-{id}"),
        "started_ms": 1_764_800_000_000_i64,
        "finished_ms": 1_764_800_000_400_i64,
        "status": "ok",
        "execution_count": 3,
        "outputs": [{"output_type": "stream", "name": "stdout", "text": output}]
    })
}

fn top(app: &Headless, selector: &str) -> f32 {
    bounds(app, selector).0
}

/// `selector`'s top and bottom on screen.
fn bounds(app: &Headless, selector: &str) -> (f32, f32) {
    let found = app
        .screen()
        .layout(selector)
        .unwrap()
        .unwrap_or_else(|| panic!("`{selector}` isn't on screen"));
    let b = found.bounds;
    (b.origin.y.0, b.origin.y.0 + b.size.height.0)
}

/// `result` stands under `code` (its chunk's last line, or what comes
/// before it) and above `next`, nothing overlapping.
fn under(app: &Headless, result: &str, code: &str, next: &str) {
    let (code_top, code_bottom) = bounds(app, code);
    let (result_top, result_bottom) = bounds(app, result);
    let next_top = top(app, next);
    assert!(
        code_bottom <= result_top + 0.5 && result_bottom <= next_top + 0.5,
        "{result} ({result_top}..{result_bottom}) isn't between {code} \
         ({code_top}..{code_bottom}) and {next} (from {next_top})"
    );
}

/// Waits past the pause after typing, when the chunks are read again.
fn after_typing(app: &mut Headless) {
    app.wait(Duration::from_millis(900)).unwrap();
}

/// Puts the caret at the start of `line` of `text` with keys, the page
/// scrolling to show it (and what stands above it).
fn caret_to(app: &mut Headless, text: &str, line: &str) {
    let n = text
        .lines()
        .position(|l| l == line)
        .unwrap_or_else(|| panic!("no line {line:?}"));
    app.type_text("id:quarto-page", "").unwrap();
    app.press_key("mod+up").unwrap();
    for _ in 0..n {
        app.press_key("down").unwrap();
    }
    app.press_key("mod+left").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
}

#[test]
fn a_quarto_document_reads_and_runs_as_one_page() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    if support::python_kernel(&home).is_none() {
        eprintln!("skipping: the test Python cannot import ipykernel");
        return;
    }
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let project = root.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let report = project.join("report.qmd");
    std::fs::write(&report, REPORT).unwrap();
    std::fs::write(project.join("kinds.qmd"), KINDS).unwrap();
    let copies = format!("# Copying a chunk\n\n{TP53_CHUNK}\nEnd of TP53 results.\n");
    std::fs::write(project.join("copies.qmd"), &copies).unwrap();
    let collisions = project.join("collisions.qmd");
    std::fs::write(&collisions, COLLIDING_LABELS).unwrap();
    std::fs::write(project.join("rerun.qmd"), RERUN_PAGE).unwrap();
    saved_results(
        &project,
        "report.qmd",
        serde_json::json!({
            "top": saved_cell("top", &format!("#| label: top\n{TOP_CODE}"), "top gene: EGFR (saved)\n")
        }),
    );
    saved_results(
        &project,
        "rerun.qmd",
        serde_json::json!({
            "tp53": saved_cell(
                "tp53",
                "TP53_counts = [3, 8]\nprint('TP53 counts:', TP53_counts)",
                "TP53 counts (old)\n",
            ),
            "gapdh": saved_cell("gapdh", "print('GAPDH counts:', [5, 2])", "GAPDH counts (saved)\n")
        }),
    );
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("JUPYTER_PATH", home.join("jupyter"))
            .envs(common::daemon_env(dir.path(), false))
            .stdin(Stdio::null())
            .stderr(Stdio::null()),
        &socket,
    );
    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&dir, &exe, &state, false);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();

    let config = support::app_config(1650.0, 962.0);
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);
    let run = Duration::from_secs(120);

    app.wait_for_within("id:welcome-sidebar", long).unwrap();
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("text:report.qmd", long).unwrap();
    app.wait_for_within("id:trust-folder", long).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_gone("id:trust-folder", long).unwrap();
    // The window 1650 points wide (it opens at 1470), so its five files'
    // tabs stay tabs: tabs that don't fit before the line between the
    // middle and right columns fold into one (`title_tabs`), and the test
    // closes rerun.qmd by its tab's ×.
    app.set_viewport(size(px(1650.0), px(962.0))).unwrap();

    // One page: the file's text with its line numbers, and the saved
    // result under its chunk, with its run line.
    app.press("text:report.qmd").unwrap();
    app.wait_for_within("id:quarto-page", long).unwrap();
    app.wait_for_within("text:top gene: EGFR (saved)", long)
        .unwrap();
    app.wait_for_within("id:run-line-top", long).unwrap();
    let top_code = format!("text:{TOP_CODE}");
    under(&app, "id:result-top-0", &top_code, "text:#| label: low");
    assert!(app.screen().matches("id:run-all").unwrap());

    // Select All and Copy give the file exactly.
    app.press(INTRO).unwrap();
    app.press_key("mod+a").unwrap();
    app.press_key("mod+c").unwrap();
    assert_eq!(app.screen().clipboard(), Some(REPORT));
    app.press(INTRO).unwrap();

    // Run All: each chunk's result under it, the saved one replaced.
    app.press("id:run-all").unwrap();
    app.wait_for_within("text:5 genes", run).unwrap();
    app.wait_for_within("text:top gene: EGFR", run).unwrap();
    app.wait_for_within("text:low gene: BRCA1", run).unwrap();
    app.wait_for_gone("text:top gene: EGFR (saved)", long)
        .unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    under(
        &app,
        "id:result-genes-0",
        GENES_CODE,
        "text:The largest and smallest changes:",
    );
    under(&app, "id:result-top-0", &top_code, "text:#| label: low");

    // Typing above a chunk: its result follows it.
    app.press("text:The largest and smallest changes:").unwrap();
    app.press_key("mod+left").unwrap();
    let gaps = |app: &Headless| {
        let code = top(app, &top_code);
        (code - top(app, INTRO), top(app, "id:result-top-0") - code)
    };
    let (code_before, result_before) = gaps(&app);
    app.type_text("id:quarto-page", "Two lines typed\nabove the chunks.\n")
        .unwrap();
    after_typing(&mut app);
    let (code_after, result_after) = gaps(&app);
    let moved = code_after - code_before;
    assert!(moved > 10.0, "the chunk moved down ({moved})");
    assert!(
        (result_after - result_before).abs() < 1.0,
        "the result stayed under its chunk ({result_before} then {result_after})"
    );
    under(&app, "id:result-top-0", &top_code, "text:#| label: low");

    // Clear Result, then ⇧↵ in the chunk runs it again (the caret stays,
    // and no line is added: Save's check below).
    app.press("id:run-line-genes >> id:chunk-more").unwrap();
    app.choose_menu_item("Clear Result").unwrap();
    app.wait_for_gone("text:5 genes", long).unwrap();
    assert!(!app.screen().matches("id:result-genes-0").unwrap());
    app.press(GENES_CODE).unwrap();
    app.press_key("shift+enter").unwrap();
    app.wait_for_within("text:5 genes", run).unwrap();

    // Its code edited, the run line says so; run again, it no longer does.
    app.press_key("mod+right").unwrap();
    app.type_text("id:quarto-page", "  # five").unwrap();
    after_typing(&mut app);
    app.wait_for_within("id:run-line-genes >> id:edited-since-run", long)
        .unwrap();
    app.press_key("shift+enter").unwrap();
    app.wait_for_gone("id:run-line-genes >> id:edited-since-run", run)
        .unwrap();

    // A chunk deleted takes its result with it; ⌘Z brings both back.
    app.press("text:#| label: low").unwrap();
    app.press_key("up").unwrap();
    app.press_key("mod+left").unwrap();
    for _ in 0..4 {
        app.press_key("shift+down").unwrap();
    }
    app.press_key("backspace").unwrap();
    after_typing(&mut app);
    app.wait_for_gone("text:low gene: BRCA1", long).unwrap();
    app.press_key("mod+z").unwrap();
    after_typing(&mut app);
    app.wait_for_within("text:low gene: BRCA1", long).unwrap();
    let (low_bottom, result_top) = (bounds(&app, LOW_CODE).1, top(&app, "id:result-low-0"));
    assert!(low_bottom <= result_top + 0.5, "{low_bottom} {result_top}");

    // A labelled chunk cut and pasted above the text: its result goes
    // with it.
    app.press("text:#| label: top").unwrap();
    app.press_key("up").unwrap();
    app.press_key("mod+left").unwrap();
    for _ in 0..4 {
        app.press_key("shift+down").unwrap();
    }
    app.press_key("mod+x").unwrap();
    let cut = app.screen().clipboard().unwrap().to_string();
    assert_eq!(
        cut,
        format!("```{{python}}\n#| label: top\n{TOP_CODE}\n```\n")
    );
    app.press(INTRO).unwrap();
    app.press_key("mod+left").unwrap();
    // The driver pastes as a step of its own, not with ⌘V.
    app.paste("id:quarto-page", &PasteEvent::new(cut)).unwrap();
    after_typing(&mut app);
    app.wait_for_within("text:top gene: EGFR", long).unwrap();
    under(&app, "id:result-top-0", &top_code, INTRO);

    // Save writes the page's text exactly.
    app.press_key("mod+a").unwrap();
    app.press_key("mod+c").unwrap();
    let edited = app.screen().clipboard().unwrap().to_string();
    assert!(edited.contains("Two lines typed\nabove the chunks.\n"));
    let moved_chunk = format!("```{{python}}\n#| label: top\n{TOP_CODE}\n```\nMade-up");
    assert!(edited.contains(&moved_chunk), "{edited}");
    app.press(INTRO).unwrap();
    app.press_key("mod+s").unwrap();
    let saved = Instant::now();
    while std::fs::read_to_string(&report).unwrap() != edited {
        assert!(saved.elapsed() < long, "Save didn't write the page's text");
        app.wait(Duration::from_millis(100)).unwrap();
    }

    // ⋯ Show as Cells: today's cell view, the same results; and back.
    app.press("id:jump-more").unwrap();
    app.choose_menu_item("Show as Cells").unwrap();
    app.wait_for_gone("id:quarto-page", long).unwrap();
    app.wait_for_within("text:top gene: EGFR", long).unwrap();
    app.press("id:jump-more").unwrap();
    app.choose_menu_item("Show as Page").unwrap();
    app.wait_for_within("id:quarto-page", long).unwrap();
    app.wait_for_within("text:top gene: EGFR", long).unwrap();

    // Clear All Results: every result goes, from the results folder too.
    app.press("id:jump-more").unwrap();
    app.choose_menu_item("Clear All Results").unwrap();
    app.wait_for_gone("text:top gene: EGFR", long).unwrap();
    app.wait_for_gone("text:5 genes", long).unwrap();
    app.wait_for_gone("text:low gene: BRCA1", long).unwrap();
    let index = project.join(".report.qmd.out/index.json");
    let cleared = Instant::now();
    loop {
        let left: serde_json::Value = std::fs::read_to_string(&index)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        if left["cells"].as_object().is_none_or(|c| c.is_empty()) {
            break;
        }
        assert!(cleared.elapsed() < long, "the results folder kept {left}");
        app.wait(Duration::from_millis(100)).unwrap();
    }

    // The other kinds, each under its chunk at its height: nothing
    // overlaps the text under it once drawn.
    app.press("text:kinds.qmd").unwrap();
    app.wait_for_within("text:The genes as a table:", long)
        .unwrap();
    app.press("id:run-all").unwrap();
    // Run All stops at an error, as Jupyter does: the chunk after it
    // doesn't run.
    caret_to(&mut app, KINDS, "A package that isn't installed:");
    app.wait_for_within("text:/ValueError: no such gene/", run)
        .unwrap();
    app.wait_for_within("id:result-fails-1", long).unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    under(
        &app,
        "id:result-fails-0",
        r#"text:raise ValueError("no such gene: NOTAGENE")"#,
        "id:result-fails-1",
    );
    under(
        &app,
        "id:result-fails-1",
        "id:result-fails-0",
        "text:A package that isn't installed:",
    );
    let (picture_top, picture_bottom) = bounds(&app, "id:result-fails-0");
    assert!(
        picture_bottom - picture_top >= 120.0,
        "the picture is drawn at its size"
    );
    // Copy and Zoom over the picture's corner (question 826): Zoom finds
    // it among its session's plots, where it has a place.
    app.set_clipboard(Some("before".into()));
    app.press("id:result-fails-0 >> id:output-plot-copy")
        .unwrap();
    app.wait_until("the chunk's picture copied", long, |s| {
        s.clipboard().is_none()
    })
    .unwrap();
    app.press("id:result-fails-0 >> id:output-plot-zoom")
        .unwrap();
    app.wait_for_within("id:plot-zoom-card", long).unwrap();
    app.wait_for_within("id:plot-zoom-card >> text:/^[0-9]+ of [0-9]+$/", long)
        .unwrap();
    app.press("id:plot-zoom-close").unwrap();
    app.wait_for_gone("id:plot-zoom-card", long).unwrap();
    // Run on its own, a missing package's error has Install under it.
    caret_to(&mut app, KINDS, "End of the report.");
    app.wait_for_within("id:run-line-missing >> id:chunk-run", long)
        .unwrap();
    app.press("id:run-line-missing >> id:chunk-run").unwrap();
    app.wait_for_within("id:install-error-package", run)
        .unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    under(
        &app,
        "id:result-missing-0",
        "text:import sandhillnotapkg",
        "id:install-error-package",
    );
    under(
        &app,
        "id:install-error-package",
        "id:result-missing-0",
        "text:End of the report.",
    );
    caret_to(&mut app, KINDS, "A picture, then a mistake:");
    app.wait_for_within("id:result-browser-0 >> text:Gene browser", long)
        .unwrap();
    app.wait_for_within("id:result-browser-0 >> id:result-open-viewer", long)
        .unwrap();
    under(
        &app,
        "id:result-browser-0",
        "id:run-line-browser",
        "text:A picture, then a mistake:",
    );
    caret_to(&mut app, KINDS, "A page for the Viewer:");
    app.wait_for_within("id:result-table-0 >> text:BRCA1", long)
        .unwrap();
    app.wait_for_within("id:result-table-0 >> id:cell-open-data", long)
        .unwrap();
    under(
        &app,
        "id:result-table-0",
        "text:results",
        "text:A page for the Viewer:",
    );

    app.press("text:copies.qmd").unwrap();
    app.wait_for_within("text:End of TP53 results.", long)
        .unwrap();
    app.press("id:run-line-chunk-1 >> id:chunk-run").unwrap();
    let tp53_result = "text:TP53 counts: [3, 8]";
    app.wait_for_within(tp53_result, run).unwrap();
    caret_to(&mut app, &copies, "```{python}");
    let paste = format!("{TP53_CHUNK}\nBefore the original.\n\n");
    app.paste("id:quarto-page", &PasteEvent::new(paste))
        .unwrap();
    after_typing(&mut app);
    under(
        &app,
        tp53_result,
        "text:Before the original.",
        "text:End of TP53 results.",
    );

    app.press("text:collisions.qmd").unwrap();
    app.wait_for_within("text:End of counts.", long).unwrap();
    app.press("id:run-all").unwrap();
    let gapdh_result = "text:GAPDH counts: [5, 2]";
    app.wait_for_within(tp53_result, run).unwrap();
    app.wait_for_within(gapdh_result, run).unwrap();
    under(
        &app,
        tp53_result,
        "text:print('TP53 counts:', [3, 8])",
        "text:Next gene.",
    );
    under(
        &app,
        gapdh_result,
        "text:print('GAPDH counts:', [5, 2])",
        "text:End of counts.",
    );
    assert_eq!(
        std::fs::read_to_string(collisions).unwrap(),
        COLLIDING_LABELS
    );

    app.press("text:rerun.qmd").unwrap();
    let first_run = "id:run-line-quarto-id-1-tp53 >> id:chunk-run";
    let first_hint = "id:run-line-quarto-id-1-tp53 >> text:Run this chunk again to get a result";
    let second_hint = "id:run-line-quarto-id-2-tp53 >> text:Run this chunk again to get a result";
    let clear_hint = "id:run-line-gapdh >> text:Run this chunk again to get a result";
    let fresh_hint = "id:run-line-brca1 >> text:Run this chunk again to get a result";
    app.wait_for_within(first_hint, long).unwrap();
    app.wait_for_within(second_hint, long).unwrap();
    let (run_top, run_bottom) = bounds(&app, first_run);
    let (hint_top, hint_bottom) = bounds(&app, first_hint);
    assert!(run_top <= hint_top && hint_bottom <= run_bottom);
    app.wait_for_within("text:GAPDH counts (saved)", long)
        .unwrap();
    app.wait_for_within("id:run-line-brca1 >> id:chunk-run", long)
        .unwrap();
    assert!(!app.screen().matches(clear_hint).unwrap());
    assert!(!app.screen().matches(fresh_hint).unwrap());
    assert!(!app.screen().matches("text:TP53 counts (old)").unwrap());

    app.press(first_run).unwrap();
    app.wait_for_within(
        "id:result-quarto-id-1-tp53-0 >> text:TP53 counts: [3, 8]",
        run,
    )
    .unwrap();
    app.wait_for_within(first_run, run).unwrap();
    assert!(!app.screen().matches(first_hint).unwrap());
    assert!(app.screen().matches(second_hint).unwrap());

    app.press("id:close-rerun.qmd").unwrap();
    app.wait_for_within("text:Close rerun.qmd?", long).unwrap();
    app.press("id:close-card >> id:save-save").unwrap();
    app.wait_for_gone("id:file-tab-rerun.qmd", long).unwrap();
    app.press("text:rerun.qmd").unwrap();
    app.wait_for_within(
        "id:result-quarto-id-1-tp53-0 >> text:TP53 counts: [3, 8]",
        long,
    )
    .unwrap();
    assert!(!app.screen().matches(first_hint).unwrap());
    assert!(app.screen().matches(second_hint).unwrap());

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
