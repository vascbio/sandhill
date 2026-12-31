//! A web page or an HTML widget under its chunk: the page in a box of one
//! height, so that it is never drawn anew for its height, then a line with
//! its name and Open in the Viewer. What a page may load, open and reach is
//! what it may under a notebook's cell, and the way back from a link that
//! was followed in it is the same too (`web_result`).
//!
//! A page starts once its block has been in view for a moment, then keeps
//! what the reader did in it as long as it is alive (`live`); until then
//! its box says that it loads. In a folder that isn't trusted there is the
//! line alone, and nothing runs unasked.

use std::cell::Cell;
use std::rc::Rc;

use nsh_core::element::cleanup;
use nsh_core::prelude::*;
use nsh_core::{TouchEvent, TouchPhase};
use serde_json::Value;

use super::live::{Live, REST, SETTLE};
use crate::look::{self, palette};
use crate::notebook::{self, Page};
use crate::web_result::Place;
use crate::workbench::Workbench;

/// A web result: a page made anew only when another run left it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Found {
    pub run: String,
    pub page: Page,
    pub title: String,
}

impl Found {
    /// The web page in `output`, which run `run` left.
    pub fn new(run: &str, output: &Value) -> Option<Found> {
        Some(Found {
            run: run.into(),
            page: notebook::kept_page(output)?,
            title: notebook::page_title(output),
        })
    }
}

/// How tall a web result is before it is drawn.
pub(super) fn height(trusted: bool) -> f32 {
    let line = look::control_row();
    if trusted {
        look::PAGE_HEIGHT + look::GAP_4 + line
    } else {
        line
    }
}

/// The web result `found` of the chunk with `key`, in `block`.
pub(super) fn result(
    wb: &Workbench,
    live: &Live,
    block: SharedString,
    key: u64,
    found: &Found,
) -> AnyElement {
    let restricted = wb.restricted_signal();
    let (page_wb, live, page) = (wb.clone(), live.clone(), found.page.clone());
    let place = Place::new();
    view()
        .gap(px(look::GAP_4))
        .child(dynamic(move || {
            (!restricted.get()).then(|| shown(&page_wb, &live, block.clone(), page.clone(), place))
        }))
        .child(line(wb, key, found, place))
        .into_element()
}

/// The page itself, or what stands in its box in its place.
fn shown(wb: &Workbench, live: &Live, block: SharedString, page: Page, place: Place) -> AnyElement {
    // The page's name while it is alive, and why there is none.
    let started = signal(None::<u64>);
    let failed = signal(None::<String>);
    let alive = {
        let live = live.clone();
        computed(move || started.get().filter(|uid| live.has(*uid)))
    };
    let in_view = {
        let (live, block) = (live.clone(), block.clone());
        computed(move || live.is_in_view(&block))
    };
    // The same name for when the block goes, and its signals with it.
    let last = Rc::new(Cell::new(None::<u64>));
    {
        let (live, last) = (live.clone(), last.clone());
        effect(move || {
            if !in_view.get() || alive.get().is_some() || failed.with(Option::is_some) {
                return;
            }
            let (live, block, last) = (live.clone(), block.clone(), last.clone());
            // Ends with this effect: when the block leaves the screen first.
            spawn(async move {
                timer(REST).await;
                last.set(Some(live.starts(block)));
                started.set(last.get());
            });
        });
    }
    {
        let live = live.clone();
        cleanup(move || {
            if let Some(uid) = last.get() {
                live.ended(uid);
            }
        });
    }
    // It settles once it has loaded, and again when it loads again.
    let loads = {
        let live = live.clone();
        computed(move || alive.get().map(|uid| (uid, live.loads(uid))))
    };
    {
        let live = live.clone();
        effect(move || {
            let Some((uid, 1..)) = loads.get().filter(|_| in_view.get()) else {
                return;
            };
            let live = live.clone();
            // Ends with this effect, as above.
            spawn(async move {
                timer(SETTLE).await;
                live.settled(uid);
            });
        });
    }
    // One that starts again starts with the result.
    effect(move || {
        if alive.get().is_none() {
            place.at_result();
        }
    });
    let pressed = live.clone();
    let (wb, live) = (wb.clone(), live.clone());
    let body = dynamic(move || {
        if let Some(why) = failed.get() {
            return said(why, Some(Box::new(move || failed.set(None))));
        }
        let Some(uid) = alive.get() else {
            return said("Loading the page…".into(), None);
        };
        let (live, at) = (live.clone(), live.clone());
        let loaded = move || at.loaded(uid);
        // Out of view it starts again when it comes back; in view, when
        // asked: a page that ends its process each time must not go on.
        let ended = move |why: String| {
            batch(|| {
                if in_view.get_untracked() {
                    failed.set(Some(why));
                }
                live.ended(uid);
            });
        };
        running(&wb, page.clone(), place, loaded, ended)
    });
    // In a box that hands on the wheel at its edge, as a cell's outputs are:
    // over a page that has no more to scroll, the document scrolls.
    scroll()
        .bounces(false)
        .h(px(look::PAGE_HEIGHT))
        .on_touch(move |touch: &TouchEvent| {
            if touch.phase == TouchPhase::Start
                && let Some(uid) = alive.get_untracked()
            {
                pressed.used(uid);
            }
        })
        .child(crate::cells::web_frame().child(body))
        .into_element()
}

/// A page that is alive: read, then shown. `loaded` hears when it has
/// loaded, `ended` why it is not alive.
fn running(
    wb: &Workbench,
    page: Page,
    place: Place,
    loaded: impl Fn() + Clone + 'static,
    ended: impl Fn(String) + Clone + 'static,
) -> AnyElement {
    let by_address = matches!(page, Page::File(_) | Page::Url(_));
    let source = signal(None::<String>);
    let (wb, failed) = (wb.clone(), ended.clone());
    spawn(async move {
        match read(&wb, page).await {
            Ok(read) => source.set(Some(read)),
            Err(err) => failed(format!("The page could not be shown: {err:#}")),
        }
    });
    dynamic(move || {
        let Some(source) = source.get() else {
            return said("Loading the page…".into(), None);
        };
        let page = place.page(by_address, source, loaded.clone(), ended.clone());
        page.into_element()
    })
    .into_element()
}

/// `words` in the middle of a page's box, with Show Again when it can.
fn said(words: String, again: Option<Box<dyn Fn()>>) -> AnyElement {
    let p = palette();
    view()
        .size_full()
        .items_center()
        .justify_center()
        .gap(px(look::GAP_8))
        .bg(look::liquid::washed(p.chunk))
        .child(
            text(words)
                .text_size(move || px(look::small()))
                .text_color(p.muted)
                .test_id("page-says"),
        )
        .child(again.map(|again| {
            crate::viewers::bar_button(Some("refresh"), "Show Again")
                .test_id("page-again")
                .on_press(again)
        }))
        .into_element()
}

/// What shows `page`: its HTML, or its address.
async fn read(wb: &Workbench, page: Page) -> anyhow::Result<String> {
    match page {
        Page::Html(html) => Ok(html),
        Page::Url(address) => Ok(address),
        page => {
            let daemon = wb.daemon();
            let daemon = daemon.ok_or_else(|| anyhow::anyhow!("not connected"))?;
            crate::workbench::page_source(&daemon, page, wb.page_path()).await
        }
    }
}

/// The result's name, Open in the Viewer, and the way back to it after a
/// link was followed: last, so that nothing moves as it comes.
fn line(wb: &Workbench, key: u64, found: &Found, place: Place) -> View {
    let p = palette();
    let (wb, page, title) = (wb.clone(), found.page.clone(), found.title.clone());
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_8))
        .child(
            text(found.title.clone())
                .text_size(move || px(look::small()))
                .text_color(p.muted)
                .number_of_lines(1),
        )
        .child(
            crate::viewers::bar_button(Some("viewer"), "Open in the Viewer")
                .test_id("result-open-viewer")
                .on_press(move || {
                    crate::panes::viewer::show_page(
                        &wb,
                        format!("quarto-result:{key}:{title}"),
                        title.clone(),
                        page.clone(),
                    );
                    // Its column may be hidden.
                    wb.layout.open(crate::layout::RightTab::Viewer);
                }),
        )
        .child(place.back())
}
