//! In a folder that isn't trusted, a Quarto page runs no web page kept with
//! the document: the result is its name and Open in the Viewer, as before.
//! It shows the pictures of its own folder that its text names, and asks
//! nothing of the web: the picture there says so
//! (`docs/design/done/quarto-page-plan.md`, phases 4 and 5). Trusted, the page
//! is there and the picture is asked for. nsh's headless driver loads
//! neither, so the internet isn't used.

#![cfg(target_os = "macos")]

use std::fs;
use std::time::Duration;

use resvg::tiny_skia::Pixmap;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::left::start_restricted;
use support::web::kept;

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

    s.say("trust");
    s.wait_for(&format!("{result} >> id:page"));
    s.wait_for("id:picture-probe");
    drop(s);
    let _ = serve.kill();
    let _ = serve.wait();
}
