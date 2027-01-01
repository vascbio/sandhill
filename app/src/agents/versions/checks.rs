//! The check aid's `agent versions …` (`super::super::checks`), each doing
//! what a click or key does:
//!
//! - `state`: the open conversation's versions: how many, which is shown,
//!   where it parts from the others, and what is edited, asked or made;
//! - `edit N`: Edit beside message N (from 1); `words TEXT`: the edit box's
//!   words; `send`, `cancel`: its Send and Cancel; `tick`: its files' tick;
//! - `again`: Ask Again under the latest reply;
//! - `previous N`, `next N`: ‹ or › under message N (from 1);
//! - `switch`, `switch cancel`, `switch tick`: the switch's question,
//!   its Show Version, its Cancel and its files' tick;
//! - `remove`, `remove confirm`, `remove cancel`: Remove Version… in the
//!   conversation's actions, its red Remove and its Cancel;
//! - `show N`: version N of the group (from 1, oldest first) opened, as
//!   History opens a conversation;
//! - `map`: what the map draws; `hover N`, `hover`: the pointer over its
//!   dot N (from 1, in the order drawn), and off it; `dot N`: a press on
//!   dot N; `popup`: "2 versions" pressed in a narrow pane;
//! - `hold P`: the next switch's slide held still, P of the way (0 to 1),
//!   for a clip's pictures; `hold` lets it go.

use super::super::Agents;
use super::view;
use crate::workbench::Workbench;

pub(crate) fn run(wb: &Workbench, value: &str) -> Result<Option<String>, String> {
    let a = &wb.agents;
    let v = a.versions;
    let (cmd, rest) = value.split_once(' ').unwrap_or((value, ""));
    let number = |s: &str| -> Result<usize, String> {
        s.trim()
            .parse::<usize>()
            .ok()
            .filter(|n| *n > 0)
            .ok_or_else(|| format!("{cmd} N, from 1"))
    };
    let message = |n: usize| -> Result<String, String> {
        let c = a.current_untracked().ok_or("no conversation")?;
        c.chart()
            .turns
            .get(n - 1)
            .map(|t| t.id.clone())
            .ok_or_else(|| "no such message".to_string())
    };
    match cmd {
        "state" => return Ok(Some(state(a))),
        "edit" => view::start_editing(wb, &message(number(rest)?)?),
        "words" => {
            if v.editing.get_untracked().is_none() {
                return Err("nothing is edited".into());
            }
            v.words.set(rest.to_string());
        }
        "send" => view::send_editing(wb)?,
        "cancel" => v.editing.set(None),
        "tick" => v.put_back.update(|on| *on = !*on),
        "again" => {
            let c = a.current_untracked().ok_or("no conversation")?;
            let last = c
                .chart()
                .turns
                .last()
                .map(|t| t.id.clone())
                .ok_or("no message")?;
            view::again(wb, &last);
        }
        "previous" | "next" => {
            let turn = message(number(rest)?)?;
            let s = view::shown_untracked(a).ok_or("no versions")?;
            let at = s.at(&turn).ok_or("no such message")?;
            let sides = s.sides(at).ok_or("this message has one version")?;
            let (to, side) = if cmd == "previous" {
                (
                    sides.mine.checked_sub(1).ok_or("no previous version")?,
                    -1.0,
                )
            } else {
                (
                    Some(sides.mine + 1)
                        .filter(|to| *to < sides.sides.len())
                        .ok_or("no next version")?,
                    1.0,
                )
            };
            view::go(wb, &turn, to, side);
        }
        "switch" => match rest {
            "" => view::confirm_switch(wb),
            "cancel" => v.asking.set(None),
            "tick" => v.move_files.update(|on| *on = !*on),
            other => return Err(format!("switch [cancel|tick], not {other:?}")),
        },
        "remove" => match rest {
            "" => view::ask_remove(a)?,
            "confirm" => {
                let id = a.selected.get_untracked().ok_or("no conversation")?;
                a.remove_version(wb, &id);
            }
            "cancel" => v.removing.set(false),
            other => return Err(format!("remove [confirm|cancel], not {other:?}")),
        },
        "map" => return Ok(Some(super::map::state(a))),
        "hold" => {
            if rest.is_empty() || rest == "off" {
                v.held.set(None);
            } else {
                let p: f32 = rest.trim().parse().map_err(|_| "hold P, from 0 to 1")?;
                v.held.set(Some(p.clamp(0.0, 1.0)));
            }
        }
        "hover" => {
            if rest.is_empty() {
                v.hover.set(None);
            } else {
                v.hover.set(Some(number(rest)? - 1));
            }
        }
        "dot" => {
            let m = super::map::model(a).ok_or("no map")?;
            let dot = number(rest)? - 1;
            if dot >= m.map.dots.len() {
                return Err("no such dot".into());
            }
            super::map::press(wb, &m, dot);
        }
        "popup" => {
            if !v.narrow.get_untracked() {
                return Err("the pane is wide: the map is its column".into());
            }
            a.menu.update(|menu| {
                *menu = (*menu != Some(super::super::Menu::Versions))
                    .then_some(super::super::Menu::Versions)
            });
        }
        "show" => {
            let id = a.selected.get_untracked().ok_or("no conversation")?;
            let s = a
                .conversations
                .with_untracked(|all| view::group_of(all, &id))
                .ok_or("no versions")?;
            let c = s.convs.get(number(rest)? - 1).ok_or("no such version")?;
            a.select(Some(c.info.id.clone()));
        }
        other => return Err(format!("versions: unknown {other}")),
    }
    Ok(None)
}

/// "versions: 3, the 2nd shown; message 2 2/2, message 3 1/2; …".
fn state(a: &Agents) -> String {
    let v = a.versions;
    let asked = format!(
        "editing {}, asking {}, removing {}, making {}",
        v.editing.get_untracked().is_some(),
        v.asking.get_untracked().is_some(),
        v.removing.get_untracked(),
        v.making.get_untracked().is_some()
    );
    let Some(s) = view::shown_untracked(a) else {
        return format!("versions: 1; {asked}");
    };
    let parts: Vec<String> = s
        .parts()
        .iter()
        .map(|(at, sides)| {
            let (i, n) = sides.count();
            format!("message {} {i}/{n}", at + 1)
        })
        .collect();
    format!(
        "versions: {}, version {} shown; {}; {asked}",
        s.convs.len(),
        s.shown + 1,
        parts.join(", ")
    )
}
