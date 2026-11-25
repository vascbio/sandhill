//! Drives the AI pane in an isolated SANDHILL_NEXT_CHECKS window.

use super::{Conversation, Menu, composer};
use crate::workbench::Workbench;

pub(crate) fn run(wb: &Workbench, arg: &str) -> Result<Option<String>, String> {
    let a = &wb.agents;
    let (cmd, value) = arg.split_once(' ').unwrap_or((arg, ""));
    match cmd {
        "new" => a.select(None),
        "history" => a.menu.set(Some(Menu::History)),
        "models" => {
            let kind = a.provider();
            a.model_tab.set(kind.clone());
            a.load_models(wb, &kind);
            a.menu.set(Some(Menu::Models));
        }
        "dismiss" => a.menu.set(None),
        "draft" => a.update_draft(|draft| draft.text = value.to_owned()),
        "attach" => a.add_ref(composer::Mention::file(value).item),
        "mention" => {
            let sign = value
                .chars()
                .next()
                .filter(|c| matches!(c, '@' | '#' | '/'))
                .ok_or("Use @, # or /.")?;
            a.mention(wb, sign, value[sign.len_utf8()..].trim().to_owned(), false);
        }
        "send" => a.send(wb),
        "status" => {
            let current = a.current();
            let state = current.as_ref().map_or_else(
                || "new conversation".to_owned(),
                |c| format!("{} · {} chat entries", c.name(), c.entries.len()),
            );
            let busy =
                current.as_ref().is_some_and(Conversation::active) || a.pending.get_untracked();
            return Ok(Some(format!("agent: {state}, busy {busy}")));
        }
        _ => return Err(format!("Unknown agent command {cmd:?}")),
    }
    Ok(None)
}
