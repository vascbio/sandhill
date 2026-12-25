//! Find changed genes without its window, cut off between its tables and its
//! figures and between two figures (Juanjose, 2026-12-23, Q1801 A,
//! `docs/design/done/guide-background-plan.md`, phase 4), on nsh's headless
//! driver with a real R and DESeq2 on made-up human counts:
//!
//! - closed, stopped, its R killed or the daemon killed there, the new
//!   tables stay and no older figure is beside them; the page says which
//!   figures are still to be drawn, and the next run draws them;
//! - Draw Missing Figures, on the step's page and the Report's, draws only
//!   those (Juanjose, 2026-12-24), also closed, in a new R, or stopped and
//!   asked again. It isn't offered once the tables or the samples' groups
//!   have changed;
//! - stopped before its new tables are there, a step that had finished
//!   stays done and goes on showing its results, with a line that says so
//!   (Q1807);
//! - new colours draw the other figures again in the background too. After
//!   Stop those that weren't drawn are named, in their earlier colours.
//!
//! What the project holds at each of these moments, file by file, is tested
//! in the daemon's crate (`crates/daemon/tests/step_runs/figures.rs`).
//!
//! Needs what `guide_stop.rs` needs, and skips with a message as it does.
//! R's installed libraries are only read.

#![cfg(target_os = "macos")]

use std::path::Path;
use std::time::Duration;

use nsh_testing::Headless;
use sandhill_proto::{GuidedStatus, GuidedStepId, QuickColourScheme, QuickPlot, QuickRequest};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_bench::alone;
use support::guide_held::{
    LONG, answers, close, hold, name, open, open_again, press_close, r_holds, running, slow_figure,
    stands, start_step,
};
use support::guide_peaks::{open_step, saved, step, texts, wait_for};
use support::guide_world::{VOLCANO, World, atac_world, changed_world, record};
use support::outside::{begin, recent, told};
use support::{recovery, wait_outside, welcome_back};

const RUN: &str = "id:guided-run";
const CHANGED: GuidedStepId = GuidedStepId::Changed;
const DRAWING: &str = "text:/^Drawing the plots…/";
const LEFT: &str = "text:Figures still to be drawn: Volcano, MA plot and Heatmap.";
const LEFT_BUT_CHANGED: &str = "text:Figures still to be drawn: Volcano, MA plot and Heatmap. Run \
                                the step again to draw them.";
const DRAW: &str = "id:draw-missing";

/// Find changed genes held as it draws the figure with `figure` in its
/// file's name: its R's session, and how often the step ran before.
fn held_at(figure: &str) -> Option<(World, Headless, String, usize)> {
    let w = changed_world()?;
    slow_figure(&w, figure);
    let mut app = open(&w);
    open_step(&mut app, &w.project, CHANGED, RUN);
    // Tables and figures that the held run replaces.
    let before = stands(&w, CHANGED).1 + 1;
    run_again(&mut app, &w, before);
    app.press("id:guided-change").unwrap();
    let guide = start_step(&mut app, &w, CHANGED, RUN);
    only_tables(&mut app, &w);
    wait_for(&mut app, DRAWING);
    Some((w, app, guide, before))
}

/// The new tables are in the project, without a figure: none of the older
/// ones either. (The world's made-up volcano has a name no run gives.)
fn only_tables(app: &mut Headless, w: &World) {
    wait_outside(app, "the new tables", LONG, || {
        stands(w, CHANGED).0 == GuidedStatus::OutOfDate
    });
    let analysis = record(&w.project);
    let step = step(&analysis, CHANGED);
    assert!(step.figures.is_empty(), "{:?}", step.figures);
    assert_eq!(step.outputs.len(), 2);
    for file in &step.outputs {
        assert!(Path::new(&w.project).join(file).is_file(), "{file}");
    }
    let figures = Path::new(&w.project).join("results/figures");
    let of_it: Vec<_> = std::fs::read_dir(figures)
        .unwrap()
        .map(|file| file.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|file| file.starts_with("find-changed-genes") && !VOLCANO.ends_with(file))
        .collect();
    assert!(of_it.is_empty(), "older figures: {of_it:?}");
}

fn release(w: &World) {
    std::fs::remove_file(hold(w)).unwrap();
}

/// The step is done after `runs` runs, with its figures.
fn done(app: &mut Headless, w: &World, runs: usize) {
    wait_outside(app, "the step's result", LONG, || {
        stands(w, CHANGED) == (GuidedStatus::Done, runs)
    });
    let analysis = record(&w.project);
    let figures = &step(&analysis, CHANGED).figures;
    assert_eq!(figures.len(), 3, "{figures:?}");
    for figure in figures {
        assert!(Path::new(&w.project).join(&figure.file).is_file());
    }
}

fn run_again(app: &mut Headless, w: &World, runs: usize) {
    app.wait_until("Run to be offered", LONG, |screen| {
        screen.enabled(RUN).unwrap_or(false)
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
    app.press(RUN).unwrap();
    done(app, w, runs);
    wait_for(app, "id:guide-history >> text:/Run by you/");
    let shown = texts(app);
    assert!(!shown.contains("still to be drawn"), "{shown}");
}

fn close_project(app: &mut Headless, w: &World) -> String {
    let asked = answers(app, "Close");
    press_close(app, w);
    welcome_back(app, LONG);
    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), 1, "{asked:?}");
    asked[0].1.clone()
}

/// Closed between two figures, joined, closed again, and finished while
/// nobody looked.
#[test]
fn closed_while_its_figures_are_drawn_it_goes_on() {
    let _alone = alone();
    let Some((w, mut app, guide, before)) = held_at("-ma-") else {
        return;
    };
    let words = close_project(&mut app, &w);
    assert_eq!(
        words,
        format!(
            "Find changed genes is running and goes on after you close. Its result will be here \
             when you open {} again.",
            name(&w)
        )
    );
    app.wait(Duration::from_secs(3)).unwrap();
    assert!(running(&w, &guide), "closing ended the step's R");
    only_tables(&mut app, &w);

    open_again(&mut app, &w);
    wait_for(&mut app, DRAWING);
    wait_for(&mut app, "id:guided-stop");
    close_project(&mut app, &w);
    release(&w);
    done(&mut app, &w, before + 1);
    open_again(&mut app, &w);
    wait_for(
        &mut app,
        "text:/^Finished at \\d\\d:\\d\\d, while this project was closed\\.$/",
    );
    close(app, w);
}

/// Stopped between two figures: the page says what stays and what is left,
/// also once the project was closed.
#[test]
fn stopped_while_its_figures_are_drawn_it_keeps_the_tables() {
    let _alone = alone();
    let Some((w, mut app, _, before)) = held_at("-ma-") else {
        return;
    };
    app.press("id:guided-stop").unwrap();
    wait_for(
        &mut app,
        "text:Stop drawing the plots? Its new tables stay, and its figures can be drawn later.",
    );
    app.press("id:guided-stop-confirm").unwrap();
    wait_for(
        &mut app,
        "text:/^You stopped this step after .+, while its figures were drawn\\. Its new tables \
         are saved\\.$/",
    );
    wait_for(&mut app, LEFT);
    only_tables(&mut app, &w);
    assert_eq!(stands(&w, CHANGED).1, before + 1);
    release(&w);
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    open_again(&mut app, &w);
    open_step(&mut app, &w.project, CHANGED, RUN);
    wait_for(&mut app, LEFT);
    wait_for(&mut app, DRAW);
    run_again(&mut app, &w, before + 2);
    close(app, w);
}

/// Stopped between two figures, by the footer.
fn stops(app: &mut Headless, w: &World) {
    app.press("id:guided-stop").unwrap();
    wait_for(app, "id:guided-stop-confirm");
    app.press("id:guided-stop-confirm").unwrap();
    wait_for(app, LEFT);
    wait_for(app, DRAW);
    only_tables(app, w);
}

/// The figures that the step has, by the record, with its tables' bytes.
fn has(w: &World) -> (Vec<QuickPlot>, Vec<Vec<u8>>) {
    let analysis = record(&w.project);
    let step = step(&analysis, CHANGED);
    let figures = step.figures.iter().filter_map(|figure| figure.plot);
    let tables = step.outputs.iter().filter(|file| file.ends_with(".csv"));
    let tables = tables.map(|file| std::fs::read(Path::new(&w.project).join(file)).unwrap());
    (figures.collect(), tables.collect())
}

/// Draw Missing Figures on the Report's page, stopped at the second, asked
/// again on the step's page and finished with the project closed: only the
/// figures that are missing are drawn, from the tables that are there.
#[test]
fn missing_figures_are_drawn_from_the_tables() {
    let _alone = begin();
    let Some((w, mut app, _, before)) = held_at("-ma-") else {
        return;
    };
    stops(&mut app, &w);
    let (_, tables) = has(&w);
    open_step(&mut app, &w.project, GuidedStepId::Report, DRAW);
    wait_for(
        &mut app,
        "text:Find changed genes still has figures to be drawn: Volcano, MA plot and Heatmap.",
    );
    app.press(DRAW).unwrap();
    wait_for(&mut app, "text:Drawing the missing figures");
    wait_for(&mut app, "text:1 of 3");
    assert!(!app.screen().matches(DRAW).unwrap(), "{}", texts(&app));
    app.press("id:guided-stop").unwrap();
    wait_for(
        &mut app,
        "text:Stop drawing the missing figures? Those drawn by then stay.",
    );
    app.press("id:guided-stop-confirm").unwrap();
    wait_for(&mut app, "text:Stopped. Those drawn by then stay.");
    wait_for(
        &mut app,
        "text:Find changed genes still has figures to be drawn: MA plot and Heatmap.",
    );
    assert_eq!(has(&w), (vec![QuickPlot::Volcano], tables.clone()));
    // Neither is a run of the step.
    assert_eq!(stands(&w, CHANGED), (GuidedStatus::OutOfDate, before + 1));

    open_step(&mut app, &w.project, CHANGED, DRAW);
    wait_for(
        &mut app,
        "text:Figures still to be drawn: MA plot and Heatmap.",
    );
    app.press(DRAW).unwrap();
    wait_for(
        &mut app,
        "text:The tables stay as they are while the missing figures are drawn.",
    );
    let words = close_project(&mut app, &w);
    assert_eq!(
        words,
        format!(
            "Sandhill is drawing the missing figures and goes on after you close. Its result \
             will be here when you open {} again.",
            name(&w)
        )
    );
    app.press("id:page-projects").unwrap();
    wait_for(
        &mut app,
        &recent(&w, "running", "/^Drawing the missing figures/"),
    );
    release(&w);
    done(&mut app, &w, before + 2);
    wait_for(
        &mut app,
        &recent(&w, "opened-before", "Find changed genes: figures drawn"),
    );
    let drawn = has(&w);
    let order = [QuickPlot::Volcano, QuickPlot::Ma, QuickPlot::ResultsHeatmap];
    assert_eq!(drawn, (order.to_vec(), tables));
    open_again(&mut app, &w);
    open_step(&mut app, &w.project, CHANGED, "id:guided-change");
    wait_for(&mut app, "text:Ready to continue");
    let shown = texts(&app);
    assert!(!shown.contains("to be drawn"), "{shown}");
    assert!(told(&w).is_empty(), "figures alone don't notify");

    // One run leaves the same.
    app.press("id:guided-change").unwrap();
    run_again(&mut app, &w, before + 3);
    assert_eq!(has(&w), drawn);
    close(app, w);
}

/// A table changed by hand, and the samples' groups in another order: the
/// figures would show something else, so the step has to run again. As they
/// were, they are offered again.
#[test]
fn missing_figures_arent_offered_for_what_has_changed() {
    let _alone = begin();
    let Some((w, mut app, _, before)) = held_at("-volcano-") else {
        return;
    };
    stops(&mut app, &w);
    release(&w);
    let analysis = record(&w.project);
    let table = Path::new(&w.project).join(&step(&analysis, CHANGED).outputs[0]);
    let was = std::fs::read(&table).unwrap();
    let report = "text:Find changed genes still has figures to be drawn: Volcano, MA plot and \
                  Heatmap. Run that step again to draw them.";

    // Changed after the page was drawn: refused, and said there.
    std::fs::write(&table, b"gene\n").unwrap();
    app.press(DRAW).unwrap();
    wait_for(&mut app, LEFT_BUT_CHANGED);
    let shown = texts(&app);
    assert!(
        shown.contains("These figures can't be drawn from the saved tables any more"),
        "{shown}"
    );
    assert!(!app.screen().matches(DRAW).unwrap());
    open_step(&mut app, &w.project, GuidedStepId::Report, report);
    std::fs::write(&table, &was).unwrap();
    open_step(&mut app, &w.project, CHANGED, DRAW);
    wait_for(&mut app, LEFT);

    // The other group as the reference, before Continue takes it over.
    let second = |app: &mut Headless| {
        open_step(
            app,
            &w.project,
            GuidedStepId::Samples,
            "id:quick-factor-menu-group",
        );
        // A press on a page that is drawn again just then opens nothing.
        let level = "id:quick-level-reference-1";
        for _ in 0..20 {
            app.press("id:quick-factor-menu-group").unwrap();
            let _ = app.choose_menu_item("Levels…");
            app.wait(Duration::from_millis(500)).unwrap();
            if app.screen().matches(level).unwrap() {
                break;
            }
        }
        wait_for(app, level);
        app.press(level).unwrap();
    };
    second(&mut app);
    open_step(&mut app, &w.project, CHANGED, LEFT_BUT_CHANGED);
    assert!(!app.screen().matches(DRAW).unwrap());
    second(&mut app);
    open_step(&mut app, &w.project, CHANGED, DRAW);
    app.press(DRAW).unwrap();
    done(&mut app, &w, before + 2);
    close(app, w);
}

/// Stopped as R writes the new tables: the step is as it was, and says that
/// its results are from the settings before it.
#[test]
fn a_finished_step_stopped_before_its_tables_stays_done() {
    let _alone = alone();
    let Some(w) = changed_world() else { return };
    let at_it = w.dir.path().canonicalize().unwrap().join("at-it");
    r_holds(
        &w,
        &format!(
            "held <- bquote(if (grepl(\"_vs_\", file)) {{ file.create({at_it:?}); .(held) }})\n  \
             library(methods)\n  \
             invisible(suppressMessages(trace(\"write.table\", held, print = FALSE, \
             where = asNamespace(\"utils\"))))"
        ),
    );
    let mut app = open(&w);
    open_step(&mut app, &w.project, CHANGED, RUN);
    let before = stands(&w, CHANGED).1 + 1;
    run_again(&mut app, &w, before);
    let project = Path::new(&w.project);
    std::fs::remove_file(&at_it).unwrap();
    let (ran, files) = (step(&record(&w.project), CHANGED).clone(), saved(project));

    app.press("id:guided-change").unwrap();
    wait_for(&mut app, "id:de-low-expression");
    app.press("id:de-low-expression").unwrap();
    wait_for(&mut app, "id:de-filter-count");
    app.type_text("id:de-filter-count", "300").unwrap();
    start_step(&mut app, &w, CHANGED, RUN);
    wait_outside(&mut app, "R writing its new tables", LONG, || {
        at_it.exists()
    });
    app.press("id:guided-stop").unwrap();
    wait_for(
        &mut app,
        "text:Stop finding changed genes? It will need to run again.",
    );
    app.press("id:guided-stop-confirm").unwrap();
    wait_for(
        &mut app,
        "text:/^You stopped this step’s last run after .+\\. These results are from the settings \
         before it\\. Not used yet: Low-expression filter\\.$/",
    );
    wait_for(&mut app, "text:Your changes apply when it runs again.");
    wait_for(&mut app, "text:/ · Stopped by you after /");
    for figure in &ran.figures {
        let options = format!("id:figure-options-open-{}", figure.file);
        wait_for(&mut app, &options);
    }
    assert!(app.screen().enabled("id:guided-continue").unwrap());
    let now = step(&record(&w.project), CHANGED).clone();
    assert_eq!(
        (now.status, now.history.len()),
        (GuidedStatus::Done, before + 1)
    );
    assert_eq!((now.requests, now.figures), (ran.requests, ran.figures));
    assert_eq!(saved(project), files);
    release(&w);

    // Opened again, its choices are those of the results that show.
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    open_again(&mut app, &w);
    open_step(&mut app, &w.project, CHANGED, "id:guided-change");
    wait_for(
        &mut app,
        "text:/^You stopped this step’s last run after .+\\. These results are from the run \
         before it\\.$/",
    );
    wait_for(&mut app, "text:Ready to continue");
    app.press("id:guided-change").unwrap();
    run_again(&mut app, &w, before + 2);
    assert!(!texts(&app).contains("You stopped this step"));
    close(app, w);
}

/// R killed between the tables and the first figure.
#[test]
fn an_r_lost_while_figures_are_drawn_leaves_the_tables() {
    let _alone = alone();
    let Some((w, mut app, _, before)) = held_at("-volcano-") else {
        return;
    };
    recovery::signal_r(w.dir.path(), "-KILL");
    wait_for(
        &mut app,
        "text:R stopped while the figures were drawn. The new tables are saved.",
    );
    wait_for(&mut app, LEFT);
    only_tables(&mut app, &w);
    assert_eq!(stands(&w, CHANGED).1, before);
    release(&w);
    // R starts again, and reads the tables first.
    wait_for(&mut app, DRAW);
    app.press(DRAW).unwrap();
    done(&mut app, &w, before + 1);
    wait_for(&mut app, "id:guide-history >> text:/Run by you/");
    let shown = texts(&app);
    assert!(!shown.contains("to be drawn"), "{shown}");
    close(app, w);
}

/// The daemon killed between the tables and the first figure, with the
/// project open: the next one takes the run up again.
#[test]
fn a_daemon_killed_between_tables_and_figures_loses_nothing() {
    let _alone = alone();
    let Some((mut w, mut app, guide, before)) = held_at("-volcano-") else {
        return;
    };
    w.serve.kill().unwrap();
    w.serve.wait().unwrap();
    wait_for(
        &mut app,
        "text:/^The connection ended\\. The step goes on without it/",
    );
    only_tables(&mut app, &w);
    w.serve = recovery::serve(&w.exe, &w.home, &w.state, None);
    app.press("id:main-menu").unwrap();
    app.press("id:mm-guided-layout").unwrap();
    wait_for(&mut app, "id:device-capsule");
    app.press("id:device-capsule").unwrap();
    wait_for(&mut app, "id:c-connect");
    app.press("id:c-connect").unwrap();
    wait_for(&mut app, DRAWING);
    assert!(running(&w, &guide));
    release(&w);
    done(&mut app, &w, before + 1);
    wait_for(&mut app, "text:Ready to continue");
    close(app, w);
}

/// The kinds of Find changed genes' figures in the colour-blind safe
/// colours, by the record.
fn recoloured(w: &World) -> Vec<QuickPlot> {
    let analysis = record(&w.project);
    let requests = step(&analysis, CHANGED).requests.iter();
    requests
        .filter_map(|request| match request {
            QuickRequest::Plot { plot, settings, .. } => {
                let colours = settings.colours.as_ref()?;
                (colours.scheme == QuickColourScheme::ColourBlind).then_some(*plot)
            }
            _ => None,
        })
        .collect()
}

/// New colours kept for the volcano: the others are drawn again in the
/// background. Closed, they go on.
#[test]
fn figures_drawn_again_go_on_without_the_window() {
    drawn_again(false);
}

/// Stopped, those not drawn yet are named, in their earlier colours.
#[test]
fn figures_not_drawn_again_are_named() {
    drawn_again(true);
}

fn drawn_again(stops: bool) {
    let _alone = alone();
    let Some(w) = changed_world() else { return };
    slow_figure(&w, "-heatmap-");
    let mut app = open(&w);
    open_step(&mut app, &w.project, CHANGED, RUN);
    let before = stands(&w, CHANGED).1;
    run_again(&mut app, &w, before + 1);
    std::fs::write(hold(&w), "").unwrap();
    let analysis = record(&w.project);
    let volcano = step(&analysis, CHANGED).figures[0].file.clone();
    assert!(volcano.contains("-volcano-"), "{volcano}");
    let options = format!("id:figure-options-open-{volcano}");
    wait_for(&mut app, &options);
    app.press(&options).unwrap();
    wait_for(&mut app, "id:figure-options-scheme");
    app.press("id:figure-options-scheme").unwrap();
    app.choose_menu_item("Colour-blind safe").unwrap();
    app.wait_until("the preview", LONG, |screen| {
        screen.enabled("id:figure-options-keep").unwrap_or(false)
            && !screen.shows("Drawing…")
            && !screen.shows("Waiting for R…")
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    app.press("id:figure-options-keep").unwrap();
    // Quality check's PCA and the MA plot are drawn, and the heatmap waits.
    wait_for(&mut app, "text:Drawing the figures again");
    wait_for(&mut app, "text:2 of 3");
    assert_eq!(recoloured(&w), [QuickPlot::Volcano]);
    let history = stands(&w, CHANGED);

    if stops {
        app.press("id:guided-stop").unwrap();
        wait_for(
            &mut app,
            "text:Stop drawing the figures again? Those not drawn yet stay as they are.",
        );
        app.press("id:guided-stop-confirm").unwrap();
        wait_for(
            &mut app,
            "text:Stopped. The figures not drawn yet stay as they were.",
        );
        wait_for(
            &mut app,
            "text:Figures still in the earlier colours: Heatmap. Run the step again to \
             draw them in the project’s colours.",
        );
        assert_eq!(recoloured(&w), [QuickPlot::Volcano, QuickPlot::Ma]);
        release(&w);
    } else {
        let words = close_project(&mut app, &w);
        assert_eq!(
            words,
            format!(
                "Sandhill is drawing the figures again and goes on after you close. Its \
                 result will be here when you open {} again.",
                name(&w)
            )
        );
        release(&w);
        wait_outside(&mut app, "the figures drawn again", LONG, || {
            recoloured(&w).len() == 3
        });
        open_again(&mut app, &w);
        open_step(&mut app, &w.project, CHANGED, "id:guided-change");
        let shown = texts(&app);
        assert!(!shown.contains("earlier colours"), "{shown}");
    }
    // Neither is a run of the step.
    assert_eq!(stands(&w, CHANGED), history);
    close(app, w);
}

/// A figure saved from the Signal opens in the plot window, as large as a
/// paper needs it: its picture is read before it is shown, also where that
/// takes a moment, and no tab with the file comes up in its place.
#[test]
fn a_figure_saved_from_the_signal_opens_in_the_plot_window() {
    let _alone = alone();
    let Some(w) = atac_world("codex") else {
        return;
    };
    let project = Path::new(&w.project);
    let file = project.join(sandhill_proto::GUIDED_RECORD);
    let change = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut record = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        change(&mut record);
        std::fs::write(&file, record.to_string()).unwrap();
    };
    // Nearby genes as if it had run: it needs a package that a test's R may
    // not have.
    let mut nearby =
        String::from("region_id,nearest_gene,nearest_gene_id,distance_to_start,place\n");
    let counts = std::fs::read_to_string(project.join(sandhill_proto::ATAC_COUNTS)).unwrap();
    for (n, line) in counts.lines().skip(1).enumerate() {
        let region = line.split('\t').next().unwrap();
        nearby.push_str(&format!("{region},GENE{n},GENE{n},0,Promoter\n"));
    }
    std::fs::create_dir_all(project.join("results/nearby")).unwrap();
    std::fs::write(project.join("results/nearby/regions_nearby.csv"), nearby).unwrap();
    change(&|record| {
        for step in record["steps"].as_array_mut().unwrap() {
            if ["quality", "nearby-genes"].contains(&step["id"].as_str().unwrap()) {
                step["status"] = "done".into();
            }
        }
    });
    let mut app = open(&w);
    open_step(&mut app, &w.project, CHANGED, RUN);
    app.wait_until("Run", LONG, |s| s.enabled(RUN).unwrap_or(false))
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    // It counts as done before this run, too.
    let runs = stands(&w, CHANGED).1 + 1;
    app.press(RUN).unwrap();
    wait_outside(&mut app, "the comparison", LONG, || {
        stands(&w, CHANGED) == (GuidedStatus::Done, runs)
    });
    // The window has heard of it: closing asks nothing.
    wait_for(&mut app, "id:guide-history >> text:/Run by you/");
    wait_for(&mut app, "text:Ready to continue");
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);

    // The groups' tracks, both a piece of K562's.
    let track = "results/pipeline/bwa/merged_replicate/bigwig/K562.mRp.clN.bigWig";
    std::fs::create_dir_all(project.join(track).parent().unwrap()).unwrap();
    let fixture = "../crates/daemon/tests/fixtures/signal/k562-chrX-48-50Mb.bigWig";
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join(fixture),
        project.join(track),
    )
    .unwrap();
    change(&|record| {
        let tracks = ["Vehicle", "R1881"].map(|group| {
            serde_json::json!({
                "path": track, "label": "Group track", "sample": null, "group": group, "bytes": 1
            })
        });
        record["reads"]["pipeline"] = serde_json::json!({
            "name": "nf-core/atacseq", "release": "2.2.0dev", "commit": "made-up",
            "nextflow_version": "26.10.7", "java_version": "21", "container": null,
            "reference": {
                "organism": "human", "release": "50", "genome": "GRCh38.p14", "index": "full",
                "folder": w.home.join("reference"), "salmon_version": "2.12.0"
            },
            "gencode": false, "star_index": null, "star_built_here": false,
            "counts": sandhill_proto::ATAC_COUNTS, "samples": [],
            "atac": {
                "bwa_index": null, "bwa_version": "0.7.19", "bwa_built_here": false,
                "reference_files": [], "macs_gsize": 100_000, "mito_name": null, "samples": [],
                "group_tracks_skipped": false,
                "outputs": {
                    "regions": null, "library_sizes": sandhill_proto::ATAC_LIBRARY_SIZES,
                    "region_count": 200, "peaks": [], "tracks": tracks, "ataqv_report": null,
                    "genome": null
                }
            }
        });
    });
    open_again(&mut app, &w);
    open_step(&mut app, &w.project, CHANGED, "text:Show the Signal");
    app.press("text:Show the Signal").unwrap();
    wait_for(&mut app, "id:signal-field");
    app.type_text("id:signal-field", "chrX:48,780,000-48,800,000")
        .unwrap();
    app.press_key("enter").unwrap();
    let save = "id:signal-save-figure";
    app.wait_until("Save as Figure", LONG, |s| s.enabled(save).unwrap_or(false))
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    app.press(save).unwrap();
    app.wait_for_within("text:/^Plot · Signal at/", LONG)
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    assert!(!texts(&app).contains("Actual Size"), "{}", texts(&app));
    close(app, w);
}
