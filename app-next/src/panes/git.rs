//! The Git pane (today's `app/src/git.rs` and `app/src/git/`).

use nsh_core::prelude::*;

use crate::workbench::Workbench;

/// The pane's state, kept in the project's workbench.
#[derive(Clone)]
pub struct Git {
    _made: Signal<bool>,
}

impl Git {
    pub fn new() -> Self {
        Self {
            _made: signal(false),
        }
    }
}

impl Default for Git {
    fn default() -> Self {
        Self::new()
    }
}

/// The pane's body, under its strip.
pub fn pane(_wb: &Workbench) -> AnyElement {
    super::empty_note("Git comes in phase 3.", true)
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
