//! The one kernel picker (`docs/design/look-refresh-plan.md`, the shared
//! rules; Juanjose, 2026-11-26): the Console's, a notebook's and project
//! settings' lists are built from these pieces, on the floating menu
//! surface. Groups are named with their language's mark, each kernel row
//! carries its language's mark, the picked one is tinted neutrally with
//! its check at the right, an R without IRkernel is offered below, and an
//! empty list says so and offers R and Python.

use nsh_core::prelude::*;

use super::language_icon;
use crate::icons::{icon, picture};
use crate::look::{self, palette};

/// The list's floating surface (the menu's, 240 to 420 wide).
pub fn surface() -> View {
    look::menu().min_w(px(240.0)).max_w(px(420.0))
}

/// A group's name: its language's mark, then the name, small, semibold
/// and muted. The first group sits close to the top.
pub fn heading(title: &str, language: Option<&str>, first: bool) -> View {
    let p = palette();
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_4))
        .pt(px(if first { look::GAP_2 } else { look::GAP_8 }))
        .pb(px(1.0))
        .px(px(look::GAP_6))
        .child(
            language
                .and_then(language_icon)
                .map(|mark| picture(mark, look::icon_small)),
        )
        .child(
            text(title.to_string())
                .text_size(move || px(look::group_heading()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.muted),
        )
}

/// One kernel (or running session) in the list.
#[derive(Clone, Default)]
pub struct Row {
    /// Its language, for the mark at the left.
    pub language: String,
    /// "R 4.6.2 · Ark", or "analysis.R · R 4.6.2 · Ark" for a session.
    pub name: String,
    /// Why it is suggested ("Used last time"), muted, after the name.
    pub note: Option<String>,
    /// A faint line under the name (its environment).
    pub detail: Option<String>,
    /// A running session's status dot, after the name.
    pub dot: Option<AdaptiveColor>,
    /// The session is at work: the running mark at the dot's size in its
    /// place (Juanjose, 2026-12-18).
    pub working: bool,
    /// The one in use.
    pub picked: bool,
    pub test_id: String,
}

/// A kernel's row: a menu row with its language's mark, tinted under the
/// pointer and while picked, its check at the right.
pub fn row(r: Row, press: impl Fn() + 'static) -> View {
    let p = palette();
    let picked = r.picked;
    let mark = language_icon(&r.language);
    view()
        .flex_row()
        .items_center()
        .min_h(move || px(look::menu_row_h()))
        .px(px(look::GAP_6))
        .gap(move || px(look::icon_gap()))
        .rounded(px(look::CONTROL_RADIUS))
        .hover(move |s| s.bg(p.ink(look::MENU_TINT)))
        .style_when(move || picked, move |s| s.bg(p.ink(look::MENU_TINT)))
        .role(AccessibilityRole::Menuitem)
        .label(r.name.clone())
        .test_id(&r.test_id)
        .on_press(press)
        .child(
            view()
                .w(move || px(look::icon()))
                .flex_none()
                .child(mark.map(|m| picture(m, look::icon))),
        )
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(look::GAP_6))
                        .child(
                            text(r.name)
                                .number_of_lines(1)
                                .text_overflow(nsh_core::EllipsizeMode::Tail),
                        )
                        .child(r.dot.map(|dot| {
                            if r.working {
                                look::motion::running_dot(look::BUSY_DOT)
                            } else {
                                look::dot(dot)
                            }
                        }))
                        .child(r.note.map(|n| text(n).text_color(p.muted))),
                )
                .child(r.detail.map(|d| {
                    text(d)
                        .text_size(move || px(look::small()))
                        .text_color(p.faint)
                        .number_of_lines(1)
                        .text_overflow(nsh_core::EllipsizeMode::Tail)
                })),
        )
        .child(picked.then(|| icon("check", look::icon, p.text)))
}

/// An action below the kernels ("Install IRkernel for R 4.5.1…", "Open R
/// and Python…"): a + (or `lead`), the words, and a faint line under.
pub fn action(
    lead: &str,
    label: String,
    detail: Option<String>,
    test_id: &str,
    press: impl Fn() + 'static,
) -> View {
    let p = palette();
    view()
        .flex_row()
        .items_center()
        .min_h(move || px(look::menu_row_h()))
        .px(px(look::GAP_6))
        .gap(move || px(look::icon_gap()))
        .rounded(px(look::CONTROL_RADIUS))
        .hover(move |s| s.bg(p.ink(look::MENU_TINT)))
        .role(AccessibilityRole::Menuitem)
        .label(label.clone())
        .test_id(test_id)
        .on_press(press)
        .child(view().w(move || px(look::icon())).flex_none().child(icon(
            lead,
            look::icon,
            p.muted,
        )))
        .child(
            view()
                .min_w(px(0.0))
                .child(text(label))
                .child(detail.map(|d| {
                    text(d)
                        .text_size(move || px(look::small()))
                        .text_color(p.faint)
                        .number_of_lines(1)
                        .text_overflow(nsh_core::EllipsizeMode::Tail)
                })),
        )
}

/// No kernel to list: says so, and offers Welcome's R and Python page for
/// `host`, where R and Python are found or installed.
pub fn empty(host: &str, close: impl Fn() + 'static) -> View {
    let p = palette();
    let host = host.to_string();
    view()
        .child(
            view()
                .px(px(look::GAP_6))
                .py(px(look::GAP_4))
                .child(text("No kernels found").text_color(p.muted)),
        )
        .child(action(
            "settings",
            "Open R and Python…".into(),
            None,
            "kernel-menu-r-and-python",
            move || {
                close();
                crate::locked::open_r_and_python(&host);
            },
        ))
}

/// A kernel that was chosen but can't be used, and why, at the top.
pub fn unavailable(name: &str, why: &str) -> View {
    let p = palette();
    view()
        .px(px(look::GAP_6))
        .py(px(look::GAP_4))
        .child(text(name.to_string()).text_color(p.err))
        .child(text(why.to_string()).text_color(p.faint))
}
