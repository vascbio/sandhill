//! In a folder that isn't trusted, a Quarto page runs no web page kept with
//! the document: the result is its name and Open in the Viewer, as before.
//! It shows the pictures of its own folder that its text names, and asks
//! nothing of the web: the picture there says so
//! (`docs/design/done/quarto-page-plan.md`, phases 4 and 5). Trusted, the page
//! is there and the picture is asked for. A `.md` file and a notebook's text
//! cells show the same (Juanjose, 2026-12-25), however the picture is
//! written. nsh's headless driver loads neither, so the internet isn't used.
//!
//! A link of such a text to a heading of it goes there with a plain click,
//! in a notebook to another cell's too (Juanjose, 2026-12-25), also where the
//! words for a picture stand above it. One to a website goes to the Mac's
//! browser, also in Restricted Mode, as the click is the user's own; one to a
//! file of the project opens in a tab, its path counted from the document's
//! folder, and says so when there is none; one to anything else opens
//! nothing. The driver only notes what would be opened.

use std::fs;
use std::time::{Duration, Instant};

use nsh_core::geometry::px;
use resvg::tiny_skia::Pixmap;

use crate::{common, support};

use support::left::{LONG, Screen, start_restricted};
use support::web::kept;

const MARKDOWN: &str = "id:markdown-page";
const CELL: &str = "id:text-cell-0";
const GEO: &str = "https://www.ncbi.nlm.nih.gov/geo/query/acc.cgi?acc=GSE52778";

/// Presses the link at the top of `text`, and waits for the heading.
fn to_the_genes(s: &mut Screen, file: &str, text: &str) {
    let heading = "text:/^2\\. Genes$/ >> nth=0";
    let far = s.at(heading).unwrap()[0];
    assert!(far > 1200.0, "{file}: the heading is at {far}");
    let link = format!("{text} >> text:To the genes");
    s.app.press(&link).unwrap();
    let end = Instant::now() + LONG;
    while !(100.0..800.0).contains(&s.at(heading).unwrap()[0]) {
        let at = s.at(heading);
        assert!(Instant::now() < end, "{file}: the heading is at {at:?}");
        s.app.wait(Duration::from_millis(100)).unwrap();
    }
}

/// Presses the links of `text` that lead out of it: `times` is how often its
/// website was opened then.
fn to_the_data(s: &mut Screen, file: &str, text: &str, times: usize) {
    for link in ["To a program", "To the data"] {
        s.app.press(&format!("{text} >> text:{link}")).unwrap();
    }
    let end = Instant::now() + LONG;
    while s.app.screen().opened_urls().len() < times {
        assert!(Instant::now() < end, "{file}: the website was not opened");
        s.app.wait(Duration::from_millis(100)).unwrap();
    }
    assert_eq!(s.app.screen().opened_urls(), vec![GEO; times], "{file}");
}

/// Presses the links of `text` to files: those that lead to none say so and
/// leave `file` shown, the last one opens in a tab, and so does a link in
/// that. Then back to `file`.
fn to_the_methods(s: &mut Screen, file: &str, text: &str) {
    for (link, says) in [
        ("To nothing", "No such file in this project: docs/gone.md"),
        (
            "To the outside",
            "Outside this project, so not opened: ../outside.md",
        ),
        ("To the folder", "docs is a folder."),
    ] {
        s.app.press(&format!("{text} >> text:{link}")).unwrap();
        let says = support::literal(says);
        s.wait_for(&format!("id:problem-card >> text:{says}"));
        s.app.press("id:dismiss-problem").unwrap();
        (s.app.wait_for_gone("id:problem-card", LONG)).unwrap();
        assert!(s.shows(&format!("{text} >> text:{link}")), "{file}: {link}");
    }
    assert!(!s.shows("id:file-tab-docs/gone.md"), "{file}");
    let link = format!("{text} >> text:To the methods");
    s.app.press(&link).unwrap();
    s.wait_for("id:document >> text:/The counts/");
    s.app.press("id:markdown-view").unwrap();
    let link = format!("{MARKDOWN} >> text:The counts");
    s.wait_for(&link);
    s.app.press(&link).unwrap();
    s.wait_for("id:document >> text:/TSC22D3/");
    // Closed again: many tabs are shown as icons alone.
    for _ in 0..2 {
        s.keys("mod+w", 1);
    }
    s.app.press(&format!("id:file-{file}")).unwrap();
    s.wait_for(&format!("{text} >> text:To the genes"));
    assert!(!s.shows("id:file-tab-docs/my methods.md"), "{file}");
}

#[test]
fn no_page_runs_and_no_picture_is_asked_of_the_web_in_a_folder_that_is_not_trusted() {
    let Some(exe) = support::sandhilld() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let project = root.join("project");
    fs::create_dir_all(&project).unwrap();
    let picture = Pixmap::new(300, 200).unwrap().encode_png().unwrap();
    fs::write(project.join("small.png"), picture).unwrap();
    let web = "https://example.invalid/airway.png";
    let text = format!(
        "First line.\n\n```{{r}}\nDT::datatable(genes)\n```\n\nLast line.\n\n![Here](small.png)\n\n![There]({web})\n"
    );
    fs::write(project.join("pages.qmd"), &text).unwrap();
    fs::write(project.join("other.txt"), "GAPDH\n").unwrap();
    // A file beside another document than the one of its name.
    let docs = project.join("docs");
    fs::create_dir(&docs).unwrap();
    let methods = "# Cells\n\n[The counts](counts.txt)\n";
    fs::write(docs.join("my methods.md"), methods).unwrap();
    fs::write(docs.join("counts.txt"), "TSC22D3 of the airway\n").unwrap();
    fs::write(project.join("counts.txt"), "Not these\n").unwrap();
    fs::write(root.join("outside.md"), "Outside\n").unwrap();
    // A link, the pictures, and far below them the second heading of that
    // name: in the file, and in the notebook in another cell.
    let top = format!(
        "[To the genes](#genes-1)\n\n[To the data]({GEO})\n\n[To a program](file:///bin/ls)\n\n[To the methods](docs/my%20methods.md#cells)\n\n[To nothing](docs/gone.md)\n\n[To the outside](../outside.md)\n\n[To the folder](docs)\n\n# Genes\n\n![Here](small.png)\n\n![One]({web})\n\n![Two][b]\n\n<img src=\"{web}\" alt=\"Three\">\n\n[b]: {web}\n"
    );
    let words = "GSE52778: airway cells, dexamethasone against untreated.\n\n".repeat(40);
    let below = format!("{words}## 2. *Genes*\n\n{words}");
    fs::write(project.join("notes.md"), format!("{top}\n{below}")).unwrap();
    let cell = |id: &str, source: &str| serde_json::json!({"cell_type": "markdown", "id": id, "metadata": {}, "source": source});
    let cells = serde_json::json!({
        "cells": [cell("top", &top), cell("below", &below)],
        "metadata": {"kernelspec": {"name": "python3", "language": "python", "display_name": "Python 3"}},
        "nbformat": 4, "nbformat_minor": 5
    });
    fs::write(project.join("cells.ipynb"), cells.to_string()).unwrap();
    kept(&project, &text, "");
    let (mut s, mut serve) = start_restricted(&dir, &root, &exe, &project);
    s.app.press("text:pages.qmd").unwrap();
    let result = "id:result-chunk-1-0";
    s.wait_for(&format!("{result} >> id:result-open-viewer"));
    s.wait_for("id:picture-small.png >> id:page-picture");
    let says =
        support::literal("Restricted Mode: trust this folder to load pictures from the web.");
    let says = format!("id:picture-{web} >> text:{says}");
    s.wait_for(&says);
    // Nothing starts later either.
    s.app.wait(Duration::from_millis(1500)).unwrap();
    assert!(!s.shows(&format!("{result} >> id:page")), "it ran");
    assert!(!s.shows("id:picture-probe"), "the web was asked");
    assert!(s.shows(&says));
    assert!(
        !s.shows(&format!("{result} >> id:page-says")),
        "a place for it"
    );
    // The words below stand right under the line.
    let gap = s.at("text:Last line.").unwrap()[0] - s.at(result).unwrap()[0];
    assert!(gap < 120.0, "{gap} points for a line");

    // From here on no picture can be had, so one that is asked for in
    // rendered Markdown shows its description alone.
    s.app.fail_images("*").unwrap();
    let line = "Restricted Mode: trust this folder to load pictures from the web.";
    let documents = [("notes.md", MARKDOWN), ("cells.ipynb", CELL)];
    for (before, (file, text)) in documents.into_iter().enumerate() {
        s.app.press(&format!("text:{file}")).unwrap();
        if file == "notes.md" {
            s.wait_for("id:markdown-view");
            s.app.press("id:markdown-view").unwrap();
        }
        for alt in ["One", "Two", "Three"] {
            let says = support::literal(&format!("{alt} ({line})"));
            s.wait_for(&format!("{text} >> text:{says}"));
            assert!(!s.shows(&format!("{text} >> text:{alt}")), "{file}");
        }
        s.wait_for(&format!("{text} >> text:Here"));
        to_the_data(&mut s, file, text, before + 1);
        to_the_methods(&mut s, file, text);
        to_the_genes(&mut s, file, text);
    }

    s.say("trust");
    for alt in ["Here", "One", "Two", "Three"] {
        s.wait_for(&format!("{CELL} >> text:{alt}"));
    }
    assert!(!s.shows(&format!("{CELL} >> text:/Restricted Mode/")));
    s.app.press("id:file-tab-notes.md").unwrap();
    s.wait_for(MARKDOWN);
    s.app.scroll("id:markdown-rendered", px(-9000.0)).unwrap();
    to_the_data(&mut s, "notes.md, trusted", MARKDOWN, 3);
    to_the_genes(&mut s, "notes.md, trusted", MARKDOWN);
    s.app.press("id:file-tab-pages.qmd").unwrap();
    s.wait_for(&format!("{result} >> id:page"));
    s.wait_for(&format!("id:picture-{web} >> text:/^Could not be loaded/"));
    drop(s);
    let _ = serve.kill();
    let _ = serve.wait();
}
