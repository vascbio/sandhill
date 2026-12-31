//! How far the scroll view around a document's editors or its rendered
//! text is scrolled (a notebook's cells, a rendered Markdown page), so that
//! its tab comes back to the same place. A document has one of them at most;
//! an editor that scrolls by itself keeps its own (`Find::leave`).

use std::cell::Cell;
use std::rc::Rc;

use nsh_core::element::after_render;
use nsh_core::prelude::*;

#[derive(Clone, Default)]
pub struct PageScroll(Rc<Inner>);

#[derive(Default)]
struct Inner {
    /// 0 while there is none.
    at: Cell<f32>,
    /// Where the scroll view about to be made was left.
    left: Cell<Option<f32>>,
}

impl PageScroll {
    /// How far it is scrolled, as another document takes its place.
    pub fn leave(&self) -> f32 {
        self.0.left.take().unwrap_or(self.0.at.get())
    }

    /// The scroll view made next was left at `y`.
    pub fn come_back(&self, y: f32) {
        self.0.left.set(Some(y));
    }

    /// The document closed.
    pub fn clear(&self) {
        self.0.left.set(None);
    }

    /// `page`, followed as it scrolls, and put back where it was left. `over`
    /// is how much of its top something floats over, its content's inset: nsh
    /// counts offsets from under it, so its top is at less than nothing.
    pub fn follow(
        &self,
        page: Scroll,
        holder: ElementRef,
        over: impl Fn() -> f32 + Copy + 'static,
    ) -> Scroll {
        let (put, scrolled, gone) = (self.0.clone(), self.0.clone(), self.0.clone());
        cleanup(move || gone.at.set(0.0));
        after_render(move || {
            if holder.node().is_some()
                && let Some(y) = put.left.take()
            {
                put.at.set(y);
                holder.scroll_to(point(px(0.0), px(y - untracked(over))), false);
            }
        });
        page.element_ref(&holder)
            .on_scroll(move |e: &ScrollEvent| scrolled.at.set(e.offset.y.0 + untracked(over)))
    }
}
