//! A Guide whose step the test holds in the middle, and the project closed,
//! quit and opened around it (`guide_closing.rs`, `step_runs.rs`).
//!
//! A step is made long by its R: `file.rename`, with which the steps put
//! each finished file in its place, waits there while a file of the test's
//! is on the disk. Stop reaches it as it reaches any other R code.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nsh_testing::{DialogAnswer, Headless};
use sandhill_proto::{
    Call, GuidedStatus, GuidedStepId, QuickRequest, ScSample, SessionInfo, SessionRun, SessionRuns,
    SessionStatus,
};

use serde_json::{Value, json};

use super::guide_peaks::{step, texts, wait_for};
use super::guide_world::{World, record};
use super::{recovery, wait_outside};

pub const LONG: Duration = Duration::from_secs(120);

/// Each question asked: its title, its words and its buttons.
pub type Asked = Arc<Mutex<Vec<(String, String, Vec<String>)>>>;

pub fn name(w: &World) -> String {
    let name = Path::new(&w.project).file_name().unwrap();
    name.to_string_lossy().into_owned()
}

/// The world's R waits in `file.rename` while this file is there.
pub fn hold(w: &World) -> PathBuf {
    w.dir.path().canonicalize().unwrap().join("hold")
}

/// R makes it once it is at the step.
fn at_step(w: &World) -> PathBuf {
    hold(w).with_file_name("at-step")
}

/// Made before the app opens: R reads it as it starts. Single-cell's Quality
/// check works for ten seconds before its first file, so R is at that step
/// once it has loaded scop, which it does first.
pub fn slow_steps(w: &World) {
    r_holds(
        w,
        "library(methods)\n  invisible(suppressMessages(trace(\"file.rename\", held, \
         print = FALSE, where = baseenv())))\n  \
         setHook(packageEvent(\"scop\", \"onLoad\"), function(...) file.create(at_step))",
    );
}

/// The step waits only as it puts a figure into its place, the one with
/// `name` in its file's: the figures before it are drawn, and the tables
/// are in the project.
pub fn slow_figure(w: &World, name: &str) {
    r_holds(
        w,
        &format!(
            "held <- bquote(if (any(grepl({name:?}, to, fixed = TRUE))) .(held))\n  \
             library(methods)\n  \
             invisible(suppressMessages(trace(\"file.rename\", held, print = FALSE, \
             where = baseenv())))"
        ),
    );
}

/// R itself waits as it starts, before it answers anything.
pub fn r_waits_to_start(w: &World) {
    r_holds(w, "eval(held)");
}

/// `at` runs as R starts, with `held` to wait while the hold is there, and
/// the file `at_step` to make before that.
pub fn r_holds(w: &World, at: &str) {
    let hold = hold(w);
    std::fs::write(
        w.home.join(".Rprofile"),
        format!(
            "local({{\n  at_step <- {:?}\n  held <- bquote(while (file.exists(.({:?}))) {{\n    \
             file.create(.(at_step))\n    Sys.sleep(0.1)\n  }})\n  {at}\n}})\n",
            at_step(w).to_string_lossy(),
            hold.to_string_lossy()
        ),
    )
    .unwrap();
}

pub fn open(w: &World) -> Headless {
    let mut app = recovery::open(
        &w.dir.app_daemon(&w.exe).unwrap(),
        &w.home,
        &w.state,
        &w.project,
    );
    wait_for(&mut app, "id:guide-header");
    app
}

/// Answers every question with `button`, and keeps what was asked.
pub fn answers(app: &mut Headless, button: &str) -> Asked {
    let asked = Asked::default();
    let (seen, button) = (asked.clone(), button.to_string());
    app.on_dialog(move |dialog| {
        seen.lock().unwrap().push((
            dialog.title.clone().unwrap_or_default(),
            dialog.message.clone().unwrap_or_default(),
            dialog.buttons.iter().map(|b| b.text.clone()).collect(),
        ));
        DialogAnswer::Press(button.clone())
    });
    asked
}

pub fn press_close(app: &mut Headless, w: &World) {
    app.press(&format!("id:close-project-{}", name(w))).unwrap();
}

/// The project's running sessions, oldest first.
pub fn sessions(w: &World) -> Vec<SessionInfo> {
    let all: Vec<SessionInfo> = recovery::call(&w.socket, Call::ListSessions);
    let mut found: Vec<_> = all
        .into_iter()
        .filter(|s| s.status == SessionStatus::Running && s.project.as_deref() == Some(&w.project))
        .collect();
    found.sort_by_key(|s| s.created_ms);
    found
}

pub fn runs(w: &World, session: &str) -> Vec<SessionRun> {
    let limit = Some(20);
    let session = session.to_string();
    recovery::call::<SessionRuns>(&w.socket, Call::SessionRuns { session, limit }).runs
}

pub fn running(w: &World, session: &str) -> bool {
    sessions(w).iter().any(|s| s.id == session)
}

pub fn ends_soon(app: &mut Headless, w: &World, session: &str) {
    let soon = Duration::from_secs(20);
    wait_outside(app, "the Guide's R ending", soon, || !running(w, session));
}

/// Quality check, or `id`, run by hand and held in the middle.
pub fn start_step(app: &mut Headless, w: &World, id: GuidedStepId, button: &str) -> String {
    std::fs::write(hold(w), "").unwrap();
    app.wait_until("the step to be ready", LONG, |screen| {
        screen.enabled(button).unwrap_or(false)
    })
    .unwrap_or_else(|err| panic!("{id:?}: {err}\n{}", texts(app)));
    let _ = std::fs::remove_file(at_step(w));
    app.press(button).unwrap();
    let mut found = None;
    wait_outside(app, "the step's code running", LONG, || {
        found = sessions(w)
            .into_iter()
            .filter(|s| s.pending_runs > 0)
            .map(|s| s.id)
            .find(|id| {
                runs(w, id).last().is_some_and(|run| {
                    run.finished_ms.is_none() && run.by.as_deref() == Some("Sandhill")
                })
            });
        found.is_some()
    });
    wait_outside(app, "R at the step", LONG, || at_step(w).exists());
    wait_for(app, "id:guided-stop");
    found.unwrap()
}

pub fn stands(w: &World, id: GuidedStepId) -> (GuidedStatus, usize) {
    let analysis = record(&w.project);
    let step = step(&analysis, id);
    (step.status, step.history.len())
}

/// What `steps.R` says of the steps: not that they read the tables again.
pub fn steps_r(w: &World) -> Vec<String> {
    let all = std::fs::read_to_string(Path::new(&w.project).join("steps.R")).unwrap_or_default();
    all.lines()
        .filter(|line| !line.contains(r#""action":"load""#))
        .map(str::to_string)
        .collect()
}

pub fn wait_quit(app: &mut Headless, limit: Duration) {
    let start = Instant::now();
    while !app.quit() {
        assert!(start.elapsed() < limit, "quitting took {limit:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub fn close(app: Headless, mut w: World) {
    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}

/// The project opened again from Welcome, or beside another.
pub fn open_again(app: &mut Headless, w: &World) {
    app.on_pick_paths(vec![PathBuf::from(&w.project)]).unwrap();
    app.press_key("mod+o").unwrap();
    wait_for(app, &format!("id:project-capsule-{}", name(w)));
}

/// Whether a file of the background program's says `words`.
pub fn kept_in(folder: &Path, words: &str) -> bool {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => kept_in(&entry.path(), words),
            Ok(kind) if kind.is_file() => std::fs::read(entry.path())
                .is_ok_and(|all| String::from_utf8_lossy(&all).contains(words)),
            _ => false,
        })
}

/// The test's Python passes for one with OmicVerse, whose steps don't run
/// in it. Made before the app opens.
pub fn omicverse_in_name(w: &World) {
    let modules = w.home.join("modules");
    std::fs::create_dir_all(modules.join("omicverse")).unwrap();
    std::fs::write(modules.join("omicverse/__init__.py"), "").unwrap();
    let info = modules.join("omicverse-2.4.3.dist-info");
    std::fs::create_dir_all(&info).unwrap();
    std::fs::write(
        info.join("METADATA"),
        "Metadata-Version: 2.1\nName: omicverse\nVersion: 2.4.3\n",
    )
    .unwrap();
}

/// The analysis' one sample, as the Guide asks for it.
pub fn samples(w: &World) -> Vec<ScSample> {
    vec![ScSample {
        name: "lab".into(),
        path: record(&w.project).inputs[0].file.clone(),
        condition: None,
    }]
}

/// Quality check in the Guide's Python is a stand-in, as the real one needs
/// OmicVerse, and waits while the hold is there.
pub fn python_stand_in(w: &World, session: &str) {
    let quoted = |path: PathBuf| json!(path).to_string();
    let code = format!(
        r#"def _stand_in(request, context, figures, source=None):
    import os, time
    while os.path.exists({}):
        time.sleep(0.05)
    return {{"facts": {{"checks": [{{"outcome": "pass", "text": "All cells kept."}}], "outputs": []}},
            "sentence": "Every cell was kept."}}
_sandhill_quick_py.__globals__["run_guide"] = _stand_in
"#,
        quoted(hold(w))
    );
    // Reading the samples fails without the real OmicVerse, and leaves the
    // Guide's code in the session.
    let _ = recovery::try_call::<Value>(
        &w.socket,
        Call::QuickRun {
            session: session.into(),
            project: w.project.clone(),
            request: QuickRequest::ScRead {
                samples: samples(w),
            },
            guided_step: None,
        },
    );
    let _: Value = recovery::call(
        &w.socket,
        Call::Execute {
            session: session.into(),
            code,
            cell: None,
            quiet: true,
            by: Some("Sandhill".into()),
            quarto_text: None,
            chunk_lines: None,
        },
    );
    std::fs::write(hold(w), "").unwrap();
}

/// The same with every package that the Guide looks for, so that its page
/// offers Run: the steps are the stand-in's.
pub fn omicverse_packages(w: &World) {
    omicverse_in_name(w);
    let packages = [
        "scanpy",
        "anndata",
        "numpy",
        "pandas",
        "scipy",
        "h5py",
        "pyscdblfinder",
        "pydeseq2",
    ];
    for name in packages {
        let info = w.home.join(format!("modules/{name}-1.0.0.dist-info"));
        std::fs::create_dir_all(&info).unwrap();
        std::fs::write(
            info.join("METADATA"),
            format!("Metadata-Version: 2.1\nName: {name}\nVersion: 1.0.0\n"),
        )
        .unwrap();
    }
}

/// What agents were told of their runs that waits for a message, in every
/// conversation, oldest first.
pub fn told(w: &World) -> Vec<Value> {
    let mut kept = Vec::new();
    let mut folders: Vec<PathBuf> = vec![w.state.clone()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if folder.ends_with("guide-results")
                // Not one that is still being written.
                && path.extension().is_some_and(|ending| ending == "json")
                && let Ok(result) = serde_json::from_slice(&std::fs::read(&path).unwrap())
            {
                kept.push((entry.metadata().unwrap().modified().unwrap(), result));
            }
        }
    }
    kept.sort_by_key(|(at, _)| *at);
    kept.into_iter().map(|(_, result)| result).collect()
}
