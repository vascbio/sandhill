//! The Git pane on nsh's headless driver, on a throwaway repository made in
//! the test's own folder: Start one here, the name and email commits need,
//! a changed file staged from its row, a commit typed and made, the history
//! showing it, a file's diff in the editor area, and a change thrown away
//! after its question.
//!
//! Skips (with a message) when sandhilld isn't built or git isn't
//! installed. Nothing here reaches a remote.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use nsh_testing::Headless;
use sandhill_proto::skips;

use crate::{common, support};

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
    let Some(exe) = support::sandhilld() else {
        return;
    };
    if std::process::Command::new("git")
        .arg("--version")
        .output()
        .is_err()
    {
        skips::test(skips::program("git"));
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
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .envs(common::daemon_env(dir.path(), false))
            .stdin(Stdio::null())
            .stderr(Stdio::null()),
        &socket,
    );
    // SAFETY: as above.
    unsafe {
        support::set_daemon(&dir, &exe, &state, false);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();
    let config = support::app_config(1400.0, 900.0);
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);

    app.wait_for_within("id:welcome-sidebar", long).unwrap();
    app.on_open_dialog(vec![project.clone()]).unwrap();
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
    // The pane has the left column to itself, so the commit box has room.
    app.press("id:tab-git").unwrap();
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

    // The same change again, by its lines: the button that threw them away
    // asks in its own place, and a double click on it only asks.
    std::fs::write(project.join("analysis.R"), "x <- 2\n").unwrap();
    app.wait_for_within("id:git-file-u-analysis.R", long)
        .unwrap();
    app.press("id:git-file-u-analysis.R").unwrap();
    app.wait_for_within("text:x <- 2", long).unwrap();
    let numbers: Vec<String> = (0..20)
        .map(|at| format!("id:diff-n-{at}"))
        .filter(|number| app.screen().id(number).is_ok())
        .collect();
    assert_eq!(numbers.len(), 2, "the old line and the new one");
    for number in &numbers {
        app.press(number).unwrap();
    }
    app.press("id:diff-discard-lines").unwrap();
    app.wait_for_within("text:Throw away? Click again", long)
        .unwrap();
    support::second_click(&mut app, "id:diff-discard-lines");
    assert!(
        app.shows("Throw away? Click again"),
        "a double click threw the lines away"
    );
    app.press("id:diff-discard-lines").unwrap();
    app.wait_until("the lines thrown away", long, |_| {
        std::fs::read_to_string(project.join("analysis.R")).is_ok_and(|t| t == "x <- 1\n")
    })
    .unwrap();
    app.wait_for_within("text:No changes left in this file.", long)
        .unwrap();
    app.press("id:diff-close").unwrap();
    app.wait_for_gone("id:diff-tab", long).unwrap();

    // Delete, for a file that isn't in Git: a double click on its button asks
    // and deletes nothing. One press on the red button deletes it at once.
    let notes = project.join("notes.md");
    app.wait_for_gone("id:git-file-u-analysis.R", long).unwrap();
    app.press("id:git-discard-0").unwrap();
    app.wait_for_within("text:Delete notes.md?", long).unwrap();
    support::second_click(&mut app, "id:git-ask-delete");
    assert!(
        app.shows("Delete notes.md?") && notes.is_file(),
        "a double click deleted the file"
    );
    app.press("id:git-ask-delete").unwrap();
    app.wait_until("the file deleted", long, |_| !notes.exists())
        .unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
