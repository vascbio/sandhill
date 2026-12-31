//! What picking cells shows on the map's tab: the lasso's button, the loop
//! as it is drawn, the pick with its buttons in the footer, and the popup
//! that shows the code before it runs
//! (`docs/design/done/cell-map-plan.md`, 5.5; `docs/design/ui/cell-map/`).

use std::rc::Rc;

use nsh_core::canvas::{FillRule, LineCap, LineJoin};
use nsh_core::prelude::*;
use sandhill_daemon::cellmap::pick::What;
use sandhill_proto::CellMapObject;

use super::Map;
use super::picking::{Bad, Kind as Tone, Sending};
use super::ui::foot_note;
use crate::{
    look::{self, controls},
    panes::side::{action, note},
    welcome::widgets::{Kind, Size, button, field, on_escape},
    workbench::Workbench,
};

/// The popup's width: its longest line of code without a break, at the
/// usual size.
const POPUP: f32 = 440.0;
/// The most room the code takes before it scrolls.
const CODE: f32 = 150.0;

pub(super) fn lasso_button(map: &Map) -> View {
    let lasso = map.0.picking.lasso;
    let map = map.clone();
    const WORDS: &str = "Pick cells: draw around them. ⇧ adds, ⌥ takes away";
    look::icon_button("cellmap.lasso", false, move || lasso.get())
        .label("Pick cells with the lasso".to_string())
        .tooltip(look::tip(WORDS))
        .test_id("cell-map-lasso")
        .on_press(move || {
            lasso.update(|on| *on = !*on);
            map.focus();
        })
}

/// Escape, while the map has the keyboard and there is something to let go
/// of. A popup has its own.
pub(super) fn bind_escape(wb: &Workbench, map: &Map) {
    use nsh_core::keymap::{OverFocused, When};
    let keys = map.0.keys;
    let p = &map.0.picking;
    let (lasso, drawing, pick) = (p.lasso, p.drawing, p.pick);
    let (sending, figure) = (p.sending, p.figure);
    let some = computed(move || {
        sending.with(Option::is_none)
            && figure.with(Option::is_none)
            && (lasso.get() || drawing.with(Option::is_some) || pick.with(Option::is_some))
    });
    let (wb, map) = (wb.clone(), map.clone());
    effect(move || {
        if !keys.get() || !some.get() {
            return;
        }
        let once = KeyOptions {
            when: When::NotEditing,
            repeat: false,
            over_focused: OverFocused::Always,
            ..Default::default()
        };
        let (wb, map) = (wb.clone(), map.clone());
        on_key_with("escape", once, move |_| map.step_back(&wb));
    });
}

/// The loop over the map as it is drawn: its line in the accent, one point
/// wide, and what it holds shaded, as it will be picked.
pub(super) fn drawing(map: &Map) -> impl IntoElement + use<> {
    let map = map.clone();
    let drawing = map.0.picking.drawing;
    let on = computed(move || drawing.with(Option::is_some));
    when(
        move || on.get(),
        move || {
            let map = map.clone();
            canvas(move || paint(&map))
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full()
                .pointer_events(PointerEvents::None)
                .test_id("cell-map-loop")
        },
    )
}

fn paint(map: &Map) -> Painter {
    let mut paint = Painter::new()
        .line_cap(LineCap::Round)
        .line_join(LineJoin::Round);
    let Some((_, view)) = map.fitted(true) else {
        return paint;
    };
    let size = map.0.canvas.get();
    let dark = super::dark();
    let now = |c: AdaptiveColor| if dark { c.dark } else { c.light };
    let (line, shade) = (
        now(look::accent_mark()),
        now(look::accent_a(if dark { 0.25 } else { 0.15 })),
    );
    map.0.picking.drawing.with(|l| {
        let Some(l) = l else { return paint };
        let mut points = l.points.iter().map(|p| view.to_screen(*p, size));
        let Some(first) = points.next() else {
            return paint;
        };
        paint = paint.begin_path().move_to(first.0 as f32, first.1 as f32);
        for (x, y) in points {
            paint = paint.line_to(x as f32, y as f32);
        }
        // Shaded by the rule its cells are found by, then its line, which
        // the last side closes.
        paint
            .fill_color(shade)
            .fill_with(FillRule::NonZero)
            .close_path()
            .stroke_color(line)
            .line_width(1.0)
            .stroke()
    })
}

/// "312 of 2,638 cells picked", Copy Names and Send, in the footer.
pub(super) fn picked(wb: &Workbench, map: &Map) -> impl IntoElement + use<> {
    let p = look::palette();
    let (wb, map) = (wb.clone(), map.clone());
    let grouped = crate::images::mix::grouped;
    let pick = map.0.picking.pick;
    let description = map.0.description;
    dynamic(move || {
        let (count, of) = pick.with(|p| {
            let cells = &p.as_ref()?.cells;
            Some((cells.len(), cells.cells() as u64))
        })?;
        let kind = description.with(|d| d.as_ref().map(|d| d.kind))?;
        let mut said = format!("{} of {} cells picked", grouped(count), grouped(of));
        let hidden = map.picked_hidden();
        if hidden > 0 {
            said.push_str(&format!(", {} of them hidden", grouped(hidden)));
        }
        let send = match kind {
            CellMapObject::AnnData => "Send to Python…",
            _ => "Send to R…",
        };
        let (copies, sends) = ((wb.clone(), map.clone()), (wb.clone(), map.clone()));
        Some(
            view()
                .flex_row()
                .items_center()
                .flex_none()
                .gap(px(look::GAP_4))
                .child(
                    note(said, p.text)
                        .tabular_nums()
                        .number_of_lines(1)
                        .test_id("cell-map-picked"),
                )
                .child(
                    action("Copy Names")
                        .test_id("cell-map-copy-names")
                        .on_press(move || copies.1.copy_names(&copies.0)),
                )
                .child(
                    action(send)
                        .test_id("cell-map-send")
                        .on_press(move || sends.1.open_send(&sends.0)),
                ),
        )
    })
}

/// What was done with the picked cells, or why it wasn't.
pub(super) fn said(map: &Map) -> impl IntoElement + use<> {
    let p = look::palette();
    let map = map.clone();
    let said = map.0.picking.said;
    dynamic(move || {
        let now = said.get()?;
        let mark = match now.kind {
            Tone::Working | Tone::Running => Some(look::motion::running_dot(look::BUSY_DOT)),
            Tone::Done => Some(look::dot(p.ok)),
            Tone::Trouble => Some(look::dot(p.warn)),
        };
        let map = map.clone();
        let words = if now.kind == Tone::Working {
            "Stop"
        } else {
            "Dismiss"
        };
        let close = look::close_button()
            .label(words.to_string())
            .tooltip(look::tip(words))
            .test_id("cell-map-hush")
            .on_press(move || map.hush());
        Some(foot_note(mark, now.words, close).test_id("cell-map-said"))
    })
}

/// The Send popup over the map's lower left, above the button that opened
/// it.
pub(super) fn send_popup(wb: &Workbench, map: &Map) -> impl IntoElement + use<> {
    let (wb, map) = (wb.clone(), map.clone());
    let sending = map.0.picking.sending;
    dynamic(move || {
        let s = sending.get()?;
        Some(
            view()
                .absolute()
                .left(px(look::GAP_8))
                .right(px(look::GAP_8))
                .top(px(look::GAP_8))
                .bottom(px(look::GAP_8))
                .justify_end()
                .items_start()
                .pointer_events(PointerEvents::BoxNone)
                .child(card(&wb, &map, &s)),
        )
    })
}

fn card(wb: &Workbench, map: &Map, s: &Rc<Sending>) -> View {
    let p = look::palette();
    let count = s.count();
    let cells = if count == 1 { "Cell" } else { "Cells" };
    let title = format!(
        "Send {} {cells} to {}",
        crate::images::mix::grouped(count),
        s.language()
    );
    let plan = {
        let s = s.clone();
        computed(move || s.plan())
    };
    let (what, name, replace) = (s.what, s.name, s.replace);
    let (running, error) = (s.running, s.error);
    // Another name's old value isn't given up for the one before.
    let last = Rc::new(std::cell::RefCell::new(None));
    effect(move || {
        let now = Some((name.get(), what.get()));
        if last.replace(now.clone()).is_some_and(|l| Some(l) != now) {
            untracked(|| {
                replace.set(false);
                error.set(None);
            });
        }
    });
    let mut choices = view()
        .gap(px(look::GAP_4))
        .role(AccessibilityRole::Radiogroup);
    for (i, (choice, words, about)) in s.choices().into_iter().enumerate() {
        let label = words.clone();
        choices = choices.child(
            view()
                .flex_row()
                .gap(px(look::GAP_8))
                .px(px(look::GAP_6))
                .py(px(look::GAP_4))
                .mx(px(-look::GAP_6))
                .rounded(px(look::CONTROL_RADIUS))
                .hover(move |s| s.bg(p.ink(look::LIST_HOVER)))
                .focusable(true)
                .focus_visible(look::focus_ring)
                .role(AccessibilityRole::Radio)
                .label(label)
                .test_id(&format!("cell-map-send-as-{i}"))
                .on_press(move || what.set(choice))
                .child(view().pt(px(look::GAP_2)).child(dynamic(move || {
                    controls::radio(what.get() == choice, look::icon_small)
                })))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(note(words, p.text))
                        .child(note(about, p.muted)),
                ),
        );
    }
    let (language, folder) = (s.language(), s.clone());
    let problem = dynamic(move || {
        let plan = plan.get();
        let now = name.get().trim().to_string();
        let kind = match what.get() {
            What::Column => "column",
            What::List | What::Object => "variable",
        };
        Some(match plan.bad? {
            Bad::NotAName => {
                view().child(note(format!("{language} can't use that as a name"), p.err))
            }
            Bad::Reserved => view().child(note(
                format!("{now} is taken by something else. Choose another name"),
                p.err,
            )),
            Bad::Used => view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .role(AccessibilityRole::Checkbox)
                .label(format!("Replace {now}"))
                .test_id("cell-map-send-replace")
                .on_press(move || replace.update(|on| *on = !*on))
                .child(dynamic(move || controls::check_box(Some(replace.get()))))
                .child(note(
                    format!("There is a {kind} named {now}. Replace it"),
                    p.text,
                )),
        })
    });
    let closes = map.clone();
    let close = move || closes.close_send();
    let (escape, cancel) = (close.clone(), close.clone());
    on_key("escape", move |_| escape());
    let code = view()
        .p(px(look::GAP_8))
        .rounded(px(look::CODE_RADIUS))
        .bg(look::liquid::inset(p.chunk))
        .child(
            scroll().max_h(px(CODE)).child(
                text(move || plan.get().code)
                    .font_family(look::mono_family)
                    .text_size(move || px(look::code()))
                    .select_text()
                    .test_id("cell-map-send-code"),
            ),
        );
    let run = (wb.clone(), map.clone());
    look::float_on(view(), look::RADIUS)
        .w(px(POPUP))
        .max_w(relative(1.0))
        .max_h(relative(1.0))
        .test_id("cell-map-send-popup")
        // A press inside it is not one on the map under it.
        .on_press(|| {})
        .child(
            scroll().child(
                view()
                    .p(px(look::GAP_12))
                    .gap(px(look::GAP_8))
                    .child(
                        text(title)
                            .text_size(move || px(look::label()))
                            .text_color(p.text)
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(choices)
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(look::GAP_8))
                            .child(note("Name", p.muted))
                            .child(
                                on_escape(field(name, "picked_cells"), close)
                                    .flex_1()
                                    .test_id("cell-map-send-name"),
                            ),
                    )
                    .child(problem)
                    .child(code)
                    .child(dynamic(move || {
                        let file = plan.get().file?;
                        Some(note(
                            format!(
                                "The cells go into a new file, {file}, in {}",
                                folder.folder()
                            ),
                            p.muted,
                        ))
                    }))
                    .child(dynamic(move || {
                        error
                            .get()
                            .map(|why| note(why, p.err).test_id("cell-map-send-error"))
                    }))
                    .child(
                        view()
                            .flex_row()
                            .justify_end()
                            .gap(px(look::GAP_8))
                            .child(
                                button("Cancel", None, Kind::Plain, Size::Row)
                                    .test_id("cell-map-send-cancel")
                                    .on_press(cancel),
                            )
                            .child(dynamic(move || {
                                let bad = plan.get().bad;
                                let off = running.get()
                                    || (bad.is_some()
                                        && !(bad == Some(Bad::Used) && replace.get()));
                                let run = run.clone();
                                let send = button("Send", None, Kind::Primary, Size::Row)
                                    .test_id("cell-map-send-run");
                                if off {
                                    send.opacity(0.5)
                                } else {
                                    send.on_press(move || run.1.send(&run.0))
                                }
                            })),
                    ),
            ),
        )
}
