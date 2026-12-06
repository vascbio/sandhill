//! Real request dispatch and metadata scans, with no access to the user's home.
mod common;

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use sandhill_proto::Call;
use sandhill_proto::client::Client;
use serde_json::{Value, json};

const TIMEOUT: Duration = Duration::from_secs(30);

struct Machine {
    dir: common::TempDir,
    home: PathBuf,
    project: PathBuf,
    daemon: tokio::process::Child,
    client: Client,
}

impl Machine {
    async fn start(program: Option<&Path>) -> Self {
        let dir = common::tempdir().unwrap();
        let home = dir.path().join("home");
        let codex_home = home.join(".codex");
        let tmp = dir.path().join("tmp");
        let project = dir.path().join("project");
        let state = dir.path().join("state");
        std::fs::create_dir_all(&codex_home).unwrap();
        std::fs::create_dir_all(&project).unwrap();
        std::fs::create_dir_all(&tmp).unwrap();
        let mut paths: Vec<PathBuf> = program
            .and_then(Path::parent)
            .into_iter()
            .map(Path::to_path_buf)
            .collect();
        paths.extend(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        ));
        let daemon = tokio::process::Command::new(env!("CARGO_BIN_EXE_sandhilld"))
            .args(["--state-dir", state.to_str().unwrap(), "serve"])
            .current_dir(dir.path())
            .env_clear()
            .env("HOME", &home)
            .env("CODEX_HOME", &codex_home)
            // Codex skips creating its helpers when CODEX_HOME is under TMPDIR.
            .env("TMPDIR", &tmp)
            .envs(common::daemon_env(home.parent().unwrap(), false))
            .env("PATH", std::env::join_paths(paths).unwrap())
            .env("SHELL", "/bin/sh")
            .env("SANDHILL_CODEX_FILE_AUTH", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let client = tokio::time::timeout(TIMEOUT, async {
            loop {
                if let Ok(client) = Client::connect_unix(state.join("sandhilld.sock")).await {
                    break client;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        Self {
            dir,
            home,
            project,
            daemon,
            client,
        }
    }

    async fn list(&self, kind: &str) -> Vec<Value> {
        self.client
            .agent_commands(kind, self.project.to_str().unwrap())
            .await
            .unwrap()
    }

    async fn finish(mut self) {
        let _: Value = self.client.call(Call::StopDaemon).await.unwrap();
        assert!(
            tokio::time::timeout(TIMEOUT, self.daemon.wait())
                .await
                .unwrap()
                .unwrap()
                .success()
        );
    }
}

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn assert_clean_metadata(items: &[Value]) {
    for item in items {
        assert!(!item["name"].as_str().unwrap().starts_with('/'));
        assert!(!item["description"].as_str().unwrap().contains('\n'));
    }
}

#[tokio::test]
async fn agent_commands_scans_project_and_user_metadata() {
    let machine = Machine::start(None).await;
    put(
        &machine.home.join(".claude/commands/team/review.md"),
        "User review",
    );
    put(
        &machine.project.join(".claude/commands/team/review.md"),
        "---\ndescription: 'Project review: concise'\n---\nPRIVATE BODY",
    );
    put(
        &machine.home.join(".claude/commands/user.md"),
        "\n User command\n",
    );
    put(
        &machine.project.join(".claude/skills/old/SKILL.md"),
        "---\nname: analysis\ndescription: >-\n  Inspect the study\n  before analysis.\n---\nPRIVATE BODY",
    );
    put(
        &machine.home.join(".claude/skills/old/SKILL.md"),
        "---\nname: analysis\ndescription: user version\n---\n",
    );
    let items = machine.list("claude").await;
    assert_clean_metadata(&items);
    assert!(items.contains(
        &json!({"kind": "command", "name": "team:review", "description": "Project review: concise"})
    ));
    assert!(
        items.contains(&json!({"kind": "command", "name": "user", "description": "User command"}))
    );
    assert!(items.contains(&json!({"kind": "skill", "name": "analysis", "description": "Inspect the study before analysis."})));
    assert_eq!(items.iter().filter(|i| i["name"] == "analysis").count(), 1);
    for builtin in ["init", "review", "security-review"] {
        assert!(
            items
                .iter()
                .any(|i| i["kind"] == "command" && i["name"] == builtin)
        );
    }
    assert!(
        !serde_json::to_string(&items)
            .unwrap()
            .contains("PRIVATE BODY")
    );

    let items = machine.list("unknown").await;
    assert!(items.is_empty());
    // A failed probe returns an empty list when there are no installed skills.
    let items: Vec<Value> = machine
        .client
        .agent_commands(
            "codex",
            machine.dir.path().join("missing").to_str().unwrap(),
        )
        .await
        .unwrap();
    assert!(items.is_empty());
    machine.finish().await;
}

#[tokio::test]
async fn installed_codex_lists_project_skills_without_a_conversation() {
    let Some(program) = sandhill_daemon::agents::find("codex") else {
        eprintln!("skipping: Codex is not installed");
        return;
    };
    let machine = Machine::start(Some(&program)).await;
    let path = machine
        .project
        .join(".agents/skills/sandhill-test/SKILL.md");
    put(
        &path,
        "---\nname: sandhill-test\ndescription: Test metadata discovery without a model call\n---\nOnly used to test metadata discovery.\n",
    );
    let items = machine.list("codex").await;
    assert_clean_metadata(&items);
    let skill = items
        .iter()
        .find(|item| item["name"] == "sandhill-test")
        .unwrap_or_else(|| {
            panic!("installed Codex did not return the fixture's skill: {items:#?}")
        });
    assert_eq!(skill["kind"], "skill");
    assert_eq!(
        skill["path"]
            .as_str()
            .map(|p| std::fs::canonicalize(p).unwrap()),
        Some(path.canonicalize().unwrap())
    );
    assert_eq!(
        skill["description"],
        "Test metadata discovery without a model call"
    );
    machine.finish().await;
}
