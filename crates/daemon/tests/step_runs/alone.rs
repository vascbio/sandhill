//! The steps of an approved card with the project closed (Juanjose,
//! 2026-12-23, `docs/design/done/guide-background-plan.md`, phase 6): Run settled
//! what they ask for, so the daemon begins them itself, in the same R or
//! Python, and the agent hears once what came of it. One that no plan says
//! what to ask for waits for a window.

use sandhill_proto::{
    GUIDE_NOT_BEGUN, GuideAgentTool, GuideHolds, GuideNotBegun, GuideStepForm, GuideStepPlan,
    GuideStepWork,
};

use super::steps::asked;
use super::tables::tables;
use super::*;

/// What a window plans for `run`: `kernel` for when `run`'s session isn't
/// known.
fn plan(run: StepRunStart, kernel: Option<&str>) -> GuideStepPlan {
    GuideStepPlan {
        step: run.step.unwrap(),
        work: GuideStepWork::Run {
            kernel: kernel.map(Into::into),
            run: Box::new(StepRunStart {
                author: None,
                ..run
            }),
        },
    }
}

/// What a page with choices of its own held at Run.
fn form() -> GuideStepForm {
    GuideStepForm {
        step: FIRST,
        form: json!({"resolution": "0.7"}),
    }
}

async fn not_begun(world: &World, client: &Client) -> Option<GuideNotBegun> {
    let project = world.project.clone();
    client.call(Call::StepNotBegun { project }).await.unwrap()
}

/// Run on `card` in a window, which settles `plans`.
async fn approves(
    world: &World,
    window: &Client,
    card: &GuideAsked,
    plans: Vec<GuideStepPlan>,
) -> GuideApproved {
    approves_with(world, window, card, plans, Vec::new()).await
}

/// The same, with what the steps' pages held.
async fn approves_with(
    world: &World,
    window: &Client,
    card: &GuideAsked,
    plans: Vec<GuideStepPlan>,
    forms: Vec<GuideStepForm>,
) -> GuideApproved {
    let approved: Option<GuideApproved> = window
        .call(Call::ApproveGuideRun {
            project: world.project.clone(),
            asked: card.id.clone(),
            rows: Vec::new(),
            plans,
            forms,
        })
        .await
        .unwrap();
    approved.expect("nothing changed")
}

async fn sessions(client: &Client) -> Vec<SessionInfo> {
    let mut all: Vec<SessionInfo> = client.call(Call::ListSessions).await.unwrap();
    all.retain(|session| session.status != SessionStatus::Ended);
    all
}

/// The Guide's R or Python has ended, as nothing needs it any more.
async fn none_left(client: &Client) {
    let started = Instant::now();
    while !sessions(client).await.is_empty() {
        assert!(started.elapsed() < SOON, "R or Python outlives its steps");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn hears(agent: &steps::Agent, times: usize) -> Value {
    until("the agent's answer", || agent.told().len() >= times).await;
    let told = agent.told();
    assert_eq!(told.len(), times, "{told:?}");
    told.last().unwrap().clone()
}

fn ran(world: &World, step: GuidedStepId) -> usize {
    world.record_of(step).history.len()
}

/// When the window goes, or the daemon.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Goes {
    /// Right after Run, before the first step began.
    AtRun,
    InTheFirst,
    /// The same, and the daemon is killed.
    DaemonToo,
}

/// Both steps run to their end, one after the other, once each, in the
/// session that the window had.
#[tokio::test]
async fn an_approved_card_goes_on_with_the_project_closed() {
    for goes in [Goes::AtRun, Goes::InTheFirst, Goes::DaemonToo] {
        for mut world in worlds().await {
            eprintln!("{goes:?}");
            let window = world.first().await;
            let agent = Agent::new(&world).await;
            let card = agent.asks().await.unwrap();
            world.hold();
            let before = world.asked();
            let first = *agent.start(&world, &window);
            // The session is known, so that no other kernel is used.
            let plans = vec![
                plan(first, Some("another")),
                plan(world.start(&window), Some("another")),
            ];
            approves(&world, &window.client, &card, plans).await;
            if goes != Goes::AtRun {
                agent.starts(&world, &window).await;
                until("the first step", || world.asked() == before + 1).await;
            }
            assert!(world.close(window).await.is_empty(), "R is needed");
            until("the first step", || world.asked() == before + 1).await;
            if goes == Goes::DaemonToo {
                world.kill().await;
                world.restart();
            }
            let client = world.client().await;
            assert_eq!(sessions(&client).await.len(), 1);
            assert_eq!((ran(&world, FIRST), ran(&world, STEP)), (0, 0));
            let left = left_of(&world, &client).await.unwrap();
            assert_eq!((left.runs, &left.waits[..]), (Some(FIRST), &[STEP][..]));
            assert!(agent.told().is_empty(), "nothing to tell yet");
            world.release();

            let told = hears(&agent, 1).await;
            assert_eq!(told["status"], "completed", "{told}");
            assert_eq!(told["steps"].as_array().unwrap().len(), 2, "{told}");
            // The stand-in's answer: the real step would have failed.
            assert_eq!(world.asked(), before + 2);
            for step in [FIRST, STEP] {
                let step = world.record_of(step);
                let [line] = &step.history[..] else {
                    panic!("{:?}", step.history)
                };
                assert_eq!(line.author.as_ref(), Some(&agent.author));
                assert_eq!(step.status, GuidedStatus::Done);
            }
            none_left(&client).await;
            assert!(left_of(&world, &client).await.is_none());
            // Whoever opens the project finds the last one's end.
            let run = world.opened_after().await;
            assert_eq!((run.step, how(&run)), (Some(STEP), StepRunHow::Finished));
            assert_eq!(agent.told().len(), 1);
        }
    }
}

/// A window that is there starts the steps itself, though they have plans;
/// one that opens in the middle takes the next.
#[tokio::test]
async fn a_window_that_is_there_starts_them() {
    for world in worlds().await {
        let window = world.first().await;
        let agent = Agent::new(&world).await;
        let card = agent.asks().await.unwrap();
        let before = world.asked();
        let plans = vec![
            plan(*agent.start(&world, &window), None),
            plan(world.start(&window), None),
        ];
        approves(&world, &window.client, &card, plans).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(world.asked(), before, "it is this window's to start");
        world.hold();
        agent.starts(&world, &window).await;
        until("the first step", || world.asked() == before + 1).await;
        world.close(window).await;
        let mut window = world.window().await;
        steps::opens(&window.client, &world.project).await;
        world.release();
        how(&window.ended().await);
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(world.asked(), before + 1);
        let left = left_of(&world, &window.client).await.unwrap();
        assert!(takes(&world, &window, &left).await);
        let mut run = world.start(&window);
        run.author = Some(agent.author.clone());
        let started: StepRunStarted = window
            .client
            .call(Call::StartStepRun {
                project: world.project.clone(),
                run: Box::new(run),
            })
            .await
            .unwrap();
        assert!(started.run.is_some());
        assert_eq!(hears(&agent, 1).await["status"], "completed");
        assert_eq!(world.asked(), before + 2);
    }
}

/// The next step waits for a window when it has no plan, or when a choice
/// is another by then: the agent hears so once, and R ends meanwhile.
#[tokio::test]
async fn a_step_that_needs_a_window_waits_for_one() {
    for (planned, changed) in [(false, false), (true, true)] {
        for world in worlds().await {
            let window = world.first().await;
            let agent = Agent::new(&world).await;
            let card = agent.asks().await.unwrap();
            let mut plans = vec![plan(*agent.start(&world, &window), None)];
            if planned {
                plans.push(plan(world.start(&window), None));
            }
            let before = world.asked();
            world.hold();
            approves(&world, &window.client, &card, plans).await;
            world.close(window).await;
            until("the first step", || world.asked() == before + 1).await;
            if changed {
                let root = Path::new(&world.project);
                let mut card = folder::card(root).unwrap();
                card.cutoffs.lfc += 0.5;
                folder::save_card(root, &card).unwrap();
            }
            world.release();
            let told = hears(&agent, 1).await;
            assert_eq!(told["status"], "waiting", "{told}");
            assert_eq!(told["waiting"], json!([STEP]));
            assert_eq!(told["steps"].as_array().unwrap().len(), 1, "{told}");
            let client = world.client().await;
            none_left(&client).await;
            assert_eq!((ran(&world, FIRST), ran(&world, STEP)), (1, 0));

            // The next window goes on with it.
            let window = world.first().await;
            let left = left_of(&world, &window.client).await.unwrap();
            assert_eq!(left.next(), Some(STEP));
            assert!(takes(&world, &window, &left).await);
            assert_eq!(ran(&world, STEP), 0);
        }
    }
}

/// The Guide as a window that has just read it knows it.
fn holds(world: &World) -> GuideHolds {
    let root = Path::new(&world.project);
    GuideHolds::of(&guided::read(root).unwrap(), &folder::card(root).unwrap())
}

/// Other choices than at Run, said by any window: the steps left go on with
/// the last ones, as they would have in it, and the windows that stay hear
/// them. Nobody else says any.
#[tokio::test]
async fn the_steps_go_on_with_what_the_window_closed_with() {
    for stays in [false, true] {
        for world in worlds().await {
            let window = world.first().await;
            let agent = Agent::new(&world).await;
            let card = agent.asks().await.unwrap();
            let words = |words: &str| StepRunStart {
                words: words.into(),
                ..world.start(&window)
            };
            let first = *agent.start(&world, &window);
            let plans = vec![plan(first, None), plan(words("As at Run"), None)];
            let before = world.asked();
            world.hold();
            approves(&world, &window.client, &card, plans).await;
            agent.starts(&world, &window).await;
            until("the first step", || world.asked() == before + 1).await;

            let says = |words: StepRunStart| {
                let form = json!(words.words);
                Call::ApprovedChoices {
                    project: world.project.clone(),
                    approved: card.id.clone(),
                    holds: holds(&world),
                    plans: vec![plan(words, None)],
                    forms: vec![GuideStepForm { step: STEP, form }],
                }
            };
            let other = world.window().await;
            steps::opens(&other.client, &world.project).await;
            let tools = agent.client().await;
            let state = json!({});
            agent
                .tool(&tools, GuideAgentTool::State, state)
                .await
                .unwrap();
            for client in [&tools, &world.client().await] {
                let theirs = says(words("Of somebody else"));
                assert_eq!(client.call::<Option<u32>>(theirs).await.unwrap(), None);
                assert!(left_of(&world, client).await.unwrap().forms.is_empty());
            }
            let theirs = says(words("In another window"));
            assert_eq!(
                other.client.call::<Option<u32>>(theirs).await.unwrap(),
                Some(2)
            );
            let left = left_of(&world, &window.client).await.unwrap();
            assert_eq!(
                (&left.forms[0].form, left.chosen),
                (&json!("In another window"), 2)
            );
            // Chosen in the window, which has saved the cutoffs with it.
            let root = Path::new(&world.project);
            let mut saved = folder::card(root).unwrap();
            saved.cutoffs.lfc += 0.5;
            folder::save_card(root, &saved).unwrap();
            let last = says(words("As it closed"));
            assert_eq!(
                window.client.call::<Option<u32>>(last).await.unwrap(),
                Some(3)
            );
            world.close(window).await;
            if stays {
                let left = left_of(&world, &other.client).await.unwrap();
                assert_eq!(left.forms[0].form, "As it closed");
                world.release();
                let left = loop {
                    let left = left_of(&world, &other.client).await.unwrap();
                    if left.next() == Some(STEP) {
                        break left;
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                };
                assert!(left.settled && takes(&world, &other, &left).await);
                assert_eq!(world.asked(), before + 1);
                continue;
            }
            world.close(other).await;
            world.release();
            assert_eq!(hears(&agent, 1).await["status"], "completed");
            assert_eq!(world.asked(), before + 2);
            let run = world.current(&world.client().await).await.unwrap();
            assert_eq!((run.step, &*run.words), (Some(STEP), "As it closed"));
        }
    }
}

/// A step that can't begin says why, once, and the ones after it are left
/// out: no such kernel, and a project that isn't trusted any more. The agent
/// hears it, and so does every window that opens the project, also from the
/// next daemon, until the step runs or a window has other choices for it.
#[tokio::test]
async fn a_step_that_cant_begin_is_told() {
    for trusted in [true, false] {
        for mut world in worlds().await {
            let window = world.first().await;
            let agent = Agent::new(&world).await;
            let card = agent.asks().await.unwrap();
            let run = StepRunStart {
                session: String::new(),
                ..*agent.start(&world, &window)
            };
            let kernel = if trusted { "no-such-r" } else { &world.kernel };
            let plans = vec![
                plan(run, Some(kernel)),
                plan(world.start(&window), Some(kernel)),
            ];
            approves_with(&world, &window.client, &card, plans, vec![form()]).await;
            if !trusted {
                // Only what was opened as a project is held back.
                let path = || world.project.clone();
                let open = Call::OpenProject { path: path() };
                window.client.call::<Value>(open).await.unwrap();
                let untrust = Call::UntrustFolder { path: path() };
                window.client.call::<Value>(untrust).await.unwrap();
            }
            world.close(window).await;
            let told = hears(&agent, 1).await;
            assert_eq!(told["status"], "stopped", "{told}");
            let why = told["problem"].as_str().unwrap();
            let expected = if trusted { "didn’t start" } else { "trust" };
            assert!(why.contains(expected), "{why}");
            let client = world.client().await;
            none_left(&client).await;
            assert!(left_of(&world, &client).await.is_none());
            assert!(asked(&client, &world.project).await.is_none());
            assert_eq!((ran(&world, FIRST), ran(&world, STEP)), (0, 0));

            world.kill().await;
            world.restart();
            let client = world.client().await;
            let step = not_begun(&world, &client).await.expect("it is kept");
            assert_eq!((step.step, &*step.agent, &*step.why), (FIRST, "Codex", why));
            assert_eq!(step.form, Some(form()));
            if trusted {
                // Another step's run leaves it; its own doesn't.
                let mut window = world.first().await;
                world.run(&window).await;
                window.ended().await;
                assert!(not_begun(&world, &client).await.is_some());
                let by_hand = StepRunStart {
                    author: None,
                    ..*agent.start(&world, &window)
                };
                let start = Call::StartStepRun {
                    project: world.project.clone(),
                    run: Box::new(by_hand),
                };
                let started: StepRunStarted = window.client.call(start).await.unwrap();
                assert!(started.run.is_some());
                let told =
                    async { while window.told.recv().await.unwrap().method != GUIDE_NOT_BEGUN {} };
                tokio::time::timeout(SOON, told).await.unwrap();
            } else {
                let changed = || Call::NotBegunChanged {
                    project: world.project.clone(),
                    approved: step.id.clone(),
                };
                // Not from one that hasn't the project open.
                client.call::<Value>(changed()).await.unwrap();
                assert!(not_begun(&world, &client).await.is_some());
                world.current(&client).await;
                client.call::<Value>(changed()).await.unwrap();
            }
            assert!(not_begun(&world, &client).await.is_none());
        }
    }
}

/// Stop All ends what would go on by itself, though its window had begun
/// nothing yet: no daemon begins it later.
#[tokio::test]
async fn nothing_goes_on_after_stop_all() {
    for mut world in worlds().await {
        let window = world.first().await;
        let agent = Agent::new(&world).await;
        let card = agent.asks().await.unwrap();
        let plans = vec![
            plan(*agent.start(&world, &window), None),
            plan(world.start(&window), None),
        ];
        approves(&world, &window.client, &card, plans).await;
        let before = world.asked();
        let stop = Call::StopResources { force: false };
        let stopped: Value = window.client.call(stop).await.unwrap();
        assert_eq!(stopped["stopped"], true, "{stopped}");
        let told = hears(&agent, 1).await;
        assert_eq!(told["status"], "stopped", "{told}");
        drop(window);
        world.kill().await;
        world.restart();
        let client = world.client().await;
        assert!(left_of(&world, &client).await.is_none());
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(sessions(&client).await.is_empty());
        assert_eq!((world.asked(), agent.told().len()), (before, 1));
    }
}

/// RT-qPCR and Western blot need no R before Compare groups: the daemon
/// starts it, as the window would have, and the step leaves the same as by
/// hand in the window.
#[tokio::test]
async fn r_starts_for_a_step_with_the_project_closed() {
    for kind in [GuidedKind::Rtqpcr, GuidedKind::WesternBlot] {
        for it in tables(kind).await {
            let world = &it.world;
            let script = || {
                let steps = Path::new(&world.project).join("steps.R");
                let steps = std::fs::read_to_string(steps).unwrap_or_default();
                let calls = steps.lines().filter(|l| l.starts_with("sandhill_quick("));
                calls.map(str::to_string).collect::<Vec<_>>()
            };
            let client = world.client().await;
            // Twice, as a step run again adds other lines than at first.
            let mut run = StepRunStart::default();
            let mut before = Vec::new();
            for _ in 0..2 {
                before = script();
                let mut window = world.window().await;
                run = it.start(&window);
                let id = it.run(&window).await.id;
                let ended = loop {
                    let ended = window.ended().await;
                    if ended.id == id {
                        break ended;
                    }
                };
                assert_eq!(how(&ended), StepRunHow::Finished);
                world.close(window).await;
                none_left(&client).await;
            }
            let (by_hand, by_hand_calls) = (it.left(), script());

            let window = world.client().await;
            steps::opens(&window, &world.project).await;
            let agent = Agent::new(world).await;
            let card = agent.leaves_card(&[it.step]).await.unwrap();
            let run = StepRunStart {
                session: String::new(),
                ..run
            };
            let plans = vec![plan(run, Some(&world.kernel))];
            approves(world, &window, &card, plans).await;
            // The window goes without a word.
            drop(window);
            let told = hears(&agent, 1).await;
            assert_eq!(told["status"], "completed", "{told}");
            assert_eq!(it.history(), (3, false));
            let left = it.left();
            assert_eq!((&left.step, &left.card), (&by_hand.step, &by_hand.card));
            assert!(left.files == by_hand.files, "the same files");
            let calls = script();
            assert_eq!(calls[..by_hand_calls.len()], by_hand_calls);
            assert_eq!(calls[by_hand_calls.len()..], by_hand_calls[before.len()..]);
            none_left(&client).await;
        }
    }
}
