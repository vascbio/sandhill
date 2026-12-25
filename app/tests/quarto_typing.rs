//! How long a key and a turn of the wheel take in a long Quarto page
//! (`docs/design/done/quarto-page-plan.md`, phases 2 and 4): 300 chunks with
//! their saved results (all text; or a report's, with a plot under every
//! fifth, a web page under every tenth and a picture in every fifth's text),
//! text between them, a Python
//! kernel running and stand-ins for Python's language servers
//! (`fixtures/language-server.py`). In a chunk it types on an empty line,
//! where names are completed. It measures and prints, and judges nothing,
//! so it runs only when asked, one after the other:
//!
//! ```sh
//! cargo test --release --test quarto_typing -- --ignored --nocapture --test-threads=1
//! ```
//!
//! What a web page itself costs is not in it: tests draw none.

#![cfg(target_os = "macos")]

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::left::{GENES, Screen, start};

const CHUNKS: usize = 300;

/// Chunk `n`: its heading, a paragraph, in a report a picture for every
/// fifth, and eleven lines.
fn section(n: usize, results: Results) -> String {
    let gene = GENES[n % GENES.len()];
    let picture = match (results, n % 5) {
        (Results::Report, 2) => format!("![Counts of {gene}](figures/{gene}.png)\n\n"),
        _ => String::new(),
    };
    format!(
        "## {gene} in sample {n}\n\n\
         Counts of {gene} in sample {n}, read twice and compared with the \
         other samples of the same patient.\n\n{picture}\
         ```{{python}}\n#| label: {gene}-{n}\n\
         counts_{n} = [{n}, 8, 13]\n\
         def scaled_{n}(values, factor=2):\n    \
             # each value times the factor\n    \
             return [v * factor for v in values]\n\
         total_{n} = sum(scaled_{n}(counts_{n}))\n\
         largest_{n} = max(counts_{n})\n\
         print('{gene}', total_{n})\n\
         print('largest', largest_{n})\n```\n\n"
    )
}

fn page(results: Results) -> String {
    let mut text = String::from("---\ntitle: \"Many genes\"\njupyter: python3\n---\n\n");
    text.extend((0..CHUNKS).map(|n| section(n, results)));
    text
}

/// What the chunks gave, kept beside the document.
#[derive(Clone, Copy, PartialEq)]
enum Results {
    Text,
    Report,
}

/// The result of chunk `n`.
fn result(n: usize, results: Results) -> serde_json::Value {
    let shown = |data: serde_json::Value, metadata: serde_json::Value| serde_json::json!({"output_type": "display_data", "data": data, "metadata": metadata});
    match (results, n % 10) {
        (Results::Report, 4) => {
            let page = format!("<html><body>{n}<script>{n}</script></body></html>");
            shown(
                serde_json::json!({ "text/html": page }),
                serde_json::json!({}),
            )
        }
        (Results::Report, 1 | 6) => shown(
            serde_json::json!({ "image/png": PNG }),
            serde_json::json!({"image/png": {"width": 700, "height": 500}}),
        ),
        _ => serde_json::json!({"output_type": "stream", "name": "stdout",
            "text": "counted 1\ncounted 2\ncounted 3\n"}),
    }
}

/// A 1 × 1 PNG.
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

fn saved_results(project: &Path, text: &str, results: Results) {
    let chunks = sandhill_daemon::qmd::parse_chunks(text);
    let cells: serde_json::Map<String, serde_json::Value> = chunks
        .iter()
        .enumerate()
        .map(|(n, chunk)| {
            let cell = serde_json::json!({
                "code": chunk.code, "language": "python", "kernel": "python3",
                "run": format!("earlier-{}", chunk.cell_id),
                "started_ms": 1_764_800_000_000_i64, "finished_ms": 1_764_800_000_400_i64,
                "status": "ok", "execution_count": 3,
                "outputs": [result(n, results)]
            });
            (chunk.cell_id.clone(), cell)
        })
        .collect();
    assert_eq!(cells.len(), CHUNKS);
    let folder = project.join(".long.qmd.out");
    fs::create_dir_all(&folder).unwrap();
    let index = serde_json::json!({
        "sandhill_outputs": 1, "document": "long.qmd", "cells": cells
    });
    fs::write(folder.join("index.json"), index.to_string()).unwrap();
}

fn line_of(text: &str, line: &str) -> usize {
    text.lines().position(|l| l == line).unwrap()
}

/// The processor time this program has used, in ms: the driver itself
/// waits a while after each key, so the clock on the wall says little.
fn worked() -> f64 {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `time` is a valid place for the answer.
    unsafe { libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &mut time) };
    time.tv_sec as f64 * 1e3 + time.tv_nsec as f64 / 1e6
}

/// Types `letters` one key at a time, `between` them, and says how much
/// work each was, with what followed until the next.
fn keys(s: &mut Screen, what: &str, letters: &str, between: Duration) {
    let mut took: Vec<f64> = Vec::new();
    for letter in letters.chars() {
        let from = worked();
        s.app
            .type_text("id:quarto-page", &letter.to_string())
            .unwrap();
        if !between.is_zero() {
            s.app.wait(between).unwrap();
        }
        took.push(worked() - from);
    }
    say(what, "keys", took);
}

/// Scrolls down from the top, 300 points at a time as the wheel does in one
/// quick turn, and says how much work each was.
fn scrolls(s: &mut Screen, what: &str) {
    s.say("editor-scroll 0 0 0");
    s.app.wait(Duration::from_millis(1500)).unwrap();
    let mut took = Vec::new();
    for n in 1..=150 {
        let from = worked();
        s.say(&format!("editor-scroll 0 0 {}", n * 300));
        s.app.wait(Duration::from_millis(16)).unwrap();
        took.push(worked() - from);
    }
    say(what, "turns", took);
}

fn say(what: &str, of: &str, mut took: Vec<f64>) {
    took.sort_by(f64::total_cmp);
    let at = |part: f64| took[((took.len() - 1) as f64 * part) as usize];
    println!(
        "{what}: {} {of}, middle {:.1} ms, 9 in 10 under {:.1} ms, longest {:.1} ms",
        took.len(),
        at(0.5),
        at(0.9),
        at(1.0)
    );
}

#[test]
#[ignore = "measures; run it by hand"]
fn typing_in_a_page_of_300_chunks() {
    measured(Results::Text);
}

#[test]
#[ignore = "measures; run it by hand"]
fn typing_in_a_long_report() {
    measured(Results::Report);
}

fn measured(results: Results) {
    let Some(exe) = support::sandhilld() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let home = root.join("home");
    fs::create_dir_all(&home).unwrap();
    let Some(python) = support::python_kernel(&home) else {
        return;
    };
    let project = root.join("project");
    fs::create_dir_all(&project).unwrap();
    let text = page(results);
    let figures = project.join("figures");
    fs::create_dir_all(&figures).unwrap();
    for gene in GENES {
        let plot = resvg::tiny_skia::Pixmap::new(2100, 1500).unwrap();
        fs::write(
            figures.join(format!("{gene}.png")),
            plot.encode_png().unwrap(),
        )
        .unwrap();
    }
    fs::write(project.join("long.qmd"), &text).unwrap();
    fs::write(project.join("other.txt"), "GAPDH\n").unwrap();
    let bin = project.join(".venv/bin");
    fs::create_dir_all(&bin).unwrap();
    for server in ["ty", "ruff"] {
        common::write_python_script(
            &bin.join(server),
            &python,
            include_str!("fixtures/language-server.py"),
        );
    }
    saved_results(&project, &text, results);
    println!(
        "{CHUNKS} chunks, {} lines, {} KB",
        text.lines().count(),
        text.len() / 1024
    );
    let (mut s, mut serve) = start(&dir, &root, &exe, &project);
    let opened = Instant::now();
    s.app.press("text:long.qmd").unwrap();
    s.wait_for("id:quarto-page");
    s.wait_for("id:run-line-TP53-0");
    println!("opened in {:.0} ms", opened.elapsed().as_secs_f64() * 1e3);
    s.app.press("id:run-line-TP53-0 >> id:chunk-run").unwrap();
    s.wait_for("text:/largest 13/");
    scrolls(&mut s, "scrolling down");

    // Each place: the line it is found by, and how far below it.
    let places = [
        ("in the text near the top", "## EGFR in sample 1", 2),
        ("in a chunk near the top", "largest_2 = max(counts_2)", 0),
        (
            "in a chunk near the end",
            "largest_290 = max(counts_290)",
            0,
        ),
        ("in the text near the end", "## TP53 in sample 290", 2),
    ];
    let typed = "counts of the largest gene in every sample ";
    // Once more with a chunk an agent added, whose Keep and Undo wait.
    let twice = places.map(|(what, by, below)| (what, by, below, false));
    let added = places[1..3].iter();
    let added = added.map(|(what, by, below)| (*what, *by, *below, true));
    let mut waits = false;
    for (what, by, below, agent) in twice.into_iter().chain(added) {
        if agent && !waits {
            s.say("caret 0 0 0");
            s.say("agent-edit added = 1");
            s.say("agent cells state");
            waits = true;
        }
        let what = match agent {
            true => format!("{what}, an agent's change waiting"),
            false => what.to_owned(),
        };
        let line = line_of(&s.doc().text, by) + below;
        if below == 0 {
            // An empty line in the chunk.
            s.say(&format!("caret 0 {line} 0"));
            s.say("insert 0 \\n");
            s.say(&format!("caret 0 {line} 0"));
        } else {
            s.say(&format!("caret 0 {line} 1"));
        }
        s.app.wait(Duration::from_millis(1500)).unwrap();
        keys(
            &mut s,
            &format!("{what}, without a pause"),
            typed,
            Duration::ZERO,
        );
        let pause = worked();
        s.app.wait(Duration::from_millis(1500)).unwrap();
        println!("{what}, the pause after: {:.1} ms", worked() - pause);
        keys(
            &mut s,
            &format!("{what}, 8 keys a second"),
            typed,
            Duration::from_millis(125),
        );
        s.app.wait(Duration::from_millis(1500)).unwrap();
    }
    assert!(s.doc().dirty);
    for server in ["ty", "ruff"] {
        let heard = fs::read_to_string(bin.join(server).with_extension("jsonl"));
        let heard = heard.unwrap_or_default();
        let count = |what: &str| heard.matches(what).count();
        println!(
            "{server} heard of {} changes and was asked for {} completions",
            count("textDocument/didChange"),
            count("textDocument/completion")
        );
    }
    drop(s);
    let _ = serve.kill();
    let _ = serve.wait();
}
