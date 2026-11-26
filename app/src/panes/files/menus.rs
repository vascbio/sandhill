//! The Files pane's buttons and pop-up menus, as today's (`view/side.rs`
//! `files_tools`, `panes/tree_actions.rs` `render_tree_menu`,
//! `render_new_menu`, `render_sort_menu`): the strip's sort, + and refresh
//! buttons, their menus under them, and the right-click menu where the
//! pointer is.

use nsh_core::prelude::*;
use sandhill_proto::ArchiveFormat;

use super::names::{NewKind, base_name, join_path};
use super::{TreeMenu, archive, duplicate, open_external, refresh, remove, reveal, set_sort};
use crate::icons::icon;
use crate::look::{self, palette};
use crate::tree::SortBy;
use crate::workbench::Workbench;

/// The Files tab's sort, new and refresh buttons, in its pane's strip.
pub fn tools(wb: &Workbench) -> View {
    let files = wb.files.clone();
    let project = wb.project;
    let (sort_files, new_files) = (files.clone(), files.clone());
    let refresh_wb = wb.clone();
    let sort = files.sort;
    let (sort_open, new_open) = (files.sort_menu, files.new_menu);
    let tools = view()
        .flex_1()
        .flex_row()
        .items_center()
        .justify_end()
        .gap(px(look::GAP_2))
        .style_when(move || project.with(Option::is_none), |s| s.hidden())
        .child(
            view().element_ref(&files.sort_button).child(
                look::icon_button("sort", false, move || sort_open.get())
                    .test_id("sort-files")
                    .tooltip(dynamic(move || {
                        look::tip(&format!("Sort by {}", sort.get().label().to_lowercase()))
                    }))
                    .on_press(move || {
                        sort_files.new_menu.set(false);
                        sort_files.sort_menu.update(|o| *o = !*o);
                    }),
            ),
        )
        .child(
            view().element_ref(&files.new_button).child(
                look::icon_button("add", false, move || new_open.get())
                    .test_id("new-item")
                    .tooltip(look::tip("New file or folder"))
                    .on_press(move || {
                        new_files.sort_menu.set(false);
                        new_files.new_menu.update(|o| *o = !*o);
                    }),
            ),
        )
        .child(
            look::icon_button("refresh", false, || false)
                .test_id("refresh-files")
                .tooltip(look::tip("Refresh"))
                .on_press(move || refresh(&refresh_wb)),
        );
    tools
        .child(sort_menu(wb))
        .child(new_menu(wb))
        .child(tree_menu(wb))
}

/// A pop-up's surface: round 12, an edge, the small text size.
fn popup() -> View {
    let p = palette();
    view()
        .p(px(look::GAP_6))
        .gap(px(look::GAP_2))
        .bg(p.bg)
        .border_1()
        .border_color(p.glass_edge)
        .rounded(px(look::RADIUS))
        .shadow_lg()
        .text_size(move || px(look::label()))
        .text_color(p.text)
        // A press inside stays inside.
        .on_press(|| {})
}

fn heading(label: String) -> View {
    view().px(px(look::GAP_8)).py(px(look::GAP_4)).child(
        text(label)
            .text_size(move || px(look::group_heading()))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(palette().muted),
    )
}

fn separator() -> View {
    view()
        .my(px(look::GAP_4))
        .h(px(0.5))
        .bg(palette().glass_edge)
}

/// One item of a pop-up menu: an icon (or the space for one), its label and
/// its keys at the right. Choosing it closes the menus.
fn item(
    wb: &Workbench,
    id: &str,
    icon_name: Option<&'static str>,
    label: &str,
    keys: &'static str,
    run: impl Fn(&Workbench) + 'static,
) -> View {
    let p = palette();
    let wb = wb.clone();
    view()
        .flex_row()
        .items_center()
        .h(move || px(look::row()))
        .px(px(look::GAP_8))
        .gap(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .cursor_pointer()
        .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
        .test_id(id)
        .on_press(move || {
            wb.files.close_menus();
            wb.main_menu.set(false);
            run(&wb);
        })
        .child(
            view()
                .w(px(look::ICON))
                .flex_none()
                .child(icon_name.map(|n| icon(n, look::ICON, p.muted))),
        )
        .child(text(label.to_string()).flex_1().number_of_lines(1))
        .child(text(keys).flex_none().text_color(p.faint))
}

fn new_icon(kind: NewKind) -> &'static str {
    match kind {
        NewKind::Folder => "folder.new",
        _ => "file.new",
    }
}

/// "New in x" and the six New items.
fn new_items(wb: &Workbench, mut menu: View, dir: String, prefix: &str) -> View {
    let name = if dir.is_empty() {
        wb.project_path()
            .map(|p| base_name(&p).to_string())
            .unwrap_or_default()
    } else {
        base_name(&dir).to_string()
    };
    menu = menu.child(heading(format!("New in {name}")));
    for kind in NewKind::ALL {
        let dir = dir.clone();
        menu = menu.child(item(
            wb,
            &format!("{prefix}-{kind:?}"),
            Some(new_icon(kind)),
            &format!("{}…", kind.label()),
            kind.keys(),
            move |wb| super::start_new(wb, kind, Some(dir.clone())),
        ));
    }
    menu
}

/// Places a menu under one of the strip's buttons; a press outside it (or
/// on its button again) or Escape closes it.
fn under(button: &ElementRef, open: Signal<bool>, body: View) -> Overlay {
    on_key("escape", move |_| open.set(false));
    let anchor = *button;
    overlay()
        .anchor(&anchor)
        .placement(Placement::Bottom)
        .align(Align::End)
        .offset(px(look::GAP_4))
        .on_press_outside(move |_: &Point<Points>| open.set(false))
        .child(body)
}

/// The + menu: "New in" the selected folder.
fn new_menu(wb: &Workbench) -> AnyElement {
    let open = wb.files.new_menu;
    let wb = wb.clone();
    when(
        move || open.get(),
        move || {
            let dir = super::target_dir(&wb);
            let menu = new_items(&wb, popup().min_w(px(250.0)), dir, "nm");
            under(&wb.files.new_button, open, menu)
        },
    )
    .into_element()
}

/// The sort menu: by name, size or date modified, with a check by the one
/// in use.
fn sort_menu(wb: &Workbench) -> AnyElement {
    let open = wb.files.sort_menu;
    let wb = wb.clone();
    when(
        move || open.get(),
        move || {
            let current = wb.files.sort.get_untracked();
            let mut menu = popup()
                .min_w(px(240.0))
                .child(heading("Sort files by".into()));
            for by in SortBy::ALL {
                menu = menu.child(item(
                    &wb,
                    &format!("sort-{}", by.key()),
                    (by == current).then_some("check"),
                    by.label(),
                    by.order(),
                    move |wb| set_sort(wb, by),
                ));
            }
            under(&wb.files.sort_button, open, menu)
        },
    )
    .into_element()
}

/// The right-click menu, where it was opened.
fn tree_menu(wb: &Workbench) -> AnyElement {
    let menu = wb.files.menu;
    let wb = wb.clone();
    dynamic(move || {
        let shown = menu.get()?;
        let at = shown.at;
        let body = tree_menu_body(&wb, &shown)?;
        on_key("escape", move |_| menu.set(None));
        Some(
            overlay()
                .anchor_point(move || at)
                .placement(Placement::Bottom)
                .align(Align::Start)
                .on_press_outside(move |_: &Point<Points>| menu.set(None))
                .child(body),
        )
    })
    .into_element()
}

fn tree_menu_body(wb: &Workbench, menu: &TreeMenu) -> Option<View> {
    let project = wb.project_path()?;
    let rel = menu.rel.clone();
    let dir = menu.dir;
    let path = join_path(&project, &rel);
    let local = wb.host == sandhill_link::LOCAL;
    let mut body = view().gap(px(look::GAP_2));
    if !dir {
        if !crate::notebook::is_binary(&rel) {
            let r = rel.clone();
            body = body.child(item(
                wb,
                "tm-open",
                None,
                "Open in Sandhill",
                "",
                move |wb| wb.open_file(r.clone()),
            ));
            let history = rel.clone();
            body = body.child(item(
                wb,
                "tm-history",
                Some("history"),
                "File History…",
                "",
                move |wb| crate::editor::history::open(wb, &history),
            ));
        }
        let external = path.clone();
        body = body.child(item(
            wb,
            "tm-open-external",
            None,
            if local {
                "Open with Default App"
            } else {
                "Download to This Mac and Open"
            },
            "",
            move |wb| open_external(wb, external.clone()),
        ));
        if crate::panes::bottom::jobs::is_job_script(&rel) {
            let job = path.clone();
            body = body.child(item(wb, "tm-job", None, "Run as job", "", move |wb| {
                wb.bottom.jobs.start(
                    wb,
                    sandhill_proto::JobSpec {
                        path: Some(job.clone()),
                        command: None,
                    },
                )
            }));
        }
        body = body.child(separator());
    }
    // Keep actions for this item in the first view of the menu. The longer
    // lists of archive and New commands can scroll below them.
    {
        let r = rel.clone();
        body = body.child(item(
            wb,
            "tm-rename",
            Some("edit.rename"),
            "Rename…",
            "↩",
            move |wb| super::start_rename(wb, r.clone(), dir),
        ));
        let r = rel.clone();
        body = body.child(item(wb, "tm-dup", None, "Duplicate", "", move |wb| {
            duplicate(wb, r.clone(), dir)
        }));
    }
    if local {
        let at = path.clone();
        body = body.child(item(
            wb,
            "tm-reveal",
            Some("folder"),
            "Reveal in Finder",
            "",
            move |wb| reveal(wb, at.clone()),
        ));
    }
    if !local && !dir {
        let at = path.clone();
        body = body.child(item(
            wb,
            "tm-download",
            Some("doc.download"),
            "Download to this Mac…",
            "",
            move |wb| super::download::download(wb, at.clone(), false),
        ));
    }
    {
        let at = path.clone();
        body = body.child(item(
            wb,
            "tm-copy",
            Some("edit.copy"),
            "Copy path",
            "⌥⌘C",
            move |_| {
                drop(set_clipboard(at.clone()));
            },
        ));
    }
    body = body.child(separator());
    let r = rel.clone();
    body = body.child(item(
        wb,
        "tm-delete",
        Some("delete"),
        if local { "Move to Trash" } else { "Delete…" },
        "⌘⌫",
        move |wb| remove(wb, r.clone()),
    ));
    body = body.child(separator());
    {
        let lower = rel.to_ascii_lowercase();
        let tarball = [".tar.gz", ".tgz"].iter().any(|e| lower.ends_with(e));
        let zipped = lower.ends_with(".zip");
        let gzipped = [".gz", ".tgz", ".bgz"].iter().any(|e| lower.ends_with(e));
        if !dir && (zipped || gzipped) {
            let r = rel.clone();
            body = body.child(item(
                wb,
                "tm-extract",
                None,
                if zipped || tarball {
                    "Extract Here"
                } else {
                    "Decompress Here"
                },
                "",
                move |wb| archive::archive(wb, r.clone(), None),
            ));
        }
        // An archive is offered extraction only: packing it again gains
        // nothing.
        let mut formats = Vec::new();
        if dir || !(zipped || gzipped) {
            formats.push(("tm-zip", "Compress to .zip", ArchiveFormat::Zip));
            formats.push((
                "tm-gzip",
                if dir {
                    "Compress to .tar.gz"
                } else {
                    "Compress to .gz"
                },
                ArchiveFormat::Gzip,
            ));
            // bgzip packs one file.
            if !dir {
                formats.push(("tm-bgzip", "Compress to .gz (bgzip)", ArchiveFormat::Bgzip));
            }
        }
        for (id, label, format) in formats {
            let r = rel.clone();
            body = body.child(item(wb, id, None, label, "", move |wb| {
                archive::archive(wb, r.clone(), Some(format))
            }));
        }
    }
    let folder = if dir {
        rel.clone()
    } else {
        rel.rsplit_once('/')
            .map(|(d, _)| d.to_string())
            .unwrap_or_default()
    };
    body = new_items(wb, body.child(separator()), folder, "tm-new");
    Some(
        popup().min_w(px(250.0)).child(
            scroll()
                .test_id("files-row-menu")
                .max_h(px(420.0 - 2.0 * look::GAP_6))
                .child(body),
        ),
    )
}
