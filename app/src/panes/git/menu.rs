//! The Git pane's menus (`app/src/git/pane/menu.rs`): branches and tags,
//! merge and rebase, stash, More, and the commit button's.

use nsh_core::prelude::*;
use sandhill_proto::{GitAction, GitFile};

use super::logic::{mergeable, remote_only, staged_files, unstaged_files};
use super::{GitAsk, GitMenu, GitPrompt, act, asks, commit, pull, stage, unstage};
use crate::icons::icon;
use crate::look::{self, palette};
use crate::workbench::Workbench;

pub(super) fn toggle(wb: &Workbench, menu: GitMenu) {
    let now = wb.git.menu.get_untracked();
    let same_family = now == Some(menu)
        || (menu == GitMenu::Branches && matches!(now, Some(GitMenu::Merge | GitMenu::Rebase)));
    wb.git.menu.set(if same_family { None } else { Some(menu) });
}

type Run = Box<dyn Fn()>;

/// The menu open, under (or, for the commit button's, over) what opened it.
pub(super) fn menu(wb: &Workbench) -> AnyElement {
    let wb = wb.clone();
    let open = wb.git.menu;
    dynamic(move || {
        let menu = open.get()?;
        let anchors = wb.git.anchors;
        let anchor = match menu {
            GitMenu::Branches | GitMenu::Merge | GitMenu::Rebase => anchors.branch,
            GitMenu::Stash => anchors.stash,
            GitMenu::More => anchors.more,
            GitMenu::Commit => anchors.commit,
        };
        let left = matches!(menu, GitMenu::Branches | GitMenu::Merge | GitMenu::Rebase);
        let up = menu == GitMenu::Commit;
        on_key("escape", move |_| open.set(None));
        Some(
            overlay()
                .anchor(&anchor)
                .placement(if up {
                    Placement::Top
                } else {
                    Placement::Bottom
                })
                .align(if left { Align::Start } else { Align::End })
                .offset(px(look::GAP_4))
                .on_press_outside(move |_: &Point<Points>| open.set(None))
                .child(body(&wb, menu)),
        )
    })
    .into_element()
}

fn body(wb: &Workbench, menu: GitMenu) -> View {
    let p = palette();
    let status = wb.git.status.get_untracked().unwrap_or_default();
    let open = wb.git.menu;
    let heading = |s: String| {
        text(s)
            .px(px(look::GAP_8))
            .pt(px(look::GAP_4))
            .pb(px(look::GAP_2))
            .text_size(move || px(look::group_heading()))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.muted)
            .into_element()
    };
    let sep = || {
        view()
            .my(px(look::GAP_4))
            .h(px(0.5))
            .bg(p.glass_edge)
            .into_element()
    };
    let mut n = 0usize;
    let mut item = |icon_name: &'static str, label: String, on: bool, run: Run| {
        n += 1;
        let row = view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_4))
            .px(px(look::GAP_8))
            .h(move || px(look::row()))
            .rounded(px(look::CONTROL_RADIUS))
            .test_id(&format!("git-menu-{n}"))
            .role(AccessibilityRole::Menuitem)
            .label(label.clone())
            .child(icon(icon_name, look::ICON, p.muted))
            .child(text(label).number_of_lines(1));
        if on {
            row.cursor_pointer()
                .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
                .on_press(move || {
                    open.set(None);
                    run();
                })
                .into_element()
        } else {
            row.opacity(0.4).into_element()
        }
    };
    let mut rows: Vec<AnyElement> = Vec::new();
    let branch = status.branch.clone();
    let into = branch.clone().unwrap_or_else(|| "HEAD".into());
    let unstaged: Vec<GitFile> = unstaged_files(&status).into_iter().cloned().collect();
    let staged_any = !staged_files(&status).is_empty();
    let busy_state = status.state.is_some();
    let switch = |wb: &Workbench, name: String| -> Run {
        let wb = wb.clone();
        Box::new(move || {
            act(
                &wb,
                GitAction::Switch {
                    branch: name.clone(),
                },
                "switch",
                format!("Could not switch to {name}"),
                None,
            )
        })
    };
    match menu {
        GitMenu::Branches => {
            rows.push(heading("Branches".into()));
            for b in &status.branches {
                let current = Some(b) == branch.as_ref();
                rows.push(item(
                    if current { "check" } else { "git.branch" },
                    b.clone(),
                    !current,
                    switch(wb, b.clone()),
                ));
            }
            let remote = remote_only(&status);
            if !remote.is_empty() {
                rows.push(sep());
                rows.push(heading("On the remote".into()));
                for b in remote {
                    rows.push(item("globe", b.clone(), true, switch(wb, b)));
                }
            }
            rows.push(sep());
            let w = wb.clone();
            rows.push(item(
                "add",
                "New branch…".into(),
                true,
                Box::new(move || asks::ask_text(&w, GitPrompt::NewBranch)),
            ));
            let can_merge = branch.is_some() && !mergeable(&status).is_empty() && !busy_state;
            // These two open the next menu, so they set it after closing.
            let (m1, m2) = (open, open);
            rows.push(item(
                "git.branch",
                format!("Merge into {into}…"),
                can_merge,
                Box::new(move || m1.set(Some(GitMenu::Merge))),
            ));
            rows.push(item(
                "git.branch",
                format!("Rebase {into} onto…"),
                can_merge,
                Box::new(move || m2.set(Some(GitMenu::Rebase))),
            ));
            rows.push(sep());
            rows.push(heading("Tags".into()));
            for t in status.tags.iter().take(12) {
                let (ask, name) = (wb.git.ask, t.clone());
                rows.push(item(
                    "git.tag",
                    t.clone(),
                    true,
                    Box::new(move || ask.set(Some(GitAsk::Tag(name.clone())))),
                ));
            }
            let w = wb.clone();
            rows.push(item(
                "add",
                "New tag…".into(),
                status.head.is_some(),
                Box::new(move || asks::ask_text(&w, GitPrompt::NewTag)),
            ));
        }
        GitMenu::Merge | GitMenu::Rebase => {
            let merge = menu == GitMenu::Merge;
            rows.push(heading(if merge {
                format!("Merge into {into}")
            } else {
                format!("Rebase {into} onto")
            }));
            for b in mergeable(&status) {
                let remote = status.remote_branches.contains(&b);
                let (ask, name) = (wb.git.ask, b.clone());
                rows.push(item(
                    if remote { "globe" } else { "git.branch" },
                    b,
                    true,
                    Box::new(move || {
                        ask.set(Some(if merge {
                            GitAsk::Merge(name.clone())
                        } else {
                            GitAsk::Rebase(name.clone())
                        }))
                    }),
                ));
            }
        }
        GitMenu::Stash => {
            let w = wb.clone();
            rows.push(item(
                "git.stash",
                "Stash changes…".into(),
                !status.files.is_empty(),
                Box::new(move || asks::ask_text(&w, GitPrompt::Stash)),
            ));
            let w = wb.clone();
            rows.push(item(
                "edit.undo",
                if status.stashes > 0 {
                    format!("Bring back the last stash ({} kept)", status.stashes)
                } else {
                    "Bring back the last stash".into()
                },
                status.stashes > 0,
                Box::new(move || {
                    act(
                        &w,
                        GitAction::StashPop,
                        "stash_pop",
                        "Could not bring the stash back",
                        None,
                    )
                }),
            ));
        }
        GitMenu::More => {
            let w = wb.clone();
            rows.push(item(
                "git.pull",
                "Pull, with my commits on top".into(),
                status.upstream.is_some() && !busy_state,
                Box::new(move || pull(&w, true)),
            ));
            let w = wb.clone();
            rows.push(item(
                "sort",
                "Squash or reorder commits…".into(),
                status.head.is_some() && branch.is_some() && !busy_state,
                Box::new(move || super::rewrite::open(&w)),
            ));
            rows.push(sep());
            let (w, to_stage) = (wb.clone(), unstaged.clone());
            rows.push(item(
                "add",
                "Stage all".into(),
                !unstaged.is_empty(),
                Box::new(move || stage(&w, to_stage.clone(), true)),
            ));
            let w = wb.clone();
            rows.push(item(
                "close",
                "Unstage all".into(),
                staged_any,
                Box::new(move || unstage(&w, Vec::new())),
            ));
            let to_discard: Vec<String> = unstaged
                .iter()
                .filter(|f| !f.conflict)
                .map(|f| f.path.clone())
                .collect();
            let fresh = unstaged.iter().all(|f| f.unstaged.as_deref() == Some("?"));
            let ask = wb.git.ask;
            rows.push(item(
                "delete",
                "Throw away all unstaged changes…".into(),
                !to_discard.is_empty(),
                Box::new(move || ask.set(Some(GitAsk::Discard(to_discard.clone(), fresh)))),
            ));
            rows.push(sep());
            let w = wb.clone();
            rows.push(item(
                "refresh",
                "Read again".into(),
                true,
                Box::new(move || {
                    w.git.log.refs.borrow_mut().take();
                    super::read_status(&w)
                }),
            ));
        }
        GitMenu::Commit => {
            let git = &wb.git;
            let typed = git.summary.with_untracked(|s| !s.trim().is_empty());
            let amend = git.amend.get_untracked();
            let can = amend || staged_any || status.state.as_deref() == Some("merging");
            let w = wb.clone();
            rows.push(item(
                "git.push",
                if amend {
                    "Amend and push".into()
                } else {
                    "Commit and push".into()
                },
                typed && can,
                Box::new(move || commit(&w, Some("push"))),
            ));
            let w = wb.clone();
            rows.push(item(
                "add",
                "Stage all and commit".into(),
                typed && (staged_any || !unstaged.is_empty()),
                Box::new(move || commit(&w, Some("all"))),
            ));
        }
    }
    let mut list = view().p(px(look::GAP_4));
    for r in rows {
        list = list.child(r);
    }
    view()
        .min_w(px(220.0))
        .max_h(px(420.0))
        .rounded(px(look::RADIUS))
        .bg(p.bg)
        .border_1()
        .border_color(p.glass_edge)
        .shadow([crate::welcome::widgets::popup_shadow(false)])
        .dark(|s| s.shadow([crate::welcome::widgets::popup_shadow(true)]))
        .text_size(move || px(look::small()))
        .text_color(p.text)
        .test_id("git-menu")
        .child(scroll().child(list))
}
