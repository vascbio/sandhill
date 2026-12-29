//! The frame every figure's Options… dialog shares: the Guides' figures
//! (Juanjose, 2026-12-15: "最好用新对话窗口来设置参数，而不是新的页面"),
//! and Western blot's blot for a figure, the image Guide's SuperPlots and
//! Statistics and graphs (Q1378). A card on the floating surface over the
//! window that dims what is behind it a little: the figure on the left,
//! the options in a column on the right that scrolls inside the card when
//! it is taller than the window, the buttons under them. Escape is
//! Cancel. The page under it is left as it was, where it was scrolled to;
//! a change draws nothing until Preview or Keep.
//!
//! Each dialog keeps its choices in a signal of its own, not in its page's
//! state, so a change made in it never draws the page again; and it draws
//! its status, its picture and its options in regions of their own, so a
//! drawing that comes back never makes the fields again under the
//! keyboard.

use std::rc::Rc;

use nsh_core::prelude::*;

use super::{gives_way, gp, line, small_button};
use crate::look::motion::Moves as _;
use crate::look::{self, Floats as _};
use crate::quick::guided::view::bold;
use crate::welcome::widgets::Kind;

/// What the status says while nothing is drawing and the options differ
/// from the picture.
pub const CHANGED: &str = "Changed: Preview draws it, Keep saves it.";

/// The dialog's parts.
pub struct Frame {
    /// The card's test id; the dimmed layer's is `{id}-dialog`.
    pub id: String,
    pub head: AnyElement,
    pub figure: AnyElement,
    pub column: AnyElement,
    /// The figure's and the column's widths with the gap between.
    pub width: f32,
    /// A line under both, above the buttons.
    pub below: Option<AnyElement>,
    pub foot: AnyElement,
    /// Escape.
    pub cancel: Rc<dyn Fn()>,
}

/// The dimmed layer with the card in its middle.
pub fn dialog(frame: Frame) -> View {
    let cancel = frame.cancel.clone();
    look::on_escape(move || cancel());
    let body = view()
        .flex_row()
        .items_start()
        .gap(px(look::GAP_12))
        .child(frame.figure)
        .child(frame.column);
    // Taller than the window, the options scroll inside the card; its head
    // and buttons stay in view.
    let card = view()
        .w(px(frame.width + 2.0 * look::CARD_PAD))
        .max_w(relative(0.95))
        .max_h(relative(0.92))
        .gap(px(look::GAP_8))
        .p(px(look::CARD_PAD))
        .on_float()
        .rises_in()
        .test_id(&frame.id)
        // A click on the card is not outside it.
        .on_press(|| {})
        .child(frame.head)
        .child(scroll().flex_shrink(1.0).min_h(px(0.0)).child(body))
        .children(frame.below)
        .child(frame.foot);
    view()
        .absolute()
        .inset_0()
        .items_center()
        .justify_center()
        .bg(look::palette().scrim)
        .test_id(&format!("{}-dialog", frame.id))
        .child(card)
}

/// The head: the title in bold, what it is of, and the status at the right
/// (a region of its own, with `{id}-status`). A long name gives way to them.
pub fn head(title: String, of: Option<String>, status: impl IntoElement) -> View {
    let p = gp();
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .child(bold(title).flex_none())
        .children(
            of.map(|of| {
                gives_way(line(format!("· {of}"), p.muted), of).test_id("options-dialog-of")
            }),
        )
        .child(view().flex_1())
        .child(view().flex_none().child(status))
}

/// A button of the dialog's foot: its words, whether it can be pressed,
/// what it does and its test id.
pub struct Button {
    pub label: &'static str,
    pub on: bool,
    pub act: Rc<dyn Fn()>,
    pub id: String,
}

impl Button {
    pub fn new(label: &'static str, on: bool, id: &str, act: impl Fn() + 'static) -> Self {
        Self {
            label,
            on,
            act: Rc::new(act),
            id: id.to_string(),
        }
    }

    fn view(self, kind: Kind) -> View {
        let act = self.act;
        small_button(self.label, kind, self.on, move || act())
            .flex_none()
            .test_id(&self.id)
    }
}

/// The buttons: Reset at the left when the figure has one, a note in the
/// room between, then Preview, Cancel and Keep.
pub fn foot(
    reset: Option<Button>,
    note: Option<AnyElement>,
    preview: Button,
    cancel: Button,
    keep: Button,
) -> View {
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_8))
        .children(reset.map(|b| b.view(Kind::Plain)))
        // The note takes the room between, shortened before it can push
        // Cancel and Keep out of the card.
        .child(match note {
            Some(note) => view().flex_1().min_w(px(0.0)).items_end().child(note),
            None => view().flex_1(),
        })
        .child(preview.view(Kind::Plain))
        .child(cancel.view(Kind::Plain))
        .child(keep.view(Kind::Primary))
}

/// A muted status line with its test id, for [`head`].
pub fn status(words: impl Into<String>, id: &str) -> Text {
    line(words, gp().muted).test_id(id)
}
