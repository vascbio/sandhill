//! A table wider than its page: it scrolls sideways, and fades out at the
//! edge where more of it lies beyond, so it shows that it goes on (Juanjose,
//! 2026-12-23). The Guides', Welcome's and Explore a Table's tables share
//! this.

use std::cell::OnceCell;
use std::rc::Rc;

use nsh_base::{DataTable, DataTableApi};
use nsh_core::FadingEdge;
use nsh_core::prelude::*;

use super::TABLE_FADE;

/// The sideways scroller of a table or a plate that may be wider than the
/// page. The Mac masks what is drawn: nothing lies over the table to take a
/// click, nothing is drawn again as it scrolls, and one that fits has no
/// fade.
pub fn sideways() -> Scroll {
    scroll()
        .horizontal()
        .fading_edge_length(|| FadingEdge::both(px(TABLE_FADE)))
}

/// The same fade for nsh's `DataTable`, which makes only the cells in view
/// and draws them apart from the layer that scrolls, so its scroller has
/// nothing to fade: the whole table is masked by where its columns are.
/// `table` is the one `at` was given to, and fills this. How far it is
/// scrolled is kept in `scrolled`, where one made again starts.
pub fn fading(table: impl IntoElement, at: ComponentRef<DataTable>, scrolled: Signal<f32>) -> View {
    // The table answers once it is there.
    let api = Rc::new(OnceCell::<Rc<DataTableApi>>::new());
    let (there, placed) = (signal(false), signal(false));
    let (table_is, moved) = (api.clone(), api.clone());
    let stops = computed(move || {
        there.get();
        api.get().map(|api| stops(api)).unwrap_or_default()
    });
    effect(move || {
        if placed.get()
            && let Some(api) = moved.get()
        {
            scrolled.set(api.columns_scroll_tracked().2.0);
        }
    });
    view()
        .size_full()
        .on_layout(move |_: &Bounds<Points>| {
            if there.get_untracked() {
                return;
            }
            let Some(api) = at.api::<DataTableApi>() else {
                return;
            };
            let _ = table_is.set(api.clone());
            there.set(true);
            // The Mac takes a place only once it has drawn the table.
            request_animation_frame(move |_| {
                let to = scrolled.get_untracked();
                if to > 0.0 {
                    api.scroll_columns(px(to));
                }
                placed.set(true);
            });
        })
        .mask_linear(deg(90.0), move || stops.get())
        .child(table)
}

/// The mask over a table whose columns are where `api` has them, by the
/// rule every scroller of nsh fades by: none when they all show.
fn stops(api: &DataTableApi) -> Vec<ColorStop> {
    let (viewport, total, offset) = api.columns_scroll_tracked();
    let (left, right) =
        nsh_core::scroll::fading_edges(FadingEdge::both(px(TABLE_FADE)), viewport, total, offset);
    if !left.is_visible() && !right.is_visible() {
        return Vec::new();
    }
    let shown = |opacity: f32, at: f32| ColorStop::from((black().opacity(opacity), percentage(at)));
    vec![
        shown(left.edge_opacity(), 0.0),
        shown(1.0, left.length.0 / viewport.0),
        shown(1.0, 1.0 - right.length.0 / viewport.0),
        shown(right.edge_opacity(), 1.0),
    ]
}
