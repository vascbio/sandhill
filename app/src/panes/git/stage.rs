//! The Git pane's staging area: the changed files and the commit box
//! (`app/src/git/pane/stage.rs`).

use nsh_core::prelude::*;
use sandhill_proto::{GitAction, GitFile, GitSide, GitStatus};

use super::logic::{
    BIG_FILE, MarkKind, file_mark, line_counts, split_path, staged_files, unstaged_files,
};
use super::{
    GitAsk, GitMenu, act, busy_soft, card_button, commit, field, small_button,
    stage as stage_files, tip_lines, tool_button, unstage,
};
use crate::icons::{file_icon, folder_icon, picture};
use crate::look::{self, palette};
use crate::welcome::widgets::{Kind, enabled};
use crate::workbench::Workbench;

/// The staging area under the history.
pub(super) fn stage(wb: &Workbench) -> View {
    let p = palette();
    let status = wb.git.status;
    let files_wb = wb.clone();
    let state_wb = wb.clone();
    view()
        .flex_1()
        .min_h(px(140.0))
        .child(dynamic(move || {
            let status = status.get()?;
            merge_banner(&state_wb, &status)
        }))
        .child(
            scroll().flex_1().child(
                view()
                    .pt(px(look::GAP_4))
                    .pb(px(look::PANE_PAD_Y))
                    .test_id("git-files")
                    .child(dynamic(move || {
                        let Some(status) = status.get() else {
                            return view();
                        };
                        let staged: Vec<GitFile> =
                            staged_files(&status).into_iter().cloned().collect();
                        let unstaged: Vec<GitFile> =
                            unstaged_files(&status).into_iter().cloned().collect();
                        let resolving =
                            matches!(status.state.as_deref(), Some("merging") | Some("rebasing"));
                        let mut list = view();
                        if !staged.is_empty() {
                            list = list
                                .child(file_group(&files_wb, "Staged", p.ok, &staged, true, false));
                        }
                        if !unstaged.is_empty() {
                            list = list.child(file_group(
                                &files_wb, "Unstaged", p.busy, &unstaged, false, resolving,
                            ));
                        }
                        if status.more {
                            list = list.child(
                                text("Only the first 2,000 changed files show.")
                                    .px(px(look::PANE_PAD_X))
                                    .py(px(look::GAP_4))
                                    .text_color(p.muted),
                            );
                        }
                        if staged.is_empty() && unstaged.is_empty() {
                            list = list.child(
                                text("No changes since the last commit.")
                                    .px(px(look::PANE_PAD_X))
                                    .py(px(look::PANE_PAD_Y))
                                    .text_color(p.muted),
                            );
                        }
                        list
                    })),
            ),
        )
        .child(needs_user(wb))
        .child(commit_box(wb))
}

/// A merge, rebase, cherry-pick or revert under way, with Continue and Stop.
fn merge_banner(wb: &Workbench, status: &GitStatus) -> Option<View> {
    let state = status.state.clone()?;
    let merging = state == "merging";
    let word = match state.as_str() {
        "merging" => "Merging",
        "rebasing" => "Rebasing",
        "cherry-picking" => "Cherry-picking",
        _ => "Reverting",
    };
    let conflicts = unstaged_files(status).iter().any(|f| f.conflict);
    let busy = wb.git.busy.get_untracked().is_some();
    let (go, stop) = (wb.clone(), wb.clone());
    let mut banner = view()
        .flex_row()
        .items_center()
        .flex_none()
        .gap(px(look::GAP_8))
        .mx(px(look::GAP_4))
        .mt(px(look::PANE_PAD_Y))
        .px(px(look::GAP_8))
        .py(px(look::PANE_PAD_Y))
        .rounded(px(look::RADIUS))
        .bg(busy_soft())
        .child(
            text(format!(
                "{word}: fix each ! file in the editor and stage it, or pick Mine or Theirs; then {}.",
                if merging { "commit" } else { "Continue" }
            ))
            .flex_1()
            .min_w(px(0.0))
            .text_size(move || px(look::small())),
        );
    if !merging {
        banner = banner.child(
            enabled(
                small_button("Continue", Kind::Primary).test_id("git-continue"),
                !(busy || conflicts),
            )
            .on_press(move || {
                act(
                    &go,
                    GitAction::Continue,
                    "continue",
                    "Could not go on",
                    None,
                )
            }),
        );
    }
    Some(
        banner.child(
            enabled(
                small_button("Stop", Kind::Plain).test_id("git-abort"),
                !busy,
            )
            .on_press(move || act(&stop, GitAction::Abort, "abort", "Could not stop it", None)),
        ),
    )
}

/// "Commits need your name and email", with the two fields and Save.
fn needs_user(wb: &Workbench) -> AnyElement {
    let p = palette();
    let git = wb.git.clone();
    let save = wb.clone();
    when(
        move || git.needs_user(),
        move || {
            let save = save.clone();
            let (name, email) = (save.git.user_name, save.git.user_email);
            view()
                .flex_none()
                .gap(px(look::GAP_4))
                .px(px(look::PANE_PAD_X))
                .py(px(look::PANE_PAD_Y))
                .border_t(px(0.5))
                .border_t_color(p.glass_edge)
                .child(
                    text("Commits need your name and email:")
                        .text_size(move || px(look::small()))
                        .text_color(p.muted),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(look::GAP_8))
                        .child(field(name, "Name").test_id("git-user-name"))
                        .child(field(email, "Email").test_id("git-user-email"))
                        .child(
                            card_button("Save", Kind::Primary)
                                .test_id("git-user-save")
                                .on_press(move || {
                                    let name = name.get_untracked().trim().to_string();
                                    let email = email.get_untracked().trim().to_string();
                                    if name.is_empty() || !email.contains('@') {
                                        return;
                                    }
                                    act(
                                        &save,
                                        GitAction::SetUser { name, email },
                                        "set_user",
                                        "Could not save your name and email",
                                        None,
                                    )
                                }),
                        ),
                )
        },
    )
    .into_element()
}

/// The summary and description boxes, Write it, Amend, and Commit with its
/// menu.
fn commit_box(wb: &Workbench) -> View {
    let p = palette();
    let git = wb.git.clone();
    let anchors = git.anchors;
    let (to_body, from_body) = (wb.clone(), wb.clone());
    let buttons_wb = wb.clone();
    view()
        .flex_none()
        .gap(px(look::GAP_8))
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
        .border_t(px(0.5))
        .border_t_color(p.glass_edge)
        .child(
            view().flex_row().child(
                field(git.summary, "Summary")
                    .element_ref(&anchors.summary)
                    .test_id("git-summary")
                    .on_submit(move |_: &str| {
                        let _ = &to_body;
                        anchors.body.focus();
                    }),
            ),
        )
        .child(
            view().flex_row().child(
                field(git.body, "Why this change…")
                    .element_ref(&anchors.body)
                    .test_id("git-body")
                    .on_submit(move |_: &str| commit(&from_body, None)),
            ),
        )
        .child(dynamic(move || {
            let wb = buttons_wb.clone();
            let git = wb.git.clone();
            let status = git.status.get().unwrap_or_default();
            let staged = !staged_files(&status).is_empty();
            let busy = git.busy.get().is_some();
            let amend = git.amend.get();
            let writing = git.writing.get();
            let typed = git.summary.with(|s| !s.trim().is_empty());
            let can_commit = amend || staged || status.state.as_deref() == Some("merging");
            let committing = git.busy.get() == Some("commit");
            let needs = git.needs_user();
            let (w1, w2, w3, w4) = (wb.clone(), wb.clone(), wb.clone(), wb.clone());
            let mut amend_button = small_button("Amend", Kind::Plain)
                .test_id("git-amend")
                .tooltip(look::tip(
                    "Change the last commit instead of making a new one",
                ));
            if amend {
                amend_button = amend_button
                    .bg(p.accent_a(0.15))
                    .border_color(p.accent);
            }
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(
                    enabled(
                        small_button(if writing { "Writing…" } else { "Write it" }, Kind::Plain)
                            .test_id("git-write")
                            .tooltip(look::tip(if staged {
                                "Ask an agent (Claude Code, or Codex) to write the message from the staged changes"
                            } else {
                                "Stage changes first"
                            })),
                        !writing && staged,
                    )
                    .on_press(move || super::write_message(&w1)),
                )
                .child(
                    enabled(amend_button, status.head.is_some())
                        .on_press(move || super::toggle_amend(&w2)),
                )
                .child(view().flex_1())
                .child(
                    enabled(
                        small_button(
                            match (committing, amend) {
                                (true, _) => "Committing…",
                                (false, true) => "Amend",
                                (false, false) => "Commit",
                            },
                            Kind::Primary,
                        )
                        .test_id("git-commit"),
                        typed && can_commit && !busy && !needs,
                    )
                    .on_press(move || commit(&w3, None)),
                )
                .child(
                    tool_button("git-commit-more", "chevron.down", "More ways to commit")
                        .element_ref(&anchors.commit)
                        .on_press(move || super::menu::toggle(&w4, GitMenu::Commit)),
                )
        }))
}

/// The colour of a file's letter.
pub(super) fn mark_color(kind: MarkKind) -> AdaptiveColor {
    let p = palette();
    match kind {
        MarkKind::Added => p.ok,
        MarkKind::Deleted | MarkKind::Conflict => p.err,
        MarkKind::Renamed => p.accent,
        MarkKind::Modified => p.busy,
    }
}

/// A group of files, Staged or Unstaged, with its stage-all button.
fn file_group(
    wb: &Workbench,
    title: &'static str,
    color: AdaptiveColor,
    files: &[GitFile],
    staged: bool,
    resolving: bool,
) -> View {
    let p = palette();
    let all_files: Vec<GitFile> = files.to_vec();
    let all_wb = wb.clone();
    let head = view()
        .flex_row()
        .items_center()
        .px(px(look::PANE_PAD_X))
        .pt(px(look::GAP_6))
        .pb(px(look::GAP_2))
        .gap(px(look::GAP_4))
        .child(look::dot(color))
        .child(
            text(title)
                .text_size(move || px(look::group_heading()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.muted),
        )
        .child(
            text(files.len().to_string())
                .text_size(move || px(look::small()))
                .text_color(p.faint),
        )
        .child(view().flex_1())
        .child(
            tool_button(
                &format!("git-all-{title}"),
                if staged { "close" } else { "add" },
                if staged { "Unstage all" } else { "Stage all" },
            )
            .on_press(move || {
                if all_wb.git.busy.get_untracked().is_some() {
                    return;
                }
                if staged {
                    unstage(&all_wb, Vec::new())
                } else {
                    stage_files(&all_wb, all_files.clone(), true)
                }
            }),
        );
    let mut group = view().child(head);
    for (ix, file) in files.iter().enumerate() {
        group = group.child(file_row(wb, ix, file, staged, resolving));
    }
    group
}

fn file_row(wb: &Workbench, ix: usize, file: &GitFile, staged: bool, resolving: bool) -> View {
    let p = palette();
    let busy = wb.git.busy.get_untracked().is_some();
    let (letter, kind, meaning) = file_mark(file, staged);
    let (name, dir) = split_path(&file.path);
    let lines = if staged {
        file.staged_lines.as_ref()
    } else {
        file.lines.as_ref()
    };
    let big =
        file.size.unwrap_or(0) >= BIG_FILE && (!staged || file.staged.as_deref() == Some("A"));
    let fresh = file.unstaged.as_deref() == Some("?");
    let tag = if staged { "s" } else { "u" };
    let tip = format!("{}\n{meaning}", file.path);
    let picture_name = if file.path.ends_with('/') {
        folder_icon(
            file.path
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or(""),
        )
    } else {
        file_icon(&file.path)
    };
    let (diff_wb, diff_path) = (wb.clone(), file.path.clone());
    let mut row = view()
        .flex_row()
        .items_center()
        .mx(px(look::GAP_4))
        .px(px(look::GAP_8))
        .h(move || px(look::row()))
        .gap(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .overflow_hidden()
        .cursor_pointer()
        .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
        .test_id(&format!("git-file-{tag}-{}", file.path))
        .tooltip(tip_lines(tip))
        .on_press(move || super::diff::open(&diff_wb, diff_path.clone(), staged, None))
        .child(
            text(letter)
                .w(move || px(look::icon_small()))
                .flex_none()
                .text_size(move || px(look::small()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(mark_color(kind)),
        )
        .child(picture(&picture_name, look::icon))
        .child(text(name).flex_none().text_color(p.text).number_of_lines(1))
        .child(
            text(dir)
                .flex_1()
                .min_w(px(0.0))
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .text_size(move || px(look::small()))
                .text_color(p.faint),
        );
    if big {
        row = row.child(
            text(crate::units::file_size(file.size.unwrap_or(0)))
                .tabular_nums()
                .text_size(move || px(look::small()))
                .text_color(p.err),
        );
    }
    row = row.child(
        text(line_counts(lines))
            .flex_none()
            .text_size(move || px(look::small()))
            .text_color(p.faint),
    );
    if !file.path.ends_with('/') && letter != "D" {
        let (open_wb, open_path) = (wb.clone(), file.path.clone());
        row = row.child(
            tool_button(&format!("git-open-{tag}-{ix}"), "files", "Open the file")
                .on_press(move || super::open_repo_file(&open_wb, &open_path)),
        );
    }
    if resolving && file.conflict {
        for (id, label, side) in [
            (format!("git-ours-{ix}"), "Mine", GitSide::Ours),
            (format!("git-theirs-{ix}"), "Theirs", GitSide::Theirs),
        ] {
            let (side_wb, path) = (wb.clone(), file.path.clone());
            row = row.child(
                enabled(small_button(label, Kind::Plain).test_id(&id), !busy).on_press(move || {
                    act(
                        &side_wb,
                        GitAction::Resolve {
                            file: path.clone(),
                            side,
                        },
                        "resolve",
                        format!("Could not settle {path}"),
                        None,
                    )
                }),
            );
        }
    }
    if !staged && !file.conflict {
        let (ask_wb, path) = (wb.clone(), file.path.clone());
        row = row.child(
            tool_button(
                &format!("git-discard-{ix}"),
                "delete",
                if fresh {
                    "Delete"
                } else {
                    "Throw away the changes"
                },
            )
            .on_press(move || {
                ask_wb
                    .git
                    .ask
                    .set(Some(GitAsk::Discard(vec![path.clone()], fresh)))
            }),
        );
    }
    let (toggle_wb, toggle) = (wb.clone(), file.clone());
    row.child(
        tool_button(
            &format!("git-toggle-{tag}-{}", file.path),
            if staged { "close" } else { "add" },
            if staged { "Unstage" } else { "Stage" },
        )
        .on_press(move || {
            if toggle_wb.git.busy.get_untracked().is_some() {
                return;
            }
            if staged {
                unstage(&toggle_wb, vec![toggle.path.clone()])
            } else {
                stage_files(&toggle_wb, vec![toggle.clone()], false)
            }
        }),
    )
}
