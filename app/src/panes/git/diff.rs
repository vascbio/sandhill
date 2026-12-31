//! A file's diff in the editor area (`app/src/git/diff.rs`, as the Tauri
//! app's `DiffView.tsx` has it): old and new line numbers, removed lines
//! red and added ones green. A working tree diff is read again while it
//! shows, so it follows edits (but for one that asks before throwing lines
//! away, until it is answered), and can be staged or unstaged from its bar:
//! the whole file, a hunk from its header, or the lines picked by their
//! numbers (click, Shift-click), as `git add -p` would.
//!
//! It takes the open document's place in the middle column, with a tab of
//! its own beside the document's in the project's capsule.

use std::collections::BTreeSet;

use nsh_core::prelude::*;
use sandhill_proto::{Call, GitAction, GitDiff};

use super::logic::{DiffKind, DiffLine, chosen_now, diff_lines, hunk_label, hunk_now, split_path};
use super::{act, act_then, small_button};
use crate::icons::{file_icon, icon, picture};
use crate::layout::Panel;
use crate::look::{self, palette};
use crate::welcome::widgets::{Kind, Size, red_button};
use crate::workbench::Workbench;

/// Lines drawn before "Show all".
const SHOWN_LINES: usize = 4000;

#[derive(Clone, Debug, PartialEq)]
pub struct DiffTab {
    pub repo: String,
    pub file: String,
    pub staged: bool,
    pub sha: Option<String>,
    diff: Option<GitDiff>,
    lines: Vec<DiffLine>,
    error: Option<String>,
    /// Changed lines picked, by their places in the diff's text.
    picked: BTreeSet<usize>,
    anchor: Option<usize>,
    all: bool,
    /// The lines asked about before they are thrown away: a hunk's, in its
    /// own row, or those picked, in the bar. A yes for any others asks.
    asked: Option<Vec<usize>>,
    /// The file changed before the yes, so nothing was thrown away. Says so
    /// until something else is pressed.
    changed: bool,
    /// What that yes was about, to ask again in the diff read next.
    refused: Option<Refused>,
    generation: u64,
    /// An agent's changes under review, not git's: shown as given.
    review: Option<Review>,
}

/// Lines that weren't thrown away, as the file had changed.
#[derive(Clone, Debug, PartialEq)]
struct Refused {
    /// The diff they were asked about in.
    was: Vec<DiffLine>,
    lines: Vec<usize>,
    /// Whether they had been chosen by their numbers, not as a whole change.
    chosen: bool,
}

/// An agent's changes in a turn, shown one file after another (Juanjose,
/// 2026-11-26; `docs/design/look-refresh-plan.md`, idea A's Review).
#[derive(Clone, Debug, PartialEq)]
pub struct Review {
    /// "Codex".
    pub agent: String,
    /// Each file (from the project) and its changes as unified hunks.
    pub files: Vec<(String, String)>,
    pub at: usize,
}

impl DiffTab {
    pub fn title(&self) -> String {
        let name = split_path(&self.file).0;
        if let Some(review) = &self.review {
            return format!("{name} ({})", review.agent);
        }
        match (&self.sha, self.staged) {
            (Some(sha), _) => format!("{name} @ {}", &sha[..7.min(sha.len())]),
            (None, true) => format!("{name} (staged)"),
            (None, false) => format!("{name} (changes)"),
        }
    }

    fn pickable(&self) -> bool {
        self.sha.is_none() && self.diff.as_ref().is_some_and(|d| d.lines)
    }

    /// Whether throwing away `lines` was asked, about them and no others
    /// (Juanjose, 2026-12-26).
    fn asks_about(&self, lines: &[usize]) -> bool {
        self.asked.as_deref() == Some(lines)
    }

    /// The question goes: another one is asked, or what it was about isn't
    /// chosen any more.
    fn forget_asked(&mut self) {
        self.asked = None;
        self.changed = false;
        self.refused = None;
    }

    /// Asks again about what wasn't thrown away, as it is in the diff just
    /// read (Juanjose, 2026-12-26).
    fn ask_again(&mut self, refused: Refused) {
        self.changed = true;
        self.asked = None;
        if !self.pickable() {
            return;
        }
        let Refused { was, lines, chosen } = refused;
        if chosen {
            let now = chosen_now(&was, &lines, &self.lines);
            self.picked = now.iter().flatten().copied().collect();
            self.asked = now;
        } else if let Some(at) = hunk_now(&was, &lines, &self.lines) {
            self.asked = Some(self.hunk_lines(at));
        }
    }

    /// The changed lines of the hunk whose header is at `at`.
    fn hunk_lines(&self, at: usize) -> Vec<usize> {
        let start = self.lines.iter().position(|l| l.at == at).unwrap_or(0);
        self.lines[start + 1..]
            .iter()
            .take_while(|l| l.kind != DiffKind::Hunk)
            .filter(|l| changed(l))
            .map(|l| l.at)
            .collect()
    }
}

fn changed(line: &DiffLine) -> bool {
    matches!(line.kind, DiffKind::Add | DiffKind::Del)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LinesOp {
    Stage,
    Unstage,
    Discard,
}

/// Opens a file's diff in the editor area, in place of the one open.
pub fn open(wb: &Workbench, file: String, staged: bool, sha: Option<String>) {
    let git = &wb.git;
    let repo = git.repo();
    let same = git.diff.with_untracked(|d| {
        d.as_ref()
            .is_some_and(|d| d.file == file && d.staged == staged && d.sha == sha && d.repo == repo)
    });
    if !same {
        git.diff.set(Some(DiffTab {
            repo,
            file,
            staged,
            sha,
            diff: None,
            lines: Vec::new(),
            error: None,
            picked: BTreeSet::new(),
            anchor: None,
            all: false,
            asked: None,
            changed: false,
            refused: None,
            generation: 0,
            review: None,
        }));
    }
    git.diff_shown.set(true);
    wb.layout.reveal(Panel::Editor);
    read(wb);
}

/// Opens an agent's changes in the editor area, file `at` of `files` (each
/// from the project, with its unified hunks); the bar goes on to the next.
pub fn open_review(wb: &Workbench, agent: String, files: Vec<(String, String)>, at: usize) {
    let Some((file, text)) = files.get(at).cloned() else {
        return;
    };
    let lines = diff_lines(&text);
    wb.git.diff.set(Some(DiffTab {
        repo: String::new(),
        file: file.clone(),
        staged: false,
        sha: None,
        diff: Some(GitDiff {
            file,
            text,
            truncated: false,
            binary: false,
            lines: false,
        }),
        lines,
        error: None,
        picked: BTreeSet::new(),
        anchor: None,
        all: false,
        asked: None,
        changed: false,
        refused: None,
        generation: 0,
        review: Some(Review { agent, files, at }),
    }));
    wb.git.diff_shown.set(true);
    wb.layout.reveal_middle();
    wb.layout.reveal(Panel::Editor);
}

pub fn close(wb: &Workbench) {
    batch(|| {
        wb.git.diff.set(None);
        wb.git.diff_shown.set(false);
    });
}

/// Whether a working tree diff shows, which is read again now and then.
pub(super) fn wants_reading(wb: &Workbench) -> bool {
    wb.git.diff_shown.get_untracked()
        && wb.git.diff.with_untracked(|d| {
            d.as_ref()
                .is_some_and(|d| d.sha.is_none() && d.review.is_none())
        })
}

pub(super) fn read(wb: &Workbench) {
    let Some(daemon) = wb.daemon() else {
        return;
    };
    let diff = wb.git.diff;
    let Some(tab) = diff.get_untracked() else {
        return;
    };
    // A commit's diff never changes; an agent's is given.
    if (tab.sha.is_some() && tab.diff.is_some()) || tab.review.is_some() {
        return;
    }
    let mine = tab.generation + 1;
    diff.update(|d| {
        if let Some(d) = d {
            d.generation = mine;
        }
    });
    let read = daemon.call::<GitDiff>(Call::GitDiff {
        path: tab.repo.clone(),
        file: tab.file.clone(),
        staged: tab.staged,
        sha: tab.sha.clone(),
    });
    wb.task(async move {
        let read = read.await;
        let Some(tab) = diff.get_untracked().filter(|t| t.generation == mine) else {
            return;
        };
        match read {
            // What is asked about stays as it was asked until it is answered:
            // the yes finds out that the file has changed.
            Ok(_) if tab.asked.is_some() => {}
            Ok(next) => {
                let new = tab.diff.as_ref() != Some(&next);
                if new || tab.error.is_some() || tab.refused.is_some() {
                    diff.update(|d| {
                        if let Some(d) = d {
                            if new {
                                // Picks name places in the old text.
                                d.picked.clear();
                                d.lines = diff_lines(&next.text);
                                d.diff = Some(next);
                            }
                            d.error = None;
                            if let Some(refused) = d.refused.take() {
                                d.ask_again(refused);
                            }
                        }
                    });
                }
            }
            Err(err) => diff.update(|d| {
                if let Some(d) = d {
                    d.error = Some(format!("{err:#}"));
                }
            }),
        }
    });
}

fn toggle_file(wb: &Workbench) {
    let Some(tab) = wb.git.diff.get_untracked() else {
        return;
    };
    let files = vec![tab.file.clone()];
    wb.git
        .diff
        .update(|d| d.iter_mut().for_each(DiffTab::forget_asked));
    let staged = tab.staged;
    let action = if staged {
        GitAction::Unstage { files }
    } else {
        GitAction::Stage { files }
    };
    let failed = format!(
        "Could not {} {}",
        if staged { "unstage" } else { "stage" },
        tab.file
    );
    act(
        wb,
        action,
        if staged { "unstage" } else { "stage" },
        failed,
        None,
    );
}

fn apply_lines(wb: &Workbench, op: LinesOp, ats: Vec<usize>) {
    let diff = wb.git.diff;
    let Some(tab) = diff.get_untracked() else {
        return;
    };
    let Some(text) = tab.diff.as_ref().map(|d| d.text.clone()) else {
        return;
    };
    if ats.is_empty() {
        return;
    }
    if op == LinesOp::Discard && !tab.asks_about(&ats) {
        diff.update(|d| {
            if let Some(d) = d {
                d.forget_asked();
                d.asked = Some(ats);
            }
        });
        return;
    }
    diff.update(|d| {
        if let Some(d) = d {
            d.forget_asked();
            d.picked.clear();
        }
    });
    let file = tab.file.clone();
    let mut lines = ats;
    lines.sort_unstable();
    let (action, verb, name) = match op {
        LinesOp::Stage => (
            GitAction::StageLines {
                file: file.clone(),
                diff: text,
                lines,
            },
            "stage",
            "stage_lines",
        ),
        LinesOp::Unstage => (
            GitAction::UnstageLines {
                file: file.clone(),
                diff: text,
                lines,
            },
            "unstage",
            "unstage_lines",
        ),
        LinesOp::Discard => return throw_away(wb, tab, text, lines),
    };
    act(
        wb,
        action,
        name,
        format!("Could not {verb} the lines of {file}"),
        None,
    );
}

/// Throws away the lines of a file's changes that were asked about, or asks
/// again when the file isn't as `diff` has it any more.
fn throw_away(wb: &Workbench, tab: DiffTab, diff: String, lines: Vec<usize>) {
    let action = GitAction::DiscardLines {
        file: tab.file.clone(),
        diff,
        lines: lines.clone(),
    };
    // Read again after every action, the diff then asks.
    act_then(wb, action, "discard_lines", move |wb, done| match done {
        Ok(done) if done.changed => wb.git.diff.update(|d| {
            // Not over a question about something else asked since.
            let same = |d: &&mut DiffTab| {
                (&d.repo, &d.file, d.staged, &d.sha) == (&tab.repo, &tab.file, tab.staged, &tab.sha)
                    && d.asked.is_none()
            };
            if let Some(d) = d.as_mut().filter(same) {
                d.refused = Some(Refused {
                    chosen: tab.picked.iter().eq(&lines),
                    was: tab.lines,
                    lines,
                });
            }
        }),
        Ok(_) => {}
        Err(err) => wb.git.set_note(
            format!("Could not throw away the lines of {}: {err:#}", tab.file),
            true,
        ),
    });
}

/// A click on a changed line's number picks or unpicks it; Shift-click
/// picks the range from the last one clicked.
fn pick(wb: &Workbench, at: usize, shift: bool) {
    wb.git.diff.update(|d| {
        let Some(tab) = d else {
            return;
        };
        tab.forget_asked();
        match (shift, tab.anchor) {
            (true, Some(anchor)) => {
                let (low, high) = if anchor < at {
                    (anchor, at)
                } else {
                    (at, anchor)
                };
                let range: Vec<usize> = tab
                    .lines
                    .iter()
                    .filter(|l| changed(l) && l.at >= low && l.at <= high)
                    .map(|l| l.at)
                    .collect();
                tab.picked.extend(range);
            }
            _ => {
                tab.anchor = Some(at);
                if !tab.picked.remove(&at) {
                    tab.picked.insert(at);
                }
            }
        }
    });
}

/// A button of the diff's bar (`look::bar_button`): an icon and words, a
/// row high, muted until pointed at.
fn bar_button(id: &str, label: &str, icon_name: &str) -> View {
    let p = palette();
    view()
        .flex_row()
        .items_center()
        .flex_none()
        .h(move || px(look::control_row()))
        .px(px(look::GAP_6))
        .gap(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
        .test_id(id)
        .label(if label.is_empty() {
            "Clear".to_string()
        } else {
            label.to_string()
        })
        .child(icon(icon_name, look::icon, p.muted))
        .child((!label.is_empty()).then(|| {
            text(label.to_string())
                .text_size(move || px(look::small()))
                .text_color(p.muted)
        }))
}

/// The diff in the middle column, while it shows there.
pub fn view_in_editor(wb: &Workbench) -> View {
    let wb = wb.clone();
    let shown = wb.git.diff_shown;
    let diff = wb.git.diff;
    look::pane()
        .flex_1()
        .min_h(move || px(look::strip()))
        .style_when(move || !shown.get(), |s| s.hidden())
        .child(dynamic(move || {
            if !shown.get() {
                return view();
            }
            diff.with(|d| d.as_ref().map(|t| contents(&wb, t)))
                .unwrap_or_else(view)
        }))
}

fn contents(wb: &Workbench, tab: &DiffTab) -> View {
    let p = palette();
    let pickable = tab.pickable();
    let picked = tab.picked.len();
    let (added, removed) = tab.lines.iter().fold((0, 0), |(a, r), l| match l.kind {
        DiffKind::Add => (a + 1, r),
        DiffKind::Del => (a, r + 1),
        _ => (a, r),
    });
    let where_ = match (&tab.review, &tab.sha, tab.staged) {
        (Some(review), _, _) => format!("changed by {}", review.agent),
        (None, Some(sha), _) => format!("in commit {}", &sha[..7.min(sha.len())]),
        (None, None, true) => "staged".into(),
        (None, None, false) => "not staged".into(),
    };
    let words = format!("{picked} line{}", if picked == 1 { "" } else { "s" });
    let staged = tab.staged;
    let mut bar = view()
        .flex_row()
        .items_center()
        .flex_1()
        .min_w(px(0.0))
        .h_full()
        .px(px(look::GAP_8))
        .gap(px(look::GAP_4))
        .overflow_hidden()
        .child(picture(&file_icon(&tab.file), look::icon))
        .child(
            text(tab.file.clone())
                .min_w(px(40.0))
                .flex_shrink(1.0)
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Head)
                .font_family(look::mono_family)
                .text_size(move || px(look::small())),
        )
        .child(
            text(where_)
                .flex_none()
                .text_size(move || px(look::small()))
                .text_color(p.faint),
        );
    if added > 0 {
        bar = bar.child(
            text(format!("+{added}"))
                .tabular_nums()
                .text_size(move || px(look::small()))
                .text_color(p.ok),
        );
    }
    if removed > 0 {
        bar = bar.child(
            text(format!("−{removed}"))
                .tabular_nums()
                .text_size(move || px(look::small()))
                .text_color(p.err),
        );
    }
    // Where it asks again, the question says why, as there is no room here.
    let hint = if tab.changed && tab.asked.is_none() {
        Some(("Nothing thrown away: the file changed", p.text))
    } else if pickable && picked == 0 {
        Some(("Click line numbers to pick lines", p.faint))
    } else {
        None
    };
    if let Some((words, color)) = hint {
        bar = bar.child(
            text(words)
                .min_w(px(0.0))
                .flex_shrink(1.0)
                .number_of_lines(1)
                .text_size(move || px(look::small()))
                .text_color(color),
        );
    }
    bar = bar.child(view().flex_1());
    if pickable && picked > 0 {
        let ats: Vec<usize> = tab.picked.iter().copied().collect();
        if staged {
            let (w, ats) = (wb.clone(), ats.clone());
            bar = bar.child(
                bar_button("diff-unstage-lines", &format!("Unstage {words}"), "close")
                    .on_press(move || apply_lines(&w, LinesOp::Unstage, ats.clone())),
            );
        } else {
            let (w1, stage) = (wb.clone(), ats.clone());
            let (w2, discard) = (wb.clone(), ats.clone());
            let asks = tab.asks_about(&ats);
            let mut throw = bar_button(
                "diff-discard-lines",
                match (asks, tab.changed) {
                    (true, true) => "File changed. Throw away? Click again",
                    (true, false) => "Throw away? Click again",
                    (false, _) => "Throw away",
                },
                "delete",
            );
            let act = move || apply_lines(&w2, LinesOp::Discard, discard.clone());
            // It asks in its own place: a double click only asks.
            throw = if asks {
                throw
                    .text_color(p.err)
                    .on_press(crate::window::not_by_double_click(act))
            } else {
                throw.on_press(act)
            };
            bar = bar
                .child(
                    bar_button("diff-stage-lines", &format!("Stage {words}"), "add")
                        .on_press(move || apply_lines(&w1, LinesOp::Stage, stage.clone())),
                )
                .child(throw);
        }
        let clear = wb.git.diff;
        bar = bar.child(bar_button("diff-clear", "", "close").on_press(move || {
            clear.update(|d| {
                if let Some(d) = d {
                    d.picked.clear();
                    d.forget_asked();
                }
            })
        }));
    }
    if let Some(review) = &tab.review {
        // The next file the agent changed, while there is one.
        if review.at + 1 < review.files.len() {
            let (w, review) = (wb.clone(), review.clone());
            bar = bar.child(
                bar_button(
                    "diff-next-file",
                    &format!("Next file ({} of {})", review.at + 2, review.files.len()),
                    "chevron.right",
                )
                .on_press(move || {
                    open_review(
                        &w,
                        review.agent.clone(),
                        review.files.clone(),
                        review.at + 1,
                    )
                }),
            );
        }
        let (w, file) = (wb.clone(), tab.file.clone());
        bar = bar.child(
            bar_button("diff-open", "Open", "files").on_press(move || w.open_file(file.clone())),
        );
    } else if tab.sha.is_none() {
        let w = wb.clone();
        bar = bar.child(
            bar_button(
                "diff-toggle",
                if staged { "Unstage" } else { "Stage" },
                if staged { "close" } else { "add" },
            )
            .on_press(move || toggle_file(&w)),
        );
    }
    if tab.review.is_none() {
        let (w, file) = (wb.clone(), tab.file.clone());
        bar = bar.child(
            bar_button("diff-open", "Open", "files")
                .on_press(move || super::open_repo_file(&w, &file)),
        );
    }

    let mut body = view().min_w(percentage(1.0)).test_id("diff-body");
    let note = |s: String, color: AdaptiveColor| text(s).px(px(14.0)).py(px(8.0)).text_color(color);
    if let Some(err) = &tab.error {
        body = body.child(note(err.clone(), p.err));
    }
    if tab.diff.as_ref().is_some_and(|d| d.binary) {
        body = body.child(note(
            "A binary file: there are no lines to compare.".into(),
            p.muted,
        ));
    } else if tab.diff.is_some() && tab.lines.is_empty() {
        body = body.child(note(
            if staged {
                "Nothing of this file is staged now.".into()
            } else {
                "No changes left in this file.".into()
            },
            p.muted,
        ));
    }
    let shown = if tab.all {
        tab.lines.len()
    } else {
        SHOWN_LINES.min(tab.lines.len())
    };
    let add_bg = p.ok.opacity(0.12);
    let del_bg = p.err.opacity(0.12);
    let code_h = 19.0;
    for line in &tab.lines[..shown] {
        if line.kind == DiffKind::Hunk {
            let (lines, context) = hunk_label(&line.text);
            let at = line.at;
            let hunk = tab.hunk_lines(at);
            let mut row = view()
                .flex_row()
                .items_center()
                .h(px(24.0))
                .px(px(10.0))
                .gap(px(8.0))
                .bg(look::liquid::washed(p.chunk))
                .child(
                    text(lines)
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(move || px(look::small()))
                        .text_color(p.muted),
                )
                .child(
                    text(context)
                        .font_family(look::mono_family)
                        .text_size(move || px(look::small()))
                        .text_color(p.faint)
                        .number_of_lines(1),
                );
            if pickable {
                if staged {
                    let (w, h) = (wb.clone(), hunk.clone());
                    row = row.child(
                        small_button("Unstage", Kind::Plain)
                            .test_id(&format!("hunk-unstage-{at}"))
                            .on_press(move || apply_lines(&w, LinesOp::Unstage, h.clone())),
                    );
                } else {
                    let (w1, s) = (wb.clone(), hunk.clone());
                    let (w2, d) = (wb.clone(), hunk.clone());
                    if tab.asks_about(&hunk) {
                        // Asked in its row (the shared rules): what will
                        // happen, Cancel, then the red verb; Escape is
                        // Cancel.
                        let cancel = wb.git.diff;
                        look::on_escape(move || {
                            cancel.update(|t| {
                                if let Some(t) = t {
                                    t.forget_asked();
                                }
                            })
                        });
                        row = row
                            .bg(p.ink(look::ROW_HOVER))
                            .child(
                                text(if tab.changed {
                                    "The file changed. Throw away this change as it is now? It can't be undone."
                                } else {
                                    "Throw away this change? It can't be undone."
                                })
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .number_of_lines(1)
                                    .text_size(move || px(look::small())),
                            )
                            .child(
                                small_button("Cancel", Kind::Plain)
                                    .test_id(&format!("hunk-cancel-{at}"))
                                    .on_press(move || {
                                        cancel.update(|t| {
                                            if let Some(t) = t {
                                                t.forget_asked();
                                            }
                                        })
                                    }),
                            )
                            .child(
                                red_button("Throw away", Size::Row, true, move || {
                                    apply_lines(&w2, LinesOp::Discard, d.clone())
                                })
                                .test_id(&format!("hunk-discard-{at}")),
                            );
                    } else {
                        row = row
                            .child(
                                small_button("Stage", Kind::Plain)
                                    .test_id(&format!("hunk-stage-{at}"))
                                    .on_press(move || apply_lines(&w1, LinesOp::Stage, s.clone())),
                            )
                            .child(
                                small_button("Throw away", Kind::Plain)
                                    .test_id(&format!("hunk-discard-{at}"))
                                    .on_press(move || {
                                        apply_lines(&w2, LinesOp::Discard, d.clone())
                                    }),
                            );
                    }
                }
            }
            body = body.child(row);
            continue;
        }
        let at = line.at;
        let can_pick = pickable && changed(line);
        let is_picked = tab.picked.contains(&at);
        let (bg, mark) = match line.kind {
            DiffKind::Add => (Some(add_bg), "+"),
            DiffKind::Del => (Some(del_bg), "−"),
            _ => (None, ""),
        };
        let number = |n: Option<u32>| {
            text(n.map(|n| n.to_string()).unwrap_or_default())
                .w(px(44.0))
                .flex_none()
                .pr(px(6.0))
                .text_right()
                .text_color(p.faint)
        };
        let mut numbers = view()
            .flex_row()
            .flex_none()
            .h_full()
            .child(number(line.old))
            .child(number(line.new));
        if is_picked {
            numbers = numbers.bg(|| look::accent_a(0.28));
        }
        if can_pick {
            let w = wb.clone();
            numbers = numbers
                .test_id(&format!("diff-n-{at}"))
                .hover(move |s| s.bg(|| look::accent_a(0.18)))
                .on_press(move |e: &PressEvent| pick(&w, at, e.modifiers.shift));
        }
        let mut row = view()
            .flex_row()
            .min_h(px(code_h))
            .font_family(look::mono_family)
            .text_size(move || px(look::code()))
            .child(numbers)
            .child(text(mark).w(px(16.0)).flex_none().text_color(p.faint))
            .child(
                text(line.text.replace('\t', "    "))
                    .flex_1()
                    .number_of_lines(1)
                    .text_color(if line.kind == DiffKind::Note {
                        p.faint
                    } else {
                        p.text
                    }),
            );
        if let Some(bg) = bg {
            row = row.bg(bg);
        }
        body = body.child(row);
    }
    if !tab.all && tab.lines.len() > SHOWN_LINES {
        let all = wb.git.diff;
        body = body.child(
            look::link(text(format!("Show all {} lines", tab.lines.len())))
                .px(px(14.0))
                .py(px(6.0))
                // A link (underlined, Q1509): the pointing hand (Q962).
                .cursor_pointer()
                .test_id("diff-all")
                .on_press(move || {
                    all.update(|d| {
                        if let Some(d) = d {
                            d.all = true;
                        }
                    })
                }),
        );
    }
    if tab.diff.as_ref().is_some_and(|d| d.truncated) {
        body = body.child(note("The diff is cut short at 2 MB.".into(), p.muted));
    }
    view()
        .flex_1()
        .min_h(px(0.0))
        .child(
            crate::window::editor_bar_row()
                .on_press(crate::window::fills_on_double_click(
                    wb.layout,
                    crate::layout::Panel::Editor,
                ))
                .child(bar),
        )
        .child(scroll().flex_1().child(scroll().horizontal().child(body)))
}

/// The diff's tab in its project's capsule, after the document's: a Git
/// icon, the file and where its changes are, and its close button.
pub fn tab(wb: &Workbench, picked: bool) -> AnyElement {
    let wb = wb.clone();
    let diff = wb.git.diff;
    let shown = wb.git.diff_shown;
    dynamic(move || {
        let title = diff.with(|d| d.as_ref().map(DiffTab::title))?;
        let p = palette();
        let lead = icon("git", look::icon, p.muted).into_element();
        let on = shown.get();
        let (show, close) = (wb.clone(), wb.clone());
        let t = if picked {
            look::tab_with_icon(&title, on, Some(lead))
                .h(move || px(look::title_tab_h()))
                // A long name is cut short (`title_tabs`).
                .max_w(px(look::TITLE_TAB_MAX))
                .pr(px(3.0))
                .child(
                    view()
                        .size(px(16.0))
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
                        .test_id("diff-close")
                        .on_press(move || close_from(&close))
                        .child(icon("close", look::icon_small, p.muted)),
                )
        } else {
            view().flex_row().items_center().px(px(5.0)).child(lead)
        };
        Some(
            view()
                .flex_row()
                .items_center()
                // Inside another project's capsule, set apart by a divider;
                // the project in front's tabs stand on their own.
                .child((!picked).then(look::capsule_divider))
                .child(
                    t.test_id("diff-tab")
                        .tooltip(look::tip("Git diff"))
                        .on_press(move || self::show(&show)),
                ),
        )
    })
    .into_element()
}

fn close_from(wb: &Workbench) {
    close(wb);
}

/// The diff tab's name while a diff is open (tracked), for the title
/// bar's folded tabs (`title_tabs`).
pub fn tab_title(wb: &Workbench) -> Option<String> {
    wb.git.diff.with(|d| d.as_ref().map(DiffTab::title))
}

/// Brings the diff in front, as its tab does.
pub fn show(wb: &Workbench) {
    wb.git.diff_shown.set(true);
    read(wb);
}
