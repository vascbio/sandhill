//! Welcome's drawing pieces, ported from the GPUI app's `look.rs` and Kit's
//! looks as Welcome uses them: buttons in three heights, the small switch,
//! settings groups and rows, the dialog card, the pop-up menu, a stepper.

use nsh_core::prelude::*;

use crate::icons::icon;
use crate::look::motion::Moves as _;
use crate::look::{self, Floats as _, Palette, palette};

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

fn hex(c: u32) -> Hsla {
    rgb(c).to_hsla()
}

/// Buttons on Welcome.
pub fn control_welcome() -> f32 {
    look::control_card() + 4.0
}

/// The three heights of a labelled button (`look::ButtonSize`).
#[derive(Clone, Copy, PartialEq)]
pub enum Size {
    Row,
    Card,
    Welcome,
}

/// Kit's variants as Welcome uses them.
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// Kit's secondary: a light fill and an edge.
    Plain,
    Primary,
    Danger,
}

/// A labelled button (`look::button`): round 6, the label at the small
/// size with an optional 14 px icon. A disabled one is faded and takes no
/// presses.
pub fn button(label: &str, icon_name: Option<&str>, kind: Kind, size: Size) -> View {
    let p = wp();
    let (h, pad) = match size {
        Size::Row => (look::control_row(), look::GAP_8),
        Size::Card => (look::control_card(), 12.0),
        Size::Welcome => (control_welcome(), 14.0),
    };
    let secondary = AdaptiveColor::new(hex(0xF5F5F5), hex(0x262626));
    let (bg, fg, edge) = match kind {
        Kind::Plain => (secondary, p.text, p.line),
        Kind::Primary => (p.accent, look::primary_text(), p.accent),
        Kind::Danger => (
            p.err,
            AdaptiveColor::new(hex(0xFFFFFF), hex(0xFFFFFF)),
            p.err,
        ),
    };
    let mut b = view()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .h(px(h))
        .px(px(pad))
        .gap(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .border_1()
        .border_color(edge)
        .bg(bg)
        .cursor_pointer()
        .role(AccessibilityRole::Button)
        .label(label.to_string());
    b = match kind {
        Kind::Plain => b.hover(move |s| s.bg(p.ink(look::BUTTON_HOVER + 4.0))),
        _ => b.hover(|s| s.opacity(0.9)),
    };
    if let Some(name) = icon_name {
        b = b.child(icon(name, look::icon, fg));
    }
    b.child(
        text(label.to_string())
            .text_size(move || px(look::label()))
            .text_color(fg)
            .number_of_lines(1),
    )
    .active(|s| s.opacity(0.8))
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

/// Kit's small switch: a 28 × 16 track, a 12 px thumb, the accent when on.
pub fn switch(on: bool, usable: bool, label: &str, change: impl Fn(bool) + 'static) -> View {
    let p = wp();
    let track = if on {
        p.accent
    } else {
        AdaptiveColor::new(hex(0xE5E5E5), hex(0x262626).alpha(0.8))
    };
    let thumb = if on {
        AdaptiveColor::new(hex(0xFFFFFF), hex(0x142844))
    } else {
        AdaptiveColor::new(hex(0xFFFFFF), hex(0xFAFAFA))
    };
    let s = view()
        .w(px(28.0))
        .h(px(16.0))
        .flex_shrink_0()
        .rounded(px(8.0))
        .bg(track)
        .p(px(2.0))
        .flex_row()
        .justify_start()
        .when(on, |v| v.justify_end())
        .role(AccessibilityRole::Switch)
        .label(label.to_string())
        .child(view().size(px(12.0)).rounded_full().bg(thumb));
    if usable {
        s.cursor_pointer().on_press(move || change(!on))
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

/// A slider beside the small switch, in its colours: a 4-point rail (the
/// switch's off track), the accent from its start to the thumb, a raised
/// 16-point thumb, and a short mark under the rail at `mark` (a default).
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
    let rail = AdaptiveColor::new(hex(0xE5E5E5), hex(0x262626).alpha(0.8));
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
        .range_style(move |s| s.rounded_full().bg(p.accent))
        .thumb_style(move |s| look::raise(s.size(px(SLIDER_THUMB)).rounded_full().bg(thumb)))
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
    let p = wp();
    let bx = view()
        .size(move || px(look::icon()))
        .flex_shrink_0()
        .rounded(px(4.0))
        .border_1()
        .items_center()
        .justify_center();
    let bx = if on {
        bx.bg(p.accent).border_color(p.accent).child(icon(
            "check",
            look::icon_tick,
            look::primary_text(),
        ))
    } else {
        bx.border_color(p.ink(40.0))
    };
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .cursor_pointer()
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
        .child(text(label.to_string()).number_of_lines(1))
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
        track = track.child(
            look::tab(label, picked == Some(i))
                .cursor_pointer()
                .on_press(move || choose(i)),
        );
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

/// Drawing for the main window's Start page: provided over it, so the
/// boxes and choices drawn there (Recent, Start an Analysis and its steps)
/// take its stronger line ([`box_line`]).
#[derive(Clone, Copy)]
pub struct OnStartPage;

/// The hairline of a box or a choice: `look::start_line` on the Start
/// page, else the line. Buttons, menus and dialogs keep the line.
pub fn box_line() -> AdaptiveColor {
    if use_context::<OnStartPage>().is_some() {
        look::start_line()
    } else {
        wp().line
    }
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
            cell = cell.border_t(px(1.0)).border_t_color(line);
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

/// A one-line text field (Kit's small Input): 26 high, an edge, round 6.
pub fn field(value: Signal<String>, placeholder: &str) -> Input {
    let p = wp();
    nsh_core::element::input()
        .value(move || value.get())
        .on_change(move |t: &str| value.set(t.to_string()))
        .placeholder(placeholder.to_string())
        .placeholder_color(move || if dark() { p.muted.dark } else { p.muted.light })
        .auto_correct(false)
        .auto_capitalize(AutoCapitalize::None)
        .h(move || px(look::control_card()))
        .px(px(look::GAP_8))
        .rounded(px(look::CONTROL_RADIUS))
        .border_1()
        .border_color(p.line)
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
    dialog_of_width(card, 560.0, close)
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
                        .p(px(20.0))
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
        row.cursor_pointer()
            .hover(move |s| s.bg(p.ink(look::MENU_TINT)))
            .active(|s| s.opacity(0.8))
            .on_press(act)
    } else {
        row.opacity(0.4)
    }
}

pub fn menu_separator() -> View {
    view()
        .h(px(1.0))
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

/// A pop-up's soft shadow: the shadow colour at 35%, 8 down, 24 blur.
pub fn popup_shadow(dark: bool) -> BoxShadow {
    let shadow = palette().shadow;
    let c = if dark { shadow.dark } else { shadow.light };
    BoxShadow {
        offset_x: px(0.0),
        offset_y: px(8.0),
        blur: px(24.0),
        spread: px(0.0),
        color: c.alpha(c.a * 0.35).into(),
        inset: false,
    }
}
