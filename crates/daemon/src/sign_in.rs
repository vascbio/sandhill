//! Codex's sign-in through `codex app-server`, for Settings → Agents
//! (Juanjose, 2026-12-16, Q1422 A): the daemon starts it in the account's
//! own home (`account/login/start`), keeps the app-server running while the
//! person signs in in a browser, and hears how it ended
//! (`account/login/completed`). Codex keeps the login; Sandhill only shows
//! where to go, and never sees a password or a token.
//!
//! One sign-in waits at a time: Codex's browser sign-in listens on one port
//! of this device, so starting another ends the one waiting first.

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use sandhill_proto::AgentSignIn;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::ChildStdin;
use tokio::sync::watch;

/// How long a sign-in waits for the person before it is ended.
const WAITS: Duration = Duration::from_secs(15 * 60);
/// The longest one `agent_sign_in_state` call waits for the end.
const STATE_WAIT: Duration = Duration::from_secs(20);
/// How long an ended sign-in is kept for a late `agent_sign_in_state`.
const KEPT: Duration = Duration::from_secs(120);
/// How long a new sign-in waits for the one before it to end.
const ENDING: Duration = Duration::from_secs(10);

struct Live {
    state: watch::Receiver<AgentSignIn>,
    cancel: watch::Sender<bool>,
}

static LIVE: LazyLock<Mutex<HashMap<String, Live>>> = LazyLock::new(Mutex::default);

fn live() -> std::sync::MutexGuard<'static, HashMap<String, Live>> {
    LIVE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Starts Codex's sign-in for `account`, whose own Codex home is `home`
/// (`None`: the agent's own login), in a browser on this device or, with
/// `code`, with a code entered on any device. Returns where to go.
pub(crate) async fn start(
    account: String,
    home: Option<PathBuf>,
    code: bool,
) -> Result<AgentSignIn> {
    end_waiting().await;
    let program = crate::agents::find("codex").context("Codex is not installed")?;
    let mut command = tokio::process::Command::new(&program);
    crate::terminal::codex::configure_account(&mut command, home.as_deref());
    command
        .arg("app-server")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    if let Some(path) = crate::agents::path_for(&program)? {
        command.env("PATH", path);
    }
    let mut child = command
        .spawn()
        .with_context(|| format!("cannot start {}", program.display()))?;
    let mut stdin = child.stdin.take().context("no stdin")?;
    let mut lines = BufReader::new(child.stdout.take().context("no stdout")?).lines();
    let params = if code {
        json!({"type": "chatgptDeviceCode"})
    } else {
        json!({"type": "chatgpt"})
    };
    let ask = async {
        let client =
            json!({"name": "sandhill", "title": "Sandhill", "version": env!("CARGO_PKG_VERSION")});
        send(
            &mut stdin,
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"clientInfo": client}}),
        )
        .await?;
        while let Some(line) = lines.next_line().await? {
            let Ok(message) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if let Some(error) = message.get("error") {
                bail!(
                    "Codex said: {}",
                    error["message"].as_str().unwrap_or("an error")
                );
            }
            match message["id"].as_i64() {
                Some(1) => {
                    send(
                        &mut stdin,
                        json!({"jsonrpc": "2.0", "method": "initialized"}),
                    )
                    .await?;
                    send(
                        &mut stdin,
                        json!({"jsonrpc": "2.0", "id": 2,
                        "method": "account/login/start", "params": params}),
                    )
                    .await?;
                }
                Some(2) => return Ok(message["result"].clone()),
                _ => {}
            }
        }
        bail!("Codex stopped before starting its sign-in")
    };
    let started = match tokio::time::timeout(crate::terminal::codex::LIST_TIMEOUT, ask).await {
        Ok(Ok(started)) => started,
        Ok(Err(error)) => {
            let _ = child.start_kill();
            let _ = child.wait().await;
            return Err(error);
        }
        Err(_) => {
            let _ = child.start_kill();
            let _ = child.wait().await;
            bail!("Codex took too long to start its sign-in");
        }
    };
    let codex_login = started["loginId"].as_str().map(str::to_owned);
    let text = |key: &str| started[key].as_str().map(str::to_owned);
    let first = AgentSignIn {
        login: uuid::Uuid::new_v4().to_string(),
        account,
        url: text("authUrl").or_else(|| text("verificationUrl")),
        code: text("userCode"),
        finished: None,
        error: None,
    };
    if first.url.is_none() {
        let _ = child.start_kill();
        let _ = child.wait().await;
        bail!("Codex gave no page to sign in on");
    }
    let (state, receiver) = watch::channel(first.clone());
    let (cancel, mut cancelled) = watch::channel(false);
    live().insert(
        first.login.clone(),
        Live {
            state: receiver,
            cancel,
        },
    );
    let login = first.login.clone();
    let account = first.account.clone();
    tokio::spawn(async move {
        let heard = async {
            loop {
                tokio::select! {
                    line = lines.next_line() => match line {
                        Ok(Some(line)) => {
                            let Ok(message) = serde_json::from_str::<Value>(&line) else {
                                continue;
                            };
                            let params = &message["params"];
                            if message["method"] == "account/login/completed"
                                && (params["loginId"].is_null()
                                    || params["loginId"].as_str() == codex_login.as_deref())
                            {
                                let error = (params["success"] != true).then(|| {
                                    params["error"]
                                        .as_str()
                                        .filter(|e| !e.is_empty())
                                        .unwrap_or("Codex did not sign in.")
                                        .to_owned()
                                });
                                return (params["success"] == true, error, false);
                            }
                        }
                        _ => {
                            return (false, Some("Codex stopped before the sign-in finished.".into()), false);
                        }
                    },
                    _ = cancelled.wait_for(|c| *c) => {
                        return (false, Some("The sign-in was cancelled.".into()), true);
                    }
                }
            }
        };
        let (signed_in, error, stop) = match tokio::time::timeout(WAITS, heard).await {
            Ok(heard) => heard,
            Err(_) => (
                false,
                Some("The sign-in waited 15 minutes and was ended.".into()),
                true,
            ),
        };
        if stop && let Some(id) = &codex_login {
            // Codex closes its sign-in page's listener; the app-server ends
            // below either way.
            let _ = send(
                &mut stdin,
                json!({"jsonrpc": "2.0", "id": 3,
                "method": "account/login/cancel", "params": {"loginId": id}}),
            )
            .await;
            let _ = tokio::time::timeout(Duration::from_secs(2), async {
                while let Ok(Some(line)) = lines.next_line().await {
                    if serde_json::from_str::<Value>(&line).is_ok_and(|m| m["id"] == 3) {
                        break;
                    }
                }
            })
            .await;
        }
        let _ = child.start_kill();
        let _ = child.wait().await;
        if signed_in
            && let Err(error) = crate::accounts::Registry::from_env()
                .check_one(&account)
                .await
        {
            tracing::debug!("cannot read the account after its sign-in: {error:#}");
        }
        state.send_modify(|state| {
            state.finished = Some(signed_in);
            state.error = error;
        });
        tokio::time::sleep(KEPT).await;
        live().remove(&login);
    });
    Ok(first)
}

/// The sign-in's state, at once if it has ended, else once it ends or
/// after `wait` (at most [`STATE_WAIT`]).
pub(crate) async fn state(login: &str, wait: Duration) -> AgentSignIn {
    let receiver = live().get(login).map(|live| live.state.clone());
    let Some(mut receiver) = receiver else {
        return AgentSignIn {
            login: login.into(),
            finished: Some(false),
            error: Some("The sign-in ended.".into()),
            ..AgentSignIn::default()
        };
    };
    if !wait.is_zero() {
        let _ = tokio::time::timeout(
            wait.min(STATE_WAIT),
            receiver.wait_for(|state| state.finished.is_some()),
        )
        .await;
    }
    receiver.borrow().clone()
}

/// Ends a sign-in still waiting; nothing when it has ended or is unknown.
pub(crate) fn cancel(login: &str) {
    if let Some(live) = live().get(login) {
        let _ = live.cancel.send(true);
    }
}

/// Ends every sign-in still waiting, and waits a little for each to end,
/// so its app-server has let go of the sign-in page's port.
async fn end_waiting() {
    let waiting: Vec<_> = live()
        .values()
        .filter(|live| live.state.borrow().finished.is_none())
        .map(|live| {
            let _ = live.cancel.send(true);
            live.state.clone()
        })
        .collect();
    for mut state in waiting {
        let _ = tokio::time::timeout(ENDING, state.wait_for(|s| s.finished.is_some())).await;
    }
}

async fn send(stdin: &mut ChildStdin, message: Value) -> Result<()> {
    let mut line = serde_json::to_vec(&message)?;
    line.push(b'\n');
    stdin.write_all(&line).await?;
    Ok(stdin.flush().await?)
}
