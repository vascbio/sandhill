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

#![cfg(target_os = "macos")]

use std::time::Duration;

use nsh_testing::Headless;
use sandhill::notifications::{Act, recorded};
use sandhill_proto::client::Client;
use sandhill_proto::{
    Call, ChipChoice, ChipMethod, ChipSpikeIn, ChipTarget, GuideAgentTool, GuidedLanguage,
    GuidedStatus, GuidedStepId,
};
use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use common::steps::Agent;
use support::guide_bench::{self, blots_world, qpcr_world};
use support::guide_held::{LONG, close, name, open, stands};
use support::guide_peaks::{step, texts, wait_for};
use support::guide_world::{
    World, atac_world, cells_world, changed_world, chip_world, record, try_call,
};
use support::outside::{
    begin, close_project, is_told, nothing_to_say, open_on_welcome, press_notice, told,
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
    let _alone = begin();
    runs_from_its_card(changed_world(), QUALITY);
}

#[test]
fn atacseqs_quality_check_runs_from_its_card() {
    let _alone = begin();
    runs_from_its_card(atac_world("codex"), QUALITY);
}

#[test]
fn chipseqs_quality_check_runs_from_its_card() {
    let _alone = begin();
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
    let _alone = begin();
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
    let _alone = begin();
    runs_from_its_card(qpcr_world("codex"), COMPARE);
}

#[test]
fn western_blots_compare_groups_runs_from_its_card() {
    let _alone = begin();
    runs_from_its_card(blots_world("codex"), COMPARE);
}

#[test]
fn immunofluorescences_image_check_runs_from_its_card() {
    let _alone = begin();
    let w = guide_bench::cells_world("codex");
    runs_from_its_card(w, GuidedStepId::ImageQuality);
}

/// What only a window can say, its card says as the project opens: the
/// project's Python has no omicverse, so Run stays off.
#[test]
fn a_card_says_why_it_cant_run_here() {
    let _alone = begin();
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
    let _alone = begin();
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
    assert_eq!(
        body,
        "Open the project to answer. Nothing runs before you press Run."
    );
    let kept = || {
        let shown = |act: &Act| matches!(act, Act::Close(closed) if *closed == id);
        !recorded().iter().any(shown)
    };

    press_notice(&mut app, &id);
    wait_for(&mut app, &format!("id:project-capsule-{name}"));
    wait_for(&mut app, CARD);
    // Closed unanswered, it still waits, and that is no news. Nor does it
    // go with its agent.
    close_project(&mut app, &w);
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
