//! A table wider than its page: it scrolls sideways, and fades out at the
//! edge where more of it lies beyond, so it shows that it goes on (Juanjose,
//! 2026-12-23). The Guides', Welcome's and Explore a Table's tables share
//! this.

use std::cell::OnceCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use nsh_base::{DataTable, DataTableApi, DataTableElement, DataTableEvent};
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

/// Where a table's scrolling cells are, as its `on_scroll` tells it once it
/// is laid out and at each change.
#[derive(Clone, Copy, PartialEq)]
struct Seen {
    place: Point<Points>,
    total: Size<Points>,
    viewport: Size<Points>,
}

/// How long a table that grew may take to have its new size after a cell of
/// it was asked for.
const SETTLES: Duration = Duration::from_secs(1);

/// What a page keeps of its `DataTable` while it makes the table again: how
/// far it is scrolled, and a cell to bring into view when that is asked
/// for. Nothing else moves the table (Juanjose, 2026-12-23).
#[derive(Clone, Copy)]
pub struct Kept {
    place: Signal<Point<Points>>,
    asked: Signal<Option<Asked>>,
    /// Where the columns were as a cell was asked for.
    rests: Signal<Option<Points>>,
    made: Signal<bool>,
    room: Signal<Option<Points>>,
}

/// A cell's row, none for the header's, and its column.
pub type CellAt = (Option<u32>, String);

#[derive(Clone, PartialEq)]
struct Asked {
    cell: CellAt,
    clear: Points,
    until: Instant,
}

impl Default for Kept {
    /// A table at its start, owned by the current owner.
    fn default() -> Self {
        Kept {
            place: signal(Point::default()),
            asked: signal(None),
            rests: signal(None),
            made: signal(true),
            room: signal(None),
        }
    }
}

impl Kept {
    /// Brings `cell` into view by no more than that takes: one that shows
    /// whole stays where it is. A column that has to move stops `clear` of
    /// the edge.
    pub fn show(&self, cell: CellAt, clear: f32) {
        self.asked.set(Some(Asked {
            cell,
            clear: px(clear),
            until: Instant::now() + SETTLES,
        }));
    }

    /// Whether the picked cell is made: one scrolled out of view isn't
    /// (tracked).
    pub fn made(&self) -> bool {
        self.made.get()
    }

    /// How far it is from the picked cell's start to the table's edge, once
    /// the table is laid out (tracked).
    pub fn room(&self) -> Option<Points> {
        self.room.get()
    }

    /// The picked cell is typed in: it is in view by now, and its column
    /// growing with the text moves the table no more.
    pub fn stay(&self) {
        if self.made.get_untracked() && self.asked.with_untracked(Option::is_some) {
            self.asked.set(None);
        }
    }
}

/// The same fade for nsh's `DataTable`, which makes only the cells in view
/// and draws them apart from the layer that scrolls, so its scroller has
/// nothing to fade: the whole table is masked by where its columns are.
/// `table` is the one `at` was given to, and fills this; `picked` is its
/// picked cell.
pub fn fading(
    table: DataTableElement,
    at: ComponentRef<DataTable>,
    kept: Kept,
    picked: Memo<CellAt>,
) -> View {
    // The table answers once it is there.
    let table_is = Rc::new(OnceCell::<Rc<DataTableApi>>::new());
    let there = signal(false);
    let seen = signal(None::<Seen>);
    // One made again is drawn where the one before it was from the first:
    // sent there once it was laid out, it showed its start until then.
    let table =
        table
            .start_offset(kept.place.get_untracked())
            .on_scroll(move |event: &DataTableEvent| {
                if let &DataTableEvent::Scroll(place, total, viewport) = event {
                    seen.set(Some(Seen {
                        place,
                        total,
                        viewport,
                    }));
                }
            });
    let api = {
        let table_is = table_is.clone();
        move || there.get().then(|| table_is.get().cloned()).flatten()
    };
    let laid_out = computed(move || seen.with(Option::is_some));
    let once_laid_out = {
        let api = api.clone();
        move || laid_out.get().then(&api).flatten()
    };
    let stops = computed({
        let api = api.clone();
        move || {
            api()
                .zip(seen.get())
                .map(|(api, seen)| stops(&api, seen, kept, &picked.get().1))
                .unwrap_or_default()
        }
    });
    // Where it is scrolled is kept.
    let moved = computed(move || seen.get().map(|seen| seen.place));
    effect(move || {
        if let Some(place) = moved.get() {
            // Scrolled by hand: the cell asked for may go out of view.
            let to = kept.place.get_untracked();
            if !near(place.x, to.x) || !near(place.y, to.y) {
                kept.asked.set(None);
            }
            kept.place.set(place);
        }
    });
    let extent = computed(move || seen.get().map(|seen| (seen.total, seen.viewport)));
    effect({
        let api = once_laid_out.clone();
        move || {
            // Asked again as a table that grew has its new size.
            extent.get();
            let (Some(asked), Some(api)) = (kept.asked.get(), api()) else {
                return;
            };
            if Instant::now() > asked.until {
                return;
            }
            let (row, column) = &asked.cell;
            let from = kept.place.get_untracked();
            let to = api.place_showing(from, *row, column, asked.clear);
            if to != from {
                kept.place.set(to);
                api.scroll_to_offset(to, None);
            }
            kept.rests.set(Some(to.x));
        }
    });
    let laid = once_laid_out.clone();
    effect(move || {
        let room = laid().zip(seen.get()).and_then(|(api, seen)| {
            let (start, _) = api.column_tracked(&picked.get().1)?;
            Some(seen.viewport.width + seen.place.x - start)
        });
        if kept.room.get_untracked() != room {
            kept.room.set(room);
        }
    });
    effect(move || {
        let made = once_laid_out().is_none_or(|api| {
            let (row, column) = picked.get();
            api.makes_tracked(row, &column)
        });
        if kept.made.get_untracked() != made {
            kept.made.set(made);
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
            let _ = table_is.set(api);
            there.set(true);
        })
        .mask_linear(deg(90.0), move || stops.get())
        .child(table)
}

/// The same place, on a screen that keeps whole or half points.
fn near(a: Points, b: Points) -> bool {
    (a - b).abs() < px(1.0)
}

/// The mask over a table whose columns are where it was `seen`, by the
/// rule every scroller of nsh fades by: none when they all show. An edge
/// the picked cell was picked at doesn't fade until the table is scrolled,
/// so that the cell is read and typed in where it is.
fn stops(api: &DataTableApi, seen: Seen, kept: Kept, picked: &str) -> Vec<ColorStop> {
    let (viewport, offset) = (seen.viewport.width, seen.place.x);
    let (mut left, mut right) = nsh_core::scroll::fading_edges(
        FadingEdge::both(px(TABLE_FADE)),
        viewport,
        seen.total.width,
        offset,
    );
    let rests = kept.rests.get();
    if rests.is_some_and(|rests| near(rests, offset))
        && let Some((start, end)) = api.column_tracked(picked)
    {
        let (start, end) = (start - offset, end - offset);
        if start < left.length && end > px(0.0) {
            left.strength = 0.0;
        }
        if end > viewport - right.length && start < viewport {
            right.strength = 0.0;
        }
    }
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
