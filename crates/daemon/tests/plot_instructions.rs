//! Capture both instruction paths at the provider process, without a login.
mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Duration;

use sandhill_proto::client::Client;
use sandhill_proto::{AgentOptions, Call, TerminalInfo};
use tokio::process::Command;

#[tokio::test]
async fn claude_and_codex_receive_the_plot_choice_in_project_and_explore_chats() {
    let root = common::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    let python = sandhill_daemon::agents::find("python3").expect("Python for the provider fixture");
    for agent in ["claude", "codex"] {
        let path = bin.join(agent);
        fs::write(
            &path,
            format!(
                "#!{}\n{}",
                python.display(),
                include_str!("fixtures/plot_style_agent.py")
            ),
        )
        .unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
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
            for enabled in [true, false] {
                let info: TerminalInfo = client
                    .call(Call::StartTerminal {
                        kind: agent.into(),
                        cwd: None,
                        project: Some(project.display().to_string()),
                        cols: None,
                        rows: None,
                        prompt: None,
                        options: AgentOptions {
                            use_pubomixr_for_ai_plots: Some(enabled),
                            ..Default::default()
                        },
                    })
                    .await
                    .unwrap();
                let terminal = state.join("terminals").join(info.id);
                let received = wait_for_capture(&terminal).await;
                for text in received {
                    assert_eq!(
                        text.matches(&expected).count(),
                        usize::from(enabled),
                        "{agent}: {text}"
                    );
                    assert_eq!(text.contains("PubOmixR"), enabled);
                    assert_eq!(text.contains("Use quick_make for plots"), explore);
                    if explore && enabled {
                        assert!(
                            text.find("Use quick_make").unwrap() < text.find(&expected).unwrap()
                        );
                    }
                }
            }
        }
    }
    daemon.kill().await.unwrap();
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
