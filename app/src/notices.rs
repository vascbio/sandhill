//! Problems, short notices and compress or extract progress in a small
//! stack over the bottom right pane, the newest at the bottom: a problem
//! stays until its × is pressed, a notice goes after five seconds, and a
//! progress card until its task ends (`docs/decisions/window.md`, Juanjose,
//! 2026-11-23). A straight port of today's `app/src/view/notices.rs`.

use std::cell::Cell;
use std::time::Duration;

use nsh_core::prelude::*;

use crate::layout::{Panel, RightTab};
use crate::look::motion::Moves as _;
use crate::look::{self, palette};
use crate::panes::files::archive::{self, ArchiveTask};
use crate::panes::signal::copy::{self as tracks_copy, CopyTask};
use crate::workbench::Workbench;

/// How long a notice shows before it fades.
pub const NOTICE_TIME: Duration = Duration::from_secs(5);
/// How long it takes to fade.
const FADE_TIME: Duration = Duration::from_millis(200);
/// The stack's width, as today's.
const WIDTH: f32 = 340.0;

thread_local! {
    /// One count for every kind of card, so the newest is always last.
    static NEXT: Cell<u64> = const { Cell::new(1) };
}

/// One card in the stack.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: u64,
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// Something that failed or was refused: until ×.
    Problem(String),
    /// Something done or worth knowing: for [`NOTICE_TIME`].
    Notice { text: String, fading: bool },
    /// A compression or extraction under way: until it ends.
    Archive(ArchiveTask),
    /// The Signal's Copy the Tracks to This Mac under way: until it ends.
    Copy(CopyTask),
}

/// The stack's cards, oldest first. Kept apart from the signal so the
/// rules can be tested without the engine.
fn push(items: &mut Vec<Item>, kind: Kind) -> u64 {
    let id = NEXT.with(|n| {
        let id = n.get();
        n.set(id + 1);
        id
    });
    items.push(Item { id, kind });
    id
}

fn remove(items: &mut Vec<Item>, id: u64) {
    items.retain(|i| i.id != id);
}

fn archive_mut(items: &mut [Item], id: u64) -> Option<&mut ArchiveTask> {
    items.iter_mut().find_map(|i| match &mut i.kind {
        Kind::Archive(task) if i.id == id => Some(task),
        _ => None,
    })
}

/// Starts a notice's fade: false when it is gone already.
fn fade(items: &mut [Item], id: u64) -> bool {
    items.iter_mut().any(|i| match &mut i.kind {
        Kind::Notice { fading, .. } if i.id == id => {
            *fading = true;
            true
        }
        _ => false,
    })
}

/// The window's stack (`wb.notice`). It copies like a signal, so work
/// running after its button has gone can still post to it.
#[derive(Clone, Copy)]
pub struct Notices {
    items: Signal<Vec<Item>>,
    /// The window's owner: a notice's timer lives as long as the window,
    /// not as long as the menu item or button that posted it.
    owner: Owner,
    scroll: ElementRef,
}

impl Default for Notices {
    fn default() -> Self {
        Self::new()
    }
}

impl Notices {
    /// Made under the window's owner.
    pub fn new() -> Self {
        Self {
            items: signal(Vec::new()),
            owner: Owner::current(),
            scroll: element_ref(),
        }
    }

    /// What failed or was refused, kept until its × is pressed.
    pub fn problem(&self, text: impl Into<String>) {
        self.push(Kind::Problem(text.into()));
    }

    /// Something done or worth knowing, gone after a few seconds.
    pub fn notice(&self, text: impl Into<String>) {
        let id = self.push(Kind::Notice {
            text: text.into(),
            fading: false,
        });
        let items = self.items;
        self.owner.run(|| {
            spawn(async move {
                timer(NOTICE_TIME).await;
                if !items.with_untracked(|i| i.iter().any(|i| i.id == id)) {
                    return;
                }
                items.update(|i| {
                    fade(i, id);
                });
                timer(FADE_TIME).await;
                items.update(|i| remove(i, id));
            });
        });
    }

    /// A compression or extraction's card, until [`Notices::remove`]:
    /// its id.
    pub fn start_archive(&self, task: ArchiveTask) -> u64 {
        self.push(Kind::Archive(task))
    }

    /// Changes the task under way `id`, if it still is.
    pub fn update_archive(&self, id: u64, f: impl FnOnce(&mut ArchiveTask)) {
        if self.has(id) {
            self.items.update(|i| {
                if let Some(task) = archive_mut(i, id) {
                    f(task);
                }
            });
        }
    }

    /// The task under way `id`, if it still is.
    pub fn archive(&self, id: u64) -> Option<ArchiveTask> {
        self.items
            .with_untracked(|i| i.iter().find(|i| i.id == id).cloned())
            .and_then(|i| match i.kind {
                Kind::Archive(task) => Some(task),
                _ => None,
            })
    }

    /// Copy the Tracks' card, until [`Notices::remove`]: its id.
    pub fn start_copy(&self, task: CopyTask) -> u64 {
        self.push(Kind::Copy(task))
    }

    /// Changes the copy under way `id`, if it still is.
    pub fn update_copy(&self, id: u64, f: impl FnOnce(&mut CopyTask)) {
        if self.has(id) {
            self.items.update(|i| {
                if let Some(task) = i.iter_mut().find_map(|i| match &mut i.kind {
                    Kind::Copy(task) if i.id == id => Some(task),
                    _ => None,
                }) {
                    f(task);
                }
            });
        }
    }

    /// The copy under way `id`, if it still is.
    pub fn copy(&self, id: u64) -> Option<CopyTask> {
        self.items
            .with_untracked(|i| i.iter().find(|i| i.id == id).cloned())
            .and_then(|i| match i.kind {
                Kind::Copy(task) => Some(task),
                _ => None,
            })
    }

    /// The oldest task under way.
    pub fn first_archive(&self) -> Option<u64> {
        self.items.with_untracked(|i| {
            i.iter()
                .find(|i| matches!(i.kind, Kind::Archive(_)))
                .map(|i| i.id)
        })
    }

    /// A problem card shows (tracked): the project needs attention, as the
    /// device capsule and its menu mark it.
    pub fn has_problem(&self) -> bool {
        self.items
            .with(|i| i.iter().any(|i| matches!(i.kind, Kind::Problem(_))))
    }

    pub fn has(&self, id: u64) -> bool {
        self.items.with_untracked(|i| i.iter().any(|i| i.id == id))
    }

    pub fn remove(&self, id: u64) {
        if self.has(id) {
            self.items.update(|i| remove(i, id));
        }
    }

    fn push(&self, kind: Kind) -> u64 {
        let mut id = 0;
        self.items.update(|i| id = push(i, kind));
        // The newest shows when the stack is taller than its room.
        let scroll = self.scroll;
        self.owner.run(|| {
            request_animation_frame(move |_| scroll.scroll_to_end(false));
        });
        id
    }
}

/// The stack at the window's bottom right, over the panes; nothing while
/// it is empty. Only its cards take the pointer. While the AI shows it is
/// above the message box and a card over that, so that it covers neither
/// Send nor Run (Juanjose, 2026-12-25, Q1835).
pub fn stack(wb: &Workbench) -> AnyElement {
    let items = wb.notice.items;
    let scroller = wb.notice.scroll;
    let (l, foot) = (wb.layout, wb.agents.foot);
    let under = computed(move || {
        let ai = l.visible(Panel::Right) && l.right_tab.get() == RightTab::Ai;
        match foot.get() {
            tall if ai && tall > 0.0 => tall + look::GAP_8,
            _ => look::GAP_12,
        }
    });
    let wb = wb.clone();
    when(
        move || items.with(|i| !i.is_empty()),
        move || {
            let wb = wb.clone();
            view()
                .absolute()
                .top(px(0.0))
                .bottom(move || Length::from(px(under.get())))
                .right(px(look::GAP_12))
                .w(px(WIDTH))
                .max_w(relative(0.8))
                .justify_end()
                .z_index(20)
                .pointer_events(nsh_core::PointerEvents::BoxNone)
                .test_id("notices")
                .child(
                    scroll()
                        .element_ref(&scroller)
                        .max_h(relative(0.55))
                        .test_id("notices-scroll")
                        .child(view().w_full().gap(px(look::GAP_6)).child(each(
                            move || items.get(),
                            |i: &Item| i.id,
                            // Each slides up and fades in as it arrives, on a
                            // wrapper of its own, so a notice's own fade out
                            // keeps working (motion).
                            move |item, _| {
                                view()
                                    .w_full()
                                    .flex_none()
                                    .slides_up()
                                    .child(card(&wb, item))
                                    .into_element()
                            },
                        ))),
                )
        },
    )
    .into_element()
}

fn card(wb: &Workbench, item: ReadSignal<Item>) -> AnyElement {
    let p = palette();
    let Item { id, kind } = item.get_untracked();
    // The floating surface (Juanjose, 2026-11-26; the shared rules), each
    // card with a small mark of its kind.
    let surface = look::float_as(view(), look::RADIUS, look::liquid::Part::Notice)
        .flex_none()
        .w_full()
        .p(px(look::GAP_8))
        .text_size(move || px(look::small()));
    match kind {
        Kind::Problem(text) => {
            let notices = wb.notice;
            surface
                .test_id("problem-card")
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(mark("warning", p.err, "problem-mark"))
                .child(message(&text, p.err))
                .child(
                    close("dismiss-problem", "Dismiss problem")
                        .on_press(move || notices.remove(id)),
                )
                .into_element()
        }
        Kind::Notice { text, .. } => {
            let fading = move || item.with(|i| matches!(i.kind, Kind::Notice { fading: true, .. }));
            surface
                .test_id("notice-card")
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .transition_opacity()
                .duration(FADE_TIME.as_millis() as f32)
                .opacity(move || if fading() { 0.0_f32 } else { 1.0 })
                .child(mark("step.done", p.faint, "notice-mark"))
                .child(message(&text, p.muted))
                .into_element()
        }
        Kind::Archive(_) => {
            let task = move || {
                item.with(|i| match &i.kind {
                    Kind::Archive(task) => task.clone(),
                    _ => ArchiveTask::default(),
                })
            };
            archive::card(wb, surface, id, task).into_element()
        }
        Kind::Copy(_) => {
            let task = move || {
                item.with(|i| match &i.kind {
                    Kind::Copy(task) => task.clone(),
                    _ => CopyTask::default(),
                })
            };
            tracks_copy::progress_card(surface, wb.notice, id, task).into_element()
        }
    }
}

/// A card's mark of its kind: a problem's warning in the error colour, a
/// notice's tick, an archive's folder, faint.
pub fn mark(name: &str, color: AdaptiveColor, id: &str) -> View {
    view()
        .flex_none()
        .test_id(id)
        .child(crate::icons::icon(name, look::icon, color))
}

/// Up to three lines, the whole on hover.
fn message(words: &str, color: AdaptiveColor) -> View {
    view()
        .flex_1()
        .min_w(px(0.0))
        .tooltip(look::tip(words))
        .child(text(words.to_string()).text_color(color).number_of_lines(3))
}

/// A card's ×: the one close button (`look::close_button`).
pub fn close(test_id: &str, label: &str) -> View {
    look::close_button()
        .tooltip(look::tip(label))
        .test_id(test_id)
}

#[cfg(test)]
mod tests {
    use super::{Kind, archive_mut, fade, push, remove};
    use crate::panes::files::archive::ArchiveTask;

    fn notice(text: &str) -> Kind {
        Kind::Notice {
            text: text.into(),
            fading: false,
        }
    }

    #[test]
    fn cards_stack_in_order_and_only_the_card_that_ended_goes() {
        let mut items = Vec::new();
        let first = push(&mut items, Kind::Problem("First problem".into()));
        let progress = push(
            &mut items,
            Kind::Archive(ArchiveTask {
                label: "Compressing counts.csv".into(),
                ..ArchiveTask::default()
            }),
        );
        let second = push(&mut items, notice("Copied"));
        let third = push(&mut items, Kind::Problem("Second problem".into()));

        // The newest is last: at the bottom of the stack.
        assert_eq!(
            items.iter().map(|i| i.id).collect::<Vec<_>>(),
            [first, progress, second, third]
        );
        archive_mut(&mut items, progress).unwrap().done = 10;
        assert!(archive_mut(&mut items, second).is_none());
        remove(&mut items, second);
        assert_eq!(archive_mut(&mut items, progress).unwrap().done, 10);
        remove(&mut items, progress);
        assert_eq!(
            items.iter().map(|i| i.id).collect::<Vec<_>>(),
            [first, third]
        );
    }

    #[test]
    fn only_a_notice_fades() {
        let mut items = Vec::new();
        let problem = push(&mut items, Kind::Problem("Saving failed".into()));
        let note = push(&mut items, notice("Saved"));
        assert!(!fade(&mut items, problem), "a problem stays until ×");
        assert!(fade(&mut items, note));
        assert_eq!(
            items[1].kind,
            Kind::Notice {
                text: "Saved".into(),
                fading: true
            }
        );
        remove(&mut items, note);
        assert!(!fade(&mut items, note), "a dismissed card is gone");
        assert_eq!(items[0].kind, Kind::Problem("Saving failed".into()));
    }
}
