//! The Git pane on nsh's headless driver, on a throwaway repository made in
//! the test's own folder: Start one here, the name and email commits need,
//! a changed file staged from its row, a commit typed and made, the history
//! showing it, a file's diff in the editor area, and a change thrown away
//! after its question.
//!
//! Skips (with a message) when sandhilld isn't built or git isn't
//! installed. Nothing here reaches a remote.

#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use nsh_core::geometry::{px, size};
use nsh_core::platform::Os;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

fn sandhilld() -> Option<PathBuf> {
    let path = std::env::var_os("SANDHILL_DAEMON")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/debug/sandhilld")
        });
    path.exists().then_some(path)
}

/// What git says about the throwaway repository, run by the test itself.
fn git(repo: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn start_a_repository_stage_commit_and_see_the_history() {
    let Some(exe) = sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    if std::process::Command::new("git")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("skipping: git isn't installed");
        return;
    }
    let dir = common::tempdir().unwrap();
    let home = dir.path().join("home");
    let state = dir.path().join("state");
    let socket = state.join("sandhilld.sock");
    let project = dir.path().join("project");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("analysis.R"), "x <- 1\n").unwrap();
    std::fs::write(project.join("notes.md"), "# Notes\n").unwrap();
    // A home of the test's own: no git identity, no Sandhill settings.
    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        std::env::remove_var("GIT_AUTHOR_NAME");
        std::env::remove_var("GIT_AUTHOR_EMAIL");
        std::env::remove_var("GIT_COMMITTER_NAME");
        std::env::remove_var("GIT_COMMITTER_EMAIL");
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
    }
    let mut serve = std::process::Command::new(&exe)
        .arg("--state-dir")
        .arg(&state)
        .arg("serve")
        .envs(common::daemon_env(dir.path(), false))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    support::wait_for_daemon(&socket, &mut serve);
    // SAFETY: as above.
    unsafe {
        support::set_daemon(&dir, &exe, false);
        std::env::set_var("SANDHILL_SOCKET", &socket);
        std::env::set_var("SANDHILL_STATE_DIR", &state);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();
    let mut config = EngineConfig::new(nsh_core::element::Root::of::<sandhill::App>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(1400.0), px(900.0));
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);

    app.wait_for_within("text:File → Open Folder… (⌘O) to open a project.", long)
        .unwrap();
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("text:analysis.R", long).unwrap();
    app.wait_for_within("id:trust-folder", long).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_gone("id:trust-folder", long).unwrap();
    // The project settings card is asked once when kernels are found.
    if app
        .wait_for_within("id:settings-cancel", Duration::from_secs(3))
        .is_ok()
    {
        app.press("id:settings-cancel").unwrap();
    }

    // Not a repository yet: Start one here.
    app.press("id:tab-git").unwrap();
    // The pane fills the left column, so the commit box has room.
    app.press("id:panel-left-bottom-true").unwrap();
    app.wait_for_within("text:This project isn't a Git repository yet.", long)
        .unwrap();
    app.press("id:git-init").unwrap();
    app.wait_for_within("text:Working tree", long).unwrap();
    assert!(project.join(".git").is_dir());

    // Commits need a name and email: saved to the repository.
    app.wait_for_within("id:git-user-save", long).unwrap();
    app.type_text("id:git-user-name", "Test Person").unwrap();
    app.type_text("id:git-user-email", "test@example.org")
        .unwrap();
    app.press("id:git-user-save").unwrap();
    app.wait_for_gone("id:git-user-save", long).unwrap();

    // A file staged from its row, then committed.
    app.wait_for_within("id:git-toggle-u-analysis.R", long)
        .unwrap();
    app.press("id:git-toggle-u-analysis.R").unwrap();
    app.wait_for_within("id:git-toggle-s-analysis.R", long)
        .unwrap();
    app.wait_for_within("text:Staged", long).unwrap();
    app.type_text("id:git-summary", "Start the analysis")
        .unwrap();
    app.press("id:git-commit").unwrap();
    app.wait_for_within("text:Start the analysis", long)
        .unwrap();
    app.wait_until("the commit made", long, |_| {
        git(&project, &["log", "--format=%s %an"]).trim() == "Start the analysis Test Person"
    })
    .unwrap();
    // notes.md stays unstaged, out of the commit.
    assert!(git(&project, &["status", "--porcelain"]).contains("?? notes.md"));

    // A change to the committed file: its diff in the editor area.
    std::fs::write(project.join("analysis.R"), "x <- 2\n").unwrap();
    app.wait_for_within("id:git-file-u-analysis.R", long)
        .unwrap();
    app.press("id:git-file-u-analysis.R").unwrap();
    app.wait_for_within("id:diff-tab", long).unwrap();
    app.wait_for_within("text:x <- 2", long).unwrap();
    app.wait_for_within("text:x <- 1", long).unwrap();

    // Thrown away after its question: the file is as committed again.
    // Escape is Cancel; then asked again and answered.
    app.press("id:git-discard-0").unwrap();
    app.wait_for_within("text:Throw away the changes to analysis.R?", long)
        .unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("text:Throw away the changes to analysis.R?", long)
        .unwrap();
    app.press("id:git-discard-0").unwrap();
    app.wait_for_within("text:Throw away the changes to analysis.R?", long)
        .unwrap();
    app.press("id:git-ask-discard").unwrap();
    app.wait_until("the change thrown away", long, |_| {
        std::fs::read_to_string(project.join("analysis.R")).is_ok_and(|t| t == "x <- 1\n")
    })
    .unwrap();
    app.wait_for_within("text:No changes left in this file.", long)
        .unwrap();
    app.press("id:diff-close").unwrap();
    app.wait_for_gone("id:diff-tab", long).unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
