//! Draws the model and effort popup (`super`): the models and the chosen
//! model's levels side by side, the account row at the foot, and the
//! accounts in place of the models. As drawn on
//! `docs/design/ui/model-picker/picker-page.html` (direction B): 380 × 360
//! on the floating surface, the models column 226 wide.
//!
//! The rows are made once each (keyed by what they show), so picking a
//! model, starring one or moving the keyboard keeps the list where it is
//! scrolled; the levels column is made again only when the chosen model's
//! levels differ, and then fades across.

use std::{cell::Cell, rc::Rc};

use nsh_core::prelude::*;

use super::{
    AccountRow, At, Keys, Levels, Line, Lists, Offer, Row, account_line, account_rows, bar_heights,
    levels, lines, toggle_favourite, warm,
};
use crate::agents::{Agents, KINDS, Menu, composer, kind_of, turned_off};
use crate::icons::{agent as agent_mark, glyph, icon};
use crate::look::motion::Moves as _;
use crate::look::{self, palette};
use crate::{settings, welcome, workbench::Workbench};

/// The popup's width, as before (Juanjose, 2026-11-12).
pub(in crate::agents) const WIDTH: f32 = 380.0;
/// Its height inside its edge and its 6 points of room: 360 in all.
const HEIGHT: f32 = 346.0;
/// The models column's width, as drawn.
const MODELS_WIDTH: f32 = 226.0;

/// What the popup shows now, read tracked so what draws it follows.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::agents) struct Now {
    /// The agent chosen: the conversation's, or the new conversation's.
    pub kind: String,
    /// Its name ("Codex").
    pub name: String,
    pub lines: Vec<Line>,
    pub levels: Levels,
    /// The chosen agent's models, with the chosen model's levels.
    pub models: composer::Models,
    /// The chosen model's ID.
    pub model: Option<String>,
    /// The level picked: carried by the model's ID, or picked on its own
    /// (not the one shown when nothing is picked).
    pub picked: Option<String>,
}

/// What the popup shows now, from the pane's state.
pub(in crate::agents) fn now(a: &Agents) -> Now {
    let current = a.current();
    let kind = a.provider();
    let options = a.options(current.as_ref());
    let favourites = a.favourites.get();
    let agents: Vec<Offer> = KINDS
        .iter()
        .filter(|k| !turned_off(k.kind))
        .map(|k| Offer {
            kind: k.kind.into(),
            name: k.name.into(),
            models: a.available_models(k.kind, options.model.as_deref().filter(|_| k.kind == kind)),
        })
        .collect();
    let models = a.available_models(&kind, options.model.as_deref());
    let model = super::super::view::selected_model(&models, options.model.as_deref()).id;
    let name = kind_of(&kind).map_or_else(|| kind.clone(), |k| k.name.to_owned());
    let lines = lines(&Lists {
        agents: &agents,
        favourites: &favourites,
        conversation: current.as_ref().map(|c| c.info.kind.as_str()),
        chosen: (&kind, model.as_deref()),
    });
    let offer = Offer {
        kind: kind.clone(),
        name: name.clone(),
        models,
    };
    let levels = levels(&offer, model.as_deref(), options.effort.as_deref());
    let picked = offer
        .models
        .variant_effort(model.as_deref())
        .or(options.effort.as_deref())
        .map(str::to_owned);
    Now {
        kind,
        name,
        lines,
        levels,
        models: offer.models,
        model,
        picked,
    }
}

/// The popup's contents, made once as it opens.
pub(in crate::agents) fn popup(wb: &Workbench) -> AnyElement {
    let picker = wb.agents.picker;
    let (models, accounts) = (wb.clone(), wb.clone());
    view()
        .h(px(HEIGHT))
        .test_id("model-picker")
        .child(
            when(
                move || picker.with(|s| s.accounts),
                move || accounts_view(&accounts),
            )
            .otherwise(move || models_view(&models)),
        )
        .into_element()
}

/// The models and the levels side by side, and the account row.
fn models_view(wb: &Workbench) -> View {
    let a = wb.agents.clone();
    let p = palette();
    let shown = {
        let a = a.clone();
        computed(move || now(&a))
    };
    let picker = a.picker;
    let ring_row = computed(move || {
        let keys = picker.with(|s| s.keys.clone())?;
        shown.with(|now| keys.model_row(&now.lines).map(Row::at))
    });
    let ring_level = computed(move || {
        let keys = picker.with(|s| s.keys.clone())?;
        shown.with(|now| keys.level_row(&now.levels))
    });
    let list = element_ref();
    let place = Placer::new(list);
    let rows_wb = wb.clone();
    let rows_place = place.clone();
    let models = scroll()
        .w(px(MODELS_WIDTH))
        .flex_none()
        .element_ref(&list)
        .test_id("model-picker-models")
        .on_layout(move |frame: &Bounds<Points>| place.list(frame.size.height.0))
        .child(view().w_full().gap(px(look::GAP_2)).child(each(
            move || shown.with(|now| now.lines.clone()),
            |line: &Line| line.clone(),
            move |line, _| line_view(&rows_wb, line.get_untracked(), ring_row, &rows_place),
        )));
    let levels_wb = wb.clone();
    let levels = view()
        .flex_1()
        .min_w(px(0.0))
        .gap(px(look::GAP_2))
        .test_id("model-picker-levels")
        .child(look::menu_heading("Effort"))
        .child(each(
            move || vec![shown.with(|now| now.levels.set())],
            |set: &Result<Vec<String>, String>| set.clone(),
            move |set, _| level_set(&levels_wb, set.get_untracked(), shown, ring_level),
        ));
    let foot_wb = wb.clone();
    view()
        .size_full()
        .gap(px(look::GAP_6))
        .child(
            view()
                .flex_row()
                .flex_1()
                .min_h(px(0.0))
                .gap(px(look::GAP_6))
                .child(models)
                .child(view().w(px(1.0)).my(px(look::GAP_2)).flex_none().bg(p.line))
                .child(levels),
        )
        .child(dynamic(move || account_foot(&foot_wb)))
}

/// Puts the chosen model in view as the list opens: when its row is past
/// the list's foot, the list scrolls to show it 72 points from the top, as
/// drawn. Once each time the models show.
#[derive(Clone)]
struct Placer(Rc<Placing>);

struct Placing {
    list: ElementRef,
    height: Cell<f32>,
    row: Cell<Option<(f32, f32)>>,
    done: Cell<bool>,
}

impl Placer {
    fn new(list: ElementRef) -> Self {
        Placer(Rc::new(Placing {
            list,
            height: Cell::new(0.0),
            row: Cell::new(None),
            done: Cell::new(false),
        }))
    }

    /// The list's height, as laid out.
    fn list(&self, height: f32) {
        self.0.height.set(height);
        self.place();
    }

    /// The chosen row's frame in the list.
    fn row(&self, frame: &Bounds<Points>) {
        self.0
            .row
            .set(Some((frame.origin.y.0, frame.size.height.0)));
        self.place();
    }

    fn place(&self) {
        let s = &self.0;
        let (height, Some((top, tall))) = (s.height.get(), s.row.get()) else {
            return;
        };
        if s.done.get() || height <= 0.0 {
            return;
        }
        s.done.set(true);
        if top + tall > height - 8.0 {
            s.list
                .scroll_to(point(px(0.0), px((top - 72.0).max(0.0))), false);
        }
    }
}

fn line_view(wb: &Workbench, line: Line, ring: Memo<Option<At>>, place: &Placer) -> View {
    match line {
        Line::Heading { kind: None, name } => look::menu_heading(&name),
        Line::Heading {
            kind: Some(kind),
            name,
        } => agent_heading(&kind, &name),
        Line::Note(words) => note(&words),
        Line::Model(row) => model_row(wb, row, ring, place),
    }
}

/// An agent's group name, with its mark: small, semibold, muted.
fn agent_heading(kind: &str, name: &str) -> View {
    let p = palette();
    view()
        .flex_row()
        .items_center()
        .gap(move || px(look::icon_gap()))
        .pt(px(5.0))
        .pb(px(1.0))
        .px(px(look::GAP_6))
        .test_id("model-picker-agent")
        .child(agent_mark(kind, look::icon_small, p.muted))
        .child(
            text(name.to_owned())
                .text_size(move || px(look::group_heading()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.muted)
                .number_of_lines(1),
        )
}

/// A sentence under an agent's name, lined up with the models' names.
fn note(words: &str) -> View {
    let p = palette();
    view()
        .pt(px(look::GAP_2))
        .pb(px(look::GAP_4))
        .pr(px(look::GAP_6))
        .pl(move || px(look::GAP_6 + look::icon() + look::icon_gap()))
        .test_id("model-picker-note")
        .child(
            text(words.to_owned())
                .text_size(move || px(look::small()))
                .text_color(p.muted),
        )
}

/// A faint word at a row's end: "Default", "Not offered now".
fn tag(words: &str) -> Text {
    let p = palette();
    text(words.to_owned())
        .text_size(move || px(look::small()))
        .text_color(p.faint)
        .number_of_lines(1)
        .flex_none()
}

/// The check before a chosen item's name, in the text colour, or its room.
fn lead(chosen: bool, id: &str) -> View {
    let p = palette();
    view()
        .w(move || px(look::icon()))
        .flex_none()
        .items_center()
        .child(chosen.then(|| icon("check", look::icon, p.text).test_id(id)))
}

/// The keyboard's row: the hover's wash and a thin ring in the accent,
/// inside the row's edge.
fn ringed(s: nsh_core::element::StyleRefinement) -> nsh_core::element::StyleRefinement {
    let p = palette();
    s.bg(p.ink(look::MENU_TINT))
        .outline(px(1.0))
        .outline_color(p.accent_a(0.6))
        .outline_offset(px(-1.0))
}

/// A model's row: the check, the agent's mark in Favorites, the name, its
/// tag, and its star (only on a favourite, or under the pointer or the
/// keyboard). The chosen one has its check alone; the wash is the pointer's
/// and the keyboard's.
fn model_row(wb: &Workbench, row: Row, ring: Memo<Option<At>>, place: &Placer) -> View {
    let p = palette();
    let at = row.at();
    let on_ring = {
        let at = at.clone();
        move || ring.with(|r| r.as_ref() == Some(&at))
    };
    let colour = if row.usable { p.text } else { p.faint };
    let mut pick = view()
        .flex_row()
        .items_center()
        .flex_1()
        .min_w(px(0.0))
        .self_stretch()
        .gap(move || px(look::icon_gap()))
        .role(AccessibilityRole::Menuitem)
        .label(row.name.clone())
        .accessibility_state(AccessibilityState {
            selected: row.chosen,
            ..Default::default()
        })
        .test_id("agent-model-option")
        .child(lead(row.chosen, "agent-model-check"));
    if row.in_favourites {
        pick = pick.child(agent_mark(&row.kind, look::icon_small, colour));
    }
    pick = pick.child(
        text(row.name.clone())
            .text_size(move || px(look::label()))
            .text_color(colour)
            .number_of_lines(1)
            .text_overflow(nsh_core::EllipsizeMode::Tail)
            .flex_shrink(1.0)
            .min_w(px(0.0)),
    );
    if row.gone {
        pick = pick.child(tag("Not offered now"));
    }
    if row.default {
        pick = pick.child(tag("Default"));
    }
    pick = if row.usable {
        let wb = wb.clone();
        let picked = row.clone();
        pick.cursor_pointer()
            .on_press(move || wb.agents.pick_model(&wb, &picked))
    } else {
        pick.disabled(true)
    };
    // The keyboard keeps its row in view.
    let this = element_ref();
    let follow = on_ring.clone();
    effect(move || {
        if follow() {
            this.reveal(
                nsh_core::RevealOptions::default()
                    .vertical(nsh_core::ScrollAlignment::Nearest)
                    .animated(false),
            );
        }
    });
    let mut outer = view()
        .element_ref(&this)
        .flex_row()
        .items_center()
        .min_h(move || px(look::menu_row_h()))
        .pl(px(look::GAP_6))
        .pr(px(look::GAP_2))
        .gap(move || px(look::icon_gap()))
        .rounded(px(look::CONTROL_RADIUS))
        .group()
        .style_when(on_ring.clone(), ringed)
        .child(pick)
        .child(star(wb, &row, on_ring));
    if row.usable {
        outer = outer.hover(move |s| s.bg(p.ink(look::MENU_TINT)));
    }
    // The chosen model's first row is put in view as the list opens.
    if row.chosen && (row.in_favourites || !row.favourite) {
        let place = place.clone();
        outer = outer.on_layout(move |frame: &Bounds<Points>| place.row(frame));
    }
    outer
}

/// A row's star: filled and muted on a favourite; on another model only
/// under the pointer or the keyboard, as an outline. Its room is kept, so
/// names don't move. A model with no ID has none.
fn star(wb: &Workbench, row: &Row, on_ring: impl Fn() -> bool + 'static) -> View {
    let p = palette();
    let room = view()
        .w(px(20.0))
        .h(move || px(look::tab_track()))
        .flex_none();
    let Some(key) = row.favourite_key() else {
        return room;
    };
    let favourite = row.favourite;
    let favourites = wb.agents.favourites;
    let words = if favourite {
        "Remove from favourites"
    } else {
        "Add to favourites"
    };
    room.items_center()
        .justify_center()
        .rounded(px(look::CONTROL_RADIUS))
        .cursor_pointer()
        .role(AccessibilityRole::Button)
        .label(words.to_owned())
        .tooltip(look::tip(words))
        .test_id("agent-toggle-favourite")
        .text_color(p.muted)
        .opacity(if favourite { 1.0 } else { 0.0 })
        .group_hover(|s| s.opacity(1.0))
        .style_when(on_ring, |s| s.opacity(1.0))
        .hover(move |s| s.text_color(p.text).bg(p.ink(look::BUTTON_HOVER)))
        .active(move |s| s.text_color(p.text).bg(p.ink(look::PRESSED_TINT)))
        .child(glyph(
            if favourite { "star.filled" } else { "star" },
            look::icon_small,
        ))
        .on_press(move || {
            favourites.update(|list| {
                toggle_favourite(list, &key);
                settings::set_agent_favourites(list);
            })
        })
}

/// The levels column's contents for one set of levels; made again (and
/// faded across) only when the set changes.
fn level_set(
    wb: &Workbench,
    set: Result<Vec<String>, String>,
    shown: Memo<Now>,
    ring: Memo<Option<usize>>,
) -> View {
    let p = palette();
    let column = view().gap(px(look::GAP_2)).fades_across();
    match set {
        Err(words) => column.child(
            view()
                .px(px(look::GAP_6))
                .py(px(look::GAP_2))
                .test_id("model-picker-own-effort")
                .child(
                    text(words)
                        .text_size(move || px(look::small()))
                        .text_color(p.muted),
                ),
        ),
        Ok(levels) => {
            let count = levels.len();
            levels
                .iter()
                .enumerate()
                .fold(column, |column, (i, level)| {
                    column.child(level_row(wb, i, count, level, shown, ring))
                })
        }
    }
}

/// A level's row: the check, its name, and bars rising to the strongest;
/// the picked level's bars in the text colour, warm when it is the
/// strongest.
fn level_row(
    wb: &Workbench,
    i: usize,
    count: usize,
    level: &str,
    shown: Memo<Now>,
    ring: Memo<Option<usize>>,
) -> View {
    let p = palette();
    let name = composer::effort_name(level);
    let chosen = move || shown.with(|now| now.levels.chosen() == Some(i));
    let lit = move || {
        let picked = shown.with(|now| now.levels.chosen());
        match picked {
            Some(at) if at == i && warm(i, count, at) => p.warn,
            Some(at) if at == i => p.text,
            _ => p.muted,
        }
    };
    let wb = wb.clone();
    view()
        .flex_row()
        .items_center()
        .min_h(move || px(look::menu_row_h()))
        .px(px(look::GAP_6))
        .gap(move || px(look::icon_gap()))
        .rounded(px(look::CONTROL_RADIUS))
        .cursor_pointer()
        .role(AccessibilityRole::Menuitem)
        .label(name.clone())
        .test_id("agent-effort-option")
        .hover(move |s| s.bg(p.ink(look::MENU_TINT)))
        .style_when(move || ring.get() == Some(i), ringed)
        .on_press(move || wb.agents.pick_level(&wb, i))
        .child(
            view()
                .w(move || px(look::icon()))
                .flex_none()
                .items_center()
                .child(when(chosen, move || {
                    icon("check", look::icon, p.text).test_id("agent-effort-check")
                })),
        )
        .child(
            text(name)
                .text_size(move || px(look::label()))
                .text_color(p.text)
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .flex_1()
                .min_w(px(0.0)),
        )
        .child(bars(move || i, count, lit))
}

/// Rising bars, those up to `level` lit in `lit`'s colour and the rest
/// faint (the model pill's, and each level's); both follow as they change.
pub(in crate::agents) fn bars(
    level: impl Fn() -> usize + Clone + 'static,
    levels: usize,
    lit: impl Fn() -> AdaptiveColor + Clone + 'static,
) -> View {
    let p = palette();
    bar_heights(levels).into_iter().enumerate().fold(
        view()
            .flex_row()
            .items_end()
            .gap(px(look::GAP_2))
            .h(px(11.0))
            .flex_none()
            .test_id("agent-effort-ticks"),
        |bars, (i, height)| {
            let (lit, level) = (lit.clone(), level.clone());
            bars.child(
                view()
                    .w(px(3.0))
                    .h(px(height))
                    .rounded(px(1.0))
                    .bg(move || if i <= level() { lit() } else { p.faint }),
            )
        },
    )
}

/// The agent's accounts as the popup shows them, and its name.
fn accounts_now(wb: &Workbench) -> (String, Vec<AccountRow>) {
    let a = &wb.agents;
    let current = a.current();
    let kind = a.provider();
    let options = a.options(current.as_ref());
    let for_new_chats = settings::agent_account(&wb.host, &kind).unwrap_or_else(|| kind.clone());
    // A conversation is on the account it started with (its agent's own
    // login when it names none); a new one on the account picked, else
    // the one for new chats.
    let used = match (&options.account, &current) {
        (Some(account), _) => account.clone(),
        (None, Some(_)) => kind.clone(),
        (None, None) => for_new_chats.clone(),
    };
    let name = kind_of(&kind).map_or_else(|| kind.clone(), |k| k.name.to_owned());
    let rows = a
        .accounts
        .with(|all| account_rows(all, &kind, &used, &for_new_chats));
    (name, rows)
}

/// The account row at the foot: "Codex account", the account's name and
/// ›, opening the accounts in place.
fn account_foot(wb: &Workbench) -> Option<View> {
    let (name, rows) = accounts_now(wb);
    let (words, account) = account_line(&name, &rows)?;
    let p = palette();
    let picker = wb.agents.picker;
    Some(
        view().gap(px(look::GAP_6)).child(separator()).child(
            view()
                .flex_row()
                .items_center()
                .min_h(move || px(look::menu_row_h()))
                .px(px(look::GAP_6))
                .gap(move || px(look::icon_gap()))
                .rounded(px(look::CONTROL_RADIUS))
                .cursor_pointer()
                .role(AccessibilityRole::Button)
                .label(format!("{words}: {account}"))
                .test_id("agent-account")
                .hover(move |s| s.bg(p.ink(look::MENU_TINT)))
                .on_press(move || picker.update(|s| s.accounts = true))
                .child(lead(false, ""))
                .child(
                    text(words)
                        .text_size(move || px(look::label()))
                        .text_color(p.muted)
                        .number_of_lines(1)
                        .text_overflow(nsh_core::EllipsizeMode::Tail)
                        .flex_1()
                        .min_w(px(0.0)),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(look::GAP_4))
                        .flex_none()
                        .child(
                            text(account)
                                .text_size(move || px(look::label()))
                                .text_color(p.text)
                                .number_of_lines(1),
                        )
                        .child(icon("chevron.right", look::icon_small, p.muted)),
                ),
        ),
    )
}

/// The line between the columns and the account row, edge to edge less the
/// rows' room.
fn separator() -> View {
    view()
        .h(px(1.0))
        .mx(px(look::GAP_6))
        .flex_none()
        .bg(palette().line)
}

/// The agent's accounts, in place of the models: back, each account (the
/// one used checked, the one for new chats named so, one signed out faint),
/// what switching does inside a conversation, and Manage Accounts….
fn accounts_view(wb: &Workbench) -> View {
    let wb = wb.clone();
    view()
        .size_full()
        .gap(px(look::GAP_2))
        .test_id("model-picker-accounts")
        .child(dynamic(move || {
            let (name, rows) = accounts_now(&wb);
            let in_conversation = wb.agents.current().is_some();
            let p = palette();
            let picker = wb.agents.picker;
            let mut list = view()
                .gap(px(look::GAP_2))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .min_h(move || px(look::menu_row_h()))
                        .px(px(look::GAP_6))
                        .gap(move || px(look::icon_gap()))
                        .rounded(px(look::CONTROL_RADIUS))
                        .cursor_pointer()
                        .role(AccessibilityRole::Button)
                        .label(format!("{name} accounts"))
                        .test_id("agent-accounts-back")
                        .hover(move |s| s.bg(p.ink(look::MENU_TINT)))
                        .on_press(move || picker.update(|s| s.accounts = false))
                        .child(
                            // Back: the › mirrored (the icons have no ‹).
                            view()
                                .w(move || px(look::icon()))
                                .flex_none()
                                .items_center()
                                .child(view().scale_x(-1.0).child(icon(
                                    "chevron.right",
                                    look::icon_small,
                                    p.muted,
                                ))),
                        )
                        .child(
                            text(format!("{name} accounts"))
                                .text_size(move || px(look::label()))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text)
                                .number_of_lines(1),
                        ),
                )
                .child(look::menu_separator());
            for row in rows {
                list = list.child(account_option(&wb, row, in_conversation));
            }
            if in_conversation {
                list = list.child(note(
                    "Switching keeps this conversation: it resumes on the other account.",
                ));
            }
            let manage = wb.agents.menu;
            // Agents on this window's device.
            let host = wb.host.clone();
            Some(
                list.child(look::menu_separator()).child(
                    view()
                        .flex_row()
                        .items_center()
                        .min_h(move || px(look::menu_row_h()))
                        .px(px(look::GAP_6))
                        .gap(move || px(look::icon_gap()))
                        .rounded(px(look::CONTROL_RADIUS))
                        .cursor_pointer()
                        .role(AccessibilityRole::Menuitem)
                        .label("Manage Accounts…")
                        .test_id("agent-manage-accounts")
                        .hover(move |s| s.bg(p.ink(look::MENU_TINT)))
                        .on_press(move || {
                            manage.set(None);
                            welcome::show_page_on(welcome::Page::Accounts, &host);
                        })
                        .child(lead(false, ""))
                        .child(
                            text("Manage Accounts…")
                                .text_size(move || px(look::label()))
                                .text_color(p.text),
                        ),
                ),
            )
        }))
}

/// An account's row: picking one switches the conversation (it resumes on
/// that account) or sets the new conversation's; one signed out is faint
/// and says where to sign in.
fn account_option(wb: &Workbench, row: AccountRow, in_conversation: bool) -> View {
    let p = palette();
    let colour = if row.usable { p.text } else { p.faint };
    let mut option = view()
        .flex_row()
        .items_center()
        .min_h(move || px(look::menu_row_h()))
        .px(px(look::GAP_6))
        .gap(move || px(look::icon_gap()))
        .rounded(px(look::CONTROL_RADIUS))
        .role(AccessibilityRole::Menuitem)
        .label(row.account.name.clone())
        .accessibility_state(AccessibilityState {
            selected: row.chosen,
            ..Default::default()
        })
        .test_id("agent-account-option")
        .child(lead(row.chosen, "agent-account-check"))
        .child(
            text(row.account.name.clone())
                .text_size(move || px(look::label()))
                .text_color(colour)
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .flex_1()
                .min_w(px(0.0)),
        );
    if !row.usable {
        return option.disabled(true).child(tag("Sign in on Agents"));
    }
    if row.for_new_chats {
        option = option.child(tag("Default for new chats"));
    }
    let wb = wb.clone();
    option
        .cursor_pointer()
        .hover(move |s| s.bg(p.ink(look::MENU_TINT)))
        .on_press(move || {
            let a = &wb.agents;
            if !row.chosen {
                if in_conversation {
                    a.switch_account(&wb, row.account.clone());
                } else {
                    a.new_options
                        .update(|options| options.account = Some(row.account.id.clone()));
                }
            }
            a.menu.set(None);
        })
}

impl Agents {
    /// Opens the model popup: every agent's models asked for (each lists
    /// its own once), the accounts shut, and the keys sent to it from the
    /// message box, which keeps the caret. From "/model" the keyboard starts
    /// on the chosen model.
    pub(in crate::agents) fn open_models(&self, wb: &Workbench, from_keys: bool) {
        for kind in KINDS.iter().map(|k| k.kind).filter(|k| !turned_off(k)) {
            self.load_models(wb, kind);
        }
        self.picker.set(super::State {
            accounts: false,
            keys: from_keys.then(Keys::on_chosen),
        });
        if self.menu.get_untracked() != Some(Menu::Models) {
            self.menu.set(Some(Menu::Models));
        }
        if let Some(api) = self
            .composer
            .api::<nsh_base::rich_editor::view::RichEditorApi>()
        {
            api.focus();
        }
    }

    /// Picks a model row: the popup stays open, now with its levels, and
    /// the keyboard (when it shows) goes to it. The model already chosen
    /// changes nothing.
    pub(in crate::agents) fn pick_model(&self, wb: &Workbench, row: &Row) {
        if !row.usable {
            return;
        }
        self.picker.update(|s| {
            if s.keys.is_some() {
                s.keys = Some(Keys {
                    model: Some(row.at()),
                    ..Keys::default()
                });
            }
        });
        if !row.chosen {
            self.choose_model(wb, row.kind.clone(), row.choice());
        }
    }

    /// Picks the chosen model's level `index` and closes the popup. An
    /// Antigravity family's level is its sibling model.
    pub(in crate::agents) fn pick_level(&self, wb: &Workbench, index: usize) {
        let now = now(self);
        let level = match &now.levels {
            Levels::List { levels, .. } => levels.get(index).cloned(),
            Levels::Own(_) => None,
        };
        if let Some(level) = level
            && super::level_pick_counts(now.picked.as_deref(), &level)
            && !turned_off(&now.kind)
        {
            let variant = now.models.effort_model(now.model.as_deref(), &level);
            let model = variant.as_ref().and_then(|m| m.id.clone());
            let effort = variant.is_none().then(|| level.clone());
            let mut command = serde_json::json!({ "effort": effort });
            if model.is_some() {
                command["model"] = serde_json::json!(model);
            }
            self.set_choice(
                wb,
                self.current(),
                |options| {
                    if model.is_some() {
                        options.model = model.clone();
                    }
                    options.effort = effort.clone();
                },
                command,
            );
        }
        self.menu.set(None);
    }

    /// A key pressed while the popup is open (`super::press`).
    pub(in crate::agents) fn picker_key(&self, wb: &Workbench, key: super::Key) {
        if self.picker.with_untracked(|s| s.accounts) {
            if key == super::Key::Escape {
                self.menu.set(None);
            }
            return;
        }
        let now = now(self);
        let keys = self.picker.with_untracked(|s| s.keys.clone());
        let (keys, act) = super::press(keys.as_ref(), key, &now.lines, &now.levels);
        self.picker.update(|s| s.keys = keys);
        match act {
            super::Act::Model(row) => self.pick_model(wb, &row),
            super::Act::Level(index) => self.pick_level(wb, index),
            super::Act::Close => self.menu.set(None),
            super::Act::Nothing => {}
        }
    }
}
