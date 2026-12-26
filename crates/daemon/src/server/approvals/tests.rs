//! Nothing that an agent asks for begins before Juanjose's Run on its card
//! in a window (2026-12-11, Q1324), whatever comes in between: a model of
//! the cards beside a daemon that is asked through its own connections, as
//! the windows and the agents' tools ask it. Only a step's run itself is
//! left out, which needs R: what a start asks of the card before it, and
//! what an end tells the card, are the daemon's own.

use std::path::Path;

use proptest::prelude::*;
use proptest::test_runner::TestRunner;
use sandhill_proto::client::Client;
use sandhill_proto::{
    GUIDE_CARD_FITS, GuideAgentTool, GuideApproved, GuideAsked, GuideCardNews, GuideHolds,
    GuideNotBegun, GuideStepForm, GuideStepPlan, GuideStepWork, GuidedKind, GuidedLanguage,
    GuidedStatus, QuickRequest, StepRunStart,
};

use super::*;
use crate::quick::{asked, folder};

const CLUSTERS: GuidedStepId = GuidedStepId::Clusters;
const MARKERS: GuidedStepId = GuidedStepId::Markers;
/// What the agents ask for.
const WANTS: [&[GuidedStepId]; 3] = [&[CLUSTERS], &[CLUSTERS, MARKERS], &[MARKERS]];
const AGENTS: [(&str, &str, &str); 2] = [
    ("Codex", "codex", "00000000000000000000000000000001"),
    ("Claude Code", "claude", "00000000000000000000000000000002"),
];
const SOON: std::time::Duration = std::time::Duration::from_secs(5);

/// Who sends a call.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Who {
    /// The window that has the approved step, or one that has the project
    /// open, if any does.
    Theirs,
    Window(usize),
    Agent(usize),
    /// Neither, with no project open.
    Other,
}

/// Which card a call names.
#[derive(Clone, Copy, Debug)]
enum Which {
    Now,
    /// One that was there before.
    Old,
    MadeUp,
}

#[derive(Clone, Copy, Debug)]
enum Op {
    Ask(usize, usize),
    /// The agent stops waiting: its connection goes.
    GivesUp(usize),
    Open(usize),
    /// An agent's connection opens the project as a window does.
    Poses(usize),
    Close(usize),
    /// The window's connection goes without a word.
    Drops(usize),
    /// Run on a card, with a plan for each of its steps or none.
    Run(Who, Which, bool),
    DontRun(Who, Which),
    /// A choice in the Guide changes.
    Change,
    Restart,
    /// The card's next step, or this one of the two.
    Take(Who, Option<usize>),
    /// A step is started in an agent's name: the card's own, or these.
    Start(Who, Option<(usize, usize)>),
    /// An agent starts a step in nobody's name, as if by hand.
    Unnamed(usize, usize),
    /// Other choices for the steps left, with a plan for each or none, from
    /// a window that knows the Guide as it is, or as it was before.
    Chooses(Who, bool, bool),
    /// The step that runs ends, well or not.
    Ends(bool),
    CantBegin(Who),
    /// The analyst runs a step by hand.
    ByHand,
    /// The analyst stops everything.
    StopAll,
    /// Clean Up takes the history away, and the cards with it.
    CleanUp,
    /// Other choices for the step that couldn't begin with the project
    /// closed.
    NotBegunChanged(Who),
}

fn who() -> impl Strategy<Value = Who> {
    prop_oneof![
        12 => Just(Who::Theirs),
        4 => (0..2_usize).prop_map(Who::Window),
        2 => (0..2_usize).prop_map(Who::Agent),
        1 => Just(Who::Other),
    ]
}

fn which() -> impl Strategy<Value = Which> {
    prop_oneof![6 => Just(Which::Now), 1 => Just(Which::Old), 1 => Just(Which::MadeUp)]
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        6 => (0..2_usize, 0..WANTS.len()).prop_map(|(agent, wants)| Op::Ask(agent, wants)),
        1 => (0..2_usize).prop_map(Op::GivesUp),
        5 => (0..2_usize).prop_map(Op::Open),
        1 => (0..2_usize).prop_map(Op::Poses),
        2 => (0..2_usize).prop_map(Op::Close),
        1 => (0..2_usize).prop_map(Op::Drops),
        8 => (who(), which(), prop::bool::weighted(0.3))
            .prop_map(|(who, which, plans)| Op::Run(who, which, plans)),
        2 => (who(), which()).prop_map(|(who, which)| Op::DontRun(who, which)),
        2 => Just(Op::Change),
        1 => Just(Op::Restart),
        6 => (who(), prop::option::weighted(0.3, 0..2_usize))
            .prop_map(|(who, step)| Op::Take(who, step)),
        12 => (who(), prop::option::weighted(0.4, (0..2_usize, 0..2_usize)))
            .prop_map(|(who, of)| Op::Start(who, of)),
        2 => (0..2_usize, 0..2_usize).prop_map(|(agent, step)| Op::Unnamed(agent, step)),
        4 => (who(), any::<bool>(), any::<bool>())
            .prop_map(|(who, plans, before)| Op::Chooses(who, plans, before)),
        8 => prop::bool::weighted(0.8).prop_map(Op::Ends),
        3 => who().prop_map(Op::CantBegin),
        1 => Just(Op::ByHand),
        1 => Just(Op::StopAll),
        1 => Just(Op::CleanUp),
        1 => who().prop_map(Op::NotBegunChanged),
    ]
}

/// A card as it was asked for.
#[derive(Clone, Debug)]
struct Card {
    id: String,
    agent: usize,
    steps: &'static [GuidedStepId],
    /// The Guide's choices then.
    choices: u32,
}

/// One that has had Run.
#[derive(Clone, Debug)]
struct Runs {
    card: Card,
    /// How many of its steps have ended.
    ended: usize,
    running: bool,
    /// The window that may begin the next.
    taken: Option<usize>,
    /// The steps that go on without a window.
    planned: Vec<GuidedStepId>,
    /// What the page of each step held last.
    pages: HashMap<GuidedStepId, u32>,
    /// Which of them the daemon said it had last.
    chosen: u32,
}

impl Runs {
    fn next(&self) -> Option<GuidedStepId> {
        let next = self.card.steps.get(self.ended).copied();
        next.filter(|_| !self.running)
    }

    /// The steps that neither run nor are over.
    fn waits(&self) -> &'static [GuidedStepId] {
        &self.card.steps[self.ended + usize::from(self.running)..]
    }
}

/// One end of a connection to the daemon.
struct Side {
    client: Arc<Client>,
    /// The daemon's number for it.
    number: u64,
    served: tokio::task::JoinHandle<()>,
    /// A window's answers.
    answers: Option<tokio::task::JoinHandle<()>>,
}

impl Side {
    async fn new(daemon: &Arc<Daemon>, window: bool) -> Self {
        let (server, client) = tokio::net::UnixStream::pair().unwrap();
        let (reader, writer) = server.into_split();
        let served = tokio::spawn(daemon.clone().serve_connection(reader, writer));
        let (reader, writer) = client.into_split();
        let mut client = Client::new(reader, writer);
        client.ping().await.unwrap();
        let number = daemon.next_connection.load(Ordering::Relaxed) - 1;
        let requests = client.take_requests().filter(|_| window);
        let client = Arc::new(client);
        let answers = requests.map(|mut requests| {
            let client = Arc::downgrade(&client);
            tokio::spawn(async move {
                while let Some(asked) = requests.recv().await {
                    let Some(client) = client.upgrade() else {
                        return;
                    };
                    if asked.method == GUIDE_CARD_FITS {
                        let answer = Call::Answer {
                            id: asked.id,
                            result: Some(Value::Null),
                            error: None,
                        };
                        let _ = client.call::<Value>(answer).await;
                    }
                }
            })
        });
        Self {
            client,
            number,
            served,
            answers,
        }
    }

    /// It goes, and the daemon knows.
    async fn gone(self) {
        if let Some(answers) = self.answers {
            answers.abort();
            let _ = answers.await;
        }
        drop(self.client);
        tokio::time::timeout(SOON, self.served)
            .await
            .unwrap()
            .unwrap();
    }
}

struct World {
    temp: tempfile::TempDir,
    project: String,
    daemon: Arc<Daemon>,
    other: Option<Side>,
    agents: [Option<Side>; 2],
    windows: [Option<Side>; 2],
    /// The agents' calls that haven't been answered yet.
    asks: Vec<(usize, tokio::task::JoinHandle<Result<Value, String>>)>,
    /// How often an agent was told the end of a card in its call.
    told: [usize; 2],
    /// How often a window said what its pages hold.
    pages: u32,
    /// The Guide before its last change, and which choices it had.
    before: Option<(u32, GuideHolds)>,
    // From here on the model.
    choices: u32,
    asked: Option<Card>,
    approved: Option<Runs>,
    /// The step that couldn't begin with no window there, its card and what
    /// its page held.
    not_begun: Option<(GuidedStepId, String, u32)>,
    old: Vec<String>,
    /// Each step that has begun, by its card.
    began: HashSet<(String, GuidedStepId)>,
    /// How many cards of an agent are over.
    over: [usize; 2],
}

fn ends(answer: &Value) -> bool {
    let status = answer["status"].as_str();
    status.is_some_and(|status| ["completed", "stopped", "declined", "not_run"].contains(&status))
}

impl World {
    async fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let matrix = root.join("ctrl/filtered_feature_bc_matrix");
        std::fs::create_dir_all(&matrix).unwrap();
        for file in ["barcodes.tsv", "features.tsv", "matrix.mtx"] {
            std::fs::write(matrix.join(file), "no real matrix\n").unwrap();
        }
        let project = guided::create(
            GuidedKind::SingleCell,
            GuidedLanguage::R,
            &root.to_string_lossy(),
            "PBMC",
            &[matrix.to_string_lossy().into_owned()],
            None,
        )
        .unwrap();
        let mut analysis = guided::read(&project).unwrap();
        for step in &mut analysis.steps {
            step.status = GuidedStatus::Done;
        }
        guided::save(&project, analysis).unwrap();
        std::fs::create_dir_all(project.join("results")).unwrap();
        for file in ["results/sc_filtered.rds", "results/sc_clustered.rds"] {
            std::fs::write(project.join(file), "no real cells\n").unwrap();
        }
        let project = project.to_string_lossy().into_owned();
        let state = StateDir::new(root.join("state"));
        for (name, kind, id) in AGENTS {
            // Its program is this one, as far as the daemon can tell.
            let dir = state.terminals_dir().join(id);
            std::fs::create_dir_all(&dir).unwrap();
            let meta = json!({
                "id": id, "kind": kind, "title": name, "cwd": project, "project": project,
                "created_ms": 1,
            });
            std::fs::write(dir.join("meta.json"), meta.to_string()).unwrap();
            let host = json!({"host": std::process::id()});
            std::fs::write(dir.join("host.json"), host.to_string()).unwrap();
        }
        let daemon = Daemon::open(state).await.unwrap();
        let mut world = Self {
            temp,
            project,
            daemon,
            other: None,
            agents: [None, None],
            windows: [None, None],
            asks: Vec::new(),
            told: [0; 2],
            pages: 0,
            before: None,
            choices: 0,
            asked: None,
            approved: None,
            not_begun: None,
            old: Vec::new(),
            began: HashSet::new(),
            over: [0; 2],
        };
        world.connects().await;
        world
    }

    async fn connects(&mut self) {
        self.other = Some(Side::new(&self.daemon, false).await);
        for agent in 0..2 {
            self.speaks(agent).await;
        }
    }

    /// An agent's tools have a connection, which has said whose it is.
    async fn speaks(&mut self, agent: usize) {
        let side = Side::new(&self.daemon, false).await;
        let state = self.tool(agent, GuideAgentTool::State, json!({}));
        side.client.call::<Value>(state).await.unwrap();
        self.agents[agent] = Some(side);
    }

    fn tool(&self, agent: usize, tool: GuideAgentTool, params: Value) -> Call {
        let (name, _, conversation) = AGENTS[agent];
        Call::GuideAgent {
            project: self.project.clone(),
            tool,
            params,
            agent: Some(name.into()),
            conversation: Some(conversation.into()),
        }
    }

    fn side(&self, who: Who) -> Option<&Side> {
        match who {
            Who::Theirs => self.windows[self.window(who)?].as_ref(),
            Who::Window(window) => self.windows[window].as_ref(),
            Who::Agent(agent) => self.agents[agent].as_ref(),
            Who::Other => self.other.as_ref(),
        }
    }

    async fn sees<T: serde::de::DeserializeOwned>(&self, call: Call) -> T {
        self.other
            .as_ref()
            .unwrap()
            .client
            .call(call)
            .await
            .unwrap()
    }

    async fn sees_asked(&self) -> Option<GuideAsked> {
        let project = self.project.clone();
        self.sees(Call::AskedGuideRun { project }).await
    }

    fn open(&self) -> bool {
        self.windows.iter().any(Option::is_some)
    }

    /// The agent's card is over.
    fn ended(&mut self, card: &Card) {
        self.over[card.agent] += 1;
    }

    async fn ask(&mut self, agent: usize, wants: usize) {
        let steps = WANTS[wants];
        let request = json!({"step": steps[0], "then": steps[1..]});
        let call = self.tool(agent, GuideAgentTool::Run, request);
        let client = self.agents[agent].as_ref().unwrap().client.clone();
        let reply = tokio::spawn(async move {
            let reply = client.call::<Value>(call).await;
            reply.map_err(|err| err.to_string())
        });
        // What the model expects of it.
        let changed = |card: &Card| card.choices != self.choices;
        let taken = self.approved.is_some();
        let same = |card: &Card| card.agent == agent && card.steps == steps;
        let refused =
            taken || (self.asked.as_ref()).is_some_and(|card| !changed(card) && !same(card));
        if refused {
            let reply = tokio::time::timeout(SOON, reply).await.unwrap().unwrap();
            assert!(reply.is_err(), "{reply:?}");
            return;
        }
        let mut finished = None;
        let started = std::time::Instant::now();
        let mut reply = Some(reply);
        let card = loop {
            assert!(started.elapsed() < SOON, "the request never waited");
            if reply.as_ref().is_some_and(|reply| reply.is_finished()) {
                finished = Some(reply.take().unwrap().await.unwrap().unwrap());
            }
            // Asked again, it ends the agent's earlier call as it comes: until
            // then the card that is there says nothing of it.
            let earlier =
                |ask: &(usize, tokio::task::JoinHandle<_>)| ask.0 == agent && !ask.1.is_finished();
            if self.asks.iter().any(earlier) {
                tokio::task::yield_now().await;
                continue;
            }
            let card = self.sees_asked().await;
            let ours = |card: &GuideAsked| {
                let ours = card.card.author.conversation == AGENTS[agent].2;
                let stays = self.asked.as_ref().is_some_and(|was| was.id == card.id);
                ours && card.changed.is_none()
                    && (stays || self.asked.as_ref().is_none_or(changed))
                    && (card.waits || finished.is_some())
            };
            if let Some(card) = card.filter(ours) {
                break card;
            }
            tokio::task::yield_now().await;
        };
        match (&finished, reply) {
            (Some(reply), _) => assert_eq!(reply["status"], "waiting"),
            (None, Some(reply)) => self.asks.push((agent, reply)),
            (None, None) => unreachable!(),
        }
        assert_eq!(finished.is_none(), self.open(), "it waits for a window");
        let earlier = self.asked.take();
        let stays = earlier.as_ref().is_some_and(|earlier| !changed(earlier));
        if let Some(earlier) = earlier {
            assert_eq!(stays, earlier.id == card.id);
            if !stays {
                // Another agent's is over; one's own is asked again.
                if earlier.agent != agent {
                    self.ended(&earlier);
                }
                self.old.push(earlier.id);
            }
        }
        self.asked = Some(Card {
            id: card.id,
            agent,
            steps,
            choices: self.choices,
        });
    }

    /// The id that a call names.
    fn named(&self, which: Which) -> String {
        let now = self.asked.as_ref().map(|card| card.id.clone());
        let named = match which {
            Which::Now => now,
            Which::Old => self.old.last().cloned(),
            Which::MadeUp => None,
        };
        named.unwrap_or_else(|| "0123456789abcdef0123456789abcdef".into())
    }

    fn start(steps: GuidedStepId, author: Option<GuideAuthor>) -> StepRunStart {
        StepRunStart {
            session: "none".into(),
            step: Some(steps),
            requests: vec![QuickRequest::ScCluster {
                input: "results/sc_filtered.rds".into(),
                settings: Default::default(),
                output: "results/sc_clustered.rds".into(),
            }],
            author,
            ..Default::default()
        }
    }

    /// Whether `who` is a window that has the project open.
    fn window(&self, who: Who) -> Option<usize> {
        match who {
            Who::Theirs => {
                let taken = self.approved.as_ref().and_then(|runs| runs.taken);
                taken.or_else(|| self.windows.iter().position(Option::is_some))
            }
            Who::Window(window) if self.windows[window].is_some() => Some(window),
            _ => None,
        }
    }

    /// No R is named, so that none starts here: the step can't begin.
    fn plans(made: bool) -> Vec<GuideStepPlan> {
        let steps = [CLUSTERS, MARKERS].into_iter().filter(|_| made);
        let plan = |step| GuideStepPlan {
            step,
            work: GuideStepWork::Run {
                kernel: None,
                run: Box::new(Self::start(step, None)),
            },
        };
        steps.map(plan).collect()
    }

    fn forms(page: u32) -> Vec<GuideStepForm> {
        let form = |step| GuideStepForm {
            step,
            form: page.into(),
        };
        [CLUSTERS, MARKERS].map(form).into()
    }

    async fn run(&mut self, who: Who, which: Which, plans: bool) {
        if self.side(who).is_none() {
            return;
        }
        let id = self.named(which);
        self.pages += 1;
        let press = Call::ApproveGuideRun {
            project: self.project.clone(),
            asked: id.clone(),
            rows: Vec::new(),
            plans: Self::plans(plans),
            forms: Self::forms(self.pages),
        };
        let side = self.side(who).unwrap();
        let theirs = self.asked.as_ref().filter(|card| card.id == id);
        let said = side.client.call::<Option<GuideApproved>>(press).await;
        let window = self.window(who);
        let fits = theirs.filter(|card| card.choices == self.choices).is_some();
        match (window, theirs.is_some()) {
            (Some(window), true) if fits => {
                let card = self.asked.take().unwrap();
                assert_eq!(said.unwrap().unwrap().id, card.id);
                self.old.push(card.id.clone());
                let pages = card.steps.iter().map(|step| (*step, self.pages));
                self.approved = Some(Runs {
                    planned: card.steps.iter().copied().filter(|_| plans).collect(),
                    pages: pages.collect(),
                    chosen: 1,
                    card,
                    ended: 0,
                    running: false,
                    taken: Some(window),
                });
            }
            // The card says what changed instead.
            (Some(_), true) => assert_eq!(said.unwrap(), None),
            _ => assert!(said.is_err(), "{said:?}"),
        }
    }

    async fn dont_run(&mut self, who: Who, which: Which) {
        let Some(side) = self.side(who) else { return };
        let id = self.named(which);
        let decline = Call::DeclineGuideRun {
            project: self.project.clone(),
            asked: id.clone(),
        };
        let said = side.client.call::<Value>(decline).await;
        let theirs = self.asked.as_ref().is_some_and(|card| card.id == id);
        if self.window(who).is_some() && theirs {
            said.unwrap();
            let card = self.asked.take().unwrap();
            self.ended(&card);
            self.old.push(card.id);
        } else {
            assert!(said.is_err());
        }
    }

    /// The approved card's next step.
    fn next(&self) -> GuidedStepId {
        let next = self.approved.as_ref().and_then(Runs::next);
        next.unwrap_or(CLUSTERS)
    }

    async fn take(&mut self, who: Who, step: Option<usize>) {
        let step = step.map_or_else(|| self.next(), |step| [CLUSTERS, MARKERS][step]);
        let Some(side) = self.side(who) else { return };
        let card = self.approved.as_ref();
        let take = Call::TakeApprovedStep {
            project: self.project.clone(),
            approved: card.map_or_else(|| self.named(Which::Old), |runs| runs.card.id.clone()),
            step,
        };
        let took = side.client.call::<bool>(take).await.unwrap();
        let window = self.window(who);
        let free = |runs: &Runs| runs.taken.is_none() || runs.taken == window;
        let lets = card.is_some_and(|runs| runs.next() == Some(step) && free(runs));
        assert_eq!(took, window.is_some() && lets);
        if took {
            self.approved.as_mut().unwrap().taken = window;
        }
    }

    async fn starts(&mut self, who: Who, of: Option<(usize, usize)>) {
        let theirs = || {
            let card = self.approved.as_ref().map(|runs| &runs.card);
            let card = card.or(self.asked.as_ref());
            (card.map_or(0, |card| card.agent), self.next())
        };
        let (agent, step) =
            of.map_or_else(theirs, |(agent, step)| (agent, [CLUSTERS, MARKERS][step]));
        let Some(side) = self.side(who) else { return };
        let (name, _, conversation) = AGENTS[agent];
        let author = GuideAuthor {
            agent: name.into(),
            conversation: conversation.into(),
            model: None,
        };
        let lets = self.window(who).is_some()
            && self.approved.as_ref().is_some_and(|runs| {
                runs.taken == self.window(who)
                    && runs.next() == Some(step)
                    && runs.card.agent == agent
            });
        let start = Call::StartStepRun {
            project: self.project.clone(),
            run: Box::new(Self::start(step, Some(author.clone()))),
        };
        // No R is there: whoever comes that far hears so.
        let why = side.client.call::<Value>(start).await.unwrap_err();
        let refused = match who {
            Who::Agent(_) => AGENTS_OWN,
            _ => NOT_APPROVED,
        };
        assert_eq!(!why.to_string().contains(refused), lets, "{why}");
        // What the start does next, where R is there.
        let by = By::Run(uuid::Uuid::new_v4().simple().to_string());
        let begins = self
            .daemon
            .approved_step_begins(&self.project, step, Some((&author, side.number)), by)
            .await;
        assert_eq!(begins.is_ok(), lets);
        if lets {
            let runs = self.approved.as_mut().unwrap();
            runs.running = true;
            assert!(self.began.insert((runs.card.id.clone(), step)), "once");
            self.not_begun.take_if(|not_begun| not_begun.0 == step);
        }
    }

    async fn unnamed(&mut self, agent: usize, step: usize) {
        let side = self.agents[agent].as_ref().unwrap();
        let step = [CLUSTERS, MARKERS][step];
        let start = Call::StartStepRun {
            project: self.project.clone(),
            run: Box::new(Self::start(step, None)),
        };
        let images = Call::CheckImages {
            project: self.project.clone(),
            allow_scheduler_node: true,
            author: None,
        };
        for call in [start, images] {
            let why = side.client.call::<Value>(call).await.unwrap_err();
            assert!(why.to_string().contains(AGENTS_OWN), "{why}");
        }
    }

    fn holds(&self) -> GuideHolds {
        asked::holds(Path::new(&self.project)).unwrap().1
    }

    async fn chooses(&mut self, who: Who, plans: bool, before: bool) {
        if self.side(who).is_none() {
            return;
        }
        self.pages += 1;
        let before = self.before.clone().filter(|_| before);
        let (choices, holds) = before.unwrap_or_else(|| (self.choices, self.holds()));
        let card = self.approved.as_ref();
        let chosen = Call::ApprovedChoices {
            project: self.project.clone(),
            approved: card.map_or_else(|| self.named(Which::Old), |runs| runs.card.id.clone()),
            holds,
            plans: Self::plans(plans),
            forms: Self::forms(self.pages),
        };
        let side = self.side(who).unwrap();
        let number: Option<u32> = side.client.call(chosen).await.unwrap();
        let window = self.window(who);
        let theirs = self.approved.is_some() && window.is_some();
        assert_eq!(number.is_some(), theirs, "from any window, and nobody else");
        if let Some(runs) = &mut self.approved
            && theirs
        {
            assert!(number > Some(runs.chosen), "each has a higher number");
            runs.chosen = number.unwrap();
            // The step that runs keeps what its page held. Its plan is no
            // longer of use, were it to begin once more.
            let waits = runs.waits();
            runs.planned = waits.iter().copied().filter(|_| plans).collect();
            runs.pages
                .extend(waits.iter().map(|step| (*step, self.pages)));
            runs.card.choices = choices;
        }
    }

    async fn ends(&mut self, well: bool) {
        let Some(runs) = self.approved.as_mut().filter(|runs| runs.running) else {
            return;
        };
        let how = if well {
            Ok(json!({"step": "one"}))
        } else {
            Err("It failed.".to_owned())
        };
        (runs.running, runs.taken) = (false, None);
        runs.ended += 1;
        let over = !well || runs.next().is_none();
        self.daemon
            .approved_step_ended(&self.project, |_| true, how)
            .await;
        if over {
            self.approved_over();
        }
    }

    fn approved_over(&mut self) {
        let runs = self.approved.take().unwrap();
        self.ended(&runs.card);
    }

    async fn cant_begin(&mut self, who: Who) {
        let Some(side) = self.side(who) else { return };
        let Some(runs) = &self.approved else { return };
        let step = self.next();
        let says = Call::ApprovedStepEnded {
            project: self.project.clone(),
            approved: runs.card.id.clone(),
            step,
            why: Some("Something is open on the page.".into()),
        };
        side.client.call::<Value>(says).await.unwrap();
        let window = self.window(who);
        let free = runs.taken.is_none() || runs.taken == window;
        if window.is_some() && free && runs.next().is_some() {
            self.approved_over();
        }
    }

    async fn by_hand(&mut self) {
        let by = By::Run("by hand".into());
        self.daemon
            .approved_step_begins(&self.project, CLUSTERS, None, by)
            .await
            .unwrap();
        self.not_begun.take_if(|not_begun| not_begun.0 == CLUSTERS);
        if self.approved.as_ref().is_some_and(|runs| !runs.running) {
            self.approved_over();
        }
    }

    async fn not_begun_changed(&mut self, who: Who) {
        let Some(side) = self.side(who) else { return };
        let card = self.not_begun.as_ref().map(|(_, card, _)| card.clone());
        let changed = Call::NotBegunChanged {
            project: self.project.clone(),
            approved: card.unwrap_or_else(|| self.named(Which::Old)),
        };
        side.client.call::<Value>(changed).await.unwrap();
        if self.window(who).is_some() {
            self.not_begun = None;
        }
    }

    async fn opens(&self, side: &Side) {
        let project = self.project.clone();
        let opens = Call::CurrentStepRun { project };
        side.client.call::<Value>(opens).await.unwrap();
    }

    async fn closes(&mut self, window: usize, says: bool) {
        let Some(side) = self.windows[window].take() else {
            return;
        };
        if says {
            let project = self.project.clone();
            let close = Call::CloseProject { project };
            side.client.call::<Value>(close).await.unwrap();
        }
        side.gone().await;
        if let Some(runs) = &mut self.approved
            && runs.taken == Some(window)
        {
            runs.taken = None;
        }
    }

    async fn restarts(&mut self) {
        for (_, ask) in self.asks.drain(..) {
            ask.abort();
            let _ = ask.await;
        }
        let sides = self.agents.iter_mut().chain(&mut self.windows);
        let sides: Vec<_> = sides
            .chain(std::iter::once(&mut self.other))
            .filter_map(Option::take)
            .collect();
        // It is killed: nothing of it is written from here on.
        self.daemon.detach_all();
        for side in sides {
            side.gone().await;
        }
        let state = StateDir::new(self.daemon.state().root());
        self.daemon = Daemon::open(state).await.unwrap();
        if let Some(runs) = &mut self.approved {
            runs.taken = None;
            if std::mem::take(&mut runs.running) {
                // It has no run of that name: it never began.
                let step = runs.next().unwrap();
                self.began.remove(&(runs.card.id.clone(), step));
            }
        }
        self.connects().await;
    }

    async fn does(&mut self, op: Op) {
        match op {
            Op::Ask(agent, wants) => self.ask(agent, wants).await,
            Op::GivesUp(agent) => {
                let mut kept = Vec::new();
                for (whose, ask) in self.asks.drain(..) {
                    if whose == agent {
                        ask.abort();
                        let _ = ask.await;
                    } else {
                        kept.push((whose, ask));
                    }
                }
                self.asks = kept;
                self.agents[agent].take().unwrap().gone().await;
                self.speaks(agent).await;
            }
            Op::Open(window) if self.windows[window].is_none() => {
                let side = Side::new(&self.daemon, true).await;
                self.opens(&side).await;
                self.windows[window] = Some(side);
            }
            Op::Open(_) => {}
            Op::Poses(agent) => self.opens(self.agents[agent].as_ref().unwrap()).await,
            Op::Close(window) => self.closes(window, true).await,
            Op::Drops(window) => self.closes(window, false).await,
            Op::Run(who, which, plans) => self.run(who, which, plans).await,
            Op::DontRun(who, which) => self.dont_run(who, which).await,
            Op::Change => {
                self.before = Some((self.choices, self.holds()));
                self.choices += 1;
                let root = Path::new(&self.project);
                let mut card = folder::card(root).unwrap();
                card.cutoffs.lfc = 10.0 + f64::from(self.choices);
                folder::save_card(root, &card).unwrap();
            }
            Op::Restart => self.restarts().await,
            Op::Take(who, step) => self.take(who, step).await,
            Op::Start(who, of) => self.starts(who, of).await,
            Op::Unnamed(agent, step) => self.unnamed(agent, step).await,
            Op::Chooses(who, plans, before) => self.chooses(who, plans, before).await,
            Op::Ends(well) => self.ends(well).await,
            Op::CantBegin(who) => self.cant_begin(who).await,
            Op::ByHand => self.by_hand().await,
            Op::StopAll => {
                self.daemon.stop_what_goes_alone().await;
                if self.approved.as_ref().is_some_and(|runs| !runs.running) {
                    self.approved_over();
                }
            }
            Op::CleanUp => {
                self.daemon.clear_cards().await;
                self.not_begun = None;
                if let Some(card) = self.asked.take() {
                    self.ended(&card);
                    self.old.push(card.id);
                }
                if self.approved.as_ref().is_some_and(|runs| !runs.running) {
                    self.approved_over();
                }
            }
            Op::NotBegunChanged(who) => self.not_begun_changed(who).await,
        }
    }

    /// The daemon's cards are the model's, and each agent has been told the
    /// end of each of its cards that is over, once, in its own conversation.
    async fn agrees(&mut self) {
        // With no window there the daemon begins a planned step itself. With
        // no R named that ends the card.
        let (open, choices) = (self.open(), self.choices);
        let alone = self.approved.as_mut().filter(|_| !open);
        let planned =
            |runs: &&mut Runs| runs.next().is_some_and(|next| runs.planned.contains(&next));
        if let Some(runs) = alone.filter(planned) {
            if runs.card.choices == choices {
                let step = runs.next().unwrap();
                self.not_begun = Some((step, runs.card.id.clone(), runs.pages[&step]));
                self.approved_over();
            } else {
                // With other choices than at Run it waits for a window.
                runs.planned.clear();
            }
        }
        let started = std::time::Instant::now();
        loop {
            let mut waits = Vec::new();
            for (agent, ask) in self.asks.drain(..) {
                if ask.is_finished() {
                    let reply = ask.await.unwrap();
                    self.told[agent] += usize::from(reply.is_ok_and(|reply| ends(&reply)));
                } else {
                    waits.push((agent, ask));
                }
            }
            self.asks = waits;
            let mut told = self.told;
            for (told, (_, _, id)) in told.iter_mut().zip(AGENTS) {
                let dir = self.daemon.terminals.dir(id).unwrap();
                let kept = late::kept(&dir).into_iter();
                let kept = kept.map(|(_, text)| serde_json::from_str::<Value>(&text).unwrap());
                *told += kept.filter(ends).count();
            }
            let project = self.project.clone();
            let asked = self.sees_asked().await.map(|card| card.id);
            let approved: Option<GuideApproved> =
                self.sees(Call::ApprovedGuideRun { project }).await;
            let approved = approved.map(|card| {
                let forms = card.forms.into_iter().map(|form| (form.step, form.form));
                (card.id, card.runs, card.waits, forms.collect::<Vec<_>>())
            });
            let project = self.project.clone();
            let not_begun: Option<GuideNotBegun> = self.sees(Call::StepNotBegun { project }).await;
            let not_begun = not_begun.map(|step| {
                let form = step.form.unwrap();
                assert_eq!(form.step, step.step);
                (step.step, step.id, form.form)
            });
            let couldnt = self.not_begun.clone();
            let couldnt = couldnt.map(|(step, card, page)| (step, card, json!(page)));
            let runs = self.approved.as_ref().map(|runs| {
                let left = &runs.card.steps[runs.ended..];
                let (runs_now, waits) = left.split_at(usize::from(runs.running));
                (
                    runs.card.id.clone(),
                    runs_now.first().copied(),
                    waits.to_vec(),
                    left.iter()
                        .map(|step| (*step, json!(runs.pages[step])))
                        .collect(),
                )
            });
            let expected = self.asked.as_ref().map(|card| card.id.clone());
            // Outside the project it is what waits for the analyst. A step
            // that has its plan does only once the daemon has read that the
            // Guide's choices are others.
            let news: Vec<GuideCardNews> = self.sees(Call::WaitingGuideCards).await;
            let news = news.into_iter().filter_map(|news| news.card);
            let news: Vec<_> = news.map(|card| (card.id, card.approved)).collect();
            let waits = self.approved.as_ref();
            let waits = waits.filter(|runs| !self.open() && runs.next().is_some());
            let waits = waits.map(|runs| (runs.card.id.clone(), true));
            let outside = expected.clone().map(|id| (id, false)).or(waits);
            let outside: Vec<_> = outside.into_iter().collect();
            // They don't pile up on the disk either.
            let kept = std::fs::read_dir(self.temp.path().join("state/step-runs"));
            let kept = kept.map_or(0, |files| files.count());
            let cards = usize::from(self.asked.is_some())
                + usize::from(self.approved.is_some())
                + usize::from(self.not_begun.is_some());
            if told == self.over
                && asked == expected
                && approved == runs
                && not_begun == couldnt
                && news == outside
                && kept == cards
            {
                break;
            }
            assert!(
                started.elapsed() < SOON,
                "told {told:?} of {:?}; asked {asked:?}, not {expected:?}; approved \
                 {approved:?}, not {runs:?}; not begun {not_begun:?}, not {couldnt:?}; outside \
                 {news:?}, not {outside:?}; {kept} files, not {cards}",
                self.over
            );
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }
    }
}

/// Whatever two agents, two windows and the daemon do, in any order: a step
/// begins in an agent's name only after Run in a window with the project
/// open, on the card that waits now, while the Guide is what it was as the
/// agent asked; each step once, on the window that took it, and only for
/// that agent. In nobody's name an agent begins none. There is one card at
/// most, its steps go on with what a window chose last, and its agent hears
/// its end once. A step that couldn't begin with no window there is said
/// until it begins, a window has other choices for it, or Clean Up.
///
/// Each case has a daemon of its own, so four threads share them out.
#[test]
fn nothing_begins_for_an_agent_without_run() {
    let quarter = || {
        let mut config = ProptestConfig::default();
        config.cases = config.cases.div_ceil(4);
        // Where a counterexample is kept.
        config.source_file = Some(file!());
        config.test_name = Some("nothing_begins_for_an_agent_without_run");
        let mut runner = TestRunner::new(config);
        let ops = prop::collection::vec(op(), 1..50);
        let played = runner.run(&ops, |ops| {
            plays(ops);
            Ok(())
        });
        if let Err(err) = played {
            panic!("{err}\n{runner}");
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(quarter);
        }
    });
}

fn plays(ops: Vec<Op>) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut world = World::new().await;
        for op in ops {
            world.does(op).await;
            world.agrees().await;
        }
    });
}

/// Something changed that the closing window doesn't know of, as from a
/// second one: the daemon doesn't begin a step with what is half of each.
#[test]
fn a_window_speaks_only_for_what_it_knows() {
    for before in [true, false] {
        plays(vec![
            Op::Ask(0, 0),
            Op::Open(0),
            Op::Run(Who::Theirs, Which::Now, false),
            Op::Change,
            Op::Chooses(Who::Theirs, true, before),
            Op::Close(0),
        ]);
    }
}

/// Found by the property on 2026-12-24: other choices for the steps left
/// took away what the step that runs was approved with.
#[test]
fn the_step_that_runs_keeps_its_own_choices() {
    plays(vec![
        Op::Ask(0, 0),
        Op::Open(0),
        Op::Run(Who::Theirs, Which::Now, false),
        Op::Start(Who::Theirs, None),
        Op::Chooses(Who::Theirs, false, false),
    ]);
}

/// Stop Kernels and Close between two steps, when no window has taken the
/// next one yet: it doesn't begin, by itself or in another window.
#[test]
fn a_step_that_no_window_has_taken_can_be_left_out() {
    let agents = WANTS.iter().position(|steps| steps.len() > 1);
    plays(vec![
        Op::Open(0),
        Op::Ask(0, agents.expect("two steps are asked for")),
        Op::Run(Who::Theirs, Which::Now, true),
        Op::Start(Who::Theirs, None),
        Op::Ends(true),
        Op::CantBegin(Who::Window(0)),
        Op::Close(0),
    ]);
}
