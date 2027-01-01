//! The map of a conversation's versions, after KokonutUI's (Juanjose,
//! 2026-12-18, Q1510 C and Q1514 A; `docs/design/ai-branches-plan.md`):
//! a column at the conversation's right while it has versions, hollow dots
//! for the messages and filled ones for their replies, the version shown
//! in ink and the others faint. Pointing at a dot shows its words in a
//! small card; pressing one shows its version as the arrows do. In a pane
//! narrower than 400 points the map is a popup from "2 versions" in the
//! title row, so the conversation keeps its width.

use nsh_core::canvas::{LineCap, LineJoin};
use nsh_core::prelude::*;

use super::super::chat::Item;
use super::super::view::AI_TAB;
use super::super::{Agents, Menu, surfaces};
use super::view::{BUSY, now, shown_untracked, switch_to, turns_of, versions_of};
use super::{Map, Member, counted, map, own_part, pick};
use crate::{
    look::{self, palette},
    welcome::widgets,
    workbench::Workbench,
};

/// The column fits two lanes; from three it widens, to at most 88 points,
/// then scrolls sideways (the plan's section 7).
const RAIL: f32 = 52.0;
const RAIL_MAX: f32 = 88.0;
/// A row (a message, or its reply) and a lane, in points.
const ROW: f32 = 26.0;
const LANE: f32 = 18.0;
const PAD_X: f32 = 17.0;
const PAD_Y: f32 = 16.0;
/// Below this the pane is narrow, and the map a popup (Q1514).
pub(crate) const NARROW: f32 = 400.0;
/// The card of the dot under the pointer.
const CARD_W: f32 = 200.0;

/// What the map draws of the open conversation's versions, made again
/// only when they change, not as a reply comes in.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Model {
    pub map: Map,
    /// The version shown, as an index into `members`.
    pub shown: usize,
    /// The versions, oldest first.
    pub members: Vec<Member>,
    /// Each dot's message, its first words on one line.
    pub words: Vec<String>,
    /// The version shown works or waits for the user: nothing switches.
    pub busy: bool,
}

impl Model {
    /// How wide the drawing is, and the column around it.
    fn widths(&self) -> (f32, f32) {
        let drawn = 2.0 * PAD_X + self.map.lanes.saturating_sub(1) as f32 * LANE;
        (drawn, drawn.clamp(RAIL, RAIL_MAX))
    }

    fn height(&self) -> f32 {
        2.0 * PAD_Y + self.map.rows.saturating_sub(1) as f32 * ROW
    }

    /// The dot is on the version shown.
    fn lit(&self, dot: usize) -> bool {
        self.map.dots[dot].versions.contains(&self.shown)
    }

    /// Each lane's version and the dot of its own message: where it parts
    /// from the others for the last time (Remove Version…'s message).
    fn own_messages(&self) -> Vec<(usize, usize)> {
        (0..self.map.lanes)
            .filter_map(|lane| {
                let end = (0..self.members.len())
                    .filter(|&i| self.map.lane_of(i) == Some(lane))
                    .max_by_key(|&i| self.members[i].turns.len())?;
                let (at, _) = own_part(&self.members, end)?;
                let turn = &self.members[end].turns[at];
                let dot = self
                    .map
                    .dots
                    .iter()
                    .position(|d| d.asked && d.turn == *turn && d.versions.contains(&end))?;
                Some((end, dot))
            })
            .collect()
    }
}

fn x(lane: usize) -> f32 {
    PAD_X + lane as f32 * LANE
}

fn y(row: usize) -> f32 {
    PAD_Y + row as f32 * ROW
}

/// The open conversation's map (tracked), while it has versions.
pub(crate) fn model(a: &Agents) -> Option<Model> {
    let id = a.selected.get()?;
    let pending = a.pending.get();
    a.conversations.with(|all| {
        let (convs, members, shown) = versions_of(all, &id)?;
        if counted(&members) < 2 {
            return None;
        }
        let map = map(&members);
        let words = map
            .dots
            .iter()
            .map(|d| {
                let turns = turns_of(convs[d.versions[0]]);
                turns
                    .ids
                    .iter()
                    .position(|t| *t == d.turn)
                    .and_then(|i| turns.texts.get(i))
                    .map(|t| first_words(t))
                    .unwrap_or_default()
            })
            .collect();
        Some(Model {
            busy: pending || convs[shown].going(),
            members,
            shown,
            map,
            words,
        })
    })
}

/// A message's first words, on one line.
fn first_words(text: &str) -> String {
    let one = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > 160 {
        format!("{}…", one.chars().take(159).collect::<String>())
    } else {
        one
    }
}

/// The reply to message `turn` in conversation `id`: its last words.
fn reply_words(a: &Agents, id: &str, turn: &str) -> Option<String> {
    a.conversations.with_untracked(|all| {
        let c = all.iter().find(|c| c.info.id == id)?;
        let items = c.chart().items;
        let key = format!("u{turn}");
        let at = items
            .iter()
            .position(|i| matches!(i, Item::User { key: k, .. } if *k == key))?;
        items[at + 1..]
            .iter()
            .take_while(|i| !matches!(i, Item::User { .. }))
            .filter_map(|i| match i {
                Item::Reply { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .last()
            .map(first_words)
    })
}

/// The map drawn: the lines, the faint ones under the ink, then the dots,
/// the one under the pointer larger. Hollow dots are filled with `under`,
/// what the map lies on.
fn draw(m: &Model, hover: Option<usize>, under: AdaptiveColor) -> Painter {
    let p = palette();
    let lit = now(crate::look::accent_mark());
    let faint = now(p.muted).alpha(0.38);
    let under = now(under);
    let mut paint = Painter::new()
        .line_cap(LineCap::Round)
        .line_join(LineJoin::Round);
    for pass in [false, true] {
        for &(from, to) in &m.map.lines {
            let on = m.lit(from) && m.lit(to);
            if on != pass {
                continue;
            }
            let (a, b) = (&m.map.dots[from], &m.map.dots[to]);
            let (ax, ay, bx, by) = (x(a.lane), y(a.row), x(b.lane), y(b.row));
            paint = paint.begin_path().move_to(ax, ay);
            paint = if a.lane == b.lane {
                paint.line_to(bx, by)
            } else {
                paint.bezier_curve_to(
                    point(px(ax), px(ay + (by - ay) * 0.55)),
                    point(px(bx), px(ay + (by - ay) * 0.45)),
                    point(px(bx), px(by)),
                )
            };
            paint = paint
                .stroke_color(if on { lit } else { faint })
                .line_width(if on { 1.75 } else { 1.25 })
                .stroke();
        }
    }
    for (i, d) in m.map.dots.iter().enumerate() {
        let colour = if m.lit(i) { lit } else { faint };
        // A first message is the smaller dot, where a lane starts.
        let mut r = if d.asked && d.row == 0 { 2.5 } else { 3.5 };
        if hover == Some(i) {
            r *= 1.45;
        }
        paint = paint
            .begin_path()
            .arc(x(d.lane), y(d.row), r, 0.0, std::f32::consts::TAU)
            .fill_color(if d.asked { under } else { colour })
            .fill();
        if d.asked {
            paint = paint.stroke_color(colour).line_width(1.5).stroke();
        }
    }
    paint
}

/// The map's drawing, with a place over each dot to point at and press.
fn drawing(wb: &Workbench, m: &Model, under: AdaptiveColor) -> View {
    let v = wb.agents.versions;
    let (drawn_w, _) = m.widths();
    let shown_lane = m.map.lane_of(m.shown).unwrap_or_default();
    let drawn = m.clone();
    let mut out = view()
        .relative()
        .flex_none()
        .w(px(drawn_w))
        .h(px(m.height()))
        .opacity(if m.busy { 0.55 } else { 1.0 })
        .child(
            canvas(move || draw(&drawn, v.hover.get(), under))
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full()
                .accessible(true)
                .label(format!(
                    "The conversation's versions: version {} of {} shown",
                    shown_lane + 1,
                    m.map.lanes
                )),
        );
    for (i, d) in m.map.dots.iter().enumerate() {
        let words = format!(
            "{}: {}",
            if d.asked { "You asked" } else { "Reply" },
            m.words[i]
        );
        let mut hit = view()
            .absolute()
            .left(px(x(d.lane) - 9.0))
            .top(px(y(d.row) - 9.0))
            .w(px(18.0))
            .h(px(18.0))
            .rounded_full()
            .role(AccessibilityRole::Button)
            .label(words)
            .test_id("agent-versions-map-dot");
        if m.busy {
            hit = hit.tooltip(look::tip(BUSY));
        } else {
            hit = hit
                .on_mouse_enter(move |_: &MouseEvent| v.hover.set(Some(i)))
                .on_mouse_leave(move |_: &MouseEvent| {
                    if v.hover.get_untracked() == Some(i) {
                        v.hover.set(None);
                    }
                });
            if !m.lit(i) {
                let (workbench, model) = (wb.clone(), m.clone());
                hit = hit.on_press(move || press(&workbench, &model, i));
            }
        }
        out = out.child(hit);
    }
    out
}

/// A press on a dot of another version: that version shows, as the arrows
/// show it, asked first when files would move (Q1513).
pub(crate) fn press(wb: &Workbench, m: &Model, dot: usize) {
    let a = &wb.agents;
    let Some(d) = m.map.dots.get(dot) else {
        return;
    };
    let Some(s) = shown_untracked(a) else {
        return;
    };
    let here: Vec<usize> = d
        .versions
        .iter()
        .filter_map(|&i| m.members.get(i))
        .filter_map(|v| s.members.iter().position(|x| x.id == v.id))
        .collect();
    if here.is_empty() || here.contains(&s.shown) {
        return;
    }
    let seen = a.versions.shown.get_untracked();
    let target = pick(&s.members, &here, &|id| seen.get(id).copied());
    let side = if d.lane < m.map.lane_of(m.shown).unwrap_or_default() {
        -1.0
    } else {
        1.0
    };
    batch(|| {
        a.versions.hover.set(None);
        if a.menu.get_untracked() == Some(Menu::Versions) {
            a.menu.set(None);
        }
    });
    switch_to(wb, &s, target, side);
}

/// The open conversation with the map's column at its right, while it has
/// versions and the pane is 400 points wide or more.
pub(crate) fn with_rail(wb: &Workbench, body: View) -> View {
    let a = wb.agents.clone();
    let v = a.versions;
    let model = computed(move || model(&a));
    let (rail_wb, card_wb) = (wb.clone(), wb.clone());
    view()
        .flex_row()
        .flex_1()
        .min_h(px(0.0))
        .relative()
        .on_layout(move |frame: &Bounds<Points>| {
            let narrow = frame.size.width.0 < NARROW;
            if v.narrow.get_untracked() != narrow {
                v.narrow.set(narrow);
            }
        })
        .child(body.flex_1().min_w(px(0.0)))
        .child(dynamic(move || {
            match model.get().filter(|_| !v.narrow.get()) {
                Some(m) => rail(&rail_wb, &m).into_element(),
                None => view().into_element(),
            }
        }))
        .child(dynamic(move || card(&card_wb, model)))
}

/// The column: a hairline at its left and the tray's faint wash (the
/// plan's option C), scrolling down with a long conversation. It stands
/// between the pane's bars where the conversation passes under them.
fn rail(wb: &Workbench, m: &Model) -> View {
    let v = wb.agents.versions;
    let p = palette();
    let (drawn, width) = m.widths();
    let map = drawing(wb, m, p.ai.tray);
    let map: AnyElement = if drawn > width {
        scroll().horizontal().w(px(width)).child(map).into_element()
    } else {
        map.into_element()
    };
    view()
        .w(px(width))
        .flex_none()
        .border_l(px(look::HAIRLINE))
        .border_color(p.line)
        .bg(p.ai.tray)
        .mt(|| px(crate::panes::bar_over(AI_TAB)))
        .mb({
            let a = wb.agents.clone();
            move || px(a.foot_over())
        })
        .test_id("agent-versions-map")
        .child(
            scroll()
                .flex_1()
                .min_h(px(0.0))
                .content_offset(point(px(0.0), px(v.map_y.get_untracked())))
                .on_scroll(move |e: &ScrollEvent| v.map_y.set(e.offset.y.0))
                .child(map),
        )
}

/// The card of the dot under the pointer, left of the column: "You asked"
/// and the message's first lines, or the reply's (KokonutUI's).
fn card(wb: &Workbench, model: Memo<Option<Model>>) -> AnyElement {
    let v = wb.agents.versions;
    let none = || view().into_element();
    let Some(dot) = v.hover.get() else {
        return none();
    };
    if v.narrow.get() {
        return none();
    }
    let Some(m) = model.get() else {
        return none();
    };
    let Some(d) = m.map.dots.get(dot) else {
        return none();
    };
    let words = if d.asked {
        m.words[dot].clone()
    } else {
        reply_words(&wb.agents, &m.members[d.versions[0]].id, &d.turn).unwrap_or_default()
    };
    let (_, width) = m.widths();
    let top = crate::panes::bar_over(AI_TAB) + (y(d.row) - 18.0 - v.map_y.get()).max(look::GAP_4);
    let p = palette();
    surfaces::popup()
        .absolute()
        .right(px(width + look::GAP_6))
        .top(px(top))
        .w(px(CARD_W))
        .p(px(look::GAP_8))
        .gap(px(look::GAP_2))
        .z_index(6)
        .test_id("agent-versions-map-card")
        .child(widgets::small(
            if d.asked { "You asked" } else { "Reply" },
            p.muted,
        ))
        .child(
            text(words)
                .number_of_lines(3)
                .text_size(move || px(look::small()))
                .text_color(p.text),
        )
        .into_element()
}

/// "2 versions" in the title row while the open conversation has versions:
/// words in a wide pane, a pill that opens the map in a narrow one (Q1514).
pub(crate) fn title_count(wb: &Workbench) -> AnyElement {
    let a = wb.agents.clone();
    let count = computed({
        let a = a.clone();
        move || {
            let id = a.selected.get()?;
            a.conversations
                .with(|all| versions_of(all, &id).map(|(_, members, _)| counted(&members)))
        }
    });
    dynamic(move || {
        let Some(n) = count.get().filter(|n| *n > 1) else {
            return view().into_element();
        };
        let words = format!("{n} versions");
        let p = palette();
        if !a.versions.narrow.get() {
            return view()
                .mr(px(look::GAP_4))
                .test_id("agent-versions-title-count")
                .child(widgets::small(words, p.muted))
                .into_element();
        }
        let menu = a.menu;
        surfaces::ghost_pill()
            // Lit while its map shows, not made again for it
            // (`view::history_shown`).
            .style_when(
                move || menu.with(|menu| *menu == Some(Menu::Versions)),
                move |s| s.bg(p.ai.ghost_hover),
            )
            .gap(px(look::GAP_4))
            .role(AccessibilityRole::Button)
            .label(format!("{words}: show the map"))
            .test_id("agent-versions-title-count")
            .on_press(move || {
                menu.set((menu.get_untracked() != Some(Menu::Versions)).then_some(Menu::Versions))
            })
            .child(crate::icons::icon("git.branch", look::icon_small, p.text))
            .child(
                text(words)
                    .text_size(move || px(look::small()))
                    .text_color(p.text),
            )
            .into_element()
    })
    .into_element()
}

/// The map in a popup under the title row, in a narrow pane (Q1514):
/// "Versions of this conversation", the map, and beside it each version's
/// own message, the one shown in the text's colour.
pub(crate) fn popup(wb: &Workbench) -> AnyElement {
    let a = wb.agents.clone();
    let model = computed(move || model(&a));
    let wb = wb.clone();
    dynamic(move || {
        let Some(m) = model.get() else {
            return view().into_element();
        };
        let p = palette();
        let own = m.own_messages();
        // The names start beside the first message where versions part.
        let first = own
            .iter()
            .map(|&(_, dot)| m.map.dots[dot].row)
            .min()
            .unwrap_or_default();
        let mut names = view()
            .flex_1()
            .min_w(px(0.0))
            .gap(px(look::GAP_4))
            .pt(px((y(first) - 8.0).max(0.0)));
        for (n, &(end, dot)) in own.iter().enumerate() {
            let lit = end == m.shown;
            let name = view().test_id("agent-versions-map-version").child(
                widgets::small(
                    format!("Version {}: {}", n + 1, m.words[dot]),
                    if lit { p.text } else { p.muted },
                )
                .number_of_lines(1),
            );
            let name = if lit || m.busy {
                name
            } else {
                let (workbench, model) = (wb.clone(), m.clone());
                name.role(AccessibilityRole::Button)
                    .on_press(move || press(&workbench, &model, dot))
            };
            names = names.child(name);
        }
        view()
            .gap(px(look::GAP_6))
            .p(px(look::GAP_2))
            .test_id("agent-versions-map-popup")
            .child(widgets::small("Versions of this conversation", p.muted))
            .child(
                view()
                    .flex_row()
                    .gap(px(look::GAP_8))
                    .child(drawing(&wb, &m, p.ai.card))
                    .child(names),
            )
            .into_element()
    })
    .into_element()
}

/// "map: 2 lanes, 8 dots, 52 wide, version 2 shown; narrow false".
pub(crate) fn state(a: &Agents) -> String {
    let Some(m) = untracked(|| model(a)) else {
        return "map: none".into();
    };
    let (_, width) = m.widths();
    format!(
        "map: {} lanes, {} dots, {} rows, {width} wide, lane {} shown, busy {}; narrow {}, hover {:?}",
        m.map.lanes,
        m.map.dots.len(),
        m.map.rows,
        m.map.lane_of(m.shown).map_or(0, |l| l + 1),
        m.busy,
        a.versions.narrow.get_untracked(),
        a.versions.hover.get_untracked().map(|h| h + 1),
    )
}
