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
pub(crate) mod map;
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
    /// The pane is narrower than 400 points: the map is a popup from the
    /// title row's "2 versions" (Q1514).
    pub narrow: Signal<bool>,
    /// How far the map's column is scrolled down, for the card of the dot
    /// under the pointer.
    pub map_y: Signal<f32>,
    /// The check aid's slide held still for a clip's pictures: how far it
    /// has come, from 0 to 1 (`hold P`).
    pub held: Signal<Option<f32>>,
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
            narrow: signal(false),
            map_y: signal(0.0),
            held: signal(None),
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

/// A dot of the map (Q1510 C): a message, or its reply, at `row` (two
/// rows a message) of lane `lane`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Dot {
    pub lane: usize,
    pub row: usize,
    /// The user's message, hollow; else its reply, filled.
    pub asked: bool,
    /// The message's turn.
    pub turn: String,
    /// The versions that have it, as indices into the members.
    pub versions: Vec<usize>,
}

/// The map of a conversation's versions: its dots, the lines between
/// them, how many lanes and rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Map {
    pub dots: Vec<Dot>,
    pub lines: Vec<(usize, usize)>,
    pub lanes: usize,
    pub rows: usize,
}

impl Map {
    /// The lane the version `member` ends in.
    pub(crate) fn lane_of(&self, member: usize) -> Option<usize> {
        self.dots
            .iter()
            .rev()
            .find(|d| d.versions.contains(&member))
            .map(|d| d.lane)
    }
}

/// Draws the versions as KokonutUI's map does: the messages the versions
/// share once, and from each message where one parts a lane of its own,
/// beside the one it came from. A version that goes on from the end of a
/// lane goes on in it, so a lane ends at one version's last message.
pub(crate) fn map(members: &[Member]) -> Map {
    let mut m = Map::default();
    // The reply ending each run of messages drawn.
    let mut drawn: Vec<(&[String], usize)> = Vec::new();
    // Each lane's last row.
    let mut ends: Vec<usize> = Vec::new();
    for (i, member) in members.iter().enumerate() {
        let mut parent: Option<usize> = None;
        let mut lane: Option<usize> = None;
        for (d, turn) in member.turns.iter().enumerate() {
            let run = &member.turns[..=d];
            if let Some(&(_, reply)) = drawn.iter().find(|(r, _)| *r == run) {
                m.dots[reply - 1].versions.push(i);
                m.dots[reply].versions.push(i);
                parent = Some(reply);
                continue;
            }
            let l = *lane.get_or_insert_with(|| match parent {
                Some(p) if ends[m.dots[p].lane] == m.dots[p].row => m.dots[p].lane,
                _ => {
                    ends.push(0);
                    ends.len() - 1
                }
            });
            let row = 2 * d;
            for asked in [true, false] {
                m.dots.push(Dot {
                    lane: l,
                    row: row + usize::from(!asked),
                    asked,
                    turn: turn.clone(),
                    versions: vec![i],
                });
            }
            let reply = m.dots.len() - 1;
            if let Some(p) = parent {
                m.lines.push((p, reply - 1));
            }
            m.lines.push((reply - 1, reply));
            ends[l] = row + 1;
            m.rows = m.rows.max(row + 2);
            drawn.push((run, reply));
            parent = Some(reply);
        }
    }
    m.lanes = ends.len();
    m
}

/// The versions that have a message of their own: not one whose messages
/// are only the start of another's (its own taken out, or not yet sent).
pub(crate) fn counted(members: &[Member]) -> usize {
    members
        .iter()
        .filter(|m| {
            !members
                .iter()
                .any(|o| o.turns.len() > m.turns.len() && o.turns.starts_with(&m.turns))
        })
        .count()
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
