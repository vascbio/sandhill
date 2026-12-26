//! An agent's request that comes while its project is closed
//! (`docs/design/done/guide-background-plan.md`, phase 6; Juanjose, 2026-12-22,
//! Q1804 A): the agent hears at once that its card waits, Recent and a
//! notification say so, and the card is on its step's page as the project
//! opens. Nothing runs before Run is pressed there (Juanjose, 2026-12-11,
//! Q1324). In every Guide, on nsh's headless driver; the agent's tool is
//! called as its MCP server calls it.
//!
//! Needs what each Guide's own tests need (`guide_ai*.rs`), and skips with
//! a message as they do.

use std::cell::RefCell;
use std::path::Path;
use std::thread::JoinHandle;
use std::time::Duration;

use nsh_testing::Headless;
use sandhill::notifications::{Act, recorded};
use sandhill_proto::client::Client;
use sandhill_proto::{
    Call, ChipChoice, ChipMethod, ChipSpikeIn, ChipTarget, GuideAgentTool, GuideApproved,
    GuideHolds, GuideStepForm, GuideStepPlan, GuideStepWork, GuidedLanguage, GuidedStatus,
    GuidedStep, GuidedStepId, QuickDeMethod, QuickRequest, StepRun, StepRunStart,
};
use serde_json::{Value, json};

use crate::{common, support};

use common::steps::{Agent, opens};
use support::guide_bench::{self, blots_world, qpcr_world};
use support::guide_held::{
    LONG, close, hold, name, open, open_again, sessions, slow_steps, stands, start_step,
};
use support::guide_peaks::{open_step, step, texts, wait_for};
use support::guide_world::{
    World, atac_world, cells_world, changed_world, chip_world, record, try_call,
};
use support::outside::{
    close_project, is_told, nothing_to_say, open_on_welcome, press_notice, told,
};
use support::{recovery, wait_outside};

const CARD: &str = "id:guide >> id:guide-run-card";
const RUN: &str = "id:guide >> id:guide-run-yes";
const COMPARE: GuidedStepId = GuidedStepId::CompareGroups;
const QUALITY: GuidedStepId = GuidedStepId::Quality;

/// A conversation of Codex's in the project.
fn codex(w: &World) -> Agent {
    recovery::set_env(&w.dir.app_daemon(&w.exe).unwrap(), &w.home, &w.state);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let client = Client::connect_unix(&w.socket).await.unwrap();
        Agent::new(&client, &w.project, "Codex", None).await
    })
}

/// Its program ends; the conversation stays.
fn stops(w: &World, codex: &Agent) {
    let terminal = codex.author.conversation.clone();
    try_call(&w.socket, Call::StopTerminal { terminal }).unwrap();
}

/// It asks for `step` alone, and hears that its card waits.
fn asks(w: &World, codex: &Agent, step: GuidedStepId) {
    let reply = try_call(
        &w.socket,
        Call::GuideAgent {
            project: w.project.clone(),
            tool: GuideAgentTool::Run,
            params: json!({"step": step}),
            agent: Some(codex.author.agent.clone()),
            conversation: Some(codex.author.conversation.clone()),
        },
    );
    let reply = reply.unwrap();
    assert_eq!(reply["status"], "waiting", "{reply}");
}

/// The project's row in Recent, whether its agent still runs or not.
fn row(w: &World, words: &str) -> String {
    format!(
        "id:project-{} >> id:project-state >> text:{words}",
        w.project
    )
}

fn enabled(app: &Headless) -> bool {
    app.screen().enabled(RUN).unwrap_or(false)
}

/// The project opened with the card that Codex left: on its step's page,
/// with nothing run yet.
fn found(w: &World, step: GuidedStepId) -> Headless {
    let before = stands(w, step);
    asks(w, &codex(w), step);
    let mut app = open(w);
    wait_for(&mut app, CARD);
    assert_eq!(stands(w, step), before);
    app
}

/// Asked for with the project closed, `step` runs from its card, once Run
/// is pressed there, in Codex's name.
fn runs_from_its_card(w: Option<World>, id: GuidedStepId) {
    let Some(w) = w else { return };
    let (_, before) = stands(&w, id);
    let mut app = found(&w, id);
    wait_outside_on(&mut app, "Run to be ready", enabled);
    // It is ready, and starts nothing by itself.
    app.wait(Duration::from_secs(1)).unwrap();
    assert_eq!(stands(&w, id).1, before);
    app.press(RUN).unwrap();
    wait_outside_on(&mut app, "the step's result", |_| {
        stands(&w, id).1 == before + 1
    });
    let analysis = record(&w.project);
    let ran = step(&analysis, id).history.last().unwrap();
    assert_eq!(ran.author.as_ref().unwrap().agent, "Codex");
    app.wait_for_gone(CARD, LONG).unwrap();
    close(app, w);
}

fn wait_outside_on(app: &mut Headless, what: &str, done: impl Fn(&Headless) -> bool) {
    for _ in 0..600 {
        if done(app) {
            return;
        }
        app.wait(Duration::from_millis(200)).unwrap();
    }
    panic!("{what}\n{}", texts(app));
}

#[test]
fn bulk_rnaseqs_quality_check_runs_from_its_card() {
    runs_from_its_card(changed_world(), QUALITY);
}

#[test]
fn atacseqs_quality_check_runs_from_its_card() {
    runs_from_its_card(atac_world("codex"), QUALITY);
}

#[test]
fn chipseqs_quality_check_runs_from_its_card() {
    let choice = ChipChoice {
        method: ChipMethod::ChipSeq,
        antibody: "CTCF".into(),
        target: ChipTarget::Factor,
        spike_in: ChipSpikeIn::None,
    };
    runs_from_its_card(chip_world("codex", choice), QUALITY);
}

#[test]
fn single_cells_quality_check_runs_from_its_card() {
    let Some(w) = cells_world("codex", GuidedLanguage::R) else {
        return;
    };
    // Its samples are confirmed first, which only the analyst does.
    let mut app = open(&w);
    wait_for(&mut app, "text:Every sample has raw counts.");
    wait_for(&mut app, "text:Ready to continue");
    app.press("id:guided-continue").unwrap();
    wait_for(&mut app, "id:guided-run");
    close_project(&mut app, &w);
    drop(app);
    runs_from_its_card(Some(w), QUALITY);
}

#[test]
fn rtqpcrs_compare_groups_runs_from_its_card() {
    runs_from_its_card(qpcr_world("codex"), COMPARE);
}

#[test]
fn western_blots_compare_groups_runs_from_its_card() {
    runs_from_its_card(blots_world("codex"), COMPARE);
}

#[test]
fn immunofluorescences_image_check_runs_from_its_card() {
    let w = guide_bench::cells_world("codex");
    runs_from_its_card(w, GuidedStepId::ImageQuality);
}

/// What only a window can say, its card says as the project opens: the
/// project's Python has no omicverse, so Run stays off.
#[test]
fn a_card_says_why_it_cant_run_here() {
    let Some(w) = cells_world("codex", GuidedLanguage::Python) else {
        return;
    };
    let before = record(&w.project);
    let mut app = found(&w, QUALITY);
    wait_for(
        &mut app,
        &format!("{CARD} >> text:/Missing Python packages: omicverse/"),
    );
    assert!(!enabled(&app));
    assert_eq!(record(&w.project), before);
    app.press("id:guide >> id:guide-run-no").unwrap();
    app.wait_for_gone(CARD, LONG).unwrap();
    close(app, w);
}

/// Told once, though the agent asks again and again; a press opens the
/// project on the card, which isn't told again there; and once it is
/// answered neither Recent nor macOS has it any more.
#[test]
fn a_card_that_waits_is_told_outside_its_project() {
    let Some(w) = qpcr_world("codex") else {
        return;
    };
    // Its place in Recent.
    let mut app = open(&w);
    wait_for(&mut app, "id:guide-header");
    close_project(&mut app, &w);
    nothing_to_say(&mut app, &w);

    let codex = codex(&w);
    for _ in 0..3 {
        asks(&w, &codex, COMPARE);
    }
    let said = "Codex asks to run Compare groups";
    wait_for(&mut app, &row(&w, said));
    is_told(&mut app, &w, 1);
    let [id, title, body] = told(&w).remove(0);
    let name = name(&w);
    assert_eq!(title, format!("{name}: Codex asks to run compare groups"));
    assert_eq!(body, "Open the project to press Run or Don’t Run.");
    let kept = || {
        let shown = |act: &Act| matches!(act, Act::Close(closed) if *closed == id);
        !recorded().iter().any(shown)
    };

    press_notice(&mut app, &id);
    wait_for(&mut app, &format!("id:project-capsule-{name}"));
    wait_for(&mut app, CARD);
    wait_outside(&mut app, "its R", LONG, || !sessions(&w).is_empty());
    // Closed unanswered, it still waits, and that is no news. Nor does it
    // go with its agent.
    close_project(&mut app, &w);
    // As quitting does: the next Sandhill would still find that R.
    wait_outside(&mut app, "R to end", LONG, || sessions(&w).is_empty());
    wait_for(&mut app, &row(&w, said));
    stops(&w, &codex);
    wait_for(&mut app, &row(&w, said));
    drop(app);

    // Nor is it to a Sandhill that finds it there.
    let mut app = open_on_welcome(&w);
    wait_for(&mut app, &row(&w, said));
    app.wait(Duration::from_secs(1)).unwrap();
    assert_eq!(told(&w).len(), 1);
    assert!(kept());
    drop(app);
    let mut app = open(&w);
    wait_for(&mut app, CARD);
    app.press("id:guide >> id:guide-run-no").unwrap();
    app.wait_for_gone(CARD, LONG).unwrap();
    close_project(&mut app, &w);
    nothing_to_say(&mut app, &w);
    assert_eq!(stands(&w, COMPARE), (GuidedStatus::NotRun, 0));

    // Answered while its notification shows, that goes too.
    let codex = self::codex(&w);
    asks(&w, &codex, COMPARE);
    is_told(&mut app, &w, 2);
    let [id, ..] = told(&w).remove(1);
    press_notice(&mut app, &id);
    wait_for(&mut app, CARD);
    app.press("id:guide >> id:guide-run-no").unwrap();
    wait_outside(&mut app, "the notification to go", LONG, || {
        recorded().contains(&Act::Close(id.clone()))
    });
    close(app, w);
}

/// It asks for `steps` with the project open, and waits for the answer as
/// long as it takes.
fn asks_here(w: &World, codex: &Agent, steps: &[GuidedStepId]) -> JoinHandle<Value> {
    asks_with(w, codex, steps, json!({}))
}

/// The same, with `changes` to the first step's choices.
fn asks_with(
    w: &World,
    codex: &Agent,
    steps: &[GuidedStepId],
    changes: Value,
) -> JoinHandle<Value> {
    let socket = w.socket.clone();
    let call = Call::GuideAgent {
        project: w.project.clone(),
        tool: GuideAgentTool::Run,
        params: json!({"step": steps[0], "then": steps[1..], "changes": changes}),
        agent: Some(codex.author.agent.clone()),
        conversation: Some(codex.author.conversation.clone()),
    };
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let client = Client::connect_unix(&socket).await.unwrap();
            client.call(call).await.unwrap()
        })
    })
}

/// What `step` is asked for, once it runs.
fn asked_for(app: &mut Headless, w: &World, step: GuidedStepId) -> Vec<QuickRequest> {
    let requests = RefCell::default();
    wait_outside_on(app, "the later step to run", |_| {
        let project = w.project.clone();
        let run: Option<StepRun> = recovery::call(&w.socket, Call::CurrentStepRun { project });
        let run = run.filter(|run| run.step == Some(step));
        *requests.borrow_mut() = run.map(|run| run.requests).unwrap_or_default();
        !requests.borrow().is_empty()
    });
    requests.into_inner()
}

/// Bulk RNA-seq whose Find changed genes never ran.
fn unchanged_world() -> Option<World> {
    let w = changed_world()?;
    let mut analysis = record(&w.project);
    let ids = [GuidedStepId::Changed, GuidedStepId::Pathways];
    for step in analysis.steps.iter_mut().filter(|s| ids.contains(&s.id)) {
        *step = GuidedStep::new(step.id);
    }
    let project = w.project.clone();
    let analysis = Box::new(analysis);
    try_call(&w.socket, Call::GuidedSave { project, analysis }).unwrap();
    Some(w)
}

fn method(requests: &[QuickRequest]) -> QuickDeMethod {
    let method = requests.iter().find_map(|request| match request {
        QuickRequest::Differential { settings, .. } => Some(settings.method),
        _ => None,
    });
    method.expect("it finds changed genes")
}

fn picks(app: &mut Headless, w: &World, method: &str) {
    let pick = format!("id:guide >> text:{method}");
    open_step(app, &w.project, GuidedStepId::Changed, &pick);
    app.press(&pick).unwrap();
}

/// A window that had the project open says this of the approved card's later
/// steps, and closes.
fn window_says(
    w: &World,
    says: impl FnOnce(GuideApproved) -> (Vec<GuideStepPlan>, Vec<GuideStepForm>),
) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let window = Client::connect_unix(&w.socket).await.unwrap();
        opens(&window, &w.project).await;
        let project = || w.project.clone();
        let card = Call::ApprovedGuideRun { project: project() };
        let card: Option<GuideApproved> = window.call(card).await.unwrap();
        let card = card.unwrap();
        let approved = card.id.clone();
        let held = sandhill_daemon::quick::folder::card(Path::new(&w.project)).unwrap();
        let holds = GuideHolds::of(&record(&w.project), &held);
        let (plans, forms) = says(card);
        let chosen = Call::ApprovedChoices {
            project: project(),
            approved,
            holds,
            plans,
            forms,
        };
        window.call::<Value>(chosen).await.unwrap();
    });
}

/// The last thing chosen on a later step's page is what it runs with
/// (`docs/design/done/guide-background-plan.md`, section 11), though it
/// never ran before and only the window's form has it: in another window,
/// and with no window there.
#[test]
fn a_later_step_keeps_its_choices_as_the_project_closes() {
    let Some(w) = unchanged_world() else {
        return;
    };
    let changed = GuidedStepId::Changed;
    slow_steps(&w);
    let mut app = open(&w);
    picks(&mut app, &w, "edgeR");
    let codex = codex(&w);
    let answer = asks_here(&w, &codex, &[QUALITY, changed]);
    open_step(&mut app, &w.project, QUALITY, CARD);
    start_step(&mut app, &w, QUALITY, RUN);
    // Closed and opened again before it begins.
    close_project(&mut app, &w);
    open_again(&mut app, &w);
    wait_for(&mut app, "id:guided-stop");
    std::fs::remove_file(hold(&w)).unwrap();
    let requests = asked_for(&mut app, &w, changed);
    assert_eq!(method(&requests), QuickDeMethod::Edger);
    wait_outside(&mut app, "its result", LONG, || stands(&w, changed).1 == 1);
    assert_eq!(answer.join().unwrap()["status"], "completed");
    close(app, w);
}

/// Chosen after Run, before the step begins: with the window open it would
/// have used that, and it does with the project closed.
#[test]
fn a_later_step_takes_the_choices_that_the_window_closed_with() {
    let Some(w) = unchanged_world() else {
        return;
    };
    let changed = GuidedStepId::Changed;
    slow_steps(&w);
    let mut app = open(&w);
    let codex = codex(&w);
    let answer = asks_here(&w, &codex, &[QUALITY, changed]);
    open_step(&mut app, &w.project, QUALITY, CARD);
    start_step(&mut app, &w, QUALITY, RUN);
    picks(&mut app, &w, "limma-voom");
    close_project(&mut app, &w);
    std::fs::remove_file(hold(&w)).unwrap();
    let requests = asked_for(&mut app, &w, changed);
    assert_eq!(method(&requests), QuickDeMethod::Limma);
    wait_outside(&mut app, "its result", LONG, || stands(&w, changed).1 == 1);
    assert_eq!(answer.join().unwrap()["status"], "completed");
    close(app, w);
}

/// It couldn't begin then, as its R was no longer there: its page says so
/// once the project is open, with that choice, and still does when the
/// tables have been read. Another choice ends it for good, though the
/// project closes right after it.
#[test]
fn a_later_step_that_couldnt_begin_says_so_until_a_choice_changes() {
    let Some(w) = unchanged_world() else {
        return;
    };
    let changed = GuidedStepId::Changed;
    let line = "text:/^Codex asked for this step, but it couldn’t begin while the project was \
                closed\\. Sandhill found no R to run this step in\\.$/";
    slow_steps(&w);
    let mut app = open(&w);
    let codex = codex(&w);
    let answer = asks_here(&w, &codex, &[QUALITY, changed]);
    open_step(&mut app, &w.project, QUALITY, CARD);
    start_step(&mut app, &w, QUALITY, RUN);
    picks(&mut app, &w, "limma-voom");
    close_project(&mut app, &w);
    window_says(&w, |card| {
        let run = StepRunStart {
            session: "gone".into(),
            step: Some(changed),
            ..StepRunStart::default()
        };
        let plan = GuideStepPlan {
            step: changed,
            work: GuideStepWork::Run {
                kernel: None,
                run: Box::new(run),
            },
        };
        (vec![plan], card.forms)
    });
    std::fs::remove_file(hold(&w)).unwrap();
    let answer = answer.join().unwrap();
    assert_eq!(answer["status"], "stopped", "{answer}");

    open_again(&mut app, &w);
    open_step(&mut app, &w.project, changed, line);
    let weights = "id:guide >> text:Estimate sample quality weights";
    wait_for(&mut app, weights);
    let read = |app: &Headless| app.screen().enabled("id:guided-run").unwrap_or(false);
    wait_outside_on(&mut app, "the tables to be read", read);
    app.wait(Duration::from_secs(1)).unwrap();
    assert!(app.screen().matches(line).unwrap(), "{}", texts(&app));
    picks(&mut app, &w, "edgeR");
    close_project(&mut app, &w);
    open_again(&mut app, &w);
    open_step(&mut app, &w.project, changed, "id:guide >> text:edgeR");
    wait_outside_on(&mut app, "the tables to be read", read);
    assert!(!app.screen().matches(line).unwrap(), "{}", texts(&app));
    assert_eq!(stands(&w, changed).1, 0);
    close(app, w);
}

/// The same with the project open all the while.
#[test]
fn a_later_step_takes_the_last_choice_in_its_window() {
    chosen_after_run(false);
}

/// The background program was killed right after that choice, whether it had
/// it by then or not: the window still shows it, and goes on with it.
#[test]
fn a_lost_connection_undoes_no_choice() {
    chosen_after_run(true);
}

fn chosen_after_run(lost: bool) {
    let Some(mut w) = unchanged_world() else {
        return;
    };
    let changed = GuidedStepId::Changed;
    slow_steps(&w);
    let mut app = open(&w);
    // It hears nothing once its connection is lost.
    let _answer = asks_here(&w, &codex(&w), &[QUALITY, changed]);
    open_step(&mut app, &w.project, QUALITY, CARD);
    start_step(&mut app, &w, QUALITY, RUN);
    picks(&mut app, &w, "limma-voom");
    if lost {
        w.serve.kill().unwrap();
        w.serve.wait().unwrap();
        wait_for(&mut app, "text:/^The connection ended/");
        w.serve = recovery::serve(&w.exe, &w.home, &w.state, None);
        connects_again(&mut app);
        wait_for(&mut app, "id:guided-stop");
    }
    std::fs::remove_file(hold(&w)).unwrap();
    let requests = asked_for(&mut app, &w, changed);
    assert_eq!(method(&requests), QuickDeMethod::Limma);
    wait_outside(&mut app, "its result", LONG, || stands(&w, changed).1 == 1);
    close(app, w);
}

/// The connection drops after a choice, and the step that runs ends before
/// it is back: the next one begins with that choice all the same, as it had
/// gone to the background program at once. One made with no connection can
/// reach only a step that still waits, so the page then shows what the step
/// ran with.
#[test]
fn a_choice_counts_when_the_connection_drops() {
    let Some(w) = unchanged_world() else {
        return;
    };
    let changed = GuidedStepId::Changed;
    slow_steps(&w);
    let mut app = open(&w);
    let _answer = asks_here(&w, &codex(&w), &[QUALITY, changed]);
    open_step(&mut app, &w.project, QUALITY, CARD);
    start_step(&mut app, &w, QUALITY, RUN);
    picks(&mut app, &w, "limma-voom");
    chosen_so_far(&mut app, &w, 2);
    // The program that the app speaks to the background one through, which
    // goes on.
    let me = std::process::id().to_string();
    let attached = std::process::Command::new("/usr/bin/pkill")
        .args(["-P", &me, "-f", "attach"])
        .status()
        .unwrap();
    assert!(attached.success());
    wait_for(
        &mut app,
        "text:/those after it with the choices made so far/",
    );
    picks(&mut app, &w, "edgeR");
    std::fs::remove_file(hold(&w)).unwrap();
    wait_outside(&mut app, "its result", LONG, || stands(&w, changed).1 == 1);
    let ran = record(&w.project);
    let requests = &step(&ran, changed).requests;
    assert_eq!(method(requests), QuickDeMethod::Limma);
    connects_again(&mut app);
    open_step(&mut app, &w.project, changed, "id:guided-change");
    close(app, w);
}

/// How often the background program has been told the choices of the steps
/// left: `times` by now.
fn chosen_so_far(app: &mut Headless, w: &World, times: u32) {
    wait_outside_on(app, "the choice to arrive", |_| {
        let project = w.project.clone();
        let card: Option<GuideApproved> =
            recovery::call(&w.socket, Call::ApprovedGuideRun { project });
        card.expect("the card is there").chosen >= times
    });
}

fn connects_again(app: &mut Headless) {
    app.press("id:main-menu").unwrap();
    app.press("id:mm-guided-layout").unwrap();
    wait_for(app, "id:device-capsule");
    app.press("id:device-capsule").unwrap();
    wait_for(app, "id:c-connect");
    app.press("id:c-connect").unwrap();
    wait_for(app, "id:guide-header");
}

/// The same project is open on two computers: a choice made on one is on
/// the page of the other, so the step begins with it whichever starts it.
#[test]
fn a_choice_in_another_window_is_on_this_page_too() {
    let Some(w) = unchanged_world() else {
        return;
    };
    let changed = GuidedStepId::Changed;
    slow_steps(&w);
    let mut app = open(&w);
    let codex = codex(&w);
    let answer = asks_here(&w, &codex, &[QUALITY, changed]);
    open_step(&mut app, &w.project, QUALITY, CARD);
    start_step(&mut app, &w, QUALITY, RUN);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let window = Client::connect_unix(&w.socket).await.unwrap();
        opens(&window, &w.project).await;
        let project = || w.project.clone();
        let card = Call::ApprovedGuideRun { project: project() };
        let card: Option<GuideApproved> = window.call(card).await.unwrap();
        let mut card = card.unwrap();
        let mut forms = std::mem::take(&mut card.forms);
        forms.retain(|form| form.step == changed);
        forms[0].form["form"]["method"] = json!(QuickDeMethod::Limma);
        let chosen = Call::ApprovedChoices {
            project: project(),
            approved: card.id,
            holds: GuideHolds::default(),
            plans: Vec::new(),
            forms,
        };
        let taken: Option<u32> = window.call(chosen).await.unwrap();
        assert_eq!(taken, Some(2));
    });
    let limma = "id:guide >> text:Estimate sample quality weights";
    open_step(&mut app, &w.project, changed, limma);
    std::fs::remove_file(hold(&w)).unwrap();
    let requests = asked_for(&mut app, &w, changed);
    assert_eq!(method(&requests), QuickDeMethod::Limma);
    wait_outside(&mut app, "its result", LONG, || stands(&w, changed).1 == 1);
    assert_eq!(answer.join().unwrap()["status"], "completed");
    close(app, w);
}

/// Choices that this Sandhill can't read, as another version has them: the
/// step doesn't start with others in their place, and the agent hears why.
#[test]
fn a_later_step_whose_choices_cant_be_read_doesnt_start() {
    let Some(w) = unchanged_world() else {
        return;
    };
    let changed = GuidedStepId::Changed;
    let before = stands(&w, changed);
    slow_steps(&w);
    let mut app = open(&w);
    let codex = codex(&w);
    let answer = asks_here(&w, &codex, &[QUALITY, changed]);
    open_step(&mut app, &w.project, QUALITY, CARD);
    start_step(&mut app, &w, QUALITY, RUN);
    close_project(&mut app, &w);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let window = Client::connect_unix(&w.socket).await.unwrap();
        opens(&window, &w.project).await;
        let project = || w.project.clone();
        let card = Call::ApprovedGuideRun { project: project() };
        let card: Option<GuideApproved> = window.call(card).await.unwrap();
        let form = GuideStepForm {
            step: changed,
            form: json!({"newer": 1}),
        };
        let chosen = Call::ApprovedChoices {
            project: project(),
            approved: card.unwrap().id,
            holds: GuideHolds::default(),
            plans: Vec::new(),
            forms: vec![form],
        };
        window.call::<Value>(chosen).await.unwrap();
    });
    open_again(&mut app, &w);
    wait_for(&mut app, "id:guided-stop");
    std::fs::remove_file(hold(&w)).unwrap();
    let answer = answer.join().unwrap();
    assert_eq!(answer["status"], "stopped", "{answer}");
    assert!(answer.to_string().contains("can’t read the choices"));
    assert_eq!(stands(&w, changed), before);
    close(app, w);
}

/// The choices of a step that never ran are in the window's form alone:
/// changed under a waiting card, they are a change as any other.
#[test]
fn a_card_whose_later_steps_choices_changed_cant_run() {
    let Some(w) = unchanged_world() else {
        return;
    };
    let before = stands(&w, QUALITY);
    let mut app = open(&w);
    let answer = asks_here(&w, &codex(&w), &[QUALITY, GuidedStepId::Changed]);
    open_step(&mut app, &w.project, QUALITY, CARD);
    wait_outside_on(&mut app, "Run to be ready", enabled);
    picks(&mut app, &w, "edgeR");
    let said = format!("{CARD} >> text:/Find changed genes’ choices changed/");
    open_step(&mut app, &w.project, QUALITY, &said);
    assert!(!enabled(&app));
    assert_eq!(stands(&w, QUALITY), before);
    // As it was, the card is what it was.
    picks(&mut app, &w, "DESeq2");
    open_step(&mut app, &w.project, QUALITY, CARD);
    wait_outside_on(&mut app, "Run to be ready", enabled);
    app.press("id:guide >> id:guide-run-no").unwrap();
    assert_eq!(answer.join().unwrap()["status"], "declined");
    close(app, w);
}

/// The steps after the first begin by themselves: the card says so before
/// Run, and so does each one's page until its turn. One whose choices are
/// half made by then can't, and its page says whose step it is.
#[test]
fn a_later_step_says_that_it_begins_by_itself() {
    let Some(w) = unchanged_world() else {
        return;
    };
    let changed = GuidedStepId::Changed;
    slow_steps(&w);
    let mut app = open(&w);
    let answer = asks_here(&w, &codex(&w), &[QUALITY, changed]);
    open_step(&mut app, &w.project, QUALITY, CARD);
    says(&mut app, "Then runs Find changed genes.");
    says(
        &mut app,
        "It begins by itself, with the last choices on its page.",
    );
    let turn = |words: &str| format!("id:guide >> id:guide-run-turn >> text:/{words}/");
    let waits = "^Codex asked for this step too\\. It begins by itself after Quality check, with the \
                 last choices on this page\\.$";
    // Not before Run.
    let formula = "id:guide >> text:Write my own formula";
    open_step(&mut app, &w.project, changed, formula);
    assert!(!app.screen().matches("id:guide-run-turn").unwrap());
    open_step(&mut app, &w.project, QUALITY, CARD);
    start_step(&mut app, &w, QUALITY, RUN);
    open_step(&mut app, &w.project, changed, &turn(waits));
    app.press(formula).unwrap();
    std::fs::remove_file(hold(&w)).unwrap();
    // The page has the reason already, so this line leaves it out.
    let halted = "^This is the step that Codex’s request was waiting for\\. It couldn’t begin, so \
                  nothing more of the request runs\\.$";
    wait_for(&mut app, &turn(halted));
    wait_for(&mut app, "text:Choose at least one comparison first.");
    assert_eq!(stands(&w, changed).1, 0);
    let told = answer.join().unwrap();
    assert_eq!(told["status"], "stopped", "{told}");
    close(app, w);
}

/// Applied and not run, a suggestion is still what the page has when the
/// project opens again: History says that it was made. The card beside it
/// doesn't take it for a run.
#[test]
fn an_applied_suggestion_is_there_when_the_project_opens_again() {
    let Some(w) = changed_world() else {
        return;
    };
    let changed = GuidedStepId::Changed;
    let ran = method(&step(&record(&w.project), changed).requests);
    assert_eq!(ran, QuickDeMethod::Deseq2);
    slow_steps(&w);
    let mut app = open(&w);
    let codex = codex(&w);
    let answer = asks_here(&w, &codex, &[changed]);
    open_step(&mut app, &w.project, changed, CARD);
    wait_outside_on(&mut app, "Run to be ready", enabled);
    let suggests = Call::GuideAgent {
        project: w.project.clone(),
        tool: GuideAgentTool::Suggest,
        params: json!({
            "step": "changed", "title": "Use another", "reason": "The groups are small.",
            "changes": {"method": "limma"},
        }),
        agent: Some(codex.author.agent.clone()),
        conversation: Some(codex.author.conversation.clone()),
    };
    try_call(&w.socket, suggests).unwrap();
    wait_for(&mut app, "id:guide-suggestion-s1");
    app.press("id:guide-suggestion-apply-s1").unwrap();
    says(&mut app, "/Find changed genes is out of date/");
    // Only limma-voom has this.
    let limma = "id:guide >> text:Estimate sample quality weights";
    wait_for(&mut app, limma);
    close_project(&mut app, &w);
    assert_eq!(answer.join().unwrap()["status"], "waiting");
    let before = stands(&w, changed);
    assert_eq!(before.0, GuidedStatus::OutOfDate);
    open_again(&mut app, &w);
    open_step(&mut app, &w.project, changed, limma);
    assert_eq!(stands(&w, changed), before);
    app.press("id:guide >> id:guide-run-no").unwrap();
    app.wait_for_gone(CARD, LONG).unwrap();
    start_step(&mut app, &w, changed, "id:guided-run");
    let requests = asked_for(&mut app, &w, changed);
    assert_eq!(method(&requests), QuickDeMethod::Limma);
    // Opened again while it runs, the page has what it runs with, and
    // still does once it is done.
    close_project(&mut app, &w);
    open_again(&mut app, &w);
    open_step(&mut app, &w.project, changed, "id:guided-stop");
    std::fs::remove_file(hold(&w)).unwrap();
    wait_outside(&mut app, "its result", LONG, || {
        stands(&w, changed).1 == before.1 + 1
    });
    wait_for(&mut app, "id:guided-change");
    app.press("id:guided-change").unwrap();
    wait_for(&mut app, limma);
    close(app, w);
}

/// The card in the Guide has a line with these words.
fn says(app: &mut Headless, words: &str) {
    wait_for(app, &format!("{CARD} >> text:{words}"));
}

/// Runs the card, which asks for Find changed genes: what it was asked for.
fn runs_changed(app: &mut Headless, w: &World) -> Vec<QuickRequest> {
    wait_outside_on(app, "Run to be ready", enabled);
    start_step(app, w, GuidedStepId::Changed, RUN);
    let requests = asked_for(app, w, GuidedStepId::Changed);
    std::fs::remove_file(hold(w)).unwrap();
    wait_outside(app, "its result", LONG, || {
        stands(w, GuidedStepId::Changed).1 == 1
    });
    requests
}

/// What History says the agent changed in the run of Find changed genes.
fn changes(w: &World) -> Vec<(String, Option<String>, String)> {
    let analysis = record(&w.project);
    let ran = step(&analysis, GuidedStepId::Changed).history.last();
    let changes = ran.unwrap().changes.iter().cloned();
    changes.map(|row| (row.label, row.from, row.to)).collect()
}

/// The agent names what the page has already (the second reading of phase
/// 6): the card says it all the same, and can't run once the page has
/// another.
#[test]
fn a_card_says_a_choice_that_the_page_has_already() {
    let Some(w) = unchanged_world() else {
        return;
    };
    let changed = GuidedStepId::Changed;
    slow_steps(&w);
    let mut app = open(&w);
    picks(&mut app, &w, "edgeR");
    let answer = asks_with(&w, &codex(&w), &[changed], json!({"method": "edger"}));
    open_step(&mut app, &w.project, changed, CARD);
    says(&mut app, "Method  edgeR");
    wait_outside_on(&mut app, "Run to be ready", enabled);
    picks(&mut app, &w, "DESeq2");
    says(&mut app, "/Find changed genes’ choices changed/");
    assert!(!enabled(&app));
    assert_eq!(stands(&w, changed).1, 0);
    picks(&mut app, &w, "edgeR");
    assert_eq!(method(&runs_changed(&mut app, &w)), QuickDeMethod::Edger);
    assert_eq!(answer.join().unwrap()["status"], "completed");
    assert_eq!(changes(&w), []);
    close(app, w);
}

/// Asked for with the project closed, the page has it as it opens.
#[test]
fn a_card_says_sandhills_own_choice_when_the_agent_names_it() {
    let Some(w) = unchanged_world() else {
        return;
    };
    let changed = GuidedStepId::Changed;
    slow_steps(&w);
    let asked = asks_with(&w, &codex(&w), &[changed], json!({"method": "deseq2"}));
    assert_eq!(asked.join().unwrap()["status"], "waiting");
    let mut app = open(&w);
    says(&mut app, "Method  DESeq2");
    wait_outside_on(&mut app, "Run to be ready", enabled);
    picks(&mut app, &w, "limma-voom");
    says(&mut app, "/Find changed genes’ choices changed/");
    assert!(!enabled(&app));
    assert_eq!(stands(&w, changed).1, 0);
    picks(&mut app, &w, "DESeq2");
    assert_eq!(method(&runs_changed(&mut app, &w)), QuickDeMethod::Deseq2);
    assert_eq!(changes(&w), []);
    close(app, w);
}

/// The page had it as the agent asked. Opened again, a step that never ran
/// starts on Sandhill's own choice: the card says that it changes this one.
#[test]
fn a_card_says_what_it_changes_on_the_page_there_is_now() {
    let Some(w) = unchanged_world() else {
        return;
    };
    let changed = GuidedStepId::Changed;
    slow_steps(&w);
    let mut app = open(&w);
    picks(&mut app, &w, "edgeR");
    let answer = asks_with(&w, &codex(&w), &[changed], json!({"method": "edger"}));
    open_step(&mut app, &w.project, changed, CARD);
    close_project(&mut app, &w);
    assert_eq!(answer.join().unwrap()["status"], "waiting");
    open_again(&mut app, &w);
    says(&mut app, "Method  DESeq2 → edgeR");
    assert_eq!(method(&runs_changed(&mut app, &w)), QuickDeMethod::Edger);
    let change = ("Method".into(), Some("DESeq2".into()), "edgeR".into());
    assert_eq!(changes(&w), [change]);
    close(app, w);
}

/// The batches are said and guarded as the method is.
#[test]
fn a_card_says_the_batches_that_the_page_has_already() {
    let Some(w) = unchanged_world() else {
        return;
    };
    let changed = GuidedStepId::Changed;
    slow_steps(&w);
    let mut app = open(&w);
    // Beside day, which only it could take.
    let chooses = |app: &mut Headless, choice: usize| {
        app.press("id:guide >> id:de-batch").unwrap();
        let choice = format!("id:de-batch-choice-{choice}");
        wait_for(app, &choice);
        app.press(&choice).unwrap();
        app.wait_for_gone(&choice, LONG).unwrap();
    };
    open_step(&mut app, &w.project, changed, "id:guide >> id:de-batch");
    chooses(&mut app, 1);
    let batch = json!({"mode": "model", "factor": "day"});
    let answer = asks_with(&w, &codex(&w), &[changed], json!({"batch": batch}));
    says(&mut app, "Batch handling  Batch in the model");
    says(&mut app, "/^Which factor identifies the batches.*day$/");
    wait_outside_on(&mut app, "Run to be ready", enabled);
    chooses(&mut app, 0);
    says(&mut app, "/Find changed genes’ choices changed/");
    assert!(!enabled(&app));
    app.press("id:guide >> id:guide-run-no").unwrap();
    assert_eq!(answer.join().unwrap()["status"], "declined");
    assert_eq!(stands(&w, changed).1, 0);
    close(app, w);
}

/// The same for single-cell, whose clusters never ran: the resolution that
/// was typed is the one they are found with.
#[test]
fn clusters_keep_the_resolution_that_was_typed() {
    let Some(w) = cells_world("codex", GuidedLanguage::R) else {
        return;
    };
    slow_steps(&w);
    let clusters = GuidedStepId::Clusters;
    let mut app = open(&w);
    wait_for(&mut app, "text:Ready to continue");
    app.press("id:guided-continue").unwrap();
    start_step(&mut app, &w, QUALITY, "id:guided-run");
    std::fs::remove_file(hold(&w)).unwrap();
    wait_outside(&mut app, "its result", LONG, || stands(&w, QUALITY).1 == 1);
    open_step(&mut app, &w.project, clusters, "id:sc-resolution");
    // After the 0.5 that is there.
    app.type_text("id:sc-resolution", "7").unwrap();
    let answer = asks_here(&w, &codex(&w), &[QUALITY, clusters]);
    open_step(&mut app, &w.project, QUALITY, CARD);
    start_step(&mut app, &w, QUALITY, RUN);
    close_project(&mut app, &w);
    open_again(&mut app, &w);
    wait_for(&mut app, "id:guided-stop");
    std::fs::remove_file(hold(&w)).unwrap();
    let requests = asked_for(&mut app, &w, clusters);
    let resolution = requests.iter().find_map(|request| match request {
        QuickRequest::ScCluster { settings, .. } => Some(settings.resolution),
        _ => None,
    });
    assert_eq!(resolution, Some(0.57));
    wait_outside(&mut app, "its result", LONG, || stands(&w, clusters).1 == 1);
    assert_eq!(answer.join().unwrap()["status"], "completed");
    close(app, w);
}
