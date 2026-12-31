//! The pages of a table of measurements, drawn without a window, and the
//! grid typed into with nsh's headless driver. The data is the drawings'
//! made-up human study: PSA in the medium of LNCaP cells given Vehicle,
//! R1881, or R1881 with enzalutamide, in five experiments.

use std::sync::Mutex;
use std::time::Duration;

use nsh_core::prelude::*;
use sandhill_proto::{CompareSpec, Known, MeasureFacts, OneRowIs, QuickFrom, QuickResult};

use super::grid::{Grid, Pos};
use super::made_up::{PSA, psa_reply};
use super::view::{Actions, PageData, page};
use super::{ChooseDraft, MeasureUi, OptionsDraft, Outcome, Panel, layouts, spec};

fn grid_of(text: &str) -> Grid {
    let mut g = Grid::new(3, 5);
    g.paste(text);
    g
}

/// The facts What we know holds for `grid`, with what one row is as
/// given (a guess when `told` is false).
fn facts(grid: &Grid, one_row: Option<(OneRowIs, bool)>) -> MeasureFacts {
    let mut f = MeasureFacts::new(Vec::new(), true, true);
    spec::follow(&mut f, &Grid::new(3, 5), grid);
    if let Some((answer, told)) = one_row {
        f.one_row_is = Some(Known {
            value: answer,
            from: if told {
                QuickFrom::Told
            } else {
                QuickFrom::Suggested
            },
        });
    }
    f.values_name = Some(Known::told("PSA in the medium".into()));
    f.unit = Some("ng/mL".into());
    f
}

fn data(facts: MeasureFacts) -> PageData {
    PageData {
        name: "psa-elisa".into(),
        file: "tables/psa-elisa.tsv".into(),
        facts,
        r_ready: true,
        asking: false,
        beside: true,
        middle: 1000.0,
        editable: true,
        on_page: None,
    }
}

/// The drawings' result, as `stats.R` returns it.
fn psa_outcome(spec: CompareSpec, read: (MeasureFacts, Grid)) -> Outcome {
    Outcome::from_reply(spec, read, 1, &psa_reply()).unwrap()
}

/// The table told one experiment per row, and its result.
fn answered() -> (Grid, MeasureFacts, Outcome) {
    let grid = grid_of(PSA);
    let f = facts(&grid, Some((OneRowIs::Experiment, true)));
    let spec = spec::compare_spec("tables/psa-elisa.tsv", &f, &grid, "0.1.0").unwrap();
    let outcome = psa_outcome(spec, (f.clone(), grid.clone()));
    (grid, f, outcome)
}

/// A figure keeps its own shape on the page where it is wider than the usual
/// frame, and where it grew to two rows of measures.
#[test]
fn a_figure_that_grew_is_shown_as_high_as_it_was_drawn() {
    let (_, _, mut outcome) = answered();
    for (width, height, drawn_high, size, shape) in [
        (5.0, 4.0, None, (5.0, 4.0), None),
        (12.0, 4.0, None, (12.0, 4.0), Some(3.0)),
        (12.0, 4.0, Some(6.0), (12.0, 6.0), Some(2.0)),
        (5.0, 4.0, Some(8.0), (5.0, 8.0), Some(0.625)),
    ] {
        let figure = outcome.spec.figure.as_mut().unwrap();
        (figure.width, figure.height) = (width, height);
        outcome.result.drawn_high = drawn_high;
        assert_eq!(outcome.figure_size(), Some(size));
        assert_eq!(outcome.figure_shape(), shape, "{size:?}");
    }
}

// ---- Drawn without a window --------------------------------------------------

/// What a drawing shows.
#[derive(Clone)]
struct Drawn {
    d: PageData,
    grid: Grid,
    outcome: Option<Outcome>,
    panel: Panel,
    /// Options…' draft: its dialog over the page.
    options: Option<OptionsDraft>,
    keyboard: bool,
    /// Typed in the picked cell, not kept yet.
    typed: String,
    /// The first box takes the keyboard (the interactive test).
    focus: bool,
    /// The table changed since the result was worked out.
    behind: bool,
    /// Each kept change makes the page again, as Explore does when a
    /// result comes with it.
    remakes: bool,
    /// Why there is no result.
    failed: Option<super::Failed>,
}

impl Drawn {
    fn new(d: PageData, grid: Grid) -> Self {
        Drawn {
            d,
            grid,
            outcome: None,
            panel: Panel::None,
            options: None,
            keyboard: false,
            typed: String::new(),
            focus: false,
            behind: false,
            remakes: false,
            failed: None,
        }
    }
}

// The engine draws on its own thread: the state goes through a lock, and
// the drawings take turns.
static STATE: Mutex<Option<Drawn>> = Mutex::new(None);
static TURN: Mutex<()> = Mutex::new(());
/// The grid and the box's text as they are after each change (the
/// interactive test reads them).
static NOW: Mutex<Option<(Grid, String, usize)>> = Mutex::new(None);
/// What the buttons asked for, in order.
static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[component]
fn Shown() -> impl IntoElement {
    let s = STATE.lock().unwrap().clone().unwrap();
    let ui = MeasureUi::new(s.grid.clone());
    if let Some(o) = &s.outcome {
        let revision = o.revision;
        ui.live.update(|l| {
            l.revision = revision;
            l.sent = revision;
            l.shown = revision;
        });
        ui.outcome.set(Some(o.clone()));
    }
    if s.behind {
        ui.live.update(|l| {
            l.change();
        });
    }
    ui.error.set(s.failed.clone());
    ui.panel.set(s.panel.clone());
    ui.options.set(s.options.clone());
    ui.keyboard.set(s.keyboard);
    ui.wants_focus.set(s.focus);
    if !s.typed.is_empty() {
        ui.typed.set(s.typed.clone());
    }
    *NOW.lock().unwrap() = None;
    effect(move || {
        let grid = ui.grid.get();
        let typed = ui.typed.get();
        let mut now = NOW.lock().unwrap();
        let changes = now.as_ref().map_or(0, |n| n.2);
        *now = Some((grid, typed, changes));
    });
    let mut a = Actions::none();
    // Explore makes the page again whenever the session changes: a press
    // here does the same, twice in one turn, as Keep's answer changes the
    // session more than once (nsh #6188's case).
    let remake = signal(0u32);
    let remakes = s.remakes;
    a.changed = std::rc::Rc::new(move || {
        if let Some(now) = NOW.lock().unwrap().as_mut() {
            now.2 += 1;
        }
        if remakes {
            remake.update(|n| *n += 1);
        }
    });
    CALLS.lock().unwrap().clear();
    let call = |s: String| CALLS.lock().unwrap().push(s);
    a.compare = std::rc::Rc::new(move || call("compare".into()));
    a.xy_layout = std::rc::Rc::new(move || call("xy layout".into()));
    a.several_layout = std::rc::Rc::new(move || call("several layout".into()));
    a.groups_layout = std::rc::Rc::new(move || call("groups layout".into()));
    a.two_way_layout = std::rc::Rc::new(move || call("two way layout".into()));
    a.survival_layout = std::rc::Rc::new(move || call("survival layout".into()));
    a.counts_layout = std::rc::Rc::new(move || call("counts layout".into()));
    a.leave_out = std::rc::Rc::new(move |pos: Pos, reason: String| {
        call(format!("leave out {},{}: {reason}", pos.row, pos.col))
    });
    a.one_row = std::rc::Rc::new(move |answer: OneRowIs| call(format!("one row {answer:?}")));
    a.use_test = std::rc::Rc::new(move |d: ChooseDraft| {
        call(format!("use {:?} {:?}", d.compare, d.test));
        *USED.lock().unwrap() = Some(d);
    });
    a.xy_weights = std::rc::Rc::new(move |by| call(format!("weights {by:?}")));
    a.redraw = std::rc::Rc::new(move |o: sandhill_proto::GroupFigureOptions| {
        call(format!("redraw {} {:?}", o.kind, o.axis_name))
    });
    a.cancel_options = std::rc::Rc::new(move |o: sandhill_proto::GroupFigureOptions| {
        call(format!("cancel {}", o.kind))
    });
    a.rename = std::rc::Rc::new(move |name: String| call(format!("rename {name}")));
    a.keep_options = std::rc::Rc::new(move |o: sandhill_proto::GroupFigureOptions| {
        call(format!("keep {} {:?}", o.kind, o.axis_name));
        *KEPT.lock().unwrap() = Some(o);
    });
    // Options…' dialog over the page, made again only as it opens, as the
    // window mounts it.
    let (od, oa) = (std::rc::Rc::new(s.d.clone()), a.clone());
    let open = computed(move || ui.options.with(Option::is_some));
    let (pd, pa) = (s.d.clone(), a);
    view()
        .size_full()
        .child(
            view()
                .w(px(40.0))
                .h(px(4.0))
                .test_id("remake-page")
                .on_press(move || {
                    remake.update(|n| *n += 1);
                    remake.update(|n| *n += 1);
                }),
        )
        .child(dynamic(move || {
            remake.get();
            untracked(|| page(pd.clone(), pa.clone(), ui))
        }))
        .child(dynamic(move || {
            open.get()
                .then(|| untracked(|| super::view::options::card(&od, &oa, ui)))
        }))
}

/// The draft Use This Test used last.
static USED: Mutex<Option<ChooseDraft>> = Mutex::new(None);

/// The options Keep kept last.
static KEPT: Mutex<Option<sandhill_proto::GroupFigureOptions>> = Mutex::new(None);

/// The drawing, read with `look`.
fn look_at<T>(s: Drawn, look: impl FnOnce(&mut nsh_testing::Headless) -> T) -> T {
    look_at_by(nsh_core::time::Clock::system(), s, look)
}

/// The same by a clock of the test's own, which can hold a frame back.
fn look_at_by<T>(
    clock: nsh_core::time::Clock,
    s: Drawn,
    look: impl FnOnce(&mut nsh_testing::Headless) -> T,
) -> T {
    let _turn = TURN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(s);
    let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Shown>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    // A Mac's press takes the keyboard from the box it is outside of.
    config.environment.idiom = nsh_core::platform::Idiom::Desktop;
    config.viewport = nsh_core::geometry::size(px(1500.), px(1100.));
    config.clock = clock;
    let mut app = nsh_testing::Headless::start(config).unwrap();
    MASKS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
    app.observe(|_, batch| {
        take_masks(batch);
        take_cells(batch);
    });
    app.wait_for_within("id:guided-footer", Duration::from_secs(5))
        .unwrap();
    look(&mut app)
}

fn texts(s: Drawn) -> Vec<String> {
    let outcome = s.outcome.clone();
    let texts: Vec<String> = look_at(s, |app| {
        app.screen()
            .texts()
            .into_iter()
            .map(str::to_string)
            .collect()
    });
    // No line of a result's sentence ends inside "p < 0.0001". The spaces
    // that see to it read as any other in what follows.
    if let Some(o) = &outcome {
        let measures = o.result.comparisons.iter().map(|c| &c.sentence);
        for said in measures.chain([&o.sentence, &o.result.overall]) {
            let loose = super::words::typographic(said);
            let shown = texts.iter().any(|t| t.contains(&loose));
            assert!(!shown || loose == super::words::sentence(said), "{loose}");
        }
    }
    let texts: Vec<String> = texts.iter().map(|t| t.replace('\u{a0}', " ")).collect();
    // The numbers of the questions behind the design stay in the code.
    let asked = |w: &str| w.len() >= 4 && w.starts_with('Q') && w[1..].parse::<u32>().is_ok();
    for t in &texts {
        let mut words = t.split(|c: char| !c.is_ascii_alphanumeric());
        assert!(!words.any(asked), "a question's number in {t:?}");
    }
    texts
}

fn has(texts: &[String], want: &str) {
    assert!(
        texts.iter().any(|t| t == want),
        "missing {want:?} in {texts:#?}"
    );
}

fn lacks(texts: &[String], unwanted: &str) {
    assert!(
        !texts.iter().any(|t| t == unwanted),
        "{unwanted:?} should not show"
    );
}

/// Whether the button `id` takes a click.
fn enabled(s: Drawn, id: &str) -> bool {
    look_at(s, |app| app.screen().enabled(&format!("id:{id}")).unwrap())
}

#[test]
fn a_new_table_offers_the_layouts_and_waits_for_numbers() {
    let grid = Grid::new(3, 5);
    let f = MeasureFacts::new(Vec::new(), true, true);
    let texts = texts(Drawn::new(data(f.clone()), grid.clone()));
    for want in [
        "New table",
        "Groups side by side",
        "Two things varied",
        "X and Y",
        "Time to an event",
        "Counts",
        "Name the groups in the top row. A row’s name (an experiment, a person) is optional.",
        "Group 1",
        "Group 2",
        "Group 3",
        "typed in Sandhill",
        "Paste",
        "Which layout?",
        "What one row is matters most",
        "Nothing to test yet: the table is empty.",
        "Compare Groups",
    ] {
        has(&texts, want);
    }
    assert!(!enabled(Drawn::new(data(f), grid), "measure-compare"));
}

#[test]
fn what_one_row_is_is_asked_with_sandhills_guess() {
    let grid = grid_of(PSA);
    let f = facts(&grid, None);
    assert_eq!(
        f.one_row_is,
        Some(Known {
            value: OneRowIs::Experiment,
            from: QuickFrom::Suggested
        })
    );
    let texts = texts(Drawn::new(data(f.clone()), grid.clone()));
    for want in [
        "Your numbers",
        "15 numbers pasted from Excel: 3 columns with a name over each, 5 rows with a name before each. Click a cell to change it; every change can be undone.",
        "What is one row?",
        "Guess",
        "A separate sample each time",
        "Row 1 of Vehicle has nothing to do with row 1 of R1881: different animals, people or cultures. 15 samples.",
        "One experiment, with every group in it",
        "Each row was done together on one day, or comes from one person. The test then compares the groups inside each row. 5 experiments.",
        "Repeats of one sample",
        "Sandhill guesses the second because the rows are named Exp 1 to Exp 5.",
        "That Is Right",
        "1 warning",
        "What one row is decides the test, and only you know it. Answer it under the table.",
        "15 numbers read, none missing, none turned into a date or text.",
        "Every group has 5 values. With 2 in a group a test runs with a caution; with 1 it does not.",
        "Vehicle is taken as the group the others are compared with: it is the first column. Change it in What we know.",
        "the names over the columns and before the rows. Sandhill took the top row as group names and the first column as row names because neither holds numbers.",
        "Waiting for one answer: what one row is.",
        "Vehicle",
        "Exp 4",
        "22.9",
    ] {
        has(&texts, want);
    }
    assert!(!enabled(Drawn::new(data(f), grid), "measure-compare"));
}

#[test]
fn a_paste_with_marks_waits_and_says_what_to_do() {
    let pasted = PSA
        .replace("Exp 2\t2.3", "Exp 2\t<0.5")
        .replace("Exp 3\t3.3\t30.3\t9.0", "Exp 3\t3.3\t30.3\tn.d.")
        .replace("Exp 4\t3.1\t22.9\t10.0", "Exp 4\t3.1\t22.9\t10-Mar")
        .replace("Exp 5\t4.4\t30.2", "Exp 5\t4.4\t30.2 / 29.8");
    let grid = grid_of(&pasted);
    let f = facts(&grid, Some((OneRowIs::Experiment, true)));
    let texts = texts(Drawn::new(data(f.clone()), grid.clone()));
    for want in [
        "15 cells pasted from Excel: 3 columns with a name over each, 5 rows with a name before each. 11 are numbers; 4 are not, and Sandhill does not guess what they mean. Each is marked here and said in the notes.",
        "4 warnings",
        "Exp 2, Vehicle: “<0.5” is not a number. It may mean below what the kit can measure. Type the value to use, or Leave Out… with the reason.",
        "Exp 3, R1881 + Enza: “n.d.” is not a number. Type one, or Leave Out… with the reason.",
        "Exp 4, R1881 + Enza: Excel turned this into a date (10 March). If it was 10.3, type 10.3.",
        "Exp 5, R1881: two numbers in one cell (30.2 and 29.8). If they are repeats of one sample, type their mean; if they are two experiments, give each a row.",
        "The other 11 read as numbers, with a dot for decimals throughout.",
        "Every group has a name over its column; the rows are named Exp 1 to Exp 5.",
        "the marked cells. Nothing is turned into a number by itself: a value left out stays in the table, struck through, and the methods say which and why.",
        "4 cells are not numbers yet. Compare Groups waits for them.",
        "Leave Out…",
        "<0.5",
        "n.d.",
        "10-Mar",
        "30.2 / 29.8",
    ] {
        has(&texts, want);
    }
    assert!(!enabled(
        Drawn::new(data(f.clone()), grid.clone()),
        "measure-compare"
    ));
    assert!(enabled(Drawn::new(data(f), grid), "measure-leave-ask"));
}

#[test]
fn repeats_of_one_sample_alone_cannot_be_tested() {
    let grid = grid_of(
        &PSA.replace("Exp 1", "Well A")
            .replace("Exp 2", "Well B")
            .replace("Exp 3", "Well C")
            .replace("Exp 4", "Well D")
            .replace("Exp 5", "Well E"),
    );
    let f = facts(&grid, Some((OneRowIs::Repeat, true)));
    let texts = texts(Drawn::new(data(f.clone()), grid.clone()));
    for want in [
        "15 numbers pasted from Excel: 3 columns with a name over each, 5 rows named Well A to Well E.",
        "What is one row?",
        "The rows are wells or fields of the same culture. They are averaged first and count as one value.",
        "Nothing can be tested",
        "Each group is then one sample measured 5 times: there is no second sample to tell a difference between groups from a difference between cultures. More experiments are needed (other days, other cultures), each as a row of its own, not another test.",
        "Each group is one sample: its 5 wells are averaged into one value, and one value in a group cannot be tested.",
        "the rows’ names. Sandhill guessed repeats because they are named Well A to Well E. If the wells came from different days or cultures, they are experiments: pick the second answer.",
        "Can’t test: each group is one sample measured 5 times.",
    ] {
        has(&texts, want);
    }
    lacks(&texts, "Guess");
    assert!(!enabled(Drawn::new(data(f), grid), "measure-compare"));
}

/// The approved drawing's luciferase (`p2-repeats-question`): rows whose
/// names repeat, 3 wells in each of 3 experiments.
const WELLS: &str = "\tVehicle\tR1881\tR1881 + Enza
Exp 1\t9.8\t104.8\t28.6
Exp 1\t9.1\t126.8\t28.0
Exp 1\t8.7\t135.3\t30.4
Exp 2\t9.1\t97.2\t24.1
Exp 2\t8.8\t84.1\t23.4
Exp 2\t10.1\t111.5\t24.2
Exp 3\t7.0\t82.6\t13.7
Exp 3\t7.9\t92.9\t14.7
Exp 3\t7.8\t97.5\t12.3
";

#[test]
fn rows_whose_names_repeat_are_asked_as_wells_of_experiments() {
    let grid = grid_of(WELLS);
    let f = facts(&grid, None);
    assert_eq!(f.one_row_is.as_ref().map(|k| k.value), Some(OneRowIs::Well));
    let texts = texts(Drawn::new(data(f.clone()), grid.clone()));
    for want in [
        "What is one row?",
        "A separate sample each time",
        "One experiment, with every group in it",
        "Repeats of one sample",
        "A well of an experiment; the names say which",
        "Exp 1 to Exp 3, 3 wells each, every group in each: the wells are averaged, then the 3 experiments compared inside each.",
        "Sandhill guesses the fourth because each name comes 3 times, and each experiment holds every group.",
    ] {
        has(&texts, want);
    }
    // Told, the request asks for wells, and Change… offers every well with
    // each experiment's culture as a grouping.
    let mut told = f;
    told.one_row_is = Some(Known::told(OneRowIs::Well));
    let spec = spec::compare_spec("tables/luciferase.tsv", &told, &grid, "0.1.0").unwrap();
    assert_eq!(spec.one_row_is, OneRowIs::Well);
    let c = super::words::choices(
        3,
        OneRowIs::Well,
        sandhill_proto::CompareWith::Control,
        0,
        sandhill_proto::CompareAs::Ratios,
        "Vehicle",
        27,
        9,
        (9, 9),
        false,
    );
    assert!(
        c.fit
            .iter()
            .any(|o| o.test == Some(sandhill_proto::GroupTest::Mixed)
                && o.title
                    == "Every well, with each experiment’s culture as a grouping (a mixed model)")
    );
}

#[test]
fn an_experiment_lacking_a_group_is_said_and_the_rest_tested() {
    let grid = grid_of(&PSA.replace("Exp 4\t3.1\t22.9\t10.0", "Exp 4\t3.1\t22.9\t"));
    let f = facts(&grid, Some((OneRowIs::Experiment, true)));
    let texts = texts(Drawn::new(data(f.clone()), grid.clone()));
    for want in [
        "14 numbers: Exp 4 has none for R1881 + Enza.",
        "Exp 4 lacks R1881 + Enza",
        "With the Statistics kit in R, a mixed model keeps every value, so Exp 4’s other values still count. Without it, the test uses the 4 experiments that have every group; Exp 4 still shows in the figure, and the methods say why it was left out.",
        "1 warning",
        "Exp 4 has no value for R1881 + Enza. With the Statistics kit in R the mixed model keeps its other values; without it, 4 experiments are tested, not 5. Type the value if it exists.",
        "Every other experiment has every group.",
        "Vehicle is taken as the group the others are compared with: it is the first column.",
        "Exp 4’s row. The mixed model that keeps every value of an experiment with a gap is worked out with nlme, from the Statistics kit in R and Python.",
        "1 warning: Exp 4 lacks a value. The mixed model keeps its other values when the Statistics kit is in R.",
    ] {
        has(&texts, want);
    }
    assert!(enabled(
        Drawn::new(data(f.clone()), grid.clone()),
        "measure-compare"
    ));
    // Change… says what runs in the suggested test's place, here and only here.
    let runs = "An experiment lacks a group: with the Statistics kit in R, a mixed model runs in the ANOVA’s place and keeps its other values; without it, only the experiments with every group are tested.";
    let (whole, whole_f, outcome) = answered();
    for (grid, f, gap) in [(grid, f, true), (whole, whole_f, false)] {
        let mut s = Drawn::new(data(f), grid);
        s.outcome = Some(outcome.clone());
        s.panel = Panel::Choose(ChooseDraft {
            compare: sandhill_proto::CompareWith::Control,
            compare_as: sandhill_proto::CompareAs::Differences,
            test: None,
            pairs: Vec::new(),
            correction: None,
            inside: None,
            xy: None,
            survival: None,
            counts: None,
        });
        assert_eq!(super::tests::texts(s).iter().any(|t| t == runs), gap);
    }
}

/// Change… names the test that Compare Groups runs where an experiment lacks
/// a group. The last result shows whether R has what the mixed model needs:
/// nlme, and for Dunnett's test after it sometimes mvtnorm.
#[test]
fn change_names_the_test_that_a_gap_brings() {
    use sandhill_proto::CompareWith::{self, Control, EveryPair};
    const MIXED: &str = "A mixed model with each experiment’s own level";
    const BLOCK: &str = "ANOVA with the experiment as a block";
    const PICKED: &str = "Every value with the experiment as a grouping (a mixed model)";
    let (_, _, whole) = answered();
    // The result before: what it compared, by which test, what R had for it,
    // and whether an experiment was left out.
    let last = |compare: CompareWith, friedman: bool, had: &[&str], left_out: bool| {
        let mut o = whole.clone();
        o.spec.compare = compare;
        o.spec.test = friedman.then_some(sandhill_proto::GroupTest::Friedman);
        for p in had {
            o.result.versions.insert((*p).into(), "3.1".into());
        }
        if left_out {
            o.left_out_blocks = vec![Default::default()];
        }
        Some(o)
    };
    let gap = PSA.replace("Exp 4\t3.1\t22.9\t10.0", "Exp 4\t3.1\t22.9\t");
    let two = "\tVehicle\tR1881\nExp 1\t5.2\t39.0\nExp 2\t2.3\t17.8\nExp 3\t3.3\t\n";
    let wells = super::made_up::LUCIFERASE;
    let well = wells.replace("Exp 2\t9.1\t97.2\t24.1", "Exp 2\t9.1\t\t24.1");
    let no_wells = well
        .replace("8.8\t84.1", "8.8\t")
        .replace("10.1\t111.5", "10.1\t");
    let (one, by_well) = (OneRowIs::Experiment, OneRowIs::Well);
    let dunnett = |first: &str| format!("{first}, then Dunnett’s test");
    let tukey = |first: &str| format!("{first}, then Tukey’s test");
    let unsure = format!("{MIXED} (without the Statistics kit in R, {BLOCK})");
    let model = || last(Control, false, &["nlme"], false);
    let left = || last(Control, false, &[], true);
    // Each: the suggested test, and whether the model is offered beside it.
    for (what, table, row, before, compare, suggested, offered) in [
        ("no gap", PSA, one, model(), Control, dunnett(BLOCK), true),
        (
            "the model ran",
            &gap,
            one,
            model(),
            Control,
            dunnett(MIXED),
            false,
        ),
        (
            "it ran, now every pair",
            &gap,
            one,
            model(),
            EveryPair,
            tukey(MIXED),
            false,
        ),
        (
            "it ran for every pair, now the control",
            &gap,
            one,
            last(EveryPair, false, &["nlme"], false),
            Control,
            dunnett(&unsure),
            true,
        ),
        (
            "R has all of it",
            &gap,
            one,
            last(EveryPair, false, &["nlme", "mvtnorm"], false),
            Control,
            dunnett(MIXED),
            false,
        ),
        ("no kit", &gap, one, left(), Control, dunnett(BLOCK), true),
        (
            "no mvtnorm at least, now every pair",
            &gap,
            one,
            left(),
            EveryPair,
            tukey(&unsure),
            true,
        ),
        (
            "no nlme",
            &gap,
            one,
            last(EveryPair, false, &[], true),
            Control,
            dunnett(BLOCK),
            true,
        ),
        (
            "ranks before, which tell nothing",
            &gap,
            one,
            last(Control, true, &[], true),
            Control,
            dunnett(&unsure),
            true,
        ),
        (
            "two groups",
            two,
            one,
            model(),
            Control,
            MIXED.into(),
            false,
        ),
        (
            "two groups, no kit",
            two,
            one,
            left(),
            Control,
            "The paired t-test".into(),
            true,
        ),
        (
            "a well less",
            &well,
            by_well,
            model(),
            Control,
            dunnett(BLOCK),
            false,
        ),
        (
            "an experiment without a group's wells",
            &no_wells,
            by_well,
            model(),
            Control,
            dunnett(MIXED),
            false,
        ),
    ] {
        let grid = grid_of(table);
        let mut s = Drawn::new(data(facts(&grid, Some((row, true)))), grid);
        s.outcome = before;
        s.panel = Panel::Choose(ChooseDraft {
            compare,
            compare_as: sandhill_proto::CompareAs::Differences,
            test: None,
            pairs: Vec::new(),
            correction: None,
            inside: None,
            xy: None,
            survival: None,
            counts: None,
        });
        let shown = texts(s);
        assert!(
            shown.contains(&suggested),
            "{what}: {suggested} in {shown:#?}"
        );
        // Without a gap it is among the tests that do not fit.
        assert_eq!(shown.iter().any(|t| t == PICKED), offered, "{what}");
        let says = |part: &str| shown.iter().any(|t| t.contains(part));
        let lacks = suggested.contains(MIXED) || what.contains("no ") && what != "no gap";
        assert_eq!(
            says("An experiment lacks a group"),
            lacks,
            "{what}: {shown:#?}"
        );
        // The words of the ANOVA and its block stand beside no model.
        assert_eq!(says("(ANOVA)"), suggested.starts_with(BLOCK), "{what}");
        assert_eq!(says("(the block)"), suggested.starts_with(BLOCK), "{what}");
    }

    // Several measures, each tested on its own.
    let change = |table: &str| {
        let (_, f) = cytokines(true);
        let rows = table
            .lines()
            .map(|l| l.split('\t').map(String::from).collect());
        let grid = super::session::grid_of_cells(&rows.collect::<Vec<_>>());
        let mut s = Drawn::new(read_in(f), grid);
        s.outcome = model();
        s.panel = Panel::Choose(ChooseDraft {
            compare: Control,
            compare_as: sandhill_proto::CompareAs::Ratios,
            test: None,
            pairs: Vec::new(),
            correction: None,
            inside: None,
            xy: None,
            survival: None,
            counts: None,
        });
        texts(s)
    };
    let table = super::made_up::CYTOKINES;
    let in_one = table.replace("4188.6\t781.2\t159.6", "4188.6\t\t159.6");
    has(&change(table), &dunnett(BLOCK));
    let shown = change(&in_one);
    has(
        &shown,
        "IL-6 and IL-1β: ANOVA with the experiment as a block, then Dunnett’s test; TNF: a mixed model with each experiment’s own level, then Dunnett’s test",
    );
    has(
        &shown,
        "TNF: an experiment lacks a group: a mixed model runs in the ANOVA’s place and keeps its other values.",
    );
    has(
        &change(&in_one.replace("4188.6\t\t159.6", "\t\t")),
        &dunnett(MIXED),
    );
}

#[test]
fn the_result_shows_the_spread_warning_by_the_groups_sizes() {
    let (grid, f, outcome) = answered();
    let mut s = Drawn::new(data(f), grid);
    s.outcome = Some(outcome);
    let texts = texts(s);
    for want in [
        "Compare groups",
        "Each group with Vehicle, inside each experiment. One row is one experiment, so a group is 5 values.",
        "Test",
        "ANOVA with the experiment as a block, then Dunnett’s test",
        "on the values as measured",
        "Change…",
        "PSA in the medium by group",
        "Options…",
        "Among the three groups: F(2, 8) = 54.6, p < 0.0001.",
        "Comparison",
        "Difference (ng/mL)",
        "95% interval",
        "p (Dunnett’s)",
        "R1881 with Vehicle",
        "+24.4",
        "17.9 to 30.9",
        "< 0.0001",
        "R1881 + Enza with Vehicle",
        "+5.82",
        "−0.69 to 12.3",
        "0.08",
        "1 warning",
        "The groups do not vary alike: R1881’s values spread 7.1 times wider than Vehicle’s (SD 8.1 against 1.1 ng/mL). Three groups of 5 that truly vary alike spread more than 3.9 times apart only 1 time in 20, and this test assumes one spread for all. Values that differ by multiplying do this: as ratios the three spreads are alike (0.46, 0.43 and 0.40 doublings).",
        "Compare Ratios",
        "5 experiments, every group in each: the test compares the groups inside each experiment, so a high day and a low day do not count as noise.",
        "2 comparisons, both with Vehicle. Dunnett’s test keeps the chance of any false alarm at 5% across the two.",
        "5 values in a group are too few for a test of their shape to tell anything; the dots show no value far from the rest.",
        "No value left out.",
        "What to look at",
        "the grey lines. Each joins one experiment: R1881 + Enza is above Vehicle in all five, yet p is 0.08. When every experiment agrees and the test does not, look at the warning above.",
        "2 comparisons with Vehicle. 1 warning: the groups do not vary alike.",
        "Script and Methods…",
    ] {
        has(&texts, want);
    }
}

/// The tooltip `said` comes up with the pointer on `at`.
fn under_the_pointer(app: &mut nsh_testing::Headless, at: &str, said: &str) {
    let said = format!("text:{said}");
    assert_eq!(
        app.screen().count(&said),
        Ok(0),
        "{said} before the pointer"
    );
    app.hover(at).unwrap();
    app.wait_for_within(&said, Duration::from_secs(5))
        .unwrap_or_else(|e| panic!("{at}: {e}"));
}

/// What R can't work out stands over the numbers: what happened, what was
/// not calculated and what one can do, R's own words under the pointer;
/// and Change… opens on what was asked (Juanjose, 2026-12-27). The words
/// are `stats.R`'s own (`what_r_cannot_work_out_is_said_…` has them all).
#[test]
fn what_r_cannot_work_out_is_said_over_the_numbers() {
    let (grid, f, outcome) = answered();
    let why = "The mixed model could not be fitted to these values. R found no answer for how much the experiments differ from each other. No p-value or interval was calculated, and no other test was used instead. Type the missing value if it exists, or leave out the rest of Exp 2: the experiments that have every group are then compared without this model.";
    let own = "nlminb problem, convergence error code = 1 message = singular convergence (7)";
    let failed = super::Failed {
        said: why.into(),
        r_words: own.into(),
        asked: Some(Box::new(outcome.spec.clone())),
    };
    let mut s = Drawn::new(data(f.clone()), grid.clone());
    s.failed = Some(failed.clone());
    look_at(s, |app| {
        for (want, times) in [
            // The box, and the footer's one line.
            ("The mixed model could not be fitted to these values", 1),
            ("The mixed model could not be fitted to these values.", 1),
            (why.split_once(". ").unwrap().1, 1),
            // The numbers under it, to mend.
            ("Exp 4", 1),
            ("Compare Groups", 1),
        ] {
            let texts = app.screen().texts();
            let found = texts.iter().filter(|t| **t == want).count();
            assert!(found >= times, "{want:?} {found} times in {texts:#?}");
        }
        under_the_pointer(app, "id:measure-no-answer", &format!("R says: {own}"));
        app.press("id:measure-change").unwrap();
        app.wait_for_within("text:Use This Test", Duration::from_secs(5))
            .unwrap();
        assert_eq!(app.screen().count("id:measure-no-answer"), Ok(0));
    });
    // Any other reason has no box and no Change….
    let mut s = Drawn::new(data(f.clone()), grid.clone());
    s.failed = Some("R stopped.".to_string().into());
    look_at(s, |app| {
        assert_eq!(app.screen().count("id:measure-no-answer"), Ok(0));
        assert_eq!(app.screen().count("id:measure-change"), Ok(0));
        has(
            &app.screen()
                .texts()
                .into_iter()
                .map(str::to_string)
                .collect::<Vec<_>>(),
            "R stopped.",
        );
    });
}

/// A result that lacks a curve or a hazard ratio: its check has R's own
/// words under the pointer, and the footer says what is missing.
#[test]
fn a_result_without_a_curve_or_a_ratio_has_rs_words_under_the_pointer() {
    use super::made_up::{DOCETAXEL, REMISSION, docetaxel_reply, remission_reply};
    for (table, mut reply, kind, said, own, footer) in [
        (
            DOCETAXEL,
            docetaxel_reply(),
            "fit",
            "PC-3 has no curve: “Dose and response, four numbers” could not be fitted to its values.",
            "PC-3, Exp 1: singular gradient matrix at initial parameter estimates",
            "a curve that could not be fitted",
        ),
        (
            REMISSION,
            remission_reply(),
            "hazard",
            "A and B have no hazard ratio: no one in B relapsed, and Cox's model needs relapses in both.",
            "Loglik converged before variable 1; coefficient may be infinite.",
            "no hazard ratio",
        ),
    ] {
        let (grid, f) = super::made_up::answered(table, "table-1");
        if kind == "hazard" {
            for pair in reply.facts["survival"]["pairs"].as_array_mut().unwrap() {
                pair["hazard_ratio"] = serde_json::Value::Null;
            }
        }
        reply.facts["checks"] = serde_json::json!([{"kind": kind, "level": "warn", "text": said}]);
        reply.facts["r_words"] = serde_json::json!(own);
        look_at(resulting(f, grid, &reply), |app| {
            let texts = app.screen().texts();
            assert!(
                texts
                    .iter()
                    .any(|t| t.ends_with(&format!("1 warning: {footer}."))),
                "{footer}: {texts:#?}"
            );
            let (ratio, none) = (
                "the hazard ratio from Cox’s model",
                "without a hazard ratio",
            );
            assert!(!texts.contains(&ratio), "{texts:#?}");
            assert_eq!(texts.contains(&none), kind == "hazard");
            let said = super::words::typographic(said);
            under_the_pointer(app, &format!("text:{said}"), &format!("R says: {own}"));
        });
    }
}

#[test]
fn typing_a_number_dims_the_result_and_says_it_follows() {
    let (mut grid, f, outcome) = answered();
    grid.go(Pos::new(4, 2));
    let mut s = Drawn::new(data(f), grid);
    s.outcome = Some(outcome);
    s.typed = "23.4".into();
    s.keyboard = true;
    let texts = texts(s);
    for want in [
        "Exp 4’s R1881 is being changed: the result is worked out again half a second after you stop typing.",
        "Changing a number: the result follows when you stop typing.",
        "Type to replace what is in a cell.",
        "Return",
        "keeps it and goes down,",
        "⌘Z",
        "undoes a change, a whole paste at once.",
    ] {
        has(&texts, want);
    }
}

#[test]
fn change_offers_the_tests_that_fit_and_says_why_others_do_not() {
    let (grid, f, outcome) = answered();
    let mut s = Drawn::new(data(f), grid);
    s.panel = Panel::Choose(ChooseDraft {
        compare: outcome.spec.compare,
        compare_as: sandhill_proto::CompareAs::Ratios,
        test: None,
        pairs: Vec::new(),
        correction: None,
        inside: None,
        xy: None,
        survival: None,
        counts: None,
    });
    s.outcome = Some(outcome);
    let texts = texts(s);
    for want in [
        "Compare groups: the test",
        "Sandhill picks the test from what the table is. Change an answer and the suggestion follows; the other tests that fit are under it, each with when to use it.",
        "Compare",
        "Each group with Vehicle",
        "Every pair",
        "Chosen pairs…",
        "Differences, as measured",
        "Ratios",
        "Ratios: “how many times higher”. For amounts, concentrations and intensities.",
        "ANOVA with the experiment as a block, then Dunnett’s test",
        "Suggested",
        "Three groups, so one test of all three first (ANOVA), not two t-tests.",
        "One row is one experiment, so each group is compared inside its experiment (the block).",
        "Each group with Vehicle: Dunnett’s test, made for comparing with one control. Its p is worked out exactly: the same on every run.",
        "As ratios: the values are compared as doublings (log2), and the answer is said as “times Vehicle”.",
        "Other tests that fit this table",
        "Friedman’s test, then each group with Vehicle by the ranks inside each experiment",
        "Uses only the order of the values inside each experiment. For values with a few far from the rest. It sees less: with 5 experiments the smallest p it can give a comparison is 0.003.",
        "One-way ANOVA, then Dunnett’s test, without the experiments",
        "Treats the 15 values as 15 separate samples. A high day and a low day then count as noise, and real differences are harder to see.",
        "Tests that do not fit, and why",
        "Welch’s t-test, the paired t-test, Mann–Whitney",
        "For two groups; this table has three.",
        "Tukey’s test (Tukey–Kramer when the groups differ in size)",
        "For every pair with every other; you asked for each group with Vehicle. Pick Every pair above to use it.",
        "Every value with the experiment as a grouping (a mixed model)",
        "For when an experiment lacks a group; here every experiment has every group, so it would give the same answer as the suggested test.",
        "How Sandhill chose",
        "From four facts in What we know: how many groups (3), what one row is (one experiment), which group the others are compared with (Vehicle), and whether differences or ratios are asked for.",
        "What they need",
        "Every test here is R’s own or Sandhill’s, run in this session’s R, but for two that need the Statistics kit: the mixed model uses its nlme, and Dunnett’s test its mvtnorm where a value is missing.",
        "Nothing changes until you choose.",
        "Cancel",
        "Use This Test",
    ] {
        has(&texts, want);
    }
}

#[test]
fn chosen_pairs_are_ticked_and_adjusted_with_holms_unless_changed() {
    let (grid, f, outcome) = answered();
    let mut s = Drawn::new(data(f), grid);
    s.outcome = Some(outcome);
    look_at(s, |app| {
        let chose = |what: &str| {
            format!(
                "text:From four facts in What we know: how many groups (3), what one row is (one experiment), {what}, and whether differences or ratios are asked for."
            )
        };
        app.press("id:measure-change-test").unwrap();
        for (pressed, what) in [
            (None, "which group the others are compared with (Vehicle)"),
            (Some("text:Every pair"), "what is compared (every pair)"),
            (
                Some("id:measure-chosen-pairs"),
                "what is compared (the pairs you choose)",
            ),
        ] {
            if let Some(pressed) = pressed {
                app.press(pressed).unwrap();
            }
            app.wait_for_within(&chose(what), Duration::from_secs(5))
                .unwrap();
        }
        app.wait_for_within("text:Tick at least one pair.", Duration::from_secs(5))
            .unwrap();
        for want in [
            "R1881 with Vehicle",
            "R1881 + Enza with Vehicle",
            "R1881 + Enza with R1881",
        ] {
            app.wait_for_within(&format!("text:{want}"), Duration::from_secs(5))
                .unwrap();
        }
        app.press("text:R1881 with Vehicle").unwrap();
        app.press("text:R1881 + Enza with R1881").unwrap();
        app.wait_for_within(
            "text:ANOVA with the experiment as a block, then the chosen pairs with Holm’s adjustment",
            Duration::from_secs(5),
        )
        .unwrap();
        app.press("text:ANOVA with the experiment as a block, then the chosen pairs with Šidák’s adjustment")
            .unwrap();
        app.press("id:measure-use-test").unwrap();
    });
    let calls = calls();
    assert_eq!(
        calls.last().map(String::as_str),
        Some("use Pairs None"),
        "{calls:?}"
    );
    let used = USED
        .lock()
        .unwrap()
        .clone()
        .expect("Use This Test used the draft");
    assert_eq!(
        used.pairs,
        vec![
            ["Vehicle".to_string(), "R1881".to_string()],
            ["R1881".to_string(), "R1881 + Enza".to_string()]
        ]
    );
    assert_eq!(used.correction.as_deref(), Some("sidak"));

    // Its group has another name since, and no new result yet: the pair is
    // ticked under that name.
    let (mut grid, mut f, mut outcome) = answered();
    let pair = |b: &str| vec![["Vehicle".to_string(), b.to_string()]];
    f.compare = sandhill_proto::CompareWith::Pairs;
    f.pairs = pair("R1881");
    outcome.spec.compare = f.compare;
    outcome.spec.pairs = f.pairs.clone();
    let mut followed = super::named::Followed::new(grid.clone());
    followed.follow(&mut f, &grid);
    grid.set(Pos::new(0, 2), "R1881 10 nM");
    followed.follow(&mut f, &grid);
    let mut s = Drawn::new(data(f), grid);
    s.outcome = Some(outcome);
    s.behind = true;
    look_at(s, |app| {
        app.press("id:measure-change-test").unwrap();
        app.wait_for_within("text:R1881 10 nM with Vehicle", Duration::from_secs(5))
            .unwrap();
        app.press("id:measure-use-test").unwrap();
    });
    let used = USED.lock().unwrap().clone().expect("the draft");
    assert_eq!(used.pairs, pair("R1881 10 nM"));
}

#[test]
fn a_narrow_page_puts_the_comparisons_under_the_figure_before_the_grid() {
    // Q1126: with room, the grid beside the figure and the comparisons
    // under both; without, the comparisons first, then the grid.
    for (middle, comparisons_first) in [(1000.0, false), (700.0, true)] {
        let (grid, f, outcome) = answered();
        let mut d = data(f);
        d.middle = middle;
        let mut s = Drawn::new(d, grid);
        s.outcome = Some(outcome);
        let texts = texts(s);
        let at = |want: &str| {
            texts
                .iter()
                .position(|t| t.starts_with(want))
                .unwrap_or_else(|| panic!("no {want:?} in {texts:?}"))
        };
        assert_eq!(
            at("Among the three groups") < at("typed in Sandhill"),
            comparisons_first,
            "{middle} points: {texts:?}"
        );
    }
}

#[test]
fn a_typed_tables_name_is_changed_in_the_grids_bar() {
    let (grid, f, outcome) = answered();
    let mut s = Drawn::new(data(f), grid);
    s.outcome = Some(outcome);
    look_at(s, |app| {
        app.press("id:measure-table-name").unwrap();
        app.wait_for_within("id:measure-rename-field", Duration::from_secs(5))
            .unwrap();
        app.press_key("mod+a").unwrap();
        app.type_text("id:measure-rename-field", "PSA ELISA 2026")
            .unwrap();
        app.press_key("enter").unwrap();
    });
    let calls = calls();
    assert!(
        calls.contains(&"rename PSA ELISA 2026".to_string()),
        "{calls:?}"
    );
}

#[test]
fn a_files_cells_become_the_grid_as_a_whole_paste_does() {
    let rows = |r: &[&[&str]]| -> Vec<Vec<String>> {
        r.iter()
            .map(|r| r.iter().map(|c| c.to_string()).collect())
            .collect()
    };
    // Names over the columns and before the rows, one cell not a number.
    let g = super::session::grid_of_cells(&rows(&[
        &["", "Vehicle", "R1881"],
        &["Exp 1", "5.2", "39.0"],
        &["Exp 2", "n.d.", "17.8"],
    ]));
    assert_eq!(g.groups, ["Vehicle", "R1881"]);
    assert_eq!(g.names, ["Exp 1", "Exp 2"]);
    assert_eq!(g.marks().len(), 1);
    assert!(!g.pasted);
    // No names before the rows: the first column is a group.
    let g = super::session::grid_of_cells(&rows(&[
        &["Vehicle", "R1881"],
        &["5.2", "39"],
        &["2.3", "17.8"],
    ]));
    assert_eq!(g.groups, ["Vehicle", "R1881"]);
    assert!(g.names.iter().all(String::is_empty));
}

#[test]
fn a_table_read_from_its_file_is_shown_read_only_with_edit_a_copy() {
    let (grid, mut f, outcome) = answered();
    f.typed = false;
    let mut d = data(f);
    d.editable = false;
    let mut s = Drawn::new(d, grid);
    s.outcome = Some(outcome);
    let texts = texts(s);
    has(&texts, "read from its file");
    has(&texts, "Edit a Copy");
    assert!(
        !texts.iter().any(|t| t == "Paste" || t == "Import…"),
        "{texts:?}"
    );
}

#[test]
fn options_offer_the_figures_choices() {
    let (grid, f, outcome) = answered();
    let mut s = Drawn::new(data(f), grid);
    let options = outcome.spec.options.clone();
    s.options = Some(OptionsDraft::new(options));
    s.outcome = Some(outcome);
    let texts = texts(s);
    for want in [
        "Graph options",
        "· PSA in the medium by group",
        "Colours",
        "For every figure in this project",
        "Sandhill’s",
        "Vehicle",
        "Kind",
        "Dots",
        "Bars",
        "Box",
        "Violin",
        "Join each experiment’s dots",
        "Dot size",
        "Medium",
        "Middle and spread",
        "Line at",
        "The mean",
        "Bar shows",
        "95% interval of the mean",
        "Marks over the groups",
        "p-values",
        "Stars",
        "None",
        "Leave out those above 0.05",
        "Axis",
        "Scale",
        "Doubling",
        "Tenfold",
        "Even",
        "From, to",
        "Groups",
        "Order",
        "As in the table",
        "Names",
        "Text",
        "points",
        "Caption",
        "What the dots, line and bar are",
        "The table and the test are not touched.",
        "Reset to Sandhill’s",
        "Preview",
        "Cancel",
        "Keep",
    ] {
        has(&texts, want);
    }
}

#[test]
fn script_and_methods_give_the_paragraph_and_the_script() {
    let (grid, f, outcome) = answered();
    let mut s = Drawn::new(data(f), grid);
    s.panel = Panel::Methods;
    s.outcome = Some(outcome);
    let texts = texts(s);
    for want in [
        "Script and methods · Compare groups",
        "Methods",
        "PSA in the medium was measured in 5 independent experiments, each with every group. Values were compared as measured. Groups were compared with Vehicle by ANOVA with the experiment as a block, then Dunnett’s test (two-sided; its p-values and intervals worked out exactly, by numerical integration). Figures show every value, the mean and its 95% confidence interval. No value was left out. R 4.6.2; ggplot2 4.0.5; Sandhill 0.1.0.",
        "Written by Sandhill from what ran, never by an AI. It also goes to methods.txt on Export….",
        "Script",
        "scripts/psa-elisa-compare.R",
        "Copy",
        "Save to Project",
        "scripts/sandhill-stats.R is a copy of the code Sandhill ran, saved beside it, so the two cannot drift.",
        "What it needs",
        "R 4.6 or later. The tests use R alone; the figure needs ggplot2. It runs outside Sandhill and gives the same comparisons.tsv.",
        "References",
        "R Core Team (2026), R: A Language and Environment for Statistical Computing. Dunnett CW (1955), A multiple comparison procedure for comparing several treatments with a control, Journal of the American Statistical Association 50:1096–1121. Wickham H (2016), ggplot2.",
        "Nothing here changes the result.",
        "Done",
    ] {
        has(&texts, want);
    }
    let script = texts
        .iter()
        .find(|t| t.contains("compare_groups("))
        .expect("the script shows");
    assert!(
        script.contains("table = \"tables/psa-elisa.tsv\""),
        "{script}"
    );
    assert!(script.contains("one_row_is = \"experiment\""), "{script}");
}

// ---- Typed into ----------------------------------------------------------------

/// The grid and the box's text now, and the changes heard.
fn now() -> (Grid, String, usize) {
    NOW.lock().unwrap().clone().expect("the grid is drawn")
}

#[test]
fn typing_return_tab_paste_and_undo_in_the_grid() {
    let grid = Grid::new(3, 5);
    let mut s = Drawn::new(data(MeasureFacts::new(Vec::new(), true, true)), grid);
    s.focus = true;
    look_at(s, |app| {
        // The box waits in the first cell: typing goes straight in.
        app.type_text("id:measure-cell-box", "5.2").unwrap();
        assert_eq!(now().1, "5.2");
        app.press_key("enter").unwrap();
        let (g, typed, changes) = now();
        assert_eq!(g.text(Pos::new(1, 1)), "5.2");
        assert_eq!(g.active, Pos::new(2, 1), "Return keeps it and goes down");
        assert!(typed.is_empty());
        assert_eq!(changes, 1);
        // The page is Your numbers now; the box went down with the cell.
        app.wait_for_within("text:Your numbers", Duration::from_secs(5))
            .unwrap();
        app.type_text("id:measure-cell-box", "2.3").unwrap();
        app.press_key("tab").unwrap();
        let (g, _, _) = now();
        assert_eq!(g.text(Pos::new(2, 1)), "2.3");
        assert_eq!(g.active, Pos::new(2, 2), "Tab keeps it and goes right");
        // Escape puts back what was there.
        app.type_text("id:measure-cell-box", "9").unwrap();
        app.press_key("escape").unwrap();
        let (g, typed, _) = now();
        assert!(typed.is_empty());
        assert_eq!(g.text(Pos::new(2, 2)), "");
        // What is typed next begins anew.
        app.press_key("4").unwrap();
        assert_eq!(now().1, "4", "typed after Escape");
        app.press_key("escape").unwrap();
        // The arrows move.
        app.press_key("up").unwrap();
        assert_eq!(now().0.active, Pos::new(1, 2));
        app.press_key("left").unwrap();
        assert_eq!(now().0.active, Pos::new(1, 1));
        // ⌘Z undoes the last change.
        app.press_key("mod+z").unwrap();
        let (g, _, _) = now();
        assert_eq!(g.text(Pos::new(2, 1)), "");
        assert_eq!(g.text(Pos::new(1, 1)), "5.2");
    });
}

#[test]
fn a_paste_spreads_from_the_picked_cell_and_undoes_at_once() {
    let grid = Grid::new(3, 5);
    let mut s = Drawn::new(data(MeasureFacts::new(Vec::new(), true, true)), grid);
    s.focus = true;
    look_at(s, |app| {
        app.type_text("id:measure-cell-box", "").unwrap();
        app.set_clipboard(Some(PSA.to_string()));
        app.press_key("mod+v").unwrap();
        app.wait_for_within("text:R1881 + Enza", Duration::from_secs(5))
            .unwrap();
        let (g, _, changes) = now();
        assert_eq!(g.groups, ["Vehicle", "R1881", "R1881 + Enza"]);
        assert_eq!(g.text(Pos::new(4, 2)), "22.9");
        assert_eq!(g.numbers(), 15);
        assert_eq!(changes, 1, "a whole paste is one change");
        app.press_key("mod+z").unwrap();
        let (g, _, _) = now();
        assert!(g.no_values(), "one undo takes the whole paste");
        assert_eq!(g.groups, ["Group 1", "Group 2", "Group 3"]);
    });
}

#[test]
fn a_table_pasted_into_two_things_varied_brings_its_names() {
    let mut facts = MeasureFacts::new(Vec::new(), true, true);
    facts.two_way = Some(Default::default());
    let mut s = Drawn::new(data(facts), layouts::start(layouts::Layout::TwoWay));
    s.focus = true;
    look_at(s, |app| {
        app.type_text("id:measure-cell-box", "").unwrap();
        app.set_clipboard(Some(super::made_up::DOCETAXEL.to_string()));
        app.press_key("mod+v").unwrap();
        app.wait_for_within("text:Docetaxel (nM)", Duration::from_secs(5))
            .unwrap();
        let (g, _, changes) = now();
        assert_eq!(super::two_way::groups(&g), ["PC-3", "DU145"]);
        assert_eq!((g.rows(), g.cols(), changes), (9, 6, 1));
    });
}

fn calls() -> Vec<String> {
    CALLS.lock().unwrap().clone()
}

#[test]
fn leave_out_asks_a_reason_for_the_cell_picked() {
    let mut grid = grid_of(&PSA.replace("Exp 3\t3.3\t30.3\t9.0", "Exp 3\t3.3\t30.3\tn.d."));
    grid.go(Pos::new(3, 3));
    let f = facts(&grid, Some((OneRowIs::Experiment, true)));
    look_at(Drawn::new(data(f), grid), |app| {
        app.press("id:measure-leave-ask").unwrap();
        app.wait_for_within(
            "text:Leave out Exp 3, R1881 + Enza?",
            Duration::from_secs(5),
        )
        .unwrap();
        assert!(
            !app.screen().enabled("id:measure-leave-out").unwrap(),
            "a reason first"
        );
        app.type_text("id:measure-leave-reason", "below what the kit measures")
            .unwrap();
        app.press("id:measure-leave-out").unwrap();
        assert_eq!(calls(), ["leave out 3,3: below what the kit measures"]);
    });
}

#[test]
fn the_answers_and_compare_groups_reach_the_session() {
    // What one row is: That Is Right confirms the guess.
    let grid = grid_of(PSA);
    let f = facts(&grid, None);
    look_at(Drawn::new(data(f), grid), |app| {
        app.press("id:measure-that-is-right").unwrap();
        app.press("id:measure-one-row-repeat").unwrap();
        assert_eq!(calls(), ["one row Experiment", "one row Repeat"]);
    });
    // A gap waits for nothing: Compare Groups runs the complete experiments.
    let grid = grid_of(&PSA.replace("Exp 4\t3.1\t22.9\t10.0", "Exp 4\t3.1\t22.9\t"));
    let f = facts(&grid, Some((OneRowIs::Experiment, true)));
    look_at(Drawn::new(data(f), grid), |app| {
        app.press("id:measure-compare").unwrap();
        assert_eq!(calls(), ["compare"]);
    });
    // Change…: Every pair, then Use This Test.
    let (grid, f, outcome) = answered();
    let mut s = Drawn::new(data(f), grid);
    s.outcome = Some(outcome);
    look_at(s, |app| {
        app.press("id:measure-change").unwrap();
        app.wait_for_within("text:Compare groups: the test", Duration::from_secs(5))
            .unwrap();
        app.press("text:Every pair").unwrap();
        app.wait_for_within(
            "text:ANOVA with the experiment as a block, then Tukey’s test",
            Duration::from_secs(5),
        )
        .unwrap();
        app.press("id:measure-fit-0").unwrap();
        app.press("id:measure-use-test").unwrap();
        assert_eq!(calls(), ["use EveryPair Some(Friedman)"]);
    });
}

#[test]
fn options_draw_only_on_preview_and_keep_what_was_typed() {
    let (grid, f, outcome) = answered();
    let mut s = Drawn::new(data(f), grid);
    s.outcome = Some(outcome);
    look_at(s, |app| {
        app.press("id:measure-options").unwrap();
        app.wait_for_within("id:measure-graph-options-dialog", Duration::from_secs(5))
            .unwrap();
        app.wait_for_within("text:· PSA in the medium by group", Duration::from_secs(5))
            .unwrap();
        // A choice and typing draw nothing (Q1378): the field keeps the
        // keyboard, every key reaching it.
        app.press("text:Bars").unwrap();
        let field = "id:measure-axis-name";
        let node = app.screen().id(field).unwrap();
        app.type_text(field, "PSA (ng").unwrap();
        std::thread::sleep(Duration::from_millis(700));
        app.press_keys(&["/", "m", "shift+l", "shift+0"]).unwrap();
        std::thread::sleep(Duration::from_millis(700));
        assert_eq!(app.screen().input_text(field).unwrap(), Some("PSA (ng/mL)"));
        assert_eq!(app.screen().id(field).unwrap(), node, "the field was kept");
        assert!(
            !calls().iter().any(|c| c.starts_with("redraw")),
            "{:?}",
            calls()
        );
        app.wait_for_within(
            &format!("text:{}", crate::quick::view::options_dialog::CHANGED),
            Duration::from_secs(5),
        )
        .unwrap();
        // Preview draws once, with both; Keep keeps them.
        app.press("id:measure-options-preview").unwrap();
        app.press("id:measure-options-keep").unwrap();
        assert_eq!(
            calls(),
            [
                "redraw bars Some(\"PSA (ng/mL)\")",
                "keep bars Some(\"PSA (ng/mL)\")"
            ]
        );
        app.wait_for_gone("id:measure-graph-options-dialog", Duration::from_secs(5))
            .unwrap();
    });
}

#[test]
fn the_page_stays_where_it_was_through_options_and_explore_making_it_again() {
    let (grid, f, outcome) = answered();
    let mut s = Drawn::new(data(f), grid);
    s.outcome = Some(outcome);
    let mut d = s.d.clone();
    d.file = "tables/psa-scrolled.tsv".into();
    s.d = d;
    look_at(s, |app| {
        let wait = Duration::from_secs(5);
        // A laptop's window: the page taller than it.
        app.set_viewport(nsh_core::geometry::size(px(1500.), px(520.)))
            .unwrap();
        std::thread::sleep(Duration::from_millis(300));
        app.scroll("id:measure-page", px(120.0))
            .unwrap_or_else(|e| panic!("the page scrolls: {e}"));
        std::thread::sleep(Duration::from_millis(200));
        let top = |app: &nsh_testing::Headless| {
            app.screen()
                .layout("id:measure-options")
                .unwrap()
                .unwrap()
                .bounds
                .origin
                .y
                .0
        };
        let before = top(app);
        // Options…, a choice, Keep: the dialog closes over the page as it
        // was; then the page made again, as after the run Keep starts.
        app.press("id:measure-options").unwrap();
        app.wait_for_within("id:measure-graph-options-dialog", wait)
            .unwrap();
        app.press("text:Bars").unwrap();
        assert!((top(app) - before).abs() < 1.0, "the page stays under it");
        app.press("id:measure-options-keep").unwrap();
        app.wait_for_gone("id:measure-graph-options-dialog", wait)
            .unwrap();
        app.press("id:remake-page").unwrap();
        app.wait_until("the page back where it was", wait, |screen| {
            screen
                .layout("id:measure-options")
                .ok()
                .flatten()
                .is_some_and(|l| (l.bounds.origin.y.0 - before).abs() < 1.0)
        })
        .unwrap_or_else(|e| panic!("{e}: {} for {before}", top(app)));
    });
}

#[test]
fn options_cancel_draws_the_figure_as_it_was_only_after_a_preview() {
    let (grid, f, outcome) = answered();
    let before = outcome.spec.options.kind.clone();
    let mut s = Drawn::new(data(f), grid);
    s.outcome = Some(outcome);
    look_at(s, |app| {
        // Nothing drawn: Cancel closes, and nothing is drawn again.
        app.press("id:measure-options").unwrap();
        app.press("text:Bars").unwrap();
        app.press("id:measure-options-cancel").unwrap();
        app.wait_for_gone("id:measure-graph-options-dialog", Duration::from_secs(5))
            .unwrap();
        assert!(calls().is_empty(), "{:?}", calls());
        // Previewed: Cancel draws the figure again as it was.
        app.press("id:measure-options").unwrap();
        app.press("text:Bars").unwrap();
        app.press("id:measure-options-preview").unwrap();
        app.press("id:measure-options-cancel").unwrap();
        assert_eq!(
            calls(),
            ["redraw bars None".to_string(), format!("cancel {before}")]
        );
    });
}

#[test]
fn a_rank_tests_figure_shows_the_median_and_the_quartiles() {
    let (grid, f, mut outcome) = answered();
    outcome.spec.test = Some(sandhill_proto::GroupTest::Friedman);
    let mut s = Drawn::new(data(f), grid);
    let options = outcome.spec.options.clone();
    s.options = Some(OptionsDraft::new(options));
    s.outcome = Some(outcome);
    let texts = texts(s);
    has(&texts, "The median");
    has(&texts, "The quartiles");
    assert!(
        !texts.iter().any(|t| t == "95% interval of the mean"),
        "{texts:?}"
    );
}

#[test]
fn typed_names_ends_and_the_marks_box_reach_the_kept_options() {
    let (grid, f, outcome) = answered();
    let mut s = Drawn::new(data(f), grid);
    s.outcome = Some(outcome);
    *KEPT.lock().unwrap() = None;
    look_at(s, |app| {
        app.press("id:measure-options").unwrap();
        app.wait_for_within("text:Names", Duration::from_secs(5))
            .unwrap();
        app.type_text("id:measure-name-1", "Androgen").unwrap();
        app.type_text("id:measure-axis-from", "0").unwrap();
        // While the text isn't a number, the last number stays.
        app.type_text("id:measure-axis-to", "40x").unwrap();
        app.press("text:Leave out those above 0.05").unwrap();
        app.press("id:measure-options-keep").unwrap();
    });
    let kept = KEPT.lock().unwrap().clone().expect("Keep kept the options");
    assert_eq!(
        kept.names.get("R1881").map(String::as_str),
        Some("Androgen")
    );
    assert_eq!(kept.names.len(), 1);
    assert_eq!(kept.axis_from, Some(0.0));
    assert_eq!(kept.axis_to, Some(40.0));
    assert!(kept.significant_only);
}

/// What the figure's typed ends cut off stands under them, and why its text is
/// smaller under its size, each while the option is as the figure was drawn
/// with: not beside a number that no figure has been drawn with.
#[test]
fn options_say_what_the_figure_cuts_off_and_how_small_its_text_is() {
    let below = "4 dots are below 3: the figure cuts them off.";
    let above = "2 p-values are above 40: the figure cuts them off.";
    let size = "28 points would leave the figure too little room: its words are drawn at 18.6.";
    let rows = "One row would be too narrow for its p-values: its measures are in two rows, and it is 140 mm tall.";
    let no_place = "This axis has no place for 0 or less: 1 value and 1 bar are not drawn.";
    let (grid, mut f, mut outcome) = answered();
    for o in [&mut f.options, &mut outcome.spec.options] {
        (o.axis_from, o.axis_to, o.text_size) = (Some(3.0), Some(40.0), 28.0);
    }
    outcome.result.drawn = Some(sandhill_proto::FigureAsDrawn {
        size: size.into(),
        rows: rows.into(),
        no_place: no_place.into(),
        below: below.into(),
        above: above.into(),
    });
    let no_place = "This axis has no place for 0 or less: 1 value and 1 bar are not drawn. Even draws them all.";
    let mut s = Drawn::new(data(f.clone()), grid.clone());
    s.outcome = Some(outcome.clone());
    look_at(s, |app| {
        app.press("id:measure-options").unwrap();
        app.wait_for_within("text:Names", Duration::from_secs(5))
            .unwrap();
        // Each key goes on after what the field holds: 40, 400, 40.
        for (field, key, said) in [
            (
                "id:measure-axis-to",
                "",
                vec![no_place, below, above, size, rows],
            ),
            ("id:measure-axis-to", "0", vec![no_place, size, rows]),
            (
                "id:measure-axis-to",
                "backspace",
                vec![no_place, below, above, size, rows],
            ),
            ("id:measure-text-size", ".5", vec![no_place, below, above]),
            ("id:measure-axis-from", "0", vec![no_place]),
            ("text:Tenfold", "press", vec![]),
        ] {
            match key {
                "" => {}
                "press" => app.press(field).unwrap(),
                "backspace" => app.press_key(key).unwrap(),
                _ => app.type_text(field, key).unwrap(),
            }
            let texts = app.screen().texts();
            for note in [no_place, below, above, size, rows] {
                let there = texts.iter().any(|t| t == &note);
                assert_eq!(there, said.contains(&note), "{key} in {field}: {note}");
            }
        }
    });
    // All as asked: nothing is said.
    outcome.result.drawn = None;
    let mut s = Drawn::new(data(f), grid);
    s.outcome = Some(outcome);
    look_at(s, |app| {
        app.press("id:measure-options").unwrap();
        app.wait_for_within("text:Names", Duration::from_secs(5))
            .unwrap();
        let texts = app.screen().texts();
        let said = |t: &&&str| t.contains(" the figure ") && t.ends_with('.');
        assert_eq!(texts.iter().filter(said).count(), 0, "{texts:?}");
    });
}

/// A number typed for the axis's ends that the figure is drawn without is said
/// under them as it is typed, before any Preview: 0 or less on an axis in
/// steps, and what would cut columns off their foot.
#[test]
fn options_say_which_typed_end_is_not_used() {
    let (grid, f, outcome) = answered();
    let mut s = Drawn::new(data(f), grid);
    s.outcome = Some(outcome);
    look_at(s, |app| {
        app.press("id:measure-options").unwrap();
        app.wait_for_within("text:Names", Duration::from_secs(5))
            .unwrap();
        for (at, typed, said) in [
            ("text:Even", "", None),
            ("id:measure-axis-from", "4", None),
            ("text:Bars", "", Some("Columns start at 0: 4 is not used.")),
            ("text:Doubling", "", None),
            (
                "id:measure-axis-to",
                "-5",
                Some("This axis has no 0 or less: −5 is not used."),
            ),
            // From −5 to 4, whichever field holds which: 0 is between them.
            ("text:Even", "", None),
        ] {
            if typed.is_empty() {
                app.press(at).unwrap();
            } else {
                app.type_text(at, typed).unwrap();
            }
            let texts = app.screen().texts();
            let notes: Vec<_> = (texts.iter())
                .copied()
                .filter(|t| t.ends_with(" not used."))
                .collect();
            assert_eq!(notes, Vec::from_iter(said), "{typed} at {at}");
        }
    });
}

/// The squares before the names take the colours that are picked, as the ones
/// over them and the figure do; a name being typed stays as it is.
#[test]
fn the_squares_before_the_names_follow_the_colours() {
    let two_way = viable();
    let (grid, f, outcome) = answered();
    let mut one = Drawn::new(data(f), grid);
    one.outcome = Some(outcome);
    for (table, s) in [("groups", one), ("two things varied", two_way)] {
        look_at(s, |app| {
            let wait = Duration::from_secs(5);
            app.press("id:measure-options").unwrap();
            app.wait_for_within("text:Names", wait).unwrap();
            let colours = |app: &nsh_testing::Headless, which: &str| -> Vec<_> {
                (0..3)
                    .map(|i| {
                        let square = format!("id:measure-{which}-{i}");
                        let style = app.screen().view_style(&square).unwrap();
                        style.expect(&square).background_color.expect("a colour")
                    })
                    .collect()
            };
            let before = colours(app, "colour");
            assert_eq!(colours(app, "name-colour"), before, "{table}");
            app.type_text("id:measure-name-1", "Androg").unwrap();
            for scheme in ["Colour-blind safe", "Sandhill’s"] {
                app.press("id:measure-colours").unwrap();
                app.choose_menu_item(scheme).unwrap();
                app.wait_for_within(&format!("id:measure-colours >> text:{scheme}"), wait)
                    .unwrap();
                let now = colours(app, "colour");
                assert_eq!(now == before, scheme == "Sandhill’s", "{table}: {scheme}");
                assert_eq!(colours(app, "name-colour"), now, "{table}: {scheme}");
            }
            let typed = app.screen().input_text("id:measure-name-1").unwrap();
            assert_eq!(typed, Some("Androg"), "{table}");
        });
    }
}

/// A colour's square stands before its name, never at the end of the line
/// over it; a name longer than the column folds beside its square.
#[test]
fn a_colours_square_and_its_name_stay_on_one_line() {
    let names = [
        "Fully active (ECOG 0)",
        "Ambulatory with symptoms (ECOG 1)",
        "In bed under half the day (ECOG 2)",
        "Vehicle",
        "R1881 with enzalutamide",
        "Siltuximab",
        "R1881 with enzalutamide and siltuximab for two whole days",
        "PC-3",
    ];
    let text = PSA.replacen(
        PSA.lines().next().unwrap(),
        &format!("\t{}", names.join("\t")),
        1,
    );
    let rows: Vec<String> = text
        .lines()
        .enumerate()
        .map(|(i, l)| {
            if i == 0 {
                l.to_string()
            } else {
                format!("{l}\t4\t5\t6\t7\t8")
            }
        })
        .collect();
    let grid = grid_of(&rows.join("\n"));
    let f = facts(&grid, Some((OneRowIs::Experiment, true)));
    let mut s = Drawn::new(data(f), grid);
    s.options = Some(OptionsDraft::new(Default::default()));
    look_at(s, |app| {
        let wait = Duration::from_secs(5);
        app.wait_for_within("id:measure-colour-7", wait).unwrap();
        let of = |what: &str| app.screen().layout(what).unwrap().expect(what).bounds;
        for (i, name) in names.iter().enumerate() {
            let square = of(&format!("id:measure-colour-{i}"));
            let words = of(&format!("id:measure-colour-name-{i}"));
            let gap = words.origin.x.0 - square.origin.x.0 - square.size.width.0;
            assert!((0.0..10.0).contains(&gap), "{name}: {square:?}, {words:?}");
            let middle = square.origin.y.0 + square.size.height.0 / 2.0;
            let line = words.origin.y.0..words.origin.y.0 + words.size.height.0;
            assert!(line.contains(&middle), "{name}: {square:?}, {words:?}");
            let end = words.origin.x.0 + words.size.width.0;
            let column = of("id:measure-colour-0").origin.x.0 + 330.5;
            assert!(
                end <= column,
                "{name} ends at {end}, the column at {column}"
            );
        }
    });
}

/// The switch for the lines that join one experiment's dots, or one
/// subject's: where the figure draws them, on until it is taken off.
#[test]
fn the_lines_between_dots_have_a_switch_where_they_are_drawn() {
    use sandhill_proto::RepeatIs;
    let experiment = Some("Join each experiment’s dots");
    let two = |each| {
        let mut s = viable();
        s.d.facts.two_way.as_mut().unwrap().repeat_is = Some(Known::told(each));
        s
    };
    let one = |each| {
        let (grid, mut f) = pasted(super::made_up::LUCIFERASE);
        f.one_row_is = Some(Known::told(each));
        resulting(f, grid, &super::made_up::wells_reply())
    };
    let experiments = |test| {
        let (grid, mut f, mut outcome) = answered();
        (f.test, outcome.spec.test) = (test, test);
        let mut s = Drawn::new(data(f), grid);
        s.outcome = Some(outcome);
        s
    };
    for (what, s, label) in [
        (
            "two things, experiments",
            two(RepeatIs::Experiment),
            experiment,
        ),
        (
            "two things, subjects",
            two(RepeatIs::Subject),
            Some("Join each subject’s dots"),
        ),
        ("two things, samples", two(RepeatIs::Sample), None),
        ("wells of experiments", one(OneRowIs::Well), experiment),
        ("samples", one(OneRowIs::Sample), None),
        ("experiments", experiments(None), experiment),
        (
            "experiments, by the one-way ANOVA without them",
            experiments(Some(sandhill_proto::GroupTest::Anova)),
            None,
        ),
    ] {
        *KEPT.lock().unwrap() = None;
        look_at(s, |app| {
            app.press("id:measure-options").unwrap();
            app.wait_for_within("text:Names", Duration::from_secs(5))
                .unwrap();
            let offered = |of: &str| app.screen().texts().iter().any(|t| t.contains(of));
            assert_eq!(offered("Join each"), label.is_some(), "{what}");
            if let Some(label) = label {
                app.press(&format!("text:{label}")).unwrap();
            }
            app.press("id:measure-options-keep").unwrap();
        });
        let kept = KEPT.lock().unwrap().clone().expect("Keep kept the options");
        assert_eq!(kept.join, label.is_none(), "{what}");
    }
}

/// The marks have their choices where the figure draws them: over the places
/// of six or fewer, or after the columns' names. Of more places, one line
/// says why there are none and where the p-values are.
#[test]
fn the_marks_are_offered_where_the_figure_has_them() {
    use sandhill_proto::Inside;
    for (inside, fourth, too_many) in [
        (Inside::Rows, true, None),
        (Inside::Main, true, None),
        (Inside::Cells, false, None),
        (Inside::Cells, true, Some(28)),
    ] {
        let mut s = viable();
        let spec = &mut s.outcome.as_mut().unwrap().spec;
        assert_eq!((spec.rows.len(), spec.groups.len()), (2, 3));
        spec.inside = Some(inside);
        spec.groups.extend(fourth.then(|| "Siltuximab".to_string()));
        s.options = Some(OptionsDraft::new(Default::default()));
        let texts = texts(s);
        let said = too_many.map(|n: usize| {
            format!("{n} comparisons are too many to mark on the figure. Their p-values are in the table.")
        });
        for choice in ["p-values", "Stars", "None", "Leave out those above 0.05"] {
            let there = texts.iter().any(|t| t == choice);
            assert_eq!(there, said.is_none(), "{choice}, {inside:?}: {texts:?}");
        }
        has(&texts, "Marks over the groups");
        match said {
            Some(said) => has(&texts, &said),
            None => assert!(!texts.iter().any(|t| t.contains("too many"))),
        }
    }
}

#[test]
fn the_picked_cell_stays_in_view_past_the_grids_edge() {
    let grid = Grid::new(3, 5);
    let mut s = Drawn::new(data(MeasureFacts::new(Vec::new(), true, true)), grid);
    s.focus = true;
    look_at(s, |app| {
        app.type_text("id:measure-cell-box", "").unwrap();
        let column: String = (1..=20).map(|n| format!("{n}.5\r\n")).collect();
        app.set_clipboard(Some(column));
        app.press_key("mod+v").unwrap();
        assert_eq!(now().0.rows(), 20);
        for _ in 0..17 {
            app.press_key("down").unwrap();
        }
        assert_eq!(now().0.active, Pos::new(18, 1));
        // Row 18 is past the rows shown at first: its box is there.
        app.type_text("id:measure-cell-box", "99").unwrap();
        app.press_key("enter").unwrap();
        let (g, _, _) = now();
        assert_eq!(g.text(Pos::new(18, 1)), "99");
        assert_eq!(g.active, Pos::new(19, 1));
    });
}

#[test]
fn a_changed_table_without_r_says_the_result_is_out_of_date() {
    let (grid, f, outcome) = answered();
    let mut d = data(f);
    d.r_ready = false;
    let mut s = Drawn::new(d, grid);
    s.outcome = Some(outcome);
    s.behind = true;
    let texts = texts(s);
    has(&texts, "Out of date: run it again.");
    has(&texts, "Compare groups");
}

// ---- Several measures (Q1129–Q1132) --------------------------------------------

/// The drawing's table of three cytokines read from its file, its facts
/// followed, and (when `answered`) one row told one sample of an
/// experiment.
fn cytokines(answered: bool) -> (Grid, MeasureFacts) {
    cytokines_of(super::made_up::CYTOKINES, answered)
}

fn cytokines_of(text: &str, answered: bool) -> (Grid, MeasureFacts) {
    let rows: Vec<Vec<String>> = text
        .lines()
        .map(|l| l.split('\t').map(str::to_string).collect())
        .collect();
    let grid = super::session::grid_of_cells(&rows);
    let mut f = MeasureFacts::new(Vec::new(), true, false);
    spec::follow(&mut f, &Grid::new(0, 0), &grid);
    f.values_name = Some(Known::told("In the medium".into()));
    f.unit = Some("pg/mL".into());
    f.compare_as = sandhill_proto::CompareAs::Ratios;
    if answered {
        f.one_row_is = Some(Known::told(OneRowIs::Experiment));
    }
    (grid, f)
}

fn read_in(f: MeasureFacts) -> PageData {
    let mut d = data(f);
    d.name = "cytokines.csv".into();
    d.file = "cytokines.csv".into();
    d.editable = false;
    d
}

#[test]
fn a_table_of_several_measures_shows_as_drawn() {
    let (grid, f) = cytokines(false);
    assert!(f.several.is_some());
    let texts = texts(Drawn::new(read_in(f), grid));
    for want in [
        "Your numbers",
        "36 numbers read from its file: 12 rows, each one sample, a column saying its group and one saying its experiment, and 3 columns of numbers, each a measure. The file stays where it is: Edit a Copy to change a number.",
        "Experiment",
        "Group",
        "IL-6",
        "What is one row?",
        "A separate sample each time, nothing shared",
        "The column Experiment is left out: the 12 samples share nothing.",
        "One sample of an experiment that has every group",
        "The column Experiment says which: the test compares the groups inside each of the 4 experiments.",
        "Sandhill guesses the second because the column is named Experiment and each holds every group once.",
        "What one row is decides the test, and only you know it. Answer it under the table.",
        "36 numbers read, none missing, none turned into a date or text.",
        "3 measures, each a column of its own: each is compared on its own, and its figure is a panel of one figure.",
        "Every group has 4 values in each measure, one in each experiment.",
        "Edit a Copy",
    ] {
        has(&texts, want);
    }
    // The columns of words are never cells waiting to be numbers.
    assert!(
        !texts.iter().any(|t| t.contains("is not a number")),
        "{texts:?}"
    );
}

/// A table a Guide's Explore This Table opened (Q1150) says where it came
/// from, that the Guide's own result is not touched, and opens the Guide.
#[test]
fn a_table_from_a_guide_says_so_and_opens_the_guide() {
    let (grid, mut f) = cytokines(true);
    f.from_guide = Some(sandhill_proto::FromGuide {
        guide: "image".into(),
        project: "Prostate IF".into(),
        folder: "/projects/prostate-if".into(),
        ..Default::default()
    });
    let mut d = read_in(f);
    d.file = "measures-per-sample.tsv".into();
    let shown = texts(Drawn::new(d, grid));
    for want in [
        "From Prostate IF · Compare groups",
        "The Guide’s samples, one column for each measure, read from measures-per-sample.tsv. What you change here stays here: the Guide’s own result is not touched.",
        "Open the Guide",
        "Your numbers",
    ] {
        has(&shown, want);
    }
    let (grid, f) = cytokines(true);
    lacks(&texts(Drawn::new(read_in(f), grid)), "Open the Guide");
}

/// The real path of Explore This Table: the image Guide's own file (as
/// `compare.R` writes it) read into a grid, the facts the Guide sends,
/// then what reading the cells runs. The Guide's answers stay told and
/// nothing is left to ask before the test.
#[test]
fn the_image_guides_table_reads_ready_with_its_design() {
    let file = "Sample\tExperiment\tGroup\tKi-67-positive cells\tAR-positive cells
S01\tBlock-1\tA\t20.3333333333333\t23
S02\tBlock-1\tB\t35.3333333333333\t52.1666666666667
S03\tBlock-1\tC\t22.1666666666667\t22.5
S04\tBlock-2\tA\t16.6666666666667\t21.8333333333333
S05\tBlock-2\tB\t30.3333333333333\t51
S06\tBlock-2\tC\t18.6666666666667\t22.8333333333333
S07\tBlock-3\tA\t18.8333333333333\t25.3333333333333
S08\tBlock-3\tB\t32\t55.8333333333333
S09\tBlock-3\tC\t22\t27.8333333333333";
    let rows: Vec<Vec<String>> = file
        .lines()
        .map(|l| l.split('\t').map(str::to_string).collect())
        .collect();
    let grid = super::session::grid_of_cells(&rows);
    // As the image Guide's Explore This Table sends them.
    let mut f = MeasureFacts::new(Vec::new(), true, false);
    f.one_row_is = Some(Known::told(OneRowIs::Experiment));
    f.control = Some(Known::told("A".into()));
    f.values_name = Some(Known::told("Per sample, its fields pooled".into()));
    f.options.colours = [("A", "#E64B35"), ("B", "#4DBBD5"), ("C", "#00A087")]
        .iter()
        .map(|(g, c)| (g.to_string(), c.to_string()))
        .collect();
    f.from_guide = Some(sandhill_proto::FromGuide {
        guide: "image".into(),
        project: "LNCaP AR and Ki-67".into(),
        folder: "/projects/lncap".into(),
        groups_from: "Your samples".into(),
        measures_from: "Compare groups".into(),
    });
    spec::follow(&mut f, &Grid::new(0, 0), &grid);
    let several = f.several.clone().expect("read as several measures");
    assert_eq!(
        several.measures,
        ["Ki-67-positive cells", "AR-positive cells"]
    );
    assert_eq!(several.group_column, "Group");
    assert_eq!(several.block_column.as_deref(), Some("Experiment"));
    assert_eq!(f.one_row_is, Some(Known::told(OneRowIs::Experiment)));
    assert_eq!(f.control, Some(Known::told("A".into())));
    assert!(f.from_guide.is_some() && f.options.colours.len() == 3);
    assert_eq!(spec::waiting(&f, &grid), None);
    let spec = spec::compare_spec("measures-per-sample.tsv", &f, &grid, "0.1.0").unwrap();
    assert_eq!(spec.control.as_deref(), Some("A"));
    assert_eq!(spec.options.colours.len(), 3);
    assert_eq!(
        spec::figure_name("measures-per-sample.tsv", &f),
        "Measures per sample by group"
    );
}

/// "No value far from the rest" is said only of groups that were looked
/// through (Juanjose, 2026-12-26).
#[test]
fn a_far_value_is_said_to_be_missing_only_when_looked_for() {
    use super::spec::Used;
    use super::words::{Looked, far_values, few_values};
    let group = |g: &str, values: &[f64]| {
        let values = values.iter().copied().enumerate().collect();
        (0, g.to_string(), values)
    };
    let (three, five) = ([1.0, 1.1, 9.0], [1.0, 1.1, 0.9, 1.2, 0.8]);
    for (groups, looked, says) in [
        (
            vec![group("A", &five), group("B", &[2.0; 4])],
            Looked::None,
            "; the dots show no value far from the rest.",
        ),
        (
            vec![group("A", &five), group("B", &[1.0, 1.1, 0.9, 1.2, 9.0])],
            Looked::Found,
            "anything.",
        ),
        (
            vec![group("A", &five), group("B", &three)],
            Looked::NotAll,
            "in every group: look at the dots.",
        ),
        (
            vec![group("A", &five), group("B", &[2.0, 2.0, 2.0, 9.0])],
            Looked::NotAll,
            "in every group: look at the dots.",
        ),
        (
            vec![group("A", &three)],
            Looked::Not,
            "were not looked for: look at the dots.",
        ),
    ] {
        let case = format!("{groups:?}");
        let (far, found) = far_values(&Used { groups }, &Grid::new(5, 2));
        assert_eq!(found, looked, "{case}");
        assert_eq!(!far.is_empty(), looked == Looked::Found, "{case}");
        assert!(few_values(5, looked).ends_with(says), "{case}");
    }
}

/// The names of the measures leave the buttons beside them their room, however
/// long they are, and the dialog of Options… its status.
#[test]
fn many_measures_names_leave_the_buttons_their_room() {
    use std::cell::RefCell;
    let long =
        |n: usize| format!("Relative luciferase activity of the construct number {n} (fold)");
    let names: [String; 3] = std::array::from_fn(|n| long(n + 1));
    let long = super::made_up::CYTOKINES
        .replacen("IL-6", &names[0], 1)
        .replacen("TNF", &names[1], 1)
        .replacen("IL-1β", &names[2], 1);
    let buttons = ["id:measure-add-to-page", "id:measure-options"];
    // With the short names first: how wide each button is with its words whole.
    let whole = RefCell::new(Vec::new());
    for text in [super::made_up::CYTOKINES, long.as_str()] {
        let (grid, mut f) = cytokines_of(text, true);
        // Without a name for all the values, the figure has its measures'.
        f.values_name = None;
        let spec = spec::compare_spec("cytokines.csv", &f, &grid, "0.1.0").unwrap();
        let reply = super::made_up::cytokines_reply();
        let outcome = Outcome::from_reply(spec, (f.clone(), grid.clone()), 1, &reply).unwrap();
        // A table made in Sandhill: its figure is named by its measures.
        let mut d = read_in(f);
        d.file = "tables/table-1.tsv".into();
        let mut s = Drawn::new(d, grid);
        s.outcome = Some(outcome);
        look_at(s, |app| {
            let figure = frame(app, "id:measure-figure");
            let now = buttons.map(|id| frame(app, id));
            if text == super::made_up::CYTOKINES {
                whole.borrow_mut().extend(now.map(|b| b.size.width));
            }
            for (button, whole) in now.iter().zip(whole.borrow().iter()) {
                assert!(
                    button.right() <= figure.right() && button.size.width >= *whole,
                    "{button:?} of {whole:?} under {figure:?}"
                );
            }
            app.press("id:measure-options").unwrap();
            app.wait_for_within("id:measure-graph-options-dialog", Duration::from_secs(5))
                .unwrap();
            app.press("text:Bars").unwrap();
            let changed = "text:Changed: Preview draws it, Keep saves it.";
            app.wait_for_within(changed, Duration::from_secs(5))
                .unwrap();
            let card = frame(app, "id:measure-graph-options");
            let name = frame(app, "id:options-dialog-of");
            let status = frame(app, "id:measure-options-status");
            assert!(
                name.right() <= status.left() && status.right() <= card.right(),
                "{name:?}, {status:?} in {card:?}"
            );
        });
    }
}

#[test]
fn several_measures_results_show_a_panel_each_and_one_table() {
    let (grid, f) = cytokines(true);
    let spec = spec::compare_spec("cytokines.csv", &f, &grid, "0.1.0").unwrap();
    assert_eq!(spec.measures.len(), 3);
    let outcome = Outcome::from_reply(
        spec,
        (f.clone(), grid.clone()),
        1,
        &super::made_up::cytokines_reply(),
    )
    .unwrap();
    let (f_methods, grid_methods, outcome_methods) = (f.clone(), grid.clone(), outcome.clone());
    let mut s = Drawn::new(read_in(f.clone()), grid.clone());
    s.outcome = Some(outcome.clone());
    let texts = texts(s);
    for want in [
        "Compare groups",
        "Each group with Vehicle, inside each experiment, for each of the 3 measures. Compared as ratios.",
        "Measure",
        "Ratio",
        "p (Dunnett’s)",
        "p, 3 measures (Holm’s)",
        "IL-6",
        "TNF",
        "IL-1β",
        "LPS + Dex with Vehicle",
        "1.21 times",
        "0.34",
        "6 comparisons with Vehicle across 3 measures.",
        "3 measures, each compared on its own, the same way: as ratios, inside each of the 4 experiments.",
        "4 values in a group are too few for a test of their shape to tell anything. Values far from the rest were not looked for: look at the dots.",
        "No warnings",
        "Cytokines by group",
    ] {
        has(&texts, want);
    }
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with("IL-6: LPS is 113 times Vehicle")),
        "{texts:?}"
    );
    // A gap in one measure alone: the mixed model there is said, and the
    // measures weren't all compared the same way.
    let gap = "TNF: Exp 3 has no value for LPS. The mixed model uses every value there is, so Exp 3’s other values still count: 11 values from 4 experiments.";
    let mut one = outcome.clone();
    one.result.checks.push(sandhill_proto::GroupCheck {
        kind: "gap_mixed".into(),
        level: "ok".into(),
        text: gap.replace('’', "'"),
    });
    let averaged = super::words::averaged("experiment", "group");
    one.result.checks.push(sandhill_proto::GroupCheck {
        kind: "averaged".into(),
        level: "ok".into(),
        text: averaged.clone(),
    });
    one.result.test = "IL-6 and IL-1β: ANOVA with the experiment as a block, then Dunnett's test; TNF: a mixed model with each experiment's own level, then Dunnett's test; Holm's across the measures".into();
    let mut s = Drawn::new(read_in(f.clone()), grid.clone());
    s.outcome = Some(one);
    let shown = look_at(s, |app| {
        // The tests' long line goes on below, with Change… in reach.
        let (test, change) = (
            frame(app, "id:measure-test"),
            frame(app, "id:measure-change-test"),
        );
        let notes = frame(app, "text:What to look at");
        assert!(test.right() <= change.left(), "{test:?}, {change:?}");
        assert!(change.right() <= notes.left(), "{change:?}, {notes:?}");
        assert!(test.size.height.0 > 1.5 * notes.size.height.0, "{test:?}");
        let texts = app.screen().texts();
        texts.into_iter().map(str::to_string).collect::<Vec<_>>()
    });
    has(&shown, gap);
    has(&shown, &averaged);
    // The question says it before, for an experiment twice in a group.
    let (wells, facts) = pasted(&super::made_up::CYTOKINES.replace("Exp 4", "Exp 3"));
    has(
        &super::tests::texts(Drawn::new(data(facts), wells)),
        &format!(
            "The column Experiment says which: the test compares the groups inside each of the 3 experiments. {averaged}"
        ),
    );
    has(
        &shown,
        "3 measures, each compared on its own: as ratios, inside each of the 4 experiments.",
    );
    // Options…: each panel keeps its own axis, so no ends to type.
    let mut s = Drawn::new(read_in(f.clone()), grid.clone());
    let options = outcome.spec.options.clone();
    s.options = Some(OptionsDraft::new(options));
    s.outcome = Some(outcome.clone());
    let shown = super::tests::texts(s);
    assert!(!shown.iter().any(|t| t == "From, to"), "{shown:?}");
    has(&shown, "Names");
    // Change…: the same test for each, then Holm's across the measures.
    let mut s = Drawn::new(read_in(f), grid);
    s.panel = Panel::Choose(ChooseDraft {
        compare: outcome.spec.compare,
        compare_as: outcome.spec.compare_as,
        test: None,
        pairs: Vec::new(),
        correction: None,
        inside: None,
        xy: None,
        survival: None,
        counts: None,
    });
    s.outcome = Some(outcome);
    has(
        &super::tests::texts(s),
        "Three measures, each tested on its own; every p is then adjusted across all their comparisons with Holm’s (Benjamini and Hochberg’s from ten measures).",
    );
    // Script and Methods… cites Holm's paper too.
    let mut s = Drawn::new(read_in(f_methods.clone()), grid_methods.clone());
    s.panel = Panel::Methods;
    s.outcome = Some(outcome_methods);
    let shown = super::tests::texts(s);
    assert!(
        shown.iter().any(|t| t.contains("Holm S (1979)")),
        "{shown:?}"
    );
}

// ---- Phase 2: two things varied, wells, a gap (Q1146–Q1153) ------------------

fn pasted(text: &str) -> (Grid, MeasureFacts) {
    let mut grid = Grid::new(3, 5);
    grid.paste(text);
    let mut f = MeasureFacts::new(Vec::new(), true, true);
    spec::follow(&mut f, &Grid::new(3, 5), &grid);
    (grid, f)
}

#[test]
fn two_things_varied_shows_its_table_and_asks_what_each_repeat_is() {
    let (grid, f) = pasted(super::made_up::VIABLE);
    assert!(f.two_way.is_some(), "{f:?}");
    let texts = texts(Drawn::new(data(f.clone()), grid.clone()));
    for want in [
        "Your numbers",
        "Two things varied",
        "18 numbers: 2 cell lines in the rows, 3 treatments in the columns, each with 3 repeats side by side. Name the two things in What we know: they label the figure and the methods.",
        "What is each repeat?",
        "A separate culture each time, nothing shared",
        "One experiment, with every row and column in it",
        "Exp 1 to Exp 3 say which: the test compares inside each of the 3 experiments (a block), so a good day and a bad day do not count as noise.",
        "The same person or culture in every row of its column",
        "Repeats of one culture",
        "Sandhill guesses the second because the repeats are named Exp 1 to Exp 3 under every treatment.",
        "What each repeat is decides the test, and only you know it. Answer it under the table.",
        "Waiting for one answer: what each repeat is.",
    ] {
        has(&texts, want);
    }
}

/// The cards over the numbers say what each layout holds and whether this
/// table fits it, on every page alike: none says that it comes later.
#[test]
fn every_card_over_the_numbers_says_what_its_layout_needs() {
    use super::made_up as m;
    let kinds: [(&str, &str, Option<bool>); 7] = [
        ("two things varied", m::VIABLE, Some(false)),
        (
            "two things varied, a dose in each row",
            m::DOCETAXEL,
            Some(true),
        ),
        ("groups side by side", PSA, None),
        ("several measures", m::CYTOKINES, None),
        ("a curve", m::DOCETAXEL, None),
        ("time to an event", m::REMISSION, None),
        ("counts", m::CETUXIMAB, None),
    ];
    for (kind, text, two_way) in kinds {
        let (grid, mut f) = pasted(text);
        if two_way.is_some() && f.two_way.is_none() {
            // Picked in New Table… before the doses were typed.
            f = MeasureFacts::new(Vec::new(), true, true);
            f.two_way = Some(Default::default());
            spec::follow(&mut f, &Grid::new(3, 5), &grid);
        }
        assert_eq!(f.two_way.is_some(), two_way.is_some(), "{kind}: {f:?}");
        let s = Drawn::new(data(f), grid);
        let shown = texts(s.clone());
        lacks(&shown, "Comes later.");
        let Some(fits_x) = two_way else { continue };
        for want in [
            "Needs one column for each group.",
            "This table: the repeats side by side under each column.",
            if fits_x {
                "This table: a curve or a line through the first column."
            } else {
                "Needs numbers down the first column."
            },
            "Needs a time and a column of 1 and 0.",
            "Needs whole numbers, named over the rows and columns.",
        ] {
            has(&shown, want);
        }
        // Only a layout that this table fits can be picked.
        look_at(s, |app| {
            for card in ["groups", "two-way", "xy", "survival", "counts"] {
                let pressed = app.press(&format!("id:measure-layout-{card}")).is_ok();
                assert_eq!(pressed, fits_x && card == "xy", "{kind}: {card}");
            }
        });
        let picked: &[&str] = if fits_x { &["xy layout"] } else { &[] };
        assert_eq!(calls(), picked, "{kind}");
        if !fits_x {
            continue;
        }
        // And the way back.
        let (grid, mut f) = pasted(text);
        f.xy = None;
        f.two_way = Some(Default::default());
        super::layouts::pick(&mut f, &grid, super::layouts::Layout::Xy);
        spec::follow(&mut f, &grid.clone(), &grid);
        assert!(f.xy.is_some());
        look_at(Drawn::new(data(f), grid), |app| {
            app.press("id:measure-layout-two-way").unwrap();
        });
        assert_eq!(calls(), ["two way layout"], "{kind}");
    }
    // Several measures read as groups side by side have their own way back,
    // which no other table shows.
    let (grid, mut f) = pasted(m::CYTOKINES);
    super::layouts::pick(&mut f, &grid, super::layouts::Layout::Groups);
    spec::follow(&mut f, &grid.clone(), &grid);
    assert!(f.several.is_none());
    look_at(Drawn::new(data(f), grid), |app| {
        app.press("id:measure-layout-several").unwrap();
    });
    assert_eq!(calls(), ["several layout"]);
    let (grid, f) = pasted(m::REMISSION);
    lacks(&texts(Drawn::new(data(f), grid)), "Several measures");
}

/// The page counts the empty cells: a column that is wholly blank is none,
/// and a value left out or not a number yet is said on its own.
#[test]
fn two_things_varied_count_their_empty_cells() {
    let whole = super::made_up::VIABLE;
    let ends = |end: &str| whole.replace('\n', &format!("{end}\n"));
    for (name, text, leave_out, want) in [
        (
            "whole",
            whole.to_string(),
            false,
            "18 numbers read, none missing.",
        ),
        (
            "one",
            whole.replace("52.2", ""),
            false,
            "17 numbers read, 1 missing.",
        ),
        (
            "a named repeat",
            whole.replace("39.5", "").replace("147.4", ""),
            false,
            "16 numbers read, 2 missing.",
        ),
        (
            "a named group",
            whole.replacen('\n', "\tDHT\n", 1),
            false,
            "18 numbers read, 2 missing.",
        ),
        (
            "a blank column",
            ends("\t"),
            false,
            "18 numbers read, none missing.",
        ),
        (
            "left out",
            whole.to_string(),
            true,
            "17 numbers read, none missing.",
        ),
        (
            "not a number",
            whole.replace("52.2", "n.d."),
            false,
            "17 numbers read, none missing.",
        ),
    ] {
        let (mut grid, mut f) = pasted(&text);
        assert!(f.two_way.is_some(), "{name}");
        if leave_out {
            let at = Pos::new(2, 1);
            assert!(super::kept::leave_out(
                &mut f,
                &mut grid,
                at,
                "a spill".into()
            ));
        }
        let shown = texts(Drawn::new(data(f), grid));
        assert!(shown.iter().any(|t| t == want), "{name}: {shown:#?}");
    }
}

/// So do the pages of X and Y, of several measures and of time to an event:
/// none is said to be missing where a cell is empty.
#[test]
fn the_other_tables_count_their_empty_cells_too() {
    use super::made_up as m;
    let read = "none missing, none turned into a date or text.";
    let whole = "Every group has 4 values in each measure, one in each experiment.";
    for (table, cells, typed, wants) in [
        (
            m::DOCETAXEL,
            "",
            "",
            &["48 numbers read, none missing."][..],
        ),
        (
            m::DOCETAXEL,
            "\t53.5\t",
            "\t\t",
            &["47 numbers read, 1 missing."],
        ),
        (
            m::DOCETAXEL,
            "\t53.5\t",
            "\tn.d.\t",
            &["47 numbers read, none missing."],
        ),
        // A dose with nothing measured yet.
        (
            m::ENZA_DOSE,
            "\t26.2\t27.8\t29.5",
            "\t\t\t",
            &["24 numbers read, 3 missing."],
        ),
        // Two measures of the same people: one with neither yet.
        (
            m::HBA1C,
            "\t5.2\t5.5",
            "\t\t",
            &["23 numbers read, 2 missing."],
        ),
        // One without a glucose: a value missing, not a sample to read off.
        (
            m::HBA1C,
            "\t5.2\t5.5",
            "\t\t5.5",
            &[
                "23 numbers read, 1 missing.",
                "46 numbers: 23 rows, each with mean glucose and Y.",
                "Person 1 has no X: its values are not used. Samples to read off a standard curve have none: Change… has that curve.",
            ],
        ),
        // Doses without one: their values can't be drawn.
        (
            m::ENZA_DOSE,
            "0.1\t99.3",
            "\t99.3",
            &[
                "24 numbers read, 1 missing.",
                "Row 3 has no X: its values are not used.",
            ],
        ),
        // One mistyped, or a name among the doses: read by the others.
        (
            m::ENZA_DOSE,
            "0.1\t99.3",
            "o.1\t99.3",
            &[
                "24 numbers read, none missing.",
                "Row 3 has “o.1” for X, which is not a number: its values are not used.",
            ],
        ),
        (
            m::IL6_ELISA,
            "Standard 3\t100",
            "Standard 3\t1oo",
            &[
                "32 numbers read, none missing.",
                "Standard 3 has “1oo” for X, which is not a number: its values are not used. A sample has no X at all.",
            ],
        ),
        // A standard curve's samples have no X, and miss nothing.
        (m::IL6_ELISA, "", "", &["34 numbers read, none missing."]),
        (
            m::IL6_ELISA,
            "Standard 3\t100",
            "Standard 3\t",
            &[
                "34 numbers read, 1 missing.",
                "Standard 3 has no X: it is read off as a sample, not used as a standard.",
            ],
        ),
        (
            m::IL6_ELISA,
            "\t1.215",
            "\t",
            &["33 numbers read, 1 missing."],
        ),
        (m::CYTOKINES, "", "", &["36 numbers read, ", read, whole]),
        (
            m::CYTOKINES,
            "\t19.4\t",
            "\t\t",
            &["35 numbers read, 1 missing; none turned into a date or text."],
        ),
        (
            m::CYTOKINES,
            "Exp 2\tVehicle\t",
            "Exp 2\t\t",
            &[
                "36 numbers read, ",
                read,
                "1 row has no name in the column Group: its numbers are compared with nothing until you type one.",
            ],
        ),
        (
            m::REMISSION,
            "",
            "",
            &["42 people, none missing a time or a group."],
        ),
        (
            m::REMISSION,
            "Patient 2\t1\t",
            "Patient 2\t\t",
            &["Patient 2 has a value under Relapsed but no time. Type it, or leave the row out."],
        ),
        // Nobody to count there: said, and the others are.
        (
            m::REMISSION,
            "Patient 2\t1\t1\t",
            "Patient 2\t\t\t",
            &[
                "Patient 2 has no time and nothing under Relapsed: not counted.",
                "41 people, none missing a time or a group.",
            ],
        ),
        (
            m::REMISSION,
            "Patient 2\t1\t",
            "Patient 2\t0\t",
            &[
                "42 people, none missing a time or a group.",
                "A time of 0 counts (Patient 2): an event then lowers the curve at its start, and a person last seen then is followed no further. Leave out any whose 0 stands for a time that is not known.",
            ],
        ),
        (
            &m::REMISSION
                .replace("Patient 2\t1\t", "Patient 2\t\t")
                .replace("\t3\t1\tPlacebo", "\t3\t1\t"),
            "Patient 1\t6\t1\t6-MP",
            "Patient 1\t6\t1\t",
            &[
                "Patient 2 has a value under Relapsed but no time. Patient 1 and Patient 10 have a time but nothing under Treatment. Type them, or leave the rows out.",
            ],
        ),
    ] {
        assert!(table.contains(cells), "{cells}");
        let (mut grid, mut f) = pasted(&table.replacen(cells, typed, 1));
        if table == m::HBA1C {
            f.xy = Some(super::xy::picked());
            spec::follow(&mut f, &Grid::new(3, 5), &grid);
            // The bar over the page counts the rows that the line uses.
            assert_eq!(super::xy::counts(&grid, &f).unwrap().rows, 23);
        }
        grid.pasted = false;
        let shown = texts(Drawn::new(data(f), grid));
        let said = shown.join("\n");
        for want in wants {
            assert!(
                said.contains(want),
                "{cells:?} as {typed:?}: {want}\n{said}"
            );
        }
        assert_eq!(said.contains(whole), wants.contains(&whole), "{said}");
        let none = wants.iter().any(|w| w.contains("none missing"));
        assert_eq!(said.contains("none missing"), none, "{said}");
    }
}

/// What the comparison waits for is said beside the table too, not only at
/// the bottom, and says how many values a place needs.
#[test]
fn two_things_varied_say_what_they_wait_for_beside_the_table() {
    use sandhill_proto::{CompareAs, RepeatIs};
    let whole = super::made_up::VIABLE;
    let one = whole.replace("52.2", "").replace("56.4", "");
    let none = one.replace("36.8", "");
    let few = "LNCaP · Vehicle has fewer than two values: a group needs two to be tested.";
    let no_value = "LNCaP · Vehicle has no value: each place needs one to be compared.";
    for (text, each, as_, want) in [
        (&one, RepeatIs::Sample, CompareAs::Differences, Some(few)),
        (&none, RepeatIs::Sample, CompareAs::Differences, Some(few)),
        (&one, RepeatIs::Experiment, CompareAs::Differences, None),
        (
            &none,
            RepeatIs::Experiment,
            CompareAs::Differences,
            Some(no_value),
        ),
        (
            &none,
            RepeatIs::Subject,
            CompareAs::Differences,
            Some(no_value),
        ),
        (
            &whole.replace("52.2", "0"),
            RepeatIs::Experiment,
            CompareAs::Ratios,
            Some("Ratios need every value above zero: LNCaP, Vehicle · Exp 1 is 0."),
        ),
        (
            &whole.replace("52.2", "n.d."),
            RepeatIs::Experiment,
            CompareAs::Differences,
            Some("1 cell is not a number yet. Compare Groups waits for it."),
        ),
    ] {
        let (grid, mut f) = pasted(text);
        f.two_way.as_mut().unwrap().repeat_is = Some(Known::told(each));
        f.compare_as = as_;
        let waits = spec::compare_spec("tables/table-1.tsv", &f, &grid, "0.1.0").is_none();
        assert_eq!(waits, want.is_some(), "{each:?}");
        let shown = texts(Drawn::new(data(f), grid));
        if let Some(want) = want {
            // Beside the table and at the bottom.
            let said = shown.iter().filter(|t| *t == want).count();
            assert_eq!(said, 2, "{want}: {shown:#?}");
        }
    }
}

/// The page says how many repeats the test reads, whatever their names:
/// before it, beside its result, and with a value left out.
#[test]
fn two_things_varied_say_how_many_repeats_were_used() {
    use sandhill_proto::RepeatIs;
    let named = |names: [&str; 3]| {
        super::made_up::VIABLE
            .replace("Exp 1", names[0])
            .replace("Exp 2", names[1])
            .replace("Exp 3", names[2])
    };
    let one_name = named(["Rep", "Rep", "Rep"]);
    let (grid, f) = pasted(&one_name);
    let before = texts(Drawn::new(data(f), grid));
    has(
        &before,
        "18 numbers: 2 cell lines in the rows, 3 treatments in the columns, each with 3 repeats side by side. Name the two things in What we know: they label the figure and the methods.",
    );
    has(
        &before,
        "2 cell lines × 3 treatments, 3 repeats in each: the test first asks whether the treatment works the same in every cell line (the interplay).",
    );
    for (text, each, leave_out, want) in [
        (
            one_name,
            RepeatIs::Sample,
            false,
            "3 separate cultures in each place: the places share nothing.",
        ),
        (
            named(["Exp 1", "Exp 2", "Exp 3"]),
            RepeatIs::Experiment,
            false,
            "3 experiments, each with every cell line and treatment: the test compares inside each experiment.",
        ),
        (
            named(["Exp 1", "Exp 2", "Exp 3"]),
            RepeatIs::Experiment,
            true,
            "3 experiments: the test compares inside each experiment.",
        ),
        (
            named(["Exp 1", "Exp 1", "Exp 2"]),
            RepeatIs::Experiment,
            false,
            "2 experiments, each with every cell line and treatment: the test compares inside each experiment.",
        ),
        (
            named(["Exp 1", "Exp 2", "Exp 3"]),
            RepeatIs::Subject,
            false,
            "3 subjects in each treatment, each followed down the cell lines: a mixed model with the subject as a grouping, worked out with nlme.",
        ),
    ] {
        let (mut grid, mut f) = pasted(&text);
        f.two_way.as_mut().unwrap().repeat_is = Some(Known::told(each));
        if leave_out {
            assert!(super::kept::leave_out(
                &mut f,
                &mut grid,
                Pos::new(2, 1),
                "a spill".into()
            ));
        }
        // Where the test took an experiment's mean, R's own words say so.
        let averaged = each == RepeatIs::Experiment && super::two_way::counted(&grid).again;
        let mut reply = super::made_up::two_way_reply();
        let line = super::words::averaged("experiment", "place");
        if averaged {
            // The question says it before it is answered.
            let (numbers, asked) = pasted(&text);
            has(
                &texts(Drawn::new(data(asked), numbers)),
                &format!(
                    "Exp 1 and Exp 2 say which: the test compares inside each of the 2 experiments (a block), so a good day and a bad day do not count as noise. {line}"
                ),
            );
            reply.facts["checks"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!({"kind": "averaged", "level": "ok", "text": line}));
        }
        let shown = texts(resulting(f, grid, &reply));
        has(&shown, want);
        assert_eq!(shown.contains(&line), averaged, "{want}");
    }
}

/// Several values in one place without a name: nobody knows what to average,
/// so the page asks for the names beside the table and nothing is asked of R.
#[test]
fn values_without_an_experiments_name_ask_for_it() {
    use sandhill_proto::RepeatIs;
    let wells = super::made_up::VIABLE
        .replace("Exp 3", "")
        .replace("Exp 2", "");
    let rows = super::made_up::CYTOKINES
        .replace("Exp 3", "")
        .replace("Exp 4", "");
    for (table, each, place) in [
        (
            &wells,
            Some((RepeatIs::Experiment, "experiment")),
            "LNCaP · Vehicle",
        ),
        (
            &wells,
            Some((RepeatIs::Subject, "subject")),
            "LNCaP · Vehicle",
        ),
        (&wells, Some((RepeatIs::Sample, "")), ""),
        (&rows, None, "Vehicle (IL-6)"),
    ] {
        let (grid, mut f) = pasted(table);
        if let Some(t) = &mut f.two_way {
            t.repeat_is = each.map(|(is, _)| Known::told(is));
        } else {
            f.one_row_is = Some(Known::told(OneRowIs::Experiment));
        }
        let one = each.map_or("experiment", |(_, one)| one);
        let line = format!(
            "Two values in {place} have no name: name the {one} each is from. Those of one {one} are averaged first."
        );
        let asks = !place.is_empty();
        let spec = super::spec::compare_spec("tables/table-1.tsv", &f, &grid, "0.1.0");
        assert_eq!(spec.is_none(), asks, "{one}");
        let shown = texts(Drawn::new(data(f), grid));
        // Beside the table and at the bottom.
        let said = shown.iter().filter(|t| **t == line).count();
        assert_eq!(said, if asks { 2 } else { 0 }, "{one}: {shown:?}");
    }
}

#[test]
fn two_things_varied_answers_with_the_interplay_first() {
    let texts = texts(viable());
    for want in [
        "Compare groups",
        "Each treatment with Vehicle inside each cell line, inside each experiment. Compared as ratios.",
        "Two-way ANOVA",
        "Interplay: the treatment’s effect depends on the cell line",
        "Cell line",
        "p, 2 cell lines (Holm’s)",
        "LNCaP",
        "PC-3",
        "4 comparisons with Vehicle, 2 in each cell line.",
    ] {
        has(&texts, want);
    }
    assert!(
        texts.iter().any(|t| t.starts_with(
            "The treatment works differently in the cell lines (interplay F(2, 10) = 40.7"
        )),
        "{texts:?}"
    );
}

/// The page names what was compared and the test that R used for it: with
/// the control Dunnett's, for every pair Tukey's, for chosen pairs theirs.
#[test]
fn two_things_varied_say_what_was_compared_and_by_which_test() {
    use super::made_up as m;
    use sandhill_proto::{CompareWith, Inside};
    let control = "Vehicle is taken as the treatment the others are compared with: it is named so.";
    let apart = ", and the reason the cell lines are compared apart.";
    for (compare, inside, reply, before, first, note, footer, look) in [
        (
            CompareWith::Control,
            Inside::Rows,
            m::two_way_reply(),
            control,
            "Each treatment with Vehicle inside each cell line, inside each experiment. Compared as ratios.",
            "4 comparisons, 2 in each cell line. Dunnett’s test keeps the chance of a false alarm at 5% inside a cell line; Holm’s adjustment keeps it at 5% across the 2.",
            "4 comparisons with Vehicle, 2 in each cell line.",
            apart,
        ),
        (
            CompareWith::EveryPair,
            Inside::Rows,
            m::two_way_pairs_reply("every"),
            "Every pair of treatments is compared: none is the control.",
            "Every pair of treatments inside each cell line, inside each experiment. Compared as ratios.",
            "6 comparisons, 3 in each cell line. Tukey’s test keeps the chance of a false alarm at 5% inside a cell line; Holm’s adjustment keeps it at 5% across the 2.",
            "6 comparisons: every pair, 3 in each cell line.",
            apart,
        ),
        (
            CompareWith::EveryPair,
            Inside::Cells,
            m::two_way_pairs_reply("cells"),
            "Every place is compared with every other: none is the control.",
            "Every place with every other, inside each experiment. Compared as ratios.",
            "The interplay first. It asks whether the columns differ alike in every row; here they do not.",
            "15 comparisons: every place with every other.",
            ".",
        ),
        (
            CompareWith::Control,
            Inside::Main,
            m::two_way_pairs_reply("main"),
            control,
            "Each treatment with Vehicle, over every cell line, inside each experiment. Compared as ratios.",
            "No value left out.",
            "2 comparisons with Vehicle, over every cell line.",
            ", which an answer over every cell line does not show.",
        ),
        (
            CompareWith::Pairs,
            Inside::Rows,
            m::two_way_pairs_reply("chosen"),
            "Only the pairs you chose are compared: R1881 + Enza with R1881.",
            "The chosen pairs of treatments inside each cell line, inside each experiment. Compared as ratios.",
            "2 comparisons, 1 in each cell line. Holm’s adjustment keeps the chance of a false alarm at 5% across the 2.",
            "2 comparisons: the chosen pairs, 1 in each cell line.",
            apart,
        ),
    ] {
        let (grid, mut f) = pasted(m::VIABLE);
        f.two_way.as_mut().unwrap().repeat_is =
            Some(Known::told(sandhill_proto::RepeatIs::Experiment));
        f.compare_as = sandhill_proto::CompareAs::Ratios;
        f.compare = compare;
        f.two_way.as_mut().unwrap().inside = inside;
        f.pairs = vec![["R1881".into(), "R1881 + Enza".into()]];
        let numbers = texts(Drawn::new(data(f.clone()), grid.clone()));
        has(&numbers, before);
        let with_control = compare == CompareWith::Control;
        assert_eq!(numbers.iter().any(|t| t == control), with_control);
        let shown = texts(resulting(f.clone(), grid.clone(), &reply));
        let look = format!(
            "each cell line’s dots. When one cell line rises and another stays flat, that is the interplay{look}"
        );
        for want in [first, note, footer, &look] {
            has(&shown, want);
        }
        // Each F reads as in R's own line (35, not 35.0).
        let facts = &reply.facts;
        for a in facts["anova"].as_array().unwrap() {
            let f = super::words::num(a["statistic"].as_f64().unwrap());
            let said = facts["overall"].as_str().unwrap();
            assert!(said.contains(&format!(" = {f}, p ")), "{f}: {said}");
            assert!(shown.contains(&f), "{f}: {shown:?}");
        }
        // The p across the rows where there is one, not a column of dashes.
        let across = shown.iter().any(|t| t == "p, 2 cell lines (Holm’s)");
        assert_eq!(across, inside == Inside::Rows, "{shown:?}");
        lacks(&shown, "—");
        let mut methods = resulting(f, grid, &reply);
        methods.panel = Panel::Methods;
        // Nor is Dunnett's paper cited for another test.
        for (shown, said) in [(shown, "Dunnett"), (texts(methods), "Dunnett CW (1955)")] {
            let dunnett = shown.iter().any(|t| t.contains(said));
            assert_eq!(dunnett, with_control, "{shown:?}");
        }
    }
}

/// So does the page of several measures.
#[test]
fn several_measures_name_no_control_where_none_is() {
    use super::made_up as m;
    use sandhill_proto::CompareWith;
    for (compare, reply, before, footer, not_told) in [
        (
            CompareWith::Control,
            m::cytokines_reply(),
            "Vehicle is taken as the group the others are compared with: it is named so. Change it in What we know.",
            "6 comparisons with Vehicle across 3 measures.",
            "1 of the 6 comparisons cannot be told from Vehicle once the 3 measures are counted.",
        ),
        (
            CompareWith::EveryPair,
            m::cytokines_pairs_reply("every"),
            "Every pair of groups is compared: none is the control.",
            "9 comparisons, every pair, across 3 measures.",
            "3 of the 9 comparisons cannot be told apart once the 3 measures are counted.",
        ),
        (
            CompareWith::Pairs,
            m::cytokines_pairs_reply("chosen"),
            "Only the pairs you chose are compared: LPS + Dex with LPS.",
            "3 comparisons, the chosen pairs, across 3 measures.",
            "1 of the 3 comparisons cannot be told apart once the 3 measures are counted.",
        ),
    ] {
        let (grid, mut f) = cytokines(true);
        f.compare = compare;
        f.pairs = vec![["LPS".into(), "LPS + Dex".into()]];
        has(&texts(Drawn::new(read_in(f.clone()), grid.clone())), before);
        let shown = texts(resulting(f.clone(), grid.clone(), &reply));
        has(&shown, footer);
        assert!(shown.iter().any(|t| t.ends_with(not_told)), "{shown:?}");
        // Opened from a Guide, its design came along: with a control or not.
        let from = serde_json::json!({"guide": "RT-qPCR", "project": "p", "folder": "p"});
        f.from_guide = serde_json::from_value(from).unwrap();
        let shown = texts(resulting(f, grid, &reply));
        let design = format!(
            "Opened from the Guide with its design: the groups, what one row is, {} and ratios. Change any of them in What we know; the Guide keeps its own.",
            if compare == CompareWith::Control {
                "the control"
            } else {
                "the pairs compared"
            }
        );
        has(&shown, &design);
    }
}

/// The page and its Methods name the adjustment that R made of several p,
/// and none for one; Holm's paper is cited where Holm's was used, only there.
#[test]
fn holms_is_named_and_cited_only_where_it_was_used() {
    use super::made_up as m;
    use sandhill_proto::{CompareWith, GroupTest, Inside, RepeatIs};
    let pair = |a: &str, b: &str| [a.to_string(), b.to_string()];
    let ends = |shown: &[String], end: &str| {
        assert!(shown.iter().any(|t| t.ends_with(end)), "{end}: {shown:?}");
    };
    let mut cases: Vec<(&str, Drawn, bool)> = Vec::new();
    // One measure, with the head of its p and what the notes say of it.
    let two = [pair("Vehicle", "R1881"), pair("R1881", "R1881 + Enza")];
    for (kind, chosen, reply, test, head, note, holm) in [
        (
            "two chosen pairs",
            2,
            "two",
            "ANOVA with the experiment as a block, then the chosen pairs with Holm’s adjustment",
            "p (Holm’s)",
            "2 comparisons, the chosen pairs. Holm’s adjustment keeps the chance of any false alarm at 5% across the two.",
            true,
        ),
        (
            "one chosen pair",
            1,
            "one",
            "ANOVA with the experiment as a block, then the chosen pair",
            "p",
            "1 comparison: R1881 with Vehicle, so no correction is needed.",
            false,
        ),
        (
            "a Guide's Tukey's",
            1,
            "tukey",
            "ANOVA with the experiment as a block, then Tukey’s test of the chosen pair",
            "p (Tukey’s)",
            "1 comparison: R1881 with Vehicle. Tukey’s test, made for every pair of the three groups, keeps the chance of any false alarm at 5%.",
            false,
        ),
        (
            "by the ranks",
            0,
            "ranks",
            "Friedman’s test, then the rank sums within each experiment with Holm’s adjustment",
            "p (Holm’s)",
            "2 comparisons, both with Vehicle. Holm’s adjustment keeps the chance of any false alarm at 5% across the two.",
            true,
        ),
    ] {
        let (grid, mut f, _) = answered();
        f.pairs = two[..chosen].to_vec();
        if chosen > 0 {
            f.compare = CompareWith::Pairs;
        } else {
            f.test = Some(GroupTest::Friedman);
        }
        f.correction = (reply == "tukey").then(|| reply.to_string());
        let s = resulting(f, grid, &m::psa_pairs_reply(reply));
        let shown = texts(s.clone());
        for want in [test, head, note] {
            has(&shown, want);
        }
        cases.push((kind, s, holm));
    }
    let (cells, several) = cytokines(true);
    let mut chosen = several.clone();
    chosen.compare = CompareWith::Pairs;
    chosen.pairs = vec![pair("LPS", "LPS + Dex")];
    let chosen = resulting(chosen, cells.clone(), &m::cytokines_pairs_reply("chosen"));
    let shown = texts(chosen.clone());
    has(&shown, "p");
    let kept = "Holm’s adjustment keeps the chance of a false alarm at 5% across the 3 measures, as the RT-qPCR Guide does across its targets.";
    let whole = " From 10 measures it is Benjamini and Hochberg’s, which holds the share of false alarms instead.";
    ends(
        &shown,
        &format!("3 comparisons, 1 in each measure. {kept}{whole}"),
    );
    let two_way = |compare, inside, reply: &sandhill_proto::QuickResult| {
        let (grid, mut f) = pasted(m::VIABLE);
        let x = f.two_way.as_mut().unwrap();
        x.repeat_is = Some(Known::told(RepeatIs::Experiment));
        x.inside = inside;
        f.compare_as = sandhill_proto::CompareAs::Ratios;
        f.compare = compare;
        f.pairs = vec![pair("R1881", "R1881 + Enza")];
        resulting(f, grid, reply)
    };
    let curve = |text: &str, reply| xy_answered(text, reply, ("Viability", "% of untreated"));
    let p4 = |text: &str, reply| p4_drawn(text, "tables/made-up.tsv", true, Some(reply));
    let mut three_arms = p4(m::REMISSION, m::remission_reply());
    let arms = three_arms
        .outcome
        .as_mut()
        .unwrap()
        .result
        .survival
        .as_mut();
    let arms = arms.unwrap();
    arms.pairs = vec![arms.pairs[0].clone(); 3];
    let mut no_cox = p4(m::REMISSION, m::remission_reply());
    let arms = no_cox.outcome.as_mut().unwrap().result.survival.as_mut();
    let pair_of_arms = &mut arms.unwrap().pairs[0];
    (pair_of_arms.hazard_ratio, pair_of_arms.cox) = (None, None);
    let (every, rows) = (CompareWith::EveryPair, Inside::Rows);
    cases.extend([
        (
            "each group with the control",
            {
                let (g, f, _) = answered();
                resulting(f, g, &psa_reply())
            },
            false,
        ),
        (
            "several measures",
            resulting(several, cells, &m::cytokines_reply()),
            true,
        ),
        ("one pair of several measures", chosen, true),
        ("two things varied", viable(), true),
        (
            "every pair in each row",
            two_way(every, rows, &m::two_way_pairs_reply("every")),
            true,
        ),
        (
            "one pair in each row",
            two_way(CompareWith::Pairs, rows, &m::two_way_pairs_reply("chosen")),
            true,
        ),
        (
            "every place",
            two_way(every, Inside::Cells, &m::two_way_pairs_reply("cells")),
            false,
        ),
        (
            "over every row",
            two_way(
                CompareWith::Control,
                Inside::Main,
                &m::two_way_pairs_reply("main"),
            ),
            false,
        ),
        (
            "two curves",
            curve(m::DOCETAXEL, m::docetaxel_reply()),
            false,
        ),
        (
            "three curves",
            curve(&m::three_lines(), m::curves_reply("three")),
            true,
        ),
        (
            "every number of two curves",
            curve(m::DOCETAXEL, m::curves_reply("every")),
            true,
        ),
        (
            "a line",
            xy_answered(m::HBA1C, m::hba1c_reply(), ("HbA1c", "%")),
            false,
        ),
        ("two arms", p4(m::REMISSION, m::remission_reply()), false),
        ("three arms", three_arms, true),
        ("two arms without a Cox ratio", no_cox, false),
        (
            "two rows of counts",
            p4(m::CETUXIMAB, m::cetuximab_reply()),
            false,
        ),
        (
            "three rows of counts",
            p4(m::STAGES, m::stages_reply()),
            true,
        ),
    ]);
    for (kind, mut s, holm) in cases {
        s.panel = Panel::Methods;
        let said = s.outcome.as_ref().unwrap().result.methods.contains("Holm");
        let shown = texts(s);
        let cited = shown.iter().any(|t| t.contains("Holm S (1979)"));
        assert_eq!(cited, holm, "{kind}: {shown:?}");
        // Cox's where a ratio of its model is in the result.
        let cox = shown.iter().any(|t| t.contains("Cox DR (1972)"));
        assert_eq!(cox, kind.ends_with("arms"), "{kind}: {shown:?}");
        // As the Methods say, which R wrote (the third arm is only made up).
        assert_eq!(said, holm && kind != "three arms", "{kind}: {shown:?}");
    }
}

/// Change… for two things varied marks what is compared now, chosen pairs
/// too, and names the test that they get.
#[test]
fn two_things_varied_change_marks_what_is_compared() {
    use sandhill_proto::CompareWith;
    let pair = |a: &str, b: &str| [a.to_string(), b.to_string()];
    let one = vec![pair("R1881", "R1881 + Enza")];
    let two = vec![pair("Vehicle", "R1881"), one[0].clone()];
    let gone = vec![pair("Vehicle", "DHT")];
    let block = "Two-way ANOVA with the experiment as a block, then";
    let end = "inside each cell line; Holm’s across the cell lines";
    for (compare, pairs, correction, test, inside) in [
        (
            CompareWith::Control,
            &gone,
            None,
            "Dunnett’s test",
            "each treatment with Vehicle",
        ),
        (
            CompareWith::EveryPair,
            &one,
            None,
            "Tukey’s test",
            "every pair of treatments",
        ),
        (
            CompareWith::Pairs,
            &one,
            None,
            "the chosen pair",
            "R1881 + Enza with R1881",
        ),
        (
            CompareWith::Pairs,
            &two,
            None,
            "the chosen pairs with Holm’s adjustment",
            "R1881 with Vehicle and R1881 + Enza with R1881",
        ),
        (
            CompareWith::Pairs,
            &one,
            Some("tukey"),
            "Tukey’s test of the chosen pair",
            "R1881 + Enza with R1881",
        ),
        (
            CompareWith::Pairs,
            &two,
            Some("bonferroni"),
            "the chosen pairs with Bonferroni’s adjustment",
            "R1881 with Vehicle and R1881 + Enza with R1881",
        ),
    ] {
        let mut s = viable();
        s.panel = Panel::Choose(ChooseDraft {
            compare,
            compare_as: sandhill_proto::CompareAs::Ratios,
            test: None,
            pairs: pairs.clone(),
            correction: correction.map(String::from),
            inside: Some(sandhill_proto::Inside::Rows),
            xy: None,
            survival: None,
            counts: None,
        });
        look_at(s, |app| {
            let shown: Vec<String> = app.screen().texts().iter().map(|t| t.to_string()).collect();
            has(&shown, &format!("{block} {test} {end}"));
            has(
                &shown,
                &format!(
                    "• Inside each cell line, {inside}; Holm’s adjustment then counts every cell line’s comparisons together."
                ),
            );
            let pill = "The chosen pairs inside each cell line";
            assert_eq!(shown.iter().any(|t| t == pill), pairs != &gone, "{shown:?}");
            // Another way and back: the pairs are still there to go back to.
            if compare == CompareWith::Pairs {
                app.press("text:Every place with every other").unwrap();
                app.press(&format!("text:{pill}")).unwrap();
                app.wait_for_within(
                    &format!("text:{block} {test} {end}"),
                    Duration::from_secs(5),
                )
                .unwrap();
            }
        });
    }
}

/// Two things varied, answered as drawn (`p2-two-way-results`).
/// Every way to compare a table of two things varied is whole at every
/// width down to the middle column's narrowest (360 points with its edges),
/// with short and long names, and takes a press there (Juanjose,
/// 2026-12-27: the fourth ran out of the page).
#[test]
fn every_way_to_compare_two_things_is_whole_at_every_width() {
    use crate::look;
    use sandhill_proto::CompareWith;
    let long = super::made_up::VIABLE
        .replace("Vehicle", "DMSO 0.1% and vehicle")
        .replace("Enza", "Enzalutamide 10 µM for 5 days");
    for (table, chosen) in [
        (super::made_up::VIABLE, false),
        (super::made_up::VIABLE, true),
        (long.as_str(), true),
    ] {
        let mut sizes = std::collections::HashMap::new();
        for middle in [
            2400.0_f32, 336.0, 420.0, 560.0, 700.0, 880.0, 1000.0, 1200.0,
        ] {
            let (grid, mut f) = pasted(table);
            f.two_way.as_mut().unwrap().repeat_is =
                Some(Known::told(sandhill_proto::RepeatIs::Experiment));
            let groups = f.groups.value.clone();
            let mut s = resulting(f, grid, &super::made_up::two_way_reply());
            (s.d.middle, s.d.beside) = (middle, false);
            let pairs = if chosen {
                vec![[groups[0].clone(), groups[1].clone()]]
            } else {
                Vec::new()
            };
            s.panel = Panel::Choose(ChooseDraft {
                compare: CompareWith::Control,
                compare_as: sandhill_proto::CompareAs::Ratios,
                test: None,
                pairs,
                correction: None,
                inside: Some(sandhill_proto::Inside::Rows),
                xy: None,
                survival: None,
                counts: None,
            });
            look_at(s, |app| {
                app.set_viewport(nsh_core::geometry::size(
                    px(middle + 2.0 * look::PANE_PAD_X),
                    px(1100.),
                ))
                .unwrap();
                let shown: Vec<String> =
                    app.screen().texts().iter().map(|t| t.to_string()).collect();
                let ways: Vec<&String> = shown
                    .iter()
                    .filter(|t| {
                        t.ends_with("inside each cell line")
                            || *t == "Every place with every other"
                            || t.ends_with(" over every cell line")
                    })
                    .collect();
                assert_eq!(ways.len(), 4 + usize::from(chosen), "{shown:?}");
                let page = frame(app, "id:measure-page");
                let right = page.origin.x.0 + page.size.width.0 - look::PANE_PAD_X;
                for way in &ways {
                    let at = frame(app, &format!("text:{way}"));
                    let end = at.origin.x.0 + at.size.width.0;
                    assert!(
                        end <= right + 0.5,
                        "{middle}: {way:?} ends at {end}, the page at {right}"
                    );
                    // On one line as in a window with all the room, or on more.
                    let whole = *sizes.entry(way.to_string()).or_insert(at.size);
                    assert!(
                        at.size.width.0 >= whole.width.0 - 0.5
                            || at.size.height.0 > whole.height.0 * 1.5,
                        "{middle}: {way:?} is cut: {at:?}, {whole:?} whole"
                    );
                }
                let last = format!("text:{}", ways.last().unwrap());
                app.press(&last).unwrap();
                app.wait_for_within(
                    "text:Two-way ANOVA with the experiment as a block without the interplay, then Dunnett’s test on the treatments",
                    Duration::from_secs(5),
                )
                .unwrap();
            });
        }
    }
}

/// Change… of each kind of table, the first test's name the longest it gets.
fn every_change_page() -> Vec<(&'static str, Drawn)> {
    use super::made_up as m;
    let phase4 = |text, reply| p4_drawn(text, "tables/made-up.tsv", true, Some(reply));
    let (psa, psa_facts, psa_outcome) = answered();
    let mut groups = Drawn::new(data(psa_facts), psa);
    groups.outcome = Some(psa_outcome);
    let (cells, several) = cytokines(true);
    let pairs = phase4(m::REMISSION_PAIRS, m::pairs_reply());
    let standard = xy_answered(m::IL6_ELISA, m::il6_elisa_reply(), ("Absorbance", ""));
    let pages = vec![
        ("groups side by side", groups),
        (
            "several measures",
            resulting(several, cells, &m::cytokines_reply()),
        ),
        ("two things varied", viable()),
        (
            "a curve",
            xy_answered(m::DOCETAXEL, m::docetaxel_reply(), ("Viability", "%")),
        ),
        ("a standard curve", standard),
        (
            "two measures",
            xy_answered(m::HBA1C, m::hba1c_reply(), ("Fasting glucose", "mg/dL")),
        ),
        ("time to an event", pairs),
        ("counts", phase4(m::CETUXIMAB, m::cetuximab_reply())),
    ];
    let opened = |(what, mut s): (&'static str, Drawn)| {
        let spec = s.outcome.as_ref().unwrap().spec.clone();
        s.panel = Panel::Choose(ChooseDraft {
            compare: spec.compare,
            compare_as: spec.compare_as,
            test: spec.test,
            pairs: Vec::new(),
            correction: None,
            inside: spec.inside,
            xy: s.d.facts.xy.is_some().then(super::XyDraft::default),
            survival: (s.d.facts.survival.as_ref()).map(|_| super::SurvivalDraft::default()),
            counts: (s.d.facts.counts.as_ref()).map(|_| super::CountsDraft::default()),
        });
        (what, s)
    };
    pages.into_iter().map(opened).collect()
}

/// Change… names the suggested test whole at every width of the page, for
/// every kind of table (Juanjose, 2026-12-27: its end was cut).
#[test]
fn the_suggested_tests_name_is_whole_on_every_change_page() {
    use crate::look;
    for (what, s) in every_change_page() {
        let mut whole = None;
        for middle in [2400.0_f32, 336.0, 420.0, 560.0, 700.0, 1000.0] {
            let mut s = s.clone();
            (s.d.middle, s.d.beside) = (middle, false);
            look_at(s, |app| {
                app.set_viewport(nsh_core::geometry::size(
                    px(middle + 2.0 * look::PANE_PAD_X),
                    px(1100.),
                ))
                .unwrap();
                let shown: Vec<String> =
                    app.screen().texts().iter().map(|t| t.to_string()).collect();
                let tag = shown.iter().position(|t| t == "Suggested").expect(what);
                let name = &shown[tag - 1];
                let page = frame(app, "id:measure-page");
                let right = page.origin.x.0 + page.size.width.0 - look::PANE_PAD_X;
                for part in [name.as_str(), "Suggested"] {
                    let at = frame(app, &format!("text:{part}"));
                    let end = at.origin.x.0 + at.size.width.0;
                    assert!(
                        end <= right - look::GAP_8 + 0.5,
                        "{what}, {middle}: {part:?} ends at {end}, the page at {right}"
                    );
                }
                // On as many lines as its words need: the box is never wider
                // than 780 points, so the longest name takes two at best.
                let at = frame(app, &format!("text:{name}")).size;
                let line = frame(app, "text:How Sandhill chose").size.height.0;
                let lines = (at.height.0 / line).round();
                let words = *whole.get_or_insert(at.width.0 * (lines - 1.0).max(1.0));
                assert!(
                    at.width.0 * lines >= words - 0.5,
                    "{what}, {middle}: {name:?} is cut: {at:?}, its words {words} long"
                );
            });
        }
    }
}

fn viable() -> Drawn {
    let (grid, mut f) = pasted(super::made_up::VIABLE);
    f.two_way.as_mut().unwrap().repeat_is = Some(Known::told(sandhill_proto::RepeatIs::Experiment));
    f.compare_as = sandhill_proto::CompareAs::Ratios;
    f.values_name = Some(Known::told("Viable cells after 5 days".into()));
    resulting(f, grid, &super::made_up::two_way_reply())
}

/// The table with its result, from the request the app makes of it.
fn resulting(f: MeasureFacts, grid: Grid, reply: &sandhill_proto::QuickResult) -> Drawn {
    let spec = spec::compare_spec("tables/made-up.tsv", &f, &grid, "0.1.0").expect("nothing waits");
    let outcome = Outcome::from_reply(spec, (f.clone(), grid.clone()), 1, reply).unwrap();
    let mut s = Drawn::new(data(f), grid);
    s.outcome = Some(outcome);
    s
}

/// Every kind of table has its numbers on its result's page, once: they are
/// changed there, since the page of the numbers alone is gone by then.
#[test]
fn every_results_page_has_the_numbers_it_was_made_from() {
    use super::made_up as m;
    let as_groups = |text: &str| {
        let (grid, mut f) = pasted(text);
        f.groups_picked = true;
        spec::follow(&mut f, &grid, &grid);
        f.one_row_is = Some(Known::told(f.one_row_is.unwrap().value));
        resulting(f, grid, &psa_reply())
    };
    let large: String = std::iter::once("\tVehicle\tR1881\tR1881 + Enza\n".to_string())
        .chain((1..=300).map(|n| format!("Sample {n}\t{n}.5\t{n}.7\t{n}.9\n")))
        .collect();
    let large = grid_of(&large);
    let large_facts = facts(&large, Some((OneRowIs::Sample, true)));
    let (psa, psa_facts, psa_outcome) = answered();
    let mut groups = Drawn::new(data(psa_facts), psa);
    groups.outcome = Some(psa_outcome);
    let (cells, several) = cytokines(true);
    let phase4 = |text, reply| p4_drawn(text, "tables/made-up.tsv", true, Some(reply));
    for (kind, s) in [
        ("groups side by side", groups),
        ("a large table", resulting(large_facts, large, &psa_reply())),
        ("two things varied", viable()),
        (
            "several measures",
            resulting(several, cells, &m::cytokines_reply()),
        ),
        (
            "a curve",
            xy_answered(m::DOCETAXEL, m::docetaxel_reply(), ("Viability", "%")),
        ),
        ("each dose a group", as_groups(m::VIABILITY4)),
        (
            "time to an event",
            phase4(m::REMISSION, m::remission_reply()),
        ),
        ("the times by group", as_groups(m::REMISSION)),
        ("counts", phase4(m::CETUXIMAB, m::cetuximab_reply())),
    ] {
        let texts = texts(s);
        let grids = texts.iter().filter(|t| *t == "typed in Sandhill").count();
        assert_eq!(grids, 1, "{kind}: {texts:?}");
        lacks(&texts, "Your numbers");
    }
}

/// What was picked, left out and typed in the table on a result's page is
/// still so after Script and Methods… and back.
#[test]
fn a_results_numbers_stay_as_they_were_through_another_page() {
    let (cells, several) = cytokines(true);
    let measures = resulting(several, cells, &super::made_up::cytokines_reply());
    for (kind, mut s, left, picked) in [
        (
            "two things varied",
            viable(),
            Pos::new(2, 3),
            Pos::new(3, 2),
        ),
        ("several measures", measures, Pos::new(2, 3), Pos::new(3, 4)),
    ] {
        s.grid.leave_out(left, "a bubble".into());
        look_at(s, |app| {
            press_cell(app, picked);
            app.press("id:measure-methods").unwrap();
            app.wait_for_within("text:Methods", Duration::from_secs(5))
                .unwrap();
            app.press("text:Done").unwrap();
            app.wait_for_within("id:measure-grid", Duration::from_secs(5))
                .unwrap();
            let grid = now().0;
            assert_eq!(grid.active, picked, "{kind}");
            assert_eq!(grid.left_out(left), Some("a bubble"), "{kind}");
        });
    }
}

#[test]
fn wells_and_a_gap_show_their_results_as_the_engine_gave_them() {
    let (grid, mut f) = pasted(super::made_up::LUCIFERASE);
    f.one_row_is = Some(Known::told(OneRowIs::Well));
    f.compare_as = sandhill_proto::CompareAs::Ratios;
    let spec = spec::compare_spec("tables/luciferase.tsv", &f, &grid, "0.1.0").unwrap();
    let outcome = Outcome::from_reply(
        spec,
        (f.clone(), grid.clone()),
        1,
        &super::made_up::wells_reply(),
    )
    .unwrap();
    let mut s = Drawn::new(data(f), grid);
    // One experiment without a group's wells: the model that ran instead.
    let mut gap = s.clone();
    let mut ran = outcome.clone();
    let words = "Exp 3 has no value for R1881. The mixed model uses every value there is, so Exp 3’s other values still count: 8 values from 3 experiments.";
    ran.result.checks.push(sandhill_proto::GroupCheck {
        kind: "gap_mixed".into(),
        level: "ok".into(),
        text: words.into(),
    });
    gap.outcome = Some(ran);
    let gap = texts(gap);
    let every =
        "Each experiment has every group, so the groups are compared inside each experiment.";
    has(&gap, words);
    lacks(&gap, every);
    s.outcome = Some(outcome);
    let wells = texts(s);
    has(&wells, every);
    assert!(
        wells
            .iter()
            .any(|t| t.starts_with("the wells averaged, then ANOVA")),
        "{wells:?}"
    );

    let (grid, mut f) = pasted(super::made_up::CRP);
    f.one_row_is = Some(Known::told(OneRowIs::Experiment));
    f.compare_as = sandhill_proto::CompareAs::Ratios;
    let spec = spec::compare_spec("tables/crp.tsv", &f, &grid, "0.1.0").unwrap();
    let outcome = Outcome::from_reply(
        spec,
        (f.clone(), grid.clone()),
        1,
        &super::made_up::gap_reply(),
    )
    .unwrap();
    let mut s = Drawn::new(data(f), grid);
    s.outcome = Some(outcome);
    let gap = texts(s);
    has(
        &gap,
        "Person 4 has no value for Day 7. The mixed model uses every value there is, so Person 4's other values still count: 17 values from 6 experiments.",
    );
    has(
        &gap,
        "With every value there, the mixed model gives the same answer as the ANOVA with the experiment as a block.",
    );
    assert!(
        gap.iter()
            .any(|t| t.starts_with("a mixed model with each experiment")),
        "{gap:?}"
    );
}

/// Samples that look typed more than once, in every kind of table that counts each:
/// the notes say so in R's words, and the footer says it short where it says any.
#[test]
fn samples_that_read_the_same_are_said_beside_the_numbers() {
    use super::made_up as m;
    let (grid, f, outcome) = answered();
    let mut experiments = Drawn::new(data(f), grid);
    experiments.outcome = Some(outcome);
    let (grid, mut f) = pasted(PSA);
    f.one_row_is = Some(Known::told(OneRowIs::Sample));
    let samples = resulting(f, grid, &m::psa_reply());
    let (grid, f) = cytokines(true);
    let measures = resulting(f, grid, &m::cytokines_reply());
    let line = xy_answered(m::HBA1C, m::hba1c_reply(), ("HbA1c", "%"));
    let followed = p4_drawn(
        m::REMISSION,
        "tables/made-up.tsv",
        true,
        Some(m::remission_reply()),
    );
    for (kind, mut s, footer) in [
        ("experiments", experiments, "experiments that read the same"),
        ("samples", samples, "samples that read the same"),
        ("several measures", measures, ""),
        ("two things varied", viable(), ""),
        ("a line", line, "rows that read the same"),
        ("people followed", followed, "rows that read the same"),
    ] {
        let words = format!("Rows 1 and 4 read exactly the same, as in {kind}.");
        let checks = &mut s.outcome.as_mut().unwrap().result.checks;
        checks.insert(
            0,
            sandhill_proto::GroupCheck {
                kind: "copies".into(),
                level: "warn".into(),
                text: words.clone(),
            },
        );
        let shown = texts(s);
        has(&shown, &words);
        assert!(
            shown
                .iter()
                .any(|t| t.contains(" warning") && t.contains(footer)),
            "{kind}: {shown:?}"
        );
    }
}

// ---- Phase 3: X and Y ---------------------------------------------------------------

/// A phase 3 drawing's table, answered as drawn, and its result as the
/// engine gave it on the same table.
fn xy_answered(text: &str, reply: sandhill_proto::QuickResult, values: (&str, &str)) -> Drawn {
    use sandhill_proto::XyRepeat;
    let (grid, mut f) = pasted(text);
    // Two measures of the same rows are X and Y when picked (`p3-line`).
    if f.xy.is_none() {
        f.xy = Some(super::xy::picked());
        spec::follow(&mut f, &Grid::new(3, 5), &grid);
    }
    let x = f.xy.as_mut().expect("read as X and Y");
    match x.kind {
        sandhill_proto::XyKind::Line => f.one_row_is = Some(Known::told(OneRowIs::Sample)),
        sandhill_proto::XyKind::Standard => {
            x.repeat_is = Some(Known::told(XyRepeat::Wells));
            x.dilution = Some(2.0);
        }
        sandhill_proto::XyKind::Curve => x.repeat_is = Some(Known::told(XyRepeat::Experiment)),
    }
    f.values_name = Some(Known::told(values.0.into()));
    f.unit = (!values.1.is_empty()).then(|| values.1.to_string());
    let spec = spec::compare_spec("tables/xy.tsv", &f, &grid, "0.1.0").expect("nothing waits");
    let outcome = Outcome::from_reply(spec, (f.clone(), grid.clone()), 1, &reply).unwrap();
    let mut s = Drawn::new(data(f), grid);
    s.outcome = Some(outcome);
    s
}

#[test]
fn an_x_and_y_table_reads_its_layout_and_asks_what_each_repeat_is() {
    let (grid, f) = pasted(super::made_up::DOCETAXEL);
    assert!(f.xy.is_some(), "{f:?}");
    let texts = texts(Drawn::new(data(f), grid));
    for want in [
        "Your numbers",
        "X and Y",
        "48 numbers: 8 doses in the first column, then 2 cell lines, each with 3 repeats side by side. A column of Y alone, with no repeats, is one series.",
        "What is each repeat?",
        "One experiment, with both cell lines in it",
        "Exp 1 to Exp 3 say which: a curve is fitted to each experiment, then the 3 put together, so n is 3. The cell lines are compared inside each experiment.",
        "A separate experiment each time, nothing shared",
        "Wells of one experiment",
        "Sandhill guesses the first because the repeats are named Exp 1 to Exp 3 under both cell lines.",
        "What each repeat is decides what n is and how the series are compared, and only you know it. Answer it under the table.",
        "X goes up in tenfold steps (0.1 to 300 nM): a dose, drawn on a tenfold axis. Dose and response, four numbers is the curve suggested; Change… has the others.",
        "Waiting for one answer: what each repeat is.",
        "Fit a Curve",
    ] {
        has(&texts, want);
    }
}

/// One curve through every value for each series is compared as a ratio:
/// the page speaks of no test and of no "1 experiments".
#[test]
fn one_curve_for_each_series_is_compared_without_a_test() {
    use super::made_up as m;
    let mut reply = m::docetaxel_reply();
    let xy = &mut reply.facts["xy"];
    xy["n"] = 1.into();
    for key in ["low", "high", "p", "p_adjusted"] {
        xy["comparisons"][0][key] = serde_json::Value::Null;
    }
    xy["comparisons"][0]["paired"] = false.into();
    xy["comparisons"][0]["n"] = 1.into();
    let why = "One curve through every value for each series: the IC50s are compared as a ratio alone, without an interval or a test.";
    let checks = reply.facts["checks"].as_array_mut().unwrap();
    checks.push(serde_json::json!({"kind": "compare", "level": "warn", "text": why}));
    let texts = texts(xy_answered(m::DOCETAXEL, reply, ("Viability", "%")));
    for want in [
        "A curve for each cell line, through all of its values: one curve each, so nothing tests how they differ.",
        "p (no test)",
        "—",
        "13 times",
        why,
        "2 cell lines, 1 curve each. 2 warnings: DU145’s bottom is not reached; no test between the curves.",
    ] {
        has(&texts, want);
    }
    assert!(
        !texts.iter().any(|t| t.contains("1 experiment")),
        "{texts:?}"
    );
}

/// Two series or more: the first line says how R compared them, which is
/// not what each repeat was said to be when they share no experiment.
#[test]
fn curves_are_said_to_be_compared_as_they_were() {
    use super::made_up as m;
    for (paired, how, head) in [
        (&[true][..], "compared inside each experiment", "paired"),
        (&[false], "compared as separate experiments", "separate"),
        (
            &[true, false],
            "compared inside each experiment where they share them, else as separate experiments",
            "paired or separate",
        ),
    ] {
        let mut reply = m::docetaxel_reply();
        let all = &mut reply.facts["xy"]["comparisons"];
        let one = all[0].clone();
        *all = paired
            .iter()
            .zip(["DU145", "22Rv1"])
            .map(|(p, name)| {
                let mut c = one.clone();
                c["paired"] = (*p).into();
                c["series"] = name.into();
                c
            })
            .collect();
        let texts = texts(xy_answered(m::DOCETAXEL, reply, ("Viability", "%")));
        has(
            &texts,
            &format!(
                "A curve for each cell line in each experiment, then each cell line's three put together; the cell lines {how}. One column is one experiment, so n is 3."
            ),
        );
        has(&texts, &format!("p ({head}, 3 experiments)"));
    }
}

/// Two cell lines are "both cell lines", three "every cell line", in the
/// question what each repeat is, its answers and What we know's.
#[test]
fn three_curves_are_every_cell_line_not_every_cell_lines() {
    use super::made_up as m;
    use sandhill_proto::{XyKind, XyRepeat};
    let four = m::three_lines().replace("Cell line", "");
    for (text, all, name) in [
        (m::DOCETAXEL.to_string(), "both cell lines", "Cell line"),
        (m::three_lines(), "every cell line", "Cell line"),
        (four, "every series", ""),
    ] {
        let (grid, f) = pasted(&text);
        let x = f.xy.clone().unwrap();
        assert_eq!(x.series_name, name);
        let shown = texts(Drawn::new(data(f.clone()), grid.clone()));
        has(&shown, &format!("One experiment, with {all} in it"));
        has(
            &shown,
            &format!(
                "Sandhill guesses the first because the repeats are named Exp 1 to Exp 3 under {all}."
            ),
        );
        let series = super::xy::counts(&grid, &f).unwrap().series;
        assert_eq!(
            super::xy::repeat_label(XyRepeat::Experiment, XyKind::Curve, &series, &x.series_name),
            format!("One experiment, with {all} in it")
        );
    }
}

/// The first sentence, the notes and the Methods name every curve and every
/// number that R compared, not the first pair's IC50 alone.
#[test]
fn every_curve_and_every_number_compared_is_named() {
    use super::made_up as m;
    let three = m::three_lines();
    let guess = "DU145 is still falling at 300 nM, so its bottom and its IC50 are a guess: see the warning.";
    let every = "3 experiments, each with every series: the";
    let once = "so a more sensitive day counts once.";
    for (table, reply, first, note, methods) in [
        (
            &*three,
            "three",
            "DU145 needs 13 times PC-3’s docetaxel for half its effect (95% interval 6.4 to 25, 3 experiments, p = 0.008 after Holm’s): IC50 36 nM against 2.9 nM. 22Rv1 needs 1.5 times PC-3’s (95% interval 0.77 to 3.0, 3 experiments, p = 0.12 after Holm’s): IC50 4.4 nM. By this test it cannot be told from PC-3’s.",
            "IC50s compared inside each experiment (a paired test on their logarithms),",
            [
                "for each of PC-3, DU145 and 22Rv1. ",
                "IC50s were compared inside each experiment (paired t-test on log10 IC50), as ratios with 95% intervals, with Holm’s adjustment. ",
            ],
        ),
        (
            m::DOCETAXEL,
            "every",
            "DU145 needs 13 times PC-3’s docetaxel for half its effect (95% interval 6.4 to 25, 3 experiments, p = 0.02 after Holm’s): IC50 36 nM against 2.9 nM. Of DU145’s top, bottom and slope, none can be told from PC-3’s after Holm’s.",
            "IC50s, tops, bottoms and slopes compared inside each experiment (a paired test, the IC50s on their logarithms),",
            [
                "for each of PC-3 and DU145. ",
                "IC50s, tops, bottoms and slopes were compared inside each experiment (paired t-tests, the IC50s on log10), the IC50s as ratios and the others as differences, with 95% intervals, with Holm’s adjustment. ",
            ],
        ),
    ] {
        let s = xy_answered(
            table,
            m::curves_reply(reply),
            ("Viability", "% of untreated"),
        );
        let shown = texts(s.clone());
        has(&shown, &format!("{first} {guess}"));
        has(&shown, &format!("{every} {note} {once}"));
        let mut s = s;
        s.panel = Panel::Methods;
        let shown = texts(s);
        for want in methods {
            assert!(shown.iter().any(|t| t.contains(want)), "{want}: {shown:?}");
        }
    }
    // Nothing compared: each curve's own IC50, and no word of a comparison.
    let named = ("Viability", "% of untreated");
    let mut s = xy_answered(&three, m::curves_reply("none"), named);
    let outcome = s.outcome.as_mut().unwrap();
    outcome.spec.xy.as_mut().unwrap().compare = Some("none".into());
    let shown = texts(s);
    let own = "Half of docetaxel’s effect is reached at 2.9 nM for PC-3 (95% interval 1.7 to 4.9, 3 experiments), 36 nM for DU145 (95% interval 23 to 58) and 4.4 nM for 22Rv1 (95% interval 2.4 to 8.0): the IC50s. They are not compared.";
    has(&shown, &format!("{own} {guess}"));
    let compared = |t: &&String| t.contains("compared") && !t.starts_with("Half of");
    assert_eq!(shown.iter().find(compared), None);
}

/// Several comparisons of curves: each named in its row, its p as tested
/// and after Holm's adjustment, as the methods say. One has nothing to
/// adjust, and neither has one beside a curve that could not be tested.
#[test]
fn several_curves_are_named_and_their_p_adjusted() {
    use super::made_up as m;
    let three = m::three_lines();
    let mut one_short = m::curves_reply("three");
    let short = &mut one_short.facts["xy"]["comparisons"][1];
    for (key, value) in [("p", None), ("p_adjusted", None), ("n", Some(1))] {
        short[key] = value.into();
    }
    short["paired"] = false.into();
    let holm = |t: &&String| t.contains("Holm");
    for (table, reply, wants, columns) in [
        (
            &*three,
            m::curves_reply("three"),
            &[
                "Ratio",
                "DU145 against PC-3",
                "13 times",
                "0.004",
                "0.008",
                "22Rv1 against PC-3",
                "1.5 times",
                "0.12",
                "p (paired, 3 experiments)",
            ][..],
            Some("p, 2 comparisons (Holm’s)"),
        ),
        (
            m::DOCETAXEL,
            m::curves_reply("every"),
            &[
                "DU145 against PC-3",
                "13 times",
                "0.004",
                "0.02",
                "Slope",
                "0.06",
                "0.18",
            ],
            Some("p, 4 comparisons (Holm’s)"),
        ),
        (
            m::DOCETAXEL,
            m::docetaxel_reply(),
            &["DU145 against PC-3", "13 times", "0.004"],
            None,
        ),
        (
            &three,
            one_short,
            &["22Rv1 against PC-3", "p (paired, 3 experiments)"],
            None,
        ),
    ] {
        let shown = texts(xy_answered(table, reply, ("Viability", "% of untreated")));
        for want in wants {
            has(&shown, want);
        }
        let heads: Vec<&String> = shown
            .iter()
            .filter(holm)
            .filter(|t| t.starts_with("p,"))
            .collect();
        assert_eq!(heads, columns.iter().collect::<Vec<_>>(), "{shown:#?}");
    }
}

#[test]
fn two_curves_show_their_numbers_their_comparison_and_the_guess() {
    use super::made_up as m;
    let texts = texts(xy_answered(
        m::DOCETAXEL,
        m::docetaxel_reply(),
        ("Viability", "% of untreated"),
    ));
    for want in [
        "Fit a curve",
        "A curve for each cell line in each experiment, then each cell line's three put together; the cell lines compared inside each experiment. One column is one experiment, so n is 3.",
        "DU145 needs 13 times PC-3’s docetaxel for half its effect (95% interval 6.4 to 25, 3 experiments, p = 0.004): IC50 36 nM against 2.9 nM. DU145 is still falling at 300 nM, so its bottom and its IC50 are a guess: see the warning.",
        "Dose and response, four numbers",
        "Viability by dose",
        "2.9 nM",
        "36 nM",
        "13.2% (a guess)",
        "DU145 against PC-3",
        "p (paired, 3 experiments)",
        "13 times",
        "6.4 to 25",
        "1 warning",
        "PC-3’s curve is flat at both ends inside your doses, so its top and bottom are measured, not guessed.",
        "2 cell lines, 3 curves each. 1 warning: DU145’s bottom is not reached.",
    ] {
        has(&texts, want);
    }
    assert!(
        texts.iter().any(|t| t.starts_with(
            "DU145 is still falling at 300 nM, your highest dose: its bottom is a guess"
        )),
        "{texts:?}"
    );
}

/// The same upside down: a curve that rises has its top at the highest doses,
/// and that end is the guess, in the table, the note, the advice and the
/// words at the foot.
#[test]
fn two_curves_that_rise_say_so_and_guess_their_top() {
    use super::made_up as m;
    let texts = texts(xy_answered(
        m::DOCETAXEL_KILLED,
        m::docetaxel_killed_reply(),
        ("Killed cells", "%"),
    ));
    for want in [
        "DU145 needs 13 times PC-3’s docetaxel for half its effect (95% interval 6.4 to 25, 3 experiments, p = 0.004): IC50 36 nM against 2.9 nM. DU145 is still rising at 300 nM, so its top and its IC50 are a guess: see the warning.",
        "80.7%",
        "86.8% (a guess)",
        "1.68%",
        "DU145 is still rising at 300 nM, your highest dose: its top is a guess (68 to 110%), and so is its IC50. Fix its top at 100 in Change… if enough drug has its full effect, or add higher doses.",
        "the right end of DU145’s curve. With its top unmeasured, one more dose could move its IC50 a lot; the others are held at both ends.",
        "2 cell lines, 3 curves each. 1 warning: DU145’s top is not reached.",
    ] {
        has(&texts, want);
    }
}

/// Values that tell no IC50, half-life or half-maximal X: none is on the page, which says why
/// in its place, and the figure's words speak of the values alone. Beside others,
/// it stands where it stands in the table, without a number. Where an older
/// Sandhill gave one, a box says to look at it again.
#[test]
fn values_without_a_response_show_no_ic50_and_say_why() {
    use super::made_up as m;
    let y = ("Viability", "% of untreated");
    let mrna = ("MYC mRNA", "% of time 0");
    let bound = ("Specific binding", "fmol/mg");
    let whys = [
        "they change by little more than they differ by chance",
        "they go up",
        "the curve through them changes by little more than they lie from it",
    ];
    let paper = "Inglese J et al. (2006), Quantitative high-throughput screening";
    for (table, which, values, wants, before, cited) in [
        (
            m::NO_EFFECT,
            "alone",
            y,
            &[
                "A curve was fitted, and it tells no IC50: the figure has the values alone.",
                "not given",
                "No IC50 is given. 1 warning: values that can’t tell an IC50.",
                "the dots, from the lowest dose to the highest: an IC50 can be told only where they change by much more than one dot differs from the next.",
            ][..],
            "An older Sandhill gave an IC50. Now there is none, for the reason below: look at any that you copied again.",
            true,
        ),
        (
            m::MRNA_UP,
            "up",
            mrna,
            &[
                "These values can’t tell a half-life: they go up, and a decay goes down. No half-life is given.",
                "A decay to a plateau was fitted, and it tells no half-life: the figure has the values alone.",
                "not given",
                "No half-life is given. 1 warning: values that can’t tell a half-life.",
            ],
            "An older Sandhill gave a half-life. Now there is none, for the reason below: look at any that you copied again.",
            false,
        ),
        (
            m::ONE_WITHOUT_EFFECT,
            "beside",
            y,
            &[
                "not given",
                "2.9 nM",
                "36 nM",
                "DU145 against PC-3",
                "3 cell lines, 3 curves each; 1 without an IC50. 2 warnings: values that can’t tell an IC50; DU145’s bottom is not reached.",
            ],
            "An older Sandhill gave an IC50 for PC-3 TxR. Now there is none, for the reason below: look at any that you copied again. The others are the ones from before, but their p after Holm’s adjustment can be smaller: fewer are compared.",
            true,
        ),
        (
            m::NO_BINDING,
            "level",
            bound,
            &[
                "A curve was fitted, and it tells no half-maximal X: the figure has the values alone.",
                "not given",
                "No half-maximal X is given. 1 warning: values that can’t tell a half-maximal X.",
                "the dots, from the lowest X to the highest: a half-maximal X can be told only where the curve through them, which starts at 0, rises by much more than a dot lies from it.",
            ],
            "An older Sandhill gave a plateau and a half-maximal X. Now there is none, for the reason below: look at any that you copied again.",
            true,
        ),
        (
            m::ONE_WITHOUT_BINDING,
            "mutant",
            bound,
            &[
                "not given",
                "0.30 nM",
                "1.0 nM",
                "D351Y against WT",
                "3 receptors, 3 curves each; 1 without a half-maximal X. 1 warning: values that can’t tell a half-maximal X.",
            ],
            "An older Sandhill gave a plateau and a half-maximal X for G521R. Now there is none, for the reason below: look at any that you copied again. The others are the ones from before, but their p after Holm’s adjustment can be smaller: fewer are compared.",
            true,
        ),
        // One experiment of three that goes the other way is named.
        (
            m::ONE_GOES_UP,
            "one",
            mrna,
            &[
                "These values can’t tell a half-life: in Exp 3 they go up, and a decay goes down. No half-life is given.",
                "A decay to a plateau was fitted, and it tells no half-life: the figure has the values alone.",
                "In Exp 3 the curve goes up, from 100 at the start to 114 at the end, and a decay goes down. So there is no half-life. In the mean of the experiments, how fast it goes up would count as a half-life. Look at Exp 3: whether its values are in the right column, and what was different in it. No experiment is left out by itself. Where the values only scatter, later times or the mean of more wells at each time show the decay.",
                "not given",
                "No half-life is given. 1 warning: values that can’t tell a half-life.",
                "the experiment that goes the other way, beside the others: a half-life can be told only where each of them goes the same way.",
            ],
            "An older Sandhill gave a half-life. Now there is none, for the reason below: look at any that you copied again.",
            false,
        ),
        (
            m::ONE_GOES_UP_AMONG,
            "among",
            mrna,
            &[
                "FOS’s half-life is 0.38 times JUN’s (95% interval 0.28 to 0.53, 3 experiments, p = 0.006): 1.3 h against 3.4 h. MYC’s values can’t tell a half-life: in Exp 3 they go up, and a decay goes down. No half-life is given for MYC, so it is not compared.",
                "not given",
                "FOS against JUN",
                "3 genes, 3 curves each; 1 without a half-life. 1 warning: values that can’t tell a half-life.",
            ],
            "An older Sandhill gave a half-life for MYC. Now there is none, for the reason below: look at any that you copied again. The others are the ones from before, but their p after Holm’s adjustment can be smaller: fewer are compared.",
            false,
        ),
    ] {
        let reply = match which {
            "one" | "among" => m::one_goes_up_reply(which),
            _ => m::no_response_reply(which),
        };
        let mut s = xy_answered(table, reply, values);
        // Sandhill suggests another curve for these: this one is the person's pick.
        let picked = match which {
            "up" => Some(sandhill_proto::CurveModel::Decay),
            "level" | "mutant" => Some(sandhill_proto::CurveModel::Saturating),
            _ => None,
        };
        if picked.is_some() {
            let spec = &mut s.outcome.as_mut().unwrap().spec;
            spec.xy.as_mut().unwrap().model = picked;
        }
        let shown = texts(s.clone());
        for want in wants {
            has(&shown, want);
        }
        let said = |t: &&String| whys.iter().any(|why| t.contains(why));
        assert!(shown.iter().any(|t| said(&t)), "{which}: {shown:#?}");
        assert_eq!(
            shown.iter().filter(|t| *t == "not given").count(),
            1,
            "{which}"
        );
        // The IC50 that these cells had: 0.22 nM, and its ratio to PC-3's.
        for gone in [
            "0.22 nM",
            "0.075",
            "PC-3 TxR against PC-3",
            " to 2.5",
            "G521R against WT",
            "MYC against JUN",
        ] {
            assert!(!shown.iter().any(|t| t.contains(gone)), "{which}: {gone}");
        }
        if which == "beside" {
            let place = |name: &str| shown.iter().position(|t| t == name).unwrap();
            assert!(place("PC-3") < place("PC-3 TxR") && place("PC-3 TxR") < place("DU145"));
        }
        lacks(&shown, before);
        s.d.facts.gave_amounts = true;
        let boxed = texts(s.clone());
        has(&boxed, before);
        s.panel = Panel::Methods;
        let shown = texts(s);
        assert_eq!(shown.iter().any(|t| t.contains(paper)), cited, "{which}");
    }
    // One that R fitted no curve to has no place, and moves no other.
    let mut reply = m::no_response_reply("beside");
    let params = reply.facts["xy"]["params"].as_array_mut().unwrap();
    params.retain(|p| p["series"] != "PC-3");
    let shown = texts(xy_answered(m::ONE_WITHOUT_EFFECT, reply, y));
    let place = |name: &str| shown.iter().rposition(|t| t == name).unwrap();
    assert!(place("PC-3 TxR") < place("DU145"), "{shown:#?}");
}

/// A half-maximal X beyond the highest X stays, and it and its plateau are said to be a
/// guess (Juanjose, 2026-12-30). A saturating curve speaks of X and its plateau, never
/// of doses, a top or an IC50, and a rise and a line in their own words too.
#[test]
fn each_curve_is_said_in_its_own_words() {
    use super::made_up as m;
    use sandhill_proto::CurveModel::{Line, LineLog, Rise, Saturating};
    let bound = ("Specific binding", "fmol/mg");
    let y = ("Viability", "% of untreated");
    let mrna = ("MYC mRNA", "% of time 0");
    let of_a_dose = ["dose", "IC50", "Top"];
    let of_a_decay = ["100", "to the floor", "above the curve", "Floor"];
    // The same without the guess: a reply of before, or X that go far enough.
    let inside = |which: &str| {
        let mut reply = m::weak_binding_reply(which);
        for p in reply.facts["xy"]["params"].as_array_mut().unwrap() {
            p["guess"] = "".into();
        }
        reply.facts["xy"]["guesses"] = serde_json::json!([]);
        (reply.facts["checks"].as_array_mut().unwrap()).retain(|c| c["kind"] != "end");
        reply
    };
    let further = "the right end of G400V’s curve. It doesn’t level off inside your X: one more, higher X could move its plateau and its half-maximal X a lot.";
    let levels = "whether the dots level off towards the highest X. A curve that is still far from its plateau there has a half-maximal X that one more, higher X could move.";
    let along = "whether the dots lie along the line from one end to the other. Where they bend away from it, one slope doesn’t describe them.";
    for (at, (table, reply, values, model, wants, not)) in [
        (
            m::WEAK_BESIDE_WT,
            m::weak_binding_reply("beside"),
            bound,
            Saturating,
            &[
                "G400V’s half-maximal X is 25 times WT’s (95% interval 11 to 55, 3 experiments, p = 0.003): 26 nM against 1.0 nM. G400V is still rising at 10 nM, so its plateau and its half-maximal X are a guess: see the warning.",
                "G400V is still rising at 10 nM, your highest X: its plateau is a guess (83 to 170 fmol/mg), and so is its half-maximal X, which lies beyond every X measured. Add higher X.",
                "Plateau",
                "Specific binding by estradiol",
                "120",
                "126 (a guess)",
                "1.0 nM",
                "26 nM (a guess)",
                "2 receptors, 3 curves each. 1 warning: G400V’s plateau is not reached.",
                further,
            ][..],
            &of_a_dose[..],
        ),
        (
            m::WEAK_BINDING,
            m::weak_binding_reply("alone"),
            bound,
            Saturating,
            &[
                "126 (a guess)",
                "82.9 to 169",
                "where it levels off, fmol/mg",
                "26 nM (a guess)",
                "12 to 55",
                "3 curves, one for each experiment, and their half-maximal X together. 1 warning: the plateau is not reached.",
            ],
            &of_a_dose,
        ),
        (
            m::WEAK_BESIDE_WT,
            inside("beside"),
            bound,
            Saturating,
            &["Plateau", "126", "26 nM", "2 receptors, 3 curves each.", levels],
            &["dose", "IC50", "Top", "(a guess)", "not reached"],
        ),
        (
            m::MYC_ACTD,
            m::myc_actd_reply(),
            mrna,
            Rise,
            &[
                "where it levels off, % of time 0",
                "at time 0, % of time 0",
                "the first values. A treatment takes a few minutes to act, so an early point below the curve is expected; a later one is not.",
            ],
            &of_a_decay,
        ),
        (m::MYC_ACTD, m::myc_actd_reply(), mrna, Line, &[along], &[]),
        (m::DOCETAXEL, m::docetaxel_reply(), y, LineLog, &[along], &[]),
    ]
    .into_iter()
    .enumerate()
    {
        let mut s = xy_answered(table, reply, values);
        let spec = &mut s.outcome.as_mut().unwrap().spec;
        spec.xy.as_mut().unwrap().model = Some(model);
        let result = texts(s);
        for want in wants {
            assert!(result.iter().any(|t| t == want), "{at}: lacks {want:?} in {result:#?}");
        }
        for unwanted in not {
            let has = |t: &&String| match *unwanted {
                "100" => t.contains("each experiment’s own 100"),
                word => t.contains(word),
            };
            assert_eq!(result.iter().find(has), None, "{at}: has {unwanted:?}");
        }
    }
}

#[test]
fn a_line_a_standard_curve_and_a_decay_show_their_own_tables() {
    use super::made_up as m;
    let line = texts(xy_answered(m::HBA1C, m::hba1c_reply(), ("HbA1c", "%")));
    for want in [
        "Fit a line",
        "24 people, one row each: how HbA1c goes with mean glucose. A straight line says how much one changes with the other; the correlation says how closely they go together.",
        "0.64 points per mmol/L",
        "0.57 to 0.70",
        "Pearson’s r",
        "how close the dots lie to a line; p < 0.0001",
        "No one person moves the line: left out in turn, the slope stays between 0.61 and 0.65.",
        "The dots follow the line: what is left over shows no bend, and spreads alike along it.",
        "A line and a correlation, 24 people.",
    ] {
        has(&line, want);
    }
    // A line has no curve's numbers.
    lacks(&line, "Top");

    let elisa = texts(xy_answered(
        m::IL6_ELISA,
        m::il6_elisa_reply(),
        ("Absorbance at 450 nm", ""),
    ));
    for want in [
        "Read off a standard curve",
        "6 of the 8 samples are inside the standards and read off the curve. Patient 3 is below the lowest standard (under 6.25 pg/mL in the sample). Patient 7 is above the highest: dilute it more and run it again.",
        "Standard curve, four numbers",
        "In the sample (× 2)",
        "below 3.125",
        "under 6.25",
        "over 800: dilute more",
        // One in the flat end: its range beside it, within the standards.
        "9.25 (<6.25 to 17)",
        "41.1",
        "Patient 5 may be more than 20% off: its 95% range stands beside it. An amount near the middle of the curve is known best.",
        "Patient 3 is below the lowest standard: under 3.125 pg/mL on the plate, 6.25 in the sample. It is said as that, never as 0.",
        "Each standard read back from the curve is 95 to 113% of what it is: inside 80 to 120% (75 to 125% at the lowest).",
        "8 samples, 6 read off. 2 warnings: samples outside the standards.",
    ] {
        has(&elisa, want);
    }
    lacks(&elisa, "Top");
    // Standards that can't tell a low amount from a high one: the
    // page says why, gives no amount and asks no sample to be diluted.
    for (table, which, line, ends) in [
        (
            m::FLAT_ELISA,
            "flat",
            "A four-number curve",
            "3.125 and 400 pg/mL",
        ),
        (m::FLAT_BCA, "line", "A straight line", "25 and 200 µg/mL"),
    ] {
        let page = texts(xy_answered(
            table,
            m::standard_curves_reply(which),
            ("Absorbance", ""),
        ));
        let rows = if which == "flat" { 6 } else { 3 };
        for want in [
            &format!(
                "These standards can’t tell a low amount from a high one: nowhere between {ends} is an amount known to within 20%. No sample was read off."
            ),
            &format!(
                "{line} through the standards. No sample's absorbance is read off it. Rows with no {} are the samples.",
                if which == "flat" { "IL-6" } else { "BSA" }
            ),
            "not read off",
            &format!(
                "{rows} samples, 0 read off. 2 warnings: the standards can’t tell a low amount from a high one; a standard read back off its value."
            ),
        ] {
            has(&page, want);
        }
        let marked = page.iter().filter(|t| *t == "not read off").count();
        assert_eq!(marked, 2 * rows, "{page:#?}");
        for never in ["ilute", "read off the curve", "NA%", "on a straight line"] {
            assert!(
                !page.iter().any(|t| t.contains(never)),
                "{never}: {page:#?}"
            );
        }
    }
    let few = texts(xy_answered(
        m::FEW_STANDARDS,
        m::standard_curves_reply("few"),
        ("Absorbance", ""),
    ));
    for want in [
        "2 of the 2 samples are inside the standards and read off the curve. With so few standards, how well the amounts are known can’t be checked.",
        "The curve has as many numbers as there are standards’ wells (4), so it meets each of them whatever they are, and how well an amount is known can’t be checked. Add standards, or a second well of each.",
        "2 samples, 2 read off. 1 warning: too few standards to check the amounts by.",
    ] {
        has(&few, want);
    }
    // The same with each reading typed twice: the reminder, and the amounts.
    let copies = texts(xy_answered(
        m::TYPED_TWICE,
        m::standard_curves_reply("copies"),
        ("Absorbance", ""),
    ));
    for want in [
        "2 of the 2 samples are inside the standards and read off the curve.",
        "Every standard’s wells read exactly the same, as when one reading is typed more than once. Each counts as a well of its own, so the plate looks more exact than it is. If they are copies, type each reading once.",
        "2 samples, 2 read off. 1 warning: standards whose wells all read the same.",
    ] {
        has(&copies, want);
    }
    // The samples' alone, and one experiment of a curve: beside the numbers.
    for (table, which, values, wants) in [
        (
            m::SAMPLES_COPIED,
            "samples",
            ("Absorbance", ""),
            [
                "4 of the 4 samples are inside the standards and read off the curve.",
                "Every sample’s wells read exactly the same, as when one reading is typed more than once. Each counts as a well of its own, so the amounts look more exact than they are. If they are copies, type each reading once.",
                "4 samples, 4 read off. 1 warning: samples whose wells all read the same.",
            ],
        ),
        (
            m::ONE_COPIED,
            "experiments",
            ("Viability", "% of untreated"),
            [
                "2.3 nM",
                "In PC-3, Exp 1, Exp 2 and Exp 3 read exactly the same at every dose, as when one experiment is typed more than once. Each counts as an experiment of its own, so the 95% interval comes out too narrow. If they are copies, type the experiment once.",
                "2 cell lines, 3 curves each. 2 warnings: experiments that read the same; DU145’s bottom is not reached.",
            ],
        ),
    ] {
        let shown = texts(xy_answered(table, m::typed_twice_reply(which), values));
        for want in wants {
            has(&shown, want);
        }
    }
    // A blank that two standards read no higher than: beside the amounts that
    // it takes in, each one's range kept.
    let blank = texts(xy_answered(
        m::HIGH_BLANK,
        m::standard_curves_reply("blank"),
        ("Absorbance", ""),
    ));
    for want in [
        "6 of the 8 samples are inside the standards and read off the curve. Patient 3 is below the lowest standard (under 6.25 pg/mL in the sample). Patient 7 is above the highest: dilute it more and run it again. Patient 5 can’t be told from the blank.",
        "9.25 (<6.25 to 17), like the blank",
        "The blank isn’t below every standard: its 2 wells read 0.121 on average, 0.129 with 2 SDs added, and the standards at 3.125 and 6.25 pg/mL read no higher. A sample of 6.69 pg/mL or less on the plate (13.4 in the sample) can’t be told from the blank: don’t trust the amount of Patient 5.",
        "8 samples, 6 read off. 3 warnings: samples outside the standards; a blank that reads like a standard.",
    ] {
        has(&blank, want);
    }
    let marked = blank.iter().filter(|t| t.ends_with(", like the blank"));
    assert_eq!(marked.count(), 1);
    // The blank (IL-6 = 0) is not one of the standards (`p3-standard-curve`).
    let (grid, f) = pasted(m::IL6_ELISA);
    let c = super::xy::counts(&grid, &f).unwrap();
    assert_eq!((c.xs, c.unknowns), (8, 8));

    let myc = texts(xy_answered(
        m::MYC_ACTD,
        m::myc_actd_reply(),
        ("MYC mRNA", "% of time 0"),
    ));
    for want in [
        "A decay to a plateau for each experiment, then the three put together. One column is one experiment, so n is 3.",
        "MYC mRNA halves every 22 min (95% interval 20 to 25, 3 experiments), falling to a floor of 6.1%.",
        "Decay to a plateau",
        "Half-life",
        "22 min",
        "Floor",
        "6.1%",
        "Start",
        "100%",
        "3 curves, one for each experiment, and their half-life together.",
    ] {
        has(&myc, want);
    }
}

#[test]
fn change_offers_the_curves_that_fit_and_says_why_others_do_not() {
    use super::made_up as m;
    let mut s = xy_answered(
        m::DOCETAXEL,
        m::docetaxel_reply(),
        ("Viability", "% of untreated"),
    );
    let spec = s.outcome.as_ref().unwrap().spec.clone();
    s.panel = Panel::Choose(ChooseDraft {
        compare: spec.compare,
        compare_as: spec.compare_as,
        test: spec.test,
        pairs: spec.pairs.clone(),
        correction: spec.correction.clone(),
        inside: spec.inside,
        xy: Some(super::XyDraft {
            combine: "each".into(),
            compare: "ic50".into(),
            ..Default::default()
        }),
        survival: None,
        counts: None,
    });
    // The reasons follow what is compared.
    for (compare, why) in [
        (
            "ic50",
            "• Every series in each experiment, so their IC50s are compared inside each experiment.",
        ),
        (
            "all",
            "• Every series in each experiment, so all their numbers are compared inside each experiment.",
        ),
        (
            "none",
            "• Nothing is compared: each series gives its own IC50 with its interval.",
        ),
    ] {
        let mut s = s.clone();
        if let Panel::Choose(d) = &mut s.panel {
            d.xy.as_mut().unwrap().compare = compare.into();
        }
        has(&texts(s), why);
    }
    let texts = texts(s);
    for want in [
        "Fit a curve: the curve",
        "Each experiment, then put together",
        "One curve through every value",
        "Fitted",
        "Fixed at 0",
        "Fixed at…",
        "The IC50s",
        "Every number",
        "Dose and response, four numbers",
        "Suggested",
        "Other curves that fit",
        "Dose and response, three numbers (slope fixed at 1)",
        "Dose and response, five numbers (one side steeper than the other)",
        "Curves that do not fit, and why",
        "A standard curve, with unknowns read off",
        "Nothing changes until you choose.",
        "Use This Curve",
    ] {
        has(&texts, want);
    }
}

/// Change… of X and Y offers and says only what R does with the choice: a
/// straight line has no IC50s to compare, and one curve through every value
/// is no longer a fit for each experiment (Juanjose, 2026-12-27).
#[test]
fn change_of_x_and_y_says_what_the_choice_does() {
    use super::made_up as m;
    use sandhill_proto::CurveModel;
    let dose = || {
        xy_answered(
            m::DOCETAXEL,
            m::docetaxel_reply(),
            ("Viability", "% of untreated"),
        )
    };
    let one_dose = || {
        xy_answered(
            m::ENZA_DOSE,
            m::enza_dose_reply(),
            ("Viability", "% of untreated"),
        )
    };
    let time = || {
        xy_answered(
            m::MYC_ACTD,
            m::myc_actd_reply(),
            ("MYC mRNA", "% of time 0"),
        )
    };
    let each = "• Each repeat is one experiment, so a curve is fitted to each and the IC50s are put together on the log scale.";
    let one = "• One curve goes through every value of every experiment at once: its IC50 and the interval come from that one fit.";
    let compared =
        "• Every series in each experiment, so their IC50s are compared inside each experiment.";
    let untested = "• One curve for each series, so their IC50s are compared without a test.";
    let each_time =
        "• Each experiment fitted on its own; the half-life put together on the log scale.";
    let one_time = "• One curve goes through every value of every experiment at once: the half-life and its interval come from that one fit.";
    type Table<'a> = (
        Drawn,
        Option<CurveModel>,
        &'a str,
        &'a [&'a str],
        &'a [&'a str],
    );
    let wells = || {
        let mut s = one_dose();
        s.d.facts.xy.as_mut().unwrap().repeat_is =
            Some(Known::told(sandhill_proto::XyRepeat::Wells));
        s
    };
    let binding = || {
        xy_answered(
            m::WEAK_BESIDE_WT,
            m::weak_binding_reply("beside"),
            ("Specific binding", "fmol/mg"),
        )
    };
    let rows: [Table; 10] = [
        // Each curve's ends and number are named as in its result.
        (
            binding(),
            Some(CurveModel::Saturating),
            "each",
            &[
                "Plateau",
                "The half-maximal X values",
                "Plateau: where the curve levels off. Half-maximal X: the X where it reaches half its plateau. Fixed: a number you give, not fitted.",
            ],
            &["Top", "The IC50s"],
        ),
        (
            time(),
            Some(CurveModel::Rise),
            "each",
            &[
                "Start",
                "Plateau",
                "Half-life: the time to go halfway to where the curve levels off. Floor and plateau: where it levels off. Fixed: a number you give, not fitted.",
            ],
            &["Top", "Bottom", "Floor"],
        ),
        // R averages the wells of one experiment whichever is picked.
        (
            wells(),
            None,
            "one",
            &[
                "• Each repeat is a well of one experiment, so the wells are averaged at each dose and one curve is fitted.",
                "• One series: its IC50 with its interval from the fit.",
            ],
            &[one, each],
        ),
        (
            dose(),
            None,
            "each",
            &["The IC50s", each, compared],
            &[one, untested],
        ),
        (
            dose(),
            None,
            "one",
            &["The IC50s", one, untested],
            &[each, compared],
        ),
        (
            dose(),
            Some(CurveModel::LineLog),
            "each",
            &[each],
            &["The IC50s", "Every number", "Nothing"],
        ),
        (
            one_dose(),
            None,
            "one",
            &[
                one,
                "• One series: its IC50 with its interval from the fit.",
            ],
            &[
                each,
                "• One series: its IC50 with its interval from the experiments.",
            ],
        ),
        (one_dose(), None, "each", &[each], &[one]),
        (
            time(),
            None,
            "each",
            &[each_time, "Floor", "Start"],
            &[one_time, "Plateau", "Top"],
        ),
        (time(), None, "one", &[one_time], &[each_time]),
    ];
    for (at, (mut s, curve, combine, shown, not)) in rows.into_iter().enumerate() {
        let spec = s.outcome.as_ref().unwrap().spec.clone();
        s.panel = Panel::Choose(ChooseDraft {
            compare: spec.compare,
            compare_as: spec.compare_as,
            test: spec.test,
            pairs: Vec::new(),
            correction: None,
            inside: None,
            xy: Some(super::XyDraft {
                curve,
                combine: combine.into(),
                compare: "ic50".into(),
                ..Default::default()
            }),
            survival: None,
            counts: None,
        });
        let texts = texts(s);
        for want in shown {
            assert!(
                texts.iter().any(|t| t == want),
                "{at}: lacks {want:?} in {texts:#?}"
            );
        }
        for unwanted in not {
            assert!(
                !texts.iter().any(|t| t == unwanted),
                "{at}: has {unwanted:?}"
            );
        }
    }
}

/// Change… names the curve that Sandhill suggested for this table, never
/// the first of its list, and pressing it gives that curve back after
/// another was picked.
#[test]
fn change_names_and_gives_back_the_curve_suggested() {
    use super::made_up as m;
    use sandhill_proto::CurveModel;
    let first = |text: &str, rows: usize| -> String {
        text.lines()
            .take(rows + 1)
            .map(|l| format!("{l}\n"))
            .collect()
    };
    let rise = "Minutes after dexamethasone\tExp 1\tExp 2\tExp 3\n0\t1\t1.1\t0.9\n15\t2.4\t2.6\t2.5\n30\t3.6\t3.4\t3.7\n60\t4.6\t4.8\t4.5\n120\t5.1\t5.2\t4.9\n";
    let few_doses = first(m::ENZA_DOSE, 5);
    type Row<'a> = (
        &'a str,
        sandhill_proto::QuickResult,
        CurveModel,
        CurveModel,
        &'a str,
    );
    let rows: [Row; 5] = [
        (
            m::FLAT_BCA,
            m::standard_curves_reply("line"),
            CurveModel::StandardLine,
            CurveModel::Standard4,
            "• The standards span less than 30-fold, too little for an S on the tenfold axis, so the line is suggested.",
        ),
        (
            m::IL6_ELISA,
            m::il6_elisa_reply(),
            CurveModel::Standard4,
            CurveModel::StandardLine,
            "• The standards lie on no straight line and span 30-fold or more, so four numbers are suggested: an S on the tenfold axis.",
        ),
        (
            &few_doses,
            m::enza_dose_reply(),
            CurveModel::Dose3,
            CurveModel::Dose4,
            "• X is a dose in tenfold steps, with too few doses to tell how steep the curve is: a top, a bottom and the IC50 between them, at the usual steepness.",
        ),
        (
            m::ENZA_DOSE,
            m::enza_dose_reply(),
            CurveModel::Dose4,
            CurveModel::Dose3,
            "• X is a dose in tenfold steps, and Y goes from one flat end towards another: a top, a bottom, the IC50 between them and how steep it is.",
        ),
        (
            rise,
            m::myc_actd_reply(),
            CurveModel::Rise,
            CurveModel::Decay,
            "• X is a time, so the curve is a decay or a rise, not dose and response.",
        ),
    ];
    for (table, reply, suggested, other, why) in rows {
        let mut s = xy_answered(table, reply, ("Signal", ""));
        let spec = s.outcome.as_ref().unwrap().spec.clone();
        // The other curve was picked and used before.
        s.panel = Panel::Choose(ChooseDraft {
            compare: spec.compare,
            compare_as: spec.compare_as,
            test: spec.test,
            pairs: Vec::new(),
            correction: None,
            inside: None,
            xy: Some(super::XyDraft {
                curve: Some(other),
                ..Default::default()
            }),
            survival: None,
            counts: None,
        });
        let texts = texts(s.clone());
        let tag = texts.iter().position(|t| t == "Suggested").expect("a tag");
        assert_eq!(texts[tag - 1], suggested.label(), "{table}");
        has(&texts, why);
        let others = texts.iter().position(|t| t == "Other curves that fit");
        let offered = &texts[others.expect("the others")..];
        assert!(offered.iter().any(|t| t == other.label()), "{offered:#?}");
        assert!(
            !offered.iter().any(|t| t == suggested.label()),
            "{offered:#?}"
        );
        let used = look_at(s, |app| {
            app.press("id:measure-xy-suggested").unwrap();
            app.press("id:measure-use-test").unwrap();
            USED.lock().unwrap().clone().expect("the draft")
        });
        assert_eq!(used.xy.unwrap().curve, Some(suggested), "{table}");
    }
}

/// The weights of a standard curve: said over the results, picked in Change…
/// for four numbers alone, and an older curve's kept until the person says.
#[test]
fn a_standard_curve_says_and_offers_its_weights() {
    use super::made_up as m;
    use sandhill_proto::{CurveModel, CurveWeights};
    let zero = m::IL6_BEADS.replace("61\t63.6", "0\t63.6");
    for (table, which, says) in [
        (
            m::IL6_BEADS,
            "beads",
            &[
                "A four-number curve, weighted by 1/Y², through the standards, then each sample's fluorescence read off it",
                "The curve is weighted by 1/Y²: the standards read up to 30,800, above 10, so they are taken for fluorescence or luminescence, which scatter more the higher they read. If they are absorbance in thousandths (2,500 for 2.5), pick “Every well the same” in Change….",
            ][..],
        ),
        (
            m::IL6_BEADS,
            "before",
            &[
                "A four-number curve through the standards, then each sample's fluorescence read off it",
                "Every well weighs the same, so the high readings decide the curve and the low amounts are the least sure. The standards read up to 30,800, as fluorescence or luminescence does: Automatic in Change… weights them by 1/Y².",
            ],
        ),
        (
            &zero,
            "zero",
            &[
                "A four-number curve through the standards, then each sample's fluorescence read off it",
                "The curve could not be weighted by 1/Y²: Standard 8 reads 0 or below. Every well weighs the same instead, so the low amounts are less sure.",
                "3 samples, 3 read off. 3 warnings: a standard read back off its value; a blank that reads like a standard; the curve could not be weighted.",
            ],
        ),
    ] {
        let s = xy_answered(table, m::standard_curves_reply(which), ("Fluorescence", ""));
        let page = texts(s);
        for want in says {
            assert!(
                page.iter().any(|t| t.contains(want)),
                "{which}: {want}: {page:#?}"
            );
        }
        lacks(&page, "Worked out the way it was before");
    }

    // Change…: for four numbers, each of them reaches the draft.
    let offered = |table: &str, which: &str, curve: Option<CurveModel>| {
        let mut s = xy_answered(table, m::standard_curves_reply(which), ("Signal", ""));
        let spec = s.outcome.as_ref().unwrap().spec.clone();
        s.panel = Panel::Choose(ChooseDraft {
            compare: spec.compare,
            compare_as: spec.compare_as,
            test: spec.test,
            pairs: Vec::new(),
            correction: None,
            inside: None,
            xy: Some(super::XyDraft {
                curve,
                ..Default::default()
            }),
            survival: None,
            counts: None,
        });
        s
    };
    let same = "Every well the same (as before)";
    has(&texts(offered(m::IL6_BEADS, "beads", None)), same);
    let line = Some(CurveModel::StandardLine);
    lacks(&texts(offered(m::IL6_BEADS, "beads", line)), same);
    lacks(&texts(offered(m::FLAT_BCA, "line", None)), same);
    // What Automatic does is read whole, on as many lines as it takes.
    look_at(offered(m::IL6_BEADS, "beads", None), |app| {
        let page = frame(app, "id:measure-page");
        let said = frame(app, "id:measure-weights-said");
        let line = frame(app, "text:How Sandhill chose").size.height.0;
        let right = page.origin.x.0 + page.size.width.0 - crate::look::PANE_PAD_X;
        assert!(
            said.origin.x.0 + said.size.width.0 <= right + 0.5,
            "{said:?}"
        );
        assert!(said.size.height.0 > 1.5 * line, "on one line: {said:?}");
    });
    for (pill, by) in [
        (same, CurveWeights::Equal),
        ("1/Y", CurveWeights::OverY),
        ("1/Y²", CurveWeights::OverYSquared),
        ("Automatic", CurveWeights::Auto),
    ] {
        let used = look_at(offered(m::IL6_BEADS, "beads", None), |app| {
            app.press("text:1/Y²").unwrap();
            app.press(&format!("text:{pill}")).unwrap();
            app.press("id:measure-use-test").unwrap();
            USED.lock().unwrap().clone().expect("the draft")
        });
        assert_eq!(used.xy.unwrap().weights, by, "{pill}");
    }

    // One from before: its box over the results, and its two answers.
    let mut older = xy_answered(
        m::IL6_BEADS,
        m::standard_curves_reply("before"),
        ("Fluorescence", ""),
    );
    let as_made = Some(Known::found(CurveWeights::Equal));
    older.d.facts.xy.as_mut().unwrap().weights = as_made;
    let page = texts(older.clone());
    has(&page, "Worked out the way it was before");
    has(&page, super::words::WEIGHS_AS_BEFORE);
    // Of standards that give no amount any more, it doesn't say that they are
    // the ones from before.
    let mut none = older.clone();
    none.outcome = xy_answered(m::FLAT_ELISA, m::standard_curves_reply("flat"), ("", "")).outcome;
    let page = texts(none);
    has(&page, super::words::WEIGHS_AS_BEFORE_NONE);
    lacks(&page, super::words::WEIGHS_AS_BEFORE);
    // Amounts that an older Sandhill gave and this one withholds.
    for (reply, withheld) in [("flat", true), ("beads", false)] {
        let answer = m::standard_curves_reply(reply);
        let mut gave = xy_answered(m::IL6_BEADS, answer, ("Fluorescence", ""));
        lacks(&texts(gave.clone()), super::words::GAVE_AMOUNTS);
        gave.d.facts.gave_amounts = true;
        let page = texts(gave);
        assert_eq!(
            page.iter().any(|t| t == super::words::GAVE_AMOUNTS),
            withheld,
            "{reply}"
        );
    }
    let pressed = look_at(older, |app| {
        app.press("id:measure-weigh").unwrap();
        app.press("id:measure-weigh-as-before").unwrap();
        CALLS.lock().unwrap().clone()
    });
    assert_eq!(pressed, ["weights Auto", "weights Equal"]);
}

#[test]
fn options_on_a_curve_offer_only_what_its_figure_takes() {
    use super::made_up as m;
    let mut s = xy_answered(
        m::DOCETAXEL,
        m::docetaxel_reply(),
        ("Viability", "% of untreated"),
    );
    let options = s.outcome.as_ref().unwrap().spec.options.clone();
    s.options = Some(OptionsDraft::new(options));
    let texts = texts(s);
    for want in [
        "Colours", "Dot size", "Axis", "Name", "Text", "Title", "Caption",
    ] {
        has(&texts, want);
    }
    for unwanted in [
        "Kind",
        "Bars",
        "Middle and spread",
        "Marks over the groups",
        "Scale",
        "Groups",
    ] {
        lacks(&texts, unwanted);
    }
}

#[test]
fn script_and_methods_for_a_curve_say_what_was_fitted() {
    use super::made_up as m;
    let mut s = xy_answered(
        m::DOCETAXEL,
        m::docetaxel_reply(),
        ("Viability", "% of untreated"),
    );
    s.panel = Panel::Methods;
    let texts = texts(s);
    has(&texts, "Script and methods · Fit a curve");
    has(
        &texts,
        "Viability was measured at 8 doses of docetaxel, 0.1 to 300 nM, in 3 independent experiments, for each of PC-3 and DU145. A four-parameter logistic curve (top, bottom, IC50 and slope) was fitted by least squares (R’s nls) to each experiment, and each number put together across the experiments as a mean with its 95% interval (the IC50 on the log scale). IC50s were compared inside each experiment (paired t-test on log10 IC50), as ratios with 95% intervals. R 4.6.2; ggplot2 4.0.5; Sandhill 0.1.0.",
    );
    assert!(
        texts
            .iter()
            .any(|t| t.contains("Bates DM, Watts DG (1988)") && !t.contains("Dunnett")),
        "{texts:?}"
    );
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with("# Fit a curve, as Sandhill ran it") && t.contains("fit_xy(")),
        "{texts:?}"
    );
}

#[test]
fn new_tables_x_and_y_card_lays_the_table_out_for_x_and_y() {
    let grid = Grid::new(3, 5);
    let f = MeasureFacts::new(Vec::new(), true, true);
    look_at(Drawn::new(data(f), grid), |app| {
        app.press("id:measure-layout-xy").unwrap();
    });
    assert_eq!(calls(), ["xy layout"]);
}

/// The line over an empty grid names the card picked and says how its own
/// grid is filled in.
#[test]
fn the_line_under_the_cards_is_the_picked_cards() {
    use super::layouts::{self, Layout};
    for (on, name, how) in [
        (
            Layout::Groups,
            "Groups side by side",
            "Name the groups in the top row. A row’s name (an experiment, a person) is optional.",
        ),
        (
            Layout::TwoWay,
            "Two things varied",
            "Name the columns’ groups in the top row, the same name over each of its repeats, and the repeats in the row under it. The rows’ groups go in the first column.",
        ),
        (
            Layout::Xy,
            "X and Y",
            "Type X in the first column and each repeat’s Y in the columns after it. The top row names them.",
        ),
        (
            Layout::Survival,
            "Time to an event",
            "Type one person a row: the time they were followed, 1 if the event happened or 0 if not, and their group. A row’s name is optional.",
        ),
        (
            Layout::Counts,
            "Counts",
            "Name the groups in the first column and the outcomes in the top row, and type how many fell in each box.",
        ),
    ] {
        let grid = layouts::start(on);
        let mut f = MeasureFacts::new(Vec::new(), true, true);
        layouts::pick(&mut f, &grid, on);
        spec::follow(&mut f, &Grid::new(3, 5), &grid);
        let shown = texts(Drawn::new(data(f), grid));
        assert!(shown.iter().any(|t| t == "New table"), "{shown:#?}");
        // On its card, and again before its own words.
        let at = shown
            .iter()
            .position(|t| t == how)
            .unwrap_or_else(|| panic!("{how} in {shown:#?}"));
        assert_eq!(shown[at - 1], name);
        let top = "Name the groups in the top row.";
        let others = shown.iter().filter(|t| t.starts_with(top)).count();
        assert_eq!(others, usize::from(on == Layout::Groups), "{name}");
    }
}

/// Every other card lays an empty table out again, from any of them.
#[test]
fn every_card_of_an_empty_table_leads_to_the_others() {
    use super::layouts::{self, Layout};
    let cards = [
        (Layout::Groups, "groups", "groups layout"),
        (Layout::TwoWay, "two-way", "two way layout"),
        (Layout::Xy, "xy", "xy layout"),
        (Layout::Survival, "survival", "survival layout"),
        (Layout::Counts, "counts", "counts layout"),
    ];
    for (on, ..) in cards {
        let grid = layouts::start(on);
        let mut f = MeasureFacts::new(Vec::new(), true, true);
        layouts::pick(&mut f, &grid, on);
        spec::follow(&mut f, &Grid::new(3, 5), &grid);
        look_at(Drawn::new(data(f), grid), |app| {
            for (to, card, _) in cards {
                let pressed = app.press(&format!("id:measure-layout-{card}")).is_ok();
                assert_eq!(pressed, to != on, "{on:?}: {card}");
            }
        });
        let others = cards.iter().filter(|c| c.0 != on).map(|c| c.2);
        assert_eq!(calls(), others.collect::<Vec<_>>(), "{on:?}");
    }
}

// ---- Phase 4: time to an event, and counts ------------------------------------------

/// A phase 4 drawing's table as pasted, its one question answered when
/// `answered`, and its result as the engine gave it on the app's own
/// request (`made_up_replies/p4-*.json`).
fn p4_drawn(
    text: &str,
    file: &str,
    answered: bool,
    reply: Option<sandhill_proto::QuickResult>,
) -> Drawn {
    let (grid, mut f) = pasted(text);
    if answered {
        if let Some(s) = f.survival.as_mut() {
            s.event_value = Some(Known::told("1".into()));
        }
        if let Some(c) = f.counts.as_mut() {
            c.each_is = Some(Known::told(sandhill_proto::CountIs::Person));
        }
    }
    if f.counts.is_some() {
        f.values_name = Some(Known::told("Organoid lines".into()));
        // Phase 4's drawings came after what the numbers are (Q1212).
        f.numbers = Some(Known::told(sandhill_proto::NumbersAre::Counts));
    }
    let stem = spec::stem(file);
    let mut d = data(f.clone());
    d.name = stem.clone();
    d.file = file.to_string();
    let mut s = Drawn::new(d, grid.clone());
    if let Some(reply) = reply {
        let spec = spec::compare_spec(file, &f, &grid, "0.1.0").expect("nothing waits");
        s.outcome = Some(Outcome::from_reply(spec, (f.clone(), grid.clone()), 1, &reply).unwrap());
    }
    s
}

#[test]
fn a_survival_table_reads_its_columns_and_asks_what_the_event_says() {
    use super::made_up as m;
    let s = p4_drawn(m::REMISSION, "tables/remission.tsv", false, None);
    assert!(s.d.facts.survival.is_some(), "{:?}", s.d.facts);
    let texts = texts(s);
    for want in [
        "Your numbers",
        "Time to an event",
        "42 rows, one person each: the weeks each was followed, whether they relapsed, and the treatment they had.",
        "What does Relapsed say?",
        "Guess",
        "1: relapsed. 0: still in remission when last seen",
        "A 0 is a person followed for that many weeks without it: they count until then, then drop out of the curve (a tick on it).",
        "1: still in remission when last seen. 0: relapsed",
        "The other way round, as some trials write it.",
        "Sandhill guesses the first because the column is named for the event and holds only 1 and 0. Only you know which way your table writes it, and the other way round turns the answer over.",
        "Which value of Relapsed means it happened decides the whole answer, and only you know it. Answer it under the table.",
        "42 people, none missing a time or a group.",
        "Weeks is the time: every value is a whole number of weeks, 1 to 35.",
        "Treatment has two groups, 21 people each.",
        "the people with a 0. They were still in remission when last seen, not cured: the curve counts them until then, which a test of the weeks alone cannot do.",
        "Waiting for one answer: what Relapsed says.",
        "Compare Survival",
    ] {
        has(&texts, want);
    }
}

#[test]
fn two_survival_curves_show_the_medians_and_the_hazard_ratio() {
    use super::made_up as m;
    let texts = texts(p4_drawn(
        m::REMISSION,
        "tables/remission.tsv",
        true,
        Some(m::remission_reply()),
    ));
    for want in [
        "Compare survival",
        "42 people, one row each, by treatment. A Kaplan–Meier curve for each treatment, the two compared by the log-rank test.",
        "People on placebo relapsed 4.8 times as fast as those on 6-MP (hazard ratio 4.8, 95% interval 2.1 to 11; log-rank p < 0.0001). On placebo, 21 of 21 relapsed by 23 weeks (median 8 weeks); on 6-MP, 9 of 21 relapsed by 35 weeks (median 23 weeks).",
        "Log-rank",
        "the hazard ratio from Cox’s model",
        "Still in remission by treatment",
        "Median weeks",
        "16 to not reached",
        "4 to 12",
        "Placebo against 6-MP",
        "4.82",
        "2.15 to 10.8",
        "p (log-rank)",
        "No warnings",
        "30 relapses, 9 on 6-MP and 21 on placebo: enough for the test and the hazard ratio (a warning under 10 in all).",
        "12 people on 6-MP were still in remission when last seen (the ticks): each counts until then.",
        "The curves do not cross, so one hazard ratio describes them.",
        "2 groups, 42 people, 30 relapses.",
    ] {
        has(&texts, want);
    }
    assert!(
        texts.iter().any(|t| t.starts_with("the tail of 6-MP’s curve. Few people are still followed there")),
        "{texts:?}"
    );
}

#[test]
fn survival_change_offers_the_hazard_ratio_and_the_tests_that_fit() {
    use super::made_up as m;
    let mut s = p4_drawn(
        m::REMISSION,
        "tables/remission.tsv",
        true,
        Some(m::remission_reply()),
    );
    let spec = s.outcome.as_ref().unwrap().spec.clone();
    s.panel = Panel::Choose(ChooseDraft {
        compare: spec.compare,
        compare_as: spec.compare_as,
        test: spec.test,
        pairs: Vec::new(),
        correction: None,
        inside: None,
        xy: None,
        survival: Some(super::SurvivalDraft::default()),
        counts: None,
    });
    let texts = texts(s);
    for want in [
        "Compare survival: the test",
        "From Cox’s model",
        "Mantel–Haenszel",
        "All at once, then each pair (Holm’s)",
        "Two groups here: one test.",
        "Suggested",
        "• Two groups, each person in one: the log-rank test compares the whole curves, weighing every week alike.",
        "• The curves do not cross, which is what the log-rank test and one hazard ratio assume.",
        "• 12 people still in remission when last seen count until then; nobody is dropped.",
        "Gehan–Breslow–Wilcoxon",
        "Log-rank, stratified",
        "Log-rank for trend",
        "For three groups or more in an order (doses, stages); here two groups.",
        "A t-test or Mann–Whitney on the weeks",
        "It drops or miscounts the 12 people still in remission when last seen.",
        "Fisher’s exact test on who relapsed",
        "Use This Test",
    ] {
        has(&texts, want);
    }
}

#[test]
fn a_counts_table_asks_what_each_count_is() {
    use super::made_up as m;
    let s = p4_drawn(m::CETUXIMAB, "tables/cetuximab.tsv", false, None);
    assert!(s.d.facts.counts.is_some(), "{:?}", s.d.facts);
    let texts = texts(s);
    for want in [
        "Counts",
        "4 counts in 2 rows and 2 columns: how many organoid lines responded or not, by KRAS. A table of one row a person, with a word in each column, is counted for you.",
        "What is each count?",
        "A separate person or sample, each counted once",
        "Cells, fields or wells from a few samples",
        "What each count is decides whether the counts can be tested as they are, and only you know it. Answer it under the table.",
        "4 whole numbers, 30 in all.",
        "Two rows and two columns: Fisher’s exact test, which needs no large counts.",
        "the totals of each row (16 and 14). Shares from a handful move a lot: 2 of 14 is 14%, and one more would make it 21%.",
        "Waiting for one answer: what each count is.",
        "Test the Counts",
    ] {
        has(&texts, want);
    }
}

#[test]
fn a_two_by_two_leads_with_the_shares_and_their_difference() {
    use super::made_up as m;
    let texts = texts(p4_drawn(
        m::CETUXIMAB,
        "tables/cetuximab.tsv",
        true,
        Some(m::cetuximab_reply()),
    ));
    for want in [
        "Test the counts",
        "30 organoid lines, each counted once, by KRAS and by whether they responded. The two shares are compared by Fisher’s exact test.",
        "how many times as likely to respond",
        "the odds of responding, times; Fisher’s p = 0.004",
        "2 of 14 KRAS mutant organoid lines responded (14%) against 11 of 16 wild-type (69%): 54 percentage points fewer (95% interval 19 to 74; Fisher’s exact test, p = 0.004).",
        "Fisher’s exact test",
        "two-sided",
        "Responded by KRAS",
        "Share responded",
        "69%",
        "44% to 86%",
        "14%",
        "4% to 40%",
        "Mutant against wild-type",
        "Difference in shares",
        "−54 points",
        "−74 to −19",
        "Risk ratio",
        "0.21 times",
        "0.055 to 0.78",
        "Odds ratio",
        "0.084",
        "0.0067 to 0.58",
        "2 by 2, 30 organoid lines: Fisher’s exact test.",
    ] {
        has(&texts, want);
    }
}

#[test]
fn a_larger_table_says_its_small_box_and_each_pair() {
    use super::made_up as m;
    let texts = texts(p4_drawn(
        m::STAGES,
        "tables/stages.tsv",
        true,
        Some(m::stages_reply()),
    ));
    for want in [
        "The share that responded falls with the stage, from 78% at stage II to 10% at stage IV (Fisher’s exact test across the 3, p = 0.01). Of the pairs, only stage II against stage IV differs (p = 0.02 after Holm’s).",
        "in place of chi-square: a box expects fewer than 5",
        "Responded by stage",
        "Stage IV against Stage II",
        "10% against 78%",
        "p, 3 pairs (Holm’s)",
        "1 warning",
        "3 by 2, 30 organoid lines. 1 warning: a box expects fewer than 5.",
    ] {
        has(&texts, want);
    }
    assert!(
        texts.iter().any(|t| t.starts_with("Stage II, responded: 3.9 expected if stage made no difference")),
        "{texts:?}"
    );
}

/// R compares each pair of three rows or more; two rows have the one test.
#[test]
fn two_rows_of_counts_are_not_said_to_be_compared_in_pairs() {
    use super::made_up as m;
    let wide = "\tGrew\tStable\tShrank\nVehicle\t9\t5\t2\nEnza\t3\t6\t7\n";
    let words = "30 organoid lines, each counted once, by stage and by whether they responded.";
    for (text, says) in [
        (
            m::STAGES,
            "Three rows: one test across them, then each pair.",
        ),
        (wide, "Two rows: one test across them."),
    ] {
        let shown = texts(p4_drawn(
            text,
            "tables/stages.tsv",
            true,
            Some(m::stages_reply()),
        ));
        let line = shown
            .iter()
            .find(|t| t.contains("rows: one test across them"));
        assert!(line.is_some_and(|t| t.ends_with(says)), "{line:?}");
        if text == m::STAGES {
            has(&shown, &format!("{words} {says}"));
        }
    }
}

#[test]
fn counts_of_cells_offer_a_table_of_each_samples_share() {
    let text = "\tKi67+ cells\tKi67− cells\nCtrl 1\t120\t380\nCtrl 2\t90\t410\nsiKD 1\t40\t460\nsiKD 2\t55\t445\n";
    let (grid, mut f) = pasted(text);
    assert!(
        f.counts.is_none(),
        "samples' names are not counts by themselves"
    );
    f.counts = Some(super::counts::picked());
    spec::follow(&mut f, &Grid::new(3, 5), &grid);
    f.counts.as_mut().unwrap().each_is = Some(Known::told(sandhill_proto::CountIs::Cells));
    let texts = texts(Drawn::new(data(f), grid));
    for want in [
        "Tested as samples, not as counts",
        "Make a Table of Shares",
        "Counts of cells from a few samples are tested as the samples’ shares, in a table of their own.",
    ] {
        has(&texts, want);
    }
}

#[test]
fn the_apps_own_requests_are_those_the_replies_were_made_from() {
    use super::made_up as m;
    let (grid, mut f) = pasted(m::REMISSION);
    f.survival.as_mut().unwrap().event_value = Some(Known::told("1".into()));
    let sv = spec::compare_spec("tables/remission.tsv", &f, &grid, "0.1.0")
        .unwrap()
        .survival
        .unwrap();
    assert_eq!(
        (
            sv.time_column,
            sv.event_column,
            sv.group_column,
            sv.names_column
        ),
        (1, 2, Some(3), Some(0))
    );
    assert_eq!(sv.groups, vec!["6-MP".to_string(), "Placebo".into()]);
    assert_eq!(sv.without_word.as_deref(), Some("were still in remission"));
    let (grid, mut f) = pasted(m::STAGES);
    f.counts.as_mut().unwrap().each_is = Some(Known::told(sandhill_proto::CountIs::Person));
    let ct = spec::compare_spec("tables/stages.tsv", &f, &grid, "0.1.0")
        .unwrap()
        .counts
        .unwrap();
    assert!(ct.ordered && ct.columns_name.is_none(), "{ct:?}");
    assert_eq!(ct.rows_plural.as_deref(), Some("stages"));
}

// ---- Phase 5 (Q1212, Q1213) -----------------------------------------------

/// Whole numbers with rows named in words could be counts or measurements:
/// what they are waits with a guess (measurements, the columns named like
/// groups with a control), and an answer of counts reads them as counts.
#[test]
fn whole_numbers_named_in_words_ask_what_they_are() {
    use sandhill_proto::NumbersAre;
    let (grid, mut f) = pasted(super::made_up::COLONIES);
    let numbers = f.numbers.clone().expect("the numbers' guess");
    assert_eq!(
        (numbers.value, numbers.from),
        (NumbersAre::Measurements, QuickFrom::Suggested)
    );
    assert!(f.counts.is_none(), "{f:?}");
    assert_eq!(f.groups.value, ["siCtrl", "siKRAS", "siKRAS + Cetuximab"]);
    assert_eq!(spec::waiting(&f, &grid), Some(spec::Waiting::Numbers));
    assert!(spec::compare_spec("tables/colonies.tsv", &f, &grid, "0.1.0").is_none());
    // Said measurements: then what one row is, as any groups table.
    let mut said = f.clone();
    said.numbers = Some(Known::told(NumbersAre::Measurements));
    spec::follow(&mut said, &grid, &grid);
    assert_eq!(spec::waiting(&said, &grid), Some(spec::Waiting::OneRow));
    // Said counts: the counts' own question.
    f.numbers = Some(Known::told(NumbersAre::Counts));
    spec::follow(&mut f, &grid, &grid);
    assert!(f.counts.is_some(), "{f:?}");
    assert_eq!(spec::waiting(&f, &grid), Some(spec::Waiting::EachCount));
    // The KRAS table's columns are outcomes: counts guessed, still asked.
    let (grid, f) = pasted(super::made_up::CETUXIMAB);
    assert_eq!(
        f.numbers.as_ref().map(|k| (k.value, k.from)),
        Some((NumbersAre::Counts, QuickFrom::Suggested))
    );
    assert!(f.counts.is_some());
    assert_eq!(spec::waiting(&f, &grid), Some(spec::Waiting::Numbers));
}

/// Groups side by side picked on a table read as X and Y (Q1212): each
/// dose a group, the repeats its samples, compared with 0; the engine is
/// told to turn the table.
#[test]
fn groups_picked_on_an_x_and_y_table_make_each_dose_a_group() {
    let (grid, mut f) = pasted(super::made_up::VIABILITY4);
    assert!(f.xy.is_some(), "{f:?}");
    f.groups_picked = true;
    spec::follow(&mut f, &grid, &grid);
    assert!(f.xy.is_none());
    assert_eq!(spec::turn(&f, &grid), spec::Turn::Rows);
    assert_eq!(f.groups.value, ["0", "0.1", "1", "10"]);
    assert_eq!(f.control.as_ref().map(|c| c.value.as_str()), Some("0"));
    assert_eq!(
        f.one_row_is.as_ref().map(|k| k.value),
        Some(OneRowIs::Experiment)
    );
    assert_eq!(spec::waiting(&f, &grid), Some(spec::Waiting::OneRow));
    f.one_row_is = Some(Known::told(OneRowIs::Experiment));
    let s =
        spec::compare_spec("tables/viability-4.tsv", &f, &grid, "0.1.0").expect("nothing waits");
    assert_eq!(s.as_groups, Some(sandhill_proto::AsGroups::Rows));
    assert_eq!(s.groups, ["0", "0.1", "1", "10"]);
    assert_eq!(s.control.as_deref(), Some("0"));
    // Picking X and Y again goes back to the curve.
    f.groups_picked = false;
    f.xy = Some(super::xy::picked());
    spec::follow(&mut f, &grid, &grid);
    assert!(f.xy.is_some() && spec::turn(&f, &grid) == spec::Turn::Columns);
}

/// Groups side by side picked on a time-to-an-event table (Q1212): the
/// weeks by treatment, one person a row; the engine counts the people
/// still followed and warns.
#[test]
fn groups_picked_on_a_survival_table_compare_the_times_by_group() {
    let (grid, mut f) = pasted(super::made_up::REMISSION);
    assert!(f.survival.is_some(), "{f:?}");
    f.groups_picked = true;
    spec::follow(&mut f, &grid, &grid);
    assert!(f.survival.is_none());
    assert_eq!(spec::turn(&f, &grid), spec::Turn::Times);
    assert_eq!(f.groups.value, ["6-MP", "Placebo"]);
    assert_eq!(
        f.one_row_is.as_ref().map(|k| (k.value, k.from)),
        Some((OneRowIs::Sample, QuickFrom::Found))
    );
    let s = spec::compare_spec("tables/remission.tsv", &f, &grid, "0.1.0").expect("nothing waits");
    assert_eq!(
        s.as_groups,
        Some(sandhill_proto::AsGroups::Times {
            value: "Weeks".into(),
            group: "Treatment".into(),
            event: "Relapsed".into(),
            event_value: "1".into(),
        })
    );
    assert_eq!(spec::Used::of(&f, &grid).count(), 42);
}

/// A column named Pair, each value once in each group, is Matched by
/// (Q1213): the stratified test is suggested and sent; the rows' names
/// that repeat are not names. Picked as not matched, the plain test.
#[test]
fn a_pair_column_is_found_as_matched_by_and_suggests_the_stratified_test() {
    use sandhill_proto::SurvivalTest;
    let (grid, mut f) = pasted(super::made_up::REMISSION_PAIRS);
    let s = f.survival.clone().expect("time to an event");
    assert_eq!(
        (s.time_column, s.event_column, s.group_column),
        (2, 3, Some(4))
    );
    assert_eq!(
        (s.strata_column, s.test, s.strata_told),
        (Some(1), SurvivalTest::Stratified, false)
    );
    if let Some(s) = f.survival.as_mut() {
        s.event_value = Some(Known::told("1".into()));
    }
    let spec =
        spec::compare_spec("tables/remission.tsv", &f, &grid, "0.1.0").expect("nothing waits");
    let sv = spec.survival.expect("a survival request");
    assert_eq!(
        (sv.strata_column, sv.strata_name.as_deref(), sv.test),
        (Some(1), Some("Pair"), SurvivalTest::Stratified)
    );
    assert_eq!(
        sv.names_column, None,
        "the pairs' numbers repeat: not names"
    );
    let sh = super::survival::shape(&grid, false).unwrap();
    assert_eq!(
        super::survival::strata_count(&grid, 1, sh.group.unwrap()),
        (21, true)
    );
    // Not matched, said: the plain log-rank test stays.
    if let Some(s) = f.survival.as_mut() {
        s.strata_column = None;
        s.strata_told = true;
        s.test = SurvivalTest::Logrank;
    }
    spec::follow(&mut f, &grid, &grid);
    let s = f.survival.unwrap();
    assert_eq!((s.strata_column, s.test), (None, SurvivalTest::Logrank));
    // Freireich's table without its pairs has no Matched by.
    let (_, f) = pasted(super::made_up::REMISSION);
    assert_eq!(
        f.survival.map(|s| (s.strata_column, s.test)),
        Some((None, SurvivalTest::Logrank))
    );
}

/// Writes the app's own requests for phase 5's made-up replies (the
/// figure page, Freireich's pairs) into the folder SANDHILL_WRITE_REQUESTS
/// names, to be run by the engine: `cargo test write_phase5_requests --
/// --ignored`.
#[test]
#[ignore]
fn write_phase5_requests() {
    let Some(dir) = std::env::var_os("SANDHILL_WRITE_REQUESTS") else {
        use sandhill_proto::skips;
        skips::test(skips::asked(
            "requests are written",
            "SANDHILL_WRITE_REQUESTS",
        ));
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let tables = super::made_up::page_tables();
    let mut page = sandhill_proto::FigurePage::new("Figure 2".into());
    page.panels = tables
        .iter()
        .map(|t| sandhill_proto::PageRef {
            table: t.name.clone(),
            wide: false,
        })
        .collect();
    let spec = super::page::page_spec(&page, drawn_panels(&page));
    let page_request = sandhill_proto::QuickRequest::FigurePage {
        spec: Box::new(spec),
    };
    let (_, pairs) = super::made_up::answered(super::made_up::REMISSION_PAIRS, "remission-pairs");
    let pairs_request = sandhill_proto::QuickRequest::CompareGroups {
        spec: pairs.drawn.expect("the pairs' request"),
        live: false,
        record: false,
    };
    std::fs::write(
        dir.join("p5-page.request.json"),
        serde_json::to_string_pretty(&page_request).unwrap(),
    )
    .unwrap();
    std::fs::write(
        dir.join("p5-pairs.request.json"),
        serde_json::to_string_pretty(&pairs_request).unwrap(),
    )
    .unwrap();
    for (name, text) in [
        ("psa-elisa", super::made_up::PSA),
        ("docetaxel", super::made_up::DOCETAXEL),
        ("cetuximab", super::made_up::CETUXIMAB),
        ("remission", super::made_up::REMISSION),
        ("remission-pairs", super::made_up::REMISSION_PAIRS),
    ] {
        let (grid, _) = super::made_up::answered(text, name);
        std::fs::write(dir.join(format!("{name}.tsv")), grid.tsv()).unwrap();
    }
}

/// The page of a table that could be counts or measurements asks what its
/// numbers are, the guess waiting, with the layouts each saying what they
/// would make of it.
#[test]
fn whole_numbers_page_asks_what_they_are() {
    let (grid, f) = pasted(super::made_up::COLONIES);
    let texts = texts(Drawn::new(data(f), grid));
    for want in [
        "Your numbers",
        "What are these numbers?",
        "Guess",
        "A measurement of each sample: colonies in a well",
        "How many people or samples fell in each box",
        "Sandhill guesses the first because the columns are named like groups, with a control (siCtrl), not like outcomes (responded, did not). Only you know what the numbers are.",
        "Whether these are measurements or counts decides the test, and only you know it. Answer it under the table.",
        "Waiting for one answer: what the numbers are.",
        "This table: each column a group.",
        "This table: how many fell in each box.",
        "Needs a time and a column of 1 and 0.",
    ] {
        has(&texts, want);
    }
    lacks(&texts, "What is one row?");
}

/// Freireich's trial in its pairs (Q1213): the result says the test and
/// the hazard ratio inside each pair, with the engine's own reply.
#[test]
fn survival_in_pairs_says_the_test_inside_each_pair() {
    use super::made_up as m;
    let texts = texts(p4_drawn(
        m::REMISSION_PAIRS,
        "tables/remission-pairs.tsv",
        true,
        Some(m::pairs_reply()),
    ));
    for want in [
        "Compare survival",
        "Log-rank, stratified by pair",
        "the hazard ratio from Cox’s model by pair",
        "Compared, inside each pair",
        "p (log-rank, by pair)",
        "Inside each pair, the person on placebo relapsed 6.0 times as fast as the one on 6-MP (hazard ratio 6.0, 95% interval 1.8 to 20; log-rank stratified by pair, p = 0.001): in 18 of the 21 pairs the person on placebo relapsed first, in 3 the one on 6-MP.",
        "the hazard ratio’s interval (1.8 to 20). Inside each pair only which one had the event first counts, not how much later, so it is wider than the one from every person’s weeks.",
    ] {
        has(&texts, want);
    }
}

/// A figure page's panels: each its table's request as the table is now, in
/// the page's order. A table that has none is left off, with the reason.
#[test]
fn a_figure_page_draws_each_table_as_it_is_now() {
    use super::page::{drawn_tables, page_spec, panel_of, stem};
    let mut page = sandhill_proto::FigurePage::new("Figure 2".into());
    page.panels = ["remission", "psa-elisa", "docetaxel"]
        .into_iter()
        .map(|t| sandhill_proto::PageRef {
            table: t.into(),
            wide: t == "remission",
        })
        .collect();
    let spec = page_spec(&page, drawn_panels(&page));
    assert_eq!(spec.panels.len(), 3);
    assert!(spec.panels[0].spec.survival.is_some() && spec.panels[0].wide);
    assert_eq!(spec.panels[1].spec.table, "tables/psa-elisa.tsv");
    assert_eq!((spec.width_mm, spec.columns, spec.text_pt), (183.0, 2, 7.0));
    assert_eq!(
        spec.figure.as_ref().map(|f| f.file.as_str()),
        Some("results/figures/figure-2.png")
    );
    let drawn = drawn_tables(&super::made_up::page_tables());
    assert_eq!(
        drawn[1],
        ("docetaxel".to_string(), "Viability by dose".to_string())
    );
    assert_eq!(stem("Figure 2"), "figure-2");

    // A group has another name since its figure was drawn, and a value is
    // left out: the panel has both, from the open table and from its file.
    let (mut grid, mut f) = super::made_up::answered(PSA, "psa-elisa");
    let file = "tables/psa-elisa.tsv";
    let mut followed = super::named::Followed::new(grid.clone());
    followed.follow(&mut f, &grid);
    let spill = "a spill".to_string();
    assert!(super::kept::leave_out(
        &mut f,
        &mut grid,
        Pos::new(2, 2),
        spill
    ));
    grid.set(Pos::new(0, 2), "R1881 10 nM");
    followed.follow(&mut f, &grid);
    let (mut again, mut read) = (Grid::from_tsv(&grid.tsv()), f.clone());
    super::session::opened(&mut read, &mut again);
    for (f, grid) in [(&f, &grid), (&read, &again)] {
        let now = panel_of(file, f, grid).expect("a panel");
        let groups: Vec<&str> = now.groups.iter().map(String::as_str).collect();
        assert_eq!(groups, ["Vehicle", "R1881 10 nM", "R1881 + Enza"]);
        let left: Vec<_> = now
            .left_out
            .iter()
            .map(|l| (l.row.as_str(), l.group.as_str()))
            .collect();
        assert_eq!(left, [("Exp 2", "R1881 10 nM")]);
    }

    // Left off: an answer or a name is waited for, the result is out of
    // date, or there is none.
    let why = |f: &MeasureFacts, grid: &Grid| panel_of(file, f, grid).unwrap_err();
    let mut unnamed = grid.clone();
    unnamed.set(Pos::new(0, 3), "Vehicle");
    assert_eq!(
        why(&f, &unnamed),
        "Two groups are named Vehicle: give each its own name."
    );
    f.outdated = Some("The result made before counted Exp 2, R1881, which is left out.".into());
    assert_eq!(
        why(&f, &grid),
        "its result is out of date. Open the table: it says why."
    );
    f.drawn = None;
    assert_eq!(why(&f, &grid), "compare it first, then it is drawn here");
}

/// The drawings' tables as panels of `page`, each as it was drawn.
fn drawn_panels(page: &sandhill_proto::FigurePage) -> Vec<sandhill_proto::PagePanel> {
    let tables = super::made_up::page_tables();
    let drawn = |name: &str| {
        let table = tables.iter().find(|t| t.name == name)?;
        table.measure.as_ref()?.drawn.clone()
    };
    page.panels
        .iter()
        .map(|r| sandhill_proto::PagePanel {
            spec: *drawn(&r.table).expect("a drawn table"),
            wide: r.wide,
        })
        .collect()
}

// ---- A table wider than its page (`look::wide`) ----------------------------

/// The masks the page's views were given since it opened, in order: how much
/// shows at each stop, and where it is as a part of the width.
type Masks = Vec<Vec<(f32, f32)>>;
static MASKS: Mutex<Masks> = Mutex::new(Vec::new());

fn take_masks(batch: &nsh_core::MountBatch) {
    for item in &batch.items {
        let nsh_core::MountItem::ViewStyle { style, .. } = item else {
            continue;
        };
        for mask in style.effects.iter().flat_map(|e| &e.mask_images) {
            let stops = mask.stops.iter().map(|stop| {
                let Some(DefiniteLength::Fraction(Percentage(at))) = stop.position else {
                    panic!("a stop at a part of the width: {stop:?}");
                };
                ((stop.color.0 & 0xff) as f32 / 255.0, at)
            });
            MASKS.lock().unwrap().push(stops.collect());
        }
    }
}

/// The mask the grid was given last, its places in points.
fn mask(app: &nsh_testing::Headless) -> Vec<(f32, f32)> {
    let width = frame(app, "id:measure-grid-across").size.width.0;
    let masks = MASKS.lock().unwrap();
    let last = masks.last().cloned().unwrap_or_default();
    last.iter()
        .map(|(shown, at)| (*shown, (at * width).round()))
        .collect()
}

fn frame(app: &nsh_testing::Headless, id: &str) -> nsh_core::geometry::Bounds<Points> {
    app.screen().layout(id).unwrap().unwrap().bounds
}

/// `groups` columns by `rows` rows, on Explore's page 1,500 points wide.
fn wide_grid(rows: usize, groups: usize) -> Drawn {
    let mut s = Drawn::new(
        data(MeasureFacts::new(Vec::new(), true, true)),
        Grid::new(groups, rows),
    );
    s.focus = true;
    s
}

#[test]
fn a_table_wider_than_the_page_scrolls_and_fades_where_it_goes_on() {
    look_at(wide_grid(20, 40), |app| {
        app.wait_for("id:measure-cell-3-1").unwrap();
        // Inside the page, not past its edge, where it was cut off.
        let page = frame(app, "id:measure-page");
        let grid = frame(app, "id:measure-grid");
        assert!(grid.right() <= page.right(), "{grid:?} in {page:?}");
        let width = grid.size.width.0.round();
        let fade = crate::look::TABLE_FADE;
        let whole = |left: f32, right: f32| {
            vec![
                (left, 0.0),
                (1.0, fade),
                (1.0, width - fade),
                (right, width),
            ]
        };
        assert_eq!(mask(app), whole(1.0, 0.0));
        let across = |app: &mut nsh_testing::Headless, by: f32| {
            app.wheel("id:measure-grid", point(px(by), px(0.0)))
                .unwrap();
        };
        across(app, 300.0);
        assert_eq!(mask(app), whole(0.0, 0.0));
        // Between the two ends, scrolling gives it no other mask.
        let masks = MASKS.lock().unwrap().len();
        for _ in 0..5 {
            across(app, 60.0);
        }
        assert_eq!(MASKS.lock().unwrap().len(), masks);
        // The last column is there, and nothing lies beyond it.
        across(app, 5000.0);
        assert_eq!(mask(app), whole(0.0, 1.0));
        let last = frame(app, "id:measure-cell-3-40");
        assert!(last.right() <= grid.right());
        across(app, -5000.0);
        assert_eq!(mask(app), whole(1.0, 0.0));
    });
}

/// Each kind of table typed or pasted, a cell of it picked: groups side by
/// side, several measures, two things varied, X and Y.
#[component]
fn Grids() -> impl IntoElement {
    use super::made_up::{CYTOKINES, DOCETAXEL, VIABLE};
    use crate::quick::guided::whole_tables::LONG;
    let groups = format!(
        "\t{}\t{}\nGSM1275862\t123456.789\t-0.000123456\nSample 12\tn.d.\t<0.00015\n",
        LONG[0], LONG[1]
    );
    let tables = [
        groups,
        CYTOKINES.to_string(),
        VIABLE.replace("R1881", LONG[0]),
        DOCETAXEL.replace("PC-3", LONG[0]),
    ];
    view().children(tables.into_iter().enumerate().map(|(i, text)| {
        let (mut grid, facts) = pasted(&text);
        grid.go(Pos::new(1, 1));
        let ui = MeasureUi::new(grid);
        view()
            .test_id(&format!("grid-{i}"))
            .child(super::view::grid::grid(
                "table-1",
                &facts,
                &Actions::none(),
                ui,
                true,
            ))
    }))
}

/// Long names and long numbers show whole in the grid at every size:
/// "GSM1275862" was cut at every size, and "Sample 12" at 18.
#[test]
fn the_grid_cuts_nothing_at_any_size() {
    let grids = [0, 1, 2, 3].map(|i| format!("id:grid-{i}"));
    crate::quick::guided::whole_tables::nothing_cut(&grids, || {
        let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Grids>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        // Room for every column: only those in view are made.
        config.viewport = nsh_core::geometry::size(px(3000.), px(1600.));
        config
    });
}

/// Words in a cell make its column no wider than a note may be, and show
/// whole under the pointer; a press there still picks the cell.
#[test]
fn a_long_note_is_whole_under_the_pointer() {
    let note = "a note ".repeat(20).trim().to_string();
    let (grid, facts) = pasted(&format!("\tDose\nExp 1\t{note}\n"));
    look_at(Drawn::new(data(facts), grid), |app| {
        let cell = "id:measure-cell-1-1";
        let width = frame(app, cell).size.width.0;
        assert!((300.0..=345.0).contains(&width), "{width}");
        let shown = |s: &nsh_testing::Screen| {
            let texts = s.texts();
            texts.iter().filter(|text| **text == note).count()
        };
        let before = shown(app.screen());
        app.hover(cell).unwrap();
        app.wait_until("the note under the pointer", Duration::from_secs(20), |s| {
            shown(s) == before + 1
        })
        .unwrap();
        press_cell(app, Pos::new(1, 1));
        assert_eq!(now().0.active, Pos::new(1, 1));
    });
}

/// A grid beside a figure is no wider than the room that is left there: it
/// ran on past the page's edge, cut off.
#[test]
fn a_grid_beside_its_figure_stays_on_the_page() {
    use super::made_up as m;
    let mut s = p4_drawn(
        m::REMISSION,
        "tables/remission.tsv",
        true,
        Some(m::remission_reply()),
    );
    for name in &mut s.grid.names {
        *name = format!("{name} of the second hospital");
    }
    s.keyboard = true;
    look_at(s, |app| {
        app.wait_for("id:measure-cell-1-1").unwrap();
        let room = frame(app, "id:guide-step-middle");
        let keys = "text:puts back what was there. Double-click a cell to change part of it.";
        for what in ["id:measure-grid", keys] {
            let at = frame(app, what);
            assert!(at.right() <= room.right(), "{what}: {at:?} in {room:?}");
        }
    });
}

/// A cell at the table's edge grows past it as it is typed in: what is typed
/// goes on in the part in view, and the table stays where it is.
#[test]
fn a_long_text_typed_at_the_edge_stays_in_view() {
    for wait in [0, 1200] {
        look_at(wide_grid(6, 40), |app| {
            app.type_text("id:measure-cell-box", "").unwrap();
            let last = *whole(app).last().unwrap();
            let id = format!("id:measure-cell-{}-{}", last.row, last.col);
            press_cell(app, last);
            // Quick keys, and ones after the press has long settled.
            app.wait(Duration::from_millis(wait)).unwrap();
            let (cell, edge) = (frame(app, &id), frame(app, "id:measure-grid").right());
            for _ in 0..40 {
                app.press_key("7").unwrap();
            }
            let typed = frame(app, "id:measure-cell-box");
            assert!(
                typed.right() <= edge + px(0.5),
                "{wait}: {typed:?} past {edge:?}"
            );
            assert!(typed.size.width >= cell.size.width, "{wait}: {typed:?}");
            let now_at = frame(app, &id);
            assert_eq!(now_at.origin, cell.origin, "{wait}: the table stays");
            assert!(now_at.size.width.0 > 250.0, "{wait}: {now_at:?}");
        });
    }
}

/// Beside its figure, a table grows as a long name is typed; the press that
/// keeps the name leaves it there, its columns where they were.
#[test]
fn a_long_name_kept_leaves_the_grid_beside_its_figure() {
    let (grid, f, outcome) = answered();
    let mut d = data(f);
    // Room for the grid with its short names, and no more.
    d.middle = 900.0;
    let mut s = Drawn::new(d, grid);
    s.outcome = Some(outcome);
    look_at(s, |app| {
        app.wait_for("id:measure-results-beside").unwrap();
        press_cell(app, Pos::new(0, 1));
        app.type_text("id:measure-cell-box", "knockdown with R1881 for a day")
            .unwrap();
        // The line over the figure that says a name is being changed goes as
        // it is kept, so only how the columns stand is compared.
        let across = |app: &nsh_testing::Headless| {
            let cell = frame(app, "id:measure-cell-1-2");
            (cell.origin.x, cell.size.width)
        };
        let before = across(app);
        press_cell(app, Pos::new(1, 1));
        app.wait(Duration::from_millis(100)).unwrap();
        assert_eq!(across(app), before);
        assert!(
            app.screen()
                .layout("id:measure-results-beside")
                .unwrap()
                .is_some()
        );
    });
}

#[test]
fn a_table_that_fits_has_no_fade_and_keeps_its_width() {
    look_at(wide_grid(20, 5), |app| {
        app.wait_for("id:measure-cell-3-5").unwrap();
        assert_eq!(mask(app), []);
        let width = frame(app, "id:measure-grid-across").size.width.0;
        // The numbers, the names, five groups and the spare column.
        assert!((width - (30.0 + 80.0 + 5.0 * 98.0 + 44.0)).abs() <= 1.0);
    });
}

#[test]
fn the_cell_typed_in_stays_clear_of_the_fade() {
    look_at(wide_grid(6, 40), |app| {
        app.type_text("id:measure-cell-box", "").unwrap();
        let grid = frame(app, "id:measure-grid");
        for _ in 0..19 {
            app.press_key("tab").unwrap();
        }
        assert_eq!(now().0.active, Pos::new(1, 20));
        let picked = frame(app, "id:measure-cell-1-20");
        assert!(picked.right().0 <= grid.right().0 - crate::look::TABLE_FADE + 0.5);
        // One already in view is picked where it is.
        app.press("id:measure-cell-3-18").unwrap();
        assert_eq!(now().0.active, Pos::new(3, 18));
        assert_eq!(frame(app, "id:measure-cell-1-20"), picked);
        // Back to the first: clear of the fade on the left.
        for _ in 0..17 {
            app.press_key("left").unwrap();
        }
        assert_eq!(now().0.active, Pos::new(3, 1));
        let picked = frame(app, "id:measure-cell-3-1");
        assert!(picked.origin.x.0 >= grid.origin.x.0 + crate::look::TABLE_FADE - 0.5);
    });
}

#[test]
fn a_scrolled_table_stays_where_it_is_as_the_page_is_made_again() {
    look_at(wide_grid(6, 40), |app| {
        app.wait_for("id:measure-cell-1-1").unwrap();
        app.wheel("id:measure-grid", point(px(700.0), px(0.0)))
            .unwrap();
        let before = frame(app, "id:measure-cell-1-12");
        // Explore makes the page again when a value is kept.
        app.press("id:remake-page").unwrap();
        app.wait_for("id:measure-cell-1-12").unwrap();
        assert_eq!(frame(app, "id:measure-cell-1-12"), before);
    });
}

// ---- Only a move scrolls the table (Juanjose, 2026-12-23) ------------------

/// Where the grid's cells show, under the columns' names.
fn cells_box(app: &nsh_testing::Headless) -> nsh_core::geometry::Bounds<Points> {
    let mut all = frame(app, "id:measure-grid");
    let names = px(crate::look::row());
    all.origin.y += names;
    all.size.height -= names;
    all
}

/// A cell's frame while the table makes it.
fn cell_at(app: &nsh_testing::Headless, pos: Pos) -> Option<nsh_core::geometry::Bounds<Points>> {
    let id = format!("id:measure-cell-{}-{}", pos.row, pos.col);
    Some(app.screen().layout(&id).ok()??.bounds)
}

/// How far the table is scrolled, by where a cell it shows is.
fn place(app: &nsh_testing::Headless) -> (f32, f32) {
    // Most often the one found the last time, or near it.
    static LAST: Mutex<Pos> = Mutex::new(Pos { row: 1, col: 1 });
    let start = cells_box(app).origin;
    let mut last = LAST.lock().unwrap();
    let mut all: Vec<Pos> = {
        let g = now().0;
        (1..=g.rows())
            .flat_map(|row| (1..=g.cols()).map(move |col| Pos::new(row, col)))
            .collect()
    };
    all.sort_by_key(|pos| pos.row.abs_diff(last.row) + pos.col.abs_diff(last.col));
    let (pos, at) = all
        .into_iter()
        .find_map(|pos| Some((pos, cell_at(app, pos)?)))
        .expect("a cell");
    *last = pos;
    let row = crate::look::row();
    (
        (start.x - at.origin.x).0 + 110.0 + 98.0 * (pos.col - 1) as f32,
        (start.y - at.origin.y).0 + row * (pos.row - 1) as f32,
    )
}

/// The parts of a cell out of view: left, right, over and under.
fn hidden(app: &nsh_testing::Headless, pos: Pos) -> [f32; 4] {
    hidden_in(cells_box(app).size, place(app), pos)
}

fn hidden_in(seen: Size<Points>, (x, y): (f32, f32), pos: Pos) -> [f32; 4] {
    let left = 110.0 + 98.0 * (pos.col - 1) as f32 - x;
    let top = crate::look::row() * (pos.row - 1) as f32 - y;
    [
        -left,
        left + 98.0 - seen.width.0,
        -top,
        top + crate::look::row() - seen.height.0,
    ]
    .map(|part| if part < 0.5 { 0.0 } else { part })
}

/// The cells that show whole, in reading order.
fn whole(app: &nsh_testing::Headless) -> Vec<Pos> {
    let (seen, at) = (cells_box(app).size, place(app));
    let (rows, cols) = {
        let g = now().0;
        (g.rows(), g.cols())
    };
    (1..=rows)
        .flat_map(|row| (1..=cols).map(move |col| Pos::new(row, col)))
        .filter(|&pos| hidden_in(seen, at, pos) == [0.0; 4])
        .collect()
}

fn press_cell(app: &mut nsh_testing::Headless, pos: Pos) {
    app.press(&format!("id:measure-cell-{}-{}", pos.row, pos.col))
        .unwrap();
    assert_eq!(now().0.active, pos);
}

fn near(a: (f32, f32), b: (f32, f32)) -> bool {
    (a.0 - b.0).abs() <= 0.5 && (a.1 - b.1).abs() <= 0.5
}

/// Rolls the table sideways, then down: a slanted scroll that is mostly one
/// way moves only that way, as fingers on a trackpad drift.
fn roll(app: &mut nsh_testing::Headless, x: f32, y: f32) {
    for by in [point(px(x), px(0.0)), point(px(0.0), px(y))] {
        app.wheel("id:measure-grid", by).unwrap();
    }
}

/// 40 rows and 40 groups, scrolled both ways to the middle of a cell.
fn in_the_middle(remakes: bool, look: impl FnOnce(&mut nsh_testing::Headless)) {
    in_the_middle_by(nsh_core::time::Clock::system(), remakes, look);
}

fn in_the_middle_by(
    clock: nsh_core::time::Clock,
    remakes: bool,
    look: impl FnOnce(&mut nsh_testing::Headless),
) {
    let mut s = wide_grid(40, 40);
    s.remakes = remakes;
    look_at_by(clock, s, |app| {
        app.wait_for("id:measure-cell-box").unwrap();
        app.type_text("id:measure-cell-box", "").unwrap();
        roll(app, 655.0, 301.0);
        assert!(near(place(app), (655.0, 301.0)), "{:?}", place(app));
        look(app);
    });
}

/// Each cell is pressed and typed in before the next frame, as on a busy
/// Mac.
#[test]
fn a_press_on_a_cell_in_view_never_scrolls() {
    let clock = nsh_core::time::Clock::manual(std::time::SystemTime::UNIX_EPOCH);
    in_the_middle_by(clock, false, |app| {
        let shown = whole(app);
        let (first, last) = (shown[0], *shown.last().unwrap());
        assert!(last.row - first.row >= 8 && last.col - first.col >= 6);
        let first_place = place(app);
        for pos in [
            last,
            first,
            Pos::new(first.row, last.col),
            Pos::new(last.row, first.col),
            Pos::new(first.row + 6, first.col + 5),
            last,
        ] {
            app.pause_clock().unwrap();
            press_cell(app, pos);
            assert_eq!(place(app), first_place, "{pos:?}");
            // Its box has the keyboard, and what is typed is kept as
            // another cell is pressed.
            app.press_key("7").unwrap();
            app.press_key("8").unwrap();
            assert_eq!(now().1, "78", "typed after a press on {pos:?}");
            assert_eq!(place(app), first_place, "typing in {pos:?}");
            app.resume_clock().unwrap();
            app.wait(Duration::from_millis(400)).unwrap();
            app.press_key("9").unwrap();
            assert_eq!(now().1, "789", "typed later in {pos:?}");
            assert_eq!(place(app), first_place, "later, in {pos:?}");
        }
        assert_eq!(now().0.text(first), "789");
        // A right-click leaves the keys as they are, in that frame too.
        press_cell(app, first);
        app.wait(Duration::from_millis(700)).unwrap();
        app.pause_clock().unwrap();
        app.right_click(&format!("id:measure-cell-{}-{}", first.row, first.col))
            .unwrap();
        app.press_key("6").unwrap();
        assert_eq!(now().1, "6", "typed right after a right-click");
        app.resume_clock().unwrap();
    });
}

/// The table stays where it is, so a second press finds the same cell: it
/// keeps the keyboard, and two quick ones, by the test's clock, open its
/// text.
#[test]
fn a_cell_pressed_again_still_takes_the_keys() {
    let clock = nsh_core::time::Clock::manual(std::time::SystemTime::UNIX_EPOCH);
    in_the_middle_by(clock, false, |app| {
        let shown = whole(app);
        let pos = shown[shown.len() / 2];
        let cell = format!("id:measure-cell-{}-{}", pos.row, pos.col);
        // Longer than two presses that count as a double one.
        let settle = |app: &mut nsh_testing::Headless| {
            app.wait(Duration::from_millis(700)).unwrap();
        };
        press_cell(app, pos);
        settle(app);
        press_cell(app, pos);
        settle(app);
        app.press_key("down").unwrap();
        assert_eq!(now().0.active, Pos::new(pos.row + 1, pos.col));
        // A right-click opens nothing here and leaves the keys as they are.
        app.right_click(&cell).unwrap();
        settle(app);
        app.press_key("7").unwrap();
        assert_eq!(now().1, "7", "typed after a right-click");
        app.press_key("escape").unwrap();
        // Two quick presses on a cell not picked before open its text, and
        // Return goes down from it.
        let on = point(px(20.0), px(crate::look::row() / 2.0));
        app.press_at(&cell, on).unwrap();
        app.press_at(&cell, on).unwrap();
        settle(app);
        assert_eq!(now().0.active, pos);
        app.press_key("right").unwrap();
        assert_eq!(now().0.active, pos, "the caret's in its text");
        app.press_key("enter").unwrap();
        assert_eq!(now().0.active, Pos::new(pos.row + 1, pos.col));
        // So do two on the cell picked, and the caret is at the text's end.
        settle(app);
        press_cell(app, pos);
        settle(app);
        app.press_at(&cell, on).unwrap();
        app.press_at(&cell, on).unwrap();
        settle(app);
        let before = now().0.text(pos).to_string();
        assert_eq!(now().1, before, "its text is open");
        app.press_key("8").unwrap();
        assert_eq!(now().1, format!("{before}8"));
        // A press on the cell being typed in goes on from its text, however
        // long after.
        press_cell(app, pos);
        settle(app);
        app.press_key("9").unwrap();
        let typed = now().1;
        assert!(typed.contains(&before) && typed.contains('9'), "{typed}");
    });
}

/// The headings over the row numbers and the names hold nothing to type in:
/// a press there leaves the keys with the cell picked.
#[test]
fn a_press_on_a_heading_without_a_cell_leaves_the_keys() {
    look_at(wide_grid(6, 5), |app| {
        app.wait_for("id:measure-cell-3-2").unwrap();
        for (nth, pos) in [Pos::new(3, 2), Pos::new(4, 3)].into_iter().enumerate() {
            press_cell(app, pos);
            app.press(&format!("role:columnheader >> nth={nth}"))
                .unwrap();
            // Longer than the box waits for the keyboard to come back.
            app.wait(Duration::from_millis(700)).unwrap();
            app.press_key("7").unwrap();
            assert_eq!(
                (now().0.active, now().1),
                (pos, "7".into()),
                "heading {nth}"
            );
        }
    });
}

#[test]
fn a_press_on_a_cell_partly_hidden_moves_by_that_part_alone() {
    in_the_middle(false, |app| {
        let shown = whole(app);
        let (first, last) = (shown[0], *shown.last().unwrap());
        let middle = Pos::new(first.row + 6, first.col + 5);
        for pos in [
            Pos::new(middle.row, first.col - 1),
            Pos::new(middle.row, last.col + 1),
            Pos::new(first.row - 1, middle.col),
            Pos::new(last.row + 1, middle.col),
        ] {
            let before = place(app);
            let [left, right, over, under] = hidden(app, pos);
            // A press on what shows of it.
            let at = cell_at(app, pos).unwrap();
            let on = point(
                px((left + at.size.width.0 - right) / 2.0),
                px((over + at.size.height.0 - under) / 2.0),
            );
            assert!(left + right + over + under > 1.0, "{pos:?} shows whole");
            let id = format!("id:measure-cell-{}-{}", pos.row, pos.col);
            app.press_at(&id, on).unwrap();
            assert_eq!(now().0.active, pos);
            let want = (before.0 - left + right, before.1 - over + under);
            assert!(near(place(app), want), "{pos:?}: {:?}", place(app));
            // The second click of two, where the first was, is on it too.
            let under_pointer = at.origin + on - cell_at(app, pos).unwrap().origin;
            app.press_at(&id, under_pointer).unwrap();
            assert_eq!(now().0.active, pos);
            assert!(near(place(app), want), "{pos:?} again");
            app.press_key("escape").unwrap();
            roll(app, before.0 - want.0, before.1 - want.1);
            assert!(near(place(app), before));
        }
    });
}

/// The keys move the table by what of the next cell doesn't show: a row at
/// a time down and up, and sideways clear of the edge that fades.
#[test]
fn the_keys_bring_the_next_cell_in_by_no_more_than_that_takes() {
    in_the_middle(false, |app| {
        let shown = whole(app);
        let (first, last) = (shown[0], *shown.last().unwrap());
        let fade = crate::look::TABLE_FADE;
        let (low, right) = (last.row, last.col);
        for (from, key, steps) in [
            (Pos::new(low - 1, right - 1), "down", 4),
            (Pos::new(low, right - 1), "enter", 2),
            (Pos::new(first.row + 1, first.col + 1), "up", 4),
            (Pos::new(first.row, first.col + 1), "shift+enter", 2),
            (Pos::new(low - 3, right - 1), "tab", 4),
            (Pos::new(low - 3, right), "right", 2),
            (Pos::new(low - 3, first.col + 1), "left", 4),
            (Pos::new(low - 3, first.col), "shift+tab", 2),
        ] {
            // Back in the middle, from a cell at the edge the key goes to.
            let now_at = place(app);
            roll(app, 655.0 - now_at.0, 301.0 - now_at.1);
            press_cell(app, from);
            let start = place(app);
            assert!(near(start, (655.0, 301.0)), "{key}: {start:?}");
            for step in 0..steps {
                let (before, was) = (place(app), now().0.active);
                let next = match key {
                    "down" | "enter" => Pos::new(was.row + 1, was.col),
                    "up" | "shift+enter" => Pos::new(was.row - 1, was.col),
                    "tab" | "right" => Pos::new(was.row, was.col + 1),
                    _ => Pos::new(was.row, was.col - 1),
                };
                let [left, right, over, under] = hidden(app, next);
                app.press_key(key).unwrap();
                assert_eq!(now().0.active, next, "{key} {step}");
                let clear = |part: f32| if part > 0.0 { part + fade } else { 0.0 };
                let want = (
                    before.0 - clear(left) + clear(right),
                    before.1 - over + under,
                );
                assert!(near(place(app), want), "{key} {step}: {:?}", place(app));
                app.wait_for("id:measure-cell-box").unwrap();
            }
            assert_ne!(place(app), start, "{key} went past the edge");
        }
    });
}

#[test]
fn typing_pasting_and_undo_leave_the_table_where_it_is() {
    for remakes in [false, true] {
        in_the_middle(remakes, |app| {
            let shown = whole(app);
            let (first, last) = (shown[0], *shown.last().unwrap());
            let at = place(app);
            press_cell(app, last);
            app.type_text("id:measure-cell-box", "12").unwrap();
            assert_eq!(place(app), at, "typing");
            app.press_key("escape").unwrap();
            app.set_clipboard(Some("1\t2\r\n3\t4".into()));
            app.press_key("mod+v").unwrap();
            assert_eq!(now().0.text(last), "1");
            assert!(near(place(app), at), "paste: {:?}", place(app));
            app.press_key("mod+z").unwrap();
            assert_eq!(now().0.text(last), "");
            assert!(near(place(app), at), "undo: {:?}", place(app));
            app.press_key("shift+mod+z").unwrap();
            assert_eq!(now().0.text(last), "1");
            assert!(near(place(app), at), "redo: {:?}", place(app));
            app.press_key("backspace").unwrap();
            assert_eq!(now().0.text(last), "");
            assert!(near(place(app), at), "delete: {:?}", place(app));
            // A value kept by a press on another cell.
            app.type_text("id:measure-cell-box", "9").unwrap();
            press_cell(app, first);
            assert_eq!(now().0.text(last), "9");
            assert!(near(place(app), at), "press: {:?}", place(app));
        });
    }
}

/// The cells made since the list was last emptied, by name: each was drawn,
/// however soon the table went elsewhere.
static CELLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn take_cells(batch: &nsh_core::MountBatch) {
    for item in &batch.items {
        if let nsh_core::MountItem::ViewProps { props, .. } = item
            && let Some(name) = &props.test_id
            && name.starts_with("measure-cell-")
        {
            CELLS.lock().unwrap().push(name.to_string());
        }
    }
}

/// Explore makes the page again as a change is kept. The new table is drawn
/// where the one before it was from the first: it stood at its start until
/// the next frame, held back here, and that showed on a busy Mac.
#[test]
fn a_table_made_again_is_never_drawn_at_its_start() {
    let clock = nsh_core::time::Clock::manual(std::time::SystemTime::UNIX_EPOCH);
    in_the_middle_by(clock, true, |app| {
        let at = place(app);
        let last = *whole(app).last().unwrap();
        press_cell(app, last);
        app.set_clipboard(Some("1\t2\r\n3\t4".into()));
        for (what, key, text) in [
            ("paste", "mod+v", "1"),
            ("undo", "mod+z", ""),
            ("redo", "shift+mod+z", "1"),
            ("delete", "backspace", ""),
        ] {
            CELLS.lock().unwrap().clear();
            app.pause_clock().unwrap();
            app.press_key(key).unwrap();
            assert_eq!(now().0.text(last), text, "{what}");
            assert!(near(place(app), at), "{what}: {:?}", place(app));
            let made = std::mem::take(&mut *CELLS.lock().unwrap());
            let name = |pos: Pos| format!("measure-cell-{}-{}", pos.row, pos.col);
            assert!(made.contains(&name(last)), "{what}: made again");
            assert!(!made.contains(&name(Pos::new(1, 1))), "{what}: its start");
            app.resume_clock().unwrap();
            app.wait(Duration::from_millis(400)).unwrap();
            assert!(near(place(app), at), "{what}, later: {:?}", place(app));
            assert_eq!(now().0.active, last, "{what}");
        }
    });
}

/// Rows and columns that go away with an undo: the table shows the nearest
/// that are left, and stays there as they come back.
#[test]
fn a_table_that_shrinks_shows_the_nearest_that_is_left() {
    for remakes in [false, true] {
        in_the_middle(remakes, |app| {
            let far = point(px(5000.0), px(5000.0));
            app.wheel("id:measure-grid", far).unwrap();
            let end = place(app);
            let last = *whole(app).last().unwrap();
            press_cell(app, last);
            let ten = vec![["7"; 10].join("\t"); 10].join("\r\n");
            app.set_clipboard(Some(ten));
            app.press_key("mod+v").unwrap();
            assert_eq!((now().0.rows(), now().0.cols()), (49, 49));
            app.wheel("id:measure-grid", far).unwrap();
            let further = place(app);
            assert!(further.0 > end.0 + 500.0 && further.1 > end.1 + 100.0);
            for (what, key, rows) in [
                ("undo", "mod+z", 40),
                ("redo", "shift+mod+z", 49),
                ("undo again", "mod+z", 40),
            ] {
                app.press_key(key).unwrap();
                assert_eq!(now().0.rows(), rows, "{what}");
                assert!(
                    near(place(app), end),
                    "{remakes} {what}: {:?} for {end:?}",
                    place(app)
                );
                assert_eq!(now().0.active, last, "{what}");
            }
        });
    }
}

/// ⌘Z picks the cell it changed: out of view, it stays there, and ⌘Z goes
/// on undoing, then the arrows bring the cell beside it into view.
#[test]
fn undo_goes_on_with_its_cell_out_of_view() {
    for remakes in [false, true] {
        in_the_middle(remakes, |app| {
            let last = *whole(app).last().unwrap();
            press_cell(app, last);
            for value in ["1", "2"] {
                app.type_text("id:measure-cell-box", value).unwrap();
                app.press_key("up").unwrap();
            }
            app.wheel("id:measure-grid", point(px(-5000.0), px(-5000.0)))
                .unwrap();
            assert!(near(place(app), (0.0, 0.0)));
            press_cell(app, Pos::new(2, 2));
            app.type_text("id:measure-cell-box", "3").unwrap();
            app.press_key("enter").unwrap();
            for (left, undone) in [(2, "3"), (1, "2"), (0, "1")] {
                app.press_key("mod+z").unwrap();
                let texts = now()
                    .0
                    .cells
                    .iter()
                    .flatten()
                    .filter(|c| !c.is_empty())
                    .count();
                assert_eq!(texts, left, "{undone} undone");
                assert!(near(place(app), (0.0, 0.0)), "{:?}", place(app));
                app.wait(Duration::from_millis(400)).unwrap();
            }
            assert_eq!(now().0.active, last);
            assert_eq!(cell_at(app, last), None);
            // Nothing is emptied or pasted over unseen.
            app.press_key("shift+mod+z").unwrap();
            assert_eq!(now().0.text(last), "1");
            app.press_key("backspace").unwrap();
            app.press_key("mod+v").unwrap();
            assert_eq!(now().0.text(last), "1");
            let next = Pos::new(now().0.active.row - 1, last.col);
            app.press_key("up").unwrap();
            assert_eq!(now().0.active, next);
            app.wait_for("id:measure-cell-box").unwrap();
            assert_eq!(hidden(app, next), [0.0; 4]);
        });
    }
}

/// Scrolled away while it is typed in, a cell keeps what was typed, and the
/// keys go on.
#[test]
fn a_cell_scrolled_away_as_it_is_typed_in_keeps_the_keys() {
    for remakes in [false, true] {
        in_the_middle(remakes, |app| {
            let last = *whole(app).last().unwrap();
            press_cell(app, last);
            app.type_text("id:measure-cell-box", "7").unwrap();
            app.wheel("id:measure-grid", point(px(-5000.0), px(-5000.0)))
                .unwrap();
            app.wait(Duration::from_millis(400)).unwrap();
            assert_eq!(cell_at(app, last), None);
            assert_eq!((now().0.text(last), now().1.as_str()), ("7", ""));
            app.press_key("mod+z").unwrap();
            assert_eq!(now().0.text(last), "", "{remakes}");
            app.press_key("up").unwrap();
            assert_eq!(now().0.active, Pos::new(last.row - 1, last.col));
            // What an input method had not ended goes with the box, and the
            // table still hears the keys and a press.
            app.compose("id:measure-cell-box", "ni").unwrap();
            app.wheel("id:measure-grid", point(px(-5000.0), px(-5000.0)))
                .unwrap();
            app.wait(Duration::from_millis(400)).unwrap();
            app.press_key("down").unwrap();
            assert_eq!(now().0.active, last, "{remakes}");
            app.compose("id:measure-cell-box", "ni").unwrap();
            app.wheel("id:measure-grid", point(px(-5000.0), px(-5000.0)))
                .unwrap();
            let first = Pos::new(1, 1);
            press_cell(app, first);
            app.type_text("id:measure-cell-box", "5").unwrap();
            app.press_key("tab").unwrap();
            assert_eq!(now().0.text(first), "5");
            assert_eq!(now().0.active, Pos::new(1, 2));
        });
    }
}

/// A value typed in the spare column or row makes the table larger as the
/// cell beside it is picked: that one comes into view too.
#[test]
fn a_table_that_grows_shows_the_cell_picked_in_its_new_part() {
    for (rows, remakes) in [(6, false), (40, false), (6, true), (40, true)] {
        let mut s = wide_grid(rows, 40);
        s.remakes = remakes;
        look_at(s, |app| {
            app.type_text("id:measure-cell-box", "").unwrap();
            app.wheel("id:measure-grid", point(px(5000.0), px(5000.0)))
                .unwrap();
            let last = *whole(app).last().unwrap();
            press_cell(app, last);
            assert_eq!(last, Pos::new(rows, 40));
            for (key, by) in [("tab", (0, 1)), ("enter", (1, 0))] {
                for _ in 0..4 {
                    let was = now().0.active;
                    app.type_text("id:measure-cell-box", "5").unwrap();
                    app.press_key(key).unwrap();
                    let next = Pos::new(was.row + by.0, was.col + by.1);
                    assert_eq!(now().0.active, next);
                    app.wait_for("id:measure-cell-box").unwrap();
                    let box_at = frame(app, "id:measure-cell-box");
                    let all = cells_box(app);
                    assert!(
                        box_at.left() >= all.left()
                            && box_at.left() + px(40.0) <= all.right() + px(0.5)
                            && box_at.top() >= all.top() - px(0.5)
                            && box_at.bottom() <= all.bottom() + px(0.5),
                        "{rows} {remakes} {next:?}: {box_at:?} in {all:?}"
                    );
                }
            }
        });
    }
}

#[test]
fn a_table_scrolled_away_from_its_picked_cell_stays_as_the_page_is_made_again() {
    in_the_middle(false, |app| {
        assert_eq!(now().0.active, Pos::new(1, 1));
        let at = place(app);
        for _ in 0..2 {
            app.press("id:remake-page").unwrap();
            app.wait(Duration::from_millis(200)).unwrap();
            assert!(near(place(app), at), "{:?}", place(app));
        }
    });
}

/// The edge a cell was picked at shows it whole, and fades again once the
/// table is scrolled.
#[test]
fn a_cell_picked_under_the_fade_is_read_where_it_is() {
    in_the_middle(false, |app| {
        let ends = |app: &nsh_testing::Headless| {
            let mask = mask(app);
            (mask[0].0, mask[3].0)
        };
        assert_eq!(ends(app), (0.0, 0.0));
        // Both ends of the table show part of a cell: 50 more and the last
        // whole one is under the fade.
        let all = cells_box(app);
        let last = *whole(app).last().unwrap();
        let gap = (all.right() - cell_at(app, last).unwrap().right()).0;
        app.wheel("id:measure-grid", point(px(10.0 - gap), px(0.0)))
            .unwrap();
        press_cell(app, Pos::new(last.row, last.col - 3));
        assert_eq!(ends(app), (0.0, 0.0));
        press_cell(app, last);
        assert_eq!(ends(app), (0.0, 1.0));
        app.type_text("id:measure-cell-box", "1").unwrap();
        assert_eq!(ends(app), (0.0, 1.0));
        app.wheel("id:measure-grid", point(px(5.0), px(0.0)))
            .unwrap();
        assert_eq!(ends(app), (0.0, 0.0));
    });
}

/// Beside a result: what it was made from. A value left out is in no count
/// and no comparison there, and a change made since, which waits for R,
/// changes nothing of what is said.
#[test]
fn a_result_speaks_of_the_values_it_was_made_from() {
    let leave_out = |f: &mut MeasureFacts, grid: &mut Grid, row, col| {
        let pos = Pos::new(row, col);
        assert!(super::kept::leave_out(f, grid, pos, "a spill".into()));
    };
    let shown = |f: &MeasureFacts, made: &Grid, now: &Grid, reply: &QuickResult| {
        let spec = spec::compare_spec("tables/t.tsv", f, made, "0.1.0").expect("nothing waits");
        assert!(!spec.left_out.is_empty());
        let read = (f.clone(), made.clone());
        let mut s = Drawn::new(data(f.clone()), now.clone());
        s.outcome = Some(Outcome::from_reply(spec, read, 1, reply).unwrap());
        s.behind = made != now;
        texts(s)
    };

    // Groups side by side: Vehicle's second experiment is left out, then a
    // third one far from the rest is typed.
    let (mut grid, mut f, _) = answered();
    leave_out(&mut f, &mut grid, 2, 1);
    let mut later = grid.clone();
    later.set(Pos::new(3, 2), "900");
    for now in [&grid, &later] {
        let said = shown(&f, &grid, now, &super::made_up::psa_reply());
        let look = said.iter().find(|t| t.starts_with("the grey lines"));
        let look = look.expect("what to look at");
        assert!(look.contains("above Vehicle in all four"), "{look}");
        assert!(!said.iter().any(|t| t.contains("900) is far")), "{said:?}");
        has(&said, "1 value left out: Exp 2, Vehicle (a spill).");
    }

    // Two things varied: one place has two values, of three experiments.
    let (mut grid, mut f) = pasted(super::made_up::VIABLE);
    let mut reply = super::made_up::two_way_reply();
    reply.facts["groups"][0]["n"] = 2.into();
    leave_out(&mut f, &mut grid, 2, 1);
    for (repeat, want) in [
        (
            sandhill_proto::RepeatIs::Experiment,
            "3 experiments: the test compares inside each experiment.",
        ),
        (
            sandhill_proto::RepeatIs::Sample,
            "2 to 3 separate cultures in each place: the places share nothing.",
        ),
    ] {
        f.two_way.as_mut().unwrap().repeat_is = Some(Known::told(repeat));
        let said = shown(&f, &grid, &grid, &reply);
        has(&said, want);
        has(
            &said,
            "2 to 3 values in each place are too few for a test of their shape to tell anything.",
        );
    }

    // Several measures: the last experiment is left out of every one.
    let (mut grid, mut f) = cytokines(true);
    for row in 10..=12 {
        for col in 2..=4 {
            leave_out(&mut f, &mut grid, row, col);
        }
    }
    let said = shown(&f, &grid, &grid, &super::made_up::cytokines_reply());
    has(
        &said,
        "3 measures, each compared on its own, the same way: as ratios, inside each of the 3 experiments.",
    );
}
