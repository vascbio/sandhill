use nsh_base::rich_editor::view::{
    RichEditor, RichEditorApi, RichEditorChange, RichEditorPastedFiles, RichEditorSelection,
    RichEditorShortcuts, rich_editor,
};
use nsh_base::{
    TextViewCodeAction, TextViewCodeActionEvent, TextViewElement, TextViewLinks,
    text_view::{Block, CodeBlock, Document, MarkdownOptions},
};
use nsh_core::{
    element::desktop::{MenuItem, popup_menu_at},
    prelude::*,
};
use sandhill_proto::{Call, GUIDE_REF, GuidedOutcome, GuidedStatus, SessionStatus, TerminalInfo};
use serde_json::{Value, json};

use super::{
    Agents, Conversation, GuideChip, Menu,
    chat::{self, Ask, Item},
    composer, kind_of, turned_off,
};
use crate::look::Off as _;
use crate::look::motion::Moves as _;
use crate::{
    icons::{agent as agent_mark, icon},
    look::{self, palette},
    welcome::{
        self,
        widgets::{self, Kind, Size},
    },
    workbench::Workbench,
};

pub fn pane(wb: &Workbench) -> AnyElement {
    let agents = wb.agents.clone();
    let body = wb.clone();
    let box_wb = wb.clone();
    let trust_wb = wb.clone();
    view()
        .flex_1()
        .min_h(px(0.0))
        .test_id("agents-pane")
        .child(header(wb))
        .child(crate::window::restricted_or(
            wb,
            "start a conversation",
            AI_TAB,
            move || {
                let wb = body.clone();
                let composer = box_wb.clone();
                let guide = body.clone();
                let agents = agents.clone();
                let trust_wb = trust_wb.clone();
                view()
                    .flex_1()
                    .min_h(px(0.0))
                    .relative()
                    .child(dynamic(move || {
                        if wb.project.with(Option::is_none) {
                            return crate::panes::empty_note(
                                "Open a project to start a conversation.",
                                AI_TAB,
                            );
                        }
                        transcript(&wb)
                    }))
                    .child(dynamic(move || {
                        if trust_wb.agents.menu.get() == Some(Menu::History)
                            || trust_wb.agents.command_line.get()
                        {
                            return None;
                        }
                        trust_card(&trust_wb)
                            .map(|card| card.mx(px(look::AI_PAD_X)).mb(px(look::GAP_4)))
                    }))
                    .child(dynamic(move || {
                        if guide.agents.menu.get() == Some(Menu::History)
                            || guide.agents.command_line.get()
                        {
                            return None;
                        }
                        let conversation = guide.agents.current()?;
                        crate::quick::guided::ai_work::card(
                            &guide,
                            None,
                            Some(&conversation.info.id),
                        )
                        .map(|card| card.mx(px(look::AI_PAD_X)).mb(px(look::GAP_4)))
                    }))
                    .child(when(move || composer.project.with(Option::is_some), {
                        let wb = box_wb.clone();
                        move || {
                            let state = wb.agents.clone();
                            let workbench = wb.clone();
                            when(
                                move || {
                                    !state.command_line.get()
                                        && !state.switching_view.get()
                                        && !state.current_read_only()
                                        && state.menu.get() != Some(Menu::History)
                                },
                                move || message_box(&workbench),
                            )
                        }
                    }))
                    .child(dynamic(move || {
                        agents
                            .problem
                            .get()
                            .or_else(|| agents.not_stopped().map(str::to_owned))
                            .map(|problem| {
                                view()
                                    .px(px(look::AI_PAD_X))
                                    .py(px(look::GAP_8))
                                    .test_id("agent-problem")
                                    .child(widgets::small(problem, palette().err))
                            })
                    }))
                    .into_element()
            },
        ))
        .into_element()
}

/// The AI's tab of the right column: its own header stacks over its body.
const AI_TAB: crate::panes::Tab = crate::panes::Tab::Right(crate::layout::RightTab::Ai);

fn header(wb: &Workbench) -> AnyElement {
    let this = wb.agents.clone();
    let workbench = wb.clone();
    dynamic(move || {
        let c = this.current();
        let open = this.menu.get();
        let history_open = open == Some(Menu::History);
        let title = if history_open {
            "History".into()
        } else {
            c.as_ref()
                .map_or_else(|| "New conversation".into(), Conversation::name)
        };
        let terminal = this.command_line.get();
        let busy = this.switching_view.get();
        // The conversation's row under the AI tab, as drawn: its name, then
        // its buttons (Juanjose's design for the window, 2026-11-28).
        // 20 points in from the pane's sides, as the conversation under it
        // (Juanjose, 2026-12-15, Q1385): the name's left edge, and the last
        // button's icon (its button is wider than the icon) on the right.
        let mut strip = crate::window::pane_head_row()
            .pl(px(look::AI_PAD_X))
            .pr(move || px(look::AI_PAD_X - (look::tab_track() - look::icon()) / 2.0))
            .bg(look::bar_bg(false))
            .child(
                widgets::line(title)
                    .text_size(move || px(look::label()))
                    .text_color(palette().text)
                    .test_id("agent-title")
                    .flex_1(),
            )
            .child(
                c.as_ref()
                    .is_some_and(Conversation::active)
                    .then(|| look::motion::spinner(look::icon_small)),
            )
            .child(icon_button("add", "New conversation", "agent-new", {
                let a = this.clone();
                move || a.select(None)
            }))
            // On while History shows (the one button's on state).
            .child(
                look::icon_button("history", false, move || history_open)
                    .label("Conversations".to_owned())
                    .test_id("agent-history")
                    .tooltip(look::tip("Conversations"))
                    .on_press(toggle(&this, Menu::History)),
            );
        if let Some(c) = &c
            && !c.read_only()
        {
            if c.screen.is_some() {
                let wb = workbench.clone();
                strip = strip.child(
                    icon_button(
                        if terminal { "chat" } else { "terminal" },
                        if terminal {
                            "Show chat"
                        } else {
                            "Show command line"
                        },
                        "agent-terminal-toggle",
                        move || wb.agents.toggle_view(&wb),
                    )
                    .off_when(move || busy),
                );
            }
            strip = strip.child(icon_button(
                "settings",
                "Conversation actions",
                "agent-actions",
                toggle(&this, Menu::Actions),
            ));
        }
        view().relative().flex_none().z_index(2).child(strip).child(
            (open == Some(Menu::Actions)).then(|| {
                // Its own scope: Remove… asking in it doesn't open it again.
                let (workbench, c) = (workbench.clone(), c.clone());
                header_popup(dynamic(move || chat_actions(&workbench, c.clone())).into_element())
            }),
        )
    })
    .into_element()
}

fn header_popup(content: AnyElement) -> View {
    view()
        .absolute()
        .top(move || px(look::pane_head()))
        .left(px(look::GAP_6))
        .right(px(look::GAP_6))
        .z_index(12)
        // The shared floating surface (Juanjose, 2026-11-26).
        .child(
            look::float_surface()
                .p(px(look::GAP_6))
                .gap(px(look::GAP_4))
                .max_h(px(310.0))
                .pops_in()
                .child(scroll().child(content)),
        )
}

fn chat_actions(wb: &Workbench, c: Option<Conversation>) -> AnyElement {
    let Some(c) = c.filter(|c| !c.read_only()) else {
        return view().into_element();
    };
    let a = wb.agents.clone();
    let body = view().gap(px(look::GAP_4));
    if a.confirm_remove.get() {
        let label = format!("Remove {}?", c.name());
        let workbench = wb.clone();
        let info = c.info.clone();
        let confirm = a.confirm_remove;
        look::on_escape(move || confirm.set(false));
        return body
            .child(small(label))
            .child(
                row()
                    .child(button("Cancel", move || confirm.set(false)))
                    .child(
                        widgets::button("Remove", None, Kind::Danger, Size::Row)
                            .on_press(move || change_conversation(&workbench, &info, None, true)),
                    ),
            )
            .into_element();
    }
    if let Some(value) = a.rename.get() {
        let entry = signal(value);
        let rename = a.rename;
        let workbench = wb.clone();
        let info = c.info.clone();
        return body
            .child(widgets::field(entry, "Conversation name"))
            .child(
                row()
                    .child(button("Cancel", move || rename.set(None)))
                    .child(button("Save", move || {
                        change_conversation(&workbench, &info, Some(entry.get_untracked()), false)
                    })),
            )
            .into_element();
    }
    let name = c.name();
    let rename = a.rename;
    body.child(menu_row("Rename…", move || {
        rename.set(Some(name.clone()))
    }))
    .child(menu_row("Remove…", move || a.confirm_remove.set(true)))
    .into_element()
}

fn change_conversation(wb: &Workbench, info: &TerminalInfo, name: Option<String>, remove: bool) {
    let Some(daemon) = wb.daemon() else { return };
    let id = info.id.clone();
    let call = if remove {
        Call::CloseTerminal {
            terminal: id.clone(),
        }
    } else {
        Call::RenameTerminal {
            terminal: id.clone(),
            name,
        }
    };
    let result = daemon.call_in_order::<Value>(call);
    let a = wb.agents.clone();
    let generation = a.generation.get_untracked();
    wb.task(async move {
        let result = result.await;
        if a.generation.get_untracked() != generation {
            return;
        }
        match result {
            Ok(_) if remove => {
                a.conversations
                    .update(|all| all.retain(|c| c.info.id != id));
                a.drafts.update(|drafts| {
                    drafts.remove(&Some(id.clone()));
                });
                if a.selected.get_untracked().as_deref() == Some(id.as_str()) {
                    a.select(None);
                }
            }
            Ok(value) => {
                a.conversations.update(|all| {
                    if let Some(c) = all.iter_mut().find(|c| c.info.id == id) {
                        c.info.name = value["name"].as_str().map(str::to_owned);
                    }
                });
                a.rename.set(None);
                a.menu.set(None);
            }
            Err(err) => a.problem.set(Some(format!("{err:#}"))),
        }
    });
}

/// History (Juanjose, 2026-11-26; idea C): a search field (names and
/// messages), then "Waiting for you", "Today" and "Earlier"; each row the
/// name and when, then the agent's mark, the file it is about (or Console)
/// and one quiet word of state. The open conversation's row is tinted.
fn history_list(wb: &Workbench) -> AnyElement {
    let a = wb.agents.clone();
    let search = a.history_search;
    let field = widgets::field(search, "Search conversations")
        .test_id("agent-history-search")
        .flex_1()
        .min_w(px(0.0))
        .border_color(palette().cap_bg.opacity(0.0))
        .px(px(0.0));
    let search_row = view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .h(move || px(look::control_card()))
        .px(px(look::GAP_8))
        .mb(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .bg(palette().cap_bg)
        .child(icon("search", look::icon, palette().muted))
        .child(field);
    // Made again only when the conversations change, not at each key
    // typed in the search.
    let conversations = a.conversations;
    let summaries = computed(move || {
        conversations.with(|all| {
            all.iter()
                .filter(|c| c.in_history())
                .map(super::Conversation::summary)
                .collect::<Vec<_>>()
        })
    });
    let list = dynamic(move || {
        let now = crate::workbench::now_ms();
        let all = summaries.get();
        let empty = all.is_empty();
        let groups = super::history::groups(&all, &search.get(), now);
        let mut body = view().w_full();
        if empty {
            return body.child(small("No conversations yet."));
        }
        if groups.is_empty() {
            return body.child(small("No conversations match."));
        }
        let selected = a.selected.get();
        for (group, rows) in groups {
            body = body.child(
                text(group.title())
                    .mt(px(look::GAP_8 + look::GAP_2))
                    .mb(px(look::GAP_2))
                    .mx(px(look::GAP_6))
                    .text_size(move || px(look::group_heading()))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette().muted),
            );
            for row in rows {
                body = body.child(history_row(&a, row, selected.as_deref()));
            }
        }
        body
    });
    view().w_full().child(search_row).child(list).into_element()
}

/// One conversation in History: its name and when, then its agent, its
/// file and its state.
fn history_row(a: &Agents, row: super::history::Row, selected: Option<&str>) -> View {
    let p = palette();
    let open = selected == Some(row.id.as_str());
    let waiting = matches!(row.state, super::history::State::Waiting(_));
    let a = a.clone();
    let id = row.id.clone();
    // The open conversation is raised as a selected row is, never the grey
    // of a row under the pointer (look.md, question 7; Juanjose, 2026-12-13,
    // Q1298).
    look::selected_when(view(), move || open)
        .w_full()
        .px(px(look::GAP_8))
        .py(px(look::GAP_6))
        .gap(px(look::GAP_2))
        .rounded(px(look::CONTROL_RADIUS))
        .test_id("agent-history-item")
        .role(AccessibilityRole::Button)
        .accessibility_state(AccessibilityState {
            selected: open,
            ..Default::default()
        })
        .label(row.name.clone())
        .hover(move |s| {
            if open {
                s
            } else {
                s.bg(p.ink(look::ROW_HOVER))
            }
        })
        .on_press(move || a.select(Some(id.clone())))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(
                    text(row.name)
                        .flex_1()
                        .min_w(px(0.0))
                        .number_of_lines(1)
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(move || px(look::body()))
                        .text_color(p.text),
                )
                .child(small(row.when).flex_none().text_color(p.muted)),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(agent_mark(&row.kind, look::icon_small, p.text))
                .child(
                    small(row.about)
                        .min_w(px(0.0))
                        .flex_shrink(1.0)
                        .number_of_lines(1)
                        .text_color(p.muted),
                )
                .child(view().flex_1())
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(look::GAP_4 + 1.0))
                        .flex_none()
                        .test_id("agent-history-state")
                        .child(waiting.then(|| look::dot(p.warn)))
                        .child(
                            small(if kind_of(&row.kind).is_some() {
                                row.state.word()
                            } else {
                                "Read only".into()
                            })
                            .text_color(p.muted),
                        ),
                ),
        )
}

/// Latest, centred over the conversation's bottom edge while the reader
/// has scrolled up from its end: back to the end, following it again
/// (Juanjose, 2026-12-15). A labelled button on the floating surface, so
/// it stands out from the text it lies over in Light and Dark.
fn latest(wb: &Workbench) -> AnyElement {
    let follow = wb.agents.follow;
    let wb = wb.clone();
    when(
        move || !follow.following.get(),
        move || {
            let wb = wb.clone();
            view()
                .absolute()
                .left(px(0.0))
                .right(px(0.0))
                .bottom(px(look::GAP_12))
                .items_center()
                .z_index(2)
                .pointer_events(nsh_core::PointerEvents::BoxNone)
                .child(
                    look::float_on(
                        crate::window::button_with(
                            Some(icon("arrow.down", look::icon, palette().text).into_element()),
                            "Latest",
                            false,
                        ),
                        look::CONTROL_RADIUS,
                    )
                    .test_id("agent-latest")
                    // Latest disappears as soon as following resumes.
                    // Keep the next-frame scroll alive in the window.
                    .on_press(move || wb.in_window(|| follow.follow_end())),
                )
        },
    )
    .into_element()
}

fn transcript(wb: &Workbench) -> AnyElement {
    let state = wb.agents.clone();
    if state.menu.get() == Some(Menu::History) {
        return scroll()
            .flex_1()
            .min_h(px(0.0))
            .child(view().p(px(look::PANE_PAD_X)).child(history_list(wb)))
            .into_element();
    }
    if state.switching_view.get() {
        return crate::panes::empty_note("Switching conversation view…", AI_TAB);
    }
    let selected = state.selected.get();
    let terminal = state.command_line.get();
    if let Some(id) = selected {
        if terminal {
            return state.current().and_then(|c| c.screen).map_or_else(
                || crate::panes::empty_note("No terminal output.", AI_TAB),
                |screen| screen.view("agent-terminal").into_element(),
            );
        }
        let read_only = state.current_read_only();
        let data = state.clone();
        let row_wb = wb.clone();
        // What the agent writes is followed only at the end; the reader's
        // own scrolling up keeps its place (Juanjose, 2026-12-15; `follow`).
        let conversation = state
            .follow
            .attach(scroll())
            .flex_1()
            .min_h(px(0.0))
            .test_id("agent-transcript")
            .child(
                view()
                    .gap(px(look::GAP_8))
                    .px(px(look::AI_PAD_X))
                    .py(px(look::PANE_PAD_X))
                    .test_id("agent-transcript-items")
                    .child(each(
                        move || {
                            data.conversations.with(|all| {
                                all.iter()
                                    .find(|c| c.info.id == id)
                                    .map(|c| {
                                        let mut items = c.chart().items;
                                        if read_only {
                                            items.retain(|item| {
                                                matches!(
                                                    item,
                                                    Item::User { .. } | Item::Reply { .. }
                                                )
                                            });
                                        }
                                        items
                                    })
                                    .unwrap_or_default()
                            })
                        },
                        item_key,
                        move |item, _| {
                            if read_only {
                                return dynamic(move || saved_message(item.get())).into_element();
                            }
                            let wb = row_wb.clone();
                            if matches!(item.get_untracked(), Item::Reply { .. }) {
                                return reply_text(&wb, move || {
                                    item.with(|item| match item {
                                        Item::Reply { text, .. } => text.clone(),
                                        _ => String::new(),
                                    })
                                });
                            }
                            dynamic(move || message(&wb, item.get())).into_element()
                        },
                    )),
            );
        view()
            .flex_1()
            .min_h(px(0.0))
            .relative()
            .child(conversation)
            .child(latest(wb))
            .into_element()
    } else {
        start(wb)
    }
}

fn saved_message(item: Item) -> View {
    let (speaker, text) = match item {
        Item::User { text, .. } => ("You", text),
        Item::Reply { text, .. } => ("Agent", text),
        _ => return view(),
    };
    view().gap(px(look::GAP_4)).child(small(speaker)).child(
        look::document_text()
            .markdown(Some(SharedString::from(text)))
            .options(MarkdownOptions {
                html: false,
                images: false,
                links: false,
                math: false,
                ..Default::default()
            })
            .text_color(palette().text)
            .selectable(true),
    )
}

fn item_key(item: &Item) -> String {
    match item {
        Item::User { key, .. }
        | Item::Reply { key, .. }
        | Item::Step { key, .. }
        | Item::Ask { key, .. }
        | Item::Footer { key, .. }
        | Item::Note { key, .. }
        | Item::Account { key, .. }
        | Item::Error { key, .. }
        | Item::Thinking { key }
        | Item::Work { key, .. }
        | Item::Made { key, .. }
        | Item::Notes { key, .. }
        | Item::TakenOut { key, .. }
        | Item::TakeOut { key, .. } => key.clone(),
    }
}

fn trust_card(wb: &Workbench) -> Option<View> {
    let c = wb.agents.current()?;
    if !c.info.running
        || turned_off(&c.info.kind)
        || !c.screen.as_ref().is_some_and(|s| s.asks_trust())
    {
        return None;
    }
    let no = wb.clone();
    let yes = wb.clone();
    let decline = c.clone();
    Some(
        popup()
            .child(heading("Trust this folder in Claude Code?"))
            .child(small("Claude Code asks once for each account and folder."))
            .child(
                row()
                    .child(button("Cancel", move || {
                        no.agents.answer_trust(&no, &decline, false)
                    }))
                    .child(button("Trust folder", move || {
                        yes.agents.answer_trust(&yes, &c, true)
                    })),
            ),
    )
}

/// The words around a starter's chip and the draft it fills.
#[derive(Clone, PartialEq)]
struct Starter {
    before: &'static str,
    after: &'static str,
    text: String,
    reference: Value,
}

fn starters(file: Option<&str>, table: Option<&Value>) -> Vec<Starter> {
    let mut starters = Vec::new();
    // Never a microscope picture or a preview: a helper is offered no
    // image (question 478).
    if let Some(file) =
        file.filter(|f| !crate::images::files::is_microscope(f) && !crate::media::is_media(f))
    {
        let name = welcome::base_name(file);
        starters.push(Starter {
            before: "Look over",
            after: "for problems",
            text: format!("Look over {name} for problems."),
            reference: composer::Mention::file(file).item,
        });
    }
    if let Some(table) = table {
        starters.push(Starter {
            before: "Summarise",
            after: "",
            text: format!(
                "Summarise {}: its columns, missing values and anything odd.",
                composer::ref_name(table)
            ),
            reference: table.clone(),
        });
    }
    starters
}

fn guide_starters(wb: &Workbench) -> Option<Vec<Starter>> {
    use crate::quick::guided::{ai, finished, open_step, step};
    wb.quick.with(|quick| {
        let q = quick.as_ref().filter(|q| q.ai_ready)?;
        let analysis = q.analysis.as_ref()?;
        let step = step(analysis, open_step(analysis, q.step_open)?)?;
        let reference = ai::guide_ref(analysis, step, &ai::About::Step);
        let label = step.id.label_in(analysis.kind);
        let (before, text) = if finished(step.status) {
            (
                "Explain the results of",
                format!("Explain the results of {label}."),
            )
        } else {
            ("Explain", format!("What does {label} do?"))
        };
        let mut rows = vec![Starter {
            before,
            after: "",
            text,
            reference: reference.clone(),
        }];
        if step.status == GuidedStatus::Warning {
            let multiple = step
                .checks
                .iter()
                .filter(|check| check.outcome != GuidedOutcome::Pass)
                .nth(1)
                .is_some();
            let before = if multiple {
                "Explain the warnings in"
            } else {
                "Explain the warning in"
            };
            rows.push(Starter {
                before,
                after: "",
                text: format!("{before} {label}."),
                reference,
            });
        }
        Some(rows)
    })
}

fn starter_rows(a: &Agents, starters: Vec<Starter>) -> Option<View> {
    if starters.is_empty() {
        return None;
    }
    let p = palette();
    let mut rows = view()
        .gap(px(look::GAP_4))
        .test_id("agent-starters")
        .child(heading("Start with"));
    for starter in starters {
        let a = a.clone();
        let Starter {
            before,
            after,
            text: words,
            reference,
        } = starter;
        let row = row()
            .flex_wrap()
            .min_h(move || px(look::row()))
            .gap(px(look::GAP_4))
            .px(px(look::GAP_12))
            .py(px(look::GAP_4))
            .rounded(px(look::CONTROL_RADIUS))
            .bg(p.ink(4.0))
            .hover(|s| s.bg(palette().ink(look::ROW_HOVER)))
            .test_id("agent-starter")
            .child(text(before).text_color(p.text))
            .child(chip(composer::ref_name(&reference)))
            .child((!after.is_empty()).then(|| text(after).text_color(p.text)))
            .on_press(move || {
                a.update_draft(|draft| {
                    draft.text = words.clone();
                    if composer::ref_kind(&reference) == GUIDE_REF {
                        draft.refs.clear();
                        draft.guide = GuideChip::About(reference.clone());
                    } else {
                        draft.refs = vec![reference.clone()];
                    }
                });
            });
        rows = rows.child(row);
    }
    Some(rows)
}

/// "14:05" today, else "Nov 24".
fn time_label(ms: i64) -> String {
    use chrono::TimeZone as _;
    let Some(at) = chrono::Local.timestamp_millis_opt(ms).single() else {
        return String::new();
    };
    if at.date_naive() == chrono::Local::now().date_naive() {
        at.format("%H:%M").to_string()
    } else {
        at.format("%b %-d").to_string()
    }
}

fn start(wb: &Workbench) -> AnyElement {
    let wb = wb.clone();
    // Whether the project has a Guide, alone, so the Guide's progress
    // doesn't draw this view again.
    let guided = {
        let wb = wb.clone();
        computed(move || wb.quick.with(Option::is_some))
    };
    let guide_rows = {
        let wb = wb.clone();
        computed(move || guide_starters(&wb))
    };
    view()
        .flex_1()
        .min_h(px(0.0))
        .test_id("agent-start")
        .child(dynamic(move || {
            let a = &wb.agents;
            let p = palette();
            let kind = a.kind.get();
            let who = kind_of(&kind).expect("known agent");
            let options = a.options(None);
            let models = a.available_models(&kind, options.model.as_deref());
            let model = selected_model(&models, options.model.as_deref());
            let account = options
                .account
                .or_else(|| crate::settings::agent_account(&wb.host, &kind));
            // The account as a few words: an added one by name, else the
            // agent's own plan.
            let account = a
                .accounts
                .with(|all| {
                    all.iter()
                        .find(|cur| Some(cur.id.as_str()) == account.as_deref() && !cur.default)
                        .map(|cur| format!("{} account", cur.name))
                })
                .unwrap_or_else(|| {
                    who.plan
                        .rsplit(" · ")
                        .next()
                        .unwrap_or(who.plan)
                        .to_string()
                });
            let project = wb.project_path();
            let project_name = project
                .as_deref()
                .map(|p| welcome::base_name(p).to_string())
                .unwrap_or_default();
            let sessions = a.sessions.with(|all| {
                all.iter()
                    .filter(|session| {
                        session.project == project && session.status == SessionStatus::Running
                    })
                    .cloned()
                    .collect::<Vec<_>>()
            });
            let works = if sessions.is_empty() {
                format!("Works on all of {project_name}.")
            } else {
                format!("Works on all of {project_name} and its live sessions.")
            };
            let mut center = view()
                .flex_1()
                .min_h(px(130.0))
                .items_center()
                .justify_center()
                .gap(px(look::GAP_6))
                .child(agent_mark(&kind, look::icon_empty, p.text))
                .child(
                    text(who.name)
                        .text_color(p.text)
                        .text_size(move || px(look::title()))
                        .line_height(look::title_line()),
                )
                .child(small(format!("{} · {account}", model.label)))
                .child(text(works).text_color(p.muted).pt(px(look::GAP_4)));
            if guided.get() && a.needs_sign_in(&wb.host) {
                center = center.child(sign_in_note(&wb.host, !box_offers_agents(a)));
            }
            // The project's live sessions, each with a dot: busy or ready.
            if !sessions.is_empty() {
                let specs = wb.kernels.get();
                let mut chips = row().flex_wrap().justify_center().gap(px(look::GAP_6));
                for session in sessions {
                    let busy = session.pending_runs > 0;
                    chips = chips.child(
                        look::capsule(look::control_row())
                            .px(px(look::GAP_8))
                            .gap(px(look::GAP_4))
                            .bg(p.cap_bg)
                            .child(if busy {
                                look::motion::running_dot(look::BUSY_DOT)
                            } else {
                                look::dot(p.ok)
                            })
                            .child(
                                small(crate::panes::import::session_label(&session, &specs))
                                    .text_color(p.text),
                            ),
                    );
                }
                center = center.child(chips);
            }
            let open = wb.open_file.get().filter(|file| !file.starts_with('/'));
            let tables = a.starter_tables.get();
            let mut suggestions = starters(open.as_deref(), tables.first());
            suggestions.extend(guide_rows.get().into_iter().flatten());
            let start_with = starter_rows(a, suggestions);
            // The project notes, over Continue (`docs/design/rho-ideas-plan.md`).
            let notes = super::notes::block(&wb);
            // The latest active first, as today's app (`start.rs`).
            let mut past = a.conversations.get();
            past.retain(|c| !c.read_only());
            past.sort_by_key(|c| std::cmp::Reverse(last_active(c)));
            let has_rows = start_with.is_some() || notes.is_some() || !past.is_empty();
            let mut rows = view().gap(px(look::GAP_4)).child(start_with).child(notes);
            if !past.is_empty() {
                rows = rows.child(heading("Continue"));
                for c in past.iter().take(3) {
                    let a = a.clone();
                    let id = c.info.id.clone();
                    rows = rows.child(
                        row()
                            .h(move || px(look::row()))
                            .gap(px(look::GAP_4))
                            .px(px(look::GAP_12))
                            .rounded(px(look::CONTROL_RADIUS))
                            .hover(|s| s.bg(palette().ink(look::ROW_HOVER)))
                            .test_id("agent-continue")
                            .child(agent_mark(&c.info.kind, look::icon, p.text))
                            .child(widgets::line(c.name()).flex_1().text_color(p.text))
                            .child(
                                text(time_label(last_active(c)))
                                    .text_size(move || px(look::small()))
                                    .text_color(p.faint),
                            )
                            .on_press(move || a.select(Some(id.clone()))),
                    );
                }
            }
            view()
                .flex_1()
                .gap(px(look::GAP_8))
                .px(px(look::AI_PAD_X))
                .py(px(look::PANE_PAD_X))
                .child(center)
                .child(has_rows.then_some(rows))
                .child(explore_notice(&wb, &kind))
        }))
        .into_element()
}

/// In a guided analysis with no agent signed in, how to sign in, and Open
/// Agents on the window's device (Juanjose, 2026-11-29, question 390: the
/// right column then opens on Plots, and this tab says it; the words
/// approved, question 392). Without its own Open Agents (`own_button`
/// false) while the message box shows one (Juanjose, 2026-11-29).
fn sign_in_note(host: &str, own_button: bool) -> View {
    let host = host.to_string();
    let note = view()
        .items_center()
        .gap(px(look::GAP_6))
        .pt(px(look::GAP_4))
        .test_id("agent-sign-in")
        .child(
            small(
                "Sign in to Claude Code or Codex to start a conversation: Settings, then Agents in Welcome.",
            )
            .text_center(),
        );
    if !own_button {
        return note;
    }
    note.child(button("Open Agents", move || {
        welcome::show_page_on(welcome::Page::Accounts, &host)
    }))
}

/// When a conversation was last active: its latest entry, else its start.
fn last_active(c: &Conversation) -> i64 {
    c.entries
        .values()
        .rev()
        .find_map(|e| e.event["at_ms"].as_i64().filter(|&at| at > 0))
        .unwrap_or(c.info.created_ms.max(c.info.started_ms))
}

/// In Explore a Table and guided analyses, before the first message: who
/// receives what, and Continue Without AI, which hides the right column;
/// the title bar's button or ⌘I shows it again (Juanjose, 2026-12-07,
/// question 847, with question 822; from 2026-11-29 it put Plots in
/// front, question 393; docs/decisions/agents.md). Not while the tab says
/// how to sign in.
fn explore_notice(wb: &Workbench, kind: &str) -> Option<View> {
    wb.with_quick_untracked(|_| ())?;
    if wb.agents.needs_sign_in(&wb.host) {
        return None;
    }
    let provider = match kind {
        "claude" => "Anthropic (Claude Code)",
        "codex" => "OpenAI (Codex)",
        _ => return None,
    };
    let layout = wb.layout;
    // A guided analysis's agent reads its steps too (Juanjose, 2026-12-13,
    // Q1319): its choices and results, with the samples' and groups'
    // names in them, the tables it reads and the figures it opens.
    let guided = wb.with_quick_untracked(|q| q.analysis.is_some()) == Some(true);
    // The agent reads the project notes too, when there are some
    // (Juanjose, 2026-12-17, Q1439).
    let notes = wb.agents.notes.exist();
    let notice = match (guided, notes) {
        (true, false) => format!(
            "Your messages, and what the AI reads of this analysis (its choices, results, tables and figures), are sent to {provider}. Sample and group names are part of it."
        ),
        (true, true) => format!(
            "Your messages, what the AI reads of this analysis (its choices, results, tables and figures), and the project notes are sent to {provider}. Sample and group names are part of it."
        ),
        (false, false) => format!(
            "Your messages, and any part of your tables the AI reads, are sent to {provider}."
        ),
        (false, true) => format!(
            "Your messages, any part of your tables the AI reads, and the project notes are sent to {provider}."
        ),
    };
    Some(
        view()
            .gap(px(look::GAP_4))
            .items_start()
            .child(small(notice).test_id("agent-provider-notice"))
            .child(
                widgets::button("Continue Without AI", None, Kind::Plain, Size::Row)
                    .test_id("explore-without-ai")
                    .on_press(move || {
                        // As the title bar's button and ⌘I hide it.
                        let right = crate::layout::Panel::Right;
                        if untracked(|| layout.visible(right)) {
                            layout.toggle_column(right);
                        }
                    }),
            ),
    )
}

fn message(wb: &Workbench, item: Item) -> AnyElement {
    let a = wb.agents.clone();
    match item {
        Item::User { key, text, place } => {
            // Its turn, for Edit (Juanjose, 2026-12-16, E2 A): `u<turn>`.
            let turn = key.strip_prefix('u').unwrap_or(&key).to_string();
            let fading = super::take_out::fading(&a, &turn);
            let bubble = view()
                .max_w(relative(0.88))
                .p(px(look::GAP_8))
                .rounded(px(look::RADIUS))
                .bg(palette().ink(8.0))
                .opacity(if fading { 0.45 } else { 1.0 })
                .child(sent_text(wb, text));
            let refs = place["refs"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|reference| reference.as_str().or_else(|| reference["name"].as_str()))
                .collect::<Vec<_>>();
            let asked = a.take_out.get().filter(|t| {
                t.turn == turn
                    && t.what == super::take_out::What::Edit
                    && a.selected.get_untracked().as_deref() == Some(t.conversation.as_str())
            });
            // Edit shows under the message only while the pointer is over
            // it (the drawing `c-hover`), and its question in its place.
            let hovered = signal(false);
            let under = match asked {
                Some(asked) => super::take_out::question(wb, asked)
                    .mt(px(look::GAP_4))
                    .into_element(),
                None => {
                    let edit_wb = wb.clone();
                    dynamic(move || {
                        hovered
                            .get()
                            .then(|| super::take_out::edit_button(&edit_wb, turn.clone()))
                            .flatten()
                            .map(|b| b.mt(px(look::GAP_4)))
                    })
                    .into_element()
                }
            };
            view()
                .items_end()
                .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
                .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
                .child(bubble)
                .child((!refs.is_empty()).then(|| small(refs.join(" · ")).mt(px(look::GAP_4))))
                .child(under)
                .into_element()
        }
        Item::Reply { text, .. } => reply_text(wb, move || text.clone()),
        // Steps show inside their turn's work; one on its own reads alike.
        Item::Step { key, step } => {
            let part = chat::WorkPart::Step { key, step };
            let mut lines = view();
            let now = signal(crate::workbench::now_ms());
            for line in chat::story::lines(&[part], crate::workbench::now_ms()) {
                lines = lines.child(story_line(wb, line, now));
            }
            lines.into_element()
        }
        Item::Ask { ask, .. } if ask.answer.is_none() => ask_card(wb, &ask),
        Item::Footer {
            at_ms, text, next, ..
        } => {
            // Under the reply, a quiet row (Juanjose, 2026-11-26; idea A):
            // Copy, Send to Message Box and the time; how long the turn
            // took is on its "Worked for …".
            let time = at_ms
                .and_then(chrono::DateTime::from_timestamp_millis)
                .map(|at| at.with_timezone(&chrono::Local).format("%H:%M").to_string());
            let copy = text.clone();
            let compose = a.clone();
            let mut actions = row()
                .gap(px(look::GAP_2))
                .ml(px(-look::GAP_4))
                .test_id("agent-reply-actions");
            if !text.is_empty() {
                actions = actions
                    .child(icon_button(
                        "edit.copy",
                        "Copy",
                        "agent-reply-copy",
                        move || drop(set_clipboard_text(copy.clone())),
                    ))
                    .child(icon_button(
                        "edit.compose",
                        "Send to Message Box",
                        "agent-reply-compose",
                        move || send_to_box(&compose, &text),
                    ));
            }
            let mut box_ = view()
                .gap(px(look::GAP_4))
                .child(actions.child(time.map(|time| small(time).pl(px(look::GAP_4)))));
            // The latest reply's suggestions, as chips: a click adds its
            // suggestion to the box and sends nothing; picked, it shows so
            // (docs/decisions/agents.md, Juanjose, 2026-11-16 and
            // 2026-12-16, `suggestions`).
            if !next.is_empty() {
                let mut chips = row().flex_wrap().gap(px(look::GAP_4));
                for (i, suggestion) in next.into_iter().enumerate() {
                    chips =
                        chips.child(suggestion_chip(&a, &suggestion, &format!("agent-next-{i}")));
                }
                box_ = box_.child(chips);
            }
            box_.into_element()
        }
        Item::Note { text, .. } => small(text).into_element(),
        // Where turns were taken out (Juanjose, 2026-12-16): what went,
        // and the files put back.
        // The words wrap in the column: an Edit far up names its turns and
        // files in a long line.
        Item::TakenOut { text, .. } => row()
            .gap(px(look::GAP_4))
            .items_start()
            .test_id("agent-taken-out")
            .child(view().mt(px(look::GAP_2)).flex_none().child(icon(
                "edit.undo",
                look::icon,
                palette().muted,
            )))
            .child(view().flex_1().min_w(px(0.0)).child(small(text)))
            .into_element(),
        Item::TakeOut { turn, .. } => super::take_out::row(wb, turn).into_element(),
        Item::Account { name, .. } => small(format!("Continued with {name}")).into_element(),
        Item::Error {
            key,
            text,
            retry,
            turn,
        } => error_note(wb, &key, text, retry, turn),
        Item::Thinking { .. } => small("Thinking…").into_element(),
        Item::Ask { .. } => view().into_element(),
        Item::Work {
            turn,
            parts,
            state,
            start_ms,
            end_ms,
            waiting_ms,
            ..
        } => work(wb, turn, parts, state, start_ms, end_ms, waiting_ms),
        Item::Made { plots, files, .. } => made_card(wb, plots, files),
        Item::Notes { step, section, .. } => super::notes::card(wb, step, section),
    }
}

/// A turn that failed (Juanjose, 2026-12-13, Q1301): what went wrong in a
/// plain sentence, the agent's own words one click away under Details, and
/// Try again, which only puts the turn's message back in the box and never
/// sends it; at a usage limit, "Continue with <account>" as before. The
/// conversation's own errors keep their words.
fn error_note(
    wb: &Workbench,
    key: &str,
    said: String,
    retry: Option<String>,
    turn: bool,
) -> AnyElement {
    let a = wb.agents.clone();
    let p = palette();
    let current = a.current();
    if !turn {
        return view()
            .test_id("agent-error")
            .child(widgets::small(said, p.err).select_text())
            .into_element();
    }
    let agent = current
        .as_ref()
        .and_then(|c| kind_of(&c.info.kind).map(|k| k.name))
        .unwrap_or("The agent");
    let mut actions = row().flex_wrap().gap(px(look::GAP_6));
    if let Some(message) = retry {
        let a = a.clone();
        actions = actions.child(
            button("Try again", move || {
                // Back in the box, the caret in it; nothing is sent.
                a.update_draft(|draft| draft.text = message.clone());
                if let Some(api) = a.composer.api::<RichEditorApi>() {
                    api.focus();
                }
            })
            .test_id("agent-try-again"),
        );
    }
    if let Some(c) = current.filter(|c| chat::latest_usage_limit(&c.chart())) {
        for account in a.accounts.get().into_iter().filter(|account| {
            account.kind == c.info.kind
                && account.signed_in == Some(true)
                && c.info.options.account.as_deref().unwrap_or(&c.info.kind) != account.id
        }) {
            let label = format!("Continue with {}", account.name);
            let wb = wb.clone();
            actions = actions.child(button(&label, move || {
                wb.agents.switch_account(&wb, account.clone())
            }));
        }
    }
    // Details: the agent's own words, as it said them.
    let open_steps = a.open_steps;
    let shown_key = format!("error:{key}");
    let shown = {
        let shown_key = shown_key.clone();
        computed(move || open_steps.with(|o| o.contains(&shown_key)))
    };
    let details = row()
        .gap(px(look::GAP_4))
        .test_id("agent-error-details")
        .role(AccessibilityRole::Button)
        .label("Details".to_owned())
        .child(
            text(move || {
                if shown.get() {
                    "Hide details"
                } else {
                    "Details"
                }
            })
            .text_size(move || px(look::small()))
            .text_color(p.muted),
        )
        .child(dynamic(move || {
            icon(
                if shown.get() {
                    "chevron.down"
                } else {
                    "chevron.right"
                },
                look::icon_small,
                p.muted,
            )
        }))
        .on_press(move || {
            look::motion::smoothly();
            open_steps.update(|o| {
                if !o.remove(&shown_key) {
                    o.insert(shown_key.clone());
                }
            })
        });
    view()
        .gap(px(look::GAP_6))
        .test_id("agent-error")
        .child(widgets::small(chat::plain_error(agent, &said), p.err).test_id("agent-error-plain"))
        .child(actions.child(details))
        .child(when(
            move || shown.get(),
            move || {
                detail_card()
                    .fades_in()
                    .child(widgets::small(said.clone(), p.muted).select_text())
            },
        ))
        .into_element()
}

/// What a finished turn made, in one card (Juanjose, 2026-11-26; idea A):
/// "1 plot · 1 file changed" and Review, the plots as small pictures (a
/// click opens the plot), each changed file with its lines added and
/// removed (a click shows its changes).
fn made_card(
    wb: &Workbench,
    plots: Vec<chat::story::MadePlot>,
    files: Vec<chat::story::MadeFile>,
) -> AnyElement {
    let p = palette();
    let mut said = Vec::new();
    if !plots.is_empty() {
        said.push(format!(
            "{} plot{}",
            plots.len(),
            if plots.len() == 1 { "" } else { "s" }
        ));
    }
    if !files.is_empty() {
        said.push(format!(
            "{} file{} changed",
            files.len(),
            if files.len() == 1 { "" } else { "s" }
        ));
    }
    let agent = wb
        .agents
        .current()
        .and_then(|c| super::kind_of(&c.info.kind).map(|k| k.name.to_string()))
        .unwrap_or_else(|| "the agent".into());
    // Each file from the project, with its changes, for Review: made when
    // it is pressed, with what file history has found by then.
    let files = std::rc::Rc::new(files);
    let mut head = view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_8))
        .pl(px(look::GAP_8 + look::GAP_2))
        .pr(px(look::GAP_8))
        .py(px(look::GAP_6 + 1.0))
        .child(
            text(said.join(" · "))
                .flex_1()
                .min_w(px(0.0))
                .text_size(move || px(look::small()))
                .text_color(p.muted),
        );
    if !files.is_empty() {
        let (w, agent, files) = (wb.clone(), agent.clone(), files.clone());
        head = head.child(
            button("Review", move || {
                let review = super::earlier::review(&w, &files);
                crate::panes::git::diff::open_review(&w, agent.clone(), review, 0)
            })
            .test_id("agent-made-review"),
        );
    }
    let mut card = view()
        .w_full()
        .test_id("agent-made")
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .rounded(px(look::RADIUS))
        .overflow_hidden()
        .child(head);
    if !plots.is_empty() {
        let mut thumbs = view()
            .flex_row()
            .flex_wrap()
            .gap(px(look::GAP_8))
            .px(px(look::GAP_8 + look::GAP_2))
            .pb(px(look::GAP_8));
        for plot in plots {
            let w = wb.clone();
            let run = plot.run.clone();
            // One with no run behind it opens as drawn (Juanjose,
            // 2026-12-07, question 847).
            let drawn = {
                let mut item = crate::plot_window::Item::picture(
                    "",
                    "plot",
                    &plot.mime,
                    serde_json::Value::String(plot.data.clone()),
                    None,
                );
                item.plot.by = Some(agent.clone());
                item
            };
            let height = 71.0;
            thumbs = thumbs.child(
                view()
                    .test_id("agent-made-plot")
                    .w(px(112.0))
                    .h(px(height))
                    .items_center()
                    .justify_center()
                    .rounded(px(look::CONTROL_RADIUS))
                    .overflow_hidden()
                    .bg(look::both(0xFFFFFF, 0xFFFFFF))
                    .border(px(look::HAIRLINE))
                    .border_color(p.line)
                    .on_press(move || {
                        w.layout.reveal_middle();
                        match &run {
                            Some(run) => w.plot_window.open_run(&w, run),
                            None => w.plot_window.open_drawn(
                                &w,
                                drawn.clone(),
                                "no session has it to draw it again",
                            ),
                        }
                    })
                    .child(crate::plot_image::render(
                        crate::workbench::data_url(&plot.mime, &plot.data),
                        plot.display_size,
                        crate::plot_image::intrinsic_size(&plot.mime, &plot.data),
                        Some(height - 2.0),
                    )),
            );
        }
        card = card.child(thumbs);
    }
    for (at, file) in files.iter().enumerate() {
        let name = chat::step_details::base_name(&file.path);
        let (w, agent, all) = (wb.clone(), agent.clone(), files.clone());
        let mut row = view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_6))
            .px(px(look::GAP_8 + look::GAP_2))
            .py(px(look::GAP_6 + 1.0))
            .border_t(px(look::HAIRLINE))
            .border_t_color(p.line)
            .test_id("agent-made-file")
            .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
            .on_press(move || {
                let review = super::earlier::review(&w, &all);
                crate::panes::git::diff::open_review(&w, agent.clone(), review, at)
            })
            .child(crate::icons::picture(
                &crate::icons::file_icon(&name),
                look::icon,
            ))
            .child(
                text(name)
                    .flex_1()
                    .min_w(px(0.0))
                    .number_of_lines(1)
                    .text_size(move || px(look::small()))
                    .text_color(p.text),
            );
        if let Some(counts) = change_counts(wb, &file.changes, look::GAP_6, true) {
            row = row.child(counts);
        }
        card = card.child(row);
    }
    card.into_element()
}

/// "+12 −3": the lines changes added and removed, at once when the steps
/// say, else once file history has answered (nothing shows meanwhile).
/// `zero_removed` shows "−0" too.
fn change_counts(
    wb: &Workbench,
    changes: &[chat::story::Change],
    gap: f32,
    zero_removed: bool,
) -> Option<AnyElement> {
    let row = move |(added, removed): (Option<usize>, Option<usize>)| {
        let p = palette();
        let mut row = view().flex_row().items_center().gap(px(gap));
        if let Some(added) = added {
            row = row.child(
                text(format!("+{added}"))
                    .tabular_nums()
                    .text_size(move || px(look::small()))
                    .text_color(p.ok),
            );
        }
        if let Some(removed) = removed.filter(|n| zero_removed || *n > 0) {
            row = row.child(
                text(format!("−{removed}"))
                    .tabular_nums()
                    .text_size(move || px(look::small()))
                    .text_color(p.err),
            );
        }
        row
    };
    if changes.iter().all(|c| c.earlier.is_none()) {
        let counts = chat::story::total(changes);
        return (counts.0.is_some() || counts.1.is_some_and(|n| zero_removed || n > 0))
            .then(|| row(counts).into_element());
    }
    super::earlier::ask(wb, changes);
    let (wb, changes) = (wb.clone(), changes.to_vec());
    Some(dynamic(move || row(super::earlier::counts(&wb, &changes))).into_element())
}

/// A turn's work as a short story (Juanjose, 2026-11-26;
/// `docs/design/look-refresh-plan.md`, idea A): "Working for 48s" over its
/// steps in plain words, then, once it ends, "Worked for 1m 56s" ("Stopped
/// after …", "Failed after …") folded, a click opening it again. A turn
/// waiting for the user stays open, with the question under its steps.
fn work(
    wb: &Workbench,
    turn: String,
    parts: Vec<chat::WorkPart>,
    state: chat::WorkState,
    start_ms: Option<i64>,
    end_ms: Option<i64>,
    waiting_ms: Option<i64>,
) -> AnyElement {
    use chat::WorkState;
    let p = palette();
    let open_turns = wb.agents.open_turns;
    let open = {
        let turn = turn.clone();
        computed(move || !state.ended() || open_turns.with(|o| o.contains(&turn)))
    };
    // The time, on the one clock while the turn goes on (Q1294).
    let now = signal(crate::workbench::now_ms());
    if !state.ended() {
        effect(move || now.set(look::motion::second().max(now.get_untracked())));
    }
    let label = move || work_label(state, start_ms, end_ms, waiting_ms, now.get());
    // Nothing to open: a turn stopped or failed before its first step.
    let empty = parts.is_empty();
    let header = row()
        .test_id("agent-work")
        .child(
            text(label)
                .tabular_nums()
                .text_size(move || px(look::small()))
                .text_color(if state == WorkState::Failed {
                    p.err
                } else {
                    p.muted
                }),
        )
        .child((!empty).then(|| {
            dynamic(move || {
                icon(
                    if open.get() {
                        "chevron.down"
                    } else {
                        "chevron.right"
                    },
                    look::icon_small,
                    p.muted,
                )
            })
        }));
    let header = if state.ended() && !empty {
        header.on_press(move || {
            // The steps open and close smoothly (motion).
            look::motion::smoothly();
            open_turns.update(|o| {
                if !o.remove(&turn) {
                    o.insert(turn.clone());
                }
            })
        })
    } else {
        header
    };
    let asks: Vec<Ask> = parts
        .iter()
        .filter_map(|part| match part {
            chat::WorkPart::Step { step, .. } => step.ask.clone(),
            _ => None,
        })
        .filter(|ask| ask.answer.is_none())
        .collect();
    let workbench = wb.clone();
    let mut contents = view()
        .w_full()
        .gap(px(look::GAP_4))
        .child(header)
        .child(when(
            move || open.get(),
            move || {
                // Made once; only the header and a running step's time
                // follow the clock, so an opened step keeps its selection
                // and scroll while the agent works.
                let lines = chat::story::lines(&parts, untracked(|| now.get()));
                let joined = lines
                    .iter()
                    .filter(|line| matches!(line, chat::story::Line::Step { .. }))
                    .nth(1)
                    .is_some();
                let mut list = view()
                    .test_id("agent-steps")
                    .relative()
                    .gap(px(look::GAP_4 + 1.0))
                    .pl(px(look::GAP_8))
                    .child(joined.then(|| {
                        view()
                            .test_id("agent-step-rail")
                            .absolute()
                            .left(px(look::GAP_2))
                            .top(px(look::GAP_4))
                            .bottom(px(look::GAP_4))
                            .w(px(look::HAIRLINE))
                            .bg(p.line)
                    }))
                    .fades_in();
                for line in lines {
                    list = list.child(story_line(&workbench, line, now));
                }
                list
            },
        ));
    for ask in asks {
        contents = contents.child(ask_card(wb, &ask));
    }
    contents.into_element()
}

/// The turn's line: "Working for 48s"; "Waiting for you · 7m 05s", how
/// long it has waited (Juanjose, 2026-12-13, Q1299: it read "Working for …"
/// and counted on); then "Worked for 1m 56s", "Stopped after 40s", "Failed
/// after 12s". Durations in the one format (look.md).
fn work_label(
    state: chat::WorkState,
    start_ms: Option<i64>,
    end_ms: Option<i64>,
    waiting_ms: Option<i64>,
    now_ms: i64,
) -> String {
    use chat::WorkState;
    // Whole seconds, as every running time on the one clock (Q1294).
    let since = |from: Option<i64>| {
        from.map(|s| crate::units::duration(look::motion::seconds_counted((now_ms - s).max(0))))
    };
    if state == WorkState::Waiting {
        return match since(waiting_ms.or(start_ms)) {
            Some(waited) => format!("Waiting for you · {waited}"),
            None => "Waiting for you".into(),
        };
    }
    let took = if state.ended() {
        start_ms
            .zip(end_ms)
            .map(|(s, e)| crate::units::duration((e - s).max(0)))
    } else {
        since(start_ms)
    };
    let (words, joined) = match state {
        WorkState::Working | WorkState::Waiting => ("Working", "for"),
        WorkState::Done => ("Worked", "for"),
        WorkState::Stopped => ("Stopped", "after"),
        WorkState::Failed => ("Failed", "after"),
    };
    match took {
        Some(took) => format!("{words} {joined} {took}"),
        None => words.to_string(),
    }
}

/// One line of a turn's story: its mark, its words, the lines it added and
/// removed and how long it ran; a click shows its code and output.
fn story_line(wb: &Workbench, line: chat::story::Line, now: Signal<i64>) -> View {
    use chat::story::{Line, Mark};
    let p = palette();
    let (keys, steps, mark, words, changes, ms) = match line {
        Line::Reply { text, .. } => {
            return view().child(reply_text(wb, move || text.clone()));
        }
        Line::Step {
            keys,
            steps,
            mark,
            text,
            changes,
            ms,
        } => (keys, steps, mark, text, changes, ms),
    };
    let open_steps = wb.agents.open_steps;
    let key = keys.first().cloned().unwrap_or_default();
    let shown = {
        let key = key.clone();
        computed(move || open_steps.with(|o| o.contains(&key)))
    };
    let mark_view = match mark {
        Mark::Done => icon("step.done", look::icon, p.faint).into_element(),
        Mark::Failed => icon("step.failed", look::icon, p.err).into_element(),
        // The running mark (look.md, Q925–Q927; Juanjose, 2026-12-13,
        // Q1298: it had a grey ring of its own), the done mark's size
        // (Juanjose, 2026-12-18).
        Mark::Running => view()
            .size(move || px(look::icon()))
            .items_center()
            .justify_center()
            .child(look::motion::spinner(look::icon))
            .into_element(),
        Mark::Waiting => view()
            .size(px(look::GAP_8))
            .m(px(3.0))
            .rounded_full()
            .bg(p.warn)
            .into_element(),
    };
    let mut words_row = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(look::GAP_4))
        .flex_1()
        .min_w(px(0.0))
        // It wraps, never running past the column (Juanjose, 2026-12-13,
        // Q1298: a long command's line ran off the right edge).
        .child(
            text(words)
                .min_w(px(0.0))
                .flex_shrink(1.0)
                .test_id("agent-step-words")
                .text_size(move || px(look::small()))
                .text_color(p.text),
        );
    if let Some(counts) = change_counts(wb, &changes, look::GAP_4, false) {
        words_row = words_row.child(counts);
    }
    // A change suggested to a step waits as a card in the Guide: Show in
    // Guide opens that step (`docs/design/ai-guide-plan.md`).
    if mark == Mark::Done
        && let Some(step) = steps
            .first()
            .filter(|s| s.tool.ends_with("guide_suggest"))
            .and_then(|s| {
                serde_json::from_value::<sandhill_proto::GuidedStepId>(s.input["step"].clone()).ok()
            })
    {
        let guide = wb.clone();
        words_row = words_row.child(
            widgets::button("Show in Guide", None, Kind::Plain, Size::Row)
                .test_id("agent-show-in-guide")
                .on_press(move || {
                    guide.select_guide();
                    guide.guided_open(step);
                }),
        );
    }
    // A running step's time goes on with the clock.
    let running_since = (mark == Mark::Running)
        .then(|| {
            steps
                .first()
                .filter(|s| chat::story::runs_code(s))
                .and_then(|s| s.at_ms)
        })
        .flatten();
    if let Some(since) = running_since {
        words_row = words_row.child(
            text(move || {
                let took = now.get() - since;
                if took >= chat::story::SHOWN_FROM_MS {
                    crate::units::duration(look::motion::seconds_counted(took))
                } else {
                    String::new()
                }
            })
            .tabular_nums()
            .text_size(move || px(look::small()))
            .text_color(p.muted),
        );
    } else if let Some(ms) = ms {
        words_row = words_row.child(
            text(crate::units::duration(ms))
                .tabular_nums()
                .text_size(move || px(look::small()))
                .text_color(p.muted),
        );
    }
    let workbench = wb.clone();
    view()
        .w_full()
        .gap(px(look::GAP_4))
        .child(
            view()
                .flex_row()
                .items_start()
                .gap(px(look::GAP_8))
                .test_id("agent-step")
                .on_press(move || {
                    look::motion::smoothly();
                    open_steps.update(|o| {
                        if !o.remove(&key) {
                            o.insert(key.clone());
                        }
                    })
                })
                .child(view().mt(px(look::GAP_2)).flex_none().child(mark_view))
                .child(words_row),
        )
        .child(when(
            move || shown.get(),
            move || {
                let mut details = view().gap(px(look::GAP_4)).fades_in();
                for step in &steps {
                    details = details.child(step_detail(&workbench, step));
                }
                details
            },
        ))
}

/// A step's code, diff and output, as a click on its line shows them.
fn step_detail(wb: &Workbench, step: &chat::Step) -> View {
    let mut info =
        chat::step_details::step_view(&step.tool, &step.input, step.output.as_ref(), None);
    // A change to a file shows the same count and hunks as its line and
    // the turn's card.
    let changes: Vec<chat::story::Change> = chat::story::changes(step)
        .into_iter()
        .map(|(_, change)| change)
        .collect();
    if !changes.is_empty() {
        super::earlier::ask(wb, &changes);
        let changes = super::earlier::known_now(wb, &changes);
        info.detail = match chat::story::total(&changes) {
            (Some(added), Some(removed)) if removed > 0 => Some(format!("+{added} −{removed}")),
            (Some(added), _) => Some(format!("+{added}")),
            _ => None,
        };
        let diff = chat::story::joined(&changes);
        if !diff.is_empty() {
            info.diff = Some(diff.lines().map(str::to_string).collect());
        }
    }
    let mut detail = detail_card().test_id("agent-step-detail");
    if let Some(text) = &info.detail {
        detail = detail.child(small(text.clone()).select_text());
    }
    if let Some(file) = &info.file {
        detail = detail.child(
            // Code beside reading text: a point under it, as in replies.
            text(file.clone())
                .font_family(look::mono_family)
                .text_size(move || px(look::reading() - 1.0))
                .select_text(),
        );
    }
    if let Some(diff) = &info.diff {
        detail = detail.child(step_code(Some("diff".into()), diff.join("\n")));
    } else if let Some(code) = &info.code {
        detail = detail.child(with_reply_actions(
            wb,
            step_code(info.language.clone(), code.clone()),
        ));
    }
    if let Some(output) = info.output.as_ref().filter(|s| !s.trim().is_empty()) {
        detail = detail.child(step_code(None, output.clone()));
    }
    if let Some(error) = &step.error {
        detail = detail.child(widgets::small(error.clone(), palette().err).select_text());
    }
    detail
}

/// The user's own message as sent: its Markdown, each line break kept,
/// so lines typed apart or suggestions picked together show on lines of
/// their own (Juanjose, 2026-12-16), where Markdown would flow them into
/// one.
fn sent_text(wb: &Workbench, body: String) -> AnyElement {
    let markdown = SharedString::from(body.clone());
    selectable_message(wb, move || body.clone())
        .child(
            look::document_text()
                .test_id("agent-sent-message")
                .markdown(Some(markdown))
                .options(MarkdownOptions {
                    html: false,
                    images: false,
                    links: false,
                    math: false,
                    preserve_line_breaks: true,
                    ..Default::default()
                })
                .text_color(palette().text),
        )
        .into_element()
}

fn step_code(language: Option<String>, code: String) -> TextViewElement {
    look::document_text()
        .document(Some(Document::new(vec![Block::CodeBlock(CodeBlock::new(
            language, code,
        ))])))
        .text_color(palette().text)
        .selectable(true)
}

/// A reply's suggestion, picked: it is added to the box on a line of its
/// own after what is there, or taken back out while it is there unchanged
/// (`suggestions`); nothing is sent.
pub(super) fn pick_next(a: &Agents, suggestion: &str) {
    a.update_draft(|draft| draft.text = super::suggestions::toggle(&draft.text, suggestion));
}

/// A message put back in the box (Edit and Resend, Edit): the box holds
/// it, the caret at its end, and takes the keyboard.
pub(super) fn fill_box(a: &Agents, text: &str) {
    if let Some(api) = a.composer.api::<RichEditorApi>()
        && api.set_doc_json(document(text)).is_ok()
    {
        let position = editor_position(text);
        api.set_selection(position, position);
        api.focus();
    }
}

/// Send to Message Box inserts the text at the caret and focuses the box.
pub(super) fn send_to_box(a: &Agents, text: &str) {
    if let Some(api) = a.composer.api::<RichEditorApi>() {
        let doc = api.doc_json();
        let sel = api.selection();
        let mut value = plain(&doc);
        let from = caret(&doc, sel.from);
        let to = caret(&doc, sel.to);
        let before = &value[..from];
        let separator = if before.trim_end_matches(' ').is_empty() || before.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        let insertion = format!("{separator}{text}");
        value.replace_range(from..to, &insertion);
        if api.set_doc_json(document(&value)).is_ok() {
            let position = editor_position(&value[..from + insertion.len()]);
            api.set_selection(position, position);
            api.focus();
        }
        return;
    }
    a.update_draft(|draft| {
        if draft.text.trim().is_empty() {
            draft.text = text.to_owned();
        } else {
            draft.text = format!("{}\n{text}", draft.text.trim_end());
        }
    });
}

fn selectable_message(wb: &Workbench, text: impl Fn() -> String + 'static) -> View {
    let a = wb.agents.clone();
    let selected = signal(String::new());
    // Put selection and the menu on the same view. Individually selectable
    // TextView blocks open the system menu before a parent hears the click.
    view()
        .selectable(true)
        .on_text_selection_change(move |event: &TextSelectionEvent| {
            selected.set(event.text.clone())
        })
        .on_context_menu(move |event: &ContextMenuEvent| {
            let selection = selected.get_untracked();
            let whole = selection.is_empty();
            let value = if whole { text() } else { selection };
            let copy = MenuItem::new(if whole { "Copy Message" } else { "Copy" });
            let copy = if whole { copy } else { copy.shortcut("mod+c") };
            let composer = a.clone();
            let fill = value.clone();
            drop(popup_menu_at(
                vec![
                    copy.on_select(move || drop(set_clipboard_text(value.clone()))),
                    MenuItem::new("Send to Message Box")
                        .on_select(move || send_to_box(&composer, &fill)),
                ],
                event.page_position,
            ));
        })
}

fn reply_text(wb: &Workbench, body: impl Fn() -> String + Clone + 'static) -> AnyElement {
    let state = wb.agents.clone();
    selectable_message(wb, body.clone())
        .child(with_reply_actions(
            wb,
            look::document_text()
                .test_id("agent-reply")
                .markdown(move || Some(SharedString::from(body())))
                .options(move || MarkdownOptions {
                    streaming: state.current().is_some_and(|c| c.active()),
                    ..Default::default()
                })
                .text_color(palette().text)
                .links(TextViewLinks::Report)
                .on_link_press({
                    let wb = wb.clone();
                    move |event: &nsh_base::TextViewLinkPressEvent| {
                        open_reply_link(&wb, event.url.as_ref())
                    }
                }),
        ))
        .into_element()
}

fn with_reply_actions(wb: &Workbench, body: TextViewElement) -> TextViewElement {
    let workbench = wb.clone();
    let table_wb = wb.clone();
    body.code_block_actions(vec![
        TextViewCodeAction::new("copy"),
        TextViewCodeAction::new("actions").with_label("Code actions"),
    ])
    .render_code_block_action(|_| icon("more", look::icon, palette().muted))
    .on_code_block_action(move |event: &TextViewCodeActionEvent| {
        if event.id.as_ref() == "actions" {
            super::edits::code_menu(
                &workbench,
                event.code.code.clone(),
                event.code.language.as_deref(),
            );
        }
    })
    .render_table_actions(move |table| super::edits::table_actions(&table_wb, table))
}

fn open_reply_link(wb: &Workbench, path: &str) {
    if path.starts_with("https://") || path.starts_with("http://") {
        drop(open_url(path.to_owned()));
    } else {
        let Some(project) = wb.project_path() else {
            return;
        };
        if let Some(path) = project_file(&project, path) {
            wb.open_file(path.to_owned());
        }
    }
}

/// The file inside `project` that a reply's link names, as a path from the
/// project's folder, or nothing for a link that leaves it, however its path
/// is spelled (`..`, `~`, another folder).
fn project_file<'a>(project: &str, path: &'a str) -> Option<&'a str> {
    let root = format!("{}/", project.trim_end_matches('/'));
    let path = path
        .strip_prefix(&root)
        .unwrap_or(path)
        .split('#')
        .next()
        .unwrap_or_default();
    (!path.is_empty() && !path.starts_with(['/', '~']) && !path.split('/').any(|part| part == ".."))
        .then_some(path)
}

fn ask_card(wb: &Workbench, ask: &Ask) -> AnyElement {
    let Some(c) = wb.agents.current() else {
        return view().into_element();
    };
    let agent = super::kind_of(&c.info.kind).map_or(c.info.kind.as_str(), |k| k.name);
    let caption = chat::ask_view(ask, None, agent);
    let can_answer = c.info.running && !turned_off(&c.info.kind) && wb.trusted();
    let plan = caption.plan.is_some();
    let mut contents = popup().test_id("agent-ask").child(heading(&caption.title));
    if let Some(detail) = caption.detail {
        contents = contents.child(small(detail).select_text());
    }
    // What it would run, in code type.
    if caption.plan.is_none()
        && caption.questions.is_empty()
        && let Some(code) = caption.view.code.clone().filter(|c| !c.trim().is_empty())
    {
        contents = contents.child(step_code(caption.view.language.clone(), code));
    }
    if let Some(plan) = caption.plan {
        contents = contents.child(reply_text(wb, move || plan.clone()));
    }
    let send = {
        let wb = wb.clone();
        let terminal = c.info.id;
        let id = ask.id.clone();
        move |answer| {
            wb.agents.call(
                &wb,
                Call::AnswerTerminal {
                    terminal: terminal.clone(),
                    id: id.clone(),
                    answer,
                },
            );
        }
    };
    // Ordinary buttons, one size, with room between them and what it would
    // run (Juanjose, 2026-12-13, Q1300).
    let mut controls = row().flex_wrap().gap(px(look::GAP_6));
    let mut answers = Vec::new();
    let state = wb.agents.clone();
    for question in caption.questions {
        let key = pick_key(&ask.id, &question.question);
        let picks = state.ask_picks;
        let picked = {
            let key = key.clone();
            move || picks.with(|all| all.get(&key).cloned().unwrap_or_default())
        };
        // "Other…" words, kept with the picks.
        let other = signal(
            state
                .ask_other
                .with_untracked(|all| all.get(&key).cloned().unwrap_or_default()),
        );
        {
            let (key, kept) = (key.clone(), state.ask_other);
            effect(move || {
                let words = other.get();
                kept.update(|all| {
                    all.insert(key.clone(), words);
                });
            });
        }
        let multi = question.multi_select;
        // Its short name over the question, then what to do.
        let mut choices = view().gap(px(look::GAP_4));
        if let Some(header) = question.header {
            choices = choices.child(small(header));
        }
        choices = choices.child(heading(&question.question));
        if multi {
            choices = choices.child(small("Pick any that apply"));
        }
        for (name, detail) in question.options {
            choices = choices.child(option_row(&state, &key, name, detail, multi, can_answer));
        }
        contents = contents
            .child(choices.child(widgets::field(other, "Other…").test_id("agent-other-answer")));
        answers.push((question.question, picked, other));
    }
    if !answers.is_empty() {
        let submit = send.clone();
        let answer = dynamic(move || {
            let responses = answers
                .iter()
                .map(|(question, picked, other)| {
                    let mut parts = picked();
                    let custom = other.get();
                    let custom = custom.trim();
                    if !custom.is_empty() {
                        parts.push(custom.to_owned());
                    }
                    (question.clone(), parts.join(", "))
                })
                .collect::<std::collections::BTreeMap<_, _>>();
            let ready = responses.values().all(|text| !text.is_empty());
            let submit = submit.clone();
            // Skip's size (it was the larger card size).
            let action = widgets::button("Answer", None, Kind::Primary, Size::Row)
                .test_id("agent-answer-question")
                .on_press(move || submit(json!({"behavior":"allow", "answers":responses})));
            widgets::enabled(action, can_answer && ready)
        });
        let skip = button("Skip", move || {
            send(json!({
                "behavior":"deny",
                "message":"The user skipped your questions in Sandhill. Ask them in the chat instead."
            }));
        });
        return contents
            .child(
                controls
                    .child(answer)
                    .child(widgets::enabled(skip, can_answer)),
            )
            .into_element();
    }
    let mut choices = vec![(
        if plan {
            "Yes, carry it out"
        } else {
            "Allow once"
        },
        json!({"behavior":"allow","scope":"once"}),
    )];
    let can_remember = |scope| {
        ask.scopes
            .as_ref()
            .is_none_or(|scopes| scopes.iter().any(|s| s == scope))
    };
    if (plan && !ask.remember.is_empty()) || (!plan && can_remember("chat")) {
        choices.push((
            if plan {
                "Yes, and allow edits"
            } else {
                "For this chat"
            },
            json!({"behavior":"allow","scope":"chat"}),
        ));
    }
    if !plan && can_remember("project") {
        choices.push((
            "For this project",
            json!({"behavior":"allow","scope":"project"}),
        ));
    }
    choices.push(if plan {
        ("Keep planning", json!({"behavior":"deny","message":"The user wants to keep planning. Ask them what to change in the plan."}))
    } else {
        ("Deny", json!({"behavior":"deny"}))
    });
    for (label, answer) in choices {
        let send = send.clone();
        controls = controls.child(widgets::enabled(
            button(label, move || send(answer.clone())),
            can_answer,
        ));
    }
    contents.child(controls).into_element()
}

/// Where a question's picks are kept: its request and its words.
pub(super) fn pick_key(ask: &str, question: &str) -> String {
    format!("{ask}\u{1f}{question}")
}

/// Picks `name` for the question at `key`, or takes it back; one only
/// unless `multi`.
pub(super) fn toggle_pick(a: &Agents, key: &str, name: &str, multi: bool) {
    a.ask_picks.update(|all| {
        let options = all.entry(key.to_owned()).or_default();
        if let Some(i) = options.iter().position(|old| old == name) {
            options.remove(i);
        } else {
            if !multi {
                options.clear();
            }
            options.push(name.to_owned());
        }
    });
}

/// One of a question's options: a row holding its name and description,
/// the picked one tinted with its check at the right, as a picked menu
/// item is (look.md; Juanjose, 2026-12-13, Q1298: it was a button with its
/// description under it, and a pick was a faint grey).
fn option_row(
    a: &Agents,
    key: &str,
    name: String,
    detail: Option<String>,
    multi: bool,
    can_answer: bool,
) -> View {
    let p = palette();
    let picks = a.ask_picks;
    let picked = {
        let (key, name) = (key.to_owned(), name.clone());
        move || picks.with(|all| all.get(&key).is_some_and(|o| o.contains(&name)))
    };
    let press = {
        let (a, key, name) = (a.clone(), key.to_owned(), name.clone());
        move || toggle_pick(&a, &key, &name, multi)
    };
    let shown = picked.clone();
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_8))
        .w_full()
        .min_h(move || px(look::row()))
        .px(px(look::GAP_8))
        .py(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .role(AccessibilityRole::Button)
        .accessibility_state({
            let picked = picked.clone();
            move || AccessibilityState {
                selected: picked(),
                ..Default::default()
            }
        })
        .label(name.clone())
        .test_id("agent-question-option")
        .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
        .style_when(picked.clone(), move |s| s.bg(p.ink(look::MENU_TINT)))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(look::GAP_2))
                .child(
                    text(name)
                        .text_size(move || px(look::label()))
                        .text_color(p.text),
                )
                .child(detail.map(small)),
        )
        .child(dynamic(move || {
            shown()
                .then(|| icon("check", look::icon, palette().text).test_id("agent-question-picked"))
        }))
        .off_when(move || !can_answer)
        .on_press(press)
}

fn message_box(wb: &Workbench) -> AnyElement {
    let selected = wb.agents.selected;
    let workbench = wb.clone();
    // Key the editor by conversation so clicking a different history row
    // restores that conversation's draft and resets its own undo history.
    each(
        move || vec![selected.get()],
        |id| id.clone(),
        // The usage line that stood under the box is in the title bar
        // since 2026-12-16 (`title_usage`).
        move |_, _| view().flex_none().child(composer_box(&workbench)),
    )
    .into_element()
}

/// The message text's own least and most heights; dragging the box's top
/// edge can make it taller than the most.
const BOX_LEAST: f32 = 44.0;
const BOX_MOST: f32 = 196.0;

fn composer_box(wb: &Workbench) -> View {
    let a = wb.agents.clone();
    let reference = a.composer;
    let anchor = element_ref();
    let box_frame = signal(Bounds::<Points>::default());
    let draft = a.draft();
    let style_wb = wb.clone();
    let key_wb = wb.clone();
    let paste_wb = wb.clone();
    let typed = wb.clone();
    let moved = wb.clone();
    let actions_wb = wb.clone();
    let menu_wb = wb.clone();
    let chips = a.clone();
    // The Guide chip alone, so the Guide's progress doesn't draw the
    // chips again.
    let guide_chip = {
        let a = a.clone();
        let wb = wb.clone();
        computed(move || a.guide_chip_shown(&wb))
    };
    let sync = a.clone();
    effect(move || {
        let text = sync.draft().text;
        if let Some(api) = reference.api::<RichEditorApi>()
            && plain(&api.doc_json()) != text
        {
            replace_text(&api, &text);
        }
    });
    provide_context(RichEditorShortcuts::new(move |event| {
        handle_keys(&key_wb, reference, event)
    }));
    let hint = a.clone();
    let empty_box = a.clone();
    // Whether the text can be edited: the box's, and the Edit menu's Cut
    // (`editor/edit_menu.rs`).
    let editable: std::rc::Rc<dyn Fn() -> bool> = std::rc::Rc::new(move || {
        !turned_off(&style_wb.agents.provider()) && !style_wb.agents.command_line.get()
    });
    let box_editable = editable.clone();
    // The text's height: its own (44 to 196 points), or taller when the
    // box was dragged up by its top edge, kept across launches
    // (docs/decisions/editor-and-kernels.md, Juanjose, 2026-11-16).
    let dragged = a.box_height;
    let drag_from = std::rc::Rc::new(std::cell::Cell::new(0.0f32));
    let last_click = std::cell::Cell::new(None::<std::time::Instant>);
    let text_frame = signal(0.0f32);
    // The edge draws nothing: the pointer's up-and-down arrow over it says
    // it can be dragged (Juanjose, 2026-11-26; a coloured bar under the pointer
    // stayed lit in his window).
    let grip = view()
        .absolute()
        .top(px(-look::GAP_2))
        .left(px(look::GAP_8))
        .right(px(look::GAP_8))
        .z_index(1)
        .child(
            nsh_base::resize_handle()
                .axis(nsh_core::geometry::Axis::Vertical)
                .accessibility_label("Message box height")
                .test_id("agent-box-grip")
                .on_drag_start({
                    let drag_from = drag_from.clone();
                    move || drag_from.set(text_frame.get_untracked())
                })
                .on_drag_move(move |delta: &Points| {
                    if delta.0.abs() > 1.0 {
                        let most = (window().height.0 * 0.6).max(BOX_LEAST);
                        dragged.set(Some((drag_from.get() - delta.0).clamp(BOX_LEAST, most)));
                    }
                })
                .on_drag_end(move |delta: &Points| {
                    if delta.0.abs() > 1.0 {
                        last_click.set(None);
                        crate::settings::save_agent_input_height(dragged.get_untracked());
                    } else if last_click
                        .replace(Some(std::time::Instant::now()))
                        .is_some_and(|at| at.elapsed().as_millis() <= 500)
                    {
                        // A double click gives the box its own size back.
                        last_click.set(None);
                        dragged.set(None);
                        crate::settings::save_agent_input_height(None);
                    }
                }),
        );
    view()
        .element_ref(&anchor)
        .on_layout(move |frame: &Bounds<Points>| box_frame.set(*frame))
        .relative()
        .flex_none()
        .test_id("agent-box")
        .mx(px(look::AI_PAD_X))
        .mb(px(look::GAP_6))
        // A field's edge, half a point (Juanjose, 2026-12-16, A and C of
        // docs/design/done/look-shadcn-compare-2-plan.md), the accent while
        // typing in it (docs/decisions/editor-and-kernels.md, Juanjose,
        // 2026-11-16).
        .border(px(look::HAIRLINE))
        .border_color(palette().control_edge)
        .focus_within(|s| s.border_color(palette().accent_a(0.6)))
        .rounded(px(look::AI_COMPOSER_RADIUS))
        .child(grip)
        .child(dynamic(move || {
            let refs = chips.draft().refs;
            let guide = guide_chip.get();
            if refs.is_empty() && guide.is_none() {
                return None;
            }
            let mut refs_row = row().flex_wrap().px(px(look::GAP_12)).pt(px(look::GAP_8));
            // The Guide chip first: which step the message is about. It
            // is the one chip the user didn't add, so it is always shown
            // (`docs/design/ai-guide-plan.md`, Q1318).
            if let Some(guide) = guide {
                let a = chips.clone();
                let mark = if guide["check"].is_string() {
                    "warning"
                } else {
                    "skill"
                };
                refs_row = refs_row.child(
                    look::capsule(look::tab_track())
                        .px(px(look::GAP_6))
                        .gap(px(look::GAP_4))
                        .test_id("agent-guide-chip")
                        .child(icon(mark, look::icon_small, palette().muted))
                        .child(small(composer::ref_name(&guide)))
                        .child(icon_button(
                            "close",
                            "Send without the Guide’s step",
                            "agent-guide-chip-off",
                            move || a.guide_chip_off(),
                        )),
                );
            }
            for (index, reference) in refs.into_iter().enumerate() {
                let a = chips.clone();
                refs_row = refs_row.child(chip(composer::ref_name(&reference)).child(icon_button(
                    "close",
                    "Remove attachment",
                    "agent-remove-ref",
                    move || {
                        a.update_draft(|draft| {
                            if index < draft.refs.len() {
                                draft.refs.remove(index);
                            }
                        })
                    },
                )));
            }
            Some(refs_row.test_id("agent-refs"))
        }))
        .child(
            // Room above the text and at both sides (2026-12-16, Studio C).
            view()
                .relative()
                .flex_col()
                .pt(px(look::GAP_12))
                .px(px(look::GAP_12))
                .test_id("agent-box-text")
                .on_layout(move |frame: &Bounds<Points>| text_frame.set(frame.size.height.0))
                // A click under the text (the hint, or the room of a box
                // dragged taller) is a click in it.
                .on_press(move || {
                    if let Some(api) = reference.api::<RichEditorApi>() {
                        api.focus();
                    }
                })
                .min_h(move || px(dragged.get().unwrap_or(BOX_LEAST).max(BOX_LEAST)))
                .max_h(move || px(dragged.get().unwrap_or(BOX_MOST).max(BOX_LEAST)))
                .child(crate::editor::edit_menu::follow_chat(
                    &menu_wb,
                    rich_editor()
                        .component_ref(&reference)
                        .test_id("agent-composer")
                        .content(Some(document(&draft.text)))
                        .plugins(Some(vec![
                            SharedString::from("baseKeymap"),
                            SharedString::from("history"),
                        ]))
                        .placeholder(move || {
                            kind_of(&hint.provider())
                                .map(|kind| SharedString::from(kind.placeholder))
                        })
                        .accessibility_label(Some(SharedString::from("Message Box")))
                        .font_family(look::UI_FONT)
                        .text_size(move || px(look::reading()))
                        .text_color(palette().text)
                        .editable(move || box_editable())
                        .on_change(move |_: &RichEditorChange| composer_changed(&typed, reference))
                        .on_selection_change(move |_: &RichEditorSelection| {
                            composer_changed(&moved, reference)
                        })
                        .on_paste_files(move |event: &RichEditorPastedFiles| {
                            for file in &event.files {
                                paste_wb.agents.paste(&paste_wb, file);
                            }
                        }),
                    reference,
                    editable,
                ))
                // While the box is empty, what @, # and / do, directly
                // under the placeholder (Juanjose, 2026-11-26; idea B): one
                // place for the hints.
                .child(when(
                    move || empty_box.draft().text.is_empty(),
                    move || {
                        text("@ files and variables · # cells · / commands")
                            .test_id("agent-box-hint")
                            .mt(px(look::GAP_2))
                            .number_of_lines(1)
                            .text_size(move || px(look::small()))
                            .text_color(palette().faint)
                    },
                )),
        )
        .child(composer_actions(&actions_wb, reference))
        .child(dynamic(move || {
            composer_popup(&menu_wb, reference, anchor, box_frame)
        }))
}

fn document(text: &str) -> Value {
    json!({"type":"doc","content": text.split('\n').map(|line| {
        if line.is_empty() { json!({"type":"paragraph"}) }
        else { json!({"type":"paragraph","content":[{"type":"text","text":line}]}) }
    }).collect::<Vec<_>>()})
}

fn plain(doc: &Value) -> String {
    fn inline(node: &Value) -> String {
        if let Some(text) = node["text"].as_str() {
            text.to_owned()
        } else if node["type"] == "hardBreak" {
            "\n".into()
        } else {
            node["content"]
                .as_array()
                .map(|nodes| nodes.iter().map(inline).collect())
                .unwrap_or_default()
        }
    }
    doc["content"]
        .as_array()
        .map(|nodes| nodes.iter().map(inline).collect::<Vec<_>>().join("\n"))
        .unwrap_or_default()
}

fn caret(doc: &Value, head: u32) -> usize {
    let mut pos = 1u32;
    let mut bytes = 0;
    let Some(nodes) = doc["content"].as_array() else {
        return 0;
    };
    for node in nodes {
        let line = plain(&json!({"content":[node]}));
        let units = line.encode_utf16().count() as u32;
        if head <= pos + units {
            let take = head.saturating_sub(pos);
            let mut consumed = 0;
            for ch in line.chars() {
                consumed += ch.len_utf16() as u32;
                if consumed > take {
                    break;
                }
                bytes += ch.len_utf8();
            }
            return bytes;
        }
        bytes += line.len() + 1;
        pos += units + 2;
    }
    bytes.saturating_sub(1)
}

/// Puts `value` in the box with all of it selected and the caret there:
/// typing replaces it, Return sends it (the Guide's Ask AI).
pub(super) fn select_box_text(a: &Agents, value: &str) {
    if let Some(api) = a.composer.api::<RichEditorApi>()
        && api.set_doc_json(document(value)).is_ok()
    {
        api.set_selection(1, editor_position(value));
        api.focus();
    }
}

fn replace_text(api: &RichEditorApi, value: &str) {
    if api.set_doc_json(document(value)).is_ok() {
        let end = editor_position(value);
        api.set_selection(end, end);
    }
}

/// A caret position after this prefix, counting UTF-16 and paragraph edges.
fn editor_position(before: &str) -> u32 {
    (before.encode_utf16().count() + before.bytes().filter(|ch| *ch == b'\n').count() + 1) as u32
}

fn composer_changed(wb: &Workbench, reference: ComponentRef<RichEditor>) {
    let Some(api) = reference.api::<RichEditorApi>() else {
        return;
    };
    let a = &wb.agents;
    let doc = api.doc_json();
    let text = plain(&doc);
    if a.draft().text != text {
        a.update_draft(|draft| draft.text = text.clone());
    }
    let selection = api.selection();
    if selection.empty
        && let Some((_, query, sign)) = composer::typed_mention(&text, caret(&doc, selection.head))
    {
        a.mention(wb, sign, query, true);
    } else if matches!(
        a.menu.get_untracked(),
        Some(Menu::Mention { typed: true, .. })
    ) {
        a.menu.set(None);
    }
}

fn close_mention(a: &Agents, reference: ComponentRef<RichEditor>, typed: bool) {
    a.menu.set(None);
    if typed && let Some(api) = reference.api::<RichEditorApi>() {
        let doc = api.doc_json();
        let mut text = plain(&doc);
        let sel = api.selection();
        let end = caret(&doc, sel.head);
        if let Some((start, _, _)) = composer::typed_mention(&text, end) {
            text.replace_range(start..end, "");
            a.update_draft(|draft| draft.text = text.clone());
            replace_text(&api, &text);
            let before = &text[..start];
            let pos = (before.encode_utf16().count()
                + before.bytes().filter(|ch| *ch == b'\n').count()
                + 1) as u32;
            api.set_selection(pos, pos);
        }
    }
}

fn handle_keys(
    wb: &Workbench,
    reference: ComponentRef<RichEditor>,
    event: &nsh_base::rich_editor::state::KeyEvent,
) -> bool {
    let a = &wb.agents;
    let menu = a.menu.get_untracked();
    let key = event.key.as_str();
    if key == "Escape" {
        if a.take_out
            .with_untracked(|t| t.as_ref().is_some_and(|t| t.op.is_none()))
        {
            // A question in place: Escape is Cancel.
            a.take_out.set(None);
            return true;
        }
        if let Some(Menu::Mention { typed, .. }) = menu {
            close_mention(a, reference, typed);
        } else if menu == Some(Menu::Models) && a.picker.with_untracked(|s| s.accounts) {
            // The accounts' menu over the model popup closes alone.
            a.picker_key(wb, super::picker::Key::Escape);
        } else if menu.is_some() {
            a.menu.set(None);
        } else if let Some(c) = a.current().filter(Conversation::active) {
            a.stop(wb, &c);
        } else {
            return false;
        }
        return true;
    }
    if event.shift || event.alt || event.ctrl || event.meta {
        return false;
    }
    // The model popup takes the arrows and Return while it is open (Tab
    // does nothing there); the caret stays in the box.
    if menu == Some(Menu::Models) {
        if let Some(key) = super::picker::Key::named(key) {
            a.picker_key(wb, key);
            return true;
        }
        return key == "Tab";
    }
    if let Some(Menu::Mention {
        sign,
        query,
        typed,
        active,
    }) = menu
    {
        let items = a.mentions.get_untracked().unwrap_or_default();
        let all: Vec<_> = Agents::mention_groups(&items, sign, &query)
            .into_iter()
            .flat_map(|(_, all)| all)
            .collect();
        match key {
            "ArrowDown" | "ArrowUp" if !all.is_empty() => {
                let active = if key == "ArrowDown" {
                    (active + 1) % all.len()
                } else {
                    (active + all.len() - 1) % all.len()
                };
                a.menu.set(Some(Menu::Mention {
                    sign,
                    query,
                    typed,
                    active,
                }));
            }
            "Enter" | "Tab" => {
                if let Some(item) = all.into_iter().nth(active) {
                    close_mention(a, reference, typed);
                    a.pick_mention(wb, item, sign);
                }
            }
            _ => return false,
        }
        return true;
    }
    if key == "Enter" {
        a.send(wb);
        return true;
    }
    if matches!(key, "ArrowUp" | "ArrowDown")
        && let Some(api) = reference.api::<RichEditorApi>()
    {
        let doc = api.doc_json();
        let sel = api.selection();
        let text = plain(&doc);
        let at = caret(&doc, sel.head).min(text.len());
        if sel.empty
            && ((key == "ArrowUp" && !text[..at].contains('\n'))
                || (key == "ArrowDown" && !text[at..].contains('\n')))
        {
            return recall(a, key == "ArrowUp", text);
        }
    }
    false
}

pub(super) fn recall(a: &Agents, older: bool, text: String) -> bool {
    let Some(c) = a.current() else { return false };
    let mut prompts = c
        .entries
        .values()
        .rev()
        .filter_map(|e| {
            (e.event["kind"] == "prompt")
                .then(|| e.event["text"].as_str().map(str::trim))
                .flatten()
        })
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>();
    prompts.dedup();
    let last = a.recall.get_untracked();
    let (next, draft) = match (older, last) {
        (true, None) => (Some(0), text),
        (true, Some((i, draft))) if i + 1 < prompts.len() => (Some(i + 1), draft),
        (false, Some((0, draft))) => (None, draft),
        (false, Some((i, draft))) => (Some(i - 1), draft),
        _ => return false,
    };
    match next {
        Some(i) if i < prompts.len() => {
            a.update_draft(|d| d.text = prompts[i].to_owned());
            a.recall.set(Some((i, draft)));
        }
        None => {
            a.update_draft(|d| d.text = draft);
            a.recall.set(None);
        }
        _ => return false,
    }
    true
}

/// What the row of pills under the message shows. The row is made once
/// for each conversation and its parts follow this, each in place: before,
/// the whole row was made again with every report of a running agent and
/// every key typed, and a press that reached a pill just replaced was lost
/// (Stop or Send doing nothing; seen in the full test run, 2026-11-27).
#[derive(Clone, PartialEq)]
struct Pills {
    kind: String,
    /// The agent takes messages here: turned on, its command line not shown.
    on: bool,
    /// The mode, in the agent's own words.
    mode: Option<&'static str>,
    /// Code goes to the Console, not the file.
    console: bool,
    /// How full the conversation is, once the agent has said.
    percent: Option<f64>,
    /// The model's name ("Sol 6.2").
    model: String,
    /// Its family alone ("Sol"), where the name doesn't fit.
    family: String,
    /// Its level's name ("High"), when it has levels.
    level: Option<String>,
    /// The level chosen and how many levels the model has.
    bars: Option<(usize, usize)>,
    /// A turn runs: the round button is Stop.
    active: bool,
    /// Send (or Stop) can be pressed.
    ready: bool,
    /// The agent's name, when it isn't installed on this device.
    missing: Option<String>,
}

fn pills(wb: &Workbench) -> Pills {
    let a = &wb.agents;
    let c = a.current();
    let kind = a.provider();
    let options = a.options(c.as_ref());
    let models = a.available_models(&kind, options.model.as_deref());
    let model = selected_model(&models, options.model.as_deref());
    let level = super::picker::level_of(&model, options.effort.as_deref());
    let percent = c
        .as_ref()
        .and_then(|c| c.info.agent.as_ref())
        .and_then(|json| context_percent(&json["status"]));
    let on = takes_messages(a, &kind);
    let active = c.as_ref().is_some_and(Conversation::active);
    let ready = on
        && !a.pending.get()
        && (active || {
            let draft = a.draft();
            !draft.text.trim().is_empty() || !draft.refs.is_empty()
        });
    let missing = missing_agent(a, &kind);
    Pills {
        mode: composer::mode(&kind, options.permission.as_deref()).map(|mode| mode.label),
        console: options.code.as_deref() == Some("console"),
        percent,
        family: model
            .id
            .as_deref()
            .and_then(composer::family_of)
            .map_or_else(|| model.label.clone(), |f| f.name),
        level: level.as_deref().map(composer::effort_name),
        bars: level.and_then(|level| {
            let at = model.efforts.iter().position(|l| *l == level)?;
            Some((at, model.efforts.len()))
        }),
        model: model.label.clone(),
        active,
        ready,
        missing,
        on,
        kind,
    }
}

/// The agent takes messages here: turned on, its command line not shown.
/// Tracked.
fn takes_messages(a: &Agents, kind: &str) -> bool {
    !turned_off(kind) && !a.command_line.get()
}

/// The agent's name, when it isn't installed on this device. Tracked.
fn missing_agent(a: &Agents, kind: &str) -> Option<String> {
    a.installed.with(|all| {
        all.iter()
            .find(|agent| agent.kind == kind && agent.path.is_none())
            .map(|agent| agent.name.clone())
    })
}

/// The message box says the chosen agent isn't installed on this device,
/// with its own Open Agents. Tracked.
fn box_offers_agents(a: &Agents) -> bool {
    let kind = a.provider();
    takes_messages(a, &kind) && missing_agent(a, &kind).is_some()
}

fn composer_actions(wb: &Workbench, reference: ComponentRef<RichEditor>) -> View {
    let shown = {
        let wb = wb.clone();
        computed(move || pills(&wb))
    };
    let a = &wb.agents;
    let p = palette();
    let on = move || shown.with(|s| s.on);
    // One row, as today's app: +, the mode and Code File at the left; the
    // ring, the model and send at the right; the model's name shortens
    // first when the pane is narrow.
    // Where the row is narrow (the narrowest AI pane), the model pill
    // shows its family and the level as bars (Juanjose, 2026-11-27).
    let narrow = signal(false);
    let mut actions = row()
        .gap(px(PILLS_GAP))
        .px(move || {
            px(if narrow.get() {
                look::GAP_4
            } else {
                look::GAP_8
            })
        })
        .py(px(look::GAP_6))
        .on_layout(move |frame: &Bounds<Points>| {
            let now = frame.size.width.0 < NARROW_ROW;
            if narrow.get_untracked() != now {
                narrow.set(now);
            }
        });
    let mention_wb = wb.clone();
    let add = icon_button("add", "Add context", "agent-add", move || {
        let a = &mention_wb.agents;
        if let Some(Menu::Mention { typed, .. }) = a.menu.get_untracked() {
            close_mention(a, reference, typed);
        } else {
            a.mention(&mention_wb, '@', String::new(), false);
        }
    })
    .rounded_full()
    .disabled(move || !on())
    .style_when(move || !on(), |s| s.opacity(0.5));
    actions = actions.child(add);
    let mode_menu = a.clone();
    actions = actions.child(when(
        move || shown.with(|s| s.mode.is_some()),
        move || {
            pill_of(
                move || shown.with(|s| s.mode.unwrap_or_default()),
                "agent-mode",
                toggle(&mode_menu, Menu::Mode),
            )
        },
    ));
    // Explore has no editor. The Guide's companion notebook does.
    let (explore, code_wb) = (wb.clone(), wb.clone());
    actions = actions.child(when(
        move || {
            explore.with_quick(|_| ()).is_none()
                || crate::quick::guided::ai_work::notebook_is_open(&explore)
        },
        move || {
            let code_wb = code_wb.clone();
            pill_of(
                move || {
                    if shown.with(|s| s.console) {
                        "Console"
                    } else {
                        "Code File"
                    }
                },
                "agent-code-target",
                move || {
                    let a = &code_wb.agents;
                    let console = shown.with_untracked(|s| s.console);
                    let code = if console { "file" } else { "console" };
                    a.set_choice(
                        &code_wb,
                        a.current(),
                        |o| o.code = (!console).then(|| code.into()),
                        json!({"code":code}),
                    );
                },
            )
        },
    ));
    // How full the conversation is, once the agent has said: a ring drawn
    // to the amount and the percentage (Juanjose, 2026-11-16), with the pills
    // at the left (Juanjose, 2026-11-26).
    let context_menu = a.clone();
    actions = actions.child(when(
        move || shown.with(|s| s.percent.is_some()),
        move || {
            let percent = move || shown.with(|s| s.percent.unwrap_or_default());
            look::capsule(look::control_row())
                .px(px(look::GAP_6))
                .gap(px(look::GAP_4))
                .flex_shrink_0()
                .role(AccessibilityRole::Button)
                .label("Context")
                .test_id("agent-context")
                .hover(|s| s.bg(palette().ink(look::ROW_HOVER)))
                .child(super::context_panel::ring_following(percent))
                .child(
                    text(move || SharedString::from(format!("{:.0}%", percent())))
                        .text_size(move || px(look::small()))
                        .tabular_nums()
                        .text_color(p.muted),
                )
                .on_press(toggle(&context_menu, Menu::Context))
        },
    ));
    actions = actions.child(view().flex_1().min_w(px(0.0)));
    // The model: the agent's mark, its name, its level in grey and a
    // chevron that turns up while the popup is open (Juanjose, 2026-11-27,
    // as in the video); where the row is narrow, the family and the level
    // as small bars. The words fade across when they change. A click opens
    // the model popup (and a second closes it), the caret staying in the
    // message box for its keys.
    let model_wb = wb.clone();
    let open_menu = a.menu;
    let model_pill = look::capsule(look::control_row())
        .px(px(look::GAP_6))
        .gap(px(look::GAP_4))
        .role(AccessibilityRole::Button)
        .label("Model and effort")
        .test_id("agent-model")
        // It gives way, its name shortening ("Codex Max Pre…"), so Send
        // stays in the box with a long name at Extra high: nothing shrank
        // before, and such a pill pushed Send past the box's edge.
        .min_w(px(0.0))
        .flex_shrink(1.0)
        .hover(|s| s.bg(palette().ink(look::ROW_HOVER)))
        .child(each(
            move || vec![shown.with(|s| s.kind.clone())],
            |kind: &String| kind.clone(),
            |kind, _| agent_mark(&kind.get_untracked(), look::icon_small, palette().text),
        ))
        .child(each(
            move || {
                let tight = narrow.get();
                vec![shown.with(|s| {
                    (
                        if tight {
                            s.family.clone()
                        } else {
                            s.model.clone()
                        },
                        if tight { None } else { s.level.clone() },
                        if tight { s.bars } else { None },
                    )
                })]
            },
            |words: &(String, Option<String>, Option<(usize, usize)>)| words.clone(),
            move |words, _| {
                let (name, level, bars) = words.get_untracked();
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_4))
                    .min_w(px(0.0))
                    .flex_shrink(1.0)
                    .fades_across()
                    .child(
                        text(name)
                            .text_size(move || px(look::small()))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text)
                            .number_of_lines(1)
                            .text_overflow(nsh_core::EllipsizeMode::Tail)
                            .min_w(px(0.0))
                            .flex_shrink(1.0),
                    )
                    .child(level.map(|level| {
                        text(level)
                            .text_size(move || px(look::small()))
                            .text_color(p.muted)
                            .number_of_lines(1)
                            .flex_none()
                    }))
                    .child(bars.map(|(at, levels)| {
                        view().ml(px(look::GAP_2)).child(super::picker::view::bars(
                            move || at,
                            levels,
                            move || p.muted,
                        ))
                    }))
            },
        ))
        .child(when(
            move || !narrow.get(),
            move || {
                view()
                    .flex_none()
                    .scale_y(move || {
                        if open_menu.get() == Some(Menu::Models) {
                            -1.0_f32
                        } else {
                            1.0
                        }
                    })
                    .child(icon("chevron.down", look::icon_small, palette().muted))
            },
        ))
        .on_press(move || {
            let a = &model_wb.agents;
            if a.menu.get_untracked() == Some(Menu::Models) {
                a.menu.set(None);
            } else {
                a.open_models(&model_wb, false);
            }
        });
    actions = actions.child(model_pill);
    let send_wb = wb.clone();
    actions = actions.child(send_button(shown, move || {
        let a = &send_wb.agents;
        if let Some(c) = a.current().filter(Conversation::active) {
            a.stop(&send_wb, &c);
        } else {
            a.send(&send_wb);
        }
    }));
    let host = wb.host.clone();
    view()
        .child(actions)
        .child(when(
            move || !on(),
            || small("This agent is off. Older conversations can still be read."),
        ))
        .child(when(
            move || shown.with(|s| s.on && s.missing.is_some()),
            move || {
                view()
                    .px(px(look::GAP_8))
                    .pb(px(look::GAP_4))
                    .test_id("agent-missing")
                    .child(
                        text(move || {
                            SharedString::from(format!(
                                "{} is not installed on this device.",
                                shown.with(|s| s.missing.clone().unwrap_or_default())
                            ))
                        })
                        .text_size(move || px(look::small()))
                        .text_color(palette().muted),
                    )
                    .child(button("Open Agents", {
                        // On this window's device.
                        let host = host.clone();
                        move || welcome::show_page_on(welcome::Page::Accounts, &host)
                    }))
            },
        ))
}

/// The message box's pills sit a little closer in the AI's column, so the
/// model keeps its family's name (Juanjose's design for the window,
/// 2026-11-28).
const PILLS_GAP: f32 = 3.0;

/// The row of pills is narrow below this: the AI tab of a right column at
/// a laptop's opening sizes (294 to 346 points, Juanjose's design for the
/// window, 2026-11-28), where the full model pill would push Send out of
/// the row. It was 400 with the box 6 points from the pane's sides; the
/// box's wider margins (Q1382) come off it, so the pill changes at the
/// same widths of the pane as before.
const NARROW_ROW: f32 = 400.0 - 2.0 * (look::AI_PAD_X - look::GAP_6);

/// The round send button (Juanjose, 2026-11-26; idea B): filled with the
/// accent once there is something to send, faint while the box is empty,
/// a round stop while the agent works; one view throughout, its looks
/// following `shown`, so a press on it is never lost to a new one.
fn send_button(shown: Memo<Pills>, press: impl Fn() + 'static) -> View {
    let p = palette();
    let active = move || shown.with(|s| s.active);
    let ready = move || shown.with(|s| s.ready);
    let size = move || {
        if active() {
            look::icon_small()
        } else {
            look::icon()
        }
    };
    view()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_none()
        .size(move || px(look::control_card()))
        .rounded_full()
        .ml(px(look::GAP_2))
        .test_id("agent-send")
        .role(AccessibilityRole::Button)
        .label(move || SharedString::from(if active() { "Stop" } else { "Send" }))
        .tooltip(tip_of(move || if active() { "Stop" } else { "Send" }))
        .bg(move || {
            if active() {
                p.text
            } else if ready() {
                p.accent
            } else {
                p.cap_bg
            }
        })
        // Faint, not faded, while there is nothing to send: it takes no
        // presses.
        .disabled(move || !ready())
        .child(
            crate::icons::glyph_of(
                move || if active() { "stop" } else { "arrow.up" }.to_owned(),
                size,
            )
            .text_color(move || {
                if active() {
                    p.bg
                } else if ready() {
                    look::primary_text()
                } else {
                    p.faint
                }
            }),
        )
        .on_press(press)
}

/// A tooltip whose words follow `label`.
fn tip_of(label: impl Fn() -> &'static str + 'static) -> AnyElement {
    let p = palette();
    look::float_on(view(), look::CONTROL_RADIUS)
        .px(px(look::GAP_8))
        .py(px(look::GAP_4))
        .child(
            text(move || SharedString::from(label()))
                .text_size(move || px(look::small()))
                .text_color(p.text)
                .number_of_lines(1),
        )
        .into_element()
}

fn composer_popup(
    wb: &Workbench,
    reference: ComponentRef<RichEditor>,
    anchor: ElementRef,
    frame: Signal<Bounds<Points>>,
) -> Option<Overlay> {
    let a = &wb.agents;
    let menu = a.menu.get()?;
    // The mode menu is as wide as its words, at the box's left end where
    // its pill is (Juanjose, 2026-12-13, Q1298: it spanned the box).
    let width = match menu {
        Menu::Models => Some(super::picker::view::WIDTH),
        Menu::Context => Some(360.0),
        Menu::Mode => None,
        _ => Some(frame.get().size.width.0.max(190.0)),
    };
    let align = if menu == Menu::Mode {
        Align::Start
    } else {
        Align::End
    };
    // Each in a scope of its own, so a press inside doesn't build the popup
    // again (it would open again); the @ and # list follows typing, so it
    // never moves.
    let follows_typing = matches!(menu, Menu::Mention { .. });
    let own = |make: fn(&Workbench) -> AnyElement| {
        let wb = wb.clone();
        dynamic(move || make(&wb)).into_element()
    };
    let models = menu == Menu::Models;
    let contents = match menu {
        // Made once as it opens: picking a model keeps it open, and its
        // list keeps its place.
        Menu::Models => super::picker::view::popup(wb),
        Menu::Mode => own(mode_popup),
        Menu::Context => own(super::context_panel::panel),
        Menu::Mention {
            sign,
            query,
            typed,
            active,
        } => mentions_popup(wb, reference, sign, &query, typed, active),
        Menu::History | Menu::Actions => return None,
    };
    let state = a.clone();
    Some(
        overlay()
            .anchor(&anchor)
            .placement(Placement::Top)
            .align(align)
            .on_press_outside(move |at: &Point<Points>| {
                if !frame.get_untracked().contains(at) {
                    close_mention(
                        &state,
                        reference,
                        matches!(
                            state.menu.get_untracked(),
                            Some(Menu::Mention { typed: true, .. })
                        ),
                    );
                }
            })
            .child(
                // The shared floating surface (Juanjose, 2026-11-26).
                look::float_surface()
                    .p(px(look::GAP_6))
                    .gap(px(look::GAP_4))
                    .when_some(width, |v, width| v.w(px(width)))
                    // The model popup grows from the message box's right
                    // end, where its pill is.
                    .when(models, |v| {
                        v.transform_origin(
                            nsh_core::TransformOrigin::parse("right bottom")
                                .expect("fixed popup origin"),
                        )
                    })
                    .when(!follows_typing, |v| v.pops_in())
                    .child(contents),
            ),
    )
}

/// The mode pill's menu, a menu like the others: each mode with its icon,
/// the chosen one tinted with its check at the right, the group's name
/// muted (Juanjose, 2026-12-13, Q1298: it marked no mode).
fn mode_popup(wb: &Workbench) -> AnyElement {
    let a = &wb.agents;
    let kind = a.provider();
    let chosen = composer::mode(&kind, a.options(a.current().as_ref()).permission.as_deref())
        .map(|mode| mode.permission);
    let mut contents = view()
        .gap(px(look::GAP_2))
        .test_id("agent-mode-menu")
        .child(look::menu_heading("Mode"));
    for mode in composer::modes(&kind) {
        let wb = wb.clone();
        let picked = chosen == Some(mode.permission);
        contents = contents.child(
            look::menu_row(Some(mode.icon), mode.label, None, picked)
                .test_id("agent-mode-item")
                .accessibility_state(AccessibilityState {
                    selected: picked,
                    ..Default::default()
                })
                .child(picked.then(|| icon("check", look::icon, palette().text)))
                .tooltip(look::tip(mode.detail))
                .on_press(move || {
                    let a = &wb.agents;
                    a.set_choice(
                        &wb,
                        a.current(),
                        |o| o.permission = Some(mode.permission.into()),
                        json!({"permission":mode.permission}),
                    );
                }),
        );
    }
    contents.into_element()
}

/// The model chosen: the one picked, else the one the agent starts with.
pub(super) fn selected_model(models: &composer::Models, id: Option<&str>) -> composer::ModelChoice {
    id.map_or_else(
        || {
            models
                .models
                .get(models.start)
                .cloned()
                .unwrap_or_else(|| composer::ModelChoice::new(None, "Default"))
        },
        |id| models.choice(id),
    )
}

fn context_percent(status: &Value) -> Option<f64> {
    super::context_panel::percent(status)
}

fn mentions_popup(
    wb: &Workbench,
    reference: ComponentRef<RichEditor>,
    sign: char,
    query: &str,
    typed: bool,
    active: usize,
) -> AnyElement {
    let a = &wb.agents;
    let mut body = view().gap(px(look::GAP_4));
    let Some(items) = a.mentions.get() else {
        return body.child(small("Looking…")).into_element();
    };
    let mut index = 0;
    for (group, items) in Agents::mention_groups(&items, sign, query) {
        // Groups named as every menu's are: small, semibold, muted
        // (look.md; Juanjose, 2026-12-13, Q1298).
        body = body.child(look::menu_heading(&group));
        for item in items {
            let picked = index == active;
            index += 1;
            let label = item.name().to_owned();
            let tip = item.detail.clone();
            // Files with their pictures, as Files shows them.
            let file = (item.item["kind"] == "file").then(|| crate::icons::file_icon(&label));
            let wb = wb.clone();
            let mut button = menu_row_base(&label, move || {
                close_mention(&wb.agents, reference, typed);
                wb.agents.pick_mention(&wb, item.clone(), sign);
                if let Some(api) = reference.api::<RichEditorApi>() {
                    api.focus();
                }
            })
            .gap(move || px(look::icon_gap()))
            .test_id("agent-mention-item")
            .style_when(move || picked, |s| s.bg(palette().ink(look::MENU_TINT)))
            .child(file.map(|file| crate::icons::picture(&file, look::icon)))
            .child(
                widgets::line(&label)
                    .text_size(move || px(look::label()))
                    .text_color(palette().text),
            );
            if let Some(tip) = tip {
                button = button.tooltip(look::tip(&tip));
            }
            body = body.child(button);
        }
    }
    if index == 0 {
        body = body.child(small(if sign == '#' {
            "Add a notebook with @, then choose its cells here."
        } else {
            "No matches."
        }));
    }
    let mut popup = view().child(scroll().max_h(px(280.0)).child(body));
    // The ways on to # and /, always in view under the rows that scroll
    // (they were under the fold; Juanjose, 2026-12-13, Q1298).
    if sign == '@' {
        popup = popup.child(look::menu_separator());
        for (title, sign) in [("Notebook cells…", '#'), ("Commands and skills…", '/')] {
            let wb = wb.clone();
            popup = popup.child(
                menu_row(title, move || {
                    close_mention(&wb.agents, reference, typed);
                    wb.agents.mention(&wb, sign, String::new(), false);
                })
                .test_id("agent-mention-more"),
            );
        }
    }
    popup.into_element()
}

fn toggle(a: &Agents, menu: Menu) -> impl Fn() + 'static {
    let shown = a.menu;
    move || shown.set((shown.get_untracked() != Some(menu.clone())).then(|| menu.clone()))
}

pub(super) fn small(label: impl Into<String>) -> Text {
    widgets::small(label, palette().muted)
}
fn heading(label: &str) -> Text {
    widgets::small(label, palette().text).style_with(|s| s.font_weight(FontWeight::SEMIBOLD))
}
/// A card in the conversation (an approval, a question, Claude's folder
/// trust) on the one floating surface: it drew on the window's darkest
/// colour, a hole in Dark (look.md; Juanjose, 2026-12-13, Q1298).
fn popup() -> View {
    look::float_surface()
        .p(px(look::GAP_12))
        .gap(px(look::GAP_8))
}

/// A step's code, diff and output under its line, on the same surface,
/// closer in.
fn detail_card() -> View {
    look::float_surface()
        .p(px(look::GAP_8))
        .gap(px(look::GAP_6))
}
fn row() -> View {
    view().flex_row().items_center().gap(px(look::GAP_4))
}
fn menu_row_base(label: &str, press: impl Fn() + 'static) -> View {
    row()
        .w_full()
        .min_h(move || px(look::menu_row_h()))
        .px(px(look::GAP_6))
        .rounded(px(look::CONTROL_RADIUS))
        .hover(|s| s.bg(palette().ink(look::MENU_TINT)))
        .role(AccessibilityRole::Button)
        .label(label.to_owned())
        .on_press(press)
}
fn menu_row(label: &str, press: impl Fn() + 'static) -> View {
    menu_row_base(label, press).child(
        widgets::line(label)
            .text_size(move || px(look::label()))
            .text_color(palette().text),
    )
}
fn button(label: &str, press: impl Fn() + 'static) -> View {
    widgets::button(label, None, Kind::Plain, Size::Row).on_press(press)
}
fn icon_button(symbol: &str, label: &str, id: &str, press: impl Fn() + 'static) -> View {
    look::icon_button(symbol, false, || false)
        .label(label.to_owned())
        .test_id(id)
        .tooltip(look::tip(label))
        .on_press(press)
}
/// [`pill`] whose words follow `label`, made once.
fn pill_of(
    label: impl Fn() -> &'static str + Copy + 'static,
    id: &str,
    press: impl Fn() + 'static,
) -> View {
    look::capsule(look::control_row())
        .px(px(look::GAP_6))
        .child(
            text(move || SharedString::from(label()))
                .text_size(move || px(look::small()))
                .text_color(palette().muted),
        )
        .test_id(id)
        .label(move || SharedString::from(label()))
        .role(AccessibilityRole::Button)
        .hover(|s| s.bg(palette().ink(look::ROW_HOVER)))
        .on_press(press)
}
/// A reply's suggestion as a chip: a press, or Space or Return while it
/// has the keyboard, picks it ([`pick_next`]). While its line is in the
/// box it shows as picked: raised as the picked tab, with a check, in the
/// text colour; screen readers hear a toggle that is on.
fn suggestion_chip(a: &Agents, suggestion: &str, id: &str) -> View {
    let p = palette();
    let shown = a.clone();
    let line = suggestion.to_owned();
    let on = computed(move || super::suggestions::picked(&shown.draft().text, &line));
    let pick = (a.clone(), suggestion.to_owned());
    look::capsule(look::control_row())
        .px(px(look::GAP_6))
        .gap(px(look::GAP_4))
        .child(when(
            move || on.get(),
            move || icon("check", look::icon_small, p.text).test_id("agent-next-check"),
        ))
        .child(small(suggestion).text_color(move || if on.get() { p.text } else { p.muted }))
        .test_id(id)
        .label(suggestion.to_owned())
        .role(AccessibilityRole::Button)
        .accessibility_state(move || AccessibilityState {
            pressed: Some(if on.get() {
                nsh_core::Checked::True
            } else {
                nsh_core::Checked::False
            }),
            ..Default::default()
        })
        .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
        .style_when(move || on.get(), move |s| look::raise(s.bg(p.cap_on)))
        .focus_visible(look::focus_ring)
        .on_press(move || pick_next(&pick.0, &pick.1))
}
fn chip(label: &str) -> View {
    look::capsule(look::tab_track())
        .px(px(look::GAP_6))
        .gap(px(look::GAP_4))
        .child(small(label))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_live_table_has_one_starter_with_its_session_reference() {
        let table = serde_json::json!({
            "kind": "variable",
            "name": "airway_counts",
            "session": "r-session",
            "language": "r",
        });
        let rows = super::starters(None, Some(&table));
        let [row] = rows.as_slice() else {
            panic!("expected one row for a live table, got {}", rows.len());
        };
        assert_eq!(row.before, "Summarise");
        assert_eq!(
            row.text,
            "Summarise airway_counts: its columns, missing values and anything odd."
        );
        assert_eq!(row.reference, table);
    }

    /// The turn's line in each state (Juanjose, 2026-12-13, Q1299: waiting
    /// read "Working for …" and counted the turn).
    #[test]
    fn a_turns_line_says_what_it_is_doing() {
        use super::chat::WorkState;
        let now = 1_000_000;
        assert_eq!(
            super::work_label(WorkState::Waiting, Some(0), None, Some(now - 425_000), now),
            "Waiting for you · 7m 05s"
        );
        assert_eq!(
            super::work_label(WorkState::Working, Some(now - 48_000), None, None, now),
            "Working for 48s"
        );
        assert_eq!(
            super::work_label(WorkState::Stopped, Some(1_000), Some(1_600), None, now),
            "Stopped after 0.6s"
        );
        assert_eq!(
            super::work_label(WorkState::Done, Some(0), Some(116_000), None, now),
            "Worked for 1m 56s"
        );
    }

    use super::project_file;
    use proptest::prelude::*;

    const PROJECT: &str = "/Users/someone/projects/pbmc";

    /// `path` with `.` and `..` worked out, as the disk reads it.
    fn resolved(path: &str) -> String {
        let mut parts: Vec<&str> = Vec::new();
        for part in path.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop();
                }
                part => parts.push(part),
            }
        }
        format!("/{}", parts.join("/"))
    }

    fn inside(path: &str) -> bool {
        let path = resolved(path);
        path == PROJECT || path.starts_with(&format!("{PROJECT}/"))
    }

    /// A link as an agent writes it: from the project's folder, another
    /// folder, the home folder or the disk's root, with any parts.
    fn link() -> impl Strategy<Value = String> {
        let start = prop::sample::select(vec![
            String::new(),
            format!("{PROJECT}/"),
            format!("{PROJECT}//"),
            format!("{PROJECT}-old/"),
            "/Users/someone/projects/".into(),
            "/".into(),
            "~/".into(),
            "./".into(),
            "../".into(),
        ]);
        let part = prop::sample::select(vec![
            "data",
            "TP53.csv",
            "results",
            "..",
            ".",
            "~",
            "",
            "GAPDH counts.tsv",
            "pbmc",
        ]);
        let fragment = prop::sample::select(vec!["", "#L12", "#/../x"]);
        (start, prop::collection::vec(part, 1..6), fragment)
            .prop_map(|(start, parts, fragment)| format!("{start}{}{fragment}", parts.join("/")))
    }

    proptest! {
        /// A file named in a conversation opens only when it is inside the
        /// project, however its path is spelled (c05ca82d).
        #[test]
        fn a_reply_opens_only_files_inside_the_project(link in link()) {
            if let Some(file) = project_file(PROJECT, &link) {
                prop_assert!(
                    inside(&format!("{PROJECT}/{file}")),
                    "{link:?} opens {file:?}"
                );
            }
        }

        /// And every plain path inside the project opens, from its folder or
        /// in full.
        #[test]
        fn a_reply_opens_every_file_inside_the_project(
            parts in prop::collection::vec("[A-Za-z0-9_][A-Za-z0-9_ .-]{0,10}", 1..5),
            full in any::<bool>(),
            line in prop::option::of(1..500u32),
        ) {
            prop_assume!(parts.iter().all(|p| p != "." && p != ".."));
            let file = parts.join("/");
            let mut link = if full { format!("{PROJECT}/{file}") } else { file.clone() };
            if let Some(line) = line {
                link.push_str(&format!("#L{line}"));
            }
            prop_assert_eq!(project_file(PROJECT, &link), Some(file.as_str()));
        }
    }

    #[test]
    fn a_link_out_of_the_project_opens_nothing() {
        for link in [
            "../TP53.csv",
            "data/../../TP53.csv",
            "~/TP53.csv",
            "/etc/hosts",
            "/Users/someone/projects/pbmc-old/TP53.csv",
            "/Users/someone/projects/pbmc/../TP53.csv",
        ] {
            assert_eq!(project_file(PROJECT, link), None, "{link}");
        }
        assert_eq!(
            project_file(PROJECT, "/Users/someone/projects/pbmc/data/TP53.csv#L3"),
            Some("data/TP53.csv")
        );
    }
}
