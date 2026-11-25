//! The Files pane: the project's folders and files as a tree, a straight
//! port of `app/src/view/side.rs` under the pane's floating strip (rows 28 high, 8 + 16 per level, one
//! guide line per level, a chevron and folder icon, file icons and sizes).

use nsh_core::prelude::*;
use sandhill_proto::EntryKind;

use crate::icons::{file_icon, folder_icon, icon, picture};
use crate::look::{self, palette};
use crate::workbench::{Folder, Workbench};

/// One visible row of the tree.
#[derive(Clone, PartialEq)]
struct Row {
    rel: String,
    name: String,
    depth: usize,
    dir: bool,
    size: u64,
    open: bool,
}

fn indent(depth: usize) -> f32 {
    8.0 + 16.0 * depth as f32
}

/// The rows to show: open folders' contents under them.
fn rows(wb: &Workbench) -> Vec<Row> {
    let folders = wb.folders.get();
    let open = wb.open_folders.get();
    let mut out = Vec::new();
    fn walk(
        rel: &str,
        depth: usize,
        folders: &std::collections::HashMap<String, Folder>,
        open: &std::collections::HashSet<String>,
        out: &mut Vec<Row>,
    ) {
        let Some(Folder::Ready(entries)) = folders.get(rel) else {
            return;
        };
        for e in entries {
            let child = if rel.is_empty() {
                e.name.clone()
            } else {
                format!("{rel}/{}", e.name)
            };
            let dir = e.kind == EntryKind::Dir;
            let is_open = dir && open.contains(&child);
            out.push(Row {
                rel: child.clone(),
                name: e.name.clone(),
                depth,
                dir,
                size: e.size,
                open: is_open,
            });
            if is_open {
                walk(&child, depth + 1, folders, open, out);
            }
        }
    }
    walk("", 0, &folders, &open, &mut out);
    out
}

pub fn files_pane(wb: &Workbench) -> View {
    let p = palette();
    let list_wb = wb.clone();
    let rows_wb = wb.clone();
    let root = wb.folders;
    view().flex_1().relative().child(
        scroll().flex_1().child(
            view()
                .px(px(4.0))
                .pt(px(look::strip() + look::PANE_PAD_Y))
                .pb(px(8.0))
                .child(each(
                    move || rows(&rows_wb),
                    |r: &Row| r.rel.clone(),
                    move |row, _| tree_row(&list_wb, row),
                ))
                .child(dynamic(move || {
                    let message = root.with(|f| match f.get("") {
                        Some(Folder::Loading) => Some("Loading…".to_string()),
                        Some(Folder::Failed(e)) => Some(e.clone()),
                        Some(Folder::Ready(e)) if e.is_empty() => {
                            Some("This folder is empty".into())
                        }
                        _ => None,
                    });
                    message.map(|m| {
                        text(m)
                            .px(px(8.0))
                            .text_size(px(look::small()))
                            .text_color(p.faint)
                    })
                })),
        ),
    )
}

fn tree_row(wb: &Workbench, row: ReadSignal<Row>) -> View {
    let p = palette();
    let r = row.get_untracked();
    let x = indent(r.depth);
    let wb_press = wb.clone();
    let wb_menu = wb.clone();
    let open_file = wb.open_file;
    let rel = r.rel.clone();
    let active = computed(move || open_file.with(|f| f.as_deref() == Some(rel.as_str())));
    let mut line = view()
        .relative()
        .flex_row()
        .items_center()
        .h(px(look::row()))
        .pl(px(x))
        .pr(px(look::GAP_8))
        .gap(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .bg(move || {
            if active.get() {
                p.accent_a(0.2)
            } else {
                AdaptiveColor::new(transparent_black(), transparent_black())
            }
        })
        .hover(move |s| s.bg(p.ink(7.0)))
        .on_press(move || {
            let r = row.get_untracked();
            if r.dir {
                wb_press.toggle_folder(&r.rel);
            } else {
                wb_press.open_file(r.rel.clone());
            }
        })
        // A file's right-click: its history (today's Files menu has more).
        .on_context_menu(move |e: &nsh_core::ContextMenuEvent| {
            let r = row.get_untracked();
            if r.dir {
                return;
            }
            let wb = wb_menu.clone();
            let items = vec![
                nsh_core::element::desktop::MenuItem::new("File History…")
                    .on_select(move || crate::editor::history::open(&wb, &r.rel)),
            ];
            let shown = nsh_core::element::desktop::popup_menu_at(items, e.page_position);
            spawn(async move {
                let _ = shown.await;
            });
        });
    // One guide line per ancestor level.
    for level in 0..r.depth {
        line = line.child(
            view()
                .absolute()
                .top(px(0.0))
                .bottom(px(0.0))
                .left(px(indent(level) + 6.5))
                .w(px(1.0))
                .bg(p.ink(12.0)),
        );
    }
    if r.dir {
        line.child(dynamic(move || {
            let open = row.with(|r| r.open);
            icon(
                if open {
                    "chevron.down"
                } else {
                    "chevron.right"
                },
                look::ICON,
                p.faint,
            )
        }))
        .child(picture(&folder_icon(&r.name), look::ICON))
        .child(text(r.name.clone()).flex_1().number_of_lines(1))
    } else {
        line.child(view().w(px(look::ICON)).flex_shrink_0())
            .child(picture(&file_icon(&r.rel), look::ICON))
            .child(
                text(r.name.clone())
                    .flex_1()
                    .number_of_lines(1)
                    .text_overflow(nsh_core::EllipsizeMode::Tail),
            )
            .child(
                text(format_bytes(r.size))
                    .text_size(px(look::small()))
                    .text_color(p.faint),
            )
    }
}

/// Sizes as the tree writes them (`app/src/panes/machine.rs`): 1024s,
/// one decimal from GB under 10.
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000. && unit < UNITS.len() - 1 {
        value /= 1024.;
        unit += 1;
    }
    if unit >= 3 && value < 10. {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.0} {}", UNITS[unit])
    }
}
