//! Capture both instruction paths at the provider process, without a login:
//! General's switches for R plots and for suggesting project notes.
use crate::common;

use std::fs;
use std::path::Path;
use std::time::Duration;

use sandhill_proto::client::Client;
use sandhill_proto::{AgentOptions, Call, TerminalInfo};
use tokio::process::Command;

#[tokio::test]
async fn claude_and_codex_receive_the_plot_choice_in_project_and_explore_chats() {
    let Some(python) = common::python() else {
        return;
    };
    let root = common::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    for agent in ["claude", "codex"] {
        common::write_python_script(
            &bin.join(agent),
            &python,
            include_str!("fixtures/plot_style_agent.py"),
        );
    }
    let state = root.path().join("state");
    let search = std::env::join_paths(
        std::iter::once(bin).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let mut daemon = Command::new(env!("CARGO_BIN_EXE_sandhilld"))
        .arg("--state-dir")
        .arg(&state)
        .arg("serve")
        .env("HOME", root.path())
        .envs(common::daemon_env(root.path(), false))
        .env("PATH", search)
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let client = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            if let Ok(client) = Client::connect_unix(&state.join("sandhilld.sock")).await {
                break client;
            }
            assert!(daemon.try_wait().unwrap().is_none());
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap();
    let expected = include_str!("../../../docs/design/plot-style-plan.md")
        .lines()
        .find_map(|line| {
            line.strip_prefix("> When writing")
                .map(|tail| format!("When writing{tail}"))
        })
        .unwrap();
    for explore in [false, true] {
        let project = root
            .path()
            .join(if explore { "explore" } else { "project" });
        fs::create_dir_all(project.join(".sandhill")).unwrap();
        if explore {
            fs::write(project.join(".sandhill/quick.json"), "{}").unwrap();
        }
        client
            .trust_folder(project.to_str().unwrap())
            .await
            .unwrap();
        for agent in ["claude", "codex"] {
            // The plot style's switch and the notes' are set to opposites, so
            // that one read in the other's place shows.
            let choices = if !explore && agent == "claude" {
                &[
                    (Some(true), Some(false)),
                    (Some(false), Some(true)),
                    (None, None),
                ][..]
            } else {
                &[(Some(true), Some(false)), (Some(false), Some(true))][..]
            };
            for &(choice, notes) in choices {
                let enabled = choice.unwrap_or(true);
                let suggests = notes.unwrap_or(true);
                let info: TerminalInfo = client
                    .call(Call::StartTerminal {
                        kind: agent.into(),
                        cwd: None,
                        project: Some(project.display().to_string()),
                        cols: None,
                        rows: None,
                        prompt: None,
                        options: AgentOptions {
                            use_pubomixr_for_ai_plots: choice,
                            suggest_notes: notes,
                            ..Default::default()
                        },
                    })
                    .await
                    .unwrap();
                assert_eq!(info.options.use_pubomixr_for_ai_plots, Some(enabled));
                assert_eq!(info.options.suggest_notes, Some(suggests));
                let terminal = state.join("terminals").join(&info.id);
                let received = wait_for_capture(&terminal).await;
                for text in received {
                    assert_eq!(
                        text.matches(&expected).count(),
                        usize::from(enabled),
                        "{agent}: {text}"
                    );
                    assert_eq!(text.contains("PubOmixR"), enabled);
                    notes_suggested(&text, suggests);
                    assert_eq!(text.contains("Use quick_make for plots"), explore);
                    if explore && enabled {
                        assert!(
                            text.find("Use quick_make").unwrap() < text.find(&expected).unwrap()
                        );
                    }
                }
                if !explore && agent == "claude" {
                    let legacy = choice.is_none();
                    // Before the switches, a conversation had the words for
                    // the notes and none for the plots.
                    let kept = if legacy {
                        (false, true)
                    } else {
                        (enabled, suggests)
                    };
                    check_resume(&client, &terminal, info.id, kept, legacy).await;
                }
            }
        }
    }
    daemon.kill().await.unwrap();
}

/// Every word about suggesting a section for the project notes, or none.
fn notes_suggested(text: &str, suggests: bool) {
    for words in ["notes_suggest", "Add to Notes"] {
        assert_eq!(text.contains(words), suggests, "{words}: {text}");
    }
}

/// A new preference cannot change an existing conversation, including one
/// saved before Sandhill had the switches: it keeps `kept`, the plot
/// style's and the notes', when it is asked to start with the opposite.
async fn check_resume(
    client: &Client,
    terminal: &Path,
    id: String,
    kept: (bool, bool),
    legacy: bool,
) {
    if legacy {
        // Reproduce a saved conversation from before the switches existed.
        let path = terminal.join("meta.json");
        let mut meta: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let options = meta["options"].as_object_mut().unwrap();
        for switch in ["use_pubomixr_for_ai_plots", "suggest_notes"] {
            assert!(options.remove(switch).is_some());
        }
        fs::write(path, serde_json::to_vec(&meta).unwrap()).unwrap();
    }
    fs::rename(
        terminal.join("received.json"),
        terminal.join("initial.json"),
    )
    .unwrap();
    let resumed: TerminalInfo = client
        .call(Call::RestartTerminal {
            terminal: id,
            options: Some(AgentOptions {
                use_pubomixr_for_ai_plots: Some(!kept.0),
                suggest_notes: Some(!kept.1),
                ..Default::default()
            }),
            cols: None,
            rows: None,
            prompt: None,
        })
        .await
        .unwrap();
    assert_eq!(resumed.options.use_pubomixr_for_ai_plots, Some(kept.0));
    assert_eq!(resumed.options.suggest_notes, Some(kept.1));
    for text in wait_for_capture(terminal).await {
        assert_eq!(text.contains("PubOmixR"), kept.0);
        notes_suggested(&text, kept.1);
    }
}

async fn wait_for_capture(terminal: &Path) -> [String; 2] {
    tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            if let Ok(bytes) = fs::read(terminal.join("received.json")) {
                break serde_json::from_slice(&bytes).unwrap();
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("No instructions captured in {}", terminal.display()))
}
