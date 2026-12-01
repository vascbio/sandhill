//! The title bar's `+` list (stage 3 of
//! `docs/design/done/welcome-to-main-window-plan.md`, drawn in
//! `docs/design/ui/welcome-move/`): a menu on the floating surface under
//! `+`, 380 wide, with Recent's projects (the tables explored first, then
//! Pinned, Open, Running and Opened before) but those open on the device in
//! front, which are its capsules; then Start an Analysis… (the device's
//! Start tab) and Open Folder… ⌘O. Its rows only open (question 432): pin,
//! ⋯, × and Delete stay on the Start page. A row on another device brings
//! that device to the front. ↑ and ↓ move, Return opens, Escape or a press
//! outside closes it.

use nsh_core::prelude::*;

use super::projects::{self, PlusRow};
use super::{Welcome, host_label};
use crate::icons::{icon, picture};
use crate::look::motion::Moves as _;
use crate::look::{self, palette};
use crate::shell::Shell;

/// About ten rows show; more scroll.
const ROWS_SHOWN: f32 = 10.0;
const WIDTH: f32 = 380.0;

/// What the list offers, in order.
#[derive(Clone, Debug, PartialEq)]
enum Item {
    Row(PlusRow),
    Start,
    Open,
}

/// The `+` list of the title bar showing `front`'s projects, under `anchor`
/// (its `+`), while `here` (the title bar in front).
pub fn list(
    shell: &Shell,
    front: &str,
    anchor: ElementRef,
    here: impl Fn() -> bool + 'static,
) -> AnyElement {
    let open = shell.plus;
    let front = front.to_string();
    let shell = shell.clone();
    when(
        move || open.get() && here(),
        move || {
            let w = Welcome::start_view();
            let items = {
                let (w, front) = (w.clone(), front.clone());
                computed(move || {
                    let mut items: Vec<Item> = projects::plus_rows(&w, &front)
                        .into_iter()
                        .map(Item::Row)
                        .collect();
                    items.push(Item::Start);
                    items.push(Item::Open);
                    items
                })
            };
            // The row the keys moved to; none until they do.
            let picked = signal(None::<usize>);
            let act = {
                let (shell, front) = (shell.clone(), front.clone());
                move |item: Item| {
                    shell.plus.set(false);
                    act_on(&front, item);
                }
            };
            on_key("escape", move |_| open.set(false));
            on_key("down", move |_| {
                let last = items.with_untracked(Vec::len).saturating_sub(1);
                picked.update(|p| *p = Some(p.map_or(0, |i| (i + 1).min(last))));
            });
            on_key("up", move |_| {
                picked.update(|p| *p = Some(p.map_or(0, |i| i.saturating_sub(1))));
            });
            {
                let act = act.clone();
                on_key("enter", move |_| {
                    let item = picked
                        .get_untracked()
                        .and_then(|i| items.with_untracked(|items| items.get(i).cloned()));
                    if let Some(item) = item {
                        act(item);
                    }
                });
            }
            let front = front.clone();
            overlay()
                .anchor(&anchor)
                .placement(Placement::Bottom)
                .align(Align::Start)
                .offset(px(look::GAP_4))
                .on_press_outside(move |_: &Point<Points>| open.set(false))
                .child(
                    look::menu()
                        .pops_in()
                        .w(px(WIDTH))
                        .test_id("plus-list")
                        .on_press(|| {})
                        .child(dynamic(move || {
                            body(&items.get(), picked.get(), &front, act.clone())
                        })),
                )
        },
    )
    .into_element()
}

/// A row's press, Return on it, or one of the two actions.
fn act_on(front: &str, item: Item) {
    match item {
        // A table explored opens as its session; a project as from Recent,
        // its device coming to the front.
        Item::Row(row) if row.table => crate::quick::welcome::open_quick(row.path, None),
        Item::Row(row) => Welcome::start_view().open_row(row.host, row.path),
        Item::Start => super::start_page::start_an_analysis(front),
        Item::Open => super::start_page::open_folder(front),
    }
}

fn body(
    items: &[Item],
    picked: Option<usize>,
    front: &str,
    act: impl Fn(Item) + Clone + 'static,
) -> View {
    let mut rows = view().gap(px(look::GAP_2));
    let mut actions = view().gap(px(look::GAP_2));
    let mut any_row = false;
    for (i, item) in items.iter().enumerate() {
        let on = picked == Some(i);
        let (act, pressed) = (act.clone(), item.clone());
        match item {
            Item::Row(row) => {
                any_row = true;
                rows = rows.child(row_view(row, front, on).on_press(move || act(pressed.clone())));
            }
            Item::Start => {
                actions = actions.child(
                    look::menu_row(Some("plan"), "Start an Analysis…", None, on)
                        .test_id("plus-start")
                        .on_press(move || act(pressed.clone())),
                );
            }
            Item::Open => {
                actions = actions.child(
                    look::menu_row(Some("folder"), "Open Folder…", Some("⌘O"), on)
                        .test_id("plus-open-folder")
                        .on_press(move || act(pressed.clone())),
                );
            }
        }
    }
    let mut list = view();
    if any_row {
        list = list
            .child(look::menu_heading("Recent"))
            .child(
                scroll()
                    .max_h(move || px(ROWS_SHOWN * look::row()))
                    .test_id("plus-rows")
                    .child(rows),
            )
            .child(look::menu_separator());
    }
    list.child(actions)
}

/// A project's (or table's) row: its picture, its name, its device when it
/// isn't the one in front, and its live words at the right.
fn row_view(row: &PlusRow, front: &str, picked: bool) -> View {
    let p = palette();
    let lead = if row.table {
        icon("table", look::icon, p.muted).into_element()
    } else {
        picture(&projects::project_icon(&row.host, &row.path), look::icon).into_element()
    };
    let mut line = view()
        .flex_row()
        .items_center()
        .gap(move || px(look::icon_gap()))
        .min_h(move || px(look::row()))
        .px(px(look::GAP_6))
        .rounded(px(look::CONTROL_RADIUS))
        .cursor_pointer()
        .hover(move |s| s.bg(p.ink(look::MENU_TINT)))
        .role(AccessibilityRole::Menuitem)
        .label(row.name.clone())
        .test_id(&format!("plus-row-{}", row.path))
        .child(
            view()
                .size(move || px(look::icon()))
                .flex_none()
                .child(lead),
        )
        .child(
            text(row.name.clone())
                .font_weight(FontWeight::MEDIUM)
                .number_of_lines(1)
                .flex_shrink(1.0)
                .min_w(px(0.0)),
        );
    if row.host != front {
        line = line.child(
            text(host_label(&row.host))
                .text_size(move || px(look::small()))
                .text_color(p.muted)
                .number_of_lines(1)
                .flex_shrink(1.0)
                .min_w(px(0.0)),
        );
    }
    line = line.child(view().flex_1()).child(
        view()
            .flex_row()
            .items_center()
            .flex_none()
            .gap(px(look::GAP_4))
            .child(row.waiting.then(|| look::dot(p.warn)))
            .child(
                text(row.words.clone())
                    .text_size(move || px(look::small()))
                    .text_color(p.muted),
            ),
    );
    if picked {
        line = line.bg(p.ink(look::MENU_TINT));
    }
    line
}
