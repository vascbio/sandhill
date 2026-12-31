//! Welcome's drawing pieces, ported from the GPUI app's `look.rs` and Kit's
//! looks as Welcome uses them: buttons in three heights, the small switch,
//! settings groups and rows, the dialog card, the pop-up menu, a stepper.

use crate::look::FieldLook as _;
use nsh_core::prelude::*;

use crate::icons::icon;
use crate::look::motion::Moves as _;
use crate::look::{self, Floats as _, Palette, hex, palette};

/// Welcome's palette: secondary text sits on translucent panes and the
/// glass wall, so `faint` is `muted`, and in the dark both are the text
/// colour at 85% and 80% (`welcome_palette`, `app/src/welcome/start_screen.rs`).
pub fn wp() -> Palette {
    let mut p = palette();
    let text_dark = p.text.dark;
    p.faint = AdaptiveColor::new(p.muted.light, text_dark.alpha(0.8));
    p.muted = AdaptiveColor::new(p.muted.light, text_dark.alpha(0.85));
    p
}

fn clear() -> AdaptiveColor {
    AdaptiveColor::new(transparent_black(), transparent_black())
}

/// Buttons on Welcome.
pub fn control_welcome() -> f32 {
    look::control_card() + 4.0
}

/// The heights of a labelled button (`look::ButtonSize`).
#[derive(Clone, Copy, PartialEq)]
pub enum Size {
    Row,
    Card,
    Welcome,
    /// The AI pane's round buttons, after KokonutUI (`look::ai_button`;
    /// Juanjose, 2026-12-18, Q1469, Q1471).
    Pill,
}

/// Kit's variants as Welcome uses them. The red one is no kind of its own:
/// only [`red_button`] makes it.
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// Kit's secondary: a light fill and an edge.
    Plain,
    Primary,
    /// The AI pane's main button, in the accent (`look::ButtonKind::Ink`).
    Ink,
    /// The AI pane's other choices on a card, as words
    /// (`look::ButtonKind::Ghost`).
    Ghost,
}

/// A labelled button (`look::button`): round 6, the label at the small
/// size with an optional 14 px icon. A disabled one is faded and takes no
/// presses.
pub fn button(label: &str, icon_name: Option<&str>, kind: Kind, size: Size) -> View {
    let kind = match kind {
        Kind::Plain => look::ButtonKind::Plain,
        Kind::Primary => look::ButtonKind::Primary,
        Kind::Ink => look::ButtonKind::Ink,
        Kind::Ghost => look::ButtonKind::Ghost,
    };
    labelled(label, icon_name, kind, size)
}

/// The red button of a question, in a row or on a card: what removes or
/// stops something. The second click of a double click that began before it
/// came never lands on it (Juanjose, 2026-12-25), so it is made with what
/// it does; `on` as [`enabled`].
pub fn red_button(label: &str, size: Size, on: bool, act: impl Fn() + 'static) -> View {
    let b = labelled(label, None, look::ButtonKind::Danger, size);
    enabled(b.on_press(crate::window::not_by_double_click(act)), on)
}

/// The verb of a question, after its Cancel: red when it removes or stops
/// something (`red`), else the main action.
pub fn verb_button(label: &str, red: bool, size: Size, on: bool, act: impl Fn() + 'static) -> View {
    if red {
        return red_button(label, size, on, act);
    }
    enabled(button(label, None, Kind::Primary, size).on_press(act), on)
}

/// How wide a [`button`] of a row is with `label` and no icon.
pub fn row_button_width(label: &str) -> f32 {
    look::columns::Face::sized(look::label())
        .width(label)
        .ceil()
        + look::columns::edged(look::GAP_8)
}

fn labelled(label: &str, icon_name: Option<&str>, kind: look::ButtonKind, size: Size) -> View {
    let (h, pad) = match size {
        Size::Row => (look::control_row(), look::GAP_8),
        Size::Card => (look::control_card(), 12.0),
        Size::Welcome => (control_welcome(), 14.0),
        Size::Pill => (look::ai_button(), look::AI_BUTTON_PAD),
    };
    let fg = move || look::button_label(kind);
    let mut b = view()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .h(px(h))
        .px(px(pad))
        .gap(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .role(AccessibilityRole::Button)
        .label(label.to_string())
        .focus_visible(look::focus_ring);
    // The one labelled button's look (Juanjose, 2026-12-08, Q963).
    b = look::button_look(b, kind);
    if let Some(name) = icon_name {
        b = b.child(crate::icons::glyph(name, look::icon).text_color(fg));
    }
    b.child(
        text(label.to_string())
            .text_size(move || px(look::label()))
            .text_color(fg)
            .number_of_lines(1),
    )
}

/// Fades a button and stops its presses while `enabled` is false.
pub fn enabled(b: View, on: bool) -> View {
    if on { b } else { b.opacity(0.5).disabled(true) }
}

/// Welcome's icon button: the one icon button (`look::icon_button`), a
/// square in rows, round in the title strip.
pub fn icon_button(name: &str, round: bool) -> View {
    look::icon_button(name, round, || false)
}

/// An off switch's track, and the slider's rail: KokonutUI's zinc-300
/// `#D4D4D8` (zinc-600 `#52525C` in Dark), 1.5:1 and 2.2:1 on the page, so
/// an off switch shows its shape (Juanjose, 2026-12-18, Q1493 A; the text
/// at 12% until then, from Q965 and 2026-12-16 B).
pub fn switch_off() -> AdaptiveColor {
    look::liquid::rail(look::both(0xD4D4D8, 0x52525C))
}

/// The one switch, KokonutUI's small switch (Juanjose, 2026-12-18, Q1493 A;
/// Kit's from Q965 until then): a 28 × 16 track and a 12-point knob with
/// the raised shadow, which slides 12 points in 0.2 s on KokonutUI's curve
/// as the track's colour changes (at once with Reduce Motion); on, the
/// accent with a white knob, as the Mac's (`look::on_switch_knob`: where
/// the Mac gives no theme colour, the ink with a white knob, white with an
/// ink knob in Dark); off,
/// [`switch_off`] with a white knob. The immunofluorescence Guide's
/// switches are this one too.
pub fn switch(on: bool, usable: bool, label: &str, change: impl Fn(bool) + 'static) -> View {
    use look::motion::{CONTROL_MS, Eases as _};
    let track = move || if on { look::accent() } else { switch_off() };
    let thumb = move || {
        if on {
            look::on_switch_knob()
        } else {
            AdaptiveColor::new(hex(0xFFFFFF), hex(0xFAFAFA))
        }
    };
    let knob = look::raise(
        view()
            .size(px(12.0))
            .rounded_full()
            .bg(thumb)
            .translate_x(px(if on { 12.0 } else { 0.0 })),
    )
    .eases(CONTROL_MS);
    let s = view()
        .w(px(28.0))
        .h(px(16.0))
        .flex_shrink_0()
        .rounded(px(8.0))
        .bg(track)
        .eases_colors(CONTROL_MS)
        .p(px(2.0))
        .flex_row()
        .justify_start()
        .role(AccessibilityRole::Switch)
        .label(label.to_string())
        .child(knob);
    if usable {
        // The focus ring when Tab brings the keyboard (Q1001).
        s.focus_visible(look::focus_ring)
            .on_press(move || change(!on))
    } else {
        s.opacity(0.5)
    }
}

/// The slider's track width, rail thickness and thumb.
const SLIDER_W: f32 = 168.0;
const SLIDER_RAIL: f32 = 4.0;
const SLIDER_THUMB: f32 = 16.0;
/// The track's height: room for the thumb, and the mark under the rail.
const SLIDER_H: f32 = 22.0;

/// A slider beside the small switch: a 4-point rail, the off switch's track
/// (Juanjose, 2026-12-16, B; KokonutUI's zinc-300 since 2026-12-18,
/// Q1493 A), the accent from its start to the thumb, a raised 16-point
/// thumb with an accent edge, as shadcn's slider (Q1493 A), and a short mark under
/// the rail at `mark` (a default).
/// It keeps its own value while dragged and tells `change` each step
/// (`false`), then where the change ended (`true`: the pointer lifted, a
/// key or a press on the rail done); `ends` name its two ends either side.
/// Faded and still while `usable` is false.
#[allow(clippy::too_many_arguments)]
pub fn slider(
    value: f32,
    range: std::ops::RangeInclusive<f32>,
    step: f32,
    mark: Option<f32>,
    ends: (&str, &str),
    usable: bool,
    label: &str,
    change: impl Fn(f32, bool) + 'static,
) -> View {
    let change = std::rc::Rc::new(change);
    let ended = change.clone();
    let p = wp();
    let rail = switch_off;
    let thumb = AdaptiveColor::new(hex(0xFFFFFF), hex(0xFAFAFA));
    let (low, high) = (*range.start(), *range.end());
    let track = nsh_base::slider()
        .min(f64::from(low))
        .max(f64::from(high))
        .step(f64::from(step))
        .default_value(nsh_base::SliderValue::Single(f64::from(value)))
        .disabled(!usable)
        .accessibility_label(label.to_string())
        // The rail half a thumb inside the track, so the thumb at either
        // end stays clear of the end's name.
        .track_style(|s| {
            s.w(px(SLIDER_W))
                .h(px(SLIDER_H))
                .px(px(SLIDER_THUMB / 2.0))
                .justify_center()
        })
        .indicator_style(move |s| s.h(px(SLIDER_RAIL)).rounded_full().bg(rail))
        .range_style(move |s| s.rounded_full().bg(look::accent_mark))
        .thumb_style(move |s| {
            look::raise(s.size(px(SLIDER_THUMB)).rounded_full().bg(thumb))
                .border_1()
                .border_color(look::accent_mark)
        })
        .on_change(move |v: &nsh_base::SliderValue| change(v.start() as f32, false))
        .on_change_end(move |v: &nsh_base::SliderValue| ended(v.start() as f32, true));
    let marked = mark
        .filter(|m| high > low && (low..=high).contains(m))
        .map(|m| {
            view()
                .absolute()
                .left(px(SLIDER_THUMB / 2.0
                    + (SLIDER_W - SLIDER_THUMB) * (m - low) / (high - low)
                    - 0.5))
                .top(px((SLIDER_H + SLIDER_RAIL) / 2.0 + 2.0))
                .w(px(1.0))
                .h(px(4.0))
                .bg(p.faint)
        });
    let end = |s: &str| small(s.to_string(), p.muted).flex_shrink_0();
    let row = view()
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .gap(px(look::GAP_8))
        .child(end(ends.0))
        .child(view().relative().child(marked).child(track))
        .child(end(ends.1));
    if usable { row } else { row.opacity(0.5) }
}

/// Kit's checkbox with its label after it.
pub fn checkbox(on: bool, label: &str, change: impl Fn(bool) + 'static) -> View {
    checkbox_row(on, label, change, false)
}

pub fn wrapping_checkbox(on: bool, label: &str, change: impl Fn(bool) + 'static) -> View {
    checkbox_row(on, label, change, true).w_full()
}

fn checkbox_row(on: bool, label: &str, change: impl Fn(bool) + 'static, wrap: bool) -> View {
    // The one checkbox (Juanjose, 2026-12-18, Q1494 A), the focus ring on
    // the box when Tab brings its row the keyboard (Q1001).
    let bx = look::controls::check_box(Some(on))
        .group_focus_visible_named(look::CHECKBOX_GROUP, look::focus_ring);
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .group_named(look::CHECKBOX_GROUP)
        .role(AccessibilityRole::Checkbox)
        .label(label.to_string())
        .accessibility_state(AccessibilityState {
            checked: Some(if on {
                nsh_core::Checked::True
            } else {
                nsh_core::Checked::False
            }),
            ..Default::default()
        })
        .on_press(move || change(!on))
        .child(bx)
        .child(if wrap {
            text(label.to_string()).flex_1().min_w(px(0.0))
        } else {
            text(label.to_string()).number_of_lines(1)
        })
}

/// A tab track of choices (`look::tab_capsule`), the picked one raised.
pub fn choice_tabs(
    labels: &[&str],
    picked: Option<usize>,
    choose: impl Fn(usize) + Clone + 'static,
) -> View {
    let mut track = look::capsule(look::tab_track()).gap(px(1.0));
    for (i, label) in labels.iter().enumerate() {
        let choose = choose.clone();
        track = track.child(look::tab(label, picked == Some(i)).on_press(move || choose(i)));
    }
    track
}

// ---- Text --------------------------------------------------------------

/// One line, cut with an ellipsis.
/// It gives way to what sits beside it in a row, as GPUI's `truncate`.
pub fn line(s: impl Into<String>) -> Text {
    text(s.into())
        .number_of_lines(1)
        .text_overflow(nsh_core::EllipsizeMode::Tail)
        .flex_shrink(1.0)
        .min_w(px(0.0))
}

pub fn small(s: impl Into<String>, color: AdaptiveColor) -> Text {
    text(s.into())
        .text_size(move || px(look::small()))
        .text_color(color)
}

/// A page's title and the grey line under it.
pub fn page_head(title: &str, detail: impl Into<String>) -> View {
    let p = wp();
    view()
        .gap(px(look::GAP_6))
        .child(
            text(title.to_string())
                .text_size(move || px(look::page_title()))
                .line_height(look::page_title_line())
                .font_weight(FontWeight::BOLD),
        )
        .child(
            text(detail.into())
                .text_size(move || px(look::label()))
                .text_color(p.muted),
        )
}

/// A muted line in a list's box.
pub fn note(s: impl Into<String>) -> View {
    let p = wp();
    view()
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
        .child(text(s.into()).text_color(p.muted))
}

/// The hairline of a box or a choice: the line, as buttons, menus and
/// dialogs have it (the main window's Start page had a stronger one in
/// Dark until stage 4 of `docs/design/done/welcome-back-plan.md`).
pub fn box_line() -> AdaptiveColor {
    wp().line
}

/// A list's box: the page's group of rows (`look::group()`), its edge
/// in [`box_line`].
pub fn list_box() -> View {
    look::group().border_color(box_line())
}

/// A small heading over a group (`Pinned`, `Open`...).
pub fn group_title(s: &str) -> Text {
    text(s.to_string())
        .text_size(move || px(look::group_heading()))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(wp().muted)
}

// ---- Settings ----------------------------------------------------------

/// A settings group (`look::settings_group`): a small heading over a box of
/// rows with lines between them.
pub fn settings_group(title: &str, rows: Vec<AnyElement>) -> View {
    let line = box_line();
    let mut body = list_box();
    for (i, row) in rows.into_iter().enumerate() {
        let mut cell = view().w_full();
        if i > 0 {
            cell = cell.border_t(px(look::HAIRLINE)).border_t_color(line);
        }
        body = body.child(cell.child(row));
    }
    view()
        .w_full()
        .gap(px(look::GAP_6))
        .child(view().px(px(look::PANE_PAD_X)).child(group_title(title)))
        .child(body)
}

/// A settings row: its name with a grey line under it on the left; the
/// caller adds the control.
pub fn settings_row(label: &str, detail: Option<&str>) -> View {
    let p = wp();
    view()
        .flex_row()
        .items_center()
        .w_full()
        .min_h(move || px(look::row()))
        .gap(px(look::GAP_12))
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(look::GAP_2))
                .child(text(label.to_string()))
                .child(detail.map(|d| {
                    text(d.to_string())
                        .text_size(move || px(look::small()))
                        .text_color(p.muted)
                })),
        )
}

/// A row with a switch at its right.
pub fn switch_row(
    label: &str,
    detail: &str,
    on: bool,
    change: impl Fn(bool) + 'static,
) -> AnyElement {
    settings_row(label, Some(detail))
        .child(switch(on, true, label, change))
        .into_element()
}

/// A number with − and + either side, a point at a time, within `range`.
pub fn stepper(
    value: f32,
    range: std::ops::RangeInclusive<f32>,
    change: impl Fn(f32) + Clone + 'static,
) -> View {
    let smaller = change.clone();
    view()
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .gap(px(look::GAP_4))
        .child(
            enabled(
                button("−", None, Kind::Plain, Size::Row),
                value > *range.start(),
            )
            .on_press(move || smaller(value - 1.0)),
        )
        .child(
            text(format!("{value}"))
                .min_w(px(28.0))
                .text_center()
                .tabular_nums()
                .text_size(move || px(look::label())),
        )
        .child(
            enabled(
                button("+", None, Kind::Plain, Size::Row),
                value < *range.end(),
            )
            .on_press(move || change(value + 1.0)),
        )
}

// ---- Inputs ------------------------------------------------------------

/// A field's placeholder: the panes' muted colour, never Welcome's brighter
/// muted (`wp`), which in Dark is the text at 85% and made the words look
/// typed (look.md; Juanjose, 2026-12-13, Q1298).
pub fn placeholder() -> AdaptiveColor {
    placeholder_of(&crate::look::palette())
}

fn placeholder_of(p: &crate::look::Palette) -> AdaptiveColor {
    p.muted
}

/// A one-line text field (Kit's small Input): 26 high, an edge, round 6.
pub fn field(value: Signal<String>, placeholder: &str) -> Input {
    let p = wp();
    let hint = self::placeholder();
    nsh_core::element::input()
        .value(move || value.get())
        .on_change(move |t: &str| value.set(t.to_string()))
        .placeholder(placeholder.to_string())
        .placeholder_color(move || if dark() { hint.dark } else { hint.light })
        .auto_correct(false)
        .auto_capitalize(AutoCapitalize::None)
        .h(move || px(look::control_card()))
        .px(px(look::GAP_8))
        .field_look()
        .bg(clear())
        .text_size(move || px(look::small()))
        .text_color(p.text)
}

/// Escape in a field: the field reports it as a key press and leaves the
/// keyboard, so a dialog's field passes it on to `close` (today's dialogs
/// close on Escape wherever the keyboard is).
pub fn on_escape(field: Input, close: impl Fn() + 'static) -> Input {
    field.on_key_press(move |key: &str| {
        if key == "Escape" {
            close();
        }
    })
}

// ---- Dialogs and menus -------------------------------------------------

/// A dialog's card over the window, on a dimmed backdrop: a click on the
/// backdrop or Escape closes it (`render_start_dialog`).
pub fn dialog(card: View, close: impl Fn() + Clone + 'static) -> AnyElement {
    dialog_of_width(card, look::CARD_FORM_WIDTH, close)
}

/// [`dialog`] of another width (the server folder chooser's 720).
pub fn dialog_of_width(card: View, width: f32, close: impl Fn() + Clone + 'static) -> AnyElement {
    let p = wp();
    let escape = close.clone();
    // Escape wherever the keyboard is, a text field of the card included
    // (a field keeps the keys it is sent: the folder chooser's clears a
    // typed path, and its New Folder name cancels, before the card closes).
    on_key("escape", move |_| escape());
    overlay()
        .absolute()
        .inset_0()
        .child(
            view()
                .absolute()
                .inset_0()
                .items_center()
                .justify_center()
                .bg(p.scrim)
                .on_press(close)
                .child(
                    card.w(px(width))
                        .max_w(percentage(0.9))
                        .max_h(percentage(0.9))
                        .gap(px(look::GAP_12))
                        .p(px(look::CARD_PAD))
                        .on_float()
                        .rises_in()
                        .text_color(p.text)
                        // Cards read at the body size; their details small.
                        .text_size(move || px(look::body()))
                        // A press on the card stays on the card.
                        .on_press(|| {}),
                ),
        )
        .into_element()
}

/// A dialog's title.
pub fn dialog_title(s: impl Into<String>) -> Text {
    text(s.into())
        .text_size(move || px(look::title()))
        .line_height(look::title_line())
        .font_weight(FontWeight::SEMIBOLD)
}

/// Buttons at a dialog's foot, at the right.
pub fn dialog_buttons(buttons: Vec<View>) -> View {
    let mut row = view().flex_row().justify_end().gap(px(look::GAP_8));
    for b in buttons {
        row = row.child(b);
    }
    row
}

/// One item of a pop-up menu (Welcome's `sidebar_action`): an icon and a
/// label; a dimmed one takes no presses.
pub fn menu_item(name: &str, label: &str, usable: bool, act: impl Fn() + 'static) -> View {
    let p = wp();
    let row = view()
        .flex_row()
        .items_center()
        .min_h(move || px(look::menu_row_h()))
        .px(px(look::GAP_6))
        .gap(px(look::GAP_6))
        .rounded(px(look::CONTROL_RADIUS))
        .role(AccessibilityRole::Menuitem)
        .label(label.to_string())
        .child(icon(name, look::icon, p.muted))
        .child(
            text(label.to_string())
                .text_size(move || px(look::label()))
                .text_color(p.muted),
        );
    if usable {
        row.hover(move |s| s.bg(p.ink(look::MENU_TINT)))
            .active(|s| s.opacity(0.8))
            .on_press(act)
    } else {
        row.opacity(0.4)
    }
}

pub fn menu_separator() -> View {
    view()
        .h(px(look::HAIRLINE))
        .my(px(look::GAP_4))
        .mx(px(look::GAP_8))
        .bg(wp().line)
}

/// A pop-up menu at `at` in the window (`composer_view::popup`): 13 px
/// text, round 12, a soft shadow; a press outside or Escape closes it.
pub fn popup_menu(
    at: Point<Points>,
    items: Vec<View>,
    close: impl Fn() + Clone + 'static,
) -> AnyElement {
    let escape = close.clone();
    on_key("escape", move |_| escape());
    // The shared floating menu (Juanjose, 2026-11-26).
    let mut body = look::menu().min_w(px(210.0));
    for item in items {
        body = body.child(item);
    }
    overlay()
        .anchor_point(move || at)
        .placement(Placement::Bottom)
        .align(Align::Start)
        .on_press_outside(move |_: &Point<Points>| close())
        .child(body)
        .into_element()
}

/// A tooltip in Kit's look: the small text on the panel colour, round 6,
/// an edge.
pub fn tip_view(s: String) -> AnyElement {
    let p = wp();
    view()
        .px(px(look::GAP_8))
        .py(px(look::GAP_4))
        .on_float()
        .rounded(px(look::CONTROL_RADIUS))
        .max_w(px(320.0))
        .child(small(s, p.text))
        .into_element()
}

/// `.tip("…")`: a tooltip of words on any element that takes one.
pub trait Tip: Interactive + Sized {
    fn tip(self, s: impl Into<String>) -> Self {
        self.tooltip(tip_view(s.into()))
    }
}

impl<T: Interactive + Sized> Tip for T {}

#[cfg(test)]
mod tests {
    use nsh_core::prelude::*;

    use crate::look::{Palette, contrast::contrast};

    /// "Remove…", then its question in the row: Cancel and the red verb, as
    /// Welcome and the Guides make it and as the main window does.
    #[component]
    fn Asks() -> impl IntoElement {
        let (asking, removed) = (signal(false), signal(0));
        let remove = move || removed.update(|n| *n += 1);
        view()
            .child(dynamic(move || {
                let row = view().flex_row().justify_end();
                if !asking.get() {
                    return row.child(
                        super::button("Remove…", None, super::Kind::Plain, super::Size::Row)
                            .on_press(move || asking.set(true)),
                    );
                }
                row.child(
                    super::red_button("Remove", super::Size::Row, true, remove).test_id("red"),
                )
                .child(crate::window::danger_button("Remove", remove).test_id("main-window"))
                .child(super::red_button("Off", super::Size::Row, false, remove))
            }))
            .child(text(move || format!("removed {}", removed.get())))
    }

    /// The second click of the double click that asked removes nothing; one
    /// meant for the red button does at once, and so does the keyboard's.
    #[test]
    fn a_double_click_never_lands_on_a_red_button() {
        use crate::window::double_click_tests::{click_counted, said, start};
        let mut app = start::<Asks>("text:Remove…");
        app.press("label:Remove…").unwrap();
        let mut removed = 0;
        for red in ["id:red", "id:main-window"] {
            click_counted(&mut app, red, 2);
            said(&app, &format!("removed {removed}"));
            for meant in [1, 0] {
                click_counted(&mut app, red, meant);
                removed += 1;
                said(&app, &format!("removed {removed}"));
            }
        }
        assert_eq!(app.screen().enabled("label:Off"), Ok(false));
    }

    /// A field's placeholder never reads as typed text: in both
    /// appearances it is opaque and well apart from the text (in Dark it
    /// was the text at 85%; Juanjose, 2026-12-13, Q1298).
    #[test]
    fn a_placeholder_never_reads_as_typed_text() {
        for glass in [false, true] {
            let p = Palette::new(glass);
            let hint = super::placeholder_of(&p);
            for (text, hint) in [(p.text.light, hint.light), (p.text.dark, hint.dark)] {
                assert!((hint.a - 1.0).abs() < f32::EPSILON, "{glass}: see-through");
                let apart = contrast(text, hint);
                assert!(apart >= 2.0, "{glass}: {apart:.2}:1 from the text");
            }
        }
    }
}
