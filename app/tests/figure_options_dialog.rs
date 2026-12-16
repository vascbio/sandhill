//! A Guide figure's Options… as a dialog (Juanjose, 2026-12-15: "在option里
//! 修改火山图或者其他图的参数会立即应用，有时候还没有输完就失去输入焦点了" and
//! "滚动到下面的图设置完参数确认后会自动跳到页面最上面…最好用新对话窗口来设置
//! 参数，而不是新的页面") on nsh's headless driver, after a real Find changed
//! genes run on made-up counts named for GSE52778's airway samples.
//!
//! The dialog floats over the page, which stays where it was scrolled to;
//! typing keeps the keyboard and draws nothing, past the half second the
//! panel used to wait before drawing; Preview draws; Keep saves and closes,
//! the page still where it was; Cancel too.
//!
//! Against a test-owned sandhilld and a temporary home with IRkernel. R's
//! installed libraries are only read. Skips (with a message) unless
//! sandhilld is built, R has IRkernel, DESeq2 and PubOmixR at its pinned
//! version. A file of its own, so its `HOME` is its own process's.

#![cfg(target_os = "macos")]

use std::time::Duration;

use nsh_core::geometry::px;
use sandhill_proto::{GuidedStepId, QuickPlot, QuickRequest};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::airway::{Airway, airway, changed_rail, r_has_deseq2, r_has_pinned_pubomixr, record};
use support::recovery;

/// Where a view is on screen, from the window's top.
fn top(app: &nsh_testing::Headless, selector: &str) -> f32 {
    app.screen()
        .layout(selector)
        .unwrap()
        .unwrap_or_else(|| panic!("{selector} is laid out"))
        .bounds
        .origin
        .y
        .0
}

#[test]
fn options_is_a_dialog_that_keeps_the_keyboard_and_the_page() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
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
    if !r_has_deseq2(&home) || !r_has_pinned_pubomixr(&home) {
        eprintln!(
            "skipping: R needs DESeq2, apeglm and PubOmixR {}",
            sandhill_daemon::quick::setup::PUBOMIXR_VERSION
        );
        let _ = serve.kill();
        let _ = serve.wait();
        return;
    }
    let mut app = recovery::open(&dir.app_daemon(&exe).unwrap(), &home, &state, &project);
    let wait = Duration::from_secs(120);
    let shows = |app: &nsh_testing::Headless, query: &str| app.screen().matches(query).unwrap();
    app.wait_for_within("id:guide-header", wait).unwrap();
    let rail = changed_rail(&project);
    app.wait_for_within(&rail, wait).unwrap();
    app.press(&rail).unwrap();
    app.wait_for_within("id:de-designs", wait).unwrap();
    // R starts its session as the project opens: Run once it is free (a
    // run asked while it is busy is refused, and asked again).
    let long = Duration::from_secs(600);
    for _ in 0..10 {
        app.press("id:guided-run").unwrap();
        app.wait_until("Find changed genes to finish or stop", long, |screen| {
            screen.matches("id:guided-change").unwrap()
                || screen.matches("id:de-error").unwrap()
                || screen.matches("id:guide-error").unwrap()
        })
        .unwrap();
        if !app
            .screen()
            .shows("daemon error: the session is busy running code; try again once it is idle")
        {
            break;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    if !shows(&app, "id:guided-change") {
        if shows(&app, "id:de-error-message") {
            app.press("id:de-error-message").unwrap();
            std::thread::sleep(Duration::from_millis(500));
        }
        panic!("Find changed genes stopped: {:?}", app.screen().texts());
    }

    // The heatmap, the step's last figure, further down the page.
    let heatmap = record(std::path::Path::new(&project))
        .steps
        .iter()
        .find(|s| s.id == GuidedStepId::Changed)
        .and_then(|s| s.figures.iter().find(|f| f.label == "Heatmap"))
        .map(|f| f.file.clone())
        .expect("a heatmap");
    let open = format!("id:figure-options-open-{heatmap}");
    app.wait_for_within(&open, wait).unwrap();
    // A shorter window, as a laptop's, so the heatmap is further down
    // than the page shows.
    app.set_viewport(nsh_core::geometry::size(px(1650.0), px(620.0)))
        .unwrap();
    std::thread::sleep(Duration::from_millis(500));
    app.scroll("id:guide-page", px(300.0))
        .unwrap_or_else(|e| panic!("the page scrolls: {e}"));
    let before = top(&app, &open);

    // Cancel: nothing changes, the page where it was.
    app.press(&open).unwrap();
    app.wait_for_within("id:figure-options-dialog", wait)
        .unwrap();
    app.wait_for_within("text:Heatmap options", wait).unwrap();
    assert!(
        shows(&app, "id:guide-page"),
        "the page stays under the dialog"
    );
    app.press("id:figure-options-cancel").unwrap();
    app.wait_for_gone("id:figure-options-dialog", wait).unwrap();
    assert!(
        (top(&app, &open) - before).abs() < 1.0,
        "Cancel keeps the page"
    );

    // Typing keeps the keyboard and draws nothing, past the half second
    // the panel used to wait before drawing.
    app.press(&open).unwrap();
    app.wait_for_within("id:figure-options-dialog", wait)
        .unwrap();
    app.wait_for_gone("id:figure-options-status >> text:Drawing…", wait)
        .ok();
    app.wait_until("the first picture", wait, |screen| {
        !screen.shows("Drawing…") && !screen.shows("Waiting for R…")
    })
    .unwrap();
    let field = "id:figure-options-title";
    let node = app.screen().id(field).unwrap();
    app.type_text(field, "Dexameth").unwrap();
    std::thread::sleep(Duration::from_millis(1200));
    app.press_keys(&["a", "s", "o", "n", "e"]).unwrap();
    std::thread::sleep(Duration::from_millis(1200));
    assert_eq!(
        app.screen().input_text(field).unwrap(),
        Some("Dexamethasone"),
        "every key reached the field"
    );
    assert_eq!(app.screen().id(field).unwrap(), node, "the field was kept");
    assert!(!shows(&app, "text:Drawing…"), "typing draws nothing");

    // Preview draws; Keep saves and closes, the page where it was.
    app.press("id:figure-options-preview").unwrap();
    app.wait_until("the preview drawn", wait, |screen| {
        !screen.shows("Drawing…") && !screen.shows("Waiting for R…")
    })
    .unwrap();
    app.press("id:figure-options-keep").unwrap();
    app.wait_for_gone("id:figure-options-dialog", wait)
        .unwrap_or_else(|e| panic!("{e}: {:?}", app.screen().texts()));
    app.wait_for_within(&format!("id:figure-own-options-{heatmap}"), wait)
        .unwrap();
    assert!(
        (top(&app, &open) - before).abs() < 1.0,
        "Keep keeps the page: {before} then {}",
        top(&app, &open)
    );
    // Closing the dialog updates the page before the ordered save has finished.
    app.wait_until("the heatmap title saved in the analysis record", wait, |_| {
        record(std::path::Path::new(&project))
            .steps
            .iter()
            .find(|s| s.id == GuidedStepId::Changed)
            .is_some_and(|s| {
                s.requests.iter().any(|request| {
                    matches!(request,
                        QuickRequest::Plot { plot: QuickPlot::ResultsHeatmap, settings, .. }
                            if settings.figure.as_ref().and_then(|f| f.title.as_deref()) == Some("Dexamethasone")
                    )
                })
            })
    })
    .unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
