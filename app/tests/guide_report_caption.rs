//! The caption being written in a figure's “Add to Report…” box stays while
//! the AI goes on working (2026-12-25), on nsh's headless driver with the
//! Codex stand-in and plots in real R. Half a caption typed, the box, its
//! words and the keyboard are where they were:
//!
//! - as the AI asks to run a step, and runs another chunk of the notebook;
//! - as the figure's own chunk runs again, also with a figure's place among
//!   what it shows changed;
//! - scrolled out and back, and with another tab picked and left again;
//! - on the page and with the document shown as cells.
//!
//! A figure that goes takes its box along: the words are said, and are in
//! the box again when the figure is back.
//!
//! Needs what `guide_ai.rs` needs, and skips with a message as it does.

#![cfg(target_os = "macos")]

use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

use nsh_core::geometry::px;
use nsh_testing::Headless;
use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_peaks::{call, texts, wait_for, write_caption};
use support::guide_world::world;
use support::recovery;

const NOTEBOOK: &str = "notebooks/second.qmd";
const TABLE: &str = "results/counts_deseq2_R1881_vs_Vehicle.csv";
const PLOT: &str =
    "Sys.sleep(1)\nplot(guide_results[[1]]$baseMean, guide_results[[1]]$log2FoldChange)";
const CAPTION: &str = "id:guide-report-caption";
const FIRST: &str = "id:run-line-from-the-guide";
const LONG: Duration = Duration::from_secs(30);

/// The box holds `words`.
fn holds(app: &mut Headless, words: &str, when: &str) {
    let there = app.wait_until(when, Duration::from_secs(30), |screen| {
        screen.input_text(CAPTION).ok().flatten() == Some(words)
    });
    if there.is_err() {
        let held = app.screen().input_text(CAPTION).ok().flatten();
        panic!(
            "{when}: the box holds {held:?}, not {words:?}\n{}",
            texts(app)
        );
    }
}

/// Goes on typing where the keyboard is.
fn types(app: &mut Headless, words: &str) {
    for key in words.chars() {
        let key = if key == ' ' {
            "space".into()
        } else {
            key.to_string()
        };
        app.press_key(&key).unwrap();
    }
}

/// Lets the stand-in go on, and until a second after `shows` is on screen
/// presses a key the moment the box is drawn again, and one at the end: it
/// holds them all after `words`. Then takes them out again.
fn types_as_drawn_again(app: &mut Headless, go_on: &Path, shows: &str, words: &str) {
    let field = |app: &Headless| app.screen().id(CAPTION).ok();
    std::fs::write(go_on, "").unwrap();
    let (from, mut typed, mut last) = (Instant::now(), 0, field(app));
    let mut shown = None;
    while shown.is_none_or(|at: Instant| at.elapsed() < Duration::from_secs(1)) {
        assert!(from.elapsed() < LONG, "{shows} never came");
        app.next_change(Duration::from_millis(5)).unwrap();
        let now = field(app);
        if now.is_some() && now != last {
            app.press_key("e").unwrap();
            (typed, last) = (typed + 1, now);
        }
        if shown.is_none() && app.screen().matches(shows).unwrap() {
            shown = Some(Instant::now());
        }
    }
    app.press_key("e").unwrap();
    typed += 1;
    let when = format!("Typed until {shows}, drawn again {} times", typed - 1);
    holds(app, &format!("{words}{}", "e".repeat(typed)), &when);
    for _ in 0..typed {
        app.press_key("backspace").unwrap();
    }
    holds(app, words, &when);
}

/// The document in its other shape, from its ⋯.
fn shown_as(app: &mut Headless, shape: &str, shows: &str) {
    app.press("id:jump-more").unwrap();
    app.choose_menu_item(&format!("Show as {shape}")).unwrap();
    wait_for(app, shows);
}

/// Waits until `what` is so, looking again whether or not anything was drawn.
fn until(app: &mut Headless, what: &str, done: impl FnMut() -> bool) {
    support::wait_outside(app, what, LONG, done);
}

#[test]
fn a_caption_half_typed_stays_while_the_ai_goes_on() {
    let Some(mut w) = world(true) else {
        return;
    };
    let daemon = w.dir.app_daemon(&w.exe).unwrap();
    let mut app = recovery::open(&daemon, &w.home, &w.state, &w.project);
    let app = &mut app;
    wait_for(app, "id:guide-tab");
    wait_for(app, "id:agent-composer");
    call(
        app,
        "guide_notebook",
        &json!({"name": "second", "files": [TABLE]}),
    );
    wait_for(app, "id:agent-code-target >> text:Code File");
    wait_for(app, &format!("{FIRST} >> id:chunk-run"));
    app.press(&format!("{FIRST} >> id:chunk-run")).unwrap();
    wait_for(app, &format!("{FIRST} >> text:/Output/"));

    // The figure, then what the AI goes on with once the caption is begun.
    let go_on = w.messages.with_file_name("go-on");
    let next = |app: &mut Headless| {
        std::fs::write(&go_on, "").unwrap();
        until(app, "the stand-in to go on", || !go_on.exists());
    };
    let add = |code: &str| format!("add_cell {}", json!({"file": NOTEBOOK, "code": code}));
    app.type_text(
        "id:agent-composer",
        &format!(
            "Guide tool {} | guide_run {} | {}",
            add(PLOT),
            json!({"step": "quality"}),
            add(&format!(
                "Sys.sleep(1)\n{}cat('went on')",
                "# row\n".repeat(400)
            )),
        ),
    )
    .unwrap();
    app.press("id:agent-send").unwrap();
    write_caption(app, "Mean");

    next(app);
    wait_for(app, "id:guide-run-card");
    types(app, " counts");
    holds(app, "Mean counts", "The AI asks to run a step");
    app.press("id:agents-pane >> id:guide-run-no").unwrap();
    app.wait_for_gone("id:guide-run-card", LONG).unwrap();
    app.type_text(CAPTION, " in").unwrap();
    // The page follows it to the new chunk and back.
    types_as_drawn_again(app, &go_on, "text:/went on/", "Mean counts in");
    types(app, " each");
    holds(app, "Mean counts in each", "The AI ran another chunk");

    // Its own chunk runs again: its figure goes, and another comes.
    app.press("id:run-line-chunk-2 >> id:chunk-run").unwrap();
    app.wait_for_gone(CAPTION, LONG).unwrap();
    holds(app, "Mean counts in each", "Its chunk ran again");
    // The window hears a moment later that nothing has the keyboard.
    app.wait(Duration::from_millis(500)).unwrap();
    types(app, " gene");
    holds(
        app,
        "Mean counts in each gene",
        "The keyboard was given back",
    );

    // Scrolled out and back, and another tab picked.
    let page = "id:quarto-page";
    app.scroll(page, px(6000.0)).unwrap();
    app.wait_for_gone(CAPTION, LONG).unwrap();
    app.scroll(page, px(-6000.0)).unwrap();
    holds(app, "Mean counts in each gene", "Scrolled out and back");
    app.press("id:guide-tab").unwrap();
    app.wait_for_gone(page, LONG).unwrap();
    app.press("id:file-tab-notebooks/second.qmd").unwrap();
    holds(app, "Mean counts in each gene", "The Guide was looked at");

    // The AI puts a chunk before it, which gives it another id, and then
    // has it write something before its figure.
    let above = json!({"file": NOTEBOOK, "code": "cat('above')",
        "after": "from-the-guide", "run": false});
    call(app, "add_cell", &above);
    wait_for(app, "text:/^cat.'above'.$/");
    app.wait(Duration::from_secs(1)).unwrap();
    holds(app, "Mean counts in each gene", "A chunk came before it");
    let edited = format!("cat('first a word')\n{PLOT}");
    let edit = json!({"file": NOTEBOOK, "cell": "chunk-3", "code": edited, "old_code": PLOT});
    call(app, "edit_cell", &edit);
    wait_for(app, "text:/first a word/ >> nth=0");
    app.wait_for_gone(CAPTION, LONG).unwrap();
    holds(
        app,
        "Mean counts in each gene",
        "Its figure is the second output",
    );

    // Shown as cells, which are all made again as the AI adds one.
    shown_as(app, "Cells", "id:cells");
    holds(app, "Mean counts in each gene", "Shown as cells");
    call(
        app,
        "add_cell",
        &json!({"file": NOTEBOOK, "code": "cat('one more')"}),
    );
    wait_for(app, "text:/^one more$/");
    holds(app, "Mean counts in each gene", "The AI added a cell");
    app.type_text(
        "id:agent-composer",
        &format!(
            "Guide tool {} | {}",
            add("cat('two')"),
            add("cat('three more')")
        ),
    )
    .unwrap();
    app.wait_until("Send", LONG, |s| {
        let send = s.accessibility(Some("id:agent-send")).ok().flatten();
        send.and_then(|button| button.label).as_deref() == Some("Send")
    })
    .unwrap();
    app.press("id:agent-send").unwrap();
    wait_for(app, "text:/^two$/");
    app.type_text(CAPTION, "").unwrap();
    types_as_drawn_again(
        app,
        &go_on,
        "text:/^three more$/",
        "Mean counts in each gene",
    );
    shown_as(app, "Page", page);
    holds(app, "Mean counts in each gene", "Shown as a page again");

    // The AI deletes the chunk: the words are said, and wait for it.
    let delete = json!({"file": NOTEBOOK, "cell": "chunk-3", "old_code": edited});
    call(app, "delete_cell", &delete);
    wait_for(app, "text:/The figure is gone.*“Mean counts in each gene”/");
    assert!(!app.screen().matches(CAPTION).unwrap());
    app.press("id:agent-deleted-undo").unwrap();
    holds(app, "Mean counts in each gene", "The chunk is back");

    // A figure that can't be added leaves the box as it is.
    let figures = Path::new(&w.project).join("results/figures");
    let writable = std::fs::metadata(&figures).unwrap().permissions();
    std::fs::set_permissions(&figures, Permissions::from_mode(0o555)).unwrap();
    app.press("id:guide-report-add-confirm").unwrap();
    wait_for(app, "text:/^Could not add the figure/");
    std::fs::set_permissions(&figures, writable).unwrap();
    holds(
        app,
        "Mean counts in each gene",
        "The figure could not be added",
    );
    app.press("id:guide-report-add-confirm").unwrap();
    wait_for(app, "text:/^Figure added/");
    app.wait_for_gone(CAPTION, LONG).unwrap();
    let kept = std::fs::read_dir(Path::new(&w.project).join(".sandhill")).unwrap();
    let kept = kept.filter_map(|file| std::fs::read_to_string(file.unwrap().path()).ok());
    assert!(
        kept.into_iter()
            .any(|text| text.contains("Mean counts in each gene") && text.contains("first a word"))
    );

    let _ = w.serve.kill();
    let _ = w.serve.wait();
}
