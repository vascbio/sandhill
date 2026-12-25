//! A Guide's step as a window runs it: the daemon carries it to its end.

use std::path::PathBuf;
use std::time::Duration;

use sandhill_daemon::terminal::{Launch, Terminals};
use sandhill_proto::client::{Client, ClientError};
use sandhill_proto::{
    AgentOptions, Call, GuideAgentTool, GuideApproved, GuideAsked, GuideAuthor, GuidedStepId,
    StepRun, StepRunHow, StepRunStart, StepRunStarted,
};
use serde_json::{Value, json};

const LOOK: Duration = Duration::from_millis(20);

/// An agent's conversation in a project: its program is a stand-in that
/// says nothing, and its tools are called from here, on connections of
/// their own.
pub struct Agent {
    pub author: GuideAuthor,
    project: String,
    /// The conversation's.
    folder: PathBuf,
    state: PathBuf,
}

impl Agent {
    /// `name` is "Claude Code" or "Codex". The daemon is asked where it
    /// keeps its conversations.
    pub async fn new(client: &Client, project: &str, name: &str, model: Option<&str>) -> Self {
        let kept: Value = client.call(Call::StorageInventory).await.unwrap();
        let entries = kept["entries"].as_array().unwrap();
        let terminals = entries.iter().find(|entry| entry["id"] == "terminals");
        let terminals = PathBuf::from(terminals.unwrap()["path"].as_str().unwrap());
        // The app's tests say where it is as they start the app.
        let host = option_env!("CARGO_BIN_EXE_sandhilld").map(PathBuf::from);
        let host = host.or_else(|| std::env::var_os("SANDHILL_DAEMON").map(Into::into));
        let started = Terminals::new(terminals.clone(), host.unwrap())
            .start(Launch {
                kind: match name {
                    "Codex" => "codex".into(),
                    _ => "claude".into(),
                },
                title: name.into(),
                program: "/bin/sh".into(),
                args: vec!["-c".into(), "read wait".into()],
                env: vec![],
                cwd: project.into(),
                project: Some(project.into()),
                options: AgentOptions {
                    model: model.map(Into::into),
                    ..Default::default()
                },
                size: None,
                job: None,
            })
            .await
            .unwrap();
        Self {
            folder: terminals.join(&started.id),
            state: terminals.parent().unwrap().to_owned(),
            project: project.into(),
            author: GuideAuthor {
                agent: name.into(),
                conversation: started.id,
                model: model.map(Into::into),
            },
        }
    }

    /// A connection for its tools, once the daemon is there.
    pub async fn client(&self) -> Client {
        for _ in 0..500 {
            for socket in ["sandhilld.sock", "test.sock"] {
                if let Ok(client) = Client::connect_unix(&self.state.join(socket)).await {
                    return client;
                }
            }
            tokio::time::sleep(LOOK).await;
        }
        panic!("no daemon on {}", self.state.display());
    }

    /// One of its Guide tools, as its MCP server sends it.
    pub async fn tool(
        &self,
        client: &Client,
        tool: GuideAgentTool,
        params: Value,
    ) -> Result<Value, ClientError> {
        client
            .call(Call::GuideAgent {
                project: self.project.clone(),
                tool,
                params,
                agent: Some(self.author.agent.clone()),
                conversation: Some(self.author.conversation.clone()),
            })
            .await
    }

    /// It asks for `steps`, and stops waiting once the card is there: what
    /// comes of it is kept for the next message.
    pub async fn leaves_card(&self, steps: &[GuidedStepId]) -> Result<GuideAsked, ClientError> {
        let (client, looks) = (self.client().await, self.client().await);
        let request = json!({"step": steps[0], "then": steps[1..]});
        {
            let asks = self.tool(&client, GuideAgentTool::Run, request);
            tokio::pin!(asks);
            loop {
                tokio::select! {
                    reply = &mut asks => {
                        assert_eq!(reply?["status"], "waiting");
                        break;
                    }
                    () = tokio::time::sleep(LOOK) => {}
                }
                let card = asked(&looks, &self.project).await;
                if card.is_some_and(|card| card.waits && card.card.author == self.author) {
                    break;
                }
            }
        }
        drop(client);
        loop {
            let card = asked(&looks, &self.project).await.expect("it stays");
            if !card.waits {
                return Ok(card);
            }
            tokio::time::sleep(LOOK).await;
        }
    }

    /// What its next message brings it, oldest first.
    pub fn told(&self) -> Vec<Value> {
        let folder = std::fs::read_dir(self.folder.join("guide-results"));
        let mut files: Vec<_> = folder
            .into_iter()
            .flatten()
            .map(|file| file.unwrap().path())
            // Not one that is still being written.
            .filter(|path| path.extension().is_some_and(|ending| ending == "json"))
            .collect();
        files.sort();
        let read = |path: &PathBuf| serde_json::from_slice(&std::fs::read(path).ok()?).ok();
        files.iter().filter_map(read).collect()
    }
}

/// The card that waits in `project`.
pub async fn asked(client: &Client, project: &str) -> Option<GuideAsked> {
    let project = project.to_owned();
    client.call(Call::AskedGuideRun { project }).await.unwrap()
}

/// Run on `card`, in the window that `client` is: `None` when the Guide
/// changed since.
pub async fn press_run(
    client: &Client,
    project: &str,
    card: &GuideAsked,
) -> Result<Option<GuideApproved>, ClientError> {
    client
        .call(Call::ApproveGuideRun {
            project: project.to_owned(),
            asked: card.id.clone(),
            rows: Vec::new(),
            plans: Vec::new(),
            forms: Vec::new(),
        })
        .await
}

/// A window on `client` has `project` open.
pub async fn opens(client: &Client, project: &str) -> Option<StepRun> {
    let project = project.to_owned();
    client.call(Call::CurrentStepRun { project }).await.unwrap()
}

/// An agent like `author` asks for `step` alone, and the analyst presses
/// Run on its card on this connection.
pub async fn approved(
    client: &Client,
    project: &str,
    step: GuidedStepId,
    author: &GuideAuthor,
) -> Agent {
    opens(client, project).await;
    let agent = Agent::new(client, project, &author.agent, author.model.as_deref()).await;
    let card = agent.leaves_card(&[step]).await.unwrap();
    let card = press_run(client, project, &card).await.unwrap();
    assert_eq!(card.expect("nothing changed").next(), Some(step));
    agent
}

/// Runs a step of `project` and waits until it has finished well.
/// With an author it is a step that such an agent asked for, who then hears
/// of it.
pub async fn carried(client: &Client, project: &str, mut run: StepRunStart) {
    let step = run.step;
    let mut agent = None;
    if let Some((step, author)) = step.zip(run.author.as_mut()) {
        let asks = approved(client, project, step, author).await;
        author.clone_from(&asks.author);
        agent = Some(asks);
    }
    let project = project.to_owned();
    let start = Call::StartStepRun {
        project: project.clone(),
        run: Box::new(run),
    };
    let started: StepRunStarted = client.call(start).await.unwrap();
    let started = started.run.expect("the inputs are there");
    let end = loop {
        let project = project.clone();
        let now: Option<StepRun> = client.call(Call::CurrentStepRun { project }).await.unwrap();
        let now = now.expect("the run is there until it was shown");
        assert_eq!(now.id, started.id);
        if let Some(end) = now.end {
            break end;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_eq!(
        (end.how, end.error, end.unwritten),
        (StepRunHow::Finished, None, None),
        "{step:?}"
    );
    let seen = Call::SeenStepRun {
        project,
        run: started.id,
    };
    client.call::<Value>(seen).await.unwrap();
    if let Some(agent) = agent {
        while agent.told().is_empty() {
            tokio::time::sleep(LOOK).await;
        }
        let [told] = &agent.told()[..] else {
            panic!("{:?}", agent.told())
        };
        assert_eq!(told["status"], "completed", "{told}");
        assert_eq!(told["steps"][0]["step"], json!(step));
    }
}
