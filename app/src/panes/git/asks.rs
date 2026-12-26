//! The Git pane's questions and prompts: asking, answering, and their
//! cards over the history (`app/src/git/pane/asks.rs`).

use nsh_core::prelude::*;
use sandhill_proto::{Call, FileText, GitAction};

use super::logic::{branch_name, split_path, too_big};
use super::{GitAsk, GitPrompt, accent_soft, act, card_button, credential_note, field};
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
    wb.git.ask.set(None);
    let into = wb
        .git
        .status
        .with_untracked(|s| s.as_ref().and_then(|s| s.branch.clone()))
        .unwrap_or_else(|| "HEAD".into());
    match ask {
        GitAsk::Discard(files, _) => act(
            wb,
            GitAction::Discard { files },
            "discard",
            "Could not throw the changes away",
            None,
        ),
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
        GitAsk::Big(..) => {}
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
                GitAsk::Discard(files, fresh) => {
                    let name = if files.len() == 1 {
                        split_path(&files[0]).0
                    } else {
                        format!("{} files", files.len())
                    };
                    if *fresh {
                        (
                            format!("Delete {name}?"),
                            "It isn't in Git, so it can't be brought back.".into(),
                            vec![("delete", "Delete", Verb::Red)],
                        )
                    } else {
                        (
                            format!("Throw away the changes to {name}?"),
                            "Staged changes stay. This can't be undone.".into(),
                            vec![("discard", "Throw away", Verb::Red)],
                        )
                    }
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
