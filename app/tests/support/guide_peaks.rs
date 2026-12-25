//! The walk the two peaks Guides' tests share (`docs/design/ai-guide-plan.md`,
//! “Bulk ATAC-seq” and “ChIP-seq, CUT&RUN and CUT&Tag”): an agent's
//! stand-in asks, the test answers its cards as the analyst would.
//! Single-cell's test uses its parts.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use nsh_testing::Headless;
use sandhill_proto::{Call, GuidedAnalysis, GuidedStatus, GuidedStep, GuidedStepId};
use serde_json::{Value, json};

use super::guide_world::{World, record, step_index, try_call};
use super::recovery;

pub const PNG: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aPgAAAABJRU5ErkJggg==";

pub fn texts(app: &Headless) -> String {
    format!("{:?}", app.screen().texts())
}

pub fn wait_for(app: &mut Headless, selector: &str) {
    app.wait_for_within(selector, Duration::from_secs(90))
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
}

pub fn step(analysis: &GuidedAnalysis, id: GuidedStepId) -> &GuidedStep {
    analysis.steps.iter().find(|step| step.id == id).unwrap()
}

pub fn open_step(app: &mut Headless, project: &str, id: GuidedStepId, shows: &str) {
    let rail = format!("id:guided-step-{}", step_index(&record(project), id));
    wait_for(app, &rail);
    for _ in 0..40 {
        app.press(&rail).unwrap();
        if app.wait_for_within(shows, Duration::from_secs(3)).is_ok() {
            return;
        }
    }
    panic!("{id:?} never showed {shows}\n{}", texts(app));
}

/// Presses Add to Report… under a notebook's figure and writes `words` in
/// the caption it opens. A figure that just came is measured, and its row
/// made again: a press right then goes to the button before, so it waits
/// until the same one has stood there for a moment.
pub fn write_caption(app: &mut Headless, words: &str) {
    let (add, caption) = ("id:guide-report-add", "id:guide-report-caption");
    wait_for(app, add);
    let mut stood = 0;
    while stood < 5 {
        let button = app.screen().id(add).ok();
        app.wait(Duration::from_millis(100)).unwrap();
        let same = button.is_some() && app.screen().id(add).ok() == button;
        stood = if same { stood + 1 } else { 0 };
    }
    app.press(add).unwrap();
    wait_for(app, caption);
    app.type_text(caption, words).unwrap();
}

/// Has the stand-in call one of its Guide tools, once its last turn ended.
pub fn call(app: &mut Headless, tool: &str, arguments: &Value) {
    app.type_text(
        "id:agent-composer",
        &format!("Guide tool {tool} {arguments}"),
    )
    .unwrap();
    // The step's notice lies over Send for a few seconds, and can come after
    // the turn that ran the step has ended.
    app.wait_until("Send, with nothing over it", Duration::from_secs(90), |s| {
        s.accessibility(Some("id:agent-send"))
            .ok()
            .flatten()
            .and_then(|button| button.label)
            .as_deref()
            == Some("Send")
            && !s.matches("text:/ finished in /").unwrap()
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
    app.press("id:agent-send").unwrap();
}

/// Waits on the record, which the window saves after it draws.
pub fn wait_record(
    app: &mut Headless,
    w: &World,
    what: &str,
    done: impl Fn(&GuidedAnalysis) -> bool,
) {
    for _ in 0..600 {
        if done(&record(&w.project)) {
            return;
        }
        app.wait(Duration::from_millis(200)).unwrap();
    }
    panic!("{what}\n{}", texts(app));
}

/// Another project, opened beside the analysis, which comes back in front.
pub fn open_elsewhere(app: &mut Headless, w: &World) {
    let elsewhere = w.dir.path().canonicalize().unwrap().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    app.on_pick_paths(vec![elsewhere]).unwrap();
    app.press("id:main-menu").unwrap();
    app.press("id:mm-open").unwrap();
    super::trust_project(app, Duration::from_secs(60));
    // Which R and Python it should use, asked once the kernels are listed.
    if app
        .wait_for_within("text:Not now", Duration::from_secs(15))
        .is_ok()
    {
        app.press("text:Not now").unwrap();
        app.wait_for_gone("text:Not now", Duration::from_secs(30))
            .unwrap();
    }
    come_back(app, w);
}

/// The other project in front, by its capsule in the title bar.
pub fn go_elsewhere(app: &mut Headless) {
    app.press("id:project-capsule-elsewhere").unwrap();
    app.wait_for_gone("id:guide-header", Duration::from_secs(30))
        .unwrap();
}

/// The analysis in front again, on its Guide.
pub fn come_back(app: &mut Headless, w: &World) {
    let name = Path::new(&w.project).file_name().unwrap().to_string_lossy();
    app.press(&format!("id:project-capsule-{name}")).unwrap();
    wait_for(app, "id:guide-header");
}

/// The files the steps save, by their path in the project.
pub fn saved(project: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut folders = vec![project.join("results")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let name = path.strip_prefix(project).unwrap().to_string_lossy();
                files.insert(name.into_owned(), std::fs::read(&path).unwrap());
            }
        }
    }
    files
}

/// A figure was added after the report was written (`guide_report.rs`).
pub fn outdated_report(w: &World) {
    let status = step(&record(&w.project), GuidedStepId::Report).status;
    assert_eq!(status, GuidedStatus::OutOfDate);
}

pub fn report(w: &World) -> String {
    let written: sandhill_proto::GuidedReportWritten = recovery::call(
        &w.socket,
        Call::GuidedReport {
            project: w.project.clone(),
            render: false,
        },
    );
    std::fs::read_to_string(Path::new(&w.project).join(written.file)).unwrap()
}

/// Find changed regions saves a second run's tables beside the first's, by
/// hand or not: its names, as the first run's.
fn first_names(text: &str) -> String {
    text.replace("_R1881_vs_Vehicle_2", "_R1881_vs_Vehicle")
        .replace("_normalized_2", "_normalized")
}

/// The open step run by hand first, with `button`, then for the agent: the
/// same files, record and `steps.R`, with one line more in History, one
/// note in `steps.R` saying `asked` and the AI named in the report only then.
/// The run by hand ends while another project is in front, which changes
/// nothing (`guide_away.rs`).
pub fn runs_the_same(
    app: &mut Headless,
    w: &World,
    agent: &str,
    (id, name): (GuidedStepId, &str),
    button: &str,
    asked: &str,
) {
    let folder = Path::new(&w.project);
    open_elsewhere(app, w);
    app.press(button).unwrap();
    go_elsewhere(app);
    wait_record(app, w, &format!("{name} by hand"), |analysis| {
        step(analysis, id).history.len() == 1
    });
    come_back(app, w);
    let steps_file = folder.join("steps.R");
    let by_hand = (
        record(&w.project),
        saved(folder),
        std::fs::read_to_string(&steps_file).unwrap(),
    );
    assert!(!report(w).contains("AI assistance contributed"));
    call(app, "guide_run", &json!({"step": id}));
    wait_for(app, "id:agents-pane >> id:guide-run-card");
    wait_for(app, "id:guide >> id:guide-run-card");
    app.wait_until("Run to be ready", Duration::from_secs(30), |screen| {
        screen
            .enabled("id:guide >> id:guide-run-yes")
            .unwrap_or(false)
    })
    .unwrap();
    let waiting = record(&w.project);
    assert_eq!(step(&waiting, id).history.len(), 1);
    app.press("id:guide >> id:guide-run-yes").unwrap();
    app.wait_for_gone("id:guide-run-card", Duration::from_secs(15))
        .unwrap();
    wait_for(app, &format!("text:/Run for {agent}, approved by you/"));
    wait_record(app, w, &format!("{name} for the agent"), |analysis| {
        step(analysis, id).history.len() == 2
    });
    let mut after = record(&w.project);
    let ran = after.steps.iter_mut().find(|step| step.id == id).unwrap();
    let entry = ran.history.pop().unwrap();
    assert_eq!(entry.author.unwrap().agent, agent);
    assert!(entry.elapsed_ms.is_some());
    // Everything else is the run by hand's, but how long it took, which run
    // it was, and the report made above, which a step that the background
    // program writes puts out of date.
    ran.last_run_ms = step(&by_hand.0, id).last_run_ms;
    for step in &mut after.steps {
        let first = self::step(&by_hand.0, step.id);
        if step.id == GuidedStepId::Report {
            step.clone_from(first);
        }
        step.written.clone_from(&first.written);
    }
    after.report_file.clone_from(&by_hand.0.report_file);
    after.report_sha256.clone_from(&by_hand.0.report_sha256);
    let after: GuidedAnalysis =
        serde_json::from_str(&first_names(&serde_json::to_string(&after).unwrap())).unwrap();
    assert_eq!(after, by_hand.0);
    for (file, bytes) in saved(folder) {
        assert_eq!(by_hand.1.get(&first_names(&file)), Some(&bytes), "{file}");
    }
    let script = std::fs::read_to_string(&steps_file).unwrap();
    let (notes, again): (Vec<&str>, Vec<&str>) = script
        .strip_prefix(&by_hand.2)
        .expect("steps.R only grows")
        .lines()
        .partition(|line| line.starts_with("# "));
    let [note] = notes.as_slice() else {
        panic!("one note: {notes:?}");
    };
    assert!(
        note.contains(&format!("{asked} {agent}")) && note.ends_with("approved in Sandhill"),
        "{note}"
    );
    let again = first_names(&again.join("\n"));
    assert!(by_hand.2.ends_with(&format!("{again}\n")), "{again}");
    let written = report(w);
    assert!(written.contains(&format!("{name} by {agent}")));
    assert!(written.contains("with the analyst’s approval"));
}

/// Talks to Claude Code, where the pane opened on Codex.
pub fn pick_claude(app: &mut Headless) {
    app.press("id:agent-model").unwrap();
    wait_for(app, "id:model-picker-tab-claude");
    app.press("id:model-picker-tab-claude").unwrap();
    let model = "id:agent-model-option >> text:Sonnet 5.5";
    wait_for(app, model);
    app.press(model).unwrap();
    wait_for(app, "id:agent-model >> text:Sonnet 5.5");
    // An Escape goes nowhere while the picker is drawn again.
    for _ in 0..5 {
        app.press_key("escape").unwrap();
        if app
            .wait_for_gone("id:model-picker", Duration::from_secs(3))
            .is_ok()
        {
            break;
        }
    }
    wait_for(app, "text:/are sent to Anthropic/");
}

/// The agent on the steps after the peaks, whatever the method:
///
/// - A step the Guide's footer would not run is refused, and so is the
///   server's Start; neither shows a card. A histone mark's Guide has no
///   Motifs to ask for.
/// - The Run card names the steps as the Guide does, and says Motifs'
///   download; Don't Run leaves the analysis as it was.
/// - Quality check run for the agent in real R leaves the same files,
///   record and `steps.R` as the run by hand before it, plus its line in
///   History and its note in `steps.R`. The report names the AI only then.
/// - Once Find the peaks has run no cores are taken.
/// - A notebook loads the region counts, and its figure is listed in the
///   Report step.
pub fn works(mut w: World, agent: &str) {
    let folder = Path::new(&w.project).to_path_buf();
    let mut app = recovery::open(
        &w.dir.app_daemon(&w.exe).unwrap(),
        &w.home,
        &w.state,
        &w.project,
    );
    wait_for(&mut app, "id:guide-header");
    wait_for(&mut app, "id:agent-composer");
    open_step(&mut app, &w.project, GuidedStepId::Quality, "id:guided-run");
    app.wait_until(
        "the Guide to finish loading its counts",
        Duration::from_secs(90),
        |screen| screen.enabled("id:guided-run").unwrap_or(false),
    )
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));

    if agent == "Claude Code" {
        pick_claude(&mut app);
    }

    // Refused as the footer would, with no card and nothing changed.
    let before = record(&w.project);
    let motifs = before.agent_steps().contains(&GuidedStepId::Motifs);
    for (arguments, said) in [
        (json!({"step": "changed"}), "text:/Run Nearby genes first/"),
        (
            json!({"step": "motifs"}),
            if motifs {
                "text:/Find changed regions first/"
            } else {
                "text:/This analysis has no Motifs step/"
            },
        ),
        (
            json!({"step": "find-peaks"}),
            "text:/Start on a server stays with the analyst/",
        ),
    ] {
        call(&mut app, "guide_run", &arguments);
        wait_for(&mut app, said);
        assert!(
            app.screen()
                .accessibility(Some("id:guide-run-card"))
                .unwrap()
                .is_none()
        );
    }
    assert_eq!(record(&w.project), before);

    // The card says every step it would run, as this Guide names them, and
    // the download Run allows.
    let (then, says) = if motifs {
        (
            json!(["changed", "motifs"]),
            "Then runs Find changed regions, Motifs.",
        )
    } else {
        (json!(["changed"]), "Then runs Find changed regions.")
    };
    call(
        &mut app,
        "guide_run",
        &json!({"step": "nearby-genes", "then": then}),
    );
    wait_for(
        &mut app,
        &format!("id:agents-pane >> text:{agent} wants to run Nearby genes"),
    );
    wait_for(&mut app, &format!("id:agents-pane >> text:{says}"));
    let waits = "id:agents-pane >> text:/^With the project closed, Motifs waits until you open/";
    if motifs {
        wait_for(&mut app, waits);
    } else {
        assert!(app.screen().accessibility(Some(waits)).unwrap().is_none());
    }
    let downloads = "id:agents-pane >> text:/JASPAR 2024’s motifs/";
    if motifs {
        wait_for(&mut app, downloads);
    } else {
        assert!(
            app.screen()
                .accessibility(Some(downloads))
                .unwrap()
                .is_none()
        );
    }
    // The card is as wide as the message box under it, Run inside both.
    let right = |selector: &str| {
        let at = app.screen().layout(selector).unwrap().unwrap().bounds;
        at.origin.x.0 + at.size.width.0
    };
    let edge = right("id:agent-box-tray");
    let card = right("id:agents-pane >> id:guide-run-card");
    assert!((card - edge).abs() < 1.0, "card {card}, message box {edge}");
    assert!(right("id:agents-pane >> id:guide-run-yes") < edge);
    app.press("id:agents-pane >> id:guide-run-no").unwrap();
    app.wait_for_gone("id:guide-run-card", Duration::from_secs(15))
        .unwrap();
    assert_eq!(record(&w.project), before);

    runs_the_same(
        &mut app,
        &w,
        agent,
        (GuidedStepId::Quality, "Quality check"),
        "id:guided-run",
        "choices proposed by",
    );

    // The peaks are found, so there is no Start left to choose cores for.
    call(&mut app, "guide_suggest", &more_cores());
    wait_for(&mut app, "text:/Find the peaks has run already/");

    // A notebook on the region counts, and its figure in the Report step.
    call(
        &mut app,
        "guide_notebook",
        &json!({"name": "regions", "files": [sandhill_proto::ATAC_COUNTS]}),
    );
    wait_for(&mut app, "id:guide-notebook-source");
    let source = std::fs::read_to_string(folder.join("notebooks/regions.qmd")).unwrap();
    assert!(source.contains("# Find the peaks ·"), "{source}");
    assert!(source.contains("read.delim"), "{source}");
    try_call(
        &w.socket,
        Call::GuideReportAdd {
            project: w.project.clone(),
            notebook: "notebooks/regions.qmd".into(),
            caption: "Counts in each region".into(),
            code: "hist(guide_results[[1]][[2]])".into(),
            png: PNG.into(),
        },
    )
    .unwrap();
    outdated_report(&w);
    app.press("id:guide-tab").unwrap();
    open_step(
        &mut app,
        &w.project,
        GuidedStepId::Report,
        "id:guide-report-figures >> text:Counts in each region",
    );
    assert!(report(&w).contains("Counts in each region"));

    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}

pub fn more_cores() -> Value {
    json!({"step": "find-peaks", "title": "Use more cores",
           "reason": "The server is free.", "changes": {"cores": 24}})
}
