//! The Git pane, a straight port of today's (`app/src/git/pane.rs` and
//! `app/src/git/pane/`, as the Tauri app's `GitPane.tsx` has it): the
//! project's branch with fetch, pull and push in the strip; the history
//! graph with the working tree on top; for the working tree, staged and
//! unstaged files and a commit box whose message an agent can write; for a
//! commit, its message and files. A file opens its diff in the editor area
//! (`diff.rs`). Git runs on the project's machine, through the daemon.
//!
//! The pure parts (marks, diff lines, the graph, avatars) are `logic.rs`,
//! carried over unchanged from `app/src/git.rs`.

mod asks;
pub mod diff;
pub mod log;
pub mod logic;
mod menu;
pub mod rewrite;
mod stage;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, GitAction, GitCommitInfo, GitDiscardPlan, GitDone, GitFile, GitMessage, GitStatus,
};

use crate::icons::icon;
use crate::layout::{LeftTab, Panel};
use crate::look::{self, hex, palette};
use crate::welcome::widgets::{Kind, Size, button, enabled};
use crate::workbench::Workbench;
use logic::{BIG_FILE, commit_message, split_message, staged_files, unstaged_files};

/// How often the status is read while the pane shows.
const POLL: Duration = Duration::from_secs(3);

pub(crate) fn head_height() -> f32 {
    look::row()
}

/// Turns git's output into the note shown after an action.
pub(crate) type DoneNote = Box<dyn Fn(&str) -> Option<String>>;

/// The pane's menus.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GitMenu {
    Branches,
    Merge,
    Rebase,
    Stash,
    More,
    Commit,
}

/// A question the pane asks before doing something that can't be undone.
#[derive(Clone, Debug, PartialEq)]
pub enum GitAsk {
    /// The files named, what throwing their changes away does, and whether
    /// it is asked again, as they changed after a first question.
    Discard(Vec<String>, GitDiscardPlan, bool),
    Undo(String, bool),
    /// A file too big for GitHub, before staging it: the files to stage
    /// after, and whether it was Stage all.
    Big(GitFile, Vec<String>, bool),
    Merge(String),
    Rebase(String),
    Tag(String),
}

/// A line of text the pane asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum GitPrompt {
    NewBranch,
    NewTag,
    Stash,
    /// Git or ssh wants a password, a token or a passphrase.
    Credential {
        id: u64,
        prompt: String,
        secret: bool,
    },
}

/// What the menus open from.
#[derive(Clone, Copy)]
pub(crate) struct Anchors {
    pub branch: ElementRef,
    pub stash: ElementRef,
    pub more: ElementRef,
    pub commit: ElementRef,
    pub summary: ElementRef,
    pub body: ElementRef,
    pub prompt: ElementRef,
}

struct Inner {
    reading: Cell<bool>,
    /// Counts the questions about throwing changes away: the last one asks.
    asking: Cell<u64>,
    polling: Cell<bool>,
    generation: Cell<u64>,
    /// The merge message put in the commit boxes.
    merge_filled: RefCell<Option<String>>,
    /// The project the state was read for.
    project: RefCell<Option<String>>,
    /// The document open when the pane last looked: another one opening
    /// hides the diff.
    open_file: RefCell<Option<String>>,
}

/// The pane's state, kept in the project's workbench.
#[derive(Clone)]
pub struct Git {
    pub status: Signal<Option<GitStatus>>,
    pub error: Signal<Option<String>>,
    /// What the last action said, and whether it failed.
    pub note: Signal<Option<(String, bool)>>,
    pub busy: Signal<Option<&'static str>>,
    pub writing: Signal<bool>,
    pub summary: Signal<String>,
    pub body: Signal<String>,
    pub amend: Signal<bool>,
    pub menu: Signal<Option<GitMenu>>,
    pub ask: Signal<Option<GitAsk>>,
    pub prompt: Signal<Option<GitPrompt>>,
    pub prompt_text: Signal<String>,
    pub user_name: Signal<String>,
    pub user_email: Signal<String>,
    /// The Squash and reorder dialog, when open.
    pub rewrite: Signal<Option<rewrite::Rewrite>>,
    /// The history (`log.rs`).
    pub log: log::Log,
    /// The diff open in the editor area, and whether it shows there.
    pub diff: Signal<Option<diff::DiffTab>>,
    pub diff_shown: Signal<bool>,
    pub(crate) anchors: Anchors,
    inner: Rc<Inner>,
}

impl Git {
    pub fn new() -> Self {
        Self {
            status: signal(None),
            error: signal(None),
            note: signal(None),
            busy: signal(None),
            writing: signal(false),
            summary: signal(String::new()),
            body: signal(String::new()),
            amend: signal(false),
            menu: signal(None),
            ask: signal(None),
            prompt: signal(None),
            prompt_text: signal(String::new()),
            user_name: signal(String::new()),
            user_email: signal(String::new()),
            rewrite: signal(None),
            log: log::Log::new(),
            diff: signal(None),
            diff_shown: signal(false),
            anchors: Anchors {
                branch: element_ref(),
                stash: element_ref(),
                more: element_ref(),
                commit: element_ref(),
                summary: element_ref(),
                body: element_ref(),
                prompt: element_ref(),
            },
            inner: Rc::new(Inner {
                reading: Cell::new(false),
                asking: Cell::new(0),
                polling: Cell::new(false),
                generation: Cell::new(0),
                merge_filled: RefCell::new(None),
                project: RefCell::new(None),
                open_file: RefCell::new(None),
            }),
        }
    }

    pub(crate) fn set_note(&self, text: String, failed: bool) {
        self.note.set(Some((text, failed)));
    }

    fn repo(&self) -> String {
        self.status
            .with_untracked(|s| s.as_ref().map(|s| s.repo.clone()))
            .unwrap_or_default()
    }

    pub(crate) fn needs_user(&self) -> bool {
        self.status.with(|s| {
            s.as_ref().is_some_and(|s| {
                !s.repo.is_empty() && (s.user_name.is_empty() || s.user_email.is_empty())
            })
        })
    }

    /// The project changed: its Git state goes (`forget_git`).
    fn forget(&self) {
        batch(|| {
            self.status.set(None);
            self.error.set(None);
            self.note.set(None);
            self.ask.set(None);
            self.menu.set(None);
            self.log.forget();
            self.diff.set(None);
            self.diff_shown.set(false);
        });
        self.inner.generation.set(self.inner.generation.get() + 1);
    }
}

impl Default for Git {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether the pane shows (`git_shown`).
fn shown(wb: &Workbench) -> bool {
    let l = wb.layout;
    l.left_tab.get_untracked() == LeftTab::Git && l.visible(Panel::Left)
}

/// Starts following the project while the pane is drawn: reading the
/// status when it shows (and every few seconds while it does), forgetting
/// a project left, hiding the diff when a document opens (`sync_git`).
fn bind(wb: &Workbench) {
    let watch = wb.clone();
    let l = wb.layout;
    effect(move || {
        let _ = l.left_tab.get();
        let _ = watch.git.diff_shown.get();
        let project = watch.project.with(|p| p.as_ref().map(|p| p.path.clone()));
        let open = watch.open_file.get();
        untracked(|| {
            let git = &watch.git;
            if *git.inner.project.borrow() != project {
                if git.inner.project.borrow().is_some() {
                    git.forget();
                }
                *git.inner.project.borrow_mut() = project;
            }
            let opened = *git.inner.open_file.borrow() != open;
            *git.inner.open_file.borrow_mut() = open.clone();
            if opened && open.is_some() {
                git.diff_shown.set(false);
            }
            sync(&watch);
        });
    });
}

fn sync(wb: &Workbench) {
    let git = &wb.git;
    let wanted = shown(wb) || diff::wants_reading(wb);
    if !wanted || git.inner.polling.get() || wb.project_path().is_none() {
        return;
    }
    git.inner.polling.set(true);
    read_status(wb);
    let wb2 = wb.clone();
    wb.task(async move {
        loop {
            timer(POLL).await;
            let git = &wb2.git;
            let go_on = (shown(&wb2) || diff::wants_reading(&wb2)) && wb2.project_path().is_some();
            if !go_on {
                git.inner.polling.set(false);
                break;
            }
            if shown(&wb2) && !git.inner.reading.get() && git.busy.get_untracked().is_none() {
                read_status(&wb2);
            }
            diff::read(&wb2);
        }
    });
}

pub(crate) fn read_status(wb: &Workbench) {
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    // A repository's own configuration can run programs.
    if !wb.trusted() {
        return;
    }
    let git = wb.git.clone();
    git.inner.generation.set(git.inner.generation.get() + 1);
    let mine = git.inner.generation.get();
    git.inner.reading.set(true);
    let read = daemon.call::<GitStatus>(Call::GitStatus { path: project });
    let wb = wb.clone();
    wb.clone().task(async move {
        let read = read.await;
        if git.inner.generation.get() != mine {
            return;
        }
        git.inner.reading.set(false);
        match read {
            Ok(next) => {
                let merge = next.merge_message.clone();
                let refs = next.refs.clone();
                let repo = !next.repo.is_empty();
                // Polling mostly reads the same again; only a change redraws.
                if git.status.with_untracked(|s| s.as_ref() != Some(&next)) {
                    asks::drop_if_changed(&git, &next);
                    git.status.set(Some(next));
                }
                fill_merge_message(&git, merge);
                if git.error.with_untracked(Option::is_some) {
                    git.error.set(None);
                }
                if repo && git.log.refs.borrow().as_deref() != Some(refs.as_str()) {
                    log::read(&wb, Some(refs), false);
                }
                if !repo {
                    git.log.commits.set(Vec::new());
                }
            }
            Err(err) => git.error.set(Some(format!("{err:#}"))),
        }
    });
}

/// Runs a git action; reads the status again after, whatever happened.
/// `done` turns what git said into a note, or none.
pub(crate) fn act(
    wb: &Workbench,
    action: GitAction,
    op: &'static str,
    failed: impl Into<String>,
    done: Option<DoneNote>,
) {
    let failed = failed.into();
    act_then(wb, action, op, move |wb, ran| match ran {
        Ok(result) => {
            if let Some(said) = done.and_then(|done| done(result.output.trim())) {
                wb.git.note.set(Some((said, false)));
            }
        }
        Err(err) => wb.git.note.set(Some((format!("{failed}: {err:#}"), true))),
    });
}

/// Runs a git action as [`act`] does; `then` hears how it went.
fn act_then(
    wb: &Workbench,
    action: GitAction,
    op: &'static str,
    then: impl FnOnce(&Workbench, anyhow::Result<GitDone>) + 'static,
) {
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    wb.git.busy.set(Some(op));
    wb.git.note.set(None);
    let ran = daemon.call::<GitDone>(Call::GitRun {
        path: project,
        action,
    });
    let wb2 = wb.clone();
    wb.task(async move {
        let ran = ran.await;
        wb2.git.busy.set(None);
        then(&wb2, ran);
        read_status(&wb2);
        diff::read(&wb2);
    });
}

/// Stages files, asking first about one too big for GitHub.
pub(crate) fn stage(wb: &Workbench, files: Vec<GitFile>, all: bool) {
    if let Some(big) = files.iter().find(|f| f.size.unwrap_or(0) >= BIG_FILE) {
        let rest: Vec<String> = files.iter().map(|f| f.path.clone()).collect();
        wb.git.ask.set(Some(GitAsk::Big(big.clone(), rest, all)));
        return;
    }
    let paths = if all {
        Vec::new()
    } else {
        files.iter().map(|f| f.path.clone()).collect()
    };
    act(
        wb,
        GitAction::Stage { files: paths },
        "stage",
        "Could not stage",
        None,
    );
}

pub(crate) fn unstage(wb: &Workbench, files: Vec<String>) {
    act(
        wb,
        GitAction::Unstage { files },
        "unstage",
        "Could not unstage",
        None,
    );
}

/// Commits what is staged; `then` is "all" (stage everything first) or
/// "push" (push after).
pub(crate) fn commit(wb: &Workbench, then: Option<&'static str>) {
    let git = wb.git.clone();
    let text = commit_message(&git.summary.get_untracked(), &git.body.get_untracked());
    let Some(status) = git.status.get_untracked() else {
        return;
    };
    if text.is_empty() || untracked(|| git.needs_user()) {
        return;
    }
    let amend = git.amend.get_untracked();
    let staged = !staged_files(&status).is_empty();
    let unstaged = !unstaged_files(&status).is_empty();
    let merging = status.state.as_deref() == Some("merging");
    let all = then == Some("all");
    if !(amend || staged || merging || (all && unstaged)) {
        return;
    }
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    git.busy.set(Some("commit"));
    git.note.set(None);
    let stage = all.then(|| {
        daemon.call_in_order::<GitDone>(Call::GitRun {
            path: project.clone(),
            action: GitAction::Stage { files: Vec::new() },
        })
    });
    let committed = daemon.call_in_order::<GitDone>(Call::GitRun {
        path: project.clone(),
        action: GitAction::Commit {
            message: text,
            amend,
        },
    });
    let push_after = then == Some("push");
    let wb2 = wb.clone();
    wb.task(async move {
        if let Some(stage) = stage {
            let _ = stage.await;
        }
        let committed = committed.await;
        git.busy.set(None);
        match committed {
            Ok(_) => {
                batch(|| {
                    git.summary.set(String::new());
                    git.body.set(String::new());
                    git.amend.set(false);
                });
                if push_after {
                    push(&wb2);
                }
            }
            Err(err) => {
                let what = if amend {
                    "Could not change the last commit"
                } else {
                    "Could not commit"
                };
                git.note.set(Some((format!("{what}: {err:#}"), true)));
            }
        }
        read_status(&wb2);
    });
}

pub(crate) fn push(wb: &Workbench) {
    let status = wb.git.status.get_untracked().unwrap_or_default();
    let said = format!(
        "Pushed {}{}",
        status.branch.as_deref().unwrap_or("the branch"),
        status
            .upstream
            .as_deref()
            .and_then(|u| u.split('/').next())
            .map(|r| format!(" to {r}"))
            .unwrap_or_default()
    );
    act(
        wb,
        GitAction::Push,
        "push",
        "Could not push",
        Some(Box::new(move |_| Some(said.clone()))),
    );
}

pub(crate) fn pull(wb: &Workbench, rebase: bool) {
    act(
        wb,
        GitAction::Pull { rebase },
        "pull",
        "Could not pull",
        Some(Box::new(last_line)),
    );
}

/// Amend on or off; turned on with empty boxes, they take the last
/// commit's message.
pub(crate) fn toggle_amend(wb: &Workbench) {
    let git = wb.git.clone();
    git.amend.update(|a| *a = !*a);
    let empty = git.summary.with_untracked(|s| s.trim().is_empty());
    let (Some(daemon), Some(project), Some(head)) = (
        wb.daemon(),
        wb.project_path(),
        git.status
            .with_untracked(|s| s.as_ref().and_then(|s| s.head.clone())),
    ) else {
        return;
    };
    if !git.amend.get_untracked() || !empty {
        return;
    }
    let last = daemon.call::<GitCommitInfo>(Call::GitShow {
        path: project,
        sha: head,
    });
    wb.task(async move {
        if let Ok(last) = last.await {
            let (summary, body) = split_message(&last.message);
            batch(|| {
                git.summary.set(summary);
                git.body.set(body);
            });
        }
    });
}

/// Asks an agent (Claude Code, or Codex) for the message.
pub(crate) fn write_message(wb: &Workbench) {
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let git = wb.git.clone();
    git.writing.set(true);
    let written = daemon.call::<GitMessage>(Call::GitWriteMessage {
        path: project,
        agent: None,
    });
    wb.task(async move {
        let written = written.await;
        git.writing.set(false);
        match written {
            Ok(m) => batch(|| {
                git.summary.set(m.summary);
                git.body.set(m.body);
            }),
            Err(err) => git.set_note(format!("Could not write a message: {err:#}"), true),
        }
    });
}

/// A merge's commit starts with git's message; it goes again with the
/// merge.
fn fill_merge_message(git: &Git, text: Option<String>) {
    if text == *git.inner.merge_filled.borrow() {
        return;
    }
    let filled = git.inner.merge_filled.borrow().clone();
    let (summary, body) = split_message(text.as_deref().or(filled.as_deref()).unwrap_or(""));
    let now_summary = git.summary.get_untracked();
    let now_body = git.body.get_untracked();
    if text.is_some() && now_summary.trim().is_empty() && now_body.trim().is_empty() {
        batch(|| {
            git.summary.set(summary);
            git.body.set(body);
        });
    } else if text.is_none() && now_summary == summary && now_body == body {
        batch(|| {
            git.summary.set(String::new());
            git.body.set(String::new());
        });
    }
    *git.inner.merge_filled.borrow_mut() = text;
}

/// Opens a file of the repository in the editor.
pub(crate) fn open_repo_file(wb: &Workbench, file: &str) {
    let path = format!("{}/{file}", wb.git.repo());
    let project = wb.project_path();
    match project
        .as_deref()
        .and_then(|p| path.strip_prefix(&format!("{p}/")))
    {
        Some(rel) => {
            wb.git.diff_shown.set(false);
            wb.open_file(rel.to_string());
        }
        None => wb
            .notice
            .problem(format!("{file} is outside the project folder.")),
    }
}

fn last_line(output: &str) -> Option<String> {
    output
        .lines()
        .rfind(|l| !l.trim().is_empty())
        .map(str::to_string)
}

/// What a password prompt needs saying.
fn credential_note(prompt: &str) -> Option<&'static str> {
    let lower = prompt.to_lowercase();
    if lower.contains("passphrase") {
        Some("The passphrase of your ssh key, which stays on this machine.")
    } else if ["github", "gitlab", "bitbucket"]
        .iter()
        .any(|s| lower.contains(s))
    {
        Some("Not your account password: a personal access token, made in the site's settings.")
    } else {
        None
    }
}

/// Git or ssh asks this project for a password while fetching, pulling or
/// pushing (the daemon's `git_credential` request): the pane comes forward
/// and asks.
pub fn credential(wb: &Workbench, id: u64, params: &serde_json::Value) {
    let prompt = params["prompt"]
        .as_str()
        .unwrap_or("Password")
        .trim_end()
        .trim_end_matches(':')
        .to_string();
    let secret = params["secret"].as_bool().unwrap_or(false);
    wb.layout.pick(LeftTab::Git);
    asks::ask_text(wb, GitPrompt::Credential { id, prompt, secret });
}

// ---- Drawing helpers ---------------------------------------------------

/// Kit's chart colours (the same in light and dark).
pub(crate) fn chart(i: usize) -> AdaptiveColor {
    const CHART: [u32; 5] = [0x93C5FD, 0x3B82F6, 0x2563EB, 0x1D4ED8, 0x1E40AF];
    let c = hex(CHART[i % CHART.len()]);
    AdaptiveColor::new(c, c)
}

/// Kit's `accent` background: the soft wash behind questions.
pub(crate) fn accent_soft() -> AdaptiveColor {
    AdaptiveColor::new(hex(0xF5F5F5), hex(0x262626))
}

/// The info colour's soft wash behind a merge's banner.
pub(crate) fn busy_soft() -> AdaptiveColor {
    let b = palette().busy;
    AdaptiveColor::new(b.light.alpha(0.1), b.dark.alpha(0.16))
}

/// The selection colour: a picked row.
pub(crate) fn sel() -> AdaptiveColor {
    let a = look::accent();
    AdaptiveColor::new(a.light.alpha(0.18), a.dark.alpha(0.26))
}

pub(crate) fn clear() -> AdaptiveColor {
    AdaptiveColor::new(transparent_black(), transparent_black())
}

/// A tooltip of several lines (a file's path and what changed).
pub(crate) fn tip_lines(s: String) -> AnyElement {
    let p = palette();
    // The one tooltip's surface: floating, 6-point corners (the shared
    // rules), a few lines at most.
    look::float_on(view(), look::CONTROL_RADIUS)
        .px(px(look::GAP_8))
        .py(px(look::GAP_4))
        .max_w(px(420.0))
        .child(
            text(s)
                .text_size(move || px(look::small()))
                .text_color(p.text),
        )
        .into_element()
}

/// An icon button with its tooltip and test id.
pub(crate) fn tool_button(id: &str, name: &str, tip: &str) -> View {
    look::icon_button(name, false, || false)
        .test_id(id)
        .tooltip(look::tip(tip))
        .label(tip.to_string())
}

/// A small labelled button (Kit's xsmall, a row high).
pub(crate) fn small_button(label: &str, kind: Kind) -> View {
    button(label, None, kind, Size::Row)
}

/// A labelled button of a question (Kit's small).
pub(crate) fn card_button(label: &str, kind: Kind) -> View {
    button(label, None, kind, Size::Card)
}

/// A one-line field (Kit's small Input).
pub(crate) fn field(value: Signal<String>, placeholder: &str) -> nsh_core::element::Input {
    crate::welcome::widgets::field(value, placeholder).flex_1()
}

// ---- The strip ---------------------------------------------------------

/// The buttons on the right of the Git tab's strip: fetch, pull, push,
/// undo the last commit, stash and More.
pub fn tools(wb: &Workbench) -> View {
    let wb = wb.clone();
    let status = wb.git.status;
    let busy = wb.git.busy;
    view()
        .flex_1()
        .flex_row()
        .items_center()
        .justify_end()
        .gap(px(look::GAP_2))
        .min_w(px(0.0))
        .child(dynamic(move || {
            let Some(status) = status.get().filter(|s| !s.repo.is_empty()) else {
                return view();
            };
            let busy_now = busy.get();
            let p = palette();
            let plural = |n: u32| if n == 1 { "" } else { "s" };
            let tool = |id: &'static str,
                        name: &'static str,
                        op: &'static str,
                        tip: String,
                        on: bool,
                        count: u32| {
                let on = on && busy_now.is_none();
                let mut t = view()
                    .flex_row()
                    .items_center()
                    .flex_none()
                    .h(move || px(look::control_row()))
                    .px(px(look::GAP_4))
                    .gap(px(look::GAP_4))
                    .rounded(px(look::CONTROL_RADIUS))
                    .test_id(id)
                    .label(tip.clone())
                    .tooltip(look::tip(&tip));
                // At work: "…" in the running green (Juanjose, 2026-12-18;
                // it was cyan).
                t = if busy_now == Some(op) {
                    t.child(
                        text("…")
                            .text_color(p.running)
                            .text_size(move || px(look::small())),
                    )
                } else {
                    t.child(icon(name, look::icon, p.muted))
                };
                if count > 0 {
                    t = t.child(
                        text(count.to_string())
                            .text_size(move || px(look::small()))
                            .text_color(p.muted),
                    );
                }
                if on {
                    t.hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
                } else {
                    t.opacity(0.35).disabled(true)
                }
            };
            let (behind, ahead) = (status.behind, status.ahead);
            let (w1, w2, w3, w4, w5, w6) = (
                wb.clone(),
                wb.clone(),
                wb.clone(),
                wb.clone(),
                wb.clone(),
                wb.clone(),
            );
            let anchors = wb.git.anchors;
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_2))
                .child(
                    tool(
                        "git-fetch",
                        "refresh",
                        "fetch",
                        "Fetch: see what's new on the remote".into(),
                        !status.remotes.is_empty(),
                        0,
                    )
                    .on_press(move || act(&w1, GitAction::Fetch, "fetch", "Could not fetch", None)),
                )
                .child(
                    tool(
                        "git-pull",
                        "git.pull",
                        "pull",
                        if behind > 0 {
                            format!("Pull {behind} commit{}", plural(behind))
                        } else {
                            "Pull".into()
                        },
                        status.upstream.is_some(),
                        behind,
                    )
                    .on_press(move || pull(&w2, false)),
                )
                .child(
                    tool(
                        "git-push",
                        "git.push",
                        "push",
                        if ahead > 0 {
                            format!("Push {ahead} commit{}", plural(ahead))
                        } else {
                            "Push".into()
                        },
                        status.head.is_some(),
                        ahead,
                    )
                    .on_press(move || push(&w3)),
                )
                .child(
                    tool(
                        "git-undo",
                        "edit.undo",
                        "undo_commit",
                        "Undo the last commit".into(),
                        status.head.is_some(),
                        0,
                    )
                    .on_press(move || {
                        let status = w4.git.status.get_untracked().unwrap_or_default();
                        let subject = log::head_subject(&w4).unwrap_or_default();
                        let pushed = status.upstream.is_some() && status.ahead == 0;
                        w4.git.ask.set(Some(GitAsk::Undo(subject, pushed)));
                    }),
                )
                .child(
                    tool(
                        "git-stash",
                        "git.stash",
                        "stash",
                        "Stash".into(),
                        true,
                        status.stashes,
                    )
                    .element_ref(&anchors.stash)
                    .on_press(move || menu::toggle(&w5, GitMenu::Stash)),
                )
                .child(
                    tool("git-more", "more", "", "More".into(), true, 0)
                        .element_ref(&anchors.more)
                        .on_press(move || menu::toggle(&w6, GitMenu::More)),
                )
        }))
}

// ---- The body ----------------------------------------------------------

/// The Git tab's body: under the strip, the branch row, then the history,
/// then the working tree's files and commit box, or a commit's details.
pub fn pane(wb: &Workbench) -> AnyElement {
    bind(wb);
    let wb = wb.clone();
    let git = wb.git.clone();
    let p = palette();
    let note = |s: String, color: AdaptiveColor| {
        text(s)
            .px(px(look::PANE_PAD_X))
            .py(px(look::PANE_PAD_Y))
            .text_color(color)
    };
    // What the body is: rebuilt only when that changes.
    #[derive(Clone, PartialEq)]
    enum Shows {
        Reading,
        Error(String),
        NoProject,
        NoRepo,
        Repo,
    }
    let status = git.status;
    let error = git.error;
    let project = wb.project;
    let shows = computed(
        move || match status.with(|s| s.as_ref().map(|s| s.repo.is_empty())) {
            None => match error.get() {
                Some(e) => Shows::Error(e),
                None if project.with(Option::is_none) => Shows::NoProject,
                None => Shows::Reading,
            },
            Some(true) => Shows::NoRepo,
            Some(false) => Shows::Repo,
        },
    );
    let body_wb = wb.clone();
    dynamic(move || match shows.get() {
        Shows::Reading => view()
            .flex_1()
            .pt(move || px(bar_over()))
            .child(note("Reading Git…".into(), p.muted))
            .into_element(),
        Shows::NoProject => view()
            .flex_1()
            .pt(move || px(bar_over()))
            .child(note("Open a project to see its Git state.".into(), p.muted))
            .into_element(),
        Shows::Error(e) => view()
            .flex_1()
            .pt(move || px(bar_over()))
            .child(note(e, p.err))
            .into_element(),
        Shows::NoRepo => {
            let init = body_wb.clone();
            let busy = body_wb.git.busy;
            view()
                .flex_1()
                .gap(px(look::GAP_8))
                .px(px(look::PANE_PAD_X))
                .pb(px(look::PANE_PAD_Y))
                .pt(move || px(bar_over() + look::PANE_PAD_Y))
                .child(text("This project isn't a Git repository yet.").text_color(p.muted))
                .child(view().flex_row().child(dynamic(move || {
                    let init = init.clone();
                    enabled(
                        button("Start one here", None, Kind::Primary, Size::Card)
                            .test_id("git-init"),
                        busy.get().is_none(),
                    )
                    .on_press(move || {
                        act(
                            &init,
                            GitAction::Init,
                            "init",
                            "Could not start a repository",
                            None,
                        )
                    })
                })))
                .into_element()
        }
        Shows::Repo => repo_body(&body_wb).into_element(),
    })
    .into_element()
}

fn repo_body(wb: &Workbench) -> View {
    let p = palette();
    let picked = wb.git.log.picked;
    let detail_wb = wb.clone();
    let worktree = computed(move || picked.get() == logic::WORKTREE);
    view()
        .flex_1()
        .relative()
        .min_h(px(0.0))
        .child(log::history(wb, notices(wb)))
        .child(dynamic(move || {
            if worktree.get() {
                stage::stage(&detail_wb)
            } else {
                log::commit_detail(&detail_wb)
            }
        }))
        .child(menu::menu(wb))
        .child(
            head(wb)
                .absolute()
                .top(move || px(bar_over()))
                .left(px(0.0))
                .right(px(0.0))
                .bg(look::bar_bg(false))
                .border_b(px(0.5))
                .border_b_color(p.line)
                .style_with(look::liquid::no_line),
        )
        .child(rewrite::dialog(wb))
}

/// The questions, the text asked for, and the last action's note, over
/// the history.
fn notices(wb: &Workbench) -> View {
    let p = palette();
    let note = wb.git.note;
    view()
        .child(asks::ask_card(wb))
        .child(asks::prompt_card(wb))
        .child(dynamic(move || {
            note.get().map(|(said, failed)| {
                view()
                    .flex_row()
                    .items_center()
                    .flex_none()
                    .px(px(look::PANE_PAD_X))
                    .py(px(look::GAP_4))
                    .gap(px(look::GAP_8))
                    .border_b(px(0.5))
                    .border_b_color(p.line)
                    .child(
                        text(said)
                            .flex_1()
                            .min_w(px(0.0))
                            .text_size(move || px(look::small()))
                            .text_color(if failed { p.err } else { p.muted }),
                    )
                    .child(
                        look::close_button()
                            .test_id("git-note-close")
                            .tooltip(look::tip("Close"))
                            .on_press(move || note.set(None)),
                    )
            })
        }))
}

/// The branch row under the strip: the branch (its menu switches), and how
/// far ahead and behind its upstream it is.
fn head(wb: &Workbench) -> View {
    let p = palette();
    let status = wb.git.status;
    let toggle = wb.clone();
    let anchor = wb.git.anchors.branch;
    view()
        .flex_row()
        .items_center()
        .flex_none()
        .h(px(head_height()))
        .gap(px(look::GAP_4))
        .px(px(look::PANE_PAD_X))
        .child(icon("git.branch", look::icon, p.muted))
        .child(dynamic(move || {
            let toggle = toggle.clone();
            let status = status.get().unwrap_or_default();
            let branch = status.branch.clone().unwrap_or_else(|| {
                status
                    .head
                    .as_ref()
                    .map(|h| format!("HEAD at {}", &h[..7.min(h.len())]))
                    .unwrap_or_default()
            });
            let counts = [
                (status.ahead > 0).then(|| format!("↑{}", status.ahead)),
                (status.behind > 0).then(|| format!("↓{}", status.behind)),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
            let tip = match &status.upstream {
                Some(u) => format!("{branch}, following {u}; switch branch"),
                None => format!("{branch}; switch branch"),
            };
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_4))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .element_ref(&anchor)
                        .test_id("git-branch")
                        .h(move || px(look::control_row()))
                        .px(px(look::GAP_4))
                        .rounded(px(look::CONTROL_RADIUS))
                        .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
                        .tooltip(look::tip(&tip))
                        .on_press(move || menu::toggle(&toggle, GitMenu::Branches))
                        .child(
                            text(branch)
                                .font_weight(FontWeight::MEDIUM)
                                .number_of_lines(1),
                        ),
                )
                .child((!counts.is_empty()).then(|| {
                    text(counts)
                        .text_size(move || px(look::small()))
                        .text_color(p.text)
                }))
        }))
        .child(view().flex_1())
}

// ---- Checks ------------------------------------------------------------

/// The check aid's commands for this pane (`src/checks.rs`): `None` when
/// `command` isn't one of them.
///
/// - `git-read`: read the status (and the history) again;
/// - `git-status`: log the branch and the staged and unstaged files;
/// - `git-stage PATH|all`, `git-unstage PATH|all`;
/// - `git-message SUMMARY`: type the commit's summary; `git-commit`;
/// - `git-log`: log the history's subjects; `git-pick N|worktree`: pick
///   commit N (from 1) or the working tree;
/// - `git-diff PATH [staged]`: open a file's diff; `git-diff-close`;
/// - `git-menu branches|stash|more|commit|none`;
/// - `git-branch NAME`: make a branch and switch to it;
/// - `git-rewrite`: Squash or reorder commits…; `git-rewrite-squash N`:
///   row N's (from 0) Squash; `git-rewrite-cancel`; `git-discard PATH`: ask
///   to throw a file's changes away; `git-answer CHOICE`: a question's
///   button (`discard`, `delete`, `cancel`...);
/// - `git-init`: Start one here; `git-user NAME EMAIL`: the name and email
///   commits need.
pub(crate) fn checks(
    wb: &Workbench,
    command: &str,
    arg: &str,
) -> Option<Result<Option<String>, String>> {
    let git = &wb.git;
    let files = |staged: bool| -> Vec<GitFile> {
        git.status
            .with_untracked(|s| {
                s.as_ref().map(|s| {
                    if staged {
                        staged_files(s).into_iter().cloned().collect()
                    } else {
                        unstaged_files(s).into_iter().cloned().collect()
                    }
                })
            })
            .unwrap_or_default()
    };
    let result = match command {
        "git-read" => {
            git.log.refs.borrow_mut().take();
            read_status(wb);
            Ok(None)
        }
        "git-status" => Ok(Some(git.status.with_untracked(|s| match s {
            None => "git-status: not read".to_string(),
            Some(s) if s.repo.is_empty() => "git-status: no repository".to_string(),
            Some(s) => format!(
                "git-status: branch {} staged [{}] unstaged [{}]",
                s.branch.as_deref().unwrap_or("-"),
                staged_files(s)
                    .iter()
                    .map(|f| f.path.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
                unstaged_files(s)
                    .iter()
                    .map(|f| f.path.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }))),
        "git-stage" => {
            let all = files(false);
            if arg == "all" {
                stage(wb, all, true);
                Ok(None)
            } else {
                match all.into_iter().find(|f| f.path == arg) {
                    Some(f) => {
                        stage(wb, vec![f], false);
                        Ok(None)
                    }
                    None => Err(format!("{arg} has no unstaged change")),
                }
            }
        }
        "git-unstage" => {
            unstage(
                wb,
                if arg == "all" {
                    Vec::new()
                } else {
                    vec![arg.to_string()]
                },
            );
            Ok(None)
        }
        "git-message" => {
            git.summary.set(arg.to_string());
            Ok(None)
        }
        "git-commit" => {
            commit(wb, None);
            Ok(None)
        }
        "git-log" => Ok(Some(format!(
            "git-log: {}",
            git.log.commits.with_untracked(|c| c
                .iter()
                .map(|c| c.subject.clone())
                .collect::<Vec<_>>()
                .join(" | "))
        ))),
        "git-pick" => {
            if arg == "worktree" {
                log::pick(wb, logic::WORKTREE.into());
                Ok(None)
            } else {
                let n: usize = arg.parse().unwrap_or(1);
                match git
                    .log
                    .commits
                    .with_untracked(|c| c.get(n.saturating_sub(1)).map(|c| c.sha.clone()))
                {
                    Some(sha) => {
                        log::pick(wb, sha);
                        Ok(None)
                    }
                    None => Err(format!("no commit {n}")),
                }
            }
        }
        "git-diff" => {
            let (path, staged) = match arg.strip_suffix(" staged") {
                Some(p) => (p, true),
                None => (arg, false),
            };
            diff::open(wb, path.to_string(), staged, None);
            Ok(None)
        }
        "git-diff-close" => {
            diff::close(wb);
            Ok(None)
        }
        "git-menu" => {
            git.menu.set(match arg {
                "branches" => Some(GitMenu::Branches),
                "stash" => Some(GitMenu::Stash),
                "more" => Some(GitMenu::More),
                "commit" => Some(GitMenu::Commit),
                _ => None,
            });
            Ok(None)
        }
        "git-rewrite" => {
            rewrite::open(wb);
            Ok(None)
        }
        "git-rewrite-squash" => {
            rewrite::toggle_row(wb, arg.parse().unwrap_or(0));
            Ok(None)
        }
        "git-rewrite-cancel" => {
            git.rewrite.set(None);
            Ok(None)
        }
        "git-discard" => {
            asks::ask_discard(wb, vec![arg.to_string()], false);
            Ok(None)
        }
        "git-answer" => {
            asks::answer_named(wb, arg);
            Ok(None)
        }
        "git-init" => {
            act(
                wb,
                GitAction::Init,
                "init",
                "Could not start a repository",
                None,
            );
            Ok(None)
        }
        "git-user" => match arg.rsplit_once(' ') {
            Some((name, email)) => {
                act(
                    wb,
                    GitAction::SetUser {
                        name: name.trim().to_string(),
                        email: email.trim().to_string(),
                    },
                    "set_user",
                    "Could not save your name and email",
                    None,
                );
                Ok(None)
            }
            None => Err("git-user NAME EMAIL".into()),
        },
        "git-branch" => match logic::branch_name(arg) {
            Some(name) => {
                act(
                    wb,
                    GitAction::CreateBranch { name },
                    "create_branch",
                    "Could not make the branch",
                    None,
                );
                Ok(None)
            }
            None => Err(format!("“{arg}” can't be a branch name")),
        },
        _ => return None,
    };
    Some(result)
}

/// What floats over this pane: its column's icon tabs (and the row naming
/// it, when it has tools).
fn bar_over() -> f32 {
    crate::panes::bar_over(TAB)
}

/// This pane's tab.
const TAB: crate::panes::Tab = crate::panes::Tab::Left(crate::layout::LeftTab::Git);
