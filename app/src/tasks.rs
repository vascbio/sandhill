//! Work that must run to its end, whatever part of the page started it.
//!
//! nsh runs a press's, a key's or a menu item's handler under the owner of
//! the part of the page that drew it, and ends a task (`spawn`) with the
//! owner it was started under. When the handler's own change draws that
//! part again (a busy flag, a dialog or menu closing, a list emptied while
//! it reloads, the page changing), the task ends before its reply comes,
//! and what was to follow never happens: the reply isn't shown, the
//! project doesn't open, the notebook stays blank.
//!
//! Work a press starts that must finish runs under a long-lived owner:
//! Welcome's (`Welcome::task`), the project window's (`Workbench::task`),
//! or the app's ([`lasting`]). Work that belongs to what is drawn (a
//! completion list, a hover, a focus nudge) may end with it.

use nsh_core::prelude::*;

/// Runs `future` to its end, for as long as the app if need be.
pub fn lasting(future: impl std::future::Future<Output = ()> + 'static) {
    Owner::detached().run(|| {
        spawn(future);
    });
}
