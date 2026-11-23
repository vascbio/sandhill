//! Problems, short notices and archive progress over the bottom right pane.

use std::time::Duration;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::look::{self, Palette};
use crate::workbench::Workbench;

const NOTICE_TIME: Duration = Duration::from_secs(5);
const FADE_TIME: Duration = Duration::from_millis(200);
const WIDTH: f32 = 340.;

#[derive(Default)]
pub(crate) struct Notices {
    cards: Vec<(usize, Card)>,
    next_id: usize,
    scroll: ScrollHandle,
}

enum Card {
    Problem(SharedString),
    Notice {
        text: SharedString,
        outputs: Vec<String>,
        fading: bool,
    },
    Archive(ArchiveTask),
}

pub(crate) struct ArchiveTask {
    pub wire_id: String,
    pub label: String,
    pub done: u64,
    pub total: u64,
    pub cancelling: bool,
}

impl Notices {
    fn push(&mut self, card: Card) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        self.cards.push((id, card));
        self.scroll.scroll_to_bottom();
        id
    }

    pub(crate) fn start_archive(&mut self, task: ArchiveTask) -> usize {
        self.push(Card::Archive(task))
    }

    pub(crate) fn archive(&mut self, id: usize) -> Option<&mut ArchiveTask> {
        self.cards.iter_mut().find_map(|(key, card)| match card {
            Card::Archive(task) if *key == id => Some(task),
            _ => None,
        })
    }

    pub(crate) fn remove(&mut self, id: usize) {
        self.cards.retain(|(key, _)| *key != id);
    }

    pub(crate) fn last_problem(&self) -> Option<(usize, &str)> {
        self.cards.iter().rev().find_map(|(id, card)| match card {
            Card::Problem(text) => Some((*id, text.as_ref())),
            _ => None,
        })
    }
}

impl Workbench {
    pub(crate) fn post_problem(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.notices.push(Card::Problem(text.into()));
        cx.notify();
    }

    pub(crate) fn post_notice(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.post_notice_with_outputs(text, Vec::new(), cx);
    }

    pub(crate) fn post_notice_with_outputs(
        &mut self,
        text: impl Into<SharedString>,
        outputs: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        let id = self.notices.push(Card::Notice {
            text: text.into(),
            outputs,
            fading: false,
        });
        cx.spawn(async move |this, cx| {
            let executor = cx.background_executor().clone();
            executor.timer(NOTICE_TIME).await;
            let fading = this.update(cx, |this, cx| {
                if let Some((_, Card::Notice { fading, .. })) =
                    this.notices.cards.iter_mut().find(|(key, _)| *key == id)
                {
                    *fading = true;
                    cx.notify();
                    true
                } else {
                    false
                }
            });
            if !matches!(fading, Ok(true)) {
                return;
            }
            executor.timer(FADE_TIME).await;
            this.update(cx, |this, cx| {
                this.notices.remove(id);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub(super) fn render_notices(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        if self.notices.cards.is_empty() {
            return None;
        }
        let p = *Palette::get(cx);
        let mut stack = v_flex()
            .id("window-notices")
            .w_full()
            .max_h(window.viewport_size().height * 0.55)
            .gap(px(look::GAP_6))
            .overflow_y_scroll()
            .track_scroll(&self.notices.scroll);
        for (id, card) in &self.notices.cards {
            let id = *id;
            let surface = v_flex()
                .id(("window-notice", id))
                .flex_none()
                .w_full()
                .p(px(look::GAP_8))
                .rounded(px(look::RADIUS))
                .border_1()
                .border_color(p.glass_edge)
                .bg(p.bg)
                .text_size(px(look::small()))
                .occlude();
            let message = |text: &SharedString, color| {
                div()
                    .id("notice-text")
                    .min_w_0()
                    .flex_1()
                    .line_clamp(3)
                    .text_color(color)
                    .child(text.clone())
                    .tooltip({
                        let text = text.clone();
                        move |window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(text.clone())
                                .build(window, cx)
                        }
                    })
            };
            stack = match card {
                Card::Problem(text) => stack.child(
                    surface.child(
                        h_flex()
                            .gap(px(look::GAP_6))
                            .child(message(text, p.err))
                            .child(close("dismiss-problem", "Dismiss problem", &p).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.notices.remove(id);
                                    cx.notify();
                                }),
                            )),
                    ),
                ),
                Card::Notice {
                    text,
                    outputs,
                    fading,
                } => {
                    let surface = surface
                        .child(message(text, p.muted))
                        .when(!outputs.is_empty(), |d| {
                            d.child(self.render_output_actions(outputs, "render-notice", cx))
                        });
                    if *fading {
                        stack.child(surface.with_animation(
                            ("fade-notice", id),
                            Animation::new(FADE_TIME),
                            |surface, fraction| surface.opacity(1. - fraction),
                        ))
                    } else {
                        stack.child(surface)
                    }
                }
                Card::Archive(task) => {
                    let share = (task.total > 0)
                        .then(|| (task.done as f32 / task.total as f32).clamp(0., 1.));
                    stack.child(
                        surface
                            .gap(px(look::GAP_4))
                            .child(
                                h_flex()
                                    .gap(px(look::GAP_6))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .child(format!("{}…", task.label)),
                                    )
                                    .when(task.cancelling, |row| {
                                        row.child(div().text_color(p.muted).child("Stopping…"))
                                    })
                                    .when_some(share, |row, share| {
                                        row.child(
                                            div().text_color(p.muted).child(format!(
                                                "{}%",
                                                (share * 100.).floor() as u32
                                            )),
                                        )
                                    })
                                    .when(!task.cancelling, |row| {
                                        row.child(close("cancel-archive", "Cancel", &p).on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                this.cancel_archive(id, cx);
                                            }),
                                        ))
                                    }),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .h(px(look::GAP_4))
                                    .rounded_full()
                                    .bg(p.ink(12.))
                                    .when_some(share, |bar, share| {
                                        bar.child(
                                            div()
                                                .h_full()
                                                .w(relative(share))
                                                .rounded_full()
                                                .bg(p.accent),
                                        )
                                    }),
                            ),
                    )
                }
            };
        }
        Some(
            div()
                .absolute()
                .bottom(px(look::GAP_12))
                .right(px(look::GAP_12))
                .w(px(WIDTH))
                .max_w(relative(0.8))
                .child(deferred(stack).with_priority(1)),
        )
    }
}

fn close(id: &'static str, label: &'static str, p: &Palette) -> Stateful<Div> {
    look::close_circle(id, p)
        .flex_none()
        .child(look::icon("close").size(px(look::ICON_SMALL)))
        .tooltip(move |window, cx| {
            gpui_kit::component::tooltip::Tooltip::new(label).build(window, cx)
        })
}

#[cfg(test)]
mod tests {
    use super::{ArchiveTask, Card, Notices};

    #[test]
    fn notices_stack_in_order_and_remove_only_the_card_that_ended() {
        let mut notices = Notices::default();
        let first = notices.push(Card::Problem("First problem".into()));
        let progress = notices.start_archive(ArchiveTask {
            wire_id: "test".into(),
            label: "Compressing counts.csv".into(),
            done: 0,
            total: 0,
            cancelling: false,
        });
        let second = notices.push(Card::Notice {
            text: "Copied".into(),
            outputs: Vec::new(),
            fading: false,
        });
        let third = notices.push(Card::Problem("Second problem".into()));

        assert_eq!(
            notices.cards.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            [first, progress, second, third]
        );
        notices.archive(progress).unwrap().done = 10;
        notices.remove(second);
        assert_eq!(notices.archive(progress).unwrap().done, 10);
        notices.remove(progress);
        assert_eq!(notices.last_problem(), Some((third, "Second problem")));
        notices.remove(third);
        assert_eq!(notices.last_problem(), Some((first, "First problem")));
    }
}
