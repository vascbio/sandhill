//! The agents' tools for the project notes (`docs/design/rho-ideas-plan.md`,
//! idea A; Juanjose, 2026-12-17, Q1436–Q1440): `notes_read` gives the notes
//! and says which sections may be out of date; `notes_suggest` checks a
//! section and answers that it waits as a card after the reply. Neither
//! writes anything: the user's Add to Notes on the card writes the section
//! (`crate::projects::notes`). So both are marked read-only, and neither
//! asks first, in any project, with Claude Code or Codex.
//!
//! General's "Suggest adding to the project notes" turned off (Juanjose,
//! 2027-01-01) leaves out `notes_suggest` and every word about suggesting;
//! the notes are still read.

use std::path::Path;

use anyhow::{Context, Result, bail};
use sandhill_proto::NotesSection;
use serde_json::{Value, json};

use super::{Tools, text_item};
use crate::projects::notes;

/// The tool that suggests a section.
pub(crate) const SUGGEST: &str = "notes_suggest";

/// What every agent is told about suggesting notes, unless the user turned
/// that off.
pub(crate) const GUIDANCE: &str = "When a piece of work ends with a result, a decision or an \
open question (not after small talk or a quick look), call notes_suggest once with a short \
section for the project notes: a title, what was found (each number with the file it came \
from), what was decided, the files, and what is still open. It writes nothing: Sandhill shows \
it as a card after your reply and adds it to the notes only if the user presses Add to Notes, \
so don't write the notes file yourself and don't repeat the section in your reply.";

/// In a guided analysis the Guide keeps its own record.
const GUIDED: &str = " In a guided analysis, keep to what the Guide doesn't record: work in \
the notebooks beside it and the user's own decisions.";

/// Told when the project has notes; in a guided analysis, after the
/// Guide's own `guide_state`.
const READ_FIRST: &str = " This project keeps notes from earlier conversations: call \
notes_read before your first answer and build on them. A section it says may be out of date \
names a file that changed after it was written.";
const READ_AFTER_GUIDE: &str = " This project keeps notes from earlier conversations: call \
notes_read after guide_state, before your first answer, and build on them. A section it says \
may be out of date names a file that changed after it was written.";

/// Told after them when nothing is suggested: [`GUIDANCE`] says so otherwise.
const THEIRS: &str = " Don't change the notes file unless the user asks.";

/// The notes' words for an agent starting in `project`: when to suggest,
/// unless that is off, and to read them first when there are any. Empty
/// when neither is to be said.
pub(crate) fn guidance(project: Option<&str>, guided: bool, suggest: bool) -> String {
    let read = read_first(project, guided, suggest);
    if !suggest {
        return read.trim_start().to_string();
    }
    let guided = if guided { GUIDED } else { "" };
    format!("{GUIDANCE}{guided}{read}")
}

/// "Read them first", after a space, when `project` has notes; nothing
/// otherwise.
pub(crate) fn read_first(project: Option<&str>, guided: bool, suggest: bool) -> String {
    match project {
        Some(project) if notes::exist(Path::new(project)) => {
            let read = if guided { READ_AFTER_GUIDE } else { READ_FIRST };
            format!("{read}{}", if suggest { "" } else { THEIRS })
        }
        _ => String::new(),
    }
}

impl Tools {
    pub(super) fn notes_tool(&self, name: &str, args: &Value) -> Result<Vec<Value>> {
        let suggest = self.switches.suggest_notes;
        // A conversation forked from one that had the tool may still try it.
        if name == SUGGEST && !suggest {
            bail!(
                "The user turned off suggestions for the project notes, so no card is shown. \
                 Go on without it."
            );
        }
        let project = self
            .project
            .as_deref()
            .context("The project notes need a project, and this conversation has none.")?;
        let root = Path::new(project);
        let answer = if name == "notes_read" {
            notes::for_agent(root, suggest)?
        } else {
            let section: NotesSection = serde_json::from_value(args.clone())
                .context("A section is a title and lists of short texts.")?;
            notes::suggestion(root, &section)?
        };
        Ok(vec![text_item(&answer)])
    }
}

pub(super) fn tool_list() -> [Value; 2] {
    let list = |what: &str| json!({"type": "array", "maxItems": sandhill_proto::NOTES_ITEMS_MAX, "items": {"type": "string"}, "description": what});
    [
        json!({
            "name": "notes_read",
            "title": "Read the project notes",
            "description": "Read the project notes: what earlier conversations in this project found, decided and left open, one section for each piece of work, as the user keeps them. Also says which sections may be out of date because a file they name changed after they were written.",
            "inputSchema": {"type": "object", "additionalProperties": false, "properties": {}},
            "annotations": {"readOnlyHint": true},
        }),
        json!({
            "name": SUGGEST,
            "title": "Suggest a section for the project notes",
            "description": "Suggest a section for the project notes when a piece of work ends with a result, a decision or an open question. It writes nothing: Sandhill shows the section as a card after your reply, and adds it to the notes only if the user presses Add to Notes there, in place of a section with the same title. Each item is one short line.",
            "inputSchema": {"type": "object", "required": ["title"], "additionalProperties": false, "properties": {
                "title": {"type": "string", "description": "The piece of work, in a few plain words: \"Dexamethasone against untreated\"."},
                "found": list("What was found, each with the number and the file it came from."),
                "decided": list("What the user decided, and why."),
                "files": list("The files the work made or changed, relative to the project folder."),
                "still_open": list("What is still open: questions and next steps."),
            }},
            // It changes nothing: the card is made from the call.
            "annotations": {"readOnlyHint": true},
        }),
    ]
}
