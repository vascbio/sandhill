//! Connections that an agent opens by itself, with a command line of its
//! own (Juanjose, 2026-12-25; `docs/decisions/agents.md`): neither Run nor
//! the start of a step is taken on them, while the very same requests from
//! the user's own shell do as they always did. The agents are stand-ins:
//! programs with an agent's name that run what they are given.

use std::os::unix::fs::{PermissionsExt as _, symlink};

use sandhill_daemon::terminal::{Launch, Terminals};
use sandhill_daemon::test_runtime;
use sandhill_proto::{AgentOptions, TERMINAL_SHELL};

use super::steps::asked;
use super::*;

/// Sends each request once the one before is answered, on one connection,
/// and keeps the answers.
const SPEAKS: &str = r#"
import json, os, socket, subprocess, sys
kept, asks, how, *command = sys.argv[1:]
if how == "socket":
    line = socket.socket(socket.AF_UNIX)
    line.connect(command[0])
    says, hears = line.makefile("w"), line.makefile("r")
else:
    pipe = subprocess.PIPE
    line = subprocess.Popen(command, stdin=pipe, stdout=pipe, text=True)
    says, hears = line.stdin, line.stdout
answers = []
for number, ask in enumerate(json.load(open(asks))):
    says.write(json.dumps({"id": number, **ask}) + "\n")
    says.flush()
    while True:
        heard = json.loads(hears.readline())
        if heard["type"] == "response" and heard["id"] == number:
            answers.append(heard)
            break
with open(kept + ".part", "w") as file:
    json.dump(answers, file)
os.rename(kept + ".part", kept)
"#;

/// What speaks to a world's daemon from its terminals.
struct Speakers<'a> {
    world: &'a World,
    python: PathBuf,
}

impl<'a> Speakers<'a> {
    fn new(world: &'a World) -> Option<Self> {
        let python = test_runtime::python()?;
        std::fs::write(world.path("speaks.py"), SPEAKS).unwrap();
        for agent in ["claude", "codex"] {
            let program = world.path(agent);
            // Not its last command, which a shell may become.
            std::fs::write(&program, "#!/bin/sh\n\"$@\"\nexit $?\n").unwrap();
            let runs = std::fs::Permissions::from_mode(0o700);
            std::fs::set_permissions(&program, runs).unwrap();
        }
        let bundle = world.path("Sandhill.app/Contents/MacOS");
        std::fs::create_dir_all(&bundle).unwrap();
        symlink(DAEMON, bundle.join("sandhill")).unwrap();
        Some(Self { world, python })
    }

    fn quoted(&self, path: &str) -> String {
        sandhill_proto::shell_quote(&self.world.path(path).to_string_lossy())
    }

    /// The line that sends `asks` straight to the socket, or through the
    /// bridge `attach` of `program`, and keeps the answers as `name`.
    fn line(&self, name: &str, asks: &[Call], program: Option<&str>) -> String {
        let requests = self.world.path(&format!("{name}-asks.json"));
        std::fs::write(&requests, serde_json::to_vec(asks).unwrap()).unwrap();
        let how = match program {
            None => format!("socket {}", self.quoted("state/sandhilld.sock")),
            Some(program) => format!(
                "bridge {program} --state-dir {} attach",
                self.quoted("state")
            ),
        };
        let python = sandhill_proto::shell_quote(&self.python.to_string_lossy());
        let speaks = self.quoted("speaks.py");
        let asks = self.quoted(&format!("{name}-asks.json"));
        format!("{python} -I -B {speaks} {} {asks} {how}", self.quoted(name))
    }

    /// A terminal of the daemon's that runs `script`: an agent's
    /// conversation, or the user's tab.
    async fn terminal(&self, kind: &str, script: &str) {
        let launch = Launch {
            kind: kind.into(),
            title: "Terminal".into(),
            program: "/bin/sh".into(),
            args: vec!["-c".into(), format!("{script}\nexit $?")],
            env: vec![],
            cwd: self.world.root.clone(),
            project: Some(self.world.project.clone()),
            options: AgentOptions::default(),
            size: None,
            job: None,
        };
        let terminals = Terminals::new(self.world.path("state/terminals"), DAEMON.into());
        terminals.start(launch).await.unwrap();
    }

    /// The answers kept as `name`: what each request brought, or why not.
    async fn answers(&self, name: &str) -> Vec<Result<Value, String>> {
        let file = self.world.path(name);
        until(name, || file.exists()).await;
        let answers: Vec<Value> = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        let answer = |answer: &Value| match answer.get("error") {
            Some(why) => Err(why.to_string()),
            None => Ok(answer["result"].clone()),
        };
        answers.iter().map(answer).collect()
    }
}

/// Run on the card that waits, and the start of a step in nobody's name,
/// from wherever an agent can send them: its conversation, straight and
/// through `attach`, a child of a child of it, and the agent that the user
/// started in a tab. The user's shell in the same tab, once that agent has
/// ended, sends the same and it begins. Everything else is taken from the
/// agents too.
#[tokio::test]
async fn an_agents_own_program_can_not_press_run() {
    let worlds = worlds().await;
    let Some(world) = worlds.first() else {
        return;
    };
    let Some(speakers) = Speakers::new(world) else {
        return;
    };
    let mut window = world.first().await;
    let agent = Agent::new(world).await;
    let card = agent.asks().await.unwrap();
    let project = || world.project.clone();
    let asks = [
        // As a window opens it, and as any program looks and runs code.
        Call::CurrentStepRun { project: project() },
        Call::ListSessions,
        Call::Execute {
            session: window.session.clone(),
            code: "1 + 1".into(),
            cell: None,
            quiet: false,
            by: None,
            quarto_text: None,
            chunk_lines: None,
        },
        Call::ContinueReads { project: project() },
        Call::ContinuePipeline { project: project() },
        // The step's code by itself, with no step named, as the app sends
        // it; there is no such session.
        Call::QuickRun {
            session: "none".into(),
            project: project(),
            request: world.start(&window).requests.remove(0),
            guided_step: None,
        },
        Call::ApproveGuideRun {
            project: project(),
            asked: card.id.clone(),
            rows: Vec::new(),
            plans: Vec::new(),
            forms: Vec::new(),
        },
        Call::StartStepRun {
            project: project(),
            run: Box::new(world.start(&window)),
        },
    ];
    let own = 3;
    let bridge = speakers.quoted("sandhilld");
    symlink(DAEMON, world.path("sandhilld")).unwrap();
    let (claude, codex) = (speakers.quoted("claude"), speakers.quoted("codex"));

    let straight = speakers.line("straight", &asks, None);
    speakers.terminal("claude", &straight).await;
    let attached = speakers.line("attached", &asks, Some(&bridge));
    speakers.terminal("codex", &attached).await;
    let below = speakers.line("below", &asks, None);
    let below = sandhill_proto::shell_quote(&format!("{below}; exit $?"));
    let below = sandhill_proto::shell_quote(&format!("sh -c {below}; exit $?"));
    speakers
        .terminal("claude", &format!("{claude} sh -c {below}"))
        .await;
    // The user's tab: an agent, another through the bridge, and then, once
    // the test has looked, the user.
    let first = speakers.line("first", &asks, None);
    let second = speakers.line("second", &asks, Some(&bridge));
    let mine = speakers.line("mine", &asks, Some(&bridge));
    let waits = format!(
        "until [ -e {} ]; do sleep 0.05; done",
        speakers.quoted("ended")
    );
    let tab = format!("{claude} {first}\n{codex} {second}\n{waits}\n{mine}");
    speakers.terminal(TERMINAL_SHELL, &tab).await;

    for name in ["straight", "attached", "below", "first", "second"] {
        let answers = speakers.answers(name).await;
        for (ask, answer) in asks[..own].iter().zip(&answers) {
            assert!(answer.is_ok(), "{name}, {ask:?}: {answer:?}");
        }
        for (ask, answer) in asks[own..].iter().zip(&answers[own..]) {
            let why = answer.as_ref().expect_err(name);
            assert!(why.contains(AGENTS_OWN), "{name}, {ask:?}: {why}");
            assert!(why.contains("guide_run"), "{why}");
        }
        assert_eq!(answers.len(), asks.len());
    }
    let waiting = asked(&window.client, &world.project).await;
    assert_eq!(waiting.map(|waiting| waiting.id), Some(card.id));
    assert_eq!(left_of(world, &window.client).await, None);
    assert_eq!(world.current(&window.client).await, None);
    assert_eq!(world.asked(), 0, "R or Python was asked for nothing");

    std::fs::write(world.path("ended"), "").unwrap();
    let answers = speakers.answers("mine").await;
    for (ask, answer) in asks.iter().zip(&answers) {
        // There are no reads here to go on with, nor that session, which is
        // another matter.
        let lacks = matches!(
            ask,
            Call::ContinueReads { .. } | Call::ContinuePipeline { .. } | Call::QuickRun { .. }
        );
        assert_eq!(answer.is_err(), lacks, "{ask:?}: {answer:?}");
        assert!(!answer.as_ref().is_err_and(|why| why.contains(AGENTS_OWN)));
    }
    window.ended().await;
    let step = world.record_of(STEP);
    let [line] = &step.history[..] else {
        panic!("{:?}", step.history)
    };
    assert_eq!((step.status, &line.author), (GuidedStatus::Done, &None));
}

/// What isn't an agent's own goes on: an agent outside Sandhill's terminals,
/// which may be what runs these tests, and the app's window, also when an
/// agent has opened the app.
#[tokio::test]
async fn an_app_that_an_agent_opened_is_the_users_window() {
    let worlds = worlds().await;
    let Some(world) = worlds.first() else {
        return;
    };
    let Some(speakers) = Speakers::new(world) else {
        return;
    };
    let project = || world.project.clone();
    let claude = speakers.quoted("claude");
    let opens = Call::CurrentStepRun { project: project() };

    // There are no reads here to go on with, which is another matter.
    let asks = [opens.clone(), Call::ContinueReads { project: project() }];
    let line = speakers.line("outside", &asks, None);
    let line = format!("{claude} {line}\nexit $?");
    let ran = tokio::process::Command::new("/bin/sh")
        .args(["-c", &line])
        .status();
    assert!(ran.await.unwrap().success());
    let answers = speakers.answers("outside").await;
    assert!(answers[0].is_ok(), "{answers:?}");
    let why = answers[1].as_ref().unwrap_err();
    assert!(!why.contains(AGENTS_OWN), "{why}");

    let card = Agent::new(world).await.asks().await.unwrap();
    let run = Call::ApproveGuideRun {
        project: project(),
        asked: card.id.clone(),
        rows: Vec::new(),
        plans: Vec::new(),
        forms: Vec::new(),
    };
    let app = speakers.quoted("Sandhill.app/Contents/MacOS/sandhill");
    let line = speakers.line("app", &[opens, run], Some(&app));
    speakers
        .terminal("claude", &format!("{claude} {line}"))
        .await;
    let answers = speakers.answers("app").await;
    let approved = answers[1].as_ref().expect("Run is taken");
    assert_eq!(approved["id"], json!(card.id), "{answers:?}");
}
