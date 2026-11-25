//! The Viewer pane (today's `app/src/panes/viewer.rs`): pages shown by Console runs, Quarto previews and HTML files.

use nsh_core::prelude::*;

use crate::workbench::Workbench;

/// The pane's state, kept in the project's workbench.
#[derive(Clone)]
pub struct Viewer {
    _made: Signal<bool>,
}

impl Viewer {
    pub fn new() -> Self {
        Self {
            _made: signal(false),
        }
    }
}

impl Default for Viewer {
    fn default() -> Self {
        Self::new()
    }
}

/// The pane's body, under its strip.
pub fn pane(_wb: &Workbench) -> AnyElement {
    super::empty_note("The Viewer comes in phase 3.", false)
}

/// The buttons in the pane's strip, before the pane buttons.
pub fn tools(_wb: &Workbench) -> View {
    view().flex_1()
}

/// The check aid's commands for this pane (`src/checks.rs`): `None` when
/// `command` isn't one of them.
pub(crate) fn checks(
    _wb: &Workbench,
    _command: &str,
    _arg: &str,
) -> Option<Result<Option<String>, String>> {
    None
}
