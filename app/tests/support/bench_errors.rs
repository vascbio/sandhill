//! What the RT-qPCR and Western blot Guides' tests of a failed run share
//! (`qpcr_draw_errors.rs`, `blots_draw_errors.rs`): real R whose folder
//! can't be written to, which is killed or stopped while it works, or which
//! isn't there.

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use nsh_testing::Headless;
use sandhill_proto::{Call, GuidedStatus, GuidedStepId, ImageComparison, QuickRequest, StepRun};

use super::guide_held::{LONG, answers, ends_soon, open_again, press_close, running, sessions};
use super::guide_peaks::{open_step, step, texts, wait_for, wait_record};
use super::guide_world::{World, record};
use super::{recovery, wait_outside, welcome_back};

pub const COMPARE: GuidedStepId = GuidedStepId::CompareGroups;
pub const FIGURES: &str = "results/figures";
/// The footer's words for a figure R could not draw.
pub const SAID: &str = "text:/ was not drawn. /";
pub const R_STOPPED: &str = "text:R stopped, so this step didn't finish.";
pub const HALTED: &str = "text:/^Stopped after /";
pub const NO_R: &str = "text:Sandhill found no R to run this step in.";
/// A Western blot's groups were compared and what follows is over: the blot
/// for a figure is cut again, which the stand-in can't.
pub const BLOTS_SETTLED: &str = "text:/The stand-in reader has no figure/";

pub fn open(w: &World) -> Headless {
    open_with(w, &w.dir.app_daemon(&w.exe).unwrap())
}

/// The same with the daemon made for the app before, for a test that opens
/// it more than once.
pub fn open_with(w: &World, daemon: &Path) -> Headless {
    let mut app = recovery::open(daemon, &w.home, &w.state, &w.project);
    wait_for(&mut app, "id:guide-header");
    app
}

pub fn close(app: Headless, mut w: World) {
    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}

/// One of the project's folders or files, which R can't write to while
/// `shut`.
fn shut(w: &World, place: &str, shut: bool) {
    let place = Path::new(&w.project).join(place);
    let mode = match (place.is_dir(), shut) {
        (true, true) => 0o555,
        (true, false) => 0o755,
        (false, true) => 0o444,
        (false, false) => 0o644,
    };
    std::fs::set_permissions(place, std::fs::Permissions::from_mode(mode)).unwrap();
}

pub fn on_page(app: &Headless, selectors: &[String]) -> bool {
    selectors
        .iter()
        .any(|figure| app.screen().matches(figure).unwrap())
}

/// The step's figures once the page shows them, by their files.
pub fn drawn(app: &mut Headless, w: &World, id: GuidedStepId) -> Vec<String> {
    wait_record(app, w, "the figures drawn", |analysis| {
        !step(analysis, id).figures.is_empty()
    });
    let figures: Vec<String> = step(&record(&w.project), id)
        .figures
        .iter()
        .map(|figure| format!("id:guide-figure-{}", figure.file))
        .collect();
    for figure in &figures {
        wait_for(app, figure);
    }
    figures
}

/// Sends the test's own R `signal`.
pub fn signal_r(w: &World, signal: &str) {
    let root = w.dir.path().canonicalize().unwrap();
    let root = root.to_string_lossy();
    let listed = Command::new("/bin/ps")
        .args(["-ww", "-axo", "pid=,command="])
        .output()
        .unwrap();
    let found: Vec<String> = String::from_utf8_lossy(&listed.stdout)
        .lines()
        .filter(|line| line.contains(&*root) && line.contains("IRkernel::main()"))
        .filter_map(|line| line.split_whitespace().next().map(str::to_string))
        .collect();
    assert!(!found.is_empty(), "the test's R is not running");
    let sent = Command::new("/bin/kill")
        .arg(signal)
        .args(&found)
        .status()
        .unwrap();
    assert!(sent.success());
}

/// How a run ends before its figures are drawn.
#[derive(Clone, Copy)]
pub enum End {
    /// R can't write to this folder or file.
    Shut(&'static str),
    /// R stops by itself.
    Killed,
    /// Stop in the footer.
    Halted,
}

impl End {
    /// Before the run starts: R holds still when it is to be ended.
    pub fn before(self, w: &World) {
        match self {
            End::Shut(folder) => shut(w, folder, true),
            End::Killed | End::Halted => signal_r(w, "-STOP"),
        }
    }

    /// Ends the run, which has started, and waits for the footer's words.
    pub fn now(self, app: &mut Headless, w: &World) {
        match self {
            End::Shut(FIGURES) => wait_for(app, SAID),
            // R's own words for the file it could not save.
            End::Shut(_) => wait_for(app, "text:/[Cc]ould not|cannot open/"),
            End::Killed => {
                wait_for(app, "id:guided-stop");
                signal_r(w, "-KILL");
                wait_for(app, R_STOPPED);
            }
            End::Halted => {
                wait_for(app, "id:guided-stop");
                super::click(app, "id:guided-stop");
                wait_for(app, "id:guided-stop-confirm");
                app.press("id:guided-stop-confirm").unwrap();
                wait_for(app, "text:Stopping…");
                signal_r(w, "-CONT");
                wait_for(app, HALTED);
            }
        }
    }

    /// Ends the run, at which R is held, with the project closed.
    pub fn away(self, app: &mut Headless, w: &World) {
        wait_for(app, "id:guided-stop");
        let current = || Call::CurrentStepRun {
            project: w.project.clone(),
        };
        // R is held still, so its session doesn't say so.
        wait_outside(app, "the background program having the run", LONG, || {
            recovery::call::<Option<StepRun>>(&w.socket, current())
                .is_some_and(|run| run.end.is_none())
        });
        let own = sessions(w)[0].id.clone();
        let button = match self {
            End::Halted => "Stop Kernels and Close",
            _ => "Close",
        };
        if let End::Shut(place) = self {
            shut(w, place, true);
        }
        answers(app, button);
        press_close(app, w);
        if matches!(self, End::Halted) {
            // The Stop has been sent, which R answers once it goes on.
            signal_r(w, "-CONT");
            welcome_back(app, LONG);
        } else {
            welcome_back(app, LONG);
            assert!(running(w, &own), "closing ended the step's R");
            let killed = matches!(self, End::Killed);
            signal_r(w, if killed { "-KILL" } else { "-CONT" });
        }
        ends_soon(app, w, &own);
    }

    /// What the page says of it when the project is opened again.
    pub fn said_later(self) -> &'static str {
        match self {
            End::Shut(FIGURES) => SAID,
            End::Shut(_) => "text:/[Cc]ould not|cannot open/",
            End::Killed => "text:/R stopped/",
            End::Halted => HALTED,
        }
    }

    /// Before the step runs again.
    pub fn over(self, w: &World) {
        if let End::Shut(folder) = self {
            shut(w, folder, false);
        }
    }
}

/// Presses a button that is off for a moment: a Western blot's figure is cut
/// again once its groups are compared.
pub fn press_once_on(app: &mut Headless, button: &str) {
    for _ in 0..300 {
        if app.screen().enabled(button).unwrap_or(false) && app.press(button).is_ok() {
            return;
        }
        app.wait(Duration::from_millis(100)).unwrap();
    }
    panic!("{button} stayed off\n{}", texts(app));
}

/// Picks from a list. A press while the page is drawn again opens nothing,
/// so it is pressed again.
pub fn choose(app: &mut Headless, list: &str, choice: &str) {
    for _ in 0..5 {
        press_once_on(app, list);
        for _ in 0..40 {
            if app.menu().is_some() {
                app.choose_menu_item(choice).unwrap();
                return;
            }
            app.wait(Duration::from_millis(50)).unwrap();
        }
    }
    panic!("{list} didn't open\n{}", texts(app));
}

/// A Guide's Compare groups.
pub struct Bench {
    pub world: fn(&str) -> Option<World>,
    /// "qpcr" or "blots", which its page's names begin with.
    pub name: &'static str,
    /// An earlier step's page, and what shows on it.
    pub earlier: (GuidedStepId, &'static str),
    /// What shows once the groups are compared and what follows is over.
    pub settled: &'static str,
    /// What isn't R's and stays on Compare groups' page.
    pub stays: &'static str,
    /// The list in Change…, and what is chosen in it.
    pub choose: (&'static str, &'static str),
    /// Whether a run compared what `choose` says.
    pub chosen: fn(&ImageComparison) -> bool,
}

fn compared(w: &World) -> ImageComparison {
    step(&record(&w.project), COMPARE)
        .requests
        .iter()
        .find_map(|request| match request {
            QuickRequest::QpcrCompare { settings, .. } => Some(settings.comparison.clone()),
            _ => None,
        })
        .unwrap()
}

/// Compare groups run again with another comparison, which ends as `end`
/// says: the footer has the reason, no older figure or table shows, now or
/// when the page is opened again, the step is out of date, and Run Again
/// runs the comparison chosen before it failed.
pub fn compare_groups_ends(bench: &Bench, end: End) {
    compare_ends(bench, end, false);
}

/// The same with the project closed while R is at it, and opened again
/// after the run has ended: the page is as it was left, with the reason.
pub fn compare_groups_ends_while_closed(bench: &Bench, end: End) {
    compare_ends(bench, end, true);
}

fn compare_ends(bench: &Bench, end: End, closed: bool) {
    let Some(w) = (bench.world)("codex") else {
        return;
    };
    let name = bench.name;
    let first_row = format!("id:{name}-fold-0");
    let mut app = open(&w);
    open_step(&mut app, &w.project, COMPARE, "id:guided-continue");
    app.press("id:guided-continue").unwrap();
    let older = drawn(&mut app, &w, COMPARE);
    wait_for(&mut app, &first_row);
    wait_for(&mut app, bench.settled);
    assert!(!(bench.chosen)(&compared(&w)));

    let change = format!("id:{name}-change-open");
    press_once_on(&mut app, &change);
    let again = format!("id:{name}-compare-again");
    wait_for(&mut app, &again);
    choose(&mut app, &format!("id:{}", bench.choose.0), bench.choose.1);
    if closed {
        signal_r(&w, "-STOP");
        press_once_on(&mut app, &again);
        end.away(&mut app, &w);
        open_again(&mut app, &w);
        // On the step that ended, with why, also once the project's new R
        // is there; another step opened ends that. Run is on again in the
        // same change of the page that once took the reason away.
        let why = end.said_later();
        wait_for(&mut app, why);
        wait_outside(&mut app, "the new R", LONG, || !sessions(&w).is_empty());
        app.wait_until("the page to know of the new R", LONG, |screen| {
            screen.enabled("id:guided-run").unwrap_or(false) || !screen.matches(why).unwrap()
        })
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
        let said = app.screen().matches(why).unwrap();
        assert!(said, "the reason went: {}", texts(&app));
        wait_for(&mut app, bench.stays);
    } else {
        end.before(&w);
        press_once_on(&mut app, &again);
        end.now(&mut app, &w);
    }
    wait_record(&mut app, &w, "the step out of date", |analysis| {
        step(analysis, COMPARE).status == GuidedStatus::OutOfDate
    });
    let gone = |app: &Headless| {
        assert!(!on_page(app, &older), "{}", texts(app));
        assert!(!app.screen().matches(&first_row).unwrap());
        assert!(app.screen().matches(bench.stays).unwrap());
    };
    gone(&app);
    wait_for(&mut app, "id:guided-run");
    // Another choice than the one that failed can still be made.
    wait_for(&mut app, &change);

    // Still so when the page is left and opened again.
    let (id, shows) = bench.earlier;
    open_step(&mut app, &w.project, id, shows);
    open_step(&mut app, &w.project, COMPARE, bench.stays);
    gone(&app);

    end.over(&w);
    // The page's own footer may be back, without R's words.
    let run = ["id:guided-run", "id:guided-continue"];
    let run = run
        .into_iter()
        .find(|run| app.screen().matches(run).unwrap());
    // R may still be starting in a project opened again.
    press_once_on(&mut app, run.unwrap());
    wait_record(&mut app, &w, "the groups compared again", |analysis| {
        step(analysis, COMPARE).status != GuidedStatus::OutOfDate
    });
    drawn(&mut app, &w, COMPARE);
    wait_for(&mut app, &first_row);
    assert!((bench.chosen)(&compared(&w)));
    for said in [SAID, R_STOPPED, HALTED] {
        assert!(!app.screen().matches(said).unwrap(), "{}", texts(&app));
    }
    close(app, w);
}

/// Ends the test's own R, the app closed.
pub fn r_gone(w: &World) {
    signal_r(w, "-KILL");
    let start = Instant::now();
    while !sessions(w).is_empty() {
        assert!(start.elapsed() < LONG, "the R never went");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// A project opened again has a new R, without the tables that the figures
/// on the pages were drawn from: Options… draws each of them all the same,
/// to the byte, and Keep draws those of the step `before` again in the
/// colours chosen (Juanjose, 2026-12-26). With that step come its button
/// that draws, and what its page shows once drawn.
pub fn options_draw_in_a_project_opened_again(bench: &Bench, before: (GuidedStepId, &str, &str)) {
    let Some(w) = (bench.world)("codex") else {
        return;
    };
    let (earlier, draw, shows_drawn) = before;
    let mut app = open(&w);
    open_step(&mut app, &w.project, earlier, draw);
    press_once_on(&mut app, draw);
    drawn(&mut app, &w, earlier);
    open_step(&mut app, &w.project, COMPARE, "id:guided-continue");
    app.press("id:guided-continue").unwrap();
    drawn(&mut app, &w, COMPARE);
    wait_for(&mut app, bench.settled);
    drop(app);
    r_gone(&w);

    let mut app = open(&w);
    let previewed = |screen: &nsh_testing::Screen| {
        screen.enabled("id:figure-options-keep").unwrap_or(false)
            && !screen.shows("Drawing…")
            && !screen.shows("Waiting for R…")
    };
    let folder = Path::new(&w.project);
    for (id, shows) in [(earlier, shows_drawn), (COMPARE, bench.stays)] {
        open_step(&mut app, &w.project, id, shows);
        for figure in &step(&record(&w.project), id).figures {
            press_once_on(&mut app, &format!("id:figure-options-open-{}", figure.file));
            wait_for(&mut app, "id:figure-options-picture");
            app.wait_until("the options drawn", LONG, previewed)
                .unwrap_or_else(|err| panic!("{}: {err}\n{}", figure.file, texts(&app)));
            let name = Path::new(&figure.file).file_name().unwrap();
            let preview = folder.join(".sandhill/figure-preview").join(name);
            assert!(
                std::fs::read(preview).unwrap()
                    == std::fs::read(folder.join(&figure.file)).unwrap(),
                "{} is drawn differently",
                figure.file
            );
            press_once_on(&mut app, "id:figure-options-cancel");
            app.wait_for_gone("id:figure-options-picture", LONG)
                .unwrap();
        }
    }

    let figure = step(&record(&w.project), COMPARE).figures[0].file.clone();
    press_once_on(&mut app, &format!("id:figure-options-open-{figure}"));
    wait_for(&mut app, "id:figure-options-scheme");
    app.press("id:figure-options-scheme").unwrap();
    app.choose_menu_item("Colour-blind safe").unwrap();
    app.wait_until("the colours drawn", LONG, previewed)
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    press_once_on(&mut app, "id:figure-options-keep");
    wait_record(&mut app, &w, "every figure in the colours", |analysis| {
        let plots = |id| {
            let requests = step(analysis, id).requests.iter();
            requests.filter_map(|request| match request {
                QuickRequest::Plot { settings, .. } => Some(settings.colours.is_some()),
                _ => None,
            })
        };
        plots(earlier)
            .chain(plots(COMPARE))
            .all(|coloured| coloured)
    });
    assert!(!app.screen().matches(SAID).unwrap(), "{}", texts(&app));
    close(app, w);
}
