//! The Git pane's history (`app/src/git/log.rs`, as the Tauri app has
//! it): the commit graph of every branch, newest first, with the working
//! tree on top and author avatars (people, Claude Code, Codex); a picked
//! commit shows its message and the files it changed, each opening its
//! diff.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nsh_core::element::ImageSrc;
use nsh_core::prelude::*;
use sandhill_proto::{Call, GitCommit, GitCommitInfo, GitLog};

use super::logic::{
    self, WORKTREE, avatar, badges, coauthors_of, file_mark, layout_graph, line_counts, split_path,
    staged_files, time_ago, unstaged_files,
};
use super::{chart, clear, sel, tip_lines};
use crate::icons::{file_icon, icon, picture};
use crate::look::{self, palette};
use crate::workbench::Workbench;

/// Commits read at a time.
const PAGE: u32 = 200;
fn detail_head_height() -> f32 {
    look::control_row() + 2.0 * look::PANE_PAD_Y
}
/// The graph's lane spacing.
const LANE: f32 = 16.0;
const MAX_LANES: usize = 8;
/// The Branch / Tag column.
const REFS_WIDTH: f32 = 84.0;
/// How tall the history is; the files below get the rest.
const HEIGHT: f32 = 200.0;

/// The history's state.
#[derive(Clone)]
pub struct Log {
    pub commits: Signal<Vec<GitCommit>>,
    pub more: Signal<bool>,
    /// The refs the log was read for.
    pub refs: Rc<RefCell<Option<String>>>,
    pub picked: Signal<String>,
    pub info: Signal<Option<GitCommitInfo>>,
    generation: Rc<Cell<u64>>,
}

impl Log {
    pub fn new() -> Self {
        Log {
            commits: signal(Vec::new()),
            more: signal(false),
            refs: Rc::default(),
            picked: signal(WORKTREE.to_string()),
            info: signal(None),
            generation: Rc::default(),
        }
    }

    pub(super) fn forget(&self) {
        self.commits.set(Vec::new());
        self.more.set(false);
        self.refs.borrow_mut().take();
        self.picked.set(WORKTREE.to_string());
        self.info.set(None);
        self.generation.set(self.generation.get() + 1);
    }
}

impl Default for Log {
    fn default() -> Self {
        Self::new()
    }
}

/// The last commit's subject, for Undo's question.
pub(super) fn head_subject(wb: &Workbench) -> Option<String> {
    let head = wb
        .git
        .status
        .with_untracked(|s| s.as_ref().and_then(|s| s.head.clone()))?;
    wb.git
        .log
        .commits
        .with_untracked(|c| c.iter().find(|c| c.sha == head).map(|c| c.subject.clone()))
}

/// Reads the history: its first page, or the next (`append`).
pub(super) fn read(wb: &Workbench, refs: Option<String>, append: bool) {
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    if !wb.trusted() {
        return;
    }
    let log = wb.git.log.clone();
    log.generation.set(log.generation.get() + 1);
    let mine = log.generation.get();
    let skip = if append {
        log.commits.with_untracked(Vec::len) as u32
    } else {
        0
    };
    let read = daemon.call::<GitLog>(Call::GitLog {
        path: project,
        skip,
        limit: Some(PAGE),
    });
    let wb2 = wb.clone();
    wb.task(async move {
        let read = read.await;
        if log.generation.get() != mine {
            return;
        }
        match read {
            Ok(got) => {
                *log.refs.borrow_mut() = refs;
                if append {
                    log.commits.update(|c| c.extend(got.commits));
                } else {
                    log.commits.set(got.commits);
                    let picked = log.picked.get_untracked();
                    if picked != WORKTREE
                        && !log
                            .commits
                            .with_untracked(|c| c.iter().any(|c| c.sha == picked))
                    {
                        pick(&wb2, WORKTREE.into());
                    }
                }
                log.more.set(got.more);
            }
            Err(err) => wb2.git.set_note(format!("{err:#}"), true),
        }
    });
}

/// Shows a commit's message and files, or the working tree.
pub(super) fn pick(wb: &Workbench, sha: String) {
    let log = wb.git.log.clone();
    batch(|| {
        log.picked.set(sha.clone());
        log.info.set(None);
    });
    if sha == WORKTREE {
        return;
    }
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let shown = daemon.call::<GitCommitInfo>(Call::GitShow {
        path: project,
        sha: sha.clone(),
    });
    let git = wb.git.clone();
    wb.task(async move {
        let shown = shown.await;
        if git.log.picked.get_untracked() != sha {
            return;
        }
        match shown {
            Ok(info) => git.log.info.set(Some(info)),
            Err(err) => git.set_note(format!("Could not read the commit: {err:#}"), true),
        }
    });
}

/// The text on an avatar: the text colour or the text on the accent,
/// whichever reads better across its two colours, in each appearance.
fn avatar_text(colors: (AdaptiveColor, AdaptiveColor)) -> AdaptiveColor {
    let p = palette();
    let primary = look::primary_text();
    let luminance = |c: Hsla| {
        let c = c.to_rgb();
        let linear = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
    };
    let pick = |dark: bool| {
        let side = |c: AdaptiveColor| if dark { c.dark } else { c.light };
        let backgrounds = [luminance(side(colors.0)), luminance(side(colors.1))];
        let contrast = |t: Hsla| {
            let t = luminance(t);
            backgrounds
                .into_iter()
                .map(|bg| (t.max(bg) + 0.05) / (t.min(bg) + 0.05))
                .fold(f32::INFINITY, f32::min)
        };
        if contrast(side(p.text)) >= contrast(side(primary)) {
            side(p.text)
        } else {
            side(primary)
        }
    };
    AdaptiveColor::new(pick(false), pick(true))
}

fn css(c: Hsla) -> String {
    let c = c.to_rgb();
    format!(
        "#{:02x}{:02x}{:02x}",
        (c.r * 255.0).round() as u8,
        (c.g * 255.0).round() as u8,
        (c.b * 255.0).round() as u8
    )
}

/// The lines between the graph's rows, as an SVG drawing: the first (from
/// the working tree) dashed, a lane changing on a curve.
fn graph_lines(
    edges: &[(usize, usize, usize, usize)],
    width: f32,
    height: f32,
    row: f32,
) -> String {
    let x = |lane: usize| 12.0 + lane as f32 * LANE;
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">"
    );
    for (r, from, to, color) in edges {
        let (x1, x2) = (x(*from), x(*to));
        let y1 = *r as f32 * row + row / 2.0;
        let y2 = y1 + row;
        let d = if x1 == x2 {
            format!("M{x1} {y1} L{x2} {y2}")
        } else {
            format!(
                "M{x1} {y1} C{x1} {} {x2} {} {x2} {y2}",
                y1 + row / 2.0,
                y2 - row / 2.0
            )
        };
        let dash = if *r == 0 {
            " stroke-dasharray=\"2 2\""
        } else {
            ""
        };
        svg.push_str(&format!(
            "<path d=\"{d}\" stroke=\"{}\" stroke-width=\"2\" fill=\"none\"{dash}/>",
            css(chart(*color).light)
        ));
    }
    svg.push_str("</svg>");
    svg
}

fn badge(s: String, color: AdaptiveColor) -> Text {
    text(s)
        .px(px(look::GAP_6))
        .rounded(px(look::CONTROL_RADIUS))
        .bg(color.opacity(0.14))
        .text_color(color)
        .text_size(move || px(look::small()))
}

/// The history: a row for the working tree, then the commits, under the
/// strip, the branch row and the column names.
pub(super) fn history(wb: &Workbench, notices: View) -> View {
    let p = palette();
    let top = bar_over() + super::head_height();
    let rows_wb = wb.clone();
    let older_wb = wb.clone();
    let more = wb.git.log.more;
    view()
        .relative()
        .flex_none()
        .h(px(HEIGHT + top))
        .border_b(px(0.5))
        .border_b_color(p.glass_edge)
        // The commits start below the strip, the branch row and the column
        // names rather than under them (pane bars are solid; Juanjose after
        // stage 3, question 380).
        .child(
            scroll()
                .flex_1()
                .mt(move || px(top + look::dense_row()))
                .child(
                    view()
                        .test_id("git-log")
                        .child(notices)
                        .child(dynamic(move || rows(&rows_wb)))
                        .child(when(
                            move || more.get(),
                            move || {
                                let wb = older_wb.clone();
                                view()
                                    .flex_row()
                                    .items_center()
                                    .mx(px(look::GAP_4))
                                    .px(px(look::GAP_8))
                                    .h(move || px(look::row()))
                                    .rounded(px(look::CONTROL_RADIUS))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
                                    .test_id("git-older")
                                    .on_press(move || {
                                        let refs = wb.git.log.refs.borrow().clone();
                                        read(&wb, refs, true)
                                    })
                                    .child(
                                        text("Older commits")
                                            .text_size(move || px(look::small()))
                                            .text_color(p.accent),
                                    )
                            },
                        )),
                ),
        )
        .child(
            columns(wb)
                .absolute()
                .top(px(top))
                .left(px(0.0))
                .right(px(0.0))
                .bg(look::bar_bg(false)),
        )
}

fn graph_width(wb: &Workbench) -> f32 {
    let lanes = layout(wb).1;
    (6.0 + lanes.min(MAX_LANES) as f32 * LANE).max(52.0)
}

type Shas = Vec<(String, Vec<String>)>;

/// The rows' commits with the working tree first, and the graph laid out.
fn layout(wb: &Workbench) -> (Vec<logic::GraphRow>, usize, Shas) {
    let head = wb
        .git
        .status
        .with(|s| s.as_ref().and_then(|s| s.head.clone()));
    let mut shas: Shas = vec![(WORKTREE.to_string(), head.into_iter().collect())];
    wb.git.log.commits.with(|c| {
        shas.extend(c.iter().map(|c| (c.sha.clone(), c.parents.clone())));
    });
    let (graph, lanes) = layout_graph(&shas);
    (graph, lanes, shas)
}

/// The column names over the history.
fn columns(wb: &Workbench) -> View {
    let p = palette();
    let wb = wb.clone();
    view()
        .flex_row()
        .items_center()
        .flex_none()
        .px(px(look::PANE_PAD_X))
        .h(move || px(look::dense_row()))
        .child(
            text("Branch / Tag")
                .w(px(REFS_WIDTH))
                .text_size(move || px(look::small()))
                .text_color(p.faint),
        )
        .child(dynamic(move || {
            text("Graph")
                .w(px(graph_width(&wb)))
                .flex_none()
                .text_size(move || px(look::small()))
                .text_color(p.faint)
        }))
        .child(
            text("Message")
                .text_size(move || px(look::small()))
                .text_color(p.faint),
        )
}

fn rows(wb: &Workbench) -> View {
    let p = palette();
    let Some(status) = wb.git.status.get() else {
        return view();
    };
    let (graph, lanes, shas) = layout(wb);
    let commits = wb.git.log.commits.get();
    let picked = wb.git.log.picked;
    let graph_w = (6.0 + lanes.min(MAX_LANES) as f32 * LANE).max(52.0);
    let x = |lane: usize| 12.0 + lane as f32 * LANE;
    let now = crate::workbench::now_ms();
    let staged = staged_files(&status).len();
    let unstaged = unstaged_files(&status).len();
    let head = status.head.clone();
    let edges: Vec<(usize, usize, usize, usize)> = graph
        .iter()
        .enumerate()
        .flat_map(|(row, r)| r.edges.iter().map(move |e| (row, e.from, e.to, e.color)))
        .collect();
    let row_h = look::row();
    let height = shas.len() as f32 * row_h;
    let lines = nsh_core::element::svg(ImageSrc::svg_markup(&graph_lines(
        &edges, graph_w, height, row_h,
    )))
    .absolute()
    .top(px(0.0))
    .left(px(look::PANE_PAD_X + REFS_WIDTH))
    .w(px(graph_w))
    .h(px(height));
    let mut list = view().relative().child(lines);
    for (i, (sha, _)) in shas.iter().enumerate() {
        let lane = graph.get(i).map_or(0, |r| r.lane);
        let worktree = sha == WORKTREE;
        let commit = (!worktree).then(|| &commits[i - 1]);
        let lane_color = chart(lane);
        let mut refs_col = view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_2))
            .w(px(REFS_WIDTH))
            .flex_none()
            .overflow_hidden();
        if let Some(c) = commit {
            let all = badges(c);
            let extra = all.len().saturating_sub(1);
            if let Some(b) = all.into_iter().next() {
                let (color, name) = match b.kind.as_str() {
                    "head" => (p.accent, "check"),
                    "tag" => (p.busy, "git.tag"),
                    "remote" => (p.muted, "globe"),
                    _ => (p.ok, "git.branch"),
                };
                refs_col = refs_col.child(
                    view()
                        .flex_row()
                        .items_center()
                        .min_w(px(0.0))
                        .flex_shrink(1.0)
                        .gap(px(look::GAP_4))
                        .px(px(look::GAP_4))
                        .h(px(17.0))
                        .rounded(px(look::CONTROL_RADIUS))
                        .bg(color.opacity(0.14))
                        .child(icon(name, look::icon_small, color))
                        .child(
                            text(b.name)
                                .min_w(px(0.0))
                                .number_of_lines(1)
                                .text_overflow(nsh_core::EllipsizeMode::Tail)
                                .text_color(color)
                                .text_size(move || px(look::small())),
                        )
                        .child(b.remote.then(|| icon("globe", look::icon_small, color))),
                );
            }
            if extra > 0 {
                refs_col = refs_col.child(
                    text(format!("+{extra}"))
                        .text_size(move || px(look::small()))
                        .text_color(p.faint),
                );
            }
        }
        let dot = match commit {
            None => view()
                .absolute()
                .left(px(x(lane) - 5.0))
                .top(px(row_h / 2.0 - 5.0))
                .size(px(10.0))
                .rounded_full()
                .border_1()
                .border_dashed()
                .border_color(lane_color)
                .bg(p.bg),
            Some(c) => {
                let face = avatar(&c.author, &c.email, &c.coauthors);
                let is_head = head.as_deref() == Some(c.sha.as_str());
                let colors = (chart(face.chart_indices.0), chart(face.chart_indices.1));
                let mut d = view()
                    .absolute()
                    .left(px(x(lane) - 9.0))
                    .top(px(row_h / 2.0 - 9.0))
                    .size(px(18.0))
                    .rounded_full()
                    .border(px(1.5))
                    .border_color(lane_color)
                    .bg_linear(deg(135.0))
                    .gradient_from(colors.0)
                    .gradient_to(colors.1)
                    .items_center()
                    .justify_center()
                    .child(
                        text(face.initials)
                            .text_size(move || px(look::caption()))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(avatar_text(colors)),
                    );
                if is_head {
                    d = d.shadow([BoxShadow {
                        offset_x: px(0.0),
                        offset_y: px(0.0),
                        blur: px(0.0),
                        spread: px(2.0),
                        color: lane_color.light.alpha(0.6).into(),
                        inset: false,
                    }]);
                }
                d
            }
        };
        let message = match commit {
            None => {
                let mut m = view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_6))
                    .child(text("Working tree").font_weight(FontWeight::MEDIUM));
                if staged > 0 {
                    m = m.child(badge(format!("{staged} staged"), p.ok));
                }
                if unstaged > 0 {
                    m = m.child(badge(format!("{unstaged} unstaged"), p.busy));
                }
                if staged == 0 && unstaged == 0 {
                    m = m.child(badge("clean".into(), p.muted));
                }
                m
            }
            Some(c) => view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .min_w(px(0.0))
                .child(
                    text(c.subject.clone())
                        .flex_1()
                        .min_w(px(0.0))
                        .number_of_lines(1)
                        .text_overflow(nsh_core::EllipsizeMode::Tail),
                )
                .child(
                    text(time_ago(c.time_ms, now))
                        .flex_none()
                        .text_size(move || px(look::small()))
                        .text_color(p.faint),
                ),
        };
        let tip = match commit {
            None => "The files as they are now".to_string(),
            Some(c) => format!(
                "{}\n{}, {}\n{}",
                c.subject,
                avatar(&c.author, &c.email, &c.coauthors).who,
                logic::when(c.time_ms),
                &c.sha[..10.min(c.sha.len())]
            ),
        };
        let on_sha = sha.clone();
        let pick_sha = sha.clone();
        let pick_wb = wb.clone();
        list = list.child(
            view()
                .flex_row()
                .items_center()
                .h(px(row_h))
                .px(px(look::PANE_PAD_X))
                .rounded(px(look::CONTROL_RADIUS))
                .cursor_pointer()
                .test_id(&format!(
                    "git-row-{}",
                    if worktree {
                        "worktree"
                    } else {
                        &sha[..7.min(sha.len())]
                    }
                ))
                .bg(move || {
                    if picked.with(|s| *s == on_sha) {
                        sel()
                    } else {
                        clear()
                    }
                })
                .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
                .tooltip(tip_lines(tip))
                .on_press(move || pick(&pick_wb, pick_sha.clone()))
                .child(refs_col)
                .child(
                    view()
                        .w(px(graph_w))
                        .flex_none()
                        .h_full()
                        .relative()
                        .child(dot),
                )
                .child(view().flex_1().min_w(px(0.0)).child(message)),
        );
    }
    list
}

/// A commit's message and the files it changed, under its sha, author and
/// date.
pub(super) fn commit_detail(wb: &Workbench) -> View {
    let p = palette();
    let info = wb.git.log.info;
    let wb = wb.clone();
    view()
        .relative()
        .flex_1()
        .min_h(px(140.0))
        .child(dynamic(move || {
            let Some(info) = info.get() else {
                return view().flex_1().child(
                    text("Reading the commit…")
                        .px(px(look::PANE_PAD_X))
                        .py(px(look::PANE_PAD_Y))
                        .text_color(p.muted),
                );
            };
            let face = avatar(&info.author, &info.email, &coauthors_of(&info.message));
            let mut message = view().px(px(look::PANE_PAD_X)).pb(px(look::PANE_PAD_Y));
            for line in info.message.lines() {
                message = message.child(text(line.to_string()).min_h(px(look::GAP_8)));
            }
            let mut files = view();
            for change in &info.files {
                let (name, dir) = split_path(&change.path);
                let file = sandhill_proto::GitFile {
                    path: change.path.clone(),
                    from: change.from.clone(),
                    staged: Some(change.status.clone()),
                    ..Default::default()
                };
                let (letter, kind, meaning) = file_mark(&file, true);
                let (open_wb, path, sha) = (wb.clone(), change.path.clone(), info.sha.clone());
                files = files.child(
                    view()
                        .flex_row()
                        .items_center()
                        .mx(px(look::GAP_4))
                        .px(px(look::GAP_8))
                        .h(move || px(look::row()))
                        .gap(px(look::GAP_4))
                        .rounded(px(look::CONTROL_RADIUS))
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
                        .test_id(&format!("git-change-{}", change.path))
                        .tooltip(tip_lines(format!("{}\n{meaning}", change.path)))
                        .on_press(move || {
                            super::diff::open(&open_wb, path.clone(), false, Some(sha.clone()))
                        })
                        .child(
                            text(letter)
                                .w(move || px(look::icon_small()))
                                .text_size(move || px(look::small()))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(super::stage::mark_color(kind)),
                        )
                        .child(picture(&file_icon(&change.path), look::icon))
                        .child(text(name).flex_none().number_of_lines(1))
                        .child(
                            text(dir)
                                .flex_1()
                                .min_w(px(0.0))
                                .number_of_lines(1)
                                .text_overflow(nsh_core::EllipsizeMode::Tail)
                                .text_size(move || px(look::small()))
                                .text_color(p.faint),
                        )
                        .child(
                            text(line_counts(change.lines.as_ref()))
                                .text_size(move || px(look::small()))
                                .text_color(p.faint),
                        ),
                );
            }
            let close_wb = wb.clone();
            view()
                .flex_1()
                .relative()
                // Below the commit's head row rather than under it.
                .child(
                    scroll().flex_1().mt(px(detail_head_height())).child(
                        view()
                            .test_id("git-detail")
                            .child(message)
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .px(px(look::PANE_PAD_X))
                                    .pt(px(look::GAP_4))
                                    .gap(px(look::GAP_4))
                                    .child(
                                        text("Changed")
                                            .text_size(move || px(look::group_heading()))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.muted),
                                    )
                                    .child(
                                        text(info.files.len().to_string())
                                            .text_size(move || px(look::small()))
                                            .text_color(p.faint),
                                    ),
                            )
                            .child(files),
                    ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .absolute()
                        .top(px(0.0))
                        .left(px(0.0))
                        .right(px(0.0))
                        .bg(look::bar_bg(false))
                        .h(px(detail_head_height()))
                        .gap(px(look::GAP_8))
                        .px(px(look::PANE_PAD_X))
                        .child(
                            text(info.sha[..7.min(info.sha.len())].to_string())
                                .font_family(look::mono_family)
                                .text_size(move || px(look::small()))
                                .text_color(p.accent),
                        )
                        .child(
                            text(face.who)
                                .text_size(move || px(look::small()))
                                .number_of_lines(1),
                        )
                        .child(
                            text(logic::when(info.time_ms))
                                .text_size(move || px(look::small()))
                                .text_color(p.faint),
                        )
                        .child(view().flex_1())
                        .child(
                            crate::look::close_button()
                                .test_id("git-detail-close")
                                .tooltip(crate::look::tip("Back to the working tree"))
                                .on_press(move || pick(&close_wb, WORKTREE.into())),
                        ),
                )
        }))
}

/// What floats over this pane: its column's icon tabs (and the row naming
/// it, when it has tools).
fn bar_over() -> f32 {
    crate::panes::bar_over(crate::panes::Tab::Left(crate::layout::LeftTab::Git))
}
