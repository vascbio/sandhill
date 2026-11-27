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
use sandhill_proto::{Call, SessionStatus, TerminalInfo};
use serde_json::{Value, json};

use super::{
    Agents, Conversation, KINDS, Menu,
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
            false,
            move || {
                let wb = body.clone();
                let composer = box_wb.clone();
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
                                false,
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
                            .map(|card| card.mx(px(look::GAP_6)).mb(px(look::GAP_4)))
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
                                        && state.menu.get() != Some(Menu::History)
                                },
                                move || message_box(&workbench),
                            )
                        }
                    }))
                    .child(dynamic(move || {
                        agents.problem.get().map(|problem| {
                            view()
                                .p(px(look::GAP_8))
                                .child(widgets::small(problem, palette().err))
                        })
                    }))
                    .into_element()
            },
        ))
        .into_element()
}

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
        let mut strip = crate::window::strip_row(false)
            .child(if history_open {
                icon("history", look::icon, palette().muted).into_element()
            } else if let Some(c) = &c {
                agent_mark(&c.info.kind, look::icon, palette().text).into_element()
            } else {
                icon("chat", look::icon, palette().muted).into_element()
            })
            .child(
                widgets::line(title)
                    .text_size(move || px(look::label()))
                    .text_color(palette().text)
                    .flex_1(),
            )
            .child(
                c.as_ref()
                    .is_some_and(Conversation::active)
                    .then(|| look::dot(palette().busy)),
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
        if let Some(c) = &c {
            if c.screen.is_some() && !matches!(c.info.kind.as_str(), "posit" | "openscience") {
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
        view()
            .relative()
            .flex_none()
            .z_index(2)
            .child(strip.child(crate::window::panel_buttons(
                &workbench,
                crate::layout::Panel::Agents,
            )))
            .child((open == Some(Menu::Actions)).then(|| {
                // Its own scope: Remove… asking in it doesn't open it again.
                let (workbench, c) = (workbench.clone(), c.clone());
                header_popup(dynamic(move || chat_actions(&workbench, c.clone())).into_element())
            }))
    })
    .into_element()
}

fn header_popup(content: AnyElement) -> View {
    view()
        .absolute()
        .top(move || px(look::strip()))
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
    let Some(c) = c else {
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
                .map(|c| super::history::Summary {
                    id: c.info.id.clone(),
                    name: c.name(),
                    kind: c.info.kind.clone(),
                    agent: kind_of(&c.info.kind)
                        .map_or_else(|| c.info.kind.clone(), |k| k.name.to_string()),
                    last_ms: chat::last_active(&c.entries.values().cloned().collect::<Vec<_>>())
                        .unwrap_or(c.info.created_ms),
                    running: c.info.running,
                    reported: c
                        .info
                        .agent
                        .as_ref()
                        .and_then(|agent| agent["state"].as_str())
                        .map(str::to_string),
                    chat: c.chart(),
                    file: super::history::file_of(&c.info.options, c.info.agent.as_ref()),
                })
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
    view()
        .w_full()
        .px(px(look::GAP_8))
        .py(px(look::GAP_6))
        .gap(px(look::GAP_2))
        .rounded(px(look::CONTROL_RADIUS))
        .cursor_pointer()
        .test_id("agent-history-item")
        .role(AccessibilityRole::Button)
        .label(row.name.clone())
        .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
        .style_when(move || open, move |s| s.bg(p.ink(look::BUTTON_HOVER)))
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
                        .child(small(row.state.word()).text_color(p.muted)),
                ),
        )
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
        return crate::panes::empty_note("Switching conversation view…", false);
    }
    let selected = state.selected.get();
    let terminal = state.command_line.get();
    if let Some(id) = selected {
        if terminal {
            return state.current().and_then(|c| c.screen).map_or_else(
                || crate::panes::empty_note("No terminal output.", false),
                |screen| screen.view("agent-terminal").into_element(),
            );
        }
        let data = state.clone();
        let row_wb = wb.clone();
        scroll()
            .flex_1()
            .min_h(px(0.0))
            .element_ref(&state.scroll)
            .test_id("agent-transcript")
            .child(
                view()
                    .gap(px(look::GAP_8))
                    .p(px(look::PANE_PAD_X))
                    .child(each(
                        move || {
                            data.conversations.with(|all| {
                                all.iter()
                                    .find(|c| c.info.id == id)
                                    .map(|c| c.chart().items)
                                    .unwrap_or_default()
                            })
                        },
                        item_key,
                        move |item, _| {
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
            )
            .into_element()
    } else {
        start(wb)
    }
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
        | Item::Made { key, .. } => key.clone(),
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

/// A way to start (today's `app/src/agents/start.rs`): words around the
/// chip of what it attaches, and what it puts in the message box.
struct Starter {
    before: String,
    after: String,
    text: String,
    refs: Vec<Value>,
}

/// Explain the project, always; then look over the open file and summarise
/// a live table, or, with neither, suggest what to do next.
fn starters(file: Option<&str>, table: Option<&Value>) -> Vec<Starter> {
    let mut starters = vec![Starter {
        before: "Explain what this project does".into(),
        after: String::new(),
        text: "Explain what this project does: its data, its analysis and where it stands.".into(),
        refs: Vec::new(),
    }];
    if let Some(file) = file {
        let name = welcome::base_name(file).to_string();
        starters.push(Starter {
            before: "Look over".into(),
            after: "for problems".into(),
            text: format!("Look over {name} for problems."),
            refs: vec![composer::Mention::file(file).item],
        });
    }
    if let Some(table) = table {
        let name = table["name"].as_str().unwrap_or_default().to_string();
        starters.push(Starter {
            before: "Summarise".into(),
            after: String::new(),
            text: format!("Summarise {name}: its columns, missing values and anything odd."),
            refs: vec![table.clone()],
        });
    }
    if starters.len() == 1 {
        starters.push(Starter {
            before: "Suggest what to do next in this analysis".into(),
            after: String::new(),
            text: "Suggest what to do next in this analysis.".into(),
            refs: Vec::new(),
        });
    }
    starters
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
                            .child(look::dot(if busy { p.busy } else { p.ok }))
                            .child(
                                small(crate::panes::import::session_label(&session, &specs))
                                    .text_color(p.text),
                            ),
                    );
                }
                center = center.child(chips);
            }
            let mut rows = view().gap(px(look::GAP_4));
            let open = wb.open_file.get().filter(|file| !file.starts_with('/'));
            let tables = a.starter_tables.get();
            rows = rows.child(heading("Start with"));
            for starter in starters(open.as_deref(), tables.first()) {
                let a = a.clone();
                let Starter {
                    before,
                    after,
                    text: words,
                    refs,
                } = starter;
                let mut row_view = row()
                    .flex_wrap()
                    .min_h(move || px(look::row()))
                    .gap(px(look::GAP_4))
                    .px(px(look::GAP_12))
                    .py(px(look::GAP_4))
                    .rounded(px(look::CONTROL_RADIUS))
                    .bg(p.ink(4.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(palette().ink(look::ROW_HOVER)))
                    .test_id("agent-starter")
                    .child(text(before).text_color(p.text));
                if let Some(item) = refs.first() {
                    row_view = row_view.child(chip(composer::ref_name(item)));
                }
                if !after.is_empty() {
                    row_view = row_view.child(text(after).text_color(p.text));
                }
                rows = rows.child(row_view.on_press(move || {
                    // It fills the box, chips and all; nothing is sent.
                    a.update_draft(|draft| {
                        draft.refs = refs.clone();
                        draft.text = words.clone();
                    });
                }));
            }
            // The latest active first, as today's app (`start.rs`).
            let mut past = a.conversations.get();
            past.sort_by_key(|c| std::cmp::Reverse(last_active(c)));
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
                            .cursor_pointer()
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
                .p(px(look::PANE_PAD_X))
                .child(center)
                .child(rows)
                .child(explore_notice(&wb, &kind))
        }))
        .into_element()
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
/// receives what, and Continue Without AI, which hides only this
/// session's AI pane (docs/decisions/agents.md, Juanjose, 2026-11-19).
fn explore_notice(wb: &Workbench, kind: &str) -> Option<View> {
    wb.with_quick_untracked(|_| ())?;
    let provider = match kind {
        "claude" => "Anthropic (Claude Code)",
        "codex" => "OpenAI (Codex)",
        _ => return None,
    };
    let layout = wb.layout;
    let guide = wb.guide;
    Some(
        view()
            .gap(px(look::GAP_4))
            .items_start()
            .child(small(format!(
                "Your messages, and any part of your tables the AI reads, are sent to {provider}."
            )))
            .child(
                widgets::button("Continue Without AI", None, Kind::Plain, Size::Row)
                    .test_id("explore-without-ai")
                    .on_press(move || {
                        guide.agents_follow_ready.set(false);
                        layout.show_agents.set(false);
                    }),
            ),
    )
}

fn message(wb: &Workbench, item: Item) -> AnyElement {
    let a = wb.agents.clone();
    match item {
        Item::User { text, place, .. } => {
            let bubble = view()
                .max_w(relative(0.88))
                .p(px(look::GAP_8))
                .rounded(px(look::RADIUS))
                .bg(palette().ink(8.0))
                .child(sent_text(wb, text));
            let refs = place["refs"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|reference| reference.as_str().or_else(|| reference["name"].as_str()))
                .collect::<Vec<_>>();
            view()
                .items_end()
                .gap(px(look::GAP_4))
                .child(bubble)
                .child((!refs.is_empty()).then(|| small(refs.join(" · "))))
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
                        move || drop(set_clipboard(copy.clone())),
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
            // The latest reply's suggestions, as chips: a click only fills
            // the box (docs/decisions/agents.md, Juanjose, 2026-11-16).
            if !next.is_empty() {
                let mut chips = row().flex_wrap().gap(px(look::GAP_4));
                for (i, suggestion) in next.into_iter().enumerate() {
                    let a = a.clone();
                    let picked = suggestion.clone();
                    chips = chips.child(pill(&suggestion, &format!("agent-next-{i}"), move || {
                        pick_next(&a, &picked)
                    }));
                }
                box_ = box_.child(chips);
            }
            box_.into_element()
        }
        Item::Note { text, .. } => small(text).into_element(),
        Item::Account { name, .. } => small(format!("Continued with {name}")).into_element(),
        Item::Error { text, .. } => {
            let mut contents = view().child(widgets::small(text, palette().err).select_text());
            if let Some(c) = a.current().filter(|c| chat::latest_usage_limit(&c.chart())) {
                for account in a.accounts.get().into_iter().filter(|account| {
                    account.kind == c.info.kind
                        && account.signed_in == Some(true)
                        && c.info.options.account.as_deref().unwrap_or(&c.info.kind) != account.id
                }) {
                    let label = format!("Continue with {}", account.name);
                    let wb = wb.clone();
                    contents = contents.child(button(&label, move || {
                        wb.agents.switch_account(&wb, account.clone())
                    }));
                }
            }
            contents.into_element()
        }
        Item::Thinking { .. } => small("Thinking…").into_element(),
        Item::Ask { .. } => view().into_element(),
        Item::Work {
            turn,
            parts,
            state,
            start_ms,
            end_ms,
            ..
        } => work(wb, turn, parts, state, start_ms, end_ms),
        Item::Made { plots, files, .. } => made_card(wb, plots, files),
    }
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
        .border_1()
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
            thumbs = thumbs.child(
                view()
                    .test_id("agent-made-plot")
                    .w(px(112.0))
                    .h(px(71.0))
                    .rounded(px(look::CONTROL_RADIUS))
                    .overflow_hidden()
                    .bg(look::both(0xFFFFFF, 0xFFFFFF))
                    .border_1()
                    .border_color(p.line)
                    .cursor_pointer()
                    .on_press(move || {
                        if let Some(run) = &run {
                            w.layout.reveal_middle();
                            w.side.plots.open_run(&w, run);
                        }
                    })
                    .child(
                        image(crate::workbench::data_url(&plot.mime, &plot.data))
                            .size_full()
                            .object_fit(ResizeMode::Contain),
                    ),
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
            .border_t_1()
            .border_t_color(p.line)
            .cursor_pointer()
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
) -> AnyElement {
    use chat::WorkState;
    let p = palette();
    let open_turns = wb.agents.open_turns;
    let open = {
        let turn = turn.clone();
        computed(move || !state.ended() || open_turns.with(|o| o.contains(&turn)))
    };
    // The time, once a second while the turn goes on.
    let now = signal(crate::workbench::now_ms());
    if !state.ended() {
        set_interval(std::time::Duration::from_secs(1), move || {
            now.set(crate::workbench::now_ms())
        });
    }
    let label = move || {
        let took = if state.ended() {
            start_ms.zip(end_ms).map(|(s, e)| e - s)
        } else {
            start_ms.map(|s| now.get() - s)
        };
        let took = took.map(crate::units::duration);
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
    };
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
        .child(dynamic(move || {
            icon(
                if open.get() {
                    "chevron.down"
                } else {
                    "chevron.right"
                },
                look::icon_small,
                p.muted,
            )
        }));
    let header = if state.ended() {
        header.cursor_pointer().on_press(move || {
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
                let mut list = view()
                    .test_id("agent-steps")
                    .gap(px(look::GAP_4 + 1.0))
                    .pl(px(look::GAP_2))
                    .fades_in();
                for line in chat::story::lines(&parts, untracked(|| now.get())) {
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
        Mark::Running => view()
            .size(move || px(look::icon_small()))
            .m(px(1.0))
            .rounded_full()
            .border(px(1.5))
            .border_color(p.ink(14.0))
            .border_t_color(p.muted)
            .animate_spin()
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
        .child(
            text(words)
                .text_size(move || px(look::small()))
                .text_color(p.text),
        );
    if let Some(counts) = change_counts(wb, &changes, look::GAP_4, false) {
        words_row = words_row.child(counts);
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
                    crate::units::duration(took)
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
                .cursor_pointer()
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
    let mut detail = popup().test_id("agent-step-detail");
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

/// A reply's suggestion, picked: it fills the box and sends nothing.
pub(super) fn pick_next(a: &Agents, suggestion: &str) {
    a.update_draft(|draft| draft.text = suggestion.to_owned());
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
                    copy.on_select(move || drop(set_clipboard(value.clone()))),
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
        let root = format!("{}/", project.trim_end_matches('/'));
        let path = path
            .strip_prefix(&root)
            .unwrap_or(path)
            .split('#')
            .next()
            .unwrap_or_default();
        if !path.is_empty()
            && !path.starts_with(['/', '~'])
            && !path.split('/').any(|part| part == "..")
        {
            wb.open_file(path.to_owned());
        }
    }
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
    let mut controls = row().flex_wrap();
    let mut answers = Vec::new();
    for question in caption.questions {
        let picked = signal(Vec::<String>::new());
        let other = signal(String::new());
        let multi = question.multi_select;
        let mut choices = view()
            .gap(px(look::GAP_4))
            .child(heading(&question.question));
        if let Some(header) = question.header {
            choices = choices.child(small(header));
        }
        if multi {
            choices = choices.child(small("Pick any that apply"));
        }
        for (name, detail) in question.options {
            let value = name.clone();
            let pick = {
                let name = name.clone();
                move || {
                    picked.update(|options| {
                        if !multi {
                            options.clear();
                        }
                        if let Some(i) = options.iter().position(|old| old == &name) {
                            options.remove(i);
                        } else {
                            options.push(name.clone());
                        }
                    });
                }
            };
            choices = choices.child(
                view()
                    .gap(px(look::GAP_4))
                    .child(
                        widgets::enabled(button(&name, pick), can_answer).style_when(
                            move || picked.with(|options| options.contains(&value)),
                            |s| s.bg(palette().ink(look::MENU_TINT)),
                        ),
                    )
                    .child(detail.map(small)),
            );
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
                    let mut parts = picked.get();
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
            let action = widgets::button("Answer", None, Kind::Primary, Size::Card)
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
        }
        .into(),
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
            }
            .into(),
            json!({"behavior":"allow","scope":"chat"}),
        ));
    }
    if !plan && can_remember("project") {
        choices.push((
            "For this project".into(),
            json!({"behavior":"allow","scope":"project"}),
        ));
    }
    choices.push(if plan {
        ("Keep planning".into(), json!({"behavior":"deny","message":"The user wants to keep planning. Ask them what to change in the plan."}))
    } else {
        ("Deny".into(), json!({"behavior":"deny"}))
    });
    if let Some(options) = &ask.options {
        choices = options
            .iter()
            .map(|o| (o.name.clone(), o.answer()))
            .collect();
    }
    for (label, answer) in choices {
        let send = send.clone();
        controls = controls.child(widgets::enabled(
            button(&label, move || send(answer.clone())),
            can_answer,
        ));
    }
    contents.child(controls).into_element()
}

fn message_box(wb: &Workbench) -> AnyElement {
    let selected = wb.agents.selected;
    let workbench = wb.clone();
    // Key the editor by conversation so clicking a different history row
    // restores that conversation's draft and resets its own undo history.
    each(
        move || vec![selected.get()],
        |id| id.clone(),
        move |_, _| {
            let line = workbench.clone();
            view()
                .flex_none()
                .child(composer_box(&workbench))
                .child(dynamic(move || allowance_line(&line)))
        },
    )
    .into_element()
}

/// One quiet line under the box (Juanjose, 2026-11-26; idea B): what is left
/// of the conversation's account limit closest to running out and when it
/// resets, amber under 30% left and red under 10%; a click opens Welcome →
/// Usage. It reads what the agent reported while it ran, else the last
/// check saved on the device (with its age), and asks nothing.
fn allowance_line(wb: &Workbench) -> Option<View> {
    let a = &wb.agents;
    let c = a.current();
    let kind = a.provider();
    let options = a.options(c.as_ref());
    let account = options
        .account
        .clone()
        .or_else(|| crate::settings::agent_account(&wb.host, &kind))
        .unwrap_or_else(|| kind.clone());
    let status = c
        .as_ref()
        .and_then(|c| c.info.agent.as_ref())
        .map(|agent| agent["status"].clone());
    let saved = a.accounts.with(|all| {
        all.iter()
            .find(|account_| account_.id == account)
            .and_then(|account_| account_.usage.clone())
    });
    // The line counts down, and goes once its window resets: it is made
    // again every 30 seconds.
    let now = signal(crate::workbench::now_ms());
    set_interval(std::time::Duration::from_secs(30), move || {
        now.set(crate::workbench::now_ms())
    });
    let at = now.get();
    let running = c.as_ref().is_some_and(|c| c.info.running);
    let found = super::allowance::allowance(status.as_ref(), running, saved.as_ref(), at)?;
    let p = palette();
    let color = match found.level() {
        super::allowance::Level::Quiet => p.muted,
        super::allowance::Level::Low => p.warn,
        super::allowance::Level::Critical => p.err,
    };
    let left = found.left;
    Some(
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .px(px(look::GAP_12))
            .pb(px(look::GAP_8))
            .cursor_pointer()
            .test_id("agent-allowance")
            .role(AccessibilityRole::Button)
            .label("Plan limits on Welcome → Usage")
            .on_press(|| welcome::show_page(welcome::Page::Usage))
            .child(
                view()
                    .w(px(48.0))
                    .h(px(look::GAP_4))
                    .rounded_full()
                    .flex_none()
                    .overflow_hidden()
                    .bg(p.ink(look::BUTTON_HOVER))
                    .child(
                        view()
                            .h_full()
                            .rounded_full()
                            .w(relative(left / 100.0))
                            .bg(color),
                    ),
            )
            .child(
                text(found.words(at))
                    .tabular_nums()
                    .number_of_lines(1)
                    .min_w(px(0.0))
                    .text_size(move || px(look::small()))
                    .text_color(color),
            ),
    )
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
        .mx(px(look::GAP_6))
        .mb(px(look::GAP_6))
        .border_1()
        // A slightly stronger neutral edge, the accent while typing in it
        // (docs/decisions/editor-and-kernels.md, Juanjose, 2026-11-16).
        .border_color(palette().ink(24.0))
        .focus_within(|s| s.border_color(palette().accent_a(0.6)))
        .rounded(px(look::RADIUS))
        .child(grip)
        .child(dynamic(move || {
            let refs = chips.draft().refs;
            if refs.is_empty() {
                return None;
            }
            let mut refs_row = row().flex_wrap().p(px(look::GAP_6));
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
            // The text with the box's own room above and at its sides, as
            // drawn (`plan-page.html`'s `.ct`: 8 points, a 44-point least).
            view()
                .relative()
                .flex_col()
                .pt(px(look::GAP_8))
                .px(px(look::GAP_8))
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
                .child(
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
                        .editable(move || {
                            !turned_off(&style_wb.agents.provider())
                                && !style_wb.agents.command_line.get()
                        })
                        .on_change(move |_: &RichEditorChange| composer_changed(&typed, reference))
                        .on_selection_change(move |_: &RichEditorSelection| {
                            composer_changed(&moved, reference)
                        })
                        .on_paste_files(move |event: &RichEditorPastedFiles| {
                            for file in &event.files {
                                paste_wb.agents.paste(&paste_wb, file);
                            }
                        }),
                )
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
        .child(dynamic(move || composer_actions(&actions_wb, reference)))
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
        if let Some(Menu::Mention { typed, .. }) = menu {
            close_mention(a, reference, typed);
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

fn composer_actions(wb: &Workbench, reference: ComponentRef<RichEditor>) -> View {
    let a = &wb.agents;
    let c = a.current();
    let kind = a.provider();
    let options = a.options(c.as_ref());
    let models = a.available_models(&kind, options.model.as_deref());
    let model = selected_model(&models, options.model.as_deref());
    let mode = composer::mode(&kind, options.permission.as_deref());
    let status = c
        .as_ref()
        .and_then(|c| c.info.agent.as_ref())
        .map(|json| &json["status"]);
    let percent = status.and_then(context_percent);
    let on = !turned_off(&kind) && !a.command_line.get();
    let pending = a.pending.get();
    let active = c.as_ref().is_some_and(Conversation::active);
    // One row, as today's app: +, the mode and Code File at the left; the
    // ring, the model and send at the right; the model's name shortens
    // first when the pane is narrow.
    let mut actions = row().p(px(look::GAP_4));
    let mention_wb = wb.clone();
    let add = icon_button("add", "Add context", "agent-add", move || {
        let a = &mention_wb.agents;
        if let Some(Menu::Mention { typed, .. }) = a.menu.get_untracked() {
            close_mention(a, reference, typed);
        } else {
            a.mention(&mention_wb, '@', String::new(), false);
        }
    });
    actions = actions.child(widgets::enabled(add, on));
    if let Some(mode) = mode {
        actions = actions.child(pill(mode.label, "agent-mode", toggle(a, Menu::Mode)));
    }
    let console = options.code.as_deref() == Some("console");
    let code_wb = wb.clone();
    // Explore has no editor to put code in.
    if wb.with_quick_untracked(|_| ()).is_none() {
        actions = actions.child(pill(
            if console { "Console" } else { "Code File" },
            "agent-code-target",
            move || {
                let a = &code_wb.agents;
                let code = if console { "file" } else { "console" };
                a.set_choice(
                    &code_wb,
                    a.current(),
                    |o| o.code = (!console).then(|| code.into()),
                    json!({"code":code}),
                );
            },
        ));
    }
    // How full the conversation is, once the agent has said: a ring drawn
    // to the amount and the percentage (Juanjose, 2026-11-16), with the pills
    // at the left (Juanjose, 2026-11-26).
    if let Some(percent) = percent {
        actions = actions.child(
            look::capsule(look::control_row())
                .px(px(look::GAP_6))
                .gap(px(look::GAP_4))
                .flex_shrink_0()
                .cursor_pointer()
                .role(AccessibilityRole::Button)
                .label("Context")
                .test_id("agent-context")
                .hover(|s| s.bg(palette().ink(look::ROW_HOVER)))
                .child(super::context_panel::ring(percent))
                .child(
                    small(format!("{percent:.0}%"))
                        .tabular_nums()
                        .text_color(palette().muted),
                )
                .on_press(toggle(a, Menu::Context)),
        );
    }
    actions = actions.child(view().flex_1().min_w(px(0.0)));
    // The model: the agent's mark, its name and the effort as small bars
    // (Juanjose, 2026-11-26; idea B).
    let model_wb = wb.clone();
    let tab = kind.clone();
    let mut model_pill = look::capsule(look::control_row())
        .px(px(look::GAP_6))
        .gap(px(look::GAP_4))
        .cursor_pointer()
        .role(AccessibilityRole::Button)
        .label("Model and effort")
        .test_id("agent-model")
        .min_w(px(0.0))
        .hover(|s| s.bg(palette().ink(look::ROW_HOVER)))
        .child(agent_mark(&kind, look::icon_small, palette().text))
        .child(
            small(composer::short_model(&model.label))
                .text_color(palette().text)
                .number_of_lines(1)
                .min_w(px(0.0)),
        );
    if let Some((level, levels)) = effort_level(&models, &model, &options) {
        model_pill = model_pill.child(effort_ticks(level, levels));
    }
    actions = actions.child(model_pill.on_press(move || {
        let a = &model_wb.agents;
        let opening = a.menu.get_untracked() != Some(Menu::Models);
        if opening {
            a.model_tab.set(tab.clone());
            a.load_models(&model_wb, &tab);
        }
        a.menu.set(opening.then_some(Menu::Models));
    }));
    let send_wb = wb.clone();
    let ready = on
        && !pending
        && (active || {
            let draft = a.draft();
            !draft.text.trim().is_empty() || !draft.refs.is_empty()
        });
    actions = actions.child(send_button(active, ready, move || {
        let a = &send_wb.agents;
        if let Some(c) = a.current().filter(Conversation::active) {
            a.stop(&send_wb, &c);
        } else {
            a.send(&send_wb);
        }
    }));
    let mut body = view().child(actions);
    if !on {
        return body.child(small(
            "This agent is off. Older conversations can still be read.",
        ));
    }
    if let Some(info) = a
        .installed
        .with(|all| all.iter().find(|agent| agent.kind == kind).cloned())
        && info.path.is_none()
    {
        body = body.child(
            view()
                .px(px(look::GAP_8))
                .pb(px(look::GAP_4))
                .child(small(format!(
                    "{} is not installed on this device.",
                    info.name
                )))
                .child(button("Open Agents", || {
                    welcome::show_page(welcome::Page::Accounts)
                })),
        );
    }
    body
}

/// The effort chosen and how many levels the agent has, for the model
/// pill's bars (the same levels as the effort bar).
fn effort_level(
    models: &composer::Models,
    model: &composer::ModelChoice,
    options: &sandhill_proto::AgentOptions,
) -> Option<(usize, usize)> {
    let chosen = models
        .variant_effort(model.id.as_deref())
        .or(options.effort.as_deref())
        .unwrap_or(&models.recommended)
        .to_string();
    let levels = models.efforts.len();
    (levels > 0).then(|| {
        let at = models
            .efforts
            .iter()
            .position(|level| *level == chosen)
            .unwrap_or(0);
        (at, levels)
    })
}

/// The effort as small rising bars, those up to `level` filled.
fn effort_ticks(level: usize, levels: usize) -> View {
    let p = palette();
    let mut ticks = view()
        .flex_row()
        .items_end()
        .gap(px(look::GAP_2))
        .h(px(11.0))
        .ml(px(look::GAP_2))
        .flex_none()
        .test_id("agent-effort-ticks");
    for i in 0..levels {
        let height = 5.0 + 6.0 * i as f32 / (levels.max(2) - 1) as f32;
        ticks = ticks.child(
            view()
                .w(px(3.0))
                .h(px(height.round()))
                .rounded(px(1.0))
                .bg(if i <= level { p.muted } else { p.faint }),
        );
    }
    ticks
}

/// The round send button (Juanjose, 2026-11-26; idea B): filled with the
/// accent once there is something to send, faint while the box is empty,
/// a round stop while the agent works.
fn send_button(active: bool, ready: bool, press: impl Fn() + 'static) -> View {
    let p = palette();
    let b = view()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_none()
        .size(move || px(look::control_card()))
        .rounded_full()
        .ml(px(look::GAP_2))
        .test_id("agent-send")
        .role(AccessibilityRole::Button)
        .label(if active { "Stop" } else { "Send" })
        .tooltip(look::tip(if active { "Stop" } else { "Send" }));
    let b = if active {
        b.bg(p.text).child(icon("stop", look::icon_small, p.bg))
    } else if ready {
        b.bg(p.accent)
            .child(icon("arrow.up", look::icon, look::primary_text()))
    } else {
        b.bg(p.cap_bg).child(icon("arrow.up", look::icon, p.faint))
    };
    if ready {
        b.cursor_pointer().on_press(press)
    } else {
        // Faint, not faded: it takes no presses.
        b.disabled(true)
    }
}

fn composer_popup(
    wb: &Workbench,
    reference: ComponentRef<RichEditor>,
    anchor: ElementRef,
    frame: Signal<Bounds<Points>>,
) -> Option<Overlay> {
    let a = &wb.agents;
    let menu = a.menu.get()?;
    let width = match menu {
        Menu::Models => 380.0,
        Menu::Context => 360.0,
        _ => frame.get().size.width.0.max(190.0),
    };
    // Each in a scope of its own, so a press inside doesn't build the popup
    // again (it would open again); the @ and # list follows typing, so it
    // never moves.
    let follows_typing = matches!(menu, Menu::Mention { .. });
    let own = |make: fn(&Workbench) -> AnyElement| {
        let wb = wb.clone();
        dynamic(move || make(&wb)).into_element()
    };
    let contents = match menu {
        Menu::Models => own(model_popup),
        Menu::Mode => own(mode_popup),
        Menu::Context => own(context_popup),
        Menu::Account => own(account_popup),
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
            .align(Align::End)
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
                    .w(px(width))
                    .when(!follows_typing, |v| v.pops_in())
                    .child(contents),
            ),
    )
}

fn mode_popup(wb: &Workbench) -> AnyElement {
    let kind = wb.agents.provider();
    let mut contents = view().child(heading("Mode"));
    for mode in composer::modes(&kind) {
        let wb = wb.clone();
        contents = contents.child(
            widgets::menu_item(mode.icon, mode.label, true, move || {
                let a = &wb.agents;
                a.set_choice(
                    &wb,
                    a.current(),
                    |o| o.permission = Some(mode.permission.into()),
                    json!({"permission":mode.permission}),
                );
            })
            .tooltip(look::tip(mode.detail)),
        );
    }
    contents.into_element()
}

fn model_popup(wb: &Workbench) -> AnyElement {
    let a = &wb.agents;
    let active = a.model_tab.get();
    let current = a.current();
    let kind = a.provider();
    let options = a.options(current.as_ref());
    let mut rail = view().w(px(32.0)).flex_none().gap(px(look::GAP_4));
    let w = wb.clone();
    rail = rail.child(icon_button(
        "star",
        "Favourites",
        "model-favourites",
        move || w.agents.model_tab.set("favourites".into()),
    ));
    for provider in KINDS.iter().filter(|k| !turned_off(k.kind)) {
        let wb = wb.clone();
        let picked = active == provider.kind;
        let state = provider.kind;
        rail = rail.child(
            view()
                .size(move || px(look::control_row()))
                .items_center()
                .justify_center()
                .rounded(px(look::CONTROL_RADIUS))
                .role(AccessibilityRole::Button)
                .cursor_pointer()
                .label(provider.name)
                .tooltip(look::tip(provider.name))
                .test_id(&format!("model-{}", provider.kind))
                .child(agent_mark(provider.kind, look::icon, palette().text))
                .on_press(move || {
                    wb.agents.model_tab.set(state.into());
                    wb.agents.load_models(&wb, state);
                })
                .style_when(move || picked, |s| s.bg(palette().ink(look::ROW_HOVER))),
        );
    }
    let favourites = a.favourites.get();
    let mut list = view().w_full().gap(px(look::GAP_4));
    let chosen = if active == "favourites" {
        kind.clone()
    } else {
        active.clone()
    };
    let offers = a.available_models(&chosen, options.model.as_deref());
    let candidates: Vec<_> = if active == "favourites" {
        favourites
            .iter()
            .filter_map(|key| key.split_once(':'))
            .filter(|(kind, _)| !turned_off(kind))
            .map(|(kind, id)| {
                (
                    kind.to_owned(),
                    a.available_models(kind, Some(id)).choice(id),
                )
            })
            .collect()
    } else {
        offers
            .models
            .iter()
            .cloned()
            .map(|model| (chosen.clone(), model))
            .collect()
    };
    if candidates.is_empty() {
        list = list.child(small("No models to show."));
    }
    for (provider, model) in candidates {
        let usable =
            current.as_ref().is_none_or(|c| c.info.kind == provider) && !turned_off(&provider);
        let fav_key = model.id.as_ref().map(|id| format!("{provider}:{id}"));
        let starred = fav_key.as_ref().is_some_and(|key| favourites.contains(key));
        let title = model.label.clone();
        let choose = wb.clone();
        let checked = provider == kind
            && offers.same_model(
                model.id.as_deref(),
                selected_model(&offers, options.model.as_deref())
                    .id
                    .as_deref(),
            );
        list = list.child(
            row()
                .child(widgets::enabled(
                    menu_row(&title, move || {
                        choose
                            .agents
                            .choose_model(&choose, provider.clone(), model.clone())
                    })
                    .flex_1()
                    .test_id("agent-model-option"),
                    usable,
                ))
                // Picked neutrally: the check in the text colour.
                .child(checked.then(|| icon("check", look::icon, palette().text)))
                .child(fav_key.map(|key| {
                    let favourites = a.favourites;
                    // A favourite's star fills, in the text colour (it never
                    // filled, and showed a wash instead).
                    look::picked_icon_button(
                        if starred { "star.filled" } else { "star" },
                        false,
                        move || starred,
                    )
                    .label(
                        if starred {
                            "Remove from favourites"
                        } else {
                            "Add to favourites"
                        }
                        .to_owned(),
                    )
                    .test_id("agent-toggle-favourite")
                    .tooltip(look::tip(if starred {
                        "Remove from favourites"
                    } else {
                        "Add to favourites"
                    }))
                    .on_press(move || {
                        favourites.update(|list| {
                            if let Some(index) = list.iter().position(|item| item == &key) {
                                list.remove(index);
                            } else {
                                list.push(key.clone());
                            }
                            crate::settings::set_agent_favourites(list);
                        });
                    })
                })),
        );
    }
    let effort =
        (active == "favourites" || active == kind).then(|| effort_bar(wb, &kind, &offers, current));
    view()
        .flex_row()
        .h(px(346.0))
        .gap(px(look::GAP_6))
        .child(rail)
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(look::GAP_6))
                .child(scroll().flex_1().min_h(px(0.0)).child(list))
                .child(effort)
                .child(pill("Accounts…", "agent-account", toggle(a, Menu::Account))),
        )
        .into_element()
}

fn selected_model(models: &composer::Models, id: Option<&str>) -> composer::ModelChoice {
    id.map_or_else(
        || {
            models
                .models
                .get(models.start)
                .cloned()
                .unwrap_or(composer::ModelChoice {
                    id: None,
                    label: "Default".into(),
                })
        },
        |id| models.choice(id),
    )
}

fn effort_bar(
    wb: &Workbench,
    kind: &str,
    models: &composer::Models,
    conversation: Option<Conversation>,
) -> View {
    let options = wb.agents.options(conversation.as_ref());
    let model = selected_model(models, options.model.as_deref());
    // The effort chosen (by the model picked, or as a choice of its own),
    // apart from the one only shown by default.
    let chosen = models
        .variant_effort(model.id.as_deref())
        .or(options.effort.as_deref())
        .map(str::to_string);
    let effort = chosen.as_deref().unwrap_or(&models.recommended);
    let levels = models.efforts.len();
    let selected = models
        .efforts
        .iter()
        .position(|level| level == effort)
        .unwrap_or(0);
    let fraction = (selected + 1) as f32 / levels.max(1) as f32;
    let mut bar = look::capsule(look::control_card())
        .w_full()
        .relative()
        .group()
        .test_id("agent-effort-bar");
    let Some(level) = models.efforts.get(selected) else {
        return bar.child(small("Set by the agent"));
    };
    let warm = levels > 1 && selected + 1 == levels;
    let p = palette();
    let color = if warm { p.warn } else { p.accent };
    let glow = BoxShadow {
        offset_x: px(0.0),
        offset_y: px(0.0),
        blur: px(12.0),
        spread: px(0.0),
        color: color.light.alpha(0.45).into(),
        inset: false,
    };
    let dark_glow = BoxShadow {
        color: color.dark.alpha(0.45).into(),
        ..glow
    };
    let mut fill = view()
        .absolute()
        .inset_0()
        .pointer_events(nsh_core::PointerEvents::None)
        .rounded(px(look::CONTROL_RADIUS))
        .bg(color)
        .transform_origin(
            nsh_core::TransformOrigin::parse("left center").expect("fixed bar origin"),
        )
        .group_hover(|s| s.shadow([glow]))
        .group_active(|s| s.shadow([glow]))
        .dark(|s| {
            s.group_hover(|s| s.shadow([dark_glow]))
                .group_active(|s| s.shadow([dark_glow]))
        })
        .child(
            view()
                .absolute()
                .top(px(look::GAP_6))
                .bottom(px(look::GAP_6))
                .right(px(look::GAP_4))
                .w(px(2.0))
                .rounded_full()
                .bg(look::primary_text()),
        );
    if wb.agents.effort_target.get() == fraction {
        fill = fill.bind_transform(nsh_core::TransformKind::ScaleX, &wb.agents.effort_fill);
    } else {
        fill = fill.scale_x(fraction);
    }
    for i in selected + 1..levels {
        bar = bar.child(
            view()
                .absolute()
                .left(relative(i as f32 / levels as f32))
                .top(px(look::GAP_6))
                .bottom(px(look::GAP_6))
                .w(px(1.0))
                .bg(p.faint)
                .pointer_events(nsh_core::PointerEvents::None),
        );
    }
    bar = bar.child(fill).child(
        view()
            .absolute()
            .inset_0()
            .justify_center()
            .pl(px(look::GAP_8))
            .pointer_events(nsh_core::PointerEvents::None)
            .child(
                widgets::small(composer::effort_name(level), look::primary_text())
                    .number_of_lines(1),
            ),
    );
    for (i, level) in models.efforts.iter().enumerate() {
        let wb = wb.clone();
        let level = level.clone();
        let kind = kind.to_owned();
        let current = conversation.clone();
        let variant = models.effort_model(model.id.as_deref(), &level);
        let label = composer::effort_name(&level);
        let chosen = chosen.clone();
        let select = move || {
            if !effort_press_counts(chosen.as_deref(), &level) || turned_off(&kind) {
                return;
            }
            let target = (i + 1) as f32 / levels as f32;
            let fill = wb.agents.effort_fill;
            if reduce_motion() {
                fill.set(target);
            } else {
                if wb.agents.effort_target.get_untracked() != fraction {
                    fill.set(fraction);
                }
                drop(fill.spring(
                    target,
                    Spring {
                        stiffness: 420.0,
                        damping: 37.0,
                        ..Spring::default()
                    },
                ));
            }
            wb.agents.effort_target.set(target);
            let model = variant.as_ref().and_then(|m| m.id.clone());
            let effort = variant.is_none().then(|| level.clone());
            let mut command = json!({"effort":effort});
            if model.is_some() {
                command["model"] = json!(model);
            }
            wb.agents.set_choice(
                &wb,
                current.clone(),
                |options| {
                    if model.is_some() {
                        options.model = model.clone();
                    }
                    options.effort = effort.clone();
                },
                command,
            );
            wb.agents.menu.set(Some(Menu::Models));
        };
        let drag = select.clone();
        bar = bar.child(
            view()
                .h_full()
                .flex_1()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .label(label.clone())
                .role(AccessibilityRole::Button)
                .tooltip(look::tip(&label))
                .test_id("agent-effort")
                .on_mouse_move(move |event: &nsh_core::MouseEvent| {
                    if event.pressed_button == Some(nsh_core::MouseButton::Left) {
                        drag();
                    }
                })
                .on_press(select),
        );
    }
    bar
}

/// Whether pressing effort `level` changes anything: only when it isn't
/// the effort already chosen. The one shown without a choice (the agent's
/// recommended, or the first level while the model list is still loading)
/// doesn't count, so pressing it records it: before, pressing "Low" while
/// the list loaded did nothing, and "Medium" showed once it arrived.
fn effort_press_counts(chosen: Option<&str>, level: &str) -> bool {
    chosen != Some(level)
}

fn context_percent(status: &Value) -> Option<f64> {
    super::context_panel::percent(status)
}

fn context_popup(wb: &Workbench) -> AnyElement {
    if super::context_panel::has_panel(&wb.agents.provider()) {
        super::context_panel::panel(wb)
    } else {
        super::context_panel::plain(wb)
    }
}

fn account_popup(wb: &Workbench) -> AnyElement {
    let a = &wb.agents;
    let kind = a.provider();
    let current = a.current();
    let mut body = view().gap(px(look::GAP_4)).child(heading("Accounts"));
    let options = a.options(current.as_ref());
    for account in a
        .accounts
        .get()
        .into_iter()
        .filter(|account| account.kind == kind && !turned_off(&account.kind))
    {
        let selected = options.account.as_deref().unwrap_or(&kind) == account.id;
        let line = format!("{}{}", account.name, if selected { " ✓" } else { "" });
        let wb = wb.clone();
        let is_current = current.is_some();
        let signed_in = account.signed_in;
        body = body.child(widgets::enabled(
            menu_row(&line, move || {
                let a = &wb.agents;
                if is_current {
                    a.switch_account(&wb, account.clone());
                } else {
                    a.new_options
                        .update(|options| options.account = Some(account.id.clone()));
                    a.menu.set(None);
                }
            }),
            signed_in != Some(false),
        ));
    }
    body.child(button("Manage accounts…", || {
        welcome::show_page(welcome::Page::Accounts)
    }))
    .into_element()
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
        body = body.child(heading(&group));
        for item in items {
            let picked = index == active;
            index += 1;
            let label = item.name().to_owned();
            let tip = item.detail.clone();
            let wb = wb.clone();
            let mut button = menu_row(&label, move || {
                close_mention(&wb.agents, reference, typed);
                wb.agents.pick_mention(&wb, item.clone(), sign);
                if let Some(api) = reference.api::<RichEditorApi>() {
                    api.focus();
                }
            })
            .test_id("agent-mention-item")
            .style_when(move || picked, |s| s.bg(palette().ink(look::MENU_TINT)));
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
    if sign == '@' {
        for (title, sign) in [("Notebook cells…", '#'), ("Commands and skills…", '/')] {
            let wb = wb.clone();
            body = body.child(menu_row(title, move || {
                close_mention(&wb.agents, reference, typed);
                wb.agents.mention(&wb, sign, String::new(), false);
            }));
        }
    }
    scroll().max_h(px(280.0)).child(body).into_element()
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
fn popup() -> View {
    view()
        .p(px(look::GAP_6))
        .gap(px(look::GAP_4))
        .rounded(px(look::RADIUS))
        .border_1()
        .border_color(palette().line)
        .bg(palette().bg)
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
        .cursor_pointer()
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
fn pill(label: &str, id: &str, press: impl Fn() + 'static) -> View {
    look::capsule(look::control_row())
        .px(px(look::GAP_6))
        .child(small(label))
        .test_id(id)
        .label(label.to_owned())
        .role(AccessibilityRole::Button)
        .cursor_pointer()
        .hover(|s| s.bg(palette().ink(look::ROW_HOVER)))
        .on_press(press)
}
fn chip(label: &str) -> View {
    look::capsule(look::tab_track())
        .px(px(look::GAP_6))
        .gap(px(look::GAP_4))
        .child(small(label))
}

#[cfg(test)]
mod effort_tests {
    use super::effort_press_counts;

    #[test]
    fn a_press_counts_unless_that_effort_is_already_chosen() {
        // Nothing chosen yet (the list still loading shows its first level):
        // pressing the level shown records it.
        assert!(effort_press_counts(None, "low"));
        assert!(effort_press_counts(Some("medium"), "low"));
        assert!(!effort_press_counts(Some("low"), "low"));
    }
}
