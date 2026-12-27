//! Western blot has one control group (Juanjose, 2026-12-23): the one chosen
//! last, in Normalise or in Compare groups' Change…, is on both pages and is
//! what R compares with. A comparison made with another is out of date and
//! shows nothing, and so is the report after it.
//!
//! Compare groups runs in real R. Needs what `qpcr_figures.rs` needs, and
//! skips with a message as it does.

use std::path::Path;
use std::time::Duration;

use nsh_core::PasteEvent;
use nsh_testing::Headless;
use sandhill_proto::{
    BLOTS_COMPARE, Call, GUIDED_RECORD, GuidedAnalysis, GuidedBlots, GuidedStatus, GuidedStepId,
    ImageComparison, ImageGroupTest, ImageSample, QuickRequest,
};
use serde_json::{Value, json};

use crate::support;

use support::bench_errors::{
    BLOTS_SETTLED, COMPARE, End, choose, close, drawn, on_page, open, open_with, press_once_on,
    signal_r,
};
use support::guide_bench::blots_measured_world;
use support::guide_held::{LONG, answers, ends_soon, open_again, press_close, sessions};
use support::guide_peaks::{open_step, report, step, texts, wait_for, wait_record};
use support::guide_world::{World, record};
use support::{wait_outside, welcome_back};

const NORMALISE: GuidedStepId = GuidedStepId::Normalise;
const REPORT: GuidedStepId = GuidedStepId::Report;
const FIRST_LANE: &str = "id:blots-normalised-0";
const FIRST_ROW: &str = "id:blots-fold-0";
const FIXED: &str = "Fixed point: each blot divided by its control lanes";
const WELCH: &str = "Independent samples (Welch’s t-test or ANOVA)";

fn finished(status: GuidedStatus) -> bool {
    matches!(status, GuidedStatus::Done | GuidedStatus::Warning)
}

/// The control Normalise keeps.
fn control(analysis: &GuidedAnalysis) -> String {
    let normalise = analysis.blots.as_ref().unwrap().normalise.as_ref();
    normalise.unwrap().reference.clone().unwrap()
}

/// What Compare groups last ran with, and the group R compared with.
fn compared(analysis: &GuidedAnalysis) -> (ImageComparison, String) {
    let step = step(analysis, COMPARE);
    let asked = step.requests.iter().find_map(|request| match request {
        QuickRequest::QpcrCompare { settings, .. } => Some(settings.comparison.clone()),
        _ => None,
    });
    let with = step.facts["reference"].as_str().unwrap().to_owned();
    (asked.unwrap(), with)
}

/// Compare groups' first run, from Normalise's control as it is.
fn compare_first(app: &mut Headless, w: &World) -> Vec<String> {
    open_step(app, &w.project, COMPARE, "id:guided-continue");
    app.press("id:guided-continue").unwrap();
    let figures = drawn(app, w, COMPARE);
    wait_for(app, FIRST_ROW);
    wait_for(app, BLOTS_SETTLED);
    figures
}

/// Another control in Normalise's Change….
fn normalise_with(app: &mut Headless, w: &World, group: &str) {
    open_step(app, &w.project, NORMALISE, FIRST_LANE);
    press_once_on(app, "id:blots-normalise-change-open");
    wait_for(app, "id:blots-normalise-change");
    choose(app, "id:blots-normalise-reference", group);
    wait_record(app, w, "the control saved", |now| control(now) == group);
    wait_for(app, &format!("text:Fold of {group}"));
}

/// Change… in Compare groups: a control, a test or both, then Compare Again.
fn change(app: &mut Headless, control: Option<&str>, test: Option<&str>) {
    press_once_on(app, "id:blots-change-open");
    wait_for(app, "id:blots-change");
    for (list, choice) in [
        ("id:blots-change-reference", control),
        ("id:blots-change-test", test),
    ] {
        if let Some(choice) = choice {
            choose(app, list, choice);
        }
    }
    press_once_on(app, "id:blots-compare-again");
}

/// Compare groups run to its end with this control.
fn runs_with(app: &mut Headless, w: &World, group: &str) {
    wait_record(app, w, "the groups compared again", |now| {
        let step = step(now, COMPARE);
        finished(step.status) && step.facts["reference"] == group
    });
    drawn(app, w, COMPARE);
    wait_for(app, FIRST_ROW);
    wait_for(app, BLOTS_SETTLED);
    both_pages_show(app, w, group);
}

/// The record and both pages have this one control.
fn both_pages_show(app: &mut Headless, w: &World, group: &str) {
    assert_eq!(control(&record(&w.project)), group);
    open_step(app, &w.project, NORMALISE, &format!("text:Fold of {group}"));
    let against = format!("text:/Each group is compared with {group}/");
    open_step(app, &w.project, COMPARE, &against);
}

/// Compare groups has nothing of an older result, in its record or page.
fn put_away(app: &mut Headless, w: &World, older: &[String]) {
    wait_record(app, w, "Compare groups out of date", |now| {
        step(now, COMPARE).status == GuidedStatus::OutOfDate
    });
    open_step(app, &w.project, COMPARE, "id:blots-figure");
    assert!(!on_page(app, older), "{}", texts(app));
    assert!(!app.screen().matches(FIRST_ROW).unwrap(), "{}", texts(app));
}

/// The numbers R made: the step's rows and sentence, and every table.
fn numbers(w: &World) -> Value {
    let now = record(&w.project);
    let step = step(&now, COMPARE);
    let folder = Path::new(&w.project);
    let read = |file: &str| std::fs::read_to_string(folder.join(file)).unwrap();
    let explore = step.facts["explore_file"].as_str();
    let explore = explore.map(|file| {
        let beside = Path::new(BLOTS_COMPARE).parent().unwrap().join(file);
        let file = if folder.join(file).is_file() {
            Path::new(file)
        } else {
            &beside
        };
        read(file.to_str().unwrap())
    });
    json!({
        "facts": step.facts, "sentence": step.sentence, "methods": step.methods,
        "checks": step.checks, "comparison": compared(&now).0,
        "table": read(BLOTS_COMPARE), "explore": explore,
        "normalised": now.blots.as_ref().unwrap().normalise,
        "loading": self::step(&now, NORMALISE).requests,
    })
}

/// The numbers of an analysis whose control is Enza from the start.
fn fresh(w: World, test: Option<&str>) -> Value {
    let mut app = open(&w);
    normalise_with(&mut app, &w, "Enza");
    drawn(&mut app, &w, NORMALISE);
    press_once_on(&mut app, "id:guided-continue");
    runs_with(&mut app, &w, "Enza");
    if test.is_some() {
        change(&mut app, None, test);
        wait_record(&mut app, &w, "the other test", |now| {
            compared(now).0.test != ImageGroupTest::Blocked && finished(step(now, COMPARE).status)
        });
        runs_with(&mut app, &w, "Enza");
    }
    let numbers = numbers(&w);
    close(app, w);
    numbers
}

/// The numbers after the groups were compared with Vehicle, with `test`, and
/// the control was changed to Enza in Normalise.
fn changed(w: World, test: Option<&str>) -> Value {
    let mut app = open(&w);
    compare_first(&mut app, &w);
    if test.is_some() {
        change(&mut app, None, test);
        wait_record(&mut app, &w, "the other test", |now| {
            compared(now).0.test != ImageGroupTest::Blocked && finished(step(now, COMPARE).status)
        });
    }
    assert_eq!(compared(&record(&w.project)).1, "Vehicle");
    normalise_with(&mut app, &w, "Enza");
    drawn(&mut app, &w, NORMALISE);
    press_once_on(&mut app, "id:guided-continue");
    runs_with(&mut app, &w, "Enza");
    let numbers = numbers(&w);
    close(app, w);
    numbers
}

fn the_same_as_from_the_start(test: Option<&str>) {
    // Both are made before the app opens either.
    let worlds = [(); 2].map(|()| blots_measured_world("codex"));
    let [Some(first), Some(second)] = worlds else {
        return;
    };
    let (changed, fresh) = (changed(first, test), fresh(second, test));
    let rows = fresh["facts"]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(
        rows.iter().all(|row| row["reference"] == "Enza"),
        "{rows:?}"
    );
    assert_eq!(changed, fresh);
}

/// Each blot a block, as Sandhill compares three blots.
#[test]
fn a_control_changed_in_normalise_gives_a_fresh_analysiss_numbers() {
    the_same_as_from_the_start(None);
}

#[test]
fn so_it_does_with_the_fixed_point() {
    the_same_as_from_the_start(Some(FIXED));
}

#[test]
fn so_it_does_with_welchs_anova() {
    the_same_as_from_the_start(Some(WELCH));
}

/// The control picked last wins, whichever page it was picked on; the
/// comparison with the one before is put away, with the report after it.
#[test]
fn the_control_picked_last_is_on_both_pages() {
    let Some(w) = blots_measured_world("codex") else {
        return;
    };
    let mut app = open(&w);
    let older = compare_first(&mut app, &w);
    both_pages_show(&mut app, &w, "Vehicle");

    // In Compare groups' Change…: Normalise follows, and stays done.
    change(&mut app, Some("R1881"), None);
    runs_with(&mut app, &w, "R1881");
    let now = record(&w.project);
    assert!(finished(step(&now, NORMALISE).status));
    // Its figures' colours follow the control: drawn again with it first.
    open_step(&mut app, &w.project, NORMALISE, FIRST_LANE);
    drawn(&mut app, &w, NORMALISE);
    let drawn_with = step(&record(&w.project), NORMALISE).requests.clone();
    let levels = drawn_with.iter().find_map(|request| match request {
        QuickRequest::Plot { settings, .. } => Some(settings.group_levels.clone()),
        _ => None,
    });
    assert_eq!(levels.unwrap(), ["R1881", "Vehicle", "Enza"]);
    open_step(&mut app, &w.project, COMPARE, FIRST_ROW);
    let newer = drawn(&mut app, &w, COMPARE);

    assert!(report(&w).contains("R1881"));
    wait_record(&mut app, &w, "the report written", |now| {
        step(now, REPORT).status == GuidedStatus::Done
    });

    // Then in Normalise: the comparison and the report are out of date.
    normalise_with(&mut app, &w, "Enza");
    put_away(&mut app, &w, &[older, newer].concat());
    both_pages_show(&mut app, &w, "Enza");
    wait_for(&mut app, "text:/The last comparison was with R1881/");
    let now = record(&w.project);
    assert_eq!(step(&now, REPORT).status, GuidedStatus::OutOfDate);

    // Running this page's comparison takes it, and Change… opens with it.
    press_once_on(&mut app, "id:guided-continue");
    runs_with(&mut app, &w, "Enza");
    press_once_on(&mut app, "id:blots-change-open");
    wait_for(&mut app, "id:blots-change-reference >> text:Enza");
    app.press("id:blots-change-cancel").unwrap();
    app.wait_for_gone("id:blots-change", Duration::from_secs(15))
        .unwrap();
    // Normalise's numbers were compared, so its methods are in the report.
    let now = record(&w.project);
    assert!(finished(step(&now, NORMALISE).status), "{now:?}");
    assert!(report(&w).contains("divided by its own lane's total protein"));
    close(app, w);
}

/// A run that ends early leaves the control chosen for it on both pages, and
/// the test chosen with it stays for the next run, whatever control that has.
#[test]
fn a_control_whose_run_failed_is_kept() {
    let Some(w) = blots_measured_world("codex") else {
        return;
    };
    let mut app = open(&w);
    let older = compare_first(&mut app, &w);
    End::Shut(BLOTS_COMPARE).before(&w);
    change(&mut app, Some("R1881"), Some(FIXED));
    End::Shut(BLOTS_COMPARE).now(&mut app, &w);
    put_away(&mut app, &w, &older);
    both_pages_show(&mut app, &w, "R1881");
    End::Shut(BLOTS_COMPARE).over(&w);

    normalise_with(&mut app, &w, "Enza");
    press_once_on(&mut app, "id:guided-continue");
    runs_with(&mut app, &w, "Enza");
    let (asked, with) = compared(&record(&w.project));
    assert_eq!((asked.test, with.as_str()), (ImageGroupTest::Fixed, "Enza"));
    close(app, w);
}

/// The same with the project closed while R is at it: the background program
/// leaves the older comparison out of date, and the page opens with the
/// control and the test chosen for the run that failed.
#[test]
fn a_control_whose_run_failed_with_the_project_closed_is_kept() {
    let Some(w) = blots_measured_world("codex") else {
        return;
    };
    let end = End::Shut(BLOTS_COMPARE);
    let mut app = open(&w);
    let older = compare_first(&mut app, &w);
    signal_r(&w, "-STOP");
    change(&mut app, Some("R1881"), Some(FIXED));
    end.away(&mut app, &w);
    open_again(&mut app, &w);
    wait_for(&mut app, end.said_later());
    put_away(&mut app, &w, &older);
    both_pages_show(&mut app, &w, "R1881");
    end.over(&w);

    press_once_on(&mut app, "id:guided-continue");
    runs_with(&mut app, &w, "R1881");
    let (asked, with) = compared(&record(&w.project));
    assert_eq!(
        (asked.test, with.as_str()),
        (ImageGroupTest::Fixed, "R1881")
    );
    close(app, w);
}

/// Compared with another control while the project is closed: Normalise's
/// figure is of the one before and goes at once, and it is drawn with the
/// new one as the project opens, without a press.
#[test]
fn a_control_compared_with_the_project_closed_is_in_normalises_figure() {
    let Some(w) = blots_measured_world("codex") else {
        return;
    };
    let mut app = open(&w);
    compare_first(&mut app, &w);
    open_step(&mut app, &w.project, NORMALISE, FIRST_LANE);
    press_once_on(&mut app, "text:Draw the Figure");
    let older = drawn(&mut app, &w, NORMALISE);
    let own = sessions(&w)[0].id.clone();
    signal_r(&w, "-STOP");
    open_step(&mut app, &w.project, COMPARE, FIRST_ROW);
    change(&mut app, Some("R1881"), None);
    wait_for(&mut app, "id:guided-stop");
    app.wait(Duration::from_secs(1)).unwrap();
    answers(&mut app, "Close");
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    assert!(step(&record(&w.project), NORMALISE).figures.is_empty());
    signal_r(&w, "-CONT");
    ends_soon(&mut app, &w, &own);
    let now = record(&w.project);
    assert_eq!(step(&now, COMPARE).facts["reference"], "R1881");
    assert!(step(&now, NORMALISE).figures.is_empty());

    open_again(&mut app, &w);
    open_step(&mut app, &w.project, NORMALISE, "text:Fold of R1881");
    let newer = drawn(&mut app, &w, NORMALISE);
    assert_eq!(newer, older, "one file, drawn again");
    let requests = step(&record(&w.project), NORMALISE).requests.clone();
    let levels = requests.iter().find_map(|request| match request {
        QuickRequest::Plot { settings, .. } => Some(settings.group_levels.clone()),
        _ => None,
    });
    assert_eq!(levels.unwrap(), ["R1881", "Vehicle", "Enza"]);
    // Compare groups stands, and nothing else runs.
    assert!(finished(step(&record(&w.project), COMPARE).status));
    wait_for(&mut app, BLOTS_SETTLED);
    close(app, w);
}

/// The blot for a figure is made again after each comparison: the one there
/// stays whole, with its uncropped blots, until all of the new one can take
/// its place.
#[test]
fn the_blot_for_a_figure_stays_until_the_new_one_is_whole() {
    let Some(w) = blots_measured_world("codex") else {
        return;
    };
    const FILES: [&str; 5] = [
        "blot/blot-figure.pdf",
        "blot/blot-figure.png",
        "blot/blot-figure.tif",
        "uncropped/originals.tsv",
        "uncropped/uncropped-blots.pdf",
    ];
    let project = Path::new(&w.project);
    let figures = project.join("results/figures");
    for file in FILES {
        std::fs::create_dir_all(figures.join(file).parent().unwrap()).unwrap();
        std::fs::write(figures.join(file), "old").unwrap();
    }
    let holds = |app: &mut Headless, what: &str| {
        // Normalise's figure, drawn after the comparison, is in place too.
        wait_outside(app, "nothing left beside the results", LONG, || {
            !project.join(".sandhill/staged").exists()
        });
        for file in FILES {
            assert_eq!(std::fs::read_to_string(figures.join(file)).unwrap(), what);
        }
    };
    let draws = w.dir.path().canonicalize().unwrap().join("draw-blots");
    let mut app = open(&w);
    // The figure itself is left half drawn.
    compare_first(&mut app, &w);
    holds(&mut app, "old");
    // It is whole, and its uncropped blots are not.
    std::fs::write(&draws, "figure").unwrap();
    change(&mut app, Some("R1881"), None);
    wait_for(&mut app, "text:/The stand-in reader has no uncropped/");
    holds(&mut app, "old");
    let before = record(&w.project).blots.unwrap().figure.unwrap();
    assert!(
        before.uncropped.ends_with("blot/uncropped.pdf"),
        "{before:?}"
    );

    std::fs::write(&draws, "figure uncropped").unwrap();
    change(&mut app, Some("Enza"), None);
    wait_record(&mut app, &w, "the blot for a figure made", |now| {
        let figure = now.blots.as_ref().unwrap().figure.as_ref();
        figure.unwrap().uncropped == "results/figures/uncropped/uncropped-blots.pdf"
    });
    holds(&mut app, "new");
    let figure = record(&w.project).blots.unwrap().figure.unwrap();
    assert_eq!(figure.tiff, "results/figures/blot/blot-figure.tif");
    close(app, w);
}

/// A lane named again and the control's group named again after the groups
/// were compared: the lanes left out stay out of R's numbers, and the same
/// numbers are against the same group under its new name (Juanjose,
/// 2026-12-26).
#[test]
fn lanes_left_out_and_the_control_stay_theirs_under_other_names() {
    let Some(w) = blots_measured_world("codex") else {
        return;
    };
    let read = || *record(&w.project).blots.unwrap();
    let samples = |answer: fn(&mut ImageSample)| {
        let read = read();
        let mut samples = read.samples;
        samples.rows.iter_mut().for_each(answer);
        let _: GuidedBlots = support::recovery::call(
            &w.socket,
            Call::SaveBlotSamples {
                project: w.project.clone(),
                revision: read.revision,
                samples,
            },
        );
        // Bands' Continue reads the pictures, which a made-up blot has none
        // of: the bands stand as they were measured.
        let mut now = record(&w.project);
        let bands = now.steps.iter_mut().find(|s| s.id == GuidedStepId::Bands);
        bands.unwrap().status = GuidedStatus::Done;
        let file = Path::new(&w.project).join(GUIDED_RECORD);
        std::fs::write(file, serde_json::to_vec_pretty(&now).unwrap()).unwrap();
    };
    // The third blot is left out.
    samples(|row| row.keep = !row.sample.ends_with("_3"));
    let daemon = w.dir.app_daemon(&w.exe).unwrap();
    let mut app = open_with(&w, &daemon);
    compare_first(&mut app, &w);
    let first = numbers(&w)["facts"]["rows"].clone();

    // The third blot's lanes named again, from a loading order pasted there.
    let lane = "id:blots-sample-2";
    open_step(&mut app, &w.project, GuidedStepId::Lanes, lane);
    app.press("text:Membrane 3").unwrap();
    wait_for(&mut app, "text:/found on blot3_StainFree/");
    press_once_on(&mut app, "id:blots-paste");
    wait_for(&mut app, "id:blots-paste-field");
    let order = PasteEvent::new("Vehicle_3\nR1881_4\nEnza_3");
    app.paste("id:blots-paste-field", &order).unwrap();
    wait_for(&mut app, "text:3 names.");
    press_once_on(&mut app, "id:blots-paste-apply");
    wait_record(&mut app, &w, "membrane 3 named again", |now| {
        let third = &now.blots.as_ref().unwrap().membranes[2];
        !third.confirmed && third.lanes[1].sample == "R1881_4"
    });
    press_once_on(&mut app, "id:blots-confirm-lanes");
    wait_record(&mut app, &w, "membrane 3 confirmed", |now| {
        now.blots.as_ref().unwrap().membranes[2].confirmed
    });
    drop(app);

    let now = record(&w.project);
    let waits = step(&now, GuidedStepId::Samples).status;
    assert_eq!(waits, GuidedStatus::OutOfDate, "a word before it is done");
    samples(|row| {
        let group = row.factors.get_mut("group").unwrap();
        if group == "Vehicle" {
            *group = "DMSO".into();
        }
    });
    let out: Vec<String> = read()
        .samples
        .rows
        .into_iter()
        .filter(|r| !r.keep)
        .map(|r| r.sample)
        .collect();
    assert_eq!(out, ["Vehicle_3", "R1881_4", "Enza_3"]);

    let mut app = open_with(&w, &daemon);
    open_step(&mut app, &w.project, COMPARE, "id:blots-figure");
    wait_for(
        &mut app,
        "text:Vehicle, the control group, is called DMSO now.",
    );
    press_once_on(&mut app, "id:guided-continue");
    runs_with(&mut app, &w, "DMSO");
    let again = numbers(&w)["facts"]["rows"].clone();
    // Plain R, of the six ratios of blots 1 and 2: `lm(y ~ group + blot)`,
    // its t with mvtnorm's `pmvt` for Dunnett's.
    let r = [(2.95, 2.970_086_4e-4), (1.05, 2.339_236_3e-3)];
    let rows = again.as_array().unwrap();
    assert_eq!(rows.len(), r.len());
    for (row, (doublings, p)) in rows.iter().zip(r) {
        let is = |key: &str, value: f64| (row[key].as_f64().unwrap() - value).abs() < 1e-6;
        assert!(is("n_group", 2.0) && is("n_reference", 2.0), "{row}");
        assert!(is("doublings", doublings) && is("p", p), "{row}");
    }
    let named = first.to_string().replace("Vehicle", "DMSO");
    assert_eq!(again.to_string(), named);
    close(app, w);
}

/// An analysis saved with one control in Normalise and another in its
/// comparison opens with the comparison out of date and says so; opening it
/// changes nothing in the file.
#[test]
fn an_older_analysis_with_two_controls_opens_out_of_date() {
    let Some(w) = blots_measured_world("codex") else {
        return;
    };
    let daemon = w.dir.app_daemon(&w.exe).unwrap();
    let mut app = open_with(&w, &daemon);
    let older = compare_first(&mut app, &w);
    report(&w);
    drop(app);
    // As the version before wrote it: Compare groups' Change… had taken
    // another control for its own.
    let file = Path::new(&w.project).join(GUIDED_RECORD);
    let mut kept: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    kept["blots"]["normalise"]["reference"] = json!("R1881");
    let saved = serde_json::to_vec_pretty(&kept).unwrap();
    std::fs::write(&file, &saved).unwrap();

    let mut app = open_with(&w, &daemon);
    open_step(&mut app, &w.project, COMPARE, "id:blots-figure");
    wait_for(&mut app, "text:/The last comparison was with Vehicle/");
    assert!(!on_page(&app, &older), "{}", texts(&app));
    assert!(!app.screen().matches(FIRST_ROW).unwrap());
    wait_for(&mut app, "text:/Each group is compared with R1881/");
    open_step(&mut app, &w.project, NORMALISE, "text:Fold of R1881");
    assert_eq!(std::fs::read(&file).unwrap(), saved);

    let read: GuidedAnalysis = support::recovery::call(
        &w.socket,
        Call::GuidedRead {
            project: w.project.clone(),
        },
    );
    assert_eq!(step(&read, COMPARE).status, GuidedStatus::OutOfDate);
    assert_eq!(step(&read, REPORT).status, GuidedStatus::OutOfDate);
    assert!(finished(step(&read, NORMALISE).status));
    // What was compared is told as it was.
    assert_eq!(compared(&read).1, "Vehicle");

    open_step(&mut app, &w.project, COMPARE, "id:guided-continue");
    press_once_on(&mut app, "id:guided-continue");
    runs_with(&mut app, &w, "R1881");
    close(app, w);
}

/// Names typed on membranes that were confirmed long ago are saved on every
/// way out: another membrane, another step and Continue. What was worked out
/// with the names before is out of date, and a page says why when that is
/// known (Juanjose, 2026-12-26).
#[test]
fn a_lane_named_on_a_confirmed_membrane_is_saved() {
    let Some(w) = blots_measured_world("codex") else {
        return;
    };
    let lanes = GuidedStepId::Lanes;
    let saved_again = "blot1_PSA.tif was saved again since this was worked out.";
    let mut now = record(&w.project);
    let normalise = now.steps.iter_mut().find(|s| s.id == NORMALISE).unwrap();
    normalise.status = GuidedStatus::OutOfDate;
    normalise.why = Some(saved_again.into());
    let file = Path::new(&w.project).join(GUIDED_RECORD);
    std::fs::write(file, serde_json::to_vec(&now).unwrap()).unwrap();
    let mut app = open(&w);
    open_step(&mut app, &w.project, lanes, "id:blots-sample-1");
    let name = |now: &GuidedAnalysis, membrane: usize| {
        let membrane = &now.blots.as_ref().unwrap().membranes[membrane];
        (membrane.lanes[0].sample.clone(), membrane.confirmed)
    };
    let typed = |app: &mut Headless, name: &str| {
        app.type_text("id:blots-sample-1", name).unwrap();
        wait_for(app, "id:blots-sample-1");
    };
    typed(&mut app, "DMSO_1");
    app.press("text:Membrane 2").unwrap();
    wait_for(&mut app, "text:/found on blot2_StainFree/");
    wait_record(&mut app, &w, "membrane 1 named", |now| {
        name(now, 0).0.contains("DMSO_1") && !name(now, 0).1
    });
    typed(&mut app, "DMSO_2");
    let why = format!("id:out-of-date-why >> text:{saved_again}");
    open_step(&mut app, &w.project, NORMALISE, &why);
    wait_record(&mut app, &w, "membrane 2 named", |now| {
        name(now, 1).0.contains("DMSO_2") && !name(now, 1).1
    });
    let now = record(&w.project);
    for id in [lanes, GuidedStepId::Bands, NORMALISE] {
        assert_eq!(step(&now, id).status, GuidedStatus::OutOfDate, "{id:?}");
    }

    // Both confirmed; another name for the third, and Continue.
    open_step(&mut app, &w.project, lanes, "id:blots-sample-1");
    for membrane in ["Membrane 1", "Membrane 2"] {
        app.press(&format!("text:{membrane}")).unwrap();
        let on = membrane.replace("Membrane ", "blot");
        wait_for(&mut app, &format!("text:/found on {on}_StainFree/"));
        press_once_on(&mut app, "id:blots-confirm-lanes");
        wait_for(&mut app, "text:Confirmed");
    }
    app.press("text:Membrane 3").unwrap();
    wait_for(&mut app, "text:/found on blot3_StainFree/");
    typed(&mut app, "DMSO_3");
    press_once_on(&mut app, "id:guided-continue");
    wait_for(&mut app, "id:blots-group-0");
    let now = record(&w.project);
    assert!(name(&now, 2).0.contains("DMSO_3") && name(&now, 2).1);
    assert!(finished(step(&now, lanes).status));
    let samples = &now.blots.as_ref().unwrap().samples.rows;
    assert!(samples.iter().any(|row| row.sample.contains("DMSO_3")));

    // Another, and the project closed on it.
    open_step(&mut app, &w.project, lanes, "id:blots-sample-1");
    typed(&mut app, "DMSO_4");
    let asked = answers(&mut app, "Close");
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    drop(asked);
    wait_outside(&mut app, "the last name saved", LONG, || {
        let now = record(&w.project);
        (0..3).any(|membrane| name(&now, membrane).0.contains("DMSO_4"))
    });
    close(app, w);
}
