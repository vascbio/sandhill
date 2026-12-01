//! Where the image view meets `sandhill-imaging`'s review (question 491:
//! from Files, Make sandhill-imaging… shows the review in the file's own
//! tab). The review itself is the Guide's (Your images shows it the first
//! time, question 485); the lead fills these two in with it. Until then
//! they are stubs.

use std::rc::Rc;

use nsh_core::prelude::*;

use crate::look::{self, palette};
use crate::workbench::Workbench;

/// The review of `sandhill-imaging` for this device, in the file's tab
/// (`v-review`): its Cancel calls `cancel` (the tab goes back to "Sandhill
/// can't show this file yet"), and once the environment is made, `made`
/// (the file is opened again).
///
/// Stub: the lead fills it in with the Guide's review.
pub fn files_review(wb: &Workbench, cancel: Rc<dyn Fn()>, made: Rc<dyn Fn()>) -> View {
    let _ = (wb, cancel, made);
    let p = palette();
    view().child(
        text("The review shows here.")
            .text_size(move || px(look::small()))
            .text_color(p.muted),
    )
}

/// The size words for the missing readers' line, as the review measures
/// them for this device: `Some("about 240 MB")` makes the line say "…isn't
/// on This Mac yet: about 240 MB, made once, for every microscope file and
/// the immunofluorescence Guide."; with `None` the size is left out
/// ("…yet: made once, for every…").
///
/// Stub: the lead fills it in from the review's measurement.
pub fn files_size_line(wb: &Workbench) -> Option<String> {
    let _ = wb;
    None
}
