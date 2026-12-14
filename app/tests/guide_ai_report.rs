//! A completed Bulk RNA-seq Report writes methods.txt beside the analysis.
//! A new AI conversation starts with the Guide chip alone.

#![cfg(target_os = "macos")]

use std::{fs, path::Path, time::Duration};

use sandhill_proto::{Call, GuidedReportWritten, QuickCard, REPORT_METHODS};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::{guide_world::world, recovery};

#[test]
fn a_report_does_not_attach_its_methods_to_a_new_conversation() {
    let Some(mut w) = world(true) else { return };
    let _: GuidedReportWritten = recovery::call(
        &w.socket,
        Call::GuidedReport {
            project: w.project.clone(),
            render: false,
        },
    );
    let project = Path::new(&w.project);
    assert!(project.join(REPORT_METHODS).is_file());

    let mut app = recovery::open(
        &w.dir.app_daemon(&w.exe).unwrap(),
        &w.home,
        &w.state,
        &w.project,
    );
    let wait = Duration::from_secs(60);
    app.wait_for_within("id:agent-start", wait).unwrap();
    app.wait_for_within("id:agent-guide-chip", wait).unwrap();
    let card = project.join(".sandhill/quick.json");
    app.wait_until("the Guide's counts table to load", wait, |_| {
        fs::read(&card)
            .ok()
            .and_then(|data| serde_json::from_slice::<QuickCard>(&data).ok())
            .is_some_and(|card| !card.tables.is_empty())
    })
    .unwrap();

    assert!(
        app.wait_for_within("id:agent-remove-ref", Duration::from_secs(2))
            .is_err(),
        "expected only the Guide chip, got {:?}",
        app.screen().texts()
    );
    assert!(
        !app.screen()
            .matches(&format!("id:agent-starter >> text:{REPORT_METHODS}"))
            .unwrap()
    );

    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}
