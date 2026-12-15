//! Find changed genes, redesigned (Juanjose, 2026-12-15, part 3 of
//! `docs/design/find-changed-genes-plan.md`: option C, F1–F7) on nsh's
//! headless driver, with made-up counts named for GSE52778's human
//! airway samples (three cell lines, untreated or dexamethasone).
//!
//! Before a run the choices show and their help takes the right column;
//! the designs are named from the factors; each different reason a design
//! can't run is said once; Batch handling is a menu; chosen pairs have one
//! tick each with Swap; the cutoffs have their own Change…; there is no
//! Change… in the footer. Run closes the choices to one line of what runs;
//! after the run Change… shows them above the results.
//!
//! Against a test-owned sandhilld and a temporary home with IRkernel. R's
//! installed libraries are only read. Skips (with a message) unless
//! sandhilld is built and R has IRkernel; the run also needs DESeq2. A
//! file of its own, so its `HOME` is its own process's (the reason said
//! once is `find_changed_genes_reasons.rs`).

#![cfg(target_os = "macos")]

use std::{path::Path, time::Duration};

use sandhill_proto::{GuidedStepId, QuickLowExpression, QuickRequest};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::airway::{Airway, airway, changed_rail, r_has_deseq2, r_has_pinned_pubomixr, record};
use support::recovery;

#[test]
fn the_choices_show_before_a_run_and_wait_while_it_runs() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    // Two samples in every treatment and cell line: every design can run.
    let mut samples = Vec::new();
    for treatment in ["untreated", "dexamethasone"] {
        for line in ["N61311", "N052611", "N080611"] {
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

    let mut app = recovery::open(&dir.app_daemon(&exe).unwrap(), &home, &state, &project);
    let wait = Duration::from_secs(120);
    let shows = |app: &nsh_testing::Headless, query: &str| app.screen().matches(query).unwrap();
    app.wait_for_within("id:guide-header", wait).unwrap();
    let rail = changed_rail(&project);
    app.wait_for_within(&rail, wait).unwrap();
    app.press(&rail).unwrap();

    // Before a run: the choices show, their help in the right column, and
    // what the step makes in one sentence (F1, Q1340).
    app.wait_for_within("id:de-designs", wait)
        .unwrap_or_else(|e| panic!("{e}: {:?}", app.screen().texts()));
    app.wait_for_within("id:guide-step-notes >> text:The design", wait)
        .unwrap();
    app.wait_for_within("id:guide-step-notes >> text:Wald or LRT?", wait)
        .unwrap();
    app.wait_for_within("id:guide-step-notes >> text:Batch handling: None", wait)
        .unwrap();
    app.wait_for_within("text:/^It makes three figures/", wait)
        .unwrap();
    assert!(!shows(&app, "text:What this step makes"));
    assert!(!shows(&app, "id:guided-change"), "no Change… before a run");
    // The comparison and the cutoffs, each said once.
    app.wait_for_within("text:Compares dexamethasone vs untreated.", wait)
        .unwrap();
    app.wait_for_within(
        "text:Changed: adjusted p below 0.05 and more than 2-fold.",
        wait,
    )
    .unwrap();
    // The cutoffs' own Change… opens them, and closes them again.
    app.press("id:de-cutoffs-change").unwrap();
    app.wait_for_within("text:Adjusted p below", wait).unwrap();
    app.wait_for_within("id:de-cutoffs-change >> text:Hide Cutoffs", wait)
        .unwrap();
    app.press("id:de-cutoffs-change").unwrap();
    app.wait_for_gone("text:Adjusted p below", wait).unwrap();

    // Chosen pairs: one tick for the pair, Swap turns it round.
    app.wait_for_within("id:de-pairs >> text:dexamethasone vs untreated", wait)
        .unwrap();
    assert!(!shows(
        &app,
        "id:de-pairs >> text:untreated vs dexamethasone"
    ));
    app.press("id:de-pair-swap").unwrap();
    app.wait_for_within("id:de-pairs >> text:untreated vs dexamethasone", wait)
        .unwrap();
    app.press("id:de-pair-swap").unwrap();
    app.wait_for_within("id:de-pairs >> text:dexamethasone vs untreated", wait)
        .unwrap();

    // Within each cell_line: the designs named from the factors, the one
    // the words say first and chosen (F4).
    app.press("id:de-within-each >> text:cell_line").unwrap();
    let across = "dexamethasone vs untreated within each cell_line";
    app.wait_for_within(&format!("id:de-designs >> text:{across}"), wait)
        .unwrap();
    for named in [
        "each cell_line against N61311 within each treatment",
        "dexamethasone vs untreated, the same in every cell_line",
        "Does dexamethasone act differently by cell_line?",
        "Genes that differ by cell_line, in either treatment group",
    ] {
        assert!(
            shows(&app, &format!("id:de-designs >> text:{named}")),
            "{named}"
        );
    }
    app.wait_for_within(&format!("id:de-design-help >> text:{across}"), wait)
        .unwrap();
    app.wait_for_within(&format!("text:3 comparisons: {across}."), wait)
        .unwrap();
    assert!(!shows(&app, "id:de-design-reason"), "every design can run");

    // Batch handling is a menu (F5), its line in the help.
    app.press("id:de-batch").unwrap();
    app.wait_for_within("text:Pairs or donors in the model", wait)
        .unwrap();
    app.press("id:de-batch-choice-1").unwrap();
    app.wait_for_within(
        "id:guide-step-notes >> text:Batch handling: Batch in the model",
        wait,
    )
    .unwrap();
    app.wait_for_within("text:Which factor identifies the batches?", wait)
        .unwrap();
    app.press("id:de-batch").unwrap();
    app.wait_for_within("text:Unknown batches: SVA", wait)
        .unwrap();
    app.press("id:de-batch-choice-0").unwrap();
    app.wait_for_within("id:guide-step-notes >> text:Batch handling: None", wait)
        .unwrap();

    // Write my own formula: its rows at the left, what it may use at the
    // right.
    app.press("text:Write my own formula").unwrap();
    app.wait_for_within("id:de-formula", wait).unwrap();
    app.wait_for_within("id:guide-step-notes >> text:Your formula", wait)
        .unwrap();
    app.press("text:Ready-made design").unwrap();
    app.wait_for_within("id:de-designs", wait).unwrap();

    assert!(!shows(&app, "id:de-filter-count"));
    app.press("id:de-low-expression").unwrap();
    app.wait_for_within("id:de-filter-count", wait).unwrap();
    app.wait_for_within("id:de-filter-samples", wait).unwrap();
    app.wait_for_within("id:guide-step-notes >> text:Which genes are tested?", wait)
        .unwrap();

    if !r_has_deseq2(&home) {
        eprintln!("skipping the run: R has no DESeq2 or apeglm");
        drop(app);
        let _ = serve.kill();
        let _ = serve.wait();
        return;
    }
    // Run closes the choices: one line says what runs (F2).
    app.press("id:guided-run").unwrap();
    app.wait_for_within(
        &format!("text:/^DESeq2 · {across} · 3 results tables · no batch correction/"),
        wait,
    )
    .unwrap_or_else(|e| panic!("{e}: {:?}", app.screen().texts()));
    assert!(shows(&app, "id:de-running"));
    assert!(
        !shows(&app, "id:de-designs"),
        "the choices wait while it runs"
    );
    // Finished: the results, and Change… shows the choices above them.
    // The figures need PubOmixR at its pinned version.
    if !r_has_pinned_pubomixr(&home) {
        eprintln!(
            "skipping the finished page: R's PubOmixR is older than {}",
            sandhill_daemon::quick::setup::PUBOMIXR_VERSION
        );
        drop(app);
        let _ = serve.kill();
        let _ = serve.wait();
        return;
    }
    // Finished, or stopped: never wait out the whole time on a page that
    // can no longer get there (an error from R, or the Guide's own line,
    // such as a figure not drawn for want of PubOmixR).
    let long = Duration::from_secs(600);
    app.wait_until("the step to finish or stop", long, |screen| {
        screen.matches("id:guided-change").unwrap()
            || screen.matches("id:de-error").unwrap()
            || screen.matches("id:guide-error").unwrap()
    })
    .unwrap();
    assert!(
        shows(&app, "id:guided-change"),
        "the step finished: {:?}",
        app.screen().texts()
    );
    assert!(!shows(&app, "id:de-designs"));
    app.wait_for_within("id:guide-step-notes >> id:de-filter-summary", wait)
        .unwrap();
    let saved = record(Path::new(&project));
    let changed = saved
        .steps
        .iter()
        .find(|s| s.id == GuidedStepId::Changed)
        .unwrap();
    let filter = changed.requests.iter().find_map(|request| match request {
        QuickRequest::Differential { settings, .. } => settings.low_expression,
        _ => None,
    });
    assert_eq!(
        filter,
        Some(QuickLowExpression {
            min_count: 10,
            min_samples: 4
        })
    );
    let facts = &changed.facts["expression_filter"];
    let kept = facts["kept"].as_u64().unwrap();
    assert!(kept < 300);
    assert_eq!(facts["removed"], 300 - kept);
    assert!(
        changed
            .methods
            .as_deref()
            .unwrap()
            .contains("at least 10 in at least 4 included samples")
    );
    app.press("id:guided-change").unwrap();
    app.wait_for_within("id:de-designs", wait).unwrap();
    app.wait_for_within("id:guide-step-notes >> text:The design", wait)
        .unwrap();
    app.wait_for_within("id:guided-change >> text:Hide Choices", wait)
        .unwrap();
    app.wait_for_within("id:de-filter-count", wait).unwrap();
    // After a run the comparisons are said on the result's line only.
    assert!(!shows(&app, "id:de-comparisons"));
    app.press("id:guided-change").unwrap();
    app.wait_for_gone("id:de-designs", wait).unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
