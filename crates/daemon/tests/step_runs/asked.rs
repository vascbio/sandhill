//! An agent's card while it waits for the analyst (Juanjose, 2026-12-11,
//! Q1324; `docs/design/done/guide-background-plan.md`, phase 6): nothing that an
//! agent asks for begins before Run on its card in a window. Asked through
//! the agent's own tool, with a daemon that is killed. No step is run here,
//! so R and Python never start.

use sandhill_proto::GuideAgentTool::{Run, State};
use sandhill_proto::{
    Call, GUIDE_CARD_NEWS, GuideAuthor, GuideCardNews, GuideCardWaits, GuideRunCard,
    GuideRunRequest, GuidedLanguage, StepRunStarted,
};

use super::steps::{asked, opens, press_run};
use super::*;

/// The world of one kernel, with no window in it.
async fn world() -> Option<World> {
    let kernels = common::list_kernels().await;
    let r = kernels.iter().find(|kernel| kernel.language == "R");
    let Some(kernel) = r else {
        sandhill_proto::skips::test(sandhill_proto::skips::kernel("R"));
        return None;
    };
    Some(World::new(GuidedLanguage::R, &kernel.name).await)
}

async fn agent(world: &World, name: &str) -> steps::Agent {
    steps::Agent::new(&world.client().await, &world.project, name, None).await
}

fn wants(steps: &[GuidedStepId]) -> Value {
    json!({"step": steps[0], "then": steps[1..]})
}

/// A connection with the project open, as a window's.
async fn window(world: &World) -> Client {
    let client = world.client().await;
    opens(&client, &world.project).await;
    client
}

async fn decline(client: &Client, project: &str, id: &str) -> Result<Value, ClientError> {
    let decline = Call::DeclineGuideRun {
        project: project.into(),
        asked: id.into(),
    };
    client.call(decline).await
}

/// The step that the agent asked for, sent by itself in its own name.
async fn begins(world: &World, client: &Client, agent: &steps::Agent) -> Result<(), String> {
    starts(world, client, Some(agent.author.clone())).await
}

/// The same, or in nobody's name, as a window starts a step by hand.
async fn starts(world: &World, client: &Client, author: Option<GuideAuthor>) -> Result<(), String> {
    let run = StepRunStart {
        session: "none".into(),
        step: Some(FIRST),
        requests: vec![QuickRequest::ScCluster {
            input: "results/sc_filtered.rds".into(),
            settings: Default::default(),
            output: "results/sc_clustered.rds".into(),
        }],
        author,
        ..Default::default()
    };
    let start = Call::StartStepRun {
        project: world.project.clone(),
        run: Box::new(run),
    };
    let started = client.call::<StepRunStarted>(start).await;
    started.map(|_| ()).map_err(|err| err.to_string())
}

/// Nothing has begun, and the one card on the disk is `card`: a run would
/// have its own folder there. Asked of a run, the daemon would take `client`
/// for a window.
async fn only_waits(world: &World, client: &Client, card: &GuideAsked) {
    assert_eq!(asked(client, &world.project).await.unwrap().id, card.id);
    assert!(left_of(world, client).await.is_none());
    assert!(world.record_of(FIRST).history.is_empty());
    let kept = std::fs::read_dir(world.path("state/step-runs")).unwrap();
    let kept: Vec<_> = kept.map(|file| file.unwrap().file_name()).collect();
    assert_eq!(kept, [format!("asked-{}.json", card.id).as_str()]);
}

/// Asked with the project closed: the agent hears at once that the card
/// waits, and asking again, also after the daemon was killed, is the same
/// card. Whatever the agent sends by itself begins nothing: Run on its own
/// connection, with the real number, a made-up one or an old one, for
/// another analysis, or the step itself. Run in a window does, once.
#[tokio::test]
async fn nothing_an_agent_sends_begins_what_it_asked_for() {
    let Some(mut world) = world().await else {
        return;
    };
    let agent = agent(&world, "Claude Code").await;
    let other = self::agent(&world, "Codex").await;
    let mut tools = agent.client().await;
    let reply = agent.tool(&tools, Run, wants(&[FIRST, STEP])).await;
    let reply = reply.unwrap();
    assert_eq!(reply["status"], "waiting", "{reply}");
    assert_eq!(reply["waiting"], json!([FIRST, STEP]));
    let looks = world.client().await;
    let card = asked(&looks, &world.project).await.unwrap();
    assert_eq!(
        (card.waits, &card.changed, &card.rows),
        (false, &None, &None)
    );

    for restarted in [false, true] {
        if restarted {
            world.kill().await;
            world.restart();
            tools = agent.client().await;
        }
        let looks = world.client().await;
        // Asked again and again it is one card, and no other is taken.
        for _ in 0..3 {
            let again = agent.tool(&tools, Run, wants(&[FIRST, STEP])).await;
            assert_eq!(again.unwrap()["status"], "waiting");
        }
        let why = agent.tool(&tools, Run, wants(&[FIRST])).await.unwrap_err();
        assert!(why.to_string().contains("still waits"), "{why}");
        let theirs = other.client().await;
        let why = other.tool(&theirs, Run, wants(&[FIRST, STEP])).await;
        let why = why.unwrap_err().to_string();
        assert!(why.contains("already has a run or a Run card"), "{why}");
        only_waits(&world, &looks, &card).await;
        let state = agent.tool(&tools, State, json!({})).await.unwrap();
        let said = &state["run_request"];
        assert_eq!(said["asked_by"], "Claude Code", "{said}");
        assert!(said["state"].as_str().unwrap().contains("waits"), "{said}");

        // The agent answers its own card, as a window would.
        opens(&tools, &world.project).await;
        let made_up = GuideAsked {
            id: "0123456789abcdef".into(),
            ..card.clone()
        };
        for card in [&card, &made_up] {
            let why = press_run(&tools, &world.project, card).await.unwrap_err();
            assert!(why.to_string().contains("Only the analyst"), "{why}");
        }
        let why = decline(&tools, &world.project, &card.id).await;
        assert!(why.is_err());
        for author in [Some(agent.author.clone()), None] {
            let why = starts(&world, &tools, author.clone()).await.unwrap_err();
            assert!(why.contains("Nobody pressed Run"), "{why}");
            let images = Call::CheckImages {
                project: world.project.clone(),
                allow_scheduler_node: true,
                author,
            };
            let why = tools.call::<Value>(images).await.unwrap_err();
            assert!(why.to_string().contains("Nobody pressed Run"), "{why}");
        }
        // Nor does it make a window of itself, whose card it would wait for.
        let again = agent.tool(&tools, Run, wants(&[FIRST, STEP])).await;
        assert_eq!(again.unwrap()["status"], "waiting");
        // Somebody who has no window with the project.
        let why = press_run(&looks, &world.project, &card).await;
        assert!(why.is_err());
        only_waits(&world, &looks, &card).await;
    }

    let (one, two) = (window(&world).await, window(&world).await);
    let made_up = GuideAsked {
        id: "0123456789abcdef".into(),
        ..card.clone()
    };
    let why = press_run(&one, &world.project, &made_up).await;
    assert!(why.unwrap_err().to_string().contains("isn’t waiting"));
    let why = begins(&world, &one, &agent).await.unwrap_err();
    assert!(why.contains("Nobody pressed Run"), "{why}");
    only_waits(&world, &one, &card).await;

    // Run, in the one window and then in the other.
    let approved = press_run(&one, &world.project, &card).await.unwrap();
    let approved = approved.expect("nothing changed");
    assert_eq!((&approved.id, approved.next()), (&card.id, Some(FIRST)));
    assert!(press_run(&two, &world.project, &card).await.is_err());
    assert!(asked(&two, &world.project).await.is_none());
    // Only the window that has it starts it: neither the agent nor the
    // other window.
    for client in [&tools, &two] {
        let why = begins(&world, client, &agent).await.unwrap_err();
        assert!(why.contains("Nobody pressed Run"), "{why}");
        if std::ptr::eq(client, &raw const tools) {
            let why = starts(&world, client, None).await.unwrap_err();
            assert!(why.contains("Nobody pressed Run"), "{why}");
        }
        let take = Call::TakeApprovedStep {
            project: world.project.clone(),
            approved: card.id.clone(),
            step: FIRST,
        };
        assert!(!client.call::<bool>(take).await.unwrap());
    }
    // With the session that it names it would begin now.
    let why = begins(&world, &one, &agent).await.unwrap_err();
    assert!(!why.contains("Nobody pressed Run"), "{why}");
}

/// The Guide changes while the card waits: Run starts nothing and the card
/// says what changed, in every window. Asked again, there is a new card,
/// and the old one's Run is nobody's any more.
#[tokio::test]
async fn a_card_that_no_longer_fits_is_not_run() {
    let Some(world) = world().await else {
        return;
    };
    let agent = agent(&world, "Codex").await;
    let tools = agent.client().await;
    let window = window(&world).await;
    let root = Path::new(&world.project);
    let cutoffs = || {
        let mut card = folder::card(root).unwrap();
        card.cutoffs.lfc += 0.5;
        folder::save_card(root, &card).unwrap();
    };
    let ran = || {
        let mut analysis = guided::read(root).unwrap();
        let quality = analysis.steps.iter_mut();
        let quality = quality.into_iter().find(|s| s.id == GuidedStepId::Quality);
        let line = json!({"at_ms": 7, "elapsed_ms": 5});
        let line = serde_json::from_value(line).unwrap();
        quality.unwrap().history.push(line);
        guided::save(root, analysis).unwrap();
    };
    let changes: [(&dyn Fn(), &str); 2] = [
        (&cutoffs, "the cutoffs changed"),
        (&ran, "Quality check ran"),
    ];
    let mut old = Vec::new();
    for (change, words) in changes {
        let card = agent.leaves_card(&[FIRST]).await.unwrap();
        change();
        let run = press_run(&window, &world.project, &card).await.unwrap();
        assert_eq!(run, None, "it doesn't run");
        only_waits(&world, &window, &card).await;
        let now = asked(&window, &world.project).await.unwrap();
        assert_eq!(now.changed.as_deref(), Some(words));
        let state = agent.tool(&tools, State, json!({})).await.unwrap();
        let said = state["run_request"]["state"].as_str().unwrap();
        assert!(said.contains(words) && said.contains("Ask again"), "{said}");
        old.push(card);
    }
    let card = agent.leaves_card(&[FIRST]).await.unwrap();
    for old in &old {
        assert_ne!(old.id, card.id);
        assert!(press_run(&window, &world.project, old).await.is_err());
    }
    only_waits(&world, &window, &card).await;
    assert!(agent.told().is_empty(), "it asked again itself");
    // Another agent's gives way too once it doesn't fit, and is told.
    cutoffs();
    let other = self::agent(&world, "Claude Code").await;
    let new = other.leaves_card(&[FIRST]).await.unwrap();
    let [told] = &agent.told()[..] else {
        panic!("{:?}", agent.told())
    };
    assert_eq!(told["status"], "not_run", "{told}");
    assert!(told["problem"].as_str().unwrap().contains("the cutoffs"));
    let run = press_run(&window, &world.project, &new).await.unwrap();
    assert!(run.is_some(), "this one is of now");
}

/// An agent that waits for the card hears Don't Run itself. One whose
/// project closes hears that the card waits, and one that stopped waiting
/// hears the answer with its next message: each once.
#[tokio::test]
async fn a_waiting_agent_hears_once() {
    let Some(mut world) = world().await else {
        return;
    };
    let agent = agent(&world, "Codex").await;
    let tools = agent.client().await;
    let first = window(&world).await;
    let up = async |client: &Client| loop {
        let card = asked(client, &world.project).await;
        if let Some(card) = card.filter(|card| card.waits) {
            return card;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    let wants = || wants(&[FIRST]);
    let (reply, ()) = tokio::join!(agent.tool(&tools, Run, wants()), async {
        let card = up(&first).await;
        decline(&first, &world.project, &card.id).await.unwrap();
        // Pressed twice, or in another window: once is enough.
        assert!(decline(&first, &world.project, &card.id).await.is_err());
    });
    assert_eq!(reply.unwrap()["status"], "declined");
    assert!(asked(&first, &world.project).await.is_none());

    let (reply, card) = tokio::join!(agent.tool(&tools, Run, wants()), async {
        let card = up(&first).await;
        let project = world.project.clone();
        let close = Call::CloseProject { project };
        first.call::<Value>(close).await.unwrap();
        card
    });
    assert_eq!(reply.unwrap()["status"], "waiting");
    // The window that has closed the project answers nothing any more.
    assert!(press_run(&first, &world.project, &card).await.is_err());
    only_waits(&world, &world.client().await, &card).await;
    assert!(agent.told().is_empty(), "nothing came of it yet");

    world.kill().await;
    world.restart();
    let later = window(&world).await;
    decline(&later, &world.project, &card.id).await.unwrap();
    let [told] = &agent.told()[..] else {
        panic!("{:?}", agent.told())
    };
    assert_eq!(told["status"], "declined", "{told}");
    assert_eq!(told["declined_by"], "the analyst");
    world.kill().await;
    world.restart();
    assert!(asked(&world.client().await, &world.project).await.is_none());
    assert_eq!(agent.told().len(), 1);
}

/// Another build's app replaces the daemon at once, though a card is up and
/// its agent waits. The next daemon has the same card, asked again or not,
/// and nothing has begun. Its answer reaches the agent, once.
#[tokio::test]
async fn an_update_keeps_the_card() {
    let Some(mut world) = world().await else {
        return;
    };
    let agent = agent(&world, "Codex").await;
    let tools = agent.client().await;
    let shows = window(&world).await;
    let (cut, card) = tokio::join!(agent.tool(&tools, Run, wants(&[FIRST])), async {
        let card = loop {
            let card = asked(&shows, &world.project).await;
            if let Some(card) = card.filter(|card| card.waits) {
                break card;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        };
        let build = "another".into();
        let replaced: Value = shows.call(Call::PrepareAttach { build }).await.unwrap();
        assert_eq!(replaced["restart"], true);
        card
    });
    assert!(cut.is_err(), "{cut:?}");
    let ended = tokio::time::timeout(SOON, world.child.wait()).await;
    assert!(ended.unwrap().unwrap().success());

    world.restart();
    only_waits(&world, &world.client().await, &card).await;
    let tools = agent.client().await;
    let again = agent.tool(&tools, Run, wants(&[FIRST])).await.unwrap();
    assert_eq!(again["status"], "waiting", "{again}");
    only_waits(&world, &world.client().await, &card).await;
    assert!(agent.told().is_empty(), "{:?}", agent.told());
    let window = window(&world).await;
    decline(&window, &world.project, &card.id).await.unwrap();
    let [told] = &agent.told()[..] else {
        panic!("{:?}", agent.told())
    };
    assert_eq!(told["status"], "declined", "{told}");
}

/// A connection that follows the device's runs, with no project open.
struct Follows {
    client: Client,
    told: UnboundedReceiver<AppRequest>,
}

impl Follows {
    async fn new(world: &World) -> Self {
        let mut client = world.client().await;
        let told = client.take_requests().unwrap();
        client.call::<Value>(Call::FollowStepRuns).await.unwrap();
        Self { client, told }
    }

    /// What waits on the device, as it is listed.
    async fn listed(&self) -> Vec<GuideCardNews> {
        self.client.call(Call::WaitingGuideCards).await.unwrap()
    }

    /// Waits for news that `it` holds of, and finds the same on the list.
    async fn until(
        &mut self,
        it: impl Fn(Option<&GuideCardWaits>) -> bool,
    ) -> Option<GuideCardWaits> {
        loop {
            let told = tokio::time::timeout(SOON, self.told.recv()).await;
            let told = told.expect("there is news").expect("the daemon is there");
            assert_eq!(told.method, GUIDE_CARD_NEWS);
            let news: GuideCardNews = serde_json::from_value(told.params).unwrap();
            if it(news.card.as_ref()) {
                let listed = self.listed().await;
                let listed: Vec<_> = listed.into_iter().filter_map(|news| news.card).collect();
                assert_eq!(listed, news.card.iter().cloned().collect::<Vec<_>>());
                return news.card;
            }
        }
    }
}

/// Those who follow the device hear what an agent waits for in a project,
/// open or not: its card's Run, and then the project itself, for an
/// approved step that no plan lets go on alone.
#[tokio::test]
async fn those_who_follow_hear_what_waits() {
    let Some(mut world) = world().await else {
        return;
    };
    let agent = agent(&world, "Codex").await;
    let tools = agent.client().await;
    let mut follows = Follows::new(&world).await;
    assert!(follows.listed().await.is_empty());
    let reply = agent.tool(&tools, Run, wants(&[FIRST, STEP])).await;
    assert_eq!(reply.unwrap()["status"], "waiting");
    let waits = follows.until(|card| card.is_some()).await.unwrap();
    let card = asked(&follows.client, &world.project).await.unwrap();
    let expected = GuideCardWaits {
        id: card.id.clone(),
        guide: GuidedKind::SingleCell,
        author: agent.author.clone(),
        step: FIRST,
        approved: false,
        shown: false,
    };
    assert_eq!(waits, expected);

    // Who comes later finds it, also after a restart.
    world.kill().await;
    world.restart();
    let mut follows = Follows::new(&world).await;
    let listed = follows.listed().await;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].project, world.project);
    assert_eq!(listed[0].card.as_ref(), Some(&expected));
    let window = window(&world).await;
    decline(&window, &world.project, &card.id).await.unwrap();
    follows.until(|card| card.is_none()).await;

    // With a window there it is said that one shows it.
    let card = agent.leaves_card(&[FIRST, STEP]).await.unwrap();
    let waits = follows.until(|card| card.is_some()).await.unwrap();
    assert_eq!((&waits.id, waits.shown), (&card.id, true));
    press_run(&window, &world.project, &card).await.unwrap();
    follows.until(|card| card.is_none()).await;
    let close = Call::CloseProject {
        project: world.project.clone(),
    };
    window.call::<Value>(close).await.unwrap();
    let waits = follows.until(|card| card.is_some()).await.unwrap();
    let approved = GuideCardWaits {
        id: card.id.clone(),
        approved: true,
        ..expected
    };
    assert_eq!(waits, approved);
}

/// A card is of one analysis: Run on it in another is nobody's, also in one
/// that has its folder since, whose windows don't show it, and its agent
/// hears that the analysis is gone.
#[tokio::test]
async fn a_card_stays_with_its_analysis() {
    let Some(world) = world().await else {
        return;
    };
    let agent = agent(&world, "Codex").await;
    let tools = agent.client().await;
    let reply = agent.tool(&tools, Run, wants(&[FIRST])).await.unwrap();
    assert_eq!(reply["status"], "waiting");
    let looks = world.client().await;
    let card = asked(&looks, &world.project).await.unwrap();

    let elsewhere = analysis(&world.path("other"), GuidedLanguage::R);
    let client = world.client().await;
    let path = elsewhere.clone();
    let trust = Call::TrustFolder { path };
    client.call::<Value>(trust).await.unwrap();
    opens(&client, &elsewhere).await;
    for project in [&elsewhere, &world.project] {
        assert!(press_run(&client, project, &card).await.is_err());
    }
    assert!(asked(&client, &elsewhere).await.is_none());
    only_waits(&world, &looks, &card).await;

    // The other one takes its folder.
    let project = Path::new(&world.project);
    std::fs::rename(project, world.path("trash")).unwrap();
    std::fs::rename(&elsewhere, project).unwrap();
    let window = window(&world).await;
    assert!(asked(&window, &world.project).await.is_none());
    assert!(press_run(&window, &world.project, &card).await.is_err());
    let [told] = &agent.told()[..] else {
        panic!("{:?}", agent.told())
    };
    assert_eq!(told["status"], "not_run", "{told}");
    let why = told["problem"].as_str().unwrap();
    assert!(why.contains("another one has its folder"), "{why}");
}

/// A card that a newer Sandhill wrote down, or that can't be read, is left
/// as it is, and nobody can run it from here.
#[tokio::test]
async fn a_newer_sandhills_card_is_left_alone() {
    let Some(mut world) = world().await else {
        return;
    };
    let agent = agent(&world, "Codex").await;
    let tools = agent.client().await;
    let request = GuideRunRequest {
        step: FIRST,
        changes: Default::default(),
        then: Vec::new(),
    };
    let ask = serde_json::to_value(&request).unwrap();
    agent.tool(&tools, Run, ask).await.unwrap();
    let card = asked(&world.client().await, &world.project).await.unwrap();
    let author = agent.author.clone();
    assert_eq!(card.card, GuideRunCard { request, author });
    world.kill().await;
    let file = world.path("state/step-runs");
    let file = file.join(format!("asked-{}.json", card.id));
    let mut newer: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    newer["version"] = json!(newer["version"].as_i64().unwrap() + 1);
    std::fs::write(&file, newer.to_string()).unwrap();
    world.restart();
    let window = window(&world).await;
    assert!(asked(&window, &world.project).await.is_none());
    assert!(press_run(&window, &world.project, &card).await.is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), newer.to_string());
    assert!(agent.told().is_empty());
}
