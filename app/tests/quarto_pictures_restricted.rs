//! In a folder that isn't trusted, a Quarto page shows the pictures of its
//! own folder and asks nothing of the web: the picture there says so
//! (`docs/design/done/quarto-page-plan.md`, phase 5). Trusted, it is asked for.
//! nsh's headless driver loads no picture, so the internet isn't used.

#![cfg(target_os = "macos")]

use std::fs;
use std::time::Duration;

use resvg::tiny_skia::Pixmap;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::left::start_restricted;

#[test]
fn nothing_is_asked_of_the_web_in_restricted_mode() {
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
    let text = format!("![Here](small.png)\n\n![There]({web})\n\nThe end.\n");
    fs::write(project.join("airway.qmd"), text).unwrap();
    fs::write(project.join("other.txt"), "GAPDH\n").unwrap();
    let (mut s, mut serve) = start_restricted(&dir, &root, &exe, &project);
    s.app.press("text:airway.qmd").unwrap();
    s.wait_for("id:picture-small.png >> id:page-picture");
    let says =
        support::literal("Restricted Mode: trust this folder to load pictures from the web.");
    let says = format!("id:picture-{web} >> text:{says}");
    s.wait_for(&says);
    s.app.wait(Duration::from_millis(1500)).unwrap();
    assert!(!s.shows("id:picture-probe"), "asked");
    assert!(s.shows(&says));

    s.say("trust");
    s.wait_for("id:picture-probe");
    drop(s);
    let _ = serve.kill();
    let _ = serve.wait();
}
