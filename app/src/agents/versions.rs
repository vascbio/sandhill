//! Versions of a conversation (Juanjose, 2026-12-18, Q1510 C;
//! `docs/design/ai-branches-plan.md`): editing a message, or asking again,
//! makes a version, a conversation of its own that keeps the messages
//! before it with their turns. Versions share the turns they copied, by
//! id, so two versions part where their turns first differ.

use std::collections::BTreeMap;

use nsh_core::prelude::*;
use sandhill_proto::TerminalInfo;

pub(crate) mod checks;
mod make;
pub(crate) mod view;

/// The pane's state for versions.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct State {
    /// The group of the open conversation: its conversation is made again
    /// only when another group opens, so a switch keeps its place.
    pub group: Signal<Option<String>>,
    /// A version being made: the message it changes, until its message
    /// is sent.
    pub making: Signal<Option<Making>>,
    /// The message being edited in place.
    pub editing: Signal<Option<Editing>>,
    /// What its box holds.
    pub words: Signal<String>,
    /// Its tick: put back the files the turns from it on changed.
    pub put_back: Signal<bool>,
    /// A switch asked about in the row (Q1513).
    pub asking: Signal<Option<Asking>>,
    /// Its tick: the files go as the version shown next left them.
    pub move_files: Signal<bool>,
    /// Remove Version… asked under the message where the version parts.
    pub removing: Signal<bool>,
    /// The last switch's slide, until its rows are made: from which side
    /// (-1 left, 1 right), and the rows that slide.
    pub slide: Signal<Option<(f32, Vec<String>)>>,
    /// When each version was last shown on this Mac, by conversation.
    pub shown: Signal<BTreeMap<String, i64>>,
    /// The map's dot under the pointer.
    pub hover: Signal<Option<usize>>,
    /// The map's popup, in a narrow pane.
    pub popup: Signal<bool>,
    /// What is asked in the row, brought into view when asked.
    pub asked_at: ElementRef,
}

impl State {
    pub(crate) fn new() -> Self {
        Self {
            group: signal(None),
            making: signal(None),
            editing: signal(None),
            words: signal(String::new()),
            put_back: signal(true),
            asking: signal(None),
            move_files: signal(true),
            removing: signal(false),
            slide: signal(None),
            shown: signal(crate::settings::versions_shown()),
            hover: signal(None),
            popup: signal(false),
            asked_at: element_ref(),
        }
    }

    /// Brings what is asked in the row into view once it is laid out.
    pub(crate) fn reveal_asked(&self) {
        let at = self.asked_at;
        request_animation_frame(move |_| {
            at.reveal(RevealOptions::default().vertical(ScrollAlignment::Nearest))
        });
    }

    /// What is asked or edited goes when another conversation opens.
    pub(crate) fn clear(&self) {
        batch(|| {
            self.editing.set(None);
            self.asking.set(None);
            self.removing.set(false);
            self.hover.set(None);
            self.popup.set(false);
        });
    }
}

/// A message being edited in place.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Editing {
    pub conversation: String,
    pub turn: String,
}

/// A version being made from `conversation`, changing its message `turn`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Making {
    pub conversation: String,
    pub turn: String,
    pub words: String,
}

/// A switch asked about in the row (Q1513): the message's turn in the
/// version shown and where it is, the version to show, the side it comes
/// from and its number at that message, what would happen to each file
/// the agent changed, and the files' moves. `working` once Show Version is
/// pressed, until the files have moved.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Asking {
    pub turn: String,
    pub at: usize,
    pub to: String,
    pub side: f32,
    pub n: usize,
    pub files: Vec<super::take_out::Planned>,
    pub shifts: Vec<super::take_out::Shift>,
    pub working: bool,
}

/// The conversation a conversation's versions are grouped by: the first
/// of them, which every version names.
pub(crate) fn group_key(info: &TerminalInfo) -> &str {
    info.version.as_ref().map_or(&info.id, |v| &v.group)
}

/// A version: its conversation, when it was made, and the turns of its
/// messages in order, as its chat shows them.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Member {
    pub id: String,
    pub created_ms: i64,
    pub turns: Vec<String>,
}

/// How many messages two versions share from the first.
pub(crate) fn shared(a: &[String], b: &[String]) -> usize {
    a.iter().zip(b).take_while(|(x, y)| x == y).count()
}

/// The versions of one message, as the arrows under it switch between
/// them: one side per different message there, in the order they were
/// made, each with the versions that show it (indices into the members),
/// and the side the version shown is on.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Sides {
    pub sides: Vec<Vec<usize>>,
    pub mine: usize,
}

impl Sides {
    /// "2/3": the side shown, counted from 1, and how many there are.
    pub(crate) fn count(&self) -> (usize, usize) {
        (self.mine + 1, self.sides.len())
    }
}

/// The sides of message `at` (counted from 0) of version `shown`: every
/// version that shares the messages before it and has one there. `None`
/// when `shown` has no message `at`.
pub(crate) fn sides(members: &[Member], shown: usize, at: usize) -> Option<Sides> {
    let me = members.get(shown)?;
    let key = me.turns.get(at)?;
    // (the message's turn, when its side was first made, its versions)
    let mut found: Vec<(&str, i64, Vec<usize>)> = Vec::new();
    for (i, member) in members.iter().enumerate() {
        if member.turns.len() <= at || shared(&me.turns, &member.turns) < at {
            continue;
        }
        let turn = member.turns[at].as_str();
        match found.iter_mut().find(|(t, ..)| *t == turn) {
            Some((_, made, versions)) => {
                *made = (*made).min(member.created_ms);
                versions.push(i);
            }
            None => found.push((turn, member.created_ms, vec![i])),
        }
    }
    found.sort_by(|a, b| (a.1, a.0).cmp(&(b.1, b.0)));
    let mine = found.iter().position(|(t, ..)| *t == key.as_str())?;
    Some(Sides {
        sides: found.into_iter().map(|(_, _, versions)| versions).collect(),
        mine,
    })
}

/// The messages of `shown` where versions part, each with its sides.
pub(crate) fn parts(members: &[Member], shown: usize) -> Vec<(usize, Sides)> {
    let Some(me) = members.get(shown) else {
        return Vec::new();
    };
    (0..me.turns.len())
        .filter_map(|at| sides(members, shown, at).map(|s| (at, s)))
        .filter(|(_, s)| s.sides.len() > 1)
        .collect()
}

/// The version's own message: the last where it parts from the others.
/// There it stands alone on its side, as every version changed one
/// message and nothing after it is shared, so Remove Version… asks there
/// and the version beside it shows (Q1516). Earlier places it parts are
/// shared with the versions made from it or from the same message.
pub(crate) fn own_part(members: &[Member], shown: usize) -> Option<(usize, Sides)> {
    parts(members, shown).pop()
}

/// The version a side opens on: the one shown last, else the newest made.
pub(crate) fn pick(
    members: &[Member],
    side: &[usize],
    shown_ms: &dyn Fn(&str) -> Option<i64>,
) -> usize {
    side.iter()
        .copied()
        .max_by_key(|&i| (shown_ms(&members[i].id), members[i].created_ms, i))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
