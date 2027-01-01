//! Drives the AI pane in an isolated SANDHILL_CHECKS window, each
//! command doing what a click or key does (`agent …` in `src/checks.rs`):
//!
//! - `new`, `history`, `models`, `dismiss`: New conversation, its history,
//!   the model popup (as a click on its pill opens it), closing a popup;
//! - `kind KIND`: a new conversation with another agent (`claude`, `codex`),
//!   as picking one of its models in the model popup does;
//! - `choose KIND ID [LEVEL]`: a model of the open model popup picked at
//!   LEVEL (else the level chosen now, or its own), as a click on its dot
//!   or name does (it stays open); `page KIND`: its agent's tab;
//!   `older`: the page's Older models opened or folded;
//! - `key up|down|left|right|return|escape`: a key pressed while the model
//!   popup is open (the caret in the message box);
//! - `menu mode|context|account|actions`: a pill's or the header's popup
//!   (`account`: the model popup's accounts' menu, over it);
//! - `draft TEXT`, `attach PATH`, `mention @|#|/QUERY`, `send`;
//! - `cells …`: the agent's cell work (`agents::cell_ai::check`);
//! - `answer N`: the open question's option N picked, as a click does;
//! - `trust yes|no`: the pinned folder-trust card's answer;
//! - `items`: log the open @, # or / list; `pick N`: choose its item N;
//! - `select N`: conversation N of History (from 1, newest first);
//! - `code N ACTION`: code block N (from 1) of the latest reply, its ⋯
//!   menu's ACTION (`Insert at Cursor`, `Add Cell Below`, `Run in Console`,
//!   `New File`);
//! - `table N copy|explore`: table N of the latest reply, Copy or Open in
//!   Data Explorer;
//! - `next N`: the latest reply's suggestion chip N (from 1);
//! - `recall up|down`: ↑ or ↓ on the box's first or last line;
//! - `send-to-box TEXT`: a message's Send to Message Box with TEXT selected;
//! - `ask-cell N`: code cell N's (from 1) Ask AI in the notebook in front;
//! - `work open|close`: every finished turn's steps opened or folded;
//!   `review`: the latest card's Review;
//! - `notices`: what the notifications would have shown and taken off
//!   (never posted while the check aid drives the app);
//!   `press-notice N`: a click on recorded notification N (from 1);
//! - `scroll-to Y`: the open conversation scrolled to Y points from its
//!   top, as the reader's own scrolling would put it; `scroll-state`: where it is,
//!   of how far it goes, and whether it follows its end; `latest`: a click
//!   on Latest; `focus`: the keyboard to the conversation, as a click in
//!   it gives it;
//! - `take-out resend|remove`: the stopped turn's Edit and Resend or
//!   Remove; `edit N`: Edit beside the user's message N (from 1);
//!   `take-out confirm|cancel|tick|state`: Remove's question's red verb,
//!   its Cancel, its files' tick, and what it holds;
//! - `versions …`: the conversation's versions (`versions::checks`);
//! - `screen`: Claude Code's own screen as text, as Sandhill reads it;
//!   `keys TEXT`: TEXT typed into it (`\e` Escape, `\r` Return, `\t`
//!   Tab, `\xHH` any byte);
//! - `status`: the conversation, and whether it is busy;
//! - `state`: the box (text and chips), the open popup, the problem shown,
//!   the agent's status line and the latest reply's suggestions;
//! - `notes add|dismiss|open|load|state`: the open conversation's latest
//!   card for the project notes, Add to Notes or Dismiss; the notes in
//!   the Rendered view; read again; what the page knows of them.

use serde_json::Value;

use super::{Conversation, Menu, chat, composer, edits, take_out, view};
use crate::notifications;
use crate::workbench::Workbench;

pub(crate) fn run(wb: &Workbench, arg: &str) -> Result<Option<String>, String> {
    let a = &wb.agents;
    let (cmd, value) = arg.split_once(' ').unwrap_or((arg, ""));
    match cmd {
        "versions" => return super::versions::checks::run(wb, value),
        "new" => a.select(None),
        "history" => a.menu.set(Some(Menu::History)),
        "models" => a.open_models(wb, false),
        "kind" => {
            if a.current().is_some() {
                return Err("Only a new conversation can change its agent.".into());
            }
            if super::turned_off(value) {
                return Err(format!("{value} is unavailable or turned off"));
            }
            a.kind.set(value.to_owned());
            a.new_options.set(super::fresh_options());
            a.load_models(wb, value);
        }
        "choose" => {
            let mut words = value.split(' ');
            let (Some(kind), Some(id)) = (words.next(), words.next()) else {
                return Err("choose KIND ID [LEVEL]".into());
            };
            if a.menu.get_untracked() != Some(Menu::Models) {
                return Err("the model popup isn't open".into());
            }
            let (row, carried) = super::picker::view::row_of(a, kind, id)
                .ok_or_else(|| format!("the popup has no {kind} model {id}"))?;
            if !row.usable {
                return Err(format!("{id} can't be picked here"));
            }
            let level = words.next().map(str::to_owned).or(carried);
            a.pick(wb, &row, level, false);
        }
        "page" => {
            if a.menu.get_untracked() != Some(Menu::Models) {
                return Err("the model popup isn't open".into());
            }
            a.show_page(wb, value.to_owned());
        }
        "older" => a.toggle_older(),
        "key" => {
            if a.menu.get_untracked() != Some(Menu::Models) {
                return Err("the model popup isn't open".into());
            }
            let key = match value {
                "up" => super::picker::Key::Up,
                "down" => super::picker::Key::Down,
                "left" => super::picker::Key::Left,
                "right" => super::picker::Key::Right,
                "return" => super::picker::Key::Return,
                "escape" => super::picker::Key::Escape,
                other => return Err(format!("no key {other:?}")),
            };
            a.picker_key(wb, key);
        }
        "menu" if value == "account" => {
            a.open_models(wb, false);
            a.picker.update(|s| s.accounts = true);
        }
        "menu" => a.menu.set(Some(match value {
            "mode" => Menu::Mode,
            "context" => Menu::Context,
            "actions" => Menu::Actions,
            other => return Err(format!("no menu {other:?}")),
        })),
        "dismiss" => a.menu.set(None),
        // `\n` is a new line, as in console-type.
        "draft" => a.update_draft(|draft| draft.text = value.replace("\\n", "\n")),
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
        // The round button's Stop, as pressed: only while it says Stop.
        "stop" => {
            let c = a
                .current()
                .filter(Conversation::active)
                .ok_or("the round button doesn't say Stop")?;
            a.stop(wb, &c);
        }
        "review" => {
            let c = a.current().ok_or("no conversation")?;
            let files = c
                .chart()
                .items
                .into_iter()
                .rev()
                .find_map(|item| match item {
                    chat::Item::Made { files, .. } if !files.is_empty() => Some(files),
                    _ => None,
                })
                .ok_or("no card with changed files")?;
            let files = super::earlier::review(wb, &files);
            let agent = super::kind_of(&c.info.kind).map_or("the agent", |k| k.name);
            crate::panes::git::diff::open_review(wb, agent.to_string(), files, 0);
        }
        "work" => {
            let turns: Vec<String> = a
                .current()
                .map(|c| {
                    c.chart()
                        .items
                        .into_iter()
                        .filter_map(|item| match item {
                            chat::Item::Work { turn, state, .. } if state.ended() => Some(turn),
                            _ => None,
                        })
                        .collect()
                })
                .unwrap_or_default();
            a.open_turns.update(|open| {
                for turn in turns {
                    if value == "close" {
                        open.remove(&turn);
                    } else {
                        open.insert(turn);
                    }
                }
            });
        }
        "cells" => return super::cell_ai::check(wb, value),
        "notes" => return super::notes::check(wb, value),
        // Option N (from 1) of the open question's first question, as a
        // click on its row does.
        "answer" => {
            let c = a.current().ok_or("no conversation")?;
            let ask = c
                .chart()
                .waiting
                .last()
                .cloned()
                .ok_or("nothing is asked")?;
            let agent = super::kind_of(&c.info.kind).map_or("the agent", |k| k.name);
            let caption = chat::ask_view(&ask, None, agent);
            let question = caption.questions.first().ok_or("it asks no question")?;
            let (name, _) = question
                .options
                .get(number(value)? - 1)
                .ok_or("no such option")?;
            view::toggle_pick(
                a,
                &view::pick_key(&ask.id, &question.question),
                name,
                question.multi_select,
            );
        }
        "trust" => {
            let c = a.current().ok_or("no conversation")?;
            if !c.screen.as_ref().is_some_and(|s| s.asks_trust()) {
                return Err("Claude isn't asking to trust the folder".into());
            }
            a.answer_trust(wb, &c, value == "yes");
        }
        "items" | "pick" => {
            let Some(Menu::Mention { sign, query, .. }) = a.menu.get_untracked() else {
                return Err("the @, # or / list isn't open".into());
            };
            let mentions = a
                .mentions
                .get_untracked()
                .ok_or("the list is still loading")?;
            let items: Vec<_> = super::Agents::mention_groups(&mentions, sign, &query)
                .into_iter()
                .flat_map(|(group, items)| items.into_iter().map(move |i| (group.clone(), i)))
                .collect();
            if cmd == "items" {
                let names: Vec<String> = items
                    .iter()
                    .map(|(group, i)| format!("{group}: {}", i.name()))
                    .collect();
                return Ok(Some(format!(" {names:?}")));
            }
            let (_, item) = items
                .into_iter()
                .nth(number(value)? - 1)
                .ok_or("no such item")?;
            a.menu.set(None);
            a.pick_mention(wb, item, sign);
        }
        "select" => {
            let n = number(value)?;
            let mut list = a.conversations.get_untracked();
            list.sort_by_key(|c| std::cmp::Reverse(c.info.created_ms));
            let c = list.get(n - 1).ok_or("no such conversation")?;
            a.select(Some(c.info.id.clone()));
        }
        "code" => {
            let (n, action) = value.split_once(' ').ok_or("code N ACTION")?;
            let (language, code) = code_blocks(&latest_reply(a)?)
                .into_iter()
                .nth(number(n)? - 1)
                .ok_or("no such code block")?;
            if !edits::CODE_ACTIONS.contains(&action) {
                return Err(format!("no action {action:?}"));
            }
            edits::code_action(wb, action, &code, language.as_deref());
        }
        "table" => {
            let (n, action) = value.split_once(' ').ok_or("table N copy|explore")?;
            let rows = tables(&latest_reply(a)?)
                .into_iter()
                .nth(number(n)? - 1)
                .ok_or("no such table")?;
            match action {
                "copy" => {
                    let tsv = rows
                        .iter()
                        .map(|r| r.join("\t"))
                        .collect::<Vec<_>>()
                        .join("\n");
                    return Ok(Some(format!("copied {tsv:?}")));
                }
                "explore" => {
                    let csv = rows
                        .iter()
                        .map(|r| {
                            r.iter()
                                .map(|c| format!("\"{}\"", c.replace('"', "\"\"")))
                                .collect::<Vec<_>>()
                                .join(",")
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    edits::explore_table(wb, &csv);
                }
                other => return Err(format!("no table action {other:?}")),
            }
        }
        "next" => {
            let c = a.current().ok_or("no conversation")?;
            let next = c
                .chart()
                .items
                .iter()
                .rev()
                .find_map(|item| match item {
                    chat::Item::Footer { next, .. } if !next.is_empty() => Some(next.clone()),
                    _ => None,
                })
                .ok_or("the latest reply has no suggestions")?;
            let picked = next.get(number(value)? - 1).ok_or("no such suggestion")?;
            view::pick_next(a, picked);
        }
        "recall" => {
            let text = a.draft().text;
            if !view::recall(a, value == "up", text) {
                return Ok(Some(" (nothing to recall)".into()));
            }
        }
        "send-to-box" => view::send_to_box(a, value),
        "ask-cell" => {
            let id = wb
                .notebook
                .with_untracked(|nb| {
                    nb.as_ref()?
                        .cells
                        .iter()
                        .filter(|c| c.kind == crate::notebook::CellKind::Code)
                        .nth(value.parse::<usize>().ok()?.checked_sub(1)?)
                        .map(|c| c.id.clone())
                })
                .ok_or("no such code cell in the notebook in front")?;
            edits::ask_cell(wb, &id);
        }
        // What the notifications would have shown and taken off, never
        // posted while the check aid drives the app (`notify`).
        "notices" => {
            let lines: Vec<String> = notifications::recorded()
                .into_iter()
                .map(|act| match act {
                    notifications::Act::Show {
                        id, title, body, ..
                    } => {
                        format!("show {id} | {title} | {}", body.replace('\n', " / "))
                    }
                    notifications::Act::Close(id) => format!("close {id}"),
                })
                .collect();
            return Ok(Some(format!(
                "notices ({}, asked {}):\n{}",
                lines.len(),
                notifications::asked(),
                lines.join("\n")
            )));
        }
        // A click on recorded notification N (from 1), as macOS reports it.
        "press-notice" => {
            let n: usize = value.parse().map_err(|_| "press-notice N")?;
            let id = notifications::recorded()
                .into_iter()
                .filter_map(|act| match act {
                    notifications::Act::Show { id, .. } => Some(id),
                    notifications::Act::Close(_) => None,
                })
                .nth(n.saturating_sub(1))
                .ok_or("no such notification")?;
            if !notifications::pressed(&id) && !super::notify::open_from(wb, &id) {
                return Err(format!("{id} opens nothing"));
            }
        }
        "scroll-to" => {
            let y: f32 = value.parse().map_err(|_| "scroll-to Y")?;
            // From its top, which stands under the pane's bars.
            let y =
                y - nsh_core::prelude::untracked(|| crate::panes::bar_over(super::view::AI_TAB));
            // The reader's own scrolling: no longer following (a locked
            // screen's window may not have reported where it is); Y at the
            // end follows again once its offset is reported.
            a.follow.following.set(false);
            a.follow.scroll.scroll_to(
                nsh_core::geometry::point(nsh_core::geometry::px(0.0), nsh_core::geometry::px(y)),
                false,
            );
        }
        "scroll-state" => {
            let (y, end) = a
                .follow
                .scrolled_to
                .get_untracked()
                .ok_or("not scrolled yet")?;
            let following = a.follow.following.get_untracked();
            return Ok(Some(format!(
                "agent scroll: at {y:.0} of {end:.0}, following {following}, Latest {}",
                !following
            )));
        }
        "focus" => a.follow.scroll.focus(),
        "latest" => {
            if a.follow.following.get_untracked() {
                return Err("Latest isn't shown".into());
            }
            a.follow.follow_end();
        }
        // Edit and Resend, Remove and Edit (docs/design/agent-stop-edit-plan.md).
        "take-out" => {
            let c = a.current().ok_or("no conversation")?;
            match value {
                "resend" | "remove" => {
                    let turn = c
                        .chart()
                        .items
                        .into_iter()
                        .find_map(|item| match item {
                            chat::Item::TakeOut { turn, .. } => Some(turn),
                            _ => None,
                        })
                        .ok_or("no stopped turn offers it")?;
                    if value == "resend" {
                        super::versions::view::start_editing(wb, &turn);
                    } else {
                        take_out::ask(wb, &c, &turn);
                    }
                }
                // Edit beside the Nth message shown (from 1).
                edit if edit.starts_with("edit ") => {
                    let n: usize = edit[5..].trim().parse().map_err(|_| "edit N")?;
                    let turn = c
                        .chart()
                        .turns
                        .get(n.checked_sub(1).ok_or("edit N, from 1")?)
                        .map(|t| t.id.clone())
                        .ok_or("no such message")?;
                    super::versions::view::start_editing(wb, &turn);
                }
                "confirm" => take_out::confirm(wb),
                "cancel" => a.take_out.set(None),
                "tick" => a.take_out.update(|t| {
                    if let Some(t) = t {
                        t.put_back = !t.put_back;
                    }
                }),
                "state" => {
                    return Ok(Some(format!("take-out: {:?}", a.take_out.get_untracked())));
                }
                other => {
                    return Err(format!(
                        "take-out resend|remove|edit N|confirm|cancel|tick|state, not {other:?}"
                    ));
                }
            }
        }
        // Edit beside the user's message N (from 1), as its button does.
        "edit" => {
            let c = a.current().ok_or("no conversation")?;
            let turn = c
                .chart()
                .turns
                .get(number(value)? - 1)
                .map(|t| t.id.clone())
                .ok_or("no such message")?;
            super::versions::view::start_editing(wb, &turn);
        }
        // Claude Code's own screen, as Sandhill reads it, and keys typed
        // into it (`\e` Escape, `\r` Return, `\t` Tab, `\xHH` any byte).
        "screen" => {
            let c = a.current().ok_or("no conversation")?;
            let screen = c.screen.as_ref().ok_or("this agent has no screen")?;
            return Ok(Some(format!("agent-screen:\n{}", screen.screen_text())));
        }
        "keys" => {
            let c = a.current().ok_or("no conversation")?;
            let screen = c.screen.clone().ok_or("this agent has no screen")?;
            let keys = unescape(value)?;
            let problem = a.problem;
            wb.task(async move {
                if let Err(err) = screen.send_key(&keys).await {
                    problem.set(Some(format!("{err:#}")));
                }
            });
        }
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
        "state" => {
            let draft = a.draft();
            let refs: Vec<String> = draft
                .refs
                .iter()
                .map(|r| {
                    r["name"]
                        .as_str()
                        .or_else(|| r.as_str())
                        .map_or_else(|| r.to_string(), str::to_owned)
                })
                .collect();
            let current = a.current();
            let agent = current
                .as_ref()
                .and_then(|c| c.info.agent.clone())
                .unwrap_or(Value::Null);
            let next: Vec<String> = current
                .as_ref()
                .map(|c| {
                    c.chart()
                        .items
                        .iter()
                        .filter_map(|item| match item {
                            chat::Item::Footer { next, .. } => Some(next.clone()),
                            _ => None,
                        })
                        .flatten()
                        .collect()
                })
                .unwrap_or_default();
            let options = a.options(current.as_ref());
            // The Guide chip, as the box shows it in a guided analysis.
            let guide = nsh_core::prelude::untracked(|| a.guide_chip_shown(wb))
                .and_then(|chip| chip["name"].as_str().map(str::to_owned));
            let refs: Vec<String> = guide.into_iter().chain(refs).collect();
            return Ok(Some(format!(
                "agent-state: kind {} · conversation {:?} · box {:?} · chips {refs:?} · menu {:?} · model {:?} · effort {:?} · picker {:?} · problem {:?} · next {next:?} · status {}",
                current
                    .as_ref()
                    .map_or_else(|| a.kind.get_untracked(), |c| c.info.kind.clone()),
                current.as_ref().map(|c| c.info.id.clone()),
                draft.text,
                a.menu.get_untracked(),
                options.model,
                options.effort,
                a.picker.get_untracked(),
                a.problem.get_untracked(),
                agent,
            )));
        }
        _ => return Err(format!("Unknown agent command {cmd:?}")),
    }
    Ok(None)
}

/// `keys`' text: `\e`, `\r`, `\n`, `\t`, `\\` and `\xHH`.
fn unescape(text: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('e') => out.push('\x1b'),
            Some('r') => out.push('\r'),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('\\') => out.push('\\'),
            Some('x') => {
                let hex: String = chars.by_ref().take(2).collect();
                let byte = u8::from_str_radix(&hex, 16).map_err(|_| format!("bad \\x{hex}"))?;
                out.push(char::from(byte));
            }
            other => return Err(format!("unknown escape \\{}", other.unwrap_or(' '))),
        }
    }
    Ok(out)
}

fn number(value: &str) -> Result<usize, String> {
    value
        .trim()
        .parse::<usize>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| format!("expected a number from 1, not {value:?}"))
}

fn latest_reply(a: &super::Agents) -> Result<String, String> {
    let c = a.current().ok_or("no conversation")?;
    c.chart()
        .items
        .iter()
        .rev()
        .find_map(|item| match item {
            chat::Item::Reply { text, .. } => Some(text.clone()),
            _ => None,
        })
        .ok_or_else(|| "no reply yet".into())
}

/// A reply's fenced code blocks, with their languages.
fn code_blocks(text: &str) -> Vec<(Option<String>, String)> {
    let mut blocks = Vec::new();
    let mut open: Option<(Option<String>, Vec<&str>)> = None;
    for line in text.lines() {
        match (&mut open, line.trim_start().strip_prefix("```")) {
            (None, Some(language)) => {
                let language = language.trim();
                open = Some((
                    (!language.is_empty()).then(|| language.to_owned()),
                    Vec::new(),
                ));
            }
            (Some(_), Some(_)) => {
                if let Some((language, lines)) = open.take() {
                    blocks.push((language, lines.join("\n")));
                }
            }
            (Some((_, lines)), None) => lines.push(line),
            (None, None) => {}
        }
    }
    blocks
}

/// A reply's pipe tables, header first, without the rule line.
fn tables(text: &str) -> Vec<Vec<Vec<String>>> {
    let mut tables = Vec::new();
    let mut rows: Vec<Vec<String>> = Vec::new();
    for line in text.lines().chain(std::iter::once("")) {
        let line = line.trim();
        if line.starts_with('|') {
            let cells: Vec<String> = line
                .trim_matches('|')
                .split('|')
                .map(|c| c.trim().to_owned())
                .collect();
            if !cells
                .iter()
                .all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':')))
            {
                rows.push(cells);
            }
        } else if !rows.is_empty() {
            tables.push(std::mem::take(&mut rows));
        }
    }
    tables
}

#[cfg(test)]
mod tests {
    #[test]
    fn replies_give_their_code_and_tables() {
        let reply =
            "Here.\n\n```r\nx <- 1\nprint(x)\n```\n\n| a | b |\n|---|:-:|\n| 1 | 2 |\n\nDone.";
        assert_eq!(
            super::code_blocks(reply),
            [(Some("r".to_owned()), "x <- 1\nprint(x)".to_owned())]
        );
        assert_eq!(super::tables(reply), [vec![vec!["a", "b"], vec!["1", "2"]]]);
    }
}
