//! Project conversations. sandhilld owns the processes, chat history and
//! live-kernel tools; the pane sends choices and follows terminal events.

pub mod chat;
pub mod checks;
pub mod composer;
mod edits;
mod mentions;
mod terminal;
mod view;

use nsh_core::prelude::*;
use sandhill_proto::{
    AgentAccount, AgentInfo, AgentOptions, Call, SessionInfo, TerminalEvent, TerminalInfo,
    TerminalSubscribed,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

use crate::{settings, workbench::Workbench};
use composer::{Mention, ModelChoice, Models};

pub use edits::ask_cell;
pub(crate) use edits::{on_request, watch_focus};
pub(crate) use terminal::AgentTerminal;
pub use view::pane;

pub struct Kind {
    pub kind: &'static str,
    pub name: &'static str,
    pub plan: &'static str,
    pub placeholder: &'static str,
}

pub const KINDS: &[Kind] = &[
    Kind {
        kind: "antigravity",
        name: "Antigravity",
        plan: "agy headless · your Google sign-in",
        placeholder: "Ask Antigravity…",
    },
    Kind {
        kind: "claude",
        name: "Claude Code",
        plan: "Terminal · your Claude plan",
        placeholder: "Ask Claude…",
    },
    Kind {
        kind: "codex",
        name: "Codex",
        plan: "Codex app-server · your ChatGPT plan",
        placeholder: "Ask Codex…",
    },
    Kind {
        kind: "omp",
        name: "Oh My Pi",
        plan: "omp acp · your own model accounts",
        placeholder: "Ask Oh My Pi…",
    },
    Kind {
        kind: "openscience",
        name: "OpenScience",
        plan: "OpenScience · your configured models",
        placeholder: "Ask OpenScience…",
    },
    Kind {
        kind: "pi",
        name: "pi",
        plan: "pi RPC · your own model accounts",
        placeholder: "Ask pi…",
    },
    Kind {
        kind: "posit",
        name: "Posit Assistant",
        plan: "pa in a terminal · your Posit Assistant providers",
        placeholder: "Ask Posit Assistant…",
    },
];

pub fn kind_of(kind: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|k| k.kind == kind)
}

pub fn turned_off(kind: &str) -> bool {
    sandhill_proto::agent_paused(kind) || settings::agents_off().contains(kind)
}

pub fn drives_chat(kind: &str) -> bool {
    matches!(kind, "codex" | "antigravity" | "openscience" | "omp" | "pi")
}

fn default_kind() -> String {
    ["codex", "claude"]
        .into_iter()
        .find(|k| !turned_off(k))
        .unwrap_or("codex")
        .into()
}

fn mark(kind: &str) -> String {
    format!("agent.{kind}")
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Draft {
    text: String,
    refs: Vec<Value>,
}

#[derive(Clone, Debug, PartialEq)]
enum Menu {
    Models,
    Mode,
    Context,
    Account,
    History,
    Actions,
    Mention {
        sign: char,
        query: String,
        typed: bool,
        active: usize,
    },
}

#[derive(Clone, PartialEq)]
struct Conversation {
    info: TerminalInfo,
    entries: BTreeMap<u64, chat::Entry>,
    screen: Option<AgentTerminal>,
}

impl Conversation {
    fn active(&self) -> bool {
        self.info.running
            && self
                .info
                .agent
                .as_ref()
                .is_some_and(|a| a["state"] == "busy")
    }

    fn chart(&self) -> chat::Chat {
        chat::build(
            &self.entries.values().cloned().collect::<Vec<_>>(),
            self.active(),
        )
    }

    fn name(&self) -> String {
        self.info
            .name
            .clone()
            .or_else(|| {
                self.entries.values().find_map(|entry| {
                    (entry.event["kind"] == "prompt")
                        .then(|| entry.event["text"].as_str())
                        .flatten()
                        .map(chat::title_of)
                })
            })
            .unwrap_or_else(|| self.info.title.clone())
    }
}

#[derive(Clone, PartialEq)]
pub struct Agents {
    generation: Signal<u64>,
    conversations: Signal<Vec<Conversation>>,
    selected: Signal<Option<String>>,
    drafts: Signal<HashMap<Option<String>, Draft>>,
    kind: Signal<String>,
    new_options: Signal<AgentOptions>,
    choices: Signal<HashMap<String, AgentOptions>>,
    installed: Signal<Vec<AgentInfo>>,
    accounts: Signal<Vec<AgentAccount>>,
    models: Signal<HashMap<String, Vec<Value>>>,
    sessions: Signal<Vec<SessionInfo>>,
    problem: Signal<Option<String>>,
    pending: Signal<bool>,
    menu: Signal<Option<Menu>>,
    model_tab: Signal<String>,
    mentions: Signal<Option<Vec<Mention>>>,
    mention_request: Signal<u64>,
    command_line: Signal<bool>,
    confirm_remove: Signal<bool>,
    rename: Signal<Option<String>>,
    favourites: Signal<Vec<String>>,
    scroll: ElementRef,
    #[allow(clippy::type_complexity)]
    recall: Signal<Option<(usize, String)>>,
    pub(crate) focus_report: Signal<Option<sandhill_proto::Focus>>,
}

impl Default for Agents {
    fn default() -> Self {
        Self {
            generation: signal(0),
            conversations: signal(Vec::new()),
            selected: signal(None),
            drafts: signal(HashMap::new()),
            kind: signal(default_kind()),
            new_options: signal(AgentOptions::default()),
            choices: signal(HashMap::new()),
            installed: signal(Vec::new()),
            accounts: signal(Vec::new()),
            models: signal(HashMap::new()),
            sessions: signal(Vec::new()),
            problem: signal(None),
            pending: signal(false),
            menu: signal(None),
            model_tab: signal(String::new()),
            mentions: signal(None),
            mention_request: signal(0),
            command_line: signal(false),
            confirm_remove: signal(false),
            rename: signal(None),
            favourites: signal(settings::agent_favourites()),
            scroll: element_ref(),
            recall: signal(None),
            focus_report: signal(None),
        }
    }
}

impl Agents {
    pub fn opened(&self, wb: &Workbench) {
        let Some(daemon) = wb.daemon() else { return };
        let Some(project) = wb.project_path() else {
            return;
        };
        let generation = self.generation.get_untracked() + 1;
        for past in self.conversations.get_untracked() {
            let _reply = daemon.call_in_order::<Value>(Call::UnsubscribeTerminal {
                terminal: past.info.id,
            });
        }
        batch(|| {
            self.generation.set(generation);
            self.conversations.set(Vec::new());
            self.drafts.set(HashMap::new());
            self.choices.set(HashMap::new());
            self.sessions.set(Vec::new());
            self.installed.set(Vec::new());
            self.accounts.set(Vec::new());
            self.models.set(HashMap::new());
            self.focus_report.set(None);
            self.new_options.set(AgentOptions::default());
            self.kind.set(default_kind());
            self.pending.set(false);
            self.select(None);
        });
        let list = daemon.call::<Vec<TerminalInfo>>(Call::ListTerminals);
        let this = self.clone();
        let load = wb.clone();
        wb.task(async move {
            match list.await {
                Ok(list) if this.generation.get_untracked() == generation => {
                    for info in list.into_iter().filter(|t| {
                        t.project.as_deref() == Some(&project) && kind_of(&t.kind).is_some()
                    }) {
                        this.follow(&load, info);
                    }
                }
                Err(err) if this.generation.get_untracked() == generation => this
                    .problem
                    .set(Some(format!("Could not open conversations: {err:#}"))),
                _ => {}
            }
        });
        self.catalogue(wb);
    }

    pub fn catalogue(&self, wb: &Workbench) {
        let Some(daemon) = wb.daemon() else { return };
        let generation = self.generation.get_untracked();
        let devices = daemon.call::<Vec<AgentInfo>>(Call::ListAgents);
        let accounts = daemon.call::<Vec<AgentAccount>>(Call::ListAgentAccounts {
            refresh: false,
            ids: None,
        });
        let sessions = daemon.call::<Vec<SessionInfo>>(Call::ListSessions);
        let this = self.clone();
        let workbench = wb.clone();
        wb.task(async move {
            let (devices, accounts, sessions) = (devices.await, accounts.await, sessions.await);
            if this.generation.get_untracked() != generation {
                return;
            }
            batch(|| {
                if let Ok(list) = devices {
                    this.installed.set(list);
                }
                if let Ok(list) = accounts {
                    this.accounts.set(list);
                }
                if let Ok(list) = sessions {
                    this.sessions.set(list);
                }
            });
            if workbench.trusted() {
                this.load_models(&workbench, &this.kind.get_untracked());
            }
        });
    }

    fn follow(&self, wb: &Workbench, info: TerminalInfo) {
        let Some(daemon) = wb.daemon() else { return };
        let id = info.id.clone();
        let previous = self
            .conversations
            .with_untracked(|all| all.iter().find(|c| c.info.id == id).cloned());
        let chat_from = previous
            .as_ref()
            .and_then(|c| c.entries.keys().next_back())
            .map_or(0, |n| n + 1);
        let screen = previous
            .as_ref()
            .and_then(|c| c.screen.clone())
            .or_else(|| AgentTerminal::new(&info, daemon.clone()).ok());
        let from = screen.as_ref().and_then(AgentTerminal::offset);
        match previous {
            Some(_) => self.conversations.update(|all| {
                if let Some(c) = all.iter_mut().find(|c| c.info.id == id) {
                    c.info = info;
                }
            }),
            None => self.conversations.update(|all| {
                all.push(Conversation {
                    info,
                    entries: BTreeMap::new(),
                    screen,
                })
            }),
        }
        let done = daemon.call_in_order::<TerminalSubscribed>(Call::SubscribeTerminal {
            terminal: id,
            from,
            chat_from: Some(chat_from),
        });
        let this = self.clone();
        let generation = self.generation.get_untracked();
        wb.task(async move {
            if let Err(err) = done.await
                && this.generation.get_untracked() == generation
            {
                this.problem
                    .set(Some(format!("Could not follow the conversation: {err:#}")));
            }
        });
    }

    pub fn event(&self, event: &TerminalEvent) {
        if !self
            .conversations
            .with_untracked(|all| all.iter().any(|c| c.info.id == event.terminal))
        {
            return;
        }
        self.conversations.update(|all| {
            let Some(c) = all.iter_mut().find(|c| c.info.id == event.terminal) else {
                return;
            };
            if let Some(screen) = &c.screen {
                screen.feed(event);
            }
            if let Some(entry) = &event.chat {
                c.entries.insert(
                    entry.seq,
                    chat::Entry {
                        seq: entry.seq,
                        event: entry.event.clone(),
                    },
                );
            }
            if let Some(agent) = event.agent.as_ref().and_then(Value::as_object) {
                let status = c.info.agent.get_or_insert_with(|| json!({}));
                if let Some(status) = status.as_object_mut() {
                    status.extend(agent.clone());
                }
            }
            if let Some(exit) = &event.exit
                && exit.ended_ms >= c.info.started_ms
            {
                c.info.running = false;
                c.info.exit = Some(exit.clone());
            }
        });
        if event.chat.is_some() && self.selected.get_untracked().as_deref() == Some(&event.terminal)
        {
            self.scroll_to_end();
        }
    }

    fn scroll_to_end(&self) {
        let scroll = self.scroll;
        request_animation_frame(move |_| scroll.scroll_to_end(false));
    }

    fn select(&self, id: Option<String>) {
        batch(|| {
            self.selected.set(id);
            self.menu.set(None);
            self.problem.set(None);
            self.rename.set(None);
            self.confirm_remove.set(false);
            self.command_line.set(false);
            self.recall.set(None);
        });
        self.scroll_to_end();
    }

    fn current(&self) -> Option<Conversation> {
        let id = self.selected.get()?;
        self.conversations
            .with(|all| all.iter().find(|c| c.info.id == id).cloned())
    }

    fn provider(&self) -> String {
        self.current()
            .map_or_else(|| self.kind.get(), |c| c.info.kind)
    }

    fn draft(&self) -> Draft {
        let id = self.selected.get();
        self.drafts
            .with(|all| all.get(&id).cloned().unwrap_or_default())
    }

    fn update_draft(&self, change: impl FnOnce(&mut Draft)) {
        let id = self.selected.get_untracked();
        self.drafts.update(|all| change(all.entry(id).or_default()));
    }

    fn options(&self, convo: Option<&Conversation>) -> AgentOptions {
        match convo {
            Some(c) => self
                .choices
                .with(|all| all.get(&c.info.id).cloned())
                .unwrap_or_else(|| composer::live_options(&c.info)),
            None => self.new_options.get(),
        }
    }

    fn available_models(&self, kind: &str, model: Option<&str>) -> Models {
        if let Some(c) = self.current().filter(|c| c.info.kind == kind)
            && c.info
                .agent
                .as_ref()
                .is_some_and(|v| v["models"].as_array().is_some_and(|m| !m.is_empty()))
        {
            return composer::running_models(&c.info, model);
        }
        self.models.with(|all| {
            composer::listed_models(
                kind,
                all.get(kind).map(Vec::as_slice).unwrap_or_default(),
                model,
            )
        })
    }

    fn load_models(&self, wb: &Workbench, kind: &str) {
        if kind == "claude"
            || turned_off(kind)
            || self.models.with_untracked(|all| all.contains_key(kind))
        {
            return;
        }
        let Some(daemon) = wb.daemon() else { return };
        let kind = kind.to_owned();
        self.models.update(|all| {
            all.insert(kind.clone(), Vec::new());
        });
        let generation = self.generation.get_untracked();
        let this = self.clone();
        wb.task(async move {
            let result = daemon
                .call::<Vec<Value>>(Call::AgentModels { kind: kind.clone() })
                .await;
            if this.generation.get_untracked() == generation
                && let Ok(list) = result
            {
                this.models.update(|all| {
                    all.insert(kind, list);
                });
            }
        });
    }

    fn choose_model(&self, wb: &Workbench, kind: String, model: ModelChoice) {
        let convo = self.current();
        if convo.as_ref().is_some_and(|c| c.info.kind != kind) {
            return;
        }
        if convo.is_none() && self.kind.get_untracked() != kind {
            self.kind.set(kind.clone());
            self.new_options.set(AgentOptions::default());
        }
        let models = self.available_models(&kind, model.id.as_deref());
        let effort = models.start_effort(model.id.as_deref(), None);
        self.set_choice(
            wb,
            convo,
            |options| {
                options.model = model.id.clone();
                options.effort = effort.clone();
            },
            json!({"model": model.id, "effort": effort}),
        );
    }

    fn set_choice(
        &self,
        wb: &Workbench,
        convo: Option<Conversation>,
        change: impl FnOnce(&mut AgentOptions),
        mut command: Value,
    ) {
        self.menu.set(None);
        let mut options = self.options(convo.as_ref());
        change(&mut options);
        let Some(c) = convo else {
            self.new_options.set(options);
            return;
        };
        self.choices.update(|all| {
            all.insert(c.info.id.clone(), options);
        });
        if c.info.running {
            command["kind"] = json!("set");
            self.call(
                wb,
                Call::TellTerminal {
                    terminal: c.info.id,
                    command,
                },
            );
        }
    }

    fn call(&self, wb: &Workbench, call: Call) {
        let Some(daemon) = wb.daemon() else { return };
        let done = daemon.call_in_order::<Value>(call);
        let problem = self.problem;
        let generation = self.generation;
        let epoch = generation.get_untracked();
        wb.task(async move {
            if let Err(err) = done.await
                && generation.get_untracked() == epoch
            {
                problem.set(Some(format!("{err:#}")));
            }
        });
    }

    fn send(&self, wb: &Workbench) {
        if !wb.trusted() || self.pending.get_untracked() {
            return;
        }
        let c = self.current();
        let kind = c
            .as_ref()
            .map_or_else(|| self.kind.get_untracked(), |c| c.info.kind.clone());
        if turned_off(&kind) {
            self.problem.set(Some(
                "This agent is turned off. Choose an agent on Welcome → Agents.".into(),
            ));
            return;
        }
        if c.as_ref().is_some_and(|c| {
            c.active()
                || !c.chart().waiting.is_empty()
                || c.screen.as_ref().is_some_and(AgentTerminal::asks_trust)
        }) {
            self.problem.set(Some(
                "Wait for the agent or answer its question above.".into(),
            ));
            return;
        }
        let Some(daemon) = wb.daemon() else { return };
        let Some(project) = wb.project_path() else {
            return;
        };
        let draft = self.draft();
        let mut prompt = draft.text.trim().to_string();
        let mut refs = draft.refs.clone();
        if refs.first().is_some_and(composer::is_slash) {
            let slash = refs.remove(0);
            let (text, reference) = composer::slash_message(&kind, &slash, &prompt);
            prompt = text;
            if let Some(reference) = reference {
                refs.insert(0, reference);
            }
        }
        if prompt.is_empty() && refs.is_empty() {
            return;
        }

        self.pending.set(true);
        self.menu.set(None);
        self.problem.set(None);
        self.recall.set(None);
        let generation = self.generation.get_untracked();
        let key = self.selected.get_untracked();
        let this = self.clone();
        let workbench = wb.clone();
        wb.task(async move {
            let result = if let Some(c) = c.filter(|c| c.info.running) {
                let id = c.info.id.clone();
                send_existing(&daemon, &c.info.kind, id, prompt, refs)
                    .await
                    .map(|()| None)
            } else {
                let mut options = this.options(
                    this.current()
                        .filter(|c| Some(&c.info.id) == key.as_ref())
                        .as_ref(),
                );
                options.refs = refs;
                let request = match &key {
                    Some(id) => Call::RestartTerminal {
                        terminal: id.clone(),
                        options: Some(options),
                        cols: Some(100),
                        rows: Some(30),
                        prompt: Some(prompt),
                    },
                    None => {
                        let models = this.available_models(&kind, options.model.as_deref());
                        if options.model.is_none() {
                            options.model =
                                models.models.get(models.start).and_then(|m| m.id.clone());
                        }
                        options.effort = models
                            .start_effort(options.model.as_deref(), options.effort.as_deref());
                        options.account = options
                            .account
                            .or_else(|| settings::agent_account(&workbench.host, &kind));
                        Call::StartTerminal {
                            kind,
                            cwd: Some(project.clone()),
                            project: Some(project),
                            cols: Some(100),
                            rows: Some(30),
                            options,
                            prompt: Some(prompt),
                        }
                    }
                };
                daemon.call::<TerminalInfo>(request).await.map(Some)
            };
            if this.generation.get_untracked() != generation {
                return;
            }
            this.pending.set(false);
            match result {
                Ok(info) => {
                    this.drafts.update(|all| {
                        if all.get(&key) == Some(&draft) {
                            all.remove(&key);
                        }
                    });
                    if let Some(info) = info {
                        let id = info.id.clone();
                        this.follow(&workbench, info);
                        if this.selected.get_untracked() == key {
                            this.select(Some(id));
                        }
                    }
                    this.scroll_to_end();
                }
                Err(err) => this
                    .problem
                    .set(Some(format!("Could not send the message: {err:#}"))),
            }
        });
    }

    fn stop(&self, wb: &Workbench, c: &Conversation) {
        let terminal = c.info.id.clone();
        let command = if c.info.kind == "claude" {
            Call::TerminalInput {
                terminal,
                data: "\x1b".into(),
            }
        } else {
            Call::TellTerminal {
                terminal,
                command: json!({"kind": "interrupt"}),
            }
        };
        self.call(wb, command);
    }

    pub fn switch_account(&self, wb: &Workbench, account: AgentAccount) {
        let (Some(daemon), Some(c)) = (wb.daemon(), self.current()) else {
            return;
        };
        if c.info.kind != account.kind
            || turned_off(&account.kind)
            || !wb.trusted()
            || self.pending.get_untracked()
            || c.active()
        {
            return;
        }
        let mut options = self.options(Some(&c));
        options.account = Some(account.id);
        options.refs.clear();
        self.menu.set(None);
        self.pending.set(true);
        let done = daemon.call::<TerminalInfo>(Call::RestartTerminal {
            terminal: c.info.id,
            options: Some(options),
            cols: Some(100),
            rows: Some(30),
            prompt: None,
        });
        let this = self.clone();
        let workbench = wb.clone();
        let generation = self.generation.get_untracked();
        wb.task(async move {
            let result = done.await;
            if this.generation.get_untracked() != generation {
                return;
            }
            this.pending.set(false);
            match result {
                Ok(info) => {
                    this.choices.update(|all| {
                        all.remove(&info.id);
                    });
                    this.follow(&workbench, info);
                }
                Err(err) => this
                    .problem
                    .set(Some(format!("Could not switch accounts: {err:#}"))),
            }
        });
    }

    pub fn can_switch(&self, kind: &str) -> bool {
        self.current()
            .is_some_and(|c| c.info.kind == kind && !c.active())
            && !turned_off(kind)
    }
}

async fn send_existing(
    daemon: &crate::daemon::Daemon,
    kind: &str,
    terminal: String,
    text: String,
    refs: Vec<Value>,
) -> anyhow::Result<()> {
    if kind == "claude" {
        // Claude's prompt hook takes the chips before the paste is sent.
        let _: Value = daemon
            .call_in_order(Call::TellTerminal {
                terminal: terminal.clone(),
                command: json!({"kind":"set", "refs":refs}),
            })
            .await?;
        let text = text.replace('\x1b', "").replace('\n', "\r");
        let _: Value = daemon
            .call_in_order(Call::TerminalInput {
                terminal: terminal.clone(),
                data: format!("\x1b[200~{text}\x1b[201~"),
            })
            .await?;
        crate::daemon::runtime()
            .spawn(async { tokio::time::sleep(std::time::Duration::from_millis(60)).await })
            .await?;
        let _: Value = daemon
            .call_in_order(Call::TerminalInput {
                terminal,
                data: "\r".into(),
            })
            .await?;
    } else {
        let _: Value = daemon
            .call_in_order(Call::TellTerminal {
                terminal,
                command: json!({"kind":"say", "text":text, "refs":refs}),
            })
            .await?;
    }
    Ok(())
}
