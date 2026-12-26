//! The Git pane against a real git: a new repository, staging, committing,
//! diffs, branches, stashes, a remote, a merge that stops on a conflict, and
//! Write it with a stand-in agent. Skips (and says so) when git isn't
//! installed.

use crate::common;

use common::daemon::TestDaemon;

use std::path::Path;

use sandhill_proto::client::Client;
use sandhill_proto::{GitAction, GitDiscardPlan, GitStatus, skips};

/// Runs git directly, as the user would in a terminal.
fn git(dir: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// Files as (path, staged, unstaged).
fn files(status: &GitStatus) -> Vec<(&str, Option<&str>, Option<&str>)> {
    status
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.staged.as_deref(), f.unstaged.as_deref()))
        .collect()
}

/// Throws the changes to files away as they are now.
async fn throw_away(client: &Client, path: &str, files: &[&str]) {
    let plan = client.git_discard_plan(path, files).await.unwrap();
    let done = client.git_run(path, discard(files, &plan)).await.unwrap();
    assert!(!done.changed, "{files:?}");
}

fn discard(files: &[&str], plan: &GitDiscardPlan) -> GitAction {
    GitAction::Discard {
        files: files.iter().map(|f| f.to_string()).collect(),
        seen: plan.seen.clone(),
    }
}

/// Throwing changes away touches the files named and no others, whatever
/// their names hold and whatever stands in their place (Juanjose, 2026-12-26).
async fn throwing_away_reaches_the_files_named_alone(client: &Client, project: &Path) {
    let path = project.to_str().unwrap();
    let write = |file: &str, text: &str| {
        let file = project.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    };
    let read = |file: &str| std::fs::read_to_string(project.join(file)).ok();
    for file in ["qc[1].R", "qc1.R", "de.R", "raw/ctrl.R", "raw/enza.R"] {
        write(file, "x <- 1\n");
    }
    git(project, &["init", "-q"]);
    git(project, &["add", "-A"]);
    let (name, email) = ("user.name=T", "user.email=t@example.org");
    git(
        project,
        &["-c", name, "-c", email, "commit", "-qm", "Start"],
    );

    // Brackets are part of a name here, not Git's pattern.
    write("qc[1].R", "x <- 2\n");
    write("qc1.R", "x <- 2\n");
    let diff = client.git_diff(path, "qc[1].R", false, None).await.unwrap();
    assert_eq!(diff.text.matches("@@ ").count(), 1, "{}", diff.text);
    throw_away(client, path, &["qc[1].R"]).await;
    assert_eq!(read("qc[1].R").as_deref(), Some("x <- 1\n"));
    assert_eq!(read("qc1.R").as_deref(), Some("x <- 2\n"), "not named");

    // The question before it knows of every new file that goes: a folder's,
    // and those in a folder that stands where a file was, ignored or not.
    write("data/ctrl.csv", "KLK3,1\n");
    write("data/raw/enza.csv", "KLK3,2\n");
    write("data/run.log", "aligned\n");
    write(".git/info/exclude", "*.log\n");
    std::fs::remove_file(project.join("de.R")).unwrap();
    write("de.R/lncap.R", "y <- 1\n");
    write("de.R/run.log", "fitted\n");
    let plan = client.git_discard_plan(path, &["data/"]).await.unwrap();
    assert_eq!((plan.changed.len(), plan.new_files), (0, 2));
    let plan = client.git_discard_plan(path, &["de.R", "qc1.R"]).await;
    let plan = plan.unwrap();
    assert_eq!(plan.changed, ["de.R", "qc1.R"]);
    assert_eq!((plan.new_files, plan.new_file.as_ref()), (2, None));

    // What changes between the question and the yes is left alone, with all
    // that was asked about beside it: a file more in the folder; a new file
    // of the same size and time; a change that is unstaged by then, and so
    // would go too.
    let refused = async |files: &[&str], plan: &GitDiscardPlan, what: &str| {
        let done = client.git_run(path, discard(files, plan)).await.unwrap();
        assert!(done.changed, "{what}");
    };
    write("de.R/pc3.R", "y <- 2\n");
    refused(&["de.R", "qc1.R"], &plan, "a file more").await;
    assert_eq!(read("de.R/lncap.R").as_deref(), Some("y <- 1\n"));
    assert_eq!(read("qc1.R").as_deref(), Some("x <- 2\n"));
    let plan = client.git_discard_plan(path, &["data/"]).await.unwrap();
    let ctrl = std::fs::File::open(project.join("data/ctrl.csv")).unwrap();
    let time = ctrl.metadata().unwrap().modified().unwrap();
    write("data/ctrl.csv", "KLK3,9\n");
    ctrl.set_modified(time).unwrap();
    refused(&["data/"], &plan, "the same size and time").await;
    assert_eq!(read("data/ctrl.csv").as_deref(), Some("KLK3,9\n"));
    git(project, &["add", "qc1.R"]);
    write("qc1.R", "x <- 3\n");
    let plan = client.git_discard_plan(path, &["qc1.R"]).await.unwrap();
    git(project, &["reset", "-q", "--", "qc1.R"]);
    refused(&["qc1.R"], &plan, "unstaged since").await;
    assert_eq!(read("qc1.R").as_deref(), Some("x <- 3\n"));

    // As it was asked: the files in the folder go and one that Git ignores
    // stays, as before, and the file is back where the other folder was.
    throw_away(client, path, &["data/", "de.R", "qc1.R"]).await;
    assert_eq!(read("data/run.log").as_deref(), Some("aligned\n"));
    assert_eq!(read("data/ctrl.csv"), None);
    assert!(!project.join("data/raw").exists());
    assert_eq!(read("de.R").as_deref(), Some("x <- 1\n"));
    assert_eq!(read("qc1.R").as_deref(), Some("x <- 1\n"));

    // The other way round: a link stands where a folder was. Putting one of
    // its files back deletes the link, which the question says.
    let elsewhere = project.with_extension("moved");
    std::fs::rename(project.join("raw"), &elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, project.join("raw")).unwrap();
    let plan = client.git_discard_plan(path, &["raw/ctrl.R"]).await;
    let plan = plan.unwrap();
    assert_eq!(plan.changed, ["raw/ctrl.R"]);
    assert_eq!((plan.new_files, plan.new_file.as_deref()), (1, Some("raw")));
    throw_away(client, path, &["raw", "raw/ctrl.R", "raw/enza.R"]).await;
    assert!(project.join("raw").symlink_metadata().unwrap().is_dir());
    assert_eq!(read("raw/enza.R").as_deref(), Some("x <- 1\n"));
    assert!(
        elsewhere.join("enza.R").exists(),
        "what the link names stays"
    );
}

#[tokio::test]
async fn a_repository_is_made_changed_committed_and_pushed() {
    if common::ran_apart() {
        return;
    }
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
    std::fs::create_dir(&home).unwrap();
    let global = home.join(".gitconfig");
    std::fs::write(&global, "[init]\n\tdefaultBranch = main\n").unwrap();
    // SAFETY: this is the process's only test, so no other thread reads the
    // environment while it changes.
    unsafe {
        // The user's own git configuration stays out of it, and setting the
        // name and email writes here.
        std::env::set_var("GIT_CONFIG_GLOBAL", &global);
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
    }
    let state = dir.path().join("state");
    std::fs::create_dir(&state).unwrap();
    let daemon = TestDaemon::start(&state).await;
    let client = daemon.client().await;
    let project = dir.path().join("pbmc");
    std::fs::create_dir(&project).unwrap();
    let path = project.to_str().unwrap();

    // Not a repository until it is made one.
    let status = client.git_status(path).await.unwrap();
    assert_eq!(status.repo, "");
    client.git_run(path, GitAction::Init).await.unwrap();
    let status = client.git_status(path).await.unwrap();
    assert_eq!(
        Path::new(&status.repo).canonicalize().unwrap(),
        project.canonicalize().unwrap()
    );
    assert_eq!(status.branch.as_deref(), Some("main"));
    assert_eq!(status.head, None);
    assert_eq!(status.user_name, "");
    assert!(
        client
            .git_run(path, GitAction::Init)
            .await
            .unwrap_err()
            .to_string()
            .contains("already")
    );

    // A commit needs a name and an email.
    client
        .git_run(
            path,
            GitAction::SetUser {
                name: "Juanjose".into(),
                email: "juanjose@example.org".into(),
            },
        )
        .await
        .unwrap();
    let status = client.git_status(path).await.unwrap();
    assert_eq!(
        (status.user_name.as_str(), status.user_email.as_str()),
        ("Juanjose", "juanjose@example.org")
    );

    // New files: a script with its lines, and a folder as one entry.
    std::fs::write(project.join("qc.R"), "x <- 1\ny <- 2\n").unwrap();
    std::fs::create_dir(project.join("data")).unwrap();
    std::fs::write(project.join("data/counts.csv"), "a,b\n1,2\n").unwrap();
    let status = client.git_status(path).await.unwrap();
    assert_eq!(
        files(&status),
        [("data/", None, Some("?")), ("qc.R", None, Some("?"))]
    );
    let qc = &status.files[1];
    assert_eq!(qc.lines.unwrap().added, 2);
    assert_eq!(qc.size, Some(14));
    assert!(
        client
            .git_log(path, 0, None)
            .await
            .unwrap()
            .commits
            .is_empty()
    );
    let diff = client.git_diff(path, "qc.R", false, None).await.unwrap();
    assert_eq!(diff.text, "@@ -0,0 +1,2 @@\n+x <- 1\n+y <- 2\n");
    assert!(!diff.lines, "a new file is staged whole");

    // Staged, then committed.
    client
        .git_run(
            path,
            GitAction::Stage {
                files: vec!["qc.R".into()],
            },
        )
        .await
        .unwrap();
    let status = client.git_status(path).await.unwrap();
    assert_eq!(
        files(&status),
        [("data/", None, Some("?")), ("qc.R", Some("A"), None)]
    );
    assert_eq!(status.files[1].staged_lines.unwrap().added, 2);
    assert!(
        client
            .git_run(
                path,
                GitAction::Commit {
                    message: " ".into(),
                    amend: false
                }
            )
            .await
            .is_err()
    );
    client
        .git_run(
            path,
            GitAction::Commit {
                message: "Add QC script\n\nFilters cells by mitochondrial fraction.".into(),
                amend: false,
            },
        )
        .await
        .unwrap();
    let status = client.git_status(path).await.unwrap();
    assert!(status.head.is_some());
    assert_eq!(files(&status), [("data/", None, Some("?"))]);
    let log = client.git_log(path, 0, None).await.unwrap();
    assert_eq!(log.commits.len(), 1);
    let first = &log.commits[0];
    assert_eq!(first.subject, "Add QC script");
    assert_eq!(first.author, "Juanjose");
    assert_eq!(
        (first.refs[0].kind.as_str(), first.refs[0].name.as_str()),
        ("head", "main")
    );
    let shown = client.git_show(path, &first.sha).await.unwrap();
    assert_eq!(
        shown.message,
        "Add QC script\n\nFilters cells by mitochondrial fraction."
    );
    assert_eq!(shown.files.len(), 1);
    assert_eq!(
        (shown.files[0].path.as_str(), shown.files[0].status.as_str()),
        ("qc.R", "A")
    );
    let diff = client
        .git_diff(path, "qc.R", false, Some(&first.sha))
        .await
        .unwrap();
    assert!(diff.text.starts_with("@@ -0,0 +1,2 @@"), "{diff:?}");
    assert!(!diff.lines);
    assert!(client.git_show(path, "--output=x").await.is_err());

    // A change: its diff before and after staging, then unstaged and
    // thrown away.
    std::fs::write(project.join("qc.R"), "x <- 1\ny <- 3\n").unwrap();
    let status = client.git_status(path).await.unwrap();
    let lines = status.files[1].lines.unwrap();
    assert_eq!((lines.added, lines.removed), (1, 1));
    let diff = client.git_diff(path, "qc.R", false, None).await.unwrap();
    assert!(diff.text.contains("-y <- 2\n+y <- 3\n"), "{diff:?}");
    client
        .git_run(path, GitAction::Stage { files: vec![] })
        .await
        .unwrap();
    let status = client.git_status(path).await.unwrap();
    assert_eq!(
        files(&status),
        [
            ("data/counts.csv", Some("A"), None),
            ("qc.R", Some("M"), None)
        ]
    );
    assert!(
        client
            .git_diff(path, "qc.R", true, None)
            .await
            .unwrap()
            .text
            .contains("+y <- 3")
    );
    client
        .git_run(path, GitAction::Unstage { files: vec![] })
        .await
        .unwrap();
    throw_away(&client, path, &["qc.R", "data/"]).await;
    let status = client.git_status(path).await.unwrap();
    assert!(status.files.is_empty(), "{:?}", status.files);
    assert!(!project.join("data").exists());
    assert_eq!(
        std::fs::read_to_string(project.join("qc.R")).unwrap(),
        "x <- 1\ny <- 2\n"
    );

    // Some lines of a change staged, unstaged and thrown away, by their
    // places in the diff shown; a diff the file no longer matches is
    // refused.
    std::fs::write(project.join("qc.R"), "x <- 10\ny <- 20\nz <- 3\n").unwrap();
    let place = |diff: &str, line: &str| diff.split('\n').position(|l| l == line).unwrap();
    let lines = |kind: &str, diff: &sandhill_proto::GitDiff, picked: &[&str]| {
        let (file, diff, lines) = (
            "qc.R".to_string(),
            diff.text.clone(),
            picked.iter().map(|line| place(&diff.text, line)).collect(),
        );
        match kind {
            "stage" => GitAction::StageLines { file, diff, lines },
            "unstage" => GitAction::UnstageLines { file, diff, lines },
            _ => GitAction::DiscardLines { file, diff, lines },
        }
    };
    let index = || git(&project, &["show", ":qc.R"]);
    let worktree = || std::fs::read_to_string(project.join("qc.R")).unwrap();
    let diff = client.git_diff(path, "qc.R", false, None).await.unwrap();
    assert!(diff.lines, "{diff:?}");
    client
        .git_run(path, lines("stage", &diff, &["-x <- 1", "+x <- 10"]))
        .await
        .unwrap();
    assert_eq!(index(), "x <- 10\ny <- 2\n");
    let diff = client.git_diff(path, "qc.R", false, None).await.unwrap();
    client
        .git_run(path, lines("stage", &diff, &["+z <- 3"]))
        .await
        .unwrap();
    assert_eq!(index(), "x <- 10\ny <- 2\nz <- 3\n");
    let staged = client.git_diff(path, "qc.R", true, None).await.unwrap();
    assert!(staged.lines, "{staged:?}");
    client
        .git_run(path, lines("unstage", &staged, &["-x <- 1", "+x <- 10"]))
        .await
        .unwrap();
    assert_eq!(index(), "x <- 1\ny <- 2\nz <- 3\n");
    let diff = client.git_diff(path, "qc.R", false, None).await.unwrap();
    client
        .git_run(path, lines("discard", &diff, &["-y <- 2", "+y <- 20"]))
        .await
        .unwrap();
    assert_eq!(worktree(), "x <- 10\ny <- 2\nz <- 3\n");
    assert_eq!(index(), "x <- 1\ny <- 2\nz <- 3\n");
    let again = lines("discard", &diff, &["-y <- 2", "+y <- 20"]);
    assert!(client.git_run(path, again).await.unwrap().changed);
    // Refused for a change elsewhere in the file as well.
    let diff = client.git_diff(path, "qc.R", false, None).await.unwrap();
    std::fs::write(project.join("qc.R"), "x <- 10\ny <- 2\nz <- 4\n").unwrap();
    let elsewhere = lines("discard", &diff, &["-x <- 1", "+x <- 10"]);
    assert!(client.git_run(path, elsewhere).await.unwrap().changed);
    assert_eq!(worktree(), "x <- 10\ny <- 2\nz <- 4\n");
    client
        .git_run(path, GitAction::Unstage { files: vec![] })
        .await
        .unwrap();
    throw_away(&client, path, &["qc.R"]).await;
    assert!(client.git_status(path).await.unwrap().files.is_empty());

    throwing_away_reaches_the_files_named_alone(&client, &dir.path().join("thrown")).await;

    // A branch with a commit, undone and made again.
    client
        .git_run(
            path,
            GitAction::CreateBranch {
                name: "exp/harmony".into(),
            },
        )
        .await
        .unwrap();
    std::fs::write(project.join("harmony.R"), "library(harmony)\n").unwrap();
    client
        .git_run(path, GitAction::Stage { files: vec![] })
        .await
        .unwrap();
    let commit = |message: &str| GitAction::Commit {
        message: message.into(),
        amend: false,
    };
    client.git_run(path, commit("Try harmony")).await.unwrap();
    client.git_run(path, GitAction::UndoCommit).await.unwrap();
    let status = client.git_status(path).await.unwrap();
    assert_eq!(files(&status), [("harmony.R", Some("A"), None)]);
    client
        .git_run(path, commit("Try harmony integration"))
        .await
        .unwrap();
    client
        .git_run(
            path,
            GitAction::Switch {
                branch: "main".into(),
            },
        )
        .await
        .unwrap();
    let status = client.git_status(path).await.unwrap();
    assert_eq!(status.branch.as_deref(), Some("main"));
    assert_eq!(status.branches, ["exp/harmony", "main"]);
    let log = client.git_log(path, 0, None).await.unwrap();
    assert_eq!(log.commits.len(), 2);
    assert_eq!(log.commits[0].subject, "Try harmony integration");
    assert_eq!(log.commits[0].refs[0].name, "exp/harmony");
    assert_eq!(log.commits[0].parents, [log.commits[1].sha.clone()]);
    let page = client.git_log(path, 1, Some(1)).await.unwrap();
    assert_eq!(page.commits[0].subject, "Add QC script");
    assert!(!page.more);
    assert!(client.git_log(path, 0, Some(1)).await.unwrap().more);

    // Stashed and brought back.
    std::fs::write(project.join("qc.R"), "x <- 10\ny <- 2\n").unwrap();
    client
        .git_run(path, GitAction::Stash { message: None })
        .await
        .unwrap();
    let status = client.git_status(path).await.unwrap();
    assert!(status.files.is_empty());
    assert_eq!(status.stashes, 1);
    client.git_run(path, GitAction::StashPop).await.unwrap();
    let status = client.git_status(path).await.unwrap();
    assert_eq!(files(&status), [("qc.R", None, Some("M"))]);
    assert_eq!(status.stashes, 0);
    throw_away(&client, path, &["qc.R"]).await;

    // Pushing needs a remote; the first push sets the upstream.
    let err = client.git_run(path, GitAction::Push).await.unwrap_err();
    assert!(err.to_string().contains("no remote"), "{err}");
    let remote = dir.path().join("remote.git");
    git(
        dir.path(),
        &["init", "-q", "--bare", remote.to_str().unwrap()],
    );
    git(
        &project,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    client.git_run(path, GitAction::Push).await.unwrap();
    let status = client.git_status(path).await.unwrap();
    assert_eq!(status.upstream.as_deref(), Some("origin/main"));
    assert_eq!(status.remote_branches, ["origin/main"]);
    assert_eq!((status.ahead, status.behind), (0, 0));
    std::fs::write(project.join("README.md"), "# PBMC\n").unwrap();
    client
        .git_run(path, GitAction::Stage { files: vec![] })
        .await
        .unwrap();
    client.git_run(path, commit("Add a README")).await.unwrap();
    assert_eq!(client.git_status(path).await.unwrap().ahead, 1);
    client.git_run(path, GitAction::Push).await.unwrap();
    client.git_run(path, GitAction::Fetch).await.unwrap();
    client
        .git_run(path, GitAction::Pull { rebase: false })
        .await
        .unwrap();
    let status = client.git_status(path).await.unwrap();
    assert_eq!((status.ahead, status.behind), (0, 0));
    let log = client.git_log(path, 0, None).await.unwrap();
    let readme = log
        .commits
        .iter()
        .find(|c| c.subject == "Add a README")
        .unwrap();
    let kinds: Vec<_> = readme
        .refs
        .iter()
        .map(|r| (r.kind.as_str(), r.name.as_str()))
        .collect();
    assert_eq!(kinds, [("head", "main"), ("remote", "origin/main")]);

    // A merge that stops on a conflict, and stopping it.
    git(&project, &["checkout", "-q", "exp/harmony"]);
    std::fs::write(project.join("qc.R"), "x <- 1\ny <- 20\n").unwrap();
    git(&project, &["commit", "-q", "-am", "Change y on the branch"]);
    git(&project, &["checkout", "-q", "main"]);
    std::fs::write(project.join("qc.R"), "x <- 1\ny <- 30\n").unwrap();
    git(&project, &["commit", "-q", "-am", "Change y on main"]);
    let merge = |branch: &str| GitAction::Merge {
        branch: branch.into(),
    };
    for wrong in ["main", "nope", "--abort"] {
        assert!(client.git_run(path, merge(wrong)).await.is_err(), "{wrong}");
    }
    let done = client.git_run(path, merge("exp/harmony")).await.unwrap();
    assert!(done.output.contains("CONFLICT"), "{done:?}");
    let status = client.git_status(path).await.unwrap();
    assert_eq!(status.state.as_deref(), Some("merging"));
    assert!(
        status
            .merge_message
            .as_deref()
            .unwrap()
            .starts_with("Merge branch 'exp/harmony'"),
        "{:?}",
        status.merge_message
    );
    let conflicted: Vec<_> = status.files.iter().filter(|f| f.conflict).collect();
    assert_eq!(conflicted.len(), 1);
    assert_eq!(conflicted[0].path, "qc.R");
    client.git_run(path, GitAction::Abort).await.unwrap();
    let status = client.git_status(path).await.unwrap();
    assert_eq!(status.state, None);
    assert_eq!(status.merge_message, None);
    assert!(status.files.is_empty());

    // Merged again and settled by taking the branch's side, then committed
    // with git's message: a commit with both parents.
    client.git_run(path, merge("exp/harmony")).await.unwrap();
    client
        .git_run(
            path,
            GitAction::Resolve {
                file: "qc.R".into(),
                side: sandhill_proto::GitSide::Theirs,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(project.join("qc.R")).unwrap(),
        "x <- 1\ny <- 20\n"
    );
    let status = client.git_status(path).await.unwrap();
    assert_eq!(
        files(&status),
        [("harmony.R", Some("A"), None), ("qc.R", Some("M"), None)]
    );
    let message = status.merge_message.unwrap();
    client.git_run(path, commit(&message)).await.unwrap();
    let status = client.git_status(path).await.unwrap();
    assert_eq!(status.state, None);
    let log = client.git_log(path, 0, None).await.unwrap();
    assert_eq!(log.commits[0].subject, "Merge branch 'exp/harmony'");
    assert_eq!(log.commits[0].parents.len(), 2);
    // A branch with nothing new merges as nothing.
    let done = client.git_run(path, merge("exp/harmony")).await.unwrap();
    assert!(done.output.contains("up to date"), "{done:?}");

    // Write it, with a stand-in for Claude Code that answers from a script.
    let bin = dir.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let fake = bin.join("claude");
    std::fs::write(
        &fake,
        "#!/bin/sh\n\
         if [ \"$1\" = --help ]; then echo '--model --tools --no-session-persistence'; exit 0; fi\n\
         echo \"$@\" > \"$(dirname \"$0\")/args.txt\"\n\
         cat > \"$(dirname \"$0\")/input.txt\"\n\
         printf '```\\nPin Seurat in the README\\n\\nSo the analysis reruns the same.\\n```\\n'\n",
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path_var = std::env::var_os("PATH").unwrap_or_default();
    let joined =
        std::env::join_paths(std::iter::once(bin.clone()).chain(std::env::split_paths(&path_var)))
            .unwrap();
    // SAFETY: as above, nothing else reads the environment meanwhile.
    unsafe { std::env::set_var("PATH", joined) };
    let err = client.git_write_message(path, None).await.unwrap_err();
    assert!(err.to_string().contains("stage the changes"), "{err}");
    std::fs::write(project.join("README.md"), "# PBMC\n\nSeurat 5.1\n").unwrap();
    client
        .git_run(path, GitAction::Stage { files: vec![] })
        .await
        .unwrap();
    let message = client.git_write_message(path, None).await.unwrap();
    assert_eq!(message.agent, "claude");
    assert_eq!(message.summary, "Pin Seurat in the README");
    assert_eq!(message.body, "So the analysis reruns the same.");
    let input = std::fs::read_to_string(bin.join("input.txt")).unwrap();
    assert!(
        input.contains("Recent commit subjects:\nMerge branch 'exp/harmony'\n"),
        "{input}"
    );
    assert!(input.contains("+Seurat 5.1"), "{input}");
    let args = std::fs::read_to_string(bin.join("args.txt")).unwrap();
    assert!(args.starts_with("-p Write a git commit message"), "{args}");
    assert!(args.contains("--model haiku"), "{args}");
    assert!(!args.contains("--strict-mcp-config"), "{args}");
}
