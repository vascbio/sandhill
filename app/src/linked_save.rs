//! Saving an edit to a linked data file (Juanjose, 2026-12-05,
//! `docs/decisions/devices.md`, the analysis links entry). An analysis's
//! `data/` holds links to the person's own files elsewhere, and the daemon
//! writes nothing through one without a confirmation bound to the
//! original it names (`ClientError::LinkedFile`).
//!
//! A save the person asked for (⌘S, File → Save, the editor's Save button,
//! Save on the close card, closing a project, quitting) shows "Save
//! changes to the original?" with the original's full path. Save Original
//! writes there and keeps the link (`Call::WriteLinkedFile`, with what the
//! card showed and the modification time from when the file was opened);
//! Cancel, Escape or a click outside keeps the edit unsaved, and so does a
//! refused Save Original: what waited on the save (a quit, Save and Close)
//! stops ([`Saved::Kept`]). Quitting asks about each linked file in turn,
//! in the quit card's place (`crate::quit`). A save Sandhill makes by
//! itself (an agent's edit, the cell AI's undo) never asks: the edit stays
//! unsaved ([`Workbench::autosave_then`]).

use std::cell::RefCell;
use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::client::ClientError;

use crate::icons::picture;
use crate::look::motion::Moves as _;
use crate::look::{self, Floats as _, palette};
use crate::window::button;
use crate::workbench::{Saved, Workbench};

/// The original's full path, when `err` is the daemon refusing a save
/// because the file links to it.
pub fn refused_original(err: &anyhow::Error) -> Option<String> {
    match err.downcast_ref::<ClientError>()? {
        ClientError::LinkedFile(linked) => Some(linked.original.clone()),
        _ => None,
    }
}

/// Who waits for the card's answer.
type Answered = Box<dyn FnOnce(Saved)>;

/// The card's question, while it shows.
#[derive(Clone)]
pub struct LinkedSave {
    /// The open file (relative to the project) and the original's full
    /// path as the daemon gave it, while the card shows.
    pub shown: Signal<Option<(String, String)>>,
    /// The document asked about (its full path, as opened) and who waits
    /// for the answer.
    pending: Rc<RefCell<Option<(String, Answered)>>>,
}

impl LinkedSave {
    pub fn new() -> Self {
        LinkedSave {
            shown: signal(None),
            pending: Rc::default(),
        }
    }

    /// The card shows: no other save starts until it is answered.
    pub fn asking(&self) -> bool {
        self.shown.with_untracked(Option::is_some)
    }

    /// Shows the card about the document at `path`, open as `file`, which
    /// links to `original`; `done` hears the answer.
    pub(crate) fn ask(&self, file: String, original: String, path: String, done: Answered) {
        *self.pending.borrow_mut() = Some((path, done));
        self.shown.set(Some((file, original)));
    }

    /// Cancel, Escape or a click outside: the card closes and the edit
    /// stays unsaved ([`Saved::Kept`]). Not while Save Original is being
    /// written.
    fn cancel(&self, wb: &Workbench) {
        if wb.saving.get_untracked() {
            return;
        }
        let pending = self.pending.borrow_mut().take();
        batch(|| {
            self.shown.set(None);
            if let Some((_, done)) = pending {
                done(Saved::Kept);
            }
        });
    }

    /// Save Original: the document as it is now written to the original
    /// the card shows, through the link, which stays. The card stays,
    /// saying Saving…, until the daemon answers; the edit stays unsaved
    /// unless it was written. Refused, the answer is [`Saved::Kept`], as
    /// for Cancel: the person asked for this file to be saved, and what
    /// waited on it stops.
    fn save_original(&self, wb: &Workbench) {
        if wb.saving.get_untracked() {
            return;
        }
        let Some(original) = self
            .shown
            .with_untracked(|s| s.as_ref().map(|(_, original)| original.clone()))
        else {
            return;
        };
        let Some((path, done)) = self.pending.borrow_mut().take() else {
            return;
        };
        let shown = self.shown;
        wb.write_linked(
            &path,
            original,
            Box::new(move |saved| {
                batch(|| {
                    shown.set(None);
                    done(match saved {
                        Saved::Written => Saved::Written,
                        _ => Saved::Kept,
                    });
                })
            }),
        );
    }
}

impl Default for LinkedSave {
    fn default() -> Self {
        Self::new()
    }
}

/// "Save changes to the original?": the file's icon and the question, the
/// original's full path, that other analyses linking it see the change,
/// then Cancel and Save Original. On the floating surface over a faint
/// dim, as the window's other whole-file cards; Escape or a click outside
/// is Cancel. It takes the close card's place while it shows
/// (`window::save_card`).
pub fn card(wb: &Workbench) -> AnyElement {
    let p = palette();
    let shown = wb.linked.shown;
    let wb = wb.clone();
    when(
        move || shown.with(Option::is_some),
        move || {
            let (file, original) = shown.get_untracked().unwrap_or_default();
            let saving = wb.saving;
            let answer = |f: fn(&LinkedSave, &Workbench)| {
                let wb = wb.clone();
                move || f(&wb.linked, &wb)
            };
            look::on_escape(answer(LinkedSave::cancel));
            let save = answer(LinkedSave::save_original);
            view()
                .absolute()
                .inset_0()
                .items_center()
                .justify_center()
                .bg(p.scrim)
                .on_press(answer(LinkedSave::cancel))
                .child(
                    view()
                        .w(px(look::CARD_WIDTH))
                        .max_w(relative(0.95))
                        .p(px(look::CARD_PAD))
                        .gap(px(look::GAP_12))
                        .on_float()
                        .rises_in()
                        .test_id("linked-card")
                        // A click on the card is not outside it.
                        .on_press(|| {})
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(look::GAP_12))
                                .child(picture(&crate::icons::file_icon(&file), look::icon_large))
                                .child(
                                    text("Save changes to the original?")
                                        .flex_1()
                                        .text_size(move || px(look::title()))
                                        .line_height(look::title_line())
                                        .font_weight(FontWeight::SEMIBOLD),
                                ),
                        )
                        .child(text(original).test_id("linked-original"))
                        .child(
                            text("Other analyses that link this file will see the change.")
                                .text_color(p.muted),
                        )
                        .child(
                            view()
                                .flex_row()
                                .justify_end()
                                .gap(px(look::GAP_8))
                                .child(
                                    button("Cancel", false)
                                        .test_id("linked-cancel")
                                        .on_press(answer(LinkedSave::cancel)),
                                )
                                .child(
                                    // Its words change in place (Q1504 A).
                                    crate::window::button_saying(
                                        move || {
                                            if saving.get() {
                                                "Saving…"
                                            } else {
                                                "Save Original"
                                            }
                                            .to_string()
                                        },
                                        true,
                                    )
                                    .test_id("linked-save")
                                    .on_press(save.clone()),
                                ),
                        ),
                )
        },
    )
    .into_element()
}
