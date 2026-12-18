//! Sandhill's popups over the code editor, drawn by Sandhill rather than
//! nsh (nsh-rewrite plan, "Completion, hover and documentation popups"):
//!
//! - the completion list's lettered, coloured badges, matching the previous
//!   app's GPUI Component styling;
//! - the documentation beside the list: one fixed size (440 × 280 at
//!   first; its edges drag to resize it for the window), Markdown in the
//!   interface font with code in the code font, shown 3 s after typing
//!   stops or at once on Tab, filled by asking the language server 120 ms
//!   after an item without documentation is selected.
//!
//! Both reach nsh's list through `EditorCompletionLook`, Sandhill's patch to
//! nsh-base (`app/vendor/nsh-base/SANDHILL.md`).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use nsh_base::editor::{EditorCompletionItem, EditorCompletionKind, EditorCompletionLook};
use nsh_core::prelude::*;

use crate::look::Pops as _;
use crate::look::{self, palette};
use crate::workbench::Workbench;

/// The documentation waits this long after the last new items (typing).
const DOCS_DELAY: Duration = Duration::from_secs(3);
/// A selected item without documentation is looked up after this long.
const DOCS_PAUSE: Duration = Duration::from_millis(120);
/// The documentation panel's first size, and its smallest.
const DOC_SIZE: (f32, f32) = (440.0, 280.0);
const DOC_MIN: (f32, f32) = (220.0, 100.0);
/// The documentation panel's state, one per window.
#[derive(Clone)]
pub struct Docs {
    /// The selected item's documentation, once known (empty: none).
    text: Signal<Option<String>>,
    /// The pause after typing has passed (or Tab asked).
    ready: Signal<bool>,
    /// The panel's size, kept while the window is open.
    size: Signal<(f32, f32)>,
    /// What the size was when a drag started.
    dragged_from: Signal<(f32, f32)>,
    generation: Rc<Cell<u64>>,
    now: Rc<Cell<bool>>,
    selected: Rc<RefCell<Option<(String, String)>>>,
}

impl Default for Docs {
    fn default() -> Self {
        Docs {
            text: signal(None),
            ready: signal(false),
            size: signal(DOC_SIZE),
            dragged_from: signal(DOC_SIZE),
            generation: Rc::default(),
            now: Rc::default(),
            selected: Rc::default(),
        }
    }
}

impl Docs {
    /// Tab: the documentation shows at once.
    pub fn now(&self) {
        self.now.set(true);
        self.ready.set(true);
    }

    /// New items in the list (typing): the documentation waits again.
    pub fn new_items(&self) {
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        self.selected.replace(None);
        if self.now.take() {
            self.ready.set(true);
            return;
        }
        self.ready.set(false);
        let this = self.clone();
        spawn(async move {
            timer(DOCS_DELAY).await;
            if this.generation.get() == generation {
                this.ready.set(true);
            }
        });
    }

    /// A letter typed (the list may only narrow, with no new items): the
    /// documentation waits for 3 seconds without typing again (Juanjose,
    /// 2026-11-15). Tab's "at once" stays until its list arrives.
    pub fn typing(&self) {
        if self.now.get() {
            return;
        }
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        if self.ready.get_untracked() {
            self.ready.set(false);
        }
        let this = self.clone();
        spawn(async move {
            timer(DOCS_DELAY).await;
            if this.generation.get() == generation {
                this.ready.set(true);
            }
        });
    }

    /// `item` is selected in the list: its documentation, from what the
    /// list was given, else asked for after a moment.
    fn select(&self, wb: &Workbench, item: &EditorCompletionItem) {
        let key = (
            item.label.to_string(),
            item.sort_text.as_deref().unwrap_or("").to_string(),
        );
        if self.selected.borrow().as_ref() == Some(&key) {
            return;
        }
        self.selected.replace(Some(key.clone()));
        let Some(shown) = wb.language.shown(item) else {
            return;
        };
        let (this, wb) = (self.clone(), wb.clone());
        spawn(async move {
            this.text
                .set(super::language::items::docs_markdown(&shown.item));
            if this.text.get_untracked().is_some() {
                return;
            }
            timer(DOCS_PAUSE).await;
            if this.selected.borrow().as_ref() != Some(&key) {
                return;
            }
            let found = wb.language.documentation(&wb, shown).await;
            if this.selected.borrow().as_ref() == Some(&key) {
                this.text.set(found);
            }
        });
    }
}

/// A kind's letter and its colour (light, dark): Kit's Default theme's
/// Tailwind 600 and 400.
fn badge_of(kind: EditorCompletionKind) -> (&'static str, (u32, u32)) {
    use EditorCompletionKind as K;
    const MAGENTA: (u32, u32) = (0x9333ea, 0xc084fc);
    const YELLOW: (u32, u32) = (0xca8a04, 0xfacc15);
    const CYAN: (u32, u32) = (0x0891b2, 0x22d3ee);
    const BLUE: (u32, u32) = (0x2563eb, 0x60a5fa);
    const GREEN: (u32, u32) = (0x16a34a, 0x4ade80);
    const RED: (u32, u32) = (0xdc2626, 0xf87171);
    const MUTED: (u32, u32) = (0x737373, 0xa3a3a3);
    match kind {
        K::Function | K::Constructor => ("f", MAGENTA),
        K::Method => ("m", MAGENTA),
        K::Class | K::Struct | K::Interface => ("C", YELLOW),
        K::Enum => ("E", YELLOW),
        K::TypeParameter => ("T", YELLOW),
        K::Event => ("e", YELLOW),
        K::Module => ("M", CYAN),
        K::Variable => ("v", BLUE),
        K::Field | K::Property => ("p", BLUE),
        K::Constant | K::EnumMember | K::Value => ("c", GREEN),
        K::Keyword => ("k", RED),
        K::Snippet => ("s", MUTED),
        K::File => ("F", MUTED),
        K::Folder => ("D", MUTED),
        K::Operator => ("o", MUTED),
        _ => ("", MUTED),
    }
}

/// A 16 × 16 badge: the kind's letter (10 px, bold) on its colour at 16%;
/// an empty slot for an item without a kind, so labels line up.
fn badge(kind: Option<EditorCompletionKind>) -> AnyElement {
    let slot = view()
        .w(px(16.0))
        .h(px(16.0))
        .rounded(px(4.0))
        .items_center()
        .justify_center();
    let Some((letter, (light, dark))) = kind.map(badge_of).filter(|(l, _)| !l.is_empty()) else {
        return slot.into_element();
    };
    let color = AdaptiveColor::new(rgb(light).to_hsla(), rgb(dark).to_hsla());
    slot.bg(color.opacity(0.16))
        .child(
            text(letter)
                .text_size(move || px(look::badge()))
                .font_weight(FontWeight::SEMIBOLD)
                .font_family(look::UI_FONT)
                .text_color(color),
        )
        .into_element()
}

/// The documentation panel beside the list.
fn panel(docs: &Docs) -> AnyElement {
    let p = palette();
    let (text_sig, ready, size) = (docs.text, docs.ready, docs.size);
    let shows =
        move || ready.get() && text_sig.with(|t| t.as_ref().is_some_and(|t| !t.trim().is_empty()));
    let from = docs.dragged_from;
    when(shows, move || {
        // Inside the list's floating box, a line before it.
        view()
            .relative()
            .w(move || px(size.get().0))
            .h(move || px(size.get().1))
            .border_l(px(look::HAIRLINE))
            .border_color(p.line)
            .overflow_hidden()
            .font_family(look::UI_FONT)
            .text_size(|| px(look::small()))
            .text_color(p.text)
            .child(scroll().size_full().test_id("completion-docs").child(
                view().px(px(8.0)).py(px(4.0)).child(dynamic(move || {
                    look::popup_document_text()
                        .markdown(text_sig.get().map(SharedString::from))
                        .selectable(true)
                        .selection_color(look::text_highlight)
                })),
            ))
            // The right and bottom edges drag to resize it for the window.
            .child(
                nsh_base::resize_handle()
                    .axis(nsh_core::geometry::Axis::Horizontal)
                    .edge(Some(nsh_base::HandleEdge::Trailing))
                    .accessibility_label(Some(SharedString::from("Documentation's width")))
                    .on_drag_start(move || from.set(size.get_untracked()))
                    .on_drag_move(move |by: &Points| {
                        let (w, h) = from.get_untracked();
                        size.set(((w + by.0).max(DOC_MIN.0), h));
                    }),
            )
            .child(
                nsh_base::resize_handle()
                    .axis(nsh_core::geometry::Axis::Vertical)
                    .edge(Some(nsh_base::HandleEdge::Trailing))
                    .accessibility_label(Some(SharedString::from("Documentation's height")))
                    .on_drag_start(move || from.set(size.get_untracked()))
                    .on_drag_move(move |by: &Points| {
                        let (w, h) = from.get_untracked();
                        size.set((w, (h + by.0).max(DOC_MIN.1)));
                    }),
            )
            .child(
                text("◢")
                    .absolute()
                    .right(px(2.0))
                    .bottom(px(1.0))
                    .text_size(px(9.0))
                    .text_color(p.muted),
            )
    })
    .into_element()
}

/// How the window's completion lists look: the badges and the panel.
pub fn completion_look(wb: &Workbench) -> EditorCompletionLook {
    let wb = wb.clone();
    let p = palette();
    EditorCompletionLook {
        kind: Some((px(16.0), Rc::new(badge))),
        documentation: Some(Rc::new(move |item: &EditorCompletionItem| {
            let docs = wb.language.docs.clone();
            docs.select(&wb, item);
            Some(panel(&docs))
        })),
        // The list and its documentation joined on the one popup surface,
        // a line between (Juanjose, 2026-11-26; the shared rules; the AI
        // pane's popup since 2026-12-18, Q1497 A); the picked item tinted
        // neutrally.
        surface: Some(Rc::new(look::popup_on)),
        picked: Some(p.ink(look::MENU_TINT)),
    }
}

/// The explanation box over the name under the pointer (hover): in the
/// interface font at 13 px, as wide as its text up to 500 and as tall up to
/// 320; its edges drag to resize it for the window. Above the name when it
/// fits, else below; leaving it closes it.
pub fn hover_box(wb: &Workbench) -> AnyElement {
    let hover = wb.language.hover.clone();
    let shown = hover.shown;
    let size: Signal<Option<(f32, f32)>> = signal(None);
    let from: Signal<(f32, f32)> = signal((500.0, 320.0));
    when(
        move || shown.with(Option::is_some),
        move || {
            let p = palette();
            let (enter, leave, outside) = (hover.clone(), hover.clone(), hover.clone());
            let bounds = move || shown.with(|s| s.as_ref().map(|(_, b)| *b).unwrap_or_default());
            let body = view()
                .relative()
                .max_w(move || px(size.get().map_or(500.0, |s| s.0)))
                .max_h(move || px(size.get().map_or(320.0, |s| s.1)))
                .w(move || match size.get() {
                    Some((w, _)) => Length::from(px(w)),
                    None => Length::Auto,
                })
                .h(move || match size.get() {
                    Some((_, h)) => Length::from(px(h)),
                    None => Length::Auto,
                })
                // The popup surface (the shared rules; Q1497 A).
                .on_popup()
                .overflow_hidden()
                .font_family(look::UI_FONT)
                .text_size(|| px(look::small()))
                .text_color(p.text)
                .test_id("hover-box")
                .on_mouse_enter(move |_: &MouseEvent| enter.inside.set(true))
                .on_mouse_leave(move |_: &MouseEvent| leave.close())
                .child(
                    scroll()
                        .max_h(px(320.0))
                        .child(view().p(px(4.0)).child(dynamic(move || {
                            look::popup_document_text()
                                .markdown(shown.get().map(|(t, _)| SharedString::from(t)))
                                .selectable(true)
                                .selection_color(look::text_highlight)
                        }))),
                )
                .child(
                    nsh_base::resize_handle()
                        .axis(nsh_core::geometry::Axis::Horizontal)
                        .edge(Some(nsh_base::HandleEdge::Trailing))
                        .accessibility_label(Some(SharedString::from("Explanation's width")))
                        .on_drag_start(move || {
                            from.set(size.get_untracked().unwrap_or((500.0, 320.0)))
                        })
                        .on_drag_move(move |by: &Points| {
                            let (w, h) = from.get_untracked();
                            size.set(Some(((w + by.0).max(200.0), h)));
                        }),
                )
                .child(
                    nsh_base::resize_handle()
                        .axis(nsh_core::geometry::Axis::Vertical)
                        .edge(Some(nsh_base::HandleEdge::Trailing))
                        .accessibility_label(Some(SharedString::from("Explanation's height")))
                        .on_drag_start(move || {
                            from.set(size.get_untracked().unwrap_or((500.0, 320.0)))
                        })
                        .on_drag_move(move |by: &Points| {
                            let (w, h) = from.get_untracked();
                            size.set(Some((w, (h + by.0).max(60.0))));
                        }),
                )
                .child(
                    text("◢")
                        .absolute()
                        .right(px(2.0))
                        .bottom(px(1.0))
                        .text_size(px(9.0))
                        .text_color(p.muted),
                );
            overlay()
                .anchor_bounds(bounds)
                // Above the name when the box fits under the title bar,
                // else below it.
                .placement(move || {
                    let room = bounds().origin.y.0 - look::TITLE_AREA - 8.0;
                    let tall = size.get().map_or(320.0, |s| s.1);
                    if room >= tall {
                        nsh_core::overlay::Placement::Top
                    } else {
                        nsh_core::overlay::Placement::Bottom
                    }
                })
                .align(nsh_core::overlay::Align::Start)
                .offset(px(2.0))
                .on_press_outside(move |_: &Point<Points>| outside.close())
                .child(body)
        },
    )
    .into_element()
}
