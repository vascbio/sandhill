//! In a folder that isn't trusted, a Quarto page runs no web page kept with
//! the document: the result is its name and Open in the Viewer, as before
//! (`docs/design/done/quarto-page-plan.md`, phase 4). Trusted, the page is there.

#![cfg(target_os = "macos")]

use std::fs;
use std::time::Duration;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::left::start_restricted;
use support::web::kept;

#[test]
fn no_page_runs_in_a_folder_that_is_not_trusted() {
    let Some(exe) = support::sandhilld() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let project = root.join("project");
    fs::create_dir_all(&project).unwrap();
    let text = "First line.\n\n```{r}\nDT::datatable(genes)\n```\n\nLast line.\n";
    fs::write(project.join("pages.qmd"), text).unwrap();
    fs::write(project.join("other.txt"), "GAPDH\n").unwrap();
    kept(&project, text, "");
    let (mut s, mut serve) = start_restricted(&dir, &root, &exe, &project);
    s.app.press("text:pages.qmd").unwrap();
    let result = "id:result-chunk-1-0";
    s.wait_for(&format!("{result} >> id:result-open-viewer"));
    s.app.wait(Duration::from_millis(1200)).unwrap();
    assert!(!s.shows(&format!("{result} >> id:page")), "it ran");
    assert!(
        !s.shows(&format!("{result} >> id:page-says")),
        "a place for it"
    );
    // The words below stand right under the line.
    let gap = s.at("text:Last line.").unwrap()[0] - s.at(result).unwrap()[0];
    assert!(gap < 120.0, "{gap} points for a line");

    s.say("trust");
    s.wait_for(&format!("{result} >> id:page"));
    drop(s);
    let _ = serve.kill();
    let _ = serve.wait();
}
