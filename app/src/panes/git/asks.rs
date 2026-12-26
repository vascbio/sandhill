//! The Git pane's questions and prompts: asking, answering, and their
//! cards over the history (`app/src/git/pane/asks.rs`).

use nsh_core::prelude::*;
use sandhill_proto::{Call, FileText, GitAction, GitDiscardPlan, GitStatus};

use super::logic::{branch_name, split_path, too_big};
use super::{
    Git, GitAsk, GitPrompt, accent_soft, act, act_then, card_button, credential_note, field,
};
use crate::look::{self, palette};
use crate::welcome::widgets::{Kind, Size, red_button};
use crate::workbench::Workbench;

/// Answers the big-file question: ignore it (adds it to .gitignore),
/// stage it anyway, or cancel.
fn answer_big(wb: &Workbench, choice: &str) {
    let Some(GitAsk::Big(file, paths, _all)) = wb.git.ask.get_untracked() else {
        return;
    };
    wb.git.ask.set(None);
    match choice {
        "stage" => act(
            wb,
            GitAction::Stage { files: paths },
            "stage",
            "Could not stage",
            None,
        ),
        "ignore" => {
            let Some(daemon) = wb.daemon() else {
                return;
            };
            let gitignore = format!("{}/.gitignore", wb.git.repo());
            let line = format!("/{}", file.path);
            let mut rest: Vec<String> = paths.into_iter().filter(|p| *p != file.path).collect();
            if !rest.contains(&".gitignore".to_string()) {
                rest.push(".gitignore".into());
            }
            let read = daemon.call::<FileText>(Call::ReadFile {
                path: gitignore.clone(),
            });
            let wb2 = wb.clone();
            wb.task(async move {
                let text = read.await.map(|f| f.text).unwrap_or_default();
                let wrote = if text.lines().any(|l| l == line) {
                    Ok(())
                } else {
                    let joined = format!(
                        "{text}{}{line}\n",
                        if text.is_empty() || text.ends_with('\n') {
                            ""
                        } else {
                            "\n"
                        }
                    );
                    daemon
                        .call::<serde_json::Value>(Call::WriteFile {
                            path: gitignore,
                            text: joined,
                            expected_mtime_ms: None,
                            base64: false,
                            create: true,
                        })
                        .await
                        .map(|_| ())
                };
                match wrote {
                    Ok(()) => act(
                        &wb2,
                        GitAction::Stage { files: rest },
                        "stage",
                        "Could not stage",
                        None,
                    ),
                    Err(err) => wb2.git.set_note(
                        format!("Could not add {} to .gitignore: {err:#}", file.path),
                        true,
                    ),
                }
            });
        }
        _ => {}
    }
}

/// Asks before the changes to `files`, as the status names them, are thrown
/// away. What that does is read first, so that the question says it. Asked
/// `again` when they changed after the question, which it says too.
pub(super) fn ask_discard(wb: &Workbench, files: Vec<String>, again: bool) {
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let git = wb.git.clone();
    git.ask.set(None);
    let mine = git.inner.asking.get() + 1;
    git.inner.asking.set(mine);
    let plan = daemon.call::<GitDiscardPlan>(Call::GitDiscardPlan {
        path: project.clone(),
        files: files.clone(),
    });
    let wb2 = wb.clone();
    wb.task(async move {
        let plan = plan.await;
        // Another project, or something else asked since.
        if wb2.project_path().as_deref() != Some(&project)
            || git.inner.asking.get() != mine
            || git.ask.with_untracked(Option::is_some)
        {
            return;
        }
        match plan {
            Ok(plan) if plan.changed.is_empty() && plan.new_files == 0 => {
                git.set_note("There is nothing to throw away now.".into(), false)
            }
            Ok(plan) => git.ask.set(Some(GitAsk::Discard(files, plan, again))),
            Err(err) => {
                let err = format!("{err:#}");
                git.set_note(
                    if err.contains("unknown variant") {
                        "Update Sandhill on that computer to throw changes away.".into()
                    } else {
                        format!("Could not read what would be thrown away: {err}")
                    },
                    true,
                )
            }
        }
    });
}

/// Throws away the changes to `files` as `seen`, or asks again.
fn throw_away(wb: &Workbench, files: Vec<String>, seen: String) {
    let project = wb.project_path();
    let action = GitAction::Discard {
        files: files.clone(),
        seen,
    };
    act_then(wb, action, "discard", move |wb, done| match done {
        Ok(done) if done.changed && wb.project_path() == project => ask_discard(wb, files, true),
        Ok(_) => {}
        Err(err) => wb
            .git
            .set_note(format!("Could not throw the changes away: {err:#}"), true),
    });
}

/// The question before the changes to `files` are thrown away, and the line
/// under it. New files are deleted, which it says: by name when there is
/// one, or how many (Juanjose, 2026-12-26).
fn discard_words(files: &[String], plan: &GitDiscardPlan, again: bool) -> (String, String) {
    let name = |path: &str| split_path(path).0;
    let detail = |detail: &str| match files {
        _ if !again => detail.to_string(),
        [_] => format!("It changed, so nothing was thrown away. {detail}"),
        _ => format!("Some of them changed, so nothing was thrown away. {detail}"),
    };
    let new = match (&plan.new_file, files) {
        (_, [folder]) if folder.ends_with('/') => {
            let folder = name(folder);
            let s = if plan.new_files == 1 { "" } else { "s" };
            let n = plan.new_files;
            format!("{n} new file{s} in {}", folder.trim_end_matches('/'))
        }
        (Some(file), _) => name(file),
        (None, _) => format!("{} new files", plan.new_files),
    };
    let changed = match &plan.changed[..] {
        [] if plan.new_files == 1 => {
            let why = "It isn't in Git, so it can't be brought back.";
            return (format!("Delete {new}?"), detail(why));
        }
        [] => {
            let why = "They aren't in Git, so they can't be brought back.";
            return (format!("Delete {new}?"), detail(why));
        }
        [file] => name(file),
        files => format!("{} files", files.len()),
    };
    let delete = match plan.new_files {
        0 => String::new(),
        _ => format!(" and delete {new}"),
    };
    (
        format!("Throw away the changes to {changed}{delete}?"),
        detail("Staged changes stay. This can't be undone."),
    )
}

/// Whether what `ask` is about is, in the state read `now`, as it was in
/// the one `before`: a yes reaches only what was asked about (Juanjose,
/// 2026-12-26). The commit an Undo names is still the last one, on the same
/// branch, and a merge goes into the branch the card names. A question about
/// throwing changes away stands while there are any: the daemon does nothing
/// once they aren't those asked about, and they are asked about again.
fn still_about(ask: &GitAsk, before: &GitStatus, now: &GitStatus) -> bool {
    // A new folder is one row until one of its files is staged.
    let within = |a: &str, b: &str| a == b || b.ends_with('/') && a.starts_with(b);
    match ask {
        GitAsk::Discard(asked, ..) => {
            let mut changed = now.files.iter().filter(|f| f.unstaged.is_some());
            now.more
                || changed.any(|f| {
                    let about = |a: &String| within(a, &f.path) || within(&f.path, a);
                    asked.iter().any(about)
                })
        }
        GitAsk::Undo(..) => before.head == now.head && before.branch == now.branch,
        GitAsk::Merge(_) | GitAsk::Rebase(_) => before.branch == now.branch,
        // By name.
        GitAsk::Big(..) | GitAsk::Tag(_) => true,
    }
}

/// The question goes when what it is about isn't as it was, in the state
/// just read (`next`, not shown yet).
pub(super) fn drop_if_changed(git: &Git, next: &GitStatus) {
    let changed = git.ask.with_untracked(|ask| {
        git.status.with_untracked(|before| {
            let (Some(ask), Some(before)) = (ask, before) else {
                return false;
            };
            !still_about(ask, before, next)
        })
    });
    if changed {
        git.ask.set(None);
    }
}

/// The answer to a question, by the button pressed.
fn answer(wb: &Workbench, choice: &'static str) {
    let Some(ask) = wb.git.ask.get_untracked() else {
        return;
    };
    if choice == "cancel" {
        wb.git.ask.set(None);
        return;
    }
    if let GitAsk::Big(..) = ask {
        return answer_big(wb, choice);
    }
    // While the pane's own commit, switch or unstage runs, Git can still
    // read as before it: the question stays until that has ended.
    if wb.git.busy.get_untracked().is_some() {
        return;
    }
    wb.git.ask.set(None);
    if let GitAsk::Discard(files, plan, _) = ask {
        return throw_away(wb, files, plan.seen);
    }
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    // The pane reads Git every few seconds: an agent or a terminal may have
    // committed or switched branches since.
    let before = wb.git.status.get_untracked().unwrap_or_default();
    wb.git.busy.set(Some("answer"));
    let read = daemon.call::<GitStatus>(Call::GitStatus {
        path: project.clone(),
    });
    let wb2 = wb.clone();
    wb.task(async move {
        let read = read.await;
        wb2.git.busy.set(None);
        if wb2.project_path().as_deref() != Some(&project) {
            return;
        }
        match read {
            Ok(now) if still_about(&ask, &before, &now) => run(&wb2, ask, choice),
            Ok(_) => {
                super::read_status(&wb2);
                wb2.git.set_note(CHANGED.into(), true);
            }
            Err(err) => wb2
                .git
                .set_note(format!("Could not read Git: {err:#}"), true),
        }
    });
}

/// What the pane says when a yes came too late to be about what was asked.
const CHANGED: &str = "Git changed after this was asked, so nothing was done.";

/// Does what the question asked.
fn run(wb: &Workbench, ask: GitAsk, choice: &'static str) {
    let into = wb
        .git
        .status
        .with_untracked(|s| s.as_ref().and_then(|s| s.branch.clone()))
        .unwrap_or_else(|| "HEAD".into());
    match ask {
        GitAsk::Undo(..) => act(
            wb,
            GitAction::UndoCommit,
            "undo_commit",
            "Could not undo the commit",
            None,
        ),
        GitAsk::Merge(branch) => {
            let b = branch.clone();
            act(
                wb,
                GitAction::Merge {
                    branch: branch.clone(),
                },
                "merge",
                format!("Could not merge {branch}"),
                Some(Box::new(move |out| {
                    if out.contains("CONFLICT") {
                        None
                    } else if out.to_lowercase().contains("up to date") {
                        Some(format!("{into} already has everything in {b}"))
                    } else {
                        Some(format!("Merged {b} into {into}"))
                    }
                })),
            )
        }
        GitAsk::Rebase(branch) => {
            let b = branch.clone();
            act(
                wb,
                GitAction::Rebase {
                    branch: branch.clone(),
                },
                "rebase",
                format!("Could not rebase onto {branch}"),
                Some(Box::new(move |out| {
                    let lower = out.to_lowercase();
                    if out.contains("CONFLICT") || lower.contains("could not apply") {
                        None
                    } else if lower.contains("up to date") {
                        Some(format!("{into} is already on top of {b}"))
                    } else {
                        Some(format!("Rebased {into} onto {b}"))
                    }
                })),
            )
        }
        GitAsk::Tag(name) => {
            if choice == "push" {
                let n = name.clone();
                act(
                    wb,
                    GitAction::PushTag { name: name.clone() },
                    "push_tag",
                    format!("Could not push {name}"),
                    Some(Box::new(move |_| Some(format!("Pushed {n}")))),
                )
            } else {
                act(
                    wb,
                    GitAction::DeleteTag { name: name.clone() },
                    "delete_tag",
                    format!("Could not delete {name}"),
                    None,
                )
            }
        }
        GitAsk::Big(..) | GitAsk::Discard(..) => {}
    }
}

/// A question's button by its name, for the check aid.
pub(super) fn answer_named(wb: &Workbench, choice: &str) {
    const CHOICES: [&str; 9] = [
        "delete", "discard", "undo", "ignore", "stage", "merge", "rebase", "push", "cancel",
    ];
    if let Some(c) = CHOICES.iter().find(|c| **c == choice) {
        answer(wb, c);
    }
}

/// Asks for a line of text: a branch's or tag's name, a stash's note, or a
/// password git or ssh wants.
pub(super) fn ask_text(wb: &Workbench, prompt: GitPrompt) {
    batch(|| {
        wb.git.menu.set(None);
        wb.git.prompt_text.set(String::new());
        wb.git.prompt.set(Some(prompt));
    });
    let field = wb.git.anchors.prompt;
    request_animation_frame(move |_| field.focus());
}

/// The text asked for, typed (`ok`) or cancelled.
fn answer_prompt(wb: &Workbench, ok: bool) {
    let Some(prompt) = wb.git.prompt.get_untracked() else {
        return;
    };
    let text = wb.git.prompt_text.get_untracked();
    batch(|| {
        wb.git.prompt.set(None);
        wb.git.prompt_text.set(String::new());
    });
    if let GitPrompt::Credential { id, .. } = prompt {
        if let Some(daemon) = wb.daemon() {
            daemon.fire(Call::Answer {
                id,
                result: ok.then_some(serde_json::Value::String(text)),
                error: (!ok).then(|| "cancelled".to_string()),
            });
        }
        return;
    }
    if !ok {
        return;
    }
    match prompt {
        GitPrompt::NewBranch => match branch_name(&text) {
            Some(name) => act(
                wb,
                GitAction::CreateBranch { name },
                "create_branch",
                "Could not make the branch",
                None,
            ),
            None => wb.git.set_note(
                format!(
                    "“{text}” can't be a branch name: use letters, numbers, - _ / and no spaces."
                ),
                true,
            ),
        },
        GitPrompt::NewTag => {
            let name = text.trim().to_string();
            if name.is_empty() {
                return;
            }
            let n = name.clone();
            act(
                wb,
                GitAction::CreateTag { name, sha: None },
                "create_tag",
                "Could not make the tag",
                Some(Box::new(move |_| {
                    Some(format!("Tagged the current commit {n}"))
                })),
            )
        }
        GitPrompt::Stash => {
            let message = Some(text.trim().to_string()).filter(|m| !m.is_empty());
            act(
                wb,
                GitAction::Stash { message },
                "stash",
                "Could not stash",
                None,
            )
        }
        GitPrompt::Credential { .. } => {}
    }
}

/// A question's card: its title, what it means, its buttons and Cancel.
fn card(title: String, detail: Option<String>, row: View) -> View {
    let p = palette();
    view()
        .flex_none()
        .gap(px(look::GAP_4))
        .mx(px(look::GAP_4))
        .my(px(look::PANE_PAD_Y))
        .px(px(look::GAP_8))
        .py(px(look::PANE_PAD_Y))
        .rounded(px(look::RADIUS))
        .bg(accent_soft())
        .child(text(title).font_weight(FontWeight::MEDIUM))
        .child(detail.filter(|d| !d.is_empty()).map(|d| {
            text(d)
                .text_size(move || px(look::small()))
                .text_color(p.muted)
        }))
        .child(row)
}

/// What a question's button is: it removes something, is the main answer, or
/// another one.
enum Verb {
    Red,
    Main,
    Other,
}

/// The question asked, when there is one.
pub(super) fn ask_card(wb: &Workbench) -> AnyElement {
    let wb = wb.clone();
    let ask = wb.git.ask;
    dynamic(move || {
        let ask = ask.get()?;
        let status = wb.git.status.get_untracked().unwrap_or_default();
        let into = status.branch.clone().unwrap_or_else(|| "HEAD".into());
        let has_remote = !status.remotes.is_empty();
        let (title, detail, buttons): (String, String, Vec<(&'static str, &'static str, Verb)>) =
            match &ask {
                GitAsk::Discard(files, plan, again) => {
                    let (title, detail) = discard_words(files, plan, *again);
                    let verb = if plan.changed.is_empty() {
                        ("delete", "Delete", Verb::Red)
                    } else {
                        ("discard", "Throw away", Verb::Red)
                    };
                    (title, detail, vec![verb])
                }
                GitAsk::Undo(subject, pushed) => (
                    if subject.is_empty() {
                        "Undo the last commit?".into()
                    } else {
                        format!("Undo “{subject}”?")
                    },
                    if *pushed {
                        "It's already pushed; undoing it here doesn't take it back there. Its changes stay staged.".into()
                    } else {
                        "Its changes stay staged, so you can commit them again.".into()
                    },
                    vec![("undo", "Undo", Verb::Main)],
                ),
                GitAsk::Big(file, ..) => (
                    format!(
                        "Stage {}? It is {}.",
                        split_path(&file.path).0,
                        crate::units::file_size(file.size.unwrap_or(0))
                    ),
                    format!(
                        "{} Data this big usually stays out of Git: Ignore it adds the file to .gitignore, so Git leaves it out.",
                        too_big(file.size.unwrap_or(0))
                    ),
                    vec![
                        ("ignore", "Ignore it", Verb::Main),
                        ("stage", "Stage anyway", Verb::Other),
                    ],
                ),
                GitAsk::Merge(branch) => (
                    format!("Merge {branch} into {into}?"),
                    format!(
                        "Its commits join {into}. Where both changed the same lines, the files are marked ! to settle: edit them, or keep Mine or take Theirs, then commit."
                    ),
                    vec![("merge", "Merge", Verb::Main)],
                ),
                GitAsk::Rebase(branch) => (
                    format!("Rebase {into} onto {branch}?"),
                    format!(
                        "{into}'s own commits are made again on top of {branch}, for a straight history. Where both changed the same lines, it stops with the files marked ! to settle, stage, then Continue."
                    ),
                    vec![("rebase", "Rebase", Verb::Main)],
                ),
                GitAsk::Tag(name) => (
                    format!("Tag {name}"),
                    if has_remote {
                        "Push sends it to the remote; Delete takes it off here only.".into()
                    } else {
                        String::new()
                    },
                    if has_remote {
                        vec![("delete", "Delete", Verb::Red), ("push", "Push", Verb::Main)]
                    } else {
                        vec![("delete", "Delete", Verb::Red)]
                    },
                ),
            };
        // Cancel first, then the verbs, red only when they remove
        // something (the shared rules; the verb came first, in the
        // accent); Escape is Cancel.
        let escape = wb.clone();
        look::on_escape(move || answer(&escape, "cancel"));
        let w = wb.clone();
        let mut row = view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(look::GAP_8))
            .child(
                card_button("Cancel", Kind::Plain)
                    .test_id("git-ask-cancel")
                    .on_press(move || answer(&w, "cancel")),
            );
        for (choice, label, verb) in buttons {
            let w = wb.clone();
            let act = move || answer(&w, choice);
            row = row.child(
                match verb {
                    Verb::Red => red_button(label, Size::Card, true, act),
                    Verb::Main => card_button(label, Kind::Primary).on_press(act),
                    Verb::Other => card_button(label, Kind::Plain).on_press(act),
                }
                .test_id(&format!("git-ask-{choice}")),
            );
        }
        Some(card(title, Some(detail), row))
    })
    .into_element()
}

/// The line of text asked for, when one is.
pub(super) fn prompt_card(wb: &Workbench) -> AnyElement {
    let wb = wb.clone();
    let prompt = wb.git.prompt;
    dynamic(move || {
        let prompt = prompt.get()?;
        let (title, detail, ok, placeholder) = match &prompt {
            GitPrompt::NewBranch => (
                "New branch".to_string(),
                Some("Made from the current commit, and switched to."),
                "Create",
                "Branch name, like feature/qc",
            ),
            GitPrompt::NewTag => (
                "New tag".into(),
                Some("Marks the current commit: a release like v1.0, or the version a paper used."),
                "Create",
                "Tag, like v1.0",
            ),
            GitPrompt::Stash => (
                "Stash changes".into(),
                Some("Puts every change aside, new files too, and leaves the working tree clean."),
                "Stash",
                "A note for the stash (optional)",
            ),
            GitPrompt::Credential { prompt, secret, .. } => (
                prompt.clone(),
                if *secret {
                    credential_note(prompt)
                } else {
                    None
                },
                "Sign in",
                "",
            ),
        };
        let secret = matches!(prompt, GitPrompt::Credential { secret: true, .. });
        let (submit, go, cancel, escape) = (wb.clone(), wb.clone(), wb.clone(), wb.clone());
        let input = crate::welcome::widgets::on_escape(
            field(wb.git.prompt_text, placeholder)
                .masked(secret)
                .element_ref(&wb.git.anchors.prompt)
                .test_id("git-prompt-field")
                .on_submit(move |_: &str| answer_prompt(&submit, true)),
            move || answer_prompt(&escape, false),
        );
        let row = view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .child(input)
            .child(
                card_button(ok, Kind::Primary)
                    .test_id("git-prompt-ok")
                    .on_press(move || answer_prompt(&go, true)),
            )
            .child(
                card_button("Cancel", Kind::Plain)
                    .test_id("git-prompt-cancel")
                    .on_press(move || answer_prompt(&cancel, false)),
            );
        Some(card(title, detail.map(str::to_string), row))
    })
    .into_element()
}

#[cfg(test)]
mod tests {
    use sandhill_proto::{GitDiscardPlan, GitFile, GitStatus};

    use super::{GitAsk, discard_words, still_about};

    /// `files`: a path and its change not staged ("?": not in Git).
    fn status(head: &str, branch: &str, files: &[(&str, Option<&str>)]) -> GitStatus {
        let files = files.iter().map(|(path, unstaged)| GitFile {
            path: (*path).into(),
            unstaged: unstaged.map(Into::into),
            ..GitFile::default()
        });
        GitStatus {
            head: Some(head.into()),
            branch: Some(branch.into()),
            files: files.collect(),
            ..GitStatus::default()
        }
    }

    #[test]
    fn a_question_says_how_many_new_files_are_deleted() {
        let plan = |changed: &[&str], new: &[&str]| GitDiscardPlan {
            changed: changed.iter().map(|f| f.to_string()).collect(),
            new_files: new.len() as u64,
            new_file: (new.len() == 1).then(|| new[0].to_string()),
            seen: String::new(),
        };
        let cases: [(&[&str], GitDiscardPlan, &str); 9] = [
            (
                &["R/de.R"],
                plan(&["R/de.R"], &[]),
                "Throw away the changes to de.R?",
            ),
            (
                &["a", "b"],
                plan(&["a", "b"], &[]),
                "Throw away the changes to 2 files?",
            ),
            (&["R/new.R"], plan(&[], &["R/new.R"]), "Delete new.R?"),
            (&["a", "b"], plan(&[], &["a", "b"]), "Delete 2 new files?"),
            (
                &["raw/qc/"],
                plan(&[], &["raw/qc/a"]),
                "Delete 1 new file in qc?",
            ),
            (
                &["raw/"],
                plan(&[], &["raw/a", "raw/b"]),
                "Delete 2 new files in raw?",
            ),
            (
                &["a", "b/new.R"],
                plan(&["a"], &["b/new.R"]),
                "Throw away the changes to a and delete new.R?",
            ),
            (
                &["a", "b", "raw/"],
                plan(&["a", "b"], &["raw/c", "raw/d"]),
                "Throw away the changes to 2 files and delete 2 new files?",
            ),
            // A folder that stands where the file was.
            (
                &["qc"],
                plan(&["qc"], &["qc/new.R"]),
                "Throw away the changes to qc and delete new.R?",
            ),
        ];
        for (files, plan, question) in cases {
            let files: Vec<String> = files.iter().map(|f| f.to_string()).collect();
            assert_eq!(discard_words(&files, &plan, false).0, question);
            let (again, why) = discard_words(&files, &plan, true);
            assert_eq!(again, question);
            let who = if files.len() == 1 {
                "It"
            } else {
                "Some of them"
            };
            let because = format!("{who} changed, so nothing was thrown away. ");
            assert!(why.starts_with(&because), "{question}: {why}");
        }
    }

    #[test]
    fn a_question_is_about_what_it_was_asked_about() {
        let before = status(
            "1a",
            "main",
            &[("de.R", Some("M")), ("notes.md", Some("?"))],
        );
        let all = before.files.iter().map(|f| f.path.clone()).collect();
        let about = |files| GitAsk::Discard(files, GitDiscardPlan::default(), false);
        let de = about(vec!["de.R".into()]);
        let notes = about(vec!["notes.md".into()]);
        let every = about(all);
        let undo = GitAsk::Undo("Add QC".into(), false);
        let merge = GitAsk::Merge("harmony".into());
        let rebase = GitAsk::Rebase("harmony".into());
        let tag = GitAsk::Tag("v1.0".into());
        let asks = [&de, &notes, &every, &undo, &merge, &rebase, &tag];
        let (m, new) = (Some("M"), Some("?"));
        // What Git says next, and which of the questions stay.
        let cases: [(&str, GitStatus, [bool; 7]); 7] = [
            ("nothing changed", before.clone(), [true; 7]),
            (
                "another file changed",
                status("1a", "main", &[("de.R", m), ("notes.md", new), ("qc.R", m)]),
                [true; 7],
            ),
            (
                "a commit made",
                status("2b", "main", &[("de.R", m), ("notes.md", new)]),
                [true, true, true, false, true, true, true],
            ),
            (
                "another branch",
                status("1a", "exp", &[("de.R", m), ("notes.md", new)]),
                [true, true, true, false, false, false, true],
            ),
            (
                "de.R no longer in Git: the yes asks again",
                status("1a", "main", &[("de.R", new), ("notes.md", new)]),
                [true; 7],
            ),
            (
                "notes.md staged",
                status("1a", "main", &[("de.R", m), ("notes.md", None)]),
                [true, false, true, true, true, true, true],
            ),
            (
                "notes.md gone",
                status("1a", "main", &[("de.R", m)]),
                [true, false, true, true, true, true, true],
            ),
        ];
        for (what, now, stay) in cases {
            for (ask, stays) in asks.into_iter().zip(stay) {
                assert_eq!(still_about(ask, &before, &now), stays, "{what}: {ask:?}");
            }
        }
        // A new folder's row becomes its files' rows once one is staged, and
        // theirs the folder's when it is unstaged.
        for (asked, now) in [("raw/", "raw/a.csv"), ("raw/a.csv", "raw/")] {
            let now = status("1a", "main", &[(now, new)]);
            assert!(still_about(&about(vec![asked.into()]), &before, &now));
        }
    }
}
