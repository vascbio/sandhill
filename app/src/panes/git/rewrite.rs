//! Git's Squash and reorder dialog (`app/src/git/rewrite.rs`, as the
//! Tauri app's `RewriteDialog.tsx` has it): the branch's own commits (those
//! not pushed yet), newest at the top as in the graph, to move up or down
//! or fold into the commit below. A commit others fold into gets their
//! messages under it, to edit. The daemon makes the commits again
//! (`GitAction::Rewrite`, an interactive rebase).

use std::collections::{HashMap, HashSet};

use nsh_core::prelude::*;
use sandhill_proto::{Call, GitAction, GitOwnCommits, GitRewrite};

use super::{act, card_button, tool_button};
use crate::icons::icon;
use crate::look::{self, palette};
use crate::welcome::widgets::{Kind, enabled};
use crate::workbench::Workbench;

/// The dialog's state.
#[derive(Clone, Debug, PartialEq)]
pub struct Rewrite {
    own: GitOwnCommits,
    /// Newest first, as shown.
    order: Vec<String>,
    squashed: HashSet<String>,
    /// The message boxes of commits others fold into, by commit: the text
    /// in the box, and the text last put in it, so one not typed in
    /// follows the folding.
    messages: HashMap<String, (String, String)>,
}

/// Each commit kept, oldest first, with those folded into it: a commit
/// marked squashed folds into the one below it, except the bottom one.
pub(crate) fn groups(order: &[String], squashed: &HashSet<String>) -> Vec<(String, Vec<String>)> {
    let mut list: Vec<(String, Vec<String>)> = Vec::new();
    for (i, sha) in order.iter().rev().enumerate() {
        let at = order.len() - 1 - i;
        let folds = squashed.contains(sha) && at + 1 < order.len();
        match list.last_mut() {
            Some((_, folded)) if folds => folded.push(sha.clone()),
            _ => list.push((sha.clone(), Vec::new())),
        }
    }
    list
}

/// What the daemon is asked for: the commits in their new order, oldest
/// first, each folded into the one before or with its new message.
pub(crate) fn plan(
    groups: &[(String, Vec<String>)],
    message: impl Fn(&str) -> String,
) -> Vec<GitRewrite> {
    groups
        .iter()
        .flat_map(|(sha, folded)| {
            let head = GitRewrite {
                sha: sha.clone(),
                squash: false,
                message: (!folded.is_empty()).then(|| message(sha)),
            };
            std::iter::once(head).chain(folded.iter().map(|sha| GitRewrite {
                sha: sha.clone(),
                squash: true,
                message: None,
            }))
        })
        .collect()
}

/// The button's words: "Reorder", or what squashing leaves.
pub(crate) fn action_label(kept: usize, all: usize) -> String {
    if kept == all {
        "Reorder".into()
    } else {
        format!(
            "Squash into {kept} {}",
            if kept == 1 { "commit" } else { "commits" }
        )
    }
}

impl Rewrite {
    fn message_of(&self, sha: &str) -> &str {
        self.own
            .commits
            .iter()
            .find(|c| c.sha == sha)
            .map(|c| c.message.as_str())
            .unwrap_or_default()
    }

    /// The messages of a commit and those folded into it, one after another.
    fn joined(&self, sha: &str, folded: &[String]) -> String {
        std::iter::once(sha)
            .chain(folded.iter().map(String::as_str))
            .map(|s| self.message_of(s).trim())
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    fn changed(&self) -> bool {
        let start: Vec<&String> = self.own.commits.iter().rev().map(|c| &c.sha).collect();
        self.order.iter().zip(&start).any(|(a, b)| a != *b)
            || groups(&self.order, &self.squashed)
                .iter()
                .any(|(_, f)| !f.is_empty())
    }

    /// Puts message boxes under the commits others fold into, filled with
    /// the messages joined, unless one was typed in.
    fn refresh_messages(&mut self) {
        let groups = groups(&self.order, &self.squashed);
        for (sha, folded) in &groups {
            if folded.is_empty() {
                continue;
            }
            let joined = self.joined(sha, folded);
            match self.messages.get_mut(sha) {
                Some((text, put)) => {
                    if text == put && *put != joined {
                        *text = joined.clone();
                        *put = joined;
                    }
                }
                None => {
                    self.messages.insert(sha.clone(), (joined.clone(), joined));
                }
            }
        }
    }

    fn move_commit(&mut self, sha: &str, to: usize) {
        self.order.retain(|s| s != sha);
        let to = to.min(self.order.len());
        self.order.insert(to, sha.to_string());
        self.refresh_messages();
    }

    fn toggle_squash(&mut self, sha: &str) {
        if !self.squashed.remove(sha) {
            self.squashed.insert(sha.to_string());
        }
        self.refresh_messages();
    }

    /// Whether the button can go: something changed, and every commit
    /// others fold into has a message.
    fn ready(&self) -> bool {
        let empty = groups(&self.order, &self.squashed)
            .iter()
            .any(|(sha, folded)| {
                !folded.is_empty()
                    && self
                        .messages
                        .get(sha)
                        .is_none_or(|(t, _)| t.trim().is_empty())
            });
        self.changed() && !empty
    }
}

/// Squash on or off for row `i` (from 0, newest first), for the check aid.
pub(super) fn toggle_row(wb: &Workbench, i: usize) {
    wb.git.rewrite.update(|r| {
        if let Some(r) = r
            && let Some(sha) = r.order.get(i).cloned()
        {
            r.toggle_squash(&sha);
        }
    });
}

/// Opens Squash and reorder with the branch's own commits, if there are
/// two to change.
pub(super) fn open(wb: &Workbench) {
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let found = daemon.call::<GitOwnCommits>(Call::GitOwnCommits { path: project });
    let git = wb.git.clone();
    wb.task(async move {
        match found.await {
            Err(err) => git.set_note(format!("Could not read the commits: {err:#}"), true),
            Ok(found) if found.commits.len() < 2 => {
                let note = found.note.clone().unwrap_or_default();
                let said = if found.commits.is_empty() {
                    if note.is_empty() {
                        "There are no commits to change.".to_string()
                    } else {
                        note
                    }
                } else {
                    format!("Only the last commit isn't pushed yet. {note}")
                        .trim()
                        .to_string()
                };
                git.set_note(said, false);
            }
            Ok(found) => {
                let order = found.commits.iter().rev().map(|c| c.sha.clone()).collect();
                git.rewrite.set(Some(Rewrite {
                    own: found,
                    order,
                    squashed: HashSet::new(),
                    messages: HashMap::new(),
                }));
            }
        }
    });
}

fn finish(wb: &Workbench) {
    let Some(rw) = wb.git.rewrite.get_untracked() else {
        return;
    };
    wb.git.rewrite.set(None);
    let groups = groups(&rw.order, &rw.squashed);
    let commits = plan(&groups, |sha| {
        rw.messages
            .get(sha)
            .map(|(text, _)| text.clone())
            .unwrap_or_default()
    });
    let left = groups.len();
    let all = commits.len();
    act(
        wb,
        GitAction::Rewrite {
            base: rw.own.base.clone(),
            commits,
        },
        "rewrite",
        "Could not change the commits",
        Some(Box::new(move |output: &str| {
            let lower = output.to_lowercase();
            if lower.contains("conflict") || lower.contains("could not apply") {
                None
            } else if left < all {
                Some(format!(
                    "Squashed into {left} {}",
                    if left == 1 { "commit" } else { "commits" }
                ))
            } else {
                Some("Reordered the commits".into())
            }
        })),
    );
}

/// The dialog over the window, when open.
pub(super) fn dialog(wb: &Workbench) -> AnyElement {
    let wb = wb.clone();
    let open = wb.git.rewrite;
    dynamic(move || {
        // Drawn again when the list's shape changes, not as a message is
        // typed.
        let shape = open.with(|r| {
            r.as_ref()
                .map(|r| (r.order.clone(), r.squashed.clone(), r.own.clone()))
        })?;
        Some(card(&wb, shape))
    })
    .into_element()
}

type Shape = (Vec<String>, HashSet<String>, GitOwnCommits);

/// Move down: the icons have no down arrow, so the up arrow turned over,
/// as today's `look::icon` does.
fn down_button(i: usize) -> View {
    let p = palette();
    view()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_none()
        .w(px(22.0))
        .h(move || px(look::control_row()))
        .rounded(px(look::CONTROL_RADIUS))
        .cursor_pointer()
        .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
        .test_id(&format!("rw-down-{i}"))
        .tooltip(look::tip("Move down"))
        .label("Move down".to_string())
        .child(icon("arrow.up", look::icon, p.muted).rotate(deg(180.0)))
}

fn card(wb: &Workbench, (order, squashed, own): Shape) -> AnyElement {
    let p = palette();
    let state = wb.git.rewrite;
    let groups = groups(&order, &squashed);
    let count = order.len();
    let subject = |sha: &str| {
        own.commits
            .iter()
            .find(|c| c.sha == sha)
            .map(|c| c.message.lines().next().unwrap_or("").to_string())
            .unwrap_or_default()
    };
    let edit = move |f: Box<dyn Fn(&mut Rewrite)>| {
        move || {
            state.update(|r| {
                if let Some(r) = r {
                    f(r)
                }
            })
        }
    };
    let mut list = view()
        .p(px(look::GAP_4))
        .border_1()
        .border_color(p.line)
        .rounded(px(look::CONTROL_RADIUS))
        .bg(p.chunk);
    for (i, sha) in order.iter().enumerate() {
        let folds = squashed.contains(sha) && i + 1 < count;
        let folded_into = groups.iter().any(|(g, f)| g == sha && !f.is_empty());
        let (up, down, flip) = (sha.clone(), sha.clone(), sha.clone());
        let mut row = view().px(px(look::GAP_4)).rounded(px(look::CONTROL_RADIUS));
        if folds {
            row = row.pl(px(22.0));
        }
        let first = i == 0;
        let last = i + 1 == count;
        let mut squash = view()
            .flex_row()
            .items_center()
            .flex_none()
            .h(move || px(look::control_row()))
            .gap(px(look::GAP_4))
            .px(px(look::GAP_4))
            .rounded(px(look::CONTROL_RADIUS))
            .test_id(&format!("rw-squash-{i}"))
            .child(
                view()
                    .size(move || px(look::icon()))
                    .items_center()
                    .justify_center()
                    .rounded(px(look::CONTROL_RADIUS))
                    .border_1()
                    .border_color(if folds { p.accent } else { p.line })
                    .bg(if folds { p.accent } else { super::clear() })
                    .child(folds.then(|| icon("check", look::icon_small, look::primary_text()))),
            )
            .child(text("Squash").text_color(p.muted));
        if last {
            squash = squash.opacity(0.35);
        } else {
            squash = squash
                .cursor_pointer()
                .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
                .on_press(edit(Box::new(move |r| r.toggle_squash(&flip))));
        }
        row = row.child(
            view()
                .flex_row()
                .items_center()
                .h(move || px(look::row()))
                .gap(px(look::GAP_8))
                .child(text("⋮⋮").flex_none().text_color(p.faint))
                .child(
                    text(subject(sha))
                        .flex_1()
                        .min_w(px(0.0))
                        .number_of_lines(1)
                        .text_color(if folds { p.muted } else { p.text }),
                )
                .child(
                    text(sha.chars().take(7).collect::<String>())
                        .flex_none()
                        .font_family(look::mono_family)
                        .text_size(move || px(look::small()))
                        .text_color(p.faint),
                )
                .child(
                    enabled(
                        tool_button(&format!("rw-up-{i}"), "arrow.up", "Move up"),
                        !first,
                    )
                    .on_press(edit(Box::new(move |r| {
                        if i > 0 {
                            r.move_commit(&up, i - 1)
                        }
                    }))),
                )
                .child(
                    enabled(down_button(i), !last).on_press(edit(Box::new(move |r| {
                        if i + 1 < count {
                            r.move_commit(&down, i + 1)
                        }
                    }))),
                )
                .child(squash),
        );
        if folded_into {
            let key = sha.clone();
            let shown = sha.clone();
            row = row.child(
                view().pt(px(look::GAP_4)).pb(px(look::GAP_6)).child(
                    nsh_core::element::input()
                        .multiline(true)
                        .value(move || {
                            state.with(|r| {
                                r.as_ref()
                                    .and_then(|r| r.messages.get(&shown))
                                    .map(|(t, _)| t.clone())
                                    .unwrap_or_default()
                            })
                        })
                        .on_change(move |t: &str| {
                            let t = t.to_string();
                            state.update(|r| {
                                if let Some((text, _)) =
                                    r.as_mut().and_then(|r| r.messages.get_mut(&key))
                                {
                                    *text = t;
                                }
                            })
                        })
                        .min_h(move || px(3.0 * look::line_height(look::small())))
                        .max_h(move || px(10.0 * look::line_height(look::small())))
                        .px(px(look::GAP_8))
                        .py(px(look::GAP_4))
                        .rounded(px(look::CONTROL_RADIUS))
                        .border_1()
                        .border_color(p.line)
                        .bg(p.bg)
                        .font_family(look::mono_family)
                        .text_size(move || px(look::small()))
                        .test_id(&format!("rw-message-{i}")),
                ),
            );
        }
        list = list.child(row);
    }
    let note = own
        .note
        .as_ref()
        .map(|n| format!(" {n}"))
        .unwrap_or_default();
    let can = computed(move || state.with(|r| r.as_ref().is_some_and(Rewrite::ready)));
    let go_wb = wb.clone();
    let label = action_label(groups.len(), count);
    let card = view()
        .child(
            text("Squash and reorder commits")
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(move || px(look::body())),
        )
        .child(text(format!(
            "Your commits that aren't pushed yet, newest at the top. Move one up or down, or squash it into the commit below. Changes not committed are put aside and brought back.{note}"
        ))
        .text_color(p.muted))
        .child(scroll().max_h(px(380.0)).child(list))
        .child(
            view()
                .flex_row()
                .justify_end()
                .gap(px(look::GAP_8))
                .child(
                    card_button("Cancel", Kind::Plain)
                        .test_id("rewrite-cancel")
                        .on_press(move || state.set(None)),
                )
                .child(dynamic(move || {
                    let w = go_wb.clone();
                    enabled(
                        card_button(&label, Kind::Primary).test_id("rewrite-go"),
                        can.get(),
                    )
                    .on_press(move || finish(&w))
                })),
        );
    crate::welcome::widgets::dialog_of_width(card, 580.0, move || state.set(None))
}

#[cfg(test)]
mod tests {
    use super::{action_label, groups, plan};
    use std::collections::HashSet;

    fn s(list: &[&str]) -> Vec<String> {
        list.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn squashes_into_the_commit_below() {
        // Newest first: d on top, a at the bottom.
        let order = s(&["d", "c", "b", "a"]);
        let squashed: HashSet<String> = s(&["c", "b", "a"]).into_iter().collect();
        // a is at the bottom and can't fold; b and c fold into a.
        let g = groups(&order, &squashed);
        assert_eq!(
            g,
            vec![
                ("a".to_string(), s(&["b", "c"])),
                ("d".to_string(), Vec::new())
            ]
        );
        let commits = plan(&g, |sha| format!("msg {sha}"));
        let shown: Vec<(String, bool, Option<String>)> = commits
            .into_iter()
            .map(|c| (c.sha, c.squash, c.message))
            .collect();
        assert_eq!(
            shown,
            vec![
                ("a".into(), false, Some("msg a".into())),
                ("b".into(), true, None),
                ("c".into(), true, None),
                ("d".into(), false, None),
            ]
        );
        assert_eq!(action_label(2, 4), "Squash into 2 commits");
        assert_eq!(action_label(1, 2), "Squash into 1 commit");
        assert_eq!(action_label(3, 3), "Reorder");
    }
}
