//! Explore a Table's conversations (`app/src/agents/quick.rs`): they start
//! with the session's tables as @ chips (`docs/decisions/agents.md`, Juanjose,
//! 2026-11-19).

use crate::workbench::Workbench;

/// Tables added to an explored session join the new conversation's chips.
/// The AI helper's Explore part is not ported yet: the session's tables
/// don't become chips, and nothing is lost meanwhile (the user can still @
/// them).
pub fn add_explore_files(_wb: &Workbench, _files: Vec<String>) {}
