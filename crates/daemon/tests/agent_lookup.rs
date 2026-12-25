//! A test reaches only the coding agents it made itself, never the
//! Claude Code or Codex of the computer it runs on.

use crate::common;

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use sandhill_proto::{AgentInfo, Call};

const KINDS: [&str; 2] = ["claude", "codex"];

/// Stand-ins for both agents in `bin`, which note in `ran` that they ran.
fn stand_ins(bin: &Path, ran: &Path) {
    std::fs::create_dir_all(bin).unwrap();
    for kind in KINDS {
        let program = bin.join(kind);
        std::fs::write(
            &program,
            format!(
                "#!/bin/sh\necho {kind} >> '{}'\necho 9.9.9\n",
                ran.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
}

/// The agents a test daemon finds, with its home under `root` and `path` as
/// its `PATH`.
async fn found(root: &Path, path: &[&Path]) -> Vec<AgentInfo> {
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let state = root.join("state");
    let path = path
        .iter()
        .copied()
        .chain([Path::new("/usr/bin"), Path::new("/bin")]);
    let _daemon =
        common::subprocess::isolated_daemon(env!("CARGO_BIN_EXE_sandhilld"), &state, &home)
            .envs(common::daemon_env(root, false))
            .env("PATH", std::env::join_paths(path).unwrap())
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
    let client = common::subprocess::connect_when_ready(
        &state.join("sandhilld.sock"),
        Duration::from_millis(25),
    )
    .await
    .unwrap();
    client.call(Call::ListAgents).await.unwrap()
}

fn paths(agents: &[AgentInfo]) -> Vec<Option<PathBuf>> {
    KINDS
        .iter()
        .map(|kind| {
            let agent = agents.iter().find(|agent| agent.kind == *kind).unwrap();
            agent.path.as_ref().map(PathBuf::from)
        })
        .collect()
}

/// The real ones sit in the home folder's `.local/bin`, where the app looks
/// for its users whatever their `PATH` says.
#[tokio::test]
async fn agents_off_the_tests_path_are_not_found() {
    let dir = common::tempdir().unwrap();
    let ran = dir.path().join("ran");
    stand_ins(&dir.path().join("home/.local/bin"), &ran);
    assert_eq!(paths(&found(dir.path(), &[]).await), [None, None]);
    assert!(!ran.exists(), "an agent off the test's PATH was started");
}

/// A `PATH` a test hands on from the shell can hold the real ones too, and
/// so can a link in the test's own folder.
#[tokio::test]
async fn agents_outside_the_tests_folder_are_not_found() {
    let dir = common::tempdir().unwrap();
    let computer = common::tempdir().unwrap();
    let ran = computer.path().join("ran");
    let real = computer.path().join("bin");
    stand_ins(&real, &ran);
    let links = dir.path().join("links");
    std::fs::create_dir(&links).unwrap();
    for kind in KINDS {
        std::os::unix::fs::symlink(real.join(kind), links.join(kind)).unwrap();
    }
    assert_eq!(
        paths(&found(dir.path(), &[&links, &real]).await),
        [None, None]
    );
    assert!(!ran.exists(), "an agent outside the test was started");
}

#[tokio::test]
async fn a_tests_own_stand_ins_are_found_behind_the_computers() {
    let dir = common::tempdir().unwrap();
    let computer = common::tempdir().unwrap();
    let ran = computer.path().join("ran");
    let real = computer.path().join("bin");
    stand_ins(&real, &ran);
    let bin = dir.path().join("bin");
    stand_ins(&bin, &dir.path().join("own"));
    let agents = found(dir.path(), &[&real, &bin]).await;
    assert_eq!(
        paths(&agents),
        KINDS.map(|kind| Some(bin.join(kind))).to_vec()
    );
    assert!(
        agents
            .iter()
            .all(|agent| agent.version.as_deref() == Some("9.9.9"))
    );
    assert!(!ran.exists(), "an agent outside the test was started");
}

/// The same for a test that opens the daemon in its own process, with the
/// home folder and `PATH` of whoever runs it. Nothing is started here.
#[test]
fn a_test_process_finds_none_of_the_computers_agents() {
    let _dir = common::tempdir().unwrap();
    for (kind, named) in KINDS
        .into_iter()
        .zip(["SANDHILL_TEST_CLAUDE", "SANDHILL_TEST_CODEX"])
    {
        if std::env::var_os(named).is_none() {
            assert_eq!(sandhill_daemon::agents::find(kind), None);
        }
    }
}
