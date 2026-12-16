//! Pathways, redesigned (Juanjose, 2026-12-16, `docs/design/pathways-plan.md`:
//! option C with Method a menu too, P2–P5 A) on nsh's headless driver, with
//! made-up counts named for GSE52778's human airway samples.
//!
//! Before a run the choices show, their help in the right column: Method
//! and Gene sets are menus, the cutoffs one line with its own Change…, and
//! only what the method takes is shown (P3): no gene set sizes with
//! g:Profiler, Merge similar GO terms only for clusterProfiler on GO.
//! KEGG's licence is in its help, not its name. There is no Change… in the
//! footer before a run. (The made-up genes have no symbols, so the run
//! itself, the "Found with" line and the folded comparisons are checked on
//! real counts, `docs/design/ui/pathways/built.html`.)
//!
//! Against a test-owned sandhilld and a temporary home with IRkernel. R's
//! installed libraries are only read. Skips (with a message) unless
//! sandhilld is built and R has IRkernel and DESeq2.

#![cfg(target_os = "macos")]

use std::time::Duration;

use sandhill_proto::GuidedStepId;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::airway::{Airway, airway, changed_rail, r_has_deseq2, record, step_index};
use support::recovery;

#[test]
fn the_pathways_choices_are_menus_with_their_help_beside() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let mut samples = Vec::new();
    for treatment in ["untreated", "dexamethasone"] {
        for line in ["N61311", "N052611"] {
            for copy in 1..=2 {
                samples.push((format!("{treatment}_{line}_{copy}"), treatment, line));
            }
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
    if !r_has_deseq2(&home) {
        eprintln!("skipping: R has no DESeq2 or apeglm");
        let _ = serve.kill();
        let _ = serve.wait();
        return;
    }

    let mut app = recovery::open(&dir.app_daemon(&exe).unwrap(), &home, &state, &project);
    let wait = Duration::from_secs(120);
    let shows = |app: &nsh_testing::Headless, query: &str| app.screen().matches(query).unwrap();
    app.wait_for_within("id:guide-header", wait).unwrap();
    // Find changed genes first: Pathways runs on its results.
    let rail = changed_rail(&project);
    app.wait_for_within(&rail, wait).unwrap();
    app.press(&rail).unwrap();
    app.wait_for_within("id:de-designs", wait).unwrap();
    // The session reads the counts first and refuses a run until it is
    // idle, with no mark on the page for it: a refused Run is pressed again.
    let long = Duration::from_secs(600);
    for _ in 0..15 {
        app.press("id:guided-run").unwrap();
        app.wait_until("Find changed genes to finish or stop", long, |screen| {
            screen.matches("id:guided-change").unwrap()
                || screen.matches("id:de-error").unwrap()
                || screen.matches("id:guide-error").unwrap()
        })
        .unwrap();
        if !shows(&app, "text:/session is busy/") {
            break;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    if !shows(&app, "id:guided-change") {
        eprintln!(
            "skipping the Pathways page: Find changed genes didn't finish: {:?}",
            app.screen().texts()
        );
        drop(app);
        let _ = serve.kill();
        let _ = serve.wait();
        return;
    }
    let pathways = format!(
        "id:guided-step-{}",
        step_index(
            &record(std::path::Path::new(&project)),
            GuidedStepId::Pathways
        )
    );
    app.press(&pathways).unwrap();

    // Before a run: the choices show, their help in the right column, the
    // comparison said once; no Change… in the footer (P1, option C).
    app.wait_for_within("id:pathways-method", wait)
        .unwrap_or_else(|e| panic!("{e}: {:?}", app.screen().texts()));
    app.wait_for_within("text:For dexamethasone vs untreated.", wait)
        .unwrap();
    let notes = |text: &str| format!("id:guide-step-notes >> text:{text}");
    app.wait_for_within(
        &notes("The method: Over-representation (clusterProfiler)"),
        wait,
    )
    .unwrap();
    app.wait_for_within(&notes("The gene sets: GO biological process"), wait)
        .unwrap();
    app.wait_for_within(&notes("Merge similar GO terms"), wait)
        .unwrap();
    assert!(!shows(&app, "id:guided-change"), "no Change… before a run");
    let cutoffs =
        "Terms: adjusted p below 0.05, gene sets of 10 to 500 genes, similar GO terms not merged.";
    app.wait_for_within(&format!("id:pathways-cutoffs >> text:{cutoffs}"), wait)
        .unwrap();
    // The old rows of buttons are gone: one menu each.
    assert!(!shows(&app, "text:GO cellular component"));
    assert!(!shows(&app, "text:GSEA (fgsea)"));

    // Method is a menu (his note on P1). g:Profiler takes no sizes and no
    // merging, so neither shows (P3); its help says so.
    app.press("id:pathways-method").unwrap();
    app.wait_for_within("text:GSEA (fgsea)", wait).unwrap();
    app.press("id:pathways-method-choice-1").unwrap();
    app.wait_for_within(
        "id:pathways-cutoffs >> text:Terms: adjusted p below 0.05.",
        wait,
    )
    .unwrap();
    app.wait_for_within(&notes("/g:Profiler tests gene sets of every size/"), wait)
        .unwrap();
    app.wait_for_gone(&notes("Merge similar GO terms"), wait)
        .unwrap();

    // Gene sets is a menu: KEGG's licence in its help, not its name.
    app.press("id:pathways-method").unwrap();
    app.press("id:pathways-method-choice-0").unwrap();
    app.press("id:pathways-sets").unwrap();
    app.wait_for_within("text:KEGG pathways", wait).unwrap();
    assert!(!shows(&app, "text:/free for academic use/"));
    app.press("id:pathways-sets-choice-3").unwrap();
    app.wait_for_within(&notes("The gene sets: KEGG pathways"), wait)
        .unwrap();
    app.wait_for_within(&notes("Free for academic use."), wait)
        .unwrap();
    app.wait_for_gone(&notes("Merge similar GO terms"), wait)
        .unwrap();
    app.press("id:pathways-sets").unwrap();
    app.press("id:pathways-sets-choice-0").unwrap();
    app.wait_for_within(&notes("The gene sets: GO biological process"), wait)
        .unwrap();

    // The cutoffs' own Change… opens the numbers and the tick in place.
    assert!(!shows(&app, "text:Terms with an adjusted p below"));
    app.press("id:pathways-cutoffs-change").unwrap();
    app.wait_for_within("text:Terms with an adjusted p below", wait)
        .unwrap();
    app.wait_for_within("text:Gene sets of", wait).unwrap();
    app.wait_for_within("id:pathways-cutoffs-change >> text:Hide Cutoffs", wait)
        .unwrap();
    app.press("id:pathways-cutoffs-change").unwrap();
    app.wait_for_gone("text:Terms with an adjusted p below", wait)
        .unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
