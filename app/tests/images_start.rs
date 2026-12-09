//! Start an Analysis from microscope images in Welcome (on the main
//! window's Start page from 2026-12-01 until stage 1 of
//! `docs/design/done/welcome-back-plan.md`), on nsh's headless driver, against a test-owned sandhilld and a
//! temporary home: "Immunofluorescence images", Your images finding the
//! files by their names (an empty folder first), a sample sheet chosen,
//! removed and chosen again, Name and place, Back and on again, then the
//! Guide on Your images. The reads side has `fastq_start.rs`.
//!
//! Skips when sandhilld or the test Python kernel is missing. A file of
//! its own, so its `HOME` is its own process's.

#![cfg(target_os = "macos")]

use std::process::Stdio;
use std::time::Duration;

use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::literal;

#[test]
fn start_from_microscope_images_and_name_the_analysis() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    if common::python_with_ipykernel().is_none() {
        return;
    }
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let home = root.join("home");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let checks = root.join("checks");
    std::fs::create_dir_all(&checks).unwrap();
    let lab = root.join("lab");
    // Two samples and their controls, two fields each, found by their
    // endings only (nothing reads them before the Guide's first step).
    let images = lab.join("vessels");
    std::fs::create_dir_all(&images).unwrap();
    for sample in ["control_1", "control_2", "treated_1", "treated_2"] {
        for field in 1..=2 {
            std::fs::write(images.join(format!("{sample}_field0{field}.czi")), "x").unwrap();
        }
    }
    let sheet = lab.join("samples.csv");
    std::fs::write(
        &sheet,
        "sample,group\ncontrol_1,control\ncontrol_2,control\ntreated_1,treated\ntreated_2,treated\n",
    )
    .unwrap();
    let empty = lab.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let analyses = lab.join("analyses");
    std::fs::create_dir_all(&analyses).unwrap();
    // Set-up of R and Python put off: the main window opens on its Start
    // page.
    let app_dir = home.join(".sandhill/app");
    std::fs::create_dir_all(&app_dir).unwrap();
    std::fs::write(
        app_dir.join("gpui.json"),
        r#"{"environmentSetupDeferred":true}"#,
    )
    .unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .envs(common::daemon_env(dir.path(), true))
            .stdin(Stdio::null())
            .stderr(Stdio::null()),
        &socket,
    );
    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        std::env::set_var("SANDHILL_CHECKS", &checks);
        support::set_daemon(&dir, &exe, &state, true);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::remove_var("SANDHILL_APPEARANCE");
        std::env::set_var("SANDHILL_GLASS", "1");
    }
    sandhill::init().unwrap();

    let config = support::app_config(1400.0, 1000.0);
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);

    // Welcome on Start an Analysis (stage 1 of
    // `docs/design/done/welcome-back-plan.md`), the check aid's `welcome page
    // analysis` standing for its sidebar row. The main window's Start page
    // draws the same steps until stage 4, so each press is Welcome's.
    std::fs::write(
        checks.join("commands"),
        "welcome show\nwelcome page analysis\n",
    )
    .unwrap();
    let w = |selector: &str| format!("id:welcome-page >> {selector}");
    app.wait_for_within(&w("text:What do you have?"), long)
        .unwrap();
    app.press(&w("id:analysis-own-data")).unwrap();
    // The bench kinds sit under the second pill (Q1016).
    app.wait_for_within(&w("text:Images, blots and qPCR"), long)
        .unwrap();
    app.press(&w("text:Images, blots and qPCR")).unwrap();
    app.wait_for_within(&w("id:analysis-immunofluorescence"), long)
        .unwrap();
    app.press(&w("id:analysis-immunofluorescence")).unwrap();
    app.wait_for_within(&w("text:Your images"), long).unwrap();
    app.wait_for_within(&w("text:Find cells on:"), long)
        .unwrap();
    app.wait_until("This Mac is connected", long, |screen| {
        screen
            .enabled(&w("id:analysis-choose-images"))
            .unwrap_or(false)
    })
    .unwrap();
    assert!(
        !app.screen()
            .enabled(&w("id:analysis-images-continue"))
            .unwrap()
    );

    // An empty folder: nothing found, said with the endings looked for.
    app.on_pick_paths(vec![empty.clone()]).unwrap();
    app.press(&w("id:analysis-choose-images")).unwrap();
    app.wait_for_within(
        &w(&format!(
            "text:{}",
            literal(&format!(
                "No microscope files found in {}. Sandhill looks for .czi, .lif, .nd2, .oir, OME-TIFF and TIFF files in it and below it.",
                empty.display()
            ))
        )),
        long,
    )
    .unwrap();
    assert!(
        !app.screen()
            .enabled(&w("id:analysis-images-continue"))
            .unwrap()
    );

    // The images: eight Zeiss files, by their names.
    app.on_pick_paths(vec![images.clone()]).unwrap();
    app.press(&w("id:analysis-choose-images")).unwrap();
    app.wait_for_within(
        &w(&format!(
            "text:{}",
            literal(&format!("8 microscope files, 8 B, in {}", images.display()))
        )),
        long,
    )
    .unwrap();
    app.wait_for_within(
        "text:8 Zeiss .czi, by their names. Their channels and settings are read in the first step, on this Mac.",
        long,
    )
    .unwrap();
    assert!(
        app.screen()
            .enabled(&w("id:analysis-images-continue"))
            .unwrap()
    );

    // A sample sheet: chosen, removed, chosen again; a file that isn't a
    // table is refused.
    app.on_pick_paths(vec![images.join("control_1_field01.czi")])
        .unwrap();
    app.press(&w("id:analysis-choose-images-sheet")).unwrap();
    app.wait_for_within(
        "text:Choose a table: CSV, TSV, text or Excel, gzipped or not.",
        long,
    )
    .unwrap();
    app.on_pick_paths(vec![sheet.clone()]).unwrap();
    app.press(&w("id:analysis-choose-images-sheet")).unwrap();
    app.wait_for_within(&w("text:Remove the Sample Sheet"), long)
        .unwrap();
    app.wait_for_within(
        &w(&format!("text:{}", literal(&sheet.to_string_lossy()))),
        long,
    )
    .unwrap();
    app.press(&w("id:analysis-choose-images-sheet")).unwrap();
    app.wait_for_within(&w("text:Choose a Sample Sheet…"), long)
        .unwrap();
    app.on_pick_paths(vec![sheet.clone()]).unwrap();
    app.press(&w("id:analysis-choose-images-sheet")).unwrap();
    app.wait_for_within(&w("text:Remove the Sample Sheet"), long)
        .unwrap();

    // Name and place: named after the folder, beside it, on This Mac;
    // Back keeps what was found.
    app.press(&w("id:analysis-images-continue")).unwrap();
    app.wait_for_within(&w("text:Name and place"), long)
        .unwrap();
    assert_eq!(
        app.screen().input_text(&w("id:analysis-name")).unwrap(),
        Some("vessels analysis")
    );
    app.wait_for_within(
        &w(&format!("text:{}", literal(&lab.to_string_lossy()))),
        long,
    )
    .unwrap();
    app.wait_for_within(&w("text:Device: This Mac"), long)
        .unwrap();
    assert!(
        app.screen()
            .enabled(&w("id:analysis-change-parent"))
            .unwrap()
    );
    assert!(app.screen().enabled(&w("id:analysis-create")).unwrap());
    app.press(&w("id:analysis-back")).unwrap();
    app.wait_for_within(&w("id:analysis-images-found"), long)
        .unwrap();
    app.wait_for_within(&w("text:Remove the Sample Sheet"), long)
        .unwrap();
    app.press(&w("id:analysis-images-continue")).unwrap();
    app.wait_for_within(&w("text:Name and place"), long)
        .unwrap();
    app.on_pick_paths(vec![analyses.clone()]).unwrap();
    app.press(&w("id:analysis-change-parent")).unwrap();
    app.wait_for_within(
        &w(&format!("text:{}", literal(&analyses.to_string_lossy()))),
        long,
    )
    .unwrap();
    app.press(&w("id:analysis-create")).unwrap();
    let made = analyses.join("vessels analysis");
    let record = support::analysis_record(&made);
    assert_eq!(record["kind"], "immunofluorescence", "{record}");
    assert_eq!(record["name"], "vessels analysis", "{record}");

    // The Guide, on Your images, in the main window.
    app.wait_for_within("id:guide-header", long).unwrap();
    app.wait_for_within(
        "text:Immunofluorescence images · 8 files, not read yet",
        long,
    )
    .unwrap();
    app.wait_for_within("text:1 Your images", long).unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
