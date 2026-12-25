//! Versions in the AI pane (Juanjose, 2026-12-18, Q1510 C and Q1511–Q1517
//! A; `docs/design/ai-branches-plan.md`): ‹ 1/2 › under the message where
//! versions part, the message edited in place, Ask Again under the latest
//! reply, the slide of a switch, Remove Version… asked in the row, and
//! History's one row for a conversation's versions.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use nsh_core::animation::{Easing, KeyframeTiming, MotionChannel, MotionSpec};
use nsh_core::canvas::{LineCap, LineJoin};
use nsh_core::prelude::*;

use super::super::take_out::{self, How, Planned, Shift};
use super::super::{Agents, Conversation, surfaces};
use super::{Asking, Member, Sides, group_key, own_part, parts, pick, sides};
use crate::{
    agents::chat::story::{MadeFile, but_deleted},
    look::{self, motion::Eases as _, palette},
    welcome::widgets::{self, Kind, Size},
    workbench::Workbench,
};

/// How far the messages that change slide in a switch, in points.
const SLIDE: f32 = 14.0;
/// What a faded control says while the version shown works.
pub(crate) const BUSY: &str = "Stop the turn first, or let it finish";

/// The turns of a conversation's messages as its chat shows them, and
/// whether the latest one's reply is finished.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Turns {
    pub ids: Vec<String>,
    /// Each message's words.
    pub texts: Vec<String>,
    pub last_done: bool,
}

/// A conversation's turns and the chat they were read from: its last
/// entry and how many.
type Read = (u64, usize, Rc<Turns>);

thread_local! {
    /// Each conversation's turns: a chat is read again only when it grew.
    static TURNS: RefCell<HashMap<String, Read>> = RefCell::new(HashMap::new());
}

/// The turns of a conversation's messages, as its chat shows them.
pub(crate) fn turns_of(c: &Conversation) -> Rc<Turns> {
    let last = c.entries.keys().next_back().copied().unwrap_or(0);
    let count = c.entries.len();
    TURNS.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some((l, n, turns)) = cache.get(&c.info.id)
            && *l == last
            && *n == count
        {
            return turns.clone();
        }
        let chart = c.chart();
        let turns = Rc::new(Turns {
            last_done: chart
                .turns
                .last()
                .is_some_and(|t| t.state == super::super::chat::WorkState::Done),
            texts: chart.turns.iter().map(|t| t.text.clone()).collect(),
            ids: chart.turns.into_iter().map(|t| t.id).collect(),
        });
        cache.insert(c.info.id.clone(), (last, count, turns.clone()));
        turns
    })
}

/// What the open conversation's rows show of its versions, made again
/// only when it changes (a reply coming in doesn't): each message where
/// the version shown parts from the others, with its side (from 0) and
/// how many; the latest message, when its reply is finished, with how
/// many versions it has; whether the version shown works or waits for
/// the user; and whether its agent makes versions.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Marks {
    pub pagers: Vec<(String, usize, usize)>,
    pub again: Option<(String, usize)>,
    pub busy: bool,
    pub usable: bool,
}

/// The open conversation's [`Marks`] (tracked).
pub(crate) fn marks(a: &Agents) -> Marks {
    let Some(id) = a.selected.get() else {
        return Marks::default();
    };
    a.conversations.with(|all| {
        let Some(c) = all.iter().find(|c| c.info.id == id) else {
            return Marks::default();
        };
        let usable = !c.read_only() && take_out::available(&c.info.kind);
        let busy = c.going() || a.pending.get();
        let group = versions_of(all, &id).map(|(_, members, shown)| (members, shown));
        let pagers = group.as_ref().map_or_else(Vec::new, |(members, shown)| {
            parts(members, *shown)
                .into_iter()
                .filter_map(|(at, sides)| {
                    let turn = members[*shown].turns.get(at)?.clone();
                    Some((turn, sides.mine, sides.sides.len()))
                })
                .collect()
        });
        let turns = turns_of(c);
        let again = turns.ids.last().filter(|_| turns.last_done).map(|last| {
            let n = group
                .as_ref()
                .and_then(|(members, shown)| sides(members, *shown, turns.ids.len() - 1))
                .map_or(1, |sides| sides.sides.len());
            (last.clone(), n)
        });
        Marks {
            pagers,
            again,
            busy,
            usable,
        }
    })
}

/// The versions of a conversation: its group's conversations, oldest
/// first, and which is `id`.
#[derive(Clone)]
pub(crate) struct Shown {
    pub convs: Vec<Conversation>,
    pub members: Vec<Member>,
    pub shown: usize,
}

impl Shown {
    pub(crate) fn current(&self) -> &Conversation {
        &self.convs[self.shown]
    }

    /// The message `turn` of the version shown, from 0.
    pub(crate) fn at(&self, turn: &str) -> Option<usize> {
        self.members[self.shown]
            .turns
            .iter()
            .position(|t| t == turn)
    }

    /// Where the version shown parts from the others, message by message.
    pub(crate) fn parts(&self) -> Vec<(usize, Sides)> {
        parts(&self.members, self.shown)
    }

    /// The version shown's own message, where it stands alone.
    pub(crate) fn own_part(&self) -> Option<(usize, Sides)> {
        own_part(&self.members, self.shown)
    }

    pub(crate) fn sides(&self, at: usize) -> Option<Sides> {
        sides(&self.members, self.shown, at)
    }
}

/// The versions of conversation `id` among `all`, when it has others.
pub(crate) fn group_of(all: &[Conversation], id: &str) -> Option<Shown> {
    let (convs, members, shown) = versions_of(all, id)?;
    Some(Shown {
        convs: convs.into_iter().cloned().collect(),
        members,
        shown,
    })
}

/// The versions of conversation `id` among `all`, oldest first, when it
/// has others: their conversations, as members, and which is `id`. Nothing
/// is copied, as what is drawn from them is worked out on each update.
pub(crate) fn versions_of<'a>(
    all: &'a [Conversation],
    id: &str,
) -> Option<(Vec<&'a Conversation>, Vec<Member>, usize)> {
    let me = all.iter().find(|c| c.info.id == id)?;
    let key = group_key(&me.info);
    let mut convs: Vec<&Conversation> = all
        .iter()
        .filter(|c| c.in_history() && group_key(&c.info) == key)
        .collect();
    if convs.len() < 2 {
        return None;
    }
    convs.sort_by(|a, b| (a.info.created_ms, &a.info.id).cmp(&(b.info.created_ms, &b.info.id)));
    let members = convs
        .iter()
        .map(|c| Member {
            id: c.info.id.clone(),
            created_ms: c.info.created_ms,
            turns: turns_of(c).ids.clone(),
        })
        .collect();
    let shown = convs.iter().position(|c| c.info.id == id)?;
    Some((convs, members, shown))
}

/// The open conversation's versions.
pub(crate) fn shown_untracked(a: &Agents) -> Option<Shown> {
    let id = a.selected.get_untracked()?;
    a.conversations.with_untracked(|all| group_of(all, &id))
}

/// The version shown works or waits for the user: nothing switches,
/// edits or asks again until it is done (Q1510; plan section 7).
/// Whether a turn runs in `c`, or a message is on its way: the arrows,
/// Edit, Ask Again and Remove Version… wait for it.
pub(crate) fn busy(a: &Agents, c: &Conversation) -> bool {
    c.going() || a.pending.get_untracked()
}

pub(crate) fn now(colour: AdaptiveColor) -> Hsla {
    if nsh_core::element::dark() {
        colour.dark
    } else {
        colour.light
    }
}

// ---- Under the message where versions part --------------------------------

/// ‹ 1/2 › under the user's message `turn`, or what is asked there, from
/// the open conversation's [`Marks`].
pub(crate) fn under_message(wb: &Workbench, turn: &str, marks: &Marks) -> Option<AnyElement> {
    let a = &wb.agents;
    let v = a.versions;
    let at = marks.pagers.iter().position(|(t, ..)| t == turn)?;
    // A switch asked about takes the place of its arrows (Q1513).
    if let Some(ask) = v.asking.get()
        && ask.turn == turn
    {
        return Some(switch_question(wb, &ask).mt(px(look::GAP_4)).into_element());
    }
    // Remove Version… asks under the version's own message: the last
    // where it parts from another.
    if at + 1 == marks.pagers.len() && v.removing.get() {
        let s = shown_untracked(a)?;
        let (_, sides) = s.own_part()?;
        return Some(
            remove_question(wb, &s, &sides)
                .mt(px(look::GAP_4))
                .into_element(),
        );
    }
    let (_, mine, n) = marks.pagers[at];
    Some(
        view()
            .items_end()
            .mt(px(look::GAP_2))
            .child(pager(wb, turn, mine + 1, n, marks.busy))
            .into_element(),
    )
}

/// An arrow, drawn: the icons have no left chevron.
fn chevron(left: bool, enabled: bool, why: &'static str, press: impl Fn() + 'static) -> View {
    let drawn = canvas(move || {
        let c = now(palette().text);
        let (tip, back) = if left { (6.0, 9.5) } else { (10.0, 6.5) };
        Painter::new()
            .line_cap(LineCap::Round)
            .line_join(LineJoin::Round)
            .begin_path()
            .move_to(back, 4.5)
            .line_to(tip, 8.0)
            .line_to(back, 11.5)
            .stroke_color(c)
            .line_width(1.5)
            .stroke()
    })
    .w(px(16.0))
    .h(px(16.0));
    let words = if left {
        "Previous version"
    } else {
        "Next version"
    };
    let ai = palette().ai;
    let b = view()
        .w(px(22.0))
        .h(px(22.0))
        .items_center()
        .justify_center()
        .rounded_full()
        .role(AccessibilityRole::Button)
        .label(words.to_owned())
        .test_id(if left {
            "agent-versions-previous"
        } else {
            "agent-versions-next"
        })
        .child(drawn);
    if enabled {
        b.hover(move |s| s.bg(ai.ghost_hover))
            .eases_colors(look::motion::PRESS_MS)
            .tooltip(look::tip(words))
            .on_press(press)
    } else if why.is_empty() {
        b.opacity(0.35)
    } else {
        b.opacity(0.35).tooltip(look::tip(why))
    }
}

/// ‹ 2/3 ›: the versions of this message, the one shown counted.
fn pager(wb: &Workbench, turn: &str, i: usize, n: usize, busy: bool) -> View {
    let why = if busy { BUSY } else { "" };
    let (back, next) = (wb.clone(), wb.clone());
    let (t1, t2) = (turn.to_string(), turn.to_string());
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_2))
        .test_id("agent-versions")
        .label(format!("Version {i} of {n}"))
        .opacity(if busy { 0.55 } else { 1.0 })
        .child(chevron(true, !busy && i > 1, why, move || {
            go(&back, &t1, i - 2, -1.0)
        }))
        .child(
            text(format!("{i}/{n}"))
                .text_size(move || px(look::small()))
                .font_family(look::mono_family())
                .text_color(palette().muted)
                .test_id("agent-versions-count-here"),
        )
        .child(chevron(false, !busy && i < n, why, move || {
            go(&next, &t2, i, 1.0)
        }))
}

/// A press on ‹ or › (or a dot of the map): side `to` of the message
/// `turn`, from `side` (-1 left, 1 right). It asks first when files the
/// agent changed would move (Q1513), else switches at once.
pub(crate) fn go(wb: &Workbench, turn: &str, to: usize, side: f32) {
    let a = &wb.agents;
    let Some(s) = shown_untracked(a) else {
        return;
    };
    if busy(a, s.current()) {
        return;
    }
    let Some(at) = s.at(turn) else { return };
    let Some(sides) = s.sides(at) else { return };
    let Some(side_members) = sides.sides.get(to) else {
        return;
    };
    let seen = a.versions.shown.get_untracked();
    let target = pick(&s.members, side_members, &|id| seen.get(id).copied());
    switch_to(wb, &s, target, side);
}

/// Shows version `target` of the open conversation's versions `s`, what
/// changes sliding in from `side` (-1 left, 1 right). It asks first, under
/// the message where the two part, when files the agent changed would
/// move (Q1513); else it switches at once.
pub(crate) fn switch_to(wb: &Workbench, s: &Shown, target: usize, side: f32) {
    let a = &wb.agents;
    if target == s.shown || target >= s.members.len() || busy(a, s.current()) {
        return;
    }
    let at = super::shared(&s.members[s.shown].turns, &s.members[target].turns);
    let id = s.members[target].id.clone();
    let shifts = shifts_between(wb, s, target);
    // The message the question goes under, and the other version's number
    // there.
    let place = s.members[s.shown].turns.get(at).cloned().zip(
        s.sides(at)
            .and_then(|sides| sides.sides.iter().position(|side| side.contains(&target))),
    );
    let Some((turn, to)) = place.filter(|_| !shifts.is_empty()) else {
        a.show_version(&id, side, at);
        return;
    };
    // What would move is worked out first: with nothing to move, no
    // question (Q1513).
    let shown = s.current().info.id.clone();
    let workbench = wb.clone();
    a.versions.asking.set(None);
    wb.task(async move {
        let files = take_out::plan(&workbench, &shifts).await;
        let a = &workbench.agents;
        if a.selected.get_untracked().as_deref() != Some(shown.as_str())
            || a.versions.asking.get_untracked().is_some()
        {
            return;
        }
        if !files.iter().any(|f| f.how == How::Moves) {
            a.show_version(&id, side, at);
            say_left(a, &files);
            return;
        }
        batch(|| {
            a.versions.move_files.set(true);
            a.versions.removing.set(false);
            a.versions.editing.set(None);
            a.versions.asking.set(Some(Asking {
                turn,
                at,
                to: id,
                side,
                n: to + 1,
                files,
                shifts,
                working: false,
            }));
        });
        a.versions.reveal_asked();
    });
}

/// The files the agent changed that a switch from the version shown to
/// `target` moves: each one's changes in the shown version from where
/// the two part, to take back, and the target's, to make.
fn shifts_between(wb: &Workbench, s: &Shown, target: usize) -> Vec<Shift> {
    let mine = &s.members[s.shown];
    let theirs = &s.members[target];
    let at = super::shared(&mine.turns, &theirs.turns);
    let own = |c: &Conversation, member: &Member| {
        member
            .turns
            .get(at)
            .map(|turn| files_from(wb, c, turn))
            .unwrap_or_default()
    };
    let mut shifts: Vec<Shift> = Vec::new();
    for (file, again) in own(s.current(), mine)
        .into_iter()
        .map(|f| (f, false))
        .chain(own(&s.convs[target], theirs).into_iter().map(|f| (f, true)))
    {
        let at = match shifts.iter().position(|x| x.path == file.path) {
            Some(at) => at,
            None => {
                shifts.push(Shift {
                    path: file.path.clone(),
                    back: Vec::new(),
                    again: Vec::new(),
                    deleted: 0,
                });
                shifts.len() - 1
            }
        };
        shifts[at].deleted += file.deleted;
        if again {
            shifts[at].again.extend(file.changes);
        } else {
            shifts[at].back.extend(file.changes);
        }
    }
    shifts
}

/// Shows the asked switch's version, its files moved first when ticked.
pub(crate) fn confirm_switch(wb: &Workbench) {
    let a = &wb.agents;
    let Some(ask) = a.versions.asking.get_untracked() else {
        return;
    };
    if ask.working {
        return;
    }
    if !a.versions.move_files.get_untracked() {
        a.show_version(&ask.to, ask.side, ask.at);
        return;
    }
    a.versions.asking.set(Some(Asking {
        working: true,
        ..ask.clone()
    }));
    let workbench = wb.clone();
    wb.task(async move {
        let moved = take_out::shift(&workbench, &ask.shifts).await;
        let a = &workbench.agents;
        a.show_version(&ask.to, ask.side, ask.at);
        let mut left: Vec<Planned> = Vec::new();
        for (paths, how) in [(&moved.changed, How::Changed), (&moved.unable, How::Unable)] {
            for path in paths {
                left.push(Planned {
                    path: path.clone(),
                    added: 0,
                    removed: 0,
                    deleted: 0,
                    how,
                });
            }
        }
        say_left(a, &left);
    });
}

/// Names the files a switch left as they were, in the pane's problem line.
fn say_left(a: &Agents, files: &[Planned]) {
    let names = |how: How| -> Vec<String> {
        files
            .iter()
            .filter(|f| f.how == how)
            .map(|f| super::super::chat::step_details::base_name(&f.path))
            .collect()
    };
    let mut text = String::new();
    for (names, why) in [
        (names(How::Changed), "changed since"),
        (names(How::Unable), "couldn't be moved"),
    ] {
        match names.as_slice() {
            [] => {}
            [one] => text.push_str(&format!("{one} {why}, so it stays as it is. ")),
            many => text.push_str(&format!(
                "{} files {why}, so they stay as they are: {}. ",
                many.len(),
                many.join(", ")
            )),
        }
    }
    if !text.is_empty() {
        a.problem.set(Some(text.trim_end().to_string()));
    }
}

/// The switch's tick: "Also put fit.R back as version 1 left it (+1 −1)".
pub(crate) fn switch_words(files: &[Planned], n: usize) -> String {
    let moving: Vec<&Planned> = files.iter().filter(|f| f.how == How::Moves).collect();
    let but = but_deleted(moving.iter().map(|f| f.deleted).sum());
    match moving.as_slice() {
        [one] => format!(
            "Also put {} back as version {n} left it (+{} −{}){but}",
            super::super::chat::step_details::base_name(&one.path),
            one.added,
            one.removed
        ),
        many => format!(
            "Also put {} files back as version {n} left them{but}: {}",
            many.len(),
            many.iter()
                .map(|f| super::super::chat::step_details::base_name(&f.path))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// "Show version 1 of this message?": what moves, what stays, then
/// Cancel and Show Version 1 in ink. Nothing is lost, so nothing is red.
fn switch_question(wb: &Workbench, ask: &Asking) -> View {
    let v = wb.agents.versions;
    let p = palette();
    let working = ask.working;
    look::on_escape(move || {
        if !working {
            v.asking.set(None)
        }
    });
    let workbench = wb.clone();
    let show = widgets::button(
        &format!("Show Version {}", ask.n),
        None,
        Kind::Ink,
        Size::Row,
    )
    .test_id("agent-versions-switch-confirm");
    let cancel = widgets::button("Cancel", None, Kind::Plain, Size::Row)
        .test_id("agent-versions-switch-cancel");
    let (show, cancel) = if working {
        (show.opacity(0.4), cancel.opacity(0.4))
    } else {
        (
            show.on_press(move || confirm_switch(&workbench)),
            cancel.on_press(move || v.asking.set(None)),
        )
    };
    question_card(format!("Show version {} of this message?", ask.n))
        .element_ref(&v.asked_at)
        .test_id("agent-versions-switch")
        .child(
            widgets::wrapping_checkbox(
                v.move_files.get(),
                &switch_words(&ask.files, ask.n),
                move |on| v.move_files.set(on),
            )
            .test_id("agent-versions-switch-files"),
        )
        .child(widgets::small(
            "Code either version ran in your R or Python session stays: its variables, plots and the files that code wrote.",
            p.muted,
        ))
        .child(
            view()
                .flex_row()
                .justify_end()
                .gap(px(look::GAP_6))
                .child(cancel)
                .child(show),
        )
}

// ---- Edit in place --------------------------------------------------------

/// The files the turns from `turn` on changed that Sandhill can put back,
/// each once: what Edit's tick names (E4 A).
pub(crate) fn files_from(wb: &Workbench, c: &Conversation, turn: &str) -> Vec<MadeFile> {
    let chart = c.chart();
    let Some(at) = chart.turns.iter().position(|t| t.id == turn) else {
        return Vec::new();
    };
    let mut files: Vec<MadeFile> = Vec::new();
    for t in &chart.turns[at..] {
        // What a version carried from its source comes before its first
        // message of its own.
        for file in t.carried.iter().chain(&t.files) {
            match files.iter_mut().find(|f| f.path == file.path) {
                Some(kept) => kept.join(file),
                None => files.push(file.clone()),
            }
        }
    }
    files
        .retain(|f| take_out::undoable(&f.path, &super::super::earlier::known_now(wb, &f.changes)));
    files
}

/// The edit box's tick: "Also put back fit.R as it was before this message
/// (+1 −1)", or the files named when there are several.
pub(crate) fn put_back_words(wb: &Workbench, files: &[MadeFile]) -> String {
    let but = but_deleted(files.iter().map(|f| f.deleted).sum());
    match files {
        [one] => {
            let name = super::super::chat::step_details::base_name(&one.path);
            let changes = super::super::earlier::known_now(wb, &one.changes);
            match super::super::chat::story::total(&changes) {
                (Some(added), Some(removed)) => {
                    format!(
                        "Also put back {name} as it was before this message (+{added} −{removed}){but}"
                    )
                }
                _ => format!("Also put back {name} as it was before this message{but}"),
            }
        }
        many => format!(
            "Also put back {} files as they were before this message{but}: {}",
            many.len(),
            many.iter()
                .map(|f| super::super::chat::step_details::base_name(&f.path))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// Opens the message `turn` of the open conversation in place.
pub(crate) fn start_editing(wb: &Workbench, turn: &str) {
    let a = &wb.agents;
    let Some(c) = a.current_untracked() else {
        return;
    };
    if c.read_only() || busy(a, &c) {
        return;
    }
    let Some(text) = c
        .chart()
        .turns
        .iter()
        .find(|t| t.id == turn)
        .map(|t| t.text.clone())
    else {
        return;
    };
    batch(|| {
        a.versions.asking.set(None);
        a.versions.removing.set(false);
        a.versions.words.set(text);
        a.versions.put_back.set(true);
        a.versions.editing.set(Some(super::Editing {
            conversation: c.info.id.clone(),
            turn: turn.to_string(),
        }));
    });
}

/// How many versions the message `turn` of `c` has now (1 before it parts).
fn versions_here(a: &Agents, c: &Conversation, turn: &str) -> usize {
    let found = a
        .conversations
        .with_untracked(|all| group_of(all, &c.info.id));
    found
        .and_then(|s| s.at(turn).and_then(|at| s.sides(at)))
        .map_or(1, |sides| sides.sides.len())
}

/// "Sending makes version 3. Versions 1 and 2 stay."
pub(crate) fn sending_words(n: usize) -> String {
    let stay = match n {
        1 => "Version 1 stays".to_string(),
        2 => "Versions 1 and 2 stay".to_string(),
        n => format!("Versions 1 to {n} stay"),
    };
    format!("Sending makes version {}. {stay}.", n + 1)
}

/// The message being edited: its words in a box in place of the bubble,
/// what sending does, the files' tick, then Cancel and Send in ink
/// (Q1512). Return sends and Escape cancels.
pub(crate) fn edit_box(wb: &Workbench, c: &Conversation, turn: &str, chips: &[String]) -> View {
    let a = wb.agents.clone();
    let v = a.versions;
    let p = palette();
    let files = files_from(wb, c, turn);
    let n = versions_here(&a, c, turn);
    look::on_escape(move || v.editing.set(None));
    let send = {
        let wb = wb.clone();
        move || {
            let _ = send_editing(&wb);
        }
    };
    let send_key = send.clone();
    // It takes the keyboard as it opens.
    let field_ref = element_ref();
    request_animation_frame(move |_| field_ref.focus());
    let field = nsh_core::element::input()
        .element_ref(&field_ref)
        .multiline(true)
        .auto_correct(false)
        .value(move || v.words.get())
        .on_change(move |t: &str| v.words.set(t.to_string()))
        .on_key_down(move |e: &KeyEvent| {
            if e.key == "enter" && !e.modifiers.shift && !e.modifiers.alt {
                send_key();
            } else if e.key == "escape" {
                v.editing.set(None);
            }
        })
        .w_full()
        .min_h(px(look::body() * 2.6))
        .text_size(move || px(look::body()))
        .text_color(p.text)
        .test_id("agent-versions-edit-text");
    let tick = (!files.is_empty()).then(|| {
        widgets::wrapping_checkbox(v.put_back.get(), &put_back_words(wb, &files), move |on| {
            v.put_back.set(on)
        })
        .test_id("agent-versions-edit-files")
    });
    view()
        .w_full()
        .gap(px(look::GAP_6))
        .px(px(look::AI_BUBBLE_PAD_X))
        .py(px(look::AI_BUBBLE_PAD_Y))
        .rounded(px(look::AI_BUBBLE_RADIUS))
        .bg(p.ai.bubble)
        .test_id("agent-versions-edit")
        .child(field)
        .child((!chips.is_empty()).then(|| widgets::small(chips.join(" · "), p.muted)))
        .child(tick)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(
                    widgets::small(sending_words(n), p.muted)
                        .flex_1()
                        .min_w(px(0.0))
                        .test_id("agent-versions-edit-words"),
                )
                .child(
                    surfaces::ghost_button("Cancel")
                        .test_id("agent-versions-edit-cancel")
                        .on_press(move || v.editing.set(None)),
                )
                .child(
                    surfaces::ink_button("Send")
                        .test_id("agent-versions-edit-send")
                        .on_press(send),
                ),
        )
}

/// Send in the edit box: a version with the box's words.
pub(crate) fn send_editing(wb: &Workbench) -> Result<(), String> {
    let a = &wb.agents;
    let editing = a
        .versions
        .editing
        .get_untracked()
        .ok_or("nothing is edited")?;
    let c = a
        .conversations
        .with_untracked(|all| {
            all.iter()
                .find(|c| c.info.id == editing.conversation)
                .cloned()
        })
        .ok_or("the conversation is gone")?;
    let words = a.versions.words.get_untracked().trim().to_string();
    if words.is_empty() {
        return Err("the box is empty".into());
    }
    let turn = editing.turn;
    let put_back = a.versions.put_back.get_untracked();
    let chips = c
        .chart()
        .turns
        .iter()
        .find(|t| t.id == turn)
        .map(|t| t.chips.clone())
        .unwrap_or_default();
    a.make_version(wb, &c, &turn, words, chips, put_back);
    Ok(())
}

/// The message a version is being made of, until it is sent: its new
/// words, faded, and "Making version 2…" under them.
pub(crate) fn making(wb: &Workbench, turn: &str) -> Option<View> {
    let a = &wb.agents;
    let m = a.versions.making.get()?;
    if m.turn != turn || a.selected.get().as_deref() != Some(m.conversation.as_str()) {
        return None;
    }
    let n = a
        .current_untracked()
        .map_or(2, |c| versions_here(a, &c, turn) + 1);
    let p = palette();
    Some(
        view()
            .items_end()
            .gap(px(look::GAP_4))
            .test_id("agent-versions-making")
            .child(
                surfaces::bubble().opacity(0.55).child(
                    text(m.words)
                        .text_size(move || px(look::body()))
                        .text_color(p.text),
                ),
            )
            .child(widgets::small(format!("Making version {n}…"), p.muted)),
    )
}

/// Remove Version… in the conversation's actions: asked under the message
/// where the version shown parts from the others.
pub(crate) fn ask_remove(a: &Agents) -> Result<(), String> {
    let s = shown_untracked(a).ok_or("this conversation has one version")?;
    if busy(a, s.current()) {
        return Err(BUSY.into());
    }
    batch(|| {
        a.menu.set(None);
        a.versions.asking.set(None);
        a.versions.editing.set(None);
        a.versions.removing.set(true);
    });
    a.versions.reveal_asked();
    Ok(())
}

// ---- Ask Again ---------------------------------------------------------------

/// Ask Again (↻) beside Copy under the latest finished reply only
/// (Q1511): a version of the latest message with the same words.
pub(crate) fn ask_again(wb: &Workbench, footer: &str, marks: &Marks) -> Option<View> {
    let (last, n) = marks.again.clone()?;
    if !marks.usable || footer.strip_prefix('f') != Some(last.as_str()) {
        return None;
    }
    let words = format!("Ask Again: this answer stays as version {n}");
    let button = look::icon_button("refresh", false, || false)
        .label("Ask Again".to_owned())
        .test_id("agent-reply-again")
        .tooltip(look::tip(if marks.busy { BUSY } else { &words }));
    if marks.busy {
        return Some(button.opacity(0.4));
    }
    let wb = wb.clone();
    Some(button.on_press(move || again(&wb, &last)))
}

/// Ask Again on `turn`: Edit with the same words, its files put back as
/// Edit's tick does by default.
pub(crate) fn again(wb: &Workbench, turn: &str) {
    let a = &wb.agents;
    let Some(c) = a.current_untracked() else {
        return;
    };
    if busy(a, &c) {
        return;
    }
    let Some(t) = c.chart().turns.into_iter().find(|t| t.id == turn) else {
        return;
    };
    a.make_version(wb, &c, turn, t.text, t.chips, true);
}

// ---- The switch's slide -----------------------------------------------------------

/// What the switch changed slides in from the side of the arrow pressed
/// and fades in, over about 0.2 s on the soft spring; at once with Reduce
/// Motion.
pub(crate) fn sliding(a: &Agents, key: &str, el: AnyElement) -> AnyElement {
    let side = a.versions.slide.with_untracked(|slide| {
        slide
            .as_ref()
            .filter(|(_, keys)| keys.iter().any(|k| k == key))
            .map(|(side, _)| *side)
    });
    let Some(side) = side else {
        return el;
    };
    // Held still for a clip's pictures (the check aid's `hold P`).
    let held = a.versions.held;
    if held.get_untracked().is_some() {
        let m = motion();
        effect(move || {
            let p = held.get().unwrap_or(1.0);
            m.value(MotionChannel::TranslateX)
                .set(side * SLIDE * (1.0 - p));
            m.value(MotionChannel::Opacity).set(p);
        });
        return view().w_full().bind_motion(&m).child(el).into_element();
    }
    if !look::motion::moves() {
        return el;
    }
    let spec = MotionSpec::new(KeyframeTiming::new(200.0).easing(Easing::EaseOut))
        .values(MotionChannel::Opacity, [0.0, 1.0])
        .values(MotionChannel::TranslateX, [side * SLIDE, 0.0])
        .spring(look::motion::spring());
    view()
        .w_full()
        .bind_motion(&look::motion::entrance(spec))
        .child(el)
        .into_element()
}

// ---- Remove Version… ---------------------------------------------------------------

/// "Remove version 2 of this message?": the version shown leaves the
/// conversation, the version beside it shows (Q1516).
fn remove_question(wb: &Workbench, s: &Shown, sides: &Sides) -> View {
    let a = wb.agents.clone();
    let v = a.versions;
    let p = palette();
    let (i, _) = sides.count();
    let other = if sides.mine == 0 { 2 } else { i - 1 };
    look::on_escape(move || v.removing.set(false));
    let id = s.current().info.id.clone();
    let workbench = wb.clone();
    question_card(format!("Remove version {i} of this message?"))
        .element_ref(&v.asked_at)
        .test_id("agent-versions-remove")
        .child(widgets::small(
            format!(
                "This message, its reply and the turns after it leave the conversation, which shows version {other} again. Files stay as they are."
            ),
            p.muted,
        ))
        .child(
            view()
                .flex_row()
                .justify_end()
                .gap(px(look::GAP_6))
                .child(
                    widgets::button("Cancel", None, Kind::Plain, Size::Row)
                        .test_id("agent-versions-remove-cancel")
                        .on_press(move || v.removing.set(false)),
                )
                .child(
                    widgets::button("Remove", None, Kind::Danger, Size::Row)
                        .test_id("agent-versions-remove-confirm")
                        .on_press(move || workbench.agents.remove_version(&workbench, &id)),
                ),
        )
}

/// A question asked in the row: its title, then what follows.
pub(crate) fn question_card(title: String) -> View {
    let p = palette();
    view()
        .w_full()
        .gap(px(look::GAP_6))
        .p(px(look::GAP_8))
        .rounded(px(look::RADIUS))
        .bg(p.ink(look::ROW_HOVER))
        .child(
            text(title)
                .text_size(move || px(look::body()))
                .text_color(p.text)
                .style_with(|s| s.font_weight(FontWeight::SEMIBOLD)),
        )
}

/// The version beside `id` in its group, to show once `id` goes: the side
/// before its own at its own message, else the one after.
pub(crate) fn neighbour(a: &Agents, id: &str) -> Option<String> {
    let s = a.conversations.with_untracked(|all| group_of(all, id))?;
    let (_, sides) = s.own_part()?;
    let to = if sides.mine == 0 { 1 } else { sides.mine - 1 };
    let seen = a.versions.shown.get_untracked();
    let target = pick(&s.members, sides.sides.get(to)?, &|id| {
        seen.get(id).copied()
    });
    Some(s.members[target].id.clone())
}

// ---- History ----------------------------------------------------------------------

/// History's one row for a conversation's versions (Q1515): of the rows
/// found, each group keeps the version shown last, else the newest.
pub(crate) fn one_row_each(a: &Agents, ids: &[String]) -> Vec<String> {
    let seen = a.versions.shown.get();
    a.conversations.with(|all| {
        let mut kept: Vec<(String, String)> = Vec::new();
        for id in ids {
            let Some(c) = all.iter().find(|c| &c.info.id == id) else {
                kept.push((id.clone(), id.clone()));
                continue;
            };
            let key = group_key(&c.info).to_string();
            match kept.iter_mut().find(|(k, _)| *k == key) {
                Some((_, best)) => {
                    let rank = |id: &str| {
                        let made = all
                            .iter()
                            .find(|c| c.info.id == id)
                            .map_or(0, |c| c.info.created_ms);
                        (seen.get(id).copied(), made)
                    };
                    if rank(id) > rank(best) {
                        *best = id.clone();
                    }
                }
                None => kept.push((key, id.clone())),
            }
        }
        kept.into_iter().map(|(_, id)| id).collect()
    })
}

/// "2 versions" for History's row of `id`, when it has others.
pub(crate) fn count_words(a: &Agents, id: &str) -> Option<String> {
    let n = a
        .conversations
        .with(|all| versions_of(all, id).map(|(_, members, _)| super::counted(&members)))?;
    (n > 1).then(|| format!("{n} versions"))
}
