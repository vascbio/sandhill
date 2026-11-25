//! The Files pane's actions (today's `app/src/panes/tree_actions.rs`, `files.rs`): New, rename, duplicate, delete, compress and extract, reveal in Finder, its sort and its right-click menu.

use nsh_core::prelude::*;

use crate::workbench::Workbench;

/// The pane's state, kept in the project's workbench.
#[derive(Clone)]
pub struct Files {
    _made: Signal<bool>,
}

impl Files {
    pub fn new() -> Self {
        Self {
            _made: signal(false),
        }
    }
}

impl Default for Files {
    fn default() -> Self {
        Self::new()
    }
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
