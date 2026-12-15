//! Find changed genes (Juanjose, 2026-12-15, part 3 of
//! `docs/design/find-changed-genes-plan.md`, F6) on nsh's headless driver:
//! with one sample in every treatment and cell line, as GSE52778 has (the
//! names are the airway samples', the counts made up), four designs can't
//! run. Their reason is said once, above the designs; the footer only asks
//! for another; choosing the design that can run shows its formula.
//!
//! Against a test-owned sandhilld and a temporary home with IRkernel. R's
//! installed libraries are only read. Skips (with a message) unless
//! sandhilld is built and R has IRkernel. A file of its own, so its `HOME`
//! is its own process's.

#![cfg(target_os = "macos")]

use std::time::Duration;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::airway::{Airway, airway, changed_rail};
use support::recovery;

#[test]
fn a_reason_a_design_cannot_run_is_said_once() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    // One sample in every treatment and cell line, as GSE52778 has.
    let mut samples = Vec::new();
    for treatment in ["untreated", "dexamethasone"] {
        for line in ["N61311", "N052611", "N080611", "N061011"] {
            samples.push((format!("{treatment}_{line}"), treatment, line));
        }
    }
    let Some(Airway {
        mut serve,
        home,
        state,
        project,
    }) = airway(&exe, &root, &samples)
    else {
        return;
    };
    let mut app = recovery::open(&dir.app_daemon(&exe).unwrap(), &home, &state, &project);
    let wait = Duration::from_secs(120);
    app.wait_for_within("id:guide-header", wait).unwrap();
    let rail = changed_rail(&project);
    app.wait_for_within(&rail, wait).unwrap();
    app.press(&rail).unwrap();
    app.wait_for_within("id:de-within-each", wait)
        .unwrap_or_else(|e| panic!("{e}: {:?}", app.screen().texts()));
    app.press("id:de-within-each >> text:cell_line").unwrap();
    // Four designs need two samples in every combination: their reason
    // once, above the list (F6), and the footer says only to choose
    // another.
    app.wait_for_within("id:de-design-reason", wait).unwrap();
    assert_eq!(app.screen().count("id:de-design-reason").unwrap(), 1);
    app.wait_for_within(
        "id:guided-footer >> text:The chosen design can’t run with these samples: choose one that can.",
        wait,
    )
    .unwrap_or_else(|e| panic!("{e}: {:?}", app.screen().texts()));
    let same = "dexamethasone vs untreated, the same in every cell_line";
    app.press(&format!("id:de-designs >> text:{same}")).unwrap();
    app.wait_for_within(&format!("id:de-design-help >> text:{same}"), wait)
        .unwrap();
    app.wait_for_within("id:de-design-help >> text:~ cell_line + treatment", wait)
        .unwrap();
    app.wait_for_gone(
        "id:guided-footer >> text:The chosen design can’t run with these samples: choose one that can.",
        wait,
    )
    .unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
