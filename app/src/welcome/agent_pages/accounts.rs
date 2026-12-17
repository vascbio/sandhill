use std::{cell::Cell, rc::Rc};

use nsh_core::prelude::*;
use sandhill_proto::{
    AgentAccount, AgentInfo, Call, QuickInstalling, TerminalEvent, TerminalInfo, TerminalSubscribed,
};
use serde_json::Value;

use super::{Device, button, caption, column, error, inline_confirm, muted, primary, row};
use crate::{
    agents::{self, AgentTerminal},
    icons::agent as agent_mark,
    look, settings,
    welcome::widgets::{self, wp},
};

/// The sign-in's command line, in cells.
const SIGN_IN: (u16, u16) = (92, 24);

#[derive(Clone, PartialEq)]
pub(crate) struct Login {
    host: String,
    id: String,
    name: String,
    account: String,
    terminal: AgentTerminal,
    ended: Signal<Option<bool>>,
    /// Claude Code's sign-in: its first run goes on from the sign-in to
    /// its own prompt and never ends by itself.
    claude: bool,
    /// Whether the account is being asked if it is signed in.
    asking: Rc<Cell<bool>>,
}

pub(crate) fn login_event(w: &crate::devices::Devices, host: &str, event: &TerminalEvent) {
    let Some(login) = w
        .agent_login
        .get_untracked()
        .filter(|login| login.host == host && login.id == event.terminal)
    else {
        return;
    };
    login.terminal.feed(event);
    if event.exit.is_none() {
        finish_at_prompt(w, host, &login);
    }
    if let Some(exit) = &event.exit
        && login.ended.get_untracked().is_none()
    {
        let exited_well = exit.code == Some(0);
        let Some(daemon) = w.daemon(host) else {
            login.ended.set(Some(exited_well));
            return;
        };
        if exited_well {
            login.ended.set(Some(true));
        }
        let done = daemon.call::<Vec<AgentAccount>>(Call::ListAgentAccounts {
            refresh: true,
            ids: Some(vec![login.account.clone()]),
        });
        let w = w.clone();
        let host = host.to_owned();
        spawn(async move {
            let list = done.await;
            // A program that ended badly may still have signed in, as
            // Claude Code may when its folder question after the sign-in
            // is answered "No, exit". The account says which.
            let signed_in = list.as_ref().is_ok_and(|list| {
                list.iter()
                    .any(|a| a.id == login.account && a.signed_in == Some(true))
            });
            if login.ended.get_untracked().is_none() {
                login.ended.set(Some(signed_in));
            }
            if list.is_ok() {
                refresh_open_projects(&w, &host);
            }
            w.bump();
        });
    }
}

/// Finishes a Claude Code sign-in once Claude Code shows its own prompt
/// and the account says it is signed in. Sandhill runs Claude Code's whole
/// first run (theme, sign-in, the screens after it), which then waits at
/// its prompt instead of ending, so the sheet stayed on that prompt after
/// a sign-in that had worked (Juanjose, 2026-12-16). The account is asked
/// again every few seconds while the prompt shows, in case the login is
/// saved a moment after it appears.
fn finish_at_prompt(w: &crate::devices::Devices, host: &str, login: &Login) {
    if !login.claude
        || login.asking.get()
        || login.ended.get_untracked().is_some()
        || !agents::composer::claude_prompt(&login.terminal.screen_text())
    {
        return;
    }
    let Some(daemon) = w.daemon(host) else {
        return;
    };
    login.asking.set(true);
    let w = w.clone();
    let host = host.to_owned();
    let login = login.clone();
    spawn(async move {
        for _ in 0..10 {
            let list = daemon
                .call::<Vec<AgentAccount>>(Call::ListAgentAccounts {
                    refresh: true,
                    ids: Some(vec![login.account.clone()]),
                })
                .await;
            if login.ended.get_untracked().is_some() {
                return;
            }
            let signed_in = list.is_ok_and(|list| {
                list.iter()
                    .any(|a| a.id == login.account && a.signed_in == Some(true))
            });
            if signed_in {
                login.ended.set(Some(true));
                daemon.fire(Call::CloseTerminal {
                    terminal: login.id.clone(),
                });
                refresh_open_projects(&w, &host);
                w.bump();
                return;
            }
            timer(std::time::Duration::from_secs(3)).await;
        }
        login.asking.set(false);
    });
}

fn refresh_open_projects(w: &crate::devices::Devices, host: &str) {
    for (wb, device, _) in w.projects_open() {
        if device == host {
            wb.agents.catalogue(&wb);
        }
    }
}

#[derive(Clone, PartialEq)]
enum Edit {
    Add(String),
    Rename(String, String),
    Remove(String),
    Install(String),
}

#[derive(Clone)]
pub(super) struct Accounts {
    device: Device,
    agents: Signal<Option<Vec<AgentInfo>>>,
    accounts: Signal<Vec<AgentAccount>>,
    edit: Signal<Option<Edit>>,
    name: Signal<String>,
    problem: Signal<Option<String>>,
    busy: Signal<bool>,
    installed_order: Signal<Vec<String>>,
}

pub(super) fn page(device: Device) -> AnyElement {
    let order = agents::KINDS
        .iter()
        .map(|k| k.kind.to_owned())
        .collect::<Vec<_>>();
    let mut order = order;
    order.sort_by_key(|kind| (agents::turned_off(kind), kind.clone()));
    let state = Accounts {
        device,
        agents: signal(None),
        accounts: signal(Vec::new()),
        edit: signal(None),
        name: signal(String::new()),
        problem: signal(None),
        busy: signal(false),
        installed_order: signal(order),
    };
    state.load();
    let watch = state.clone();
    let seen = signal(watch.device.w.tick.get_untracked());
    effect(move || {
        let tick = watch.device.w.tick.get();
        if tick != seen.get_untracked() {
            seen.set(tick);
            watch.load();
        }
    });
    dynamic(move || {
        let _ = state.device.w.tick.get();
        let Some(infos) = state.agents.get() else {
            return super::card().child(muted(
                state.problem.get().unwrap_or_else(|| "Reading…".into()),
            ));
        };
        let accounts = state.accounts.get();
        let mut content = column().test_id("welcome-agents-page");
        for kind in state.installed_order.get() {
            if let Some(info) = infos.iter().find(|info| info.kind == kind) {
                content = content.child(group(&state, info, &accounts));
            }
        }
        if let Some(problem) = state.problem.get() {
            content = content.child(error(problem));
        }
        if let Some(login) = state
            .device
            .w
            .agent_login
            .get()
            .filter(|login| login.host == state.device.host)
        {
            content = content.child(login_card(&state, &login));
        }
        content
    })
    .into_element()
}

impl Accounts {
    fn load(&self) {
        let agents = self.device.daemon.call::<Vec<AgentInfo>>(Call::ListAgents);
        let accounts = self
            .device
            .daemon
            .call::<Vec<AgentAccount>>(Call::ListAgentAccounts {
                refresh: false,
                ids: None,
            });
        let state = self.clone();
        self.device.task(async move {
            match agents.await {
                Ok(agents) => state.agents.set(Some(agents)),
                Err(err) => state
                    .problem
                    .set(Some(format!("Could not read agents: {err:#}"))),
            }
            match accounts.await {
                Ok(accounts) => state.accounts.set(accounts),
                Err(err) => state
                    .problem
                    .set(Some(format!("Could not read accounts: {err:#}"))),
            }
        });
    }

    fn edit_name(&self, edit: Edit, name: &str) {
        self.name.set(name.to_owned());
        self.problem.set(None);
        self.edit.set(Some(edit));
    }

    fn submit(&self, call: Call, sign_in: bool) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.problem.set(None);
        let result = self.device.daemon.call::<Value>(call);
        let this = self.clone();
        self.device.task(async move {
            let result = result.await;
            this.busy.set(false);
            match result {
                Ok(value) => {
                    this.edit.set(None);
                    if sign_in && let Ok(account) = serde_json::from_value::<AgentAccount>(value) {
                        this.sign_in(account);
                    } else {
                        this.load();
                    }
                    refresh_open_projects(&this.device.w, &this.device.host);
                }
                Err(err) => this.problem.set(Some(format!("{err:#}"))),
            }
        });
    }

    /// Starts `account`'s sign-in from elsewhere on Welcome (a quota card's
    /// Sign In), then shows the Agents page, where the sign-in runs.
    pub(super) fn sign_in_from(
        device: Device,
        account: AgentAccount,
        problem: Signal<Option<String>>,
    ) {
        let state = Accounts {
            device,
            agents: signal(None),
            accounts: signal(Vec::new()),
            edit: signal(None),
            name: signal(String::new()),
            problem,
            busy: signal(false),
            installed_order: signal(Vec::new()),
        };
        state.sign_in(account);
        state.device.w.show_page(crate::welcome::Page::Accounts);
    }

    fn sign_in(&self, account: AgentAccount) {
        if self.busy.get_untracked() || agents::turned_off(&account.kind) {
            return;
        }
        if self.device.w.agent_login.with_untracked(|login| {
            login
                .as_ref()
                .is_some_and(|login| login.ended.get_untracked().is_none())
        }) {
            self.problem
                .set(Some("Finish the current agent sign-in first.".into()));
            return;
        }
        self.busy.set(true);
        self.problem.set(None);
        let done = self
            .device
            .daemon
            .call::<TerminalInfo>(Call::SignInAgentAccount {
                id: account.id.clone(),
                rows: Some(SIGN_IN.1),
                cols: Some(SIGN_IN.0),
            });
        let this = self.clone();
        // The sign-in is the app's, as `agent_login` is: it is made and run
        // under the app's own owner, so it goes on while this page is made
        // again (saving a setting, as Light/Dark does, rebuilds the page, and
        // the sign-in made in the page's task went with it: Juanjose,
        // 2026-12-16, Q1425). The page's own state is written only while the
        // page lives.
        let devices = self.device.w.devices.clone();
        devices.clone().task(async move {
            let result = async {
                let info = done.await?;
                let login = devices.own(|| -> anyhow::Result<Login> {
                    Ok(Login {
                        host: this.device.host.clone(),
                        id: info.id.clone(),
                        name: account.name.clone(),
                        account: account.id.clone(),
                        terminal: AgentTerminal::new(&info, this.device.daemon.clone(), SIGN_IN)?,
                        ended: signal(info.exit.as_ref().map(|e| e.code == Some(0))),
                        claude: account.kind == "claude",
                        asking: Rc::default(),
                    })
                })?;
                devices.agent_login.set(Some(login));
                this.device
                    .daemon
                    .call::<TerminalSubscribed>(Call::SubscribeTerminal {
                        terminal: info.id,
                        from: None,
                        chat_from: None,
                    })
                    .await?;
                anyhow::Ok(())
            }
            .await;
            this.busy.try_set(false);
            if let Err(err) = result {
                this.problem
                    .try_set(Some(format!("Could not start sign-in: {err:#}")));
            }
        });
    }

    fn install(&self, info: AgentInfo) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.problem.set(None);
        let done = self
            .device
            .daemon
            .call::<QuickInstalling>(Call::QuickInstallAgent {
                kind: info.kind.clone(),
                command: Some(info.install),
            });
        let this = self.clone();
        self.device.task(async move {
            let result = async {
                let job = done.await?.job;
                for _ in 0..360 {
                    let list = this
                        .device
                        .daemon
                        .call::<Vec<TerminalInfo>>(Call::ListTerminals)
                        .await?;
                    if let Some(status) = list.into_iter().find(|t| t.id == job.id && !t.running) {
                        anyhow::ensure!(
                            status.exit.is_some_and(|exit| exit.code == Some(0)),
                            "Installation failed. See the job log for details."
                        );
                        return anyhow::Ok(());
                    }
                    timer(std::time::Duration::from_secs(1)).await;
                }
                anyhow::bail!("Installation is still running on the device.");
            }
            .await;
            this.busy.set(false);
            this.edit.set(None);
            this.load();
            refresh_open_projects(&this.device.w, &this.device.host);
            if let Err(err) = result {
                this.problem.set(Some(format!("{err:#}")));
            }
        });
    }
}

fn group(state: &Accounts, info: &AgentInfo, accounts: &[AgentAccount]) -> View {
    let provider = agents::kind_of(&info.kind);
    let on = !agents::turned_off(&info.kind);
    let installed = info.path.is_some();
    let kind = info.kind.clone();
    let name = info.name.clone();
    let label = if installed {
        [info.version.as_deref(), provider.map(|k| k.plan)]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ")
    } else {
        format!(
            "Not installed on {}",
            super::welcome::host_label(&state.device.host)
        )
    };
    let switch = state.clone();
    let mut block = super::card()
        .test_id(&format!("welcome-agent-{kind}"))
        .child(
            row()
                .child(agent_mark(&kind, look::icon_card, wp().text))
                .child(
                    column()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(look::GAP_2))
                        .child(caption(&name))
                        .child(muted(label)),
                )
                .child(widgets::switch(on, true, &name, {
                    let kind = kind.clone();
                    move |on| match settings::set_agent_off(&kind, !on) {
                        Ok(()) => {
                            switch.device.w.bump();
                            refresh_open_projects(&switch.device.w, &switch.device.host);
                        }
                        Err(err) => switch.problem.set(Some(err)),
                    }
                })),
        );
    if !on {
        return block;
    }
    let busy = state.busy.get();
    if !installed && !info.install.is_empty() {
        block = if state.edit.get() == Some(Edit::Install(kind.clone())) {
            let s = state.clone();
            let info = info.clone();
            block
                .child(
                    muted(info.install.clone())
                        .font_family(look::mono_family)
                        .select_text(),
                )
                .child(
                    row()
                        .child(button("Cancel", {
                            let edit = state.edit;
                            move || edit.set(None)
                        }))
                        .child(widgets::enabled(
                            primary("Install", move || s.install(info.clone())),
                            !busy,
                        )),
                )
        } else {
            let edit = state.edit;
            let kind = kind.clone();
            block.child(button("Install…", move || {
                edit.set(Some(Edit::Install(kind.clone())))
            }))
        };
    }
    let default =
        settings::agent_account(&state.device.host, &kind).unwrap_or_else(|| kind.clone());
    for account in accounts.iter().filter(|a| a.kind == kind) {
        block = block.child(account_row(state, account, &default, installed, busy));
    }
    if state.edit.get() == Some(Edit::Add(kind.clone())) {
        let s = state.clone();
        let field = state.name;
        block.child(
            row()
                .child(widgets::field(field, "Account name").flex_1())
                .child(button("Cancel", {
                    let edit = state.edit;
                    move || edit.set(None)
                }))
                .child(widgets::enabled(
                    button("Add Account", move || {
                        let name = field.get_untracked().trim().to_owned();
                        if name.is_empty() {
                            s.problem.set(Some("Enter an account name.".into()));
                            return;
                        }
                        s.submit(
                            Call::AddAgentAccount {
                                kind: kind.clone(),
                                name,
                            },
                            installed,
                        );
                    }),
                    !busy,
                )),
        )
    } else {
        let s = state.clone();
        block.child(button("+ Add Account…", move || {
            s.edit_name(Edit::Add(kind.clone()), "")
        }))
    }
}

fn account_row(
    state: &Accounts,
    account: &AgentAccount,
    default: &str,
    installed: bool,
    busy: bool,
) -> View {
    let id = account.id.clone();
    let edit = state.edit;
    if edit.get() == Some(Edit::Remove(id.clone())) {
        let s = state.clone();
        let a = account.clone();
        return inline_confirm(
            format!("Remove {}?", account.name),
            "Remove",
            move || edit.set(None),
            move || {
                if !s.busy.get_untracked() {
                    let done = s
                        .device
                        .daemon
                        .call::<Value>(Call::RemoveAgentAccount { id: a.id.clone() });
                    let s = s.clone();
                    let a = a.clone();
                    s.busy.set(true);
                    s.clone().device.task(async move {
                        s.busy.set(false);
                        match done.await {
                            Ok(_) => {
                                if settings::agent_account(&s.device.host, &a.kind).as_deref()
                                    == Some(a.id.as_str())
                                    && let Err(err) =
                                        settings::set_agent_account(&s.device.host, &a.kind, None)
                                {
                                    s.problem.set(Some(err));
                                }
                                s.edit.set(None);
                                s.load();
                                refresh_open_projects(&s.device.w, &s.device.host);
                            }
                            Err(err) => s.problem.set(Some(format!("{err:#}"))),
                        }
                    });
                }
            },
        );
    }
    if matches!(edit.get(), Some(Edit::Rename(ref editing, _)) if editing == &id) {
        let field = state.name;
        let s = state.clone();
        return row()
            .child(widgets::field(field, "Account name").flex_1())
            .child(button("Cancel", move || edit.set(None)))
            .child(widgets::enabled(
                button("Save", move || {
                    let name = field.get_untracked().trim().to_owned();
                    if !name.is_empty() {
                        s.submit(
                            Call::RenameAgentAccount {
                                id: id.clone(),
                                name,
                            },
                            false,
                        );
                    }
                }),
                !busy,
            ));
    }
    let is_default = account.id == default;
    let description = match (&account.identity, account.signed_in) {
        (Some(who), _) => who.clone(),
        (_, Some(true)) => "Signed in".into(),
        (_, Some(false)) => "Signed out".into(),
        _ => "Sign-in status unknown".into(),
    };
    let mut contents = row().flex_wrap().child(
        column()
            .flex_1()
            .min_w(px(0.0))
            .gap(px(look::GAP_2))
            .child(caption(&account.name))
            .child(muted(description)),
    );
    if is_default {
        contents = contents.child(muted("Default for new chats"));
    }
    if account.signed_in != Some(true) && installed {
        let this = state.clone();
        let account = account.clone();
        contents = contents.child(widgets::enabled(
            button("Sign In", move || this.sign_in(account.clone())),
            !busy,
        ));
    }
    let this = state.clone();
    let account = account.clone();
    contents.child(
        widgets::icon_button("more", false)
            .label("Account actions")
            .test_id("agent-account-actions")
            .on_press(move || {
                use nsh_core::element::desktop::{MenuItem, popup_menu};
                let mut menu = Vec::new();
                if !is_default {
                    let s = this.clone();
                    let a = account.clone();
                    menu.push(MenuItem::new("Use for New Chats").on_select(move || {
                        match settings::set_agent_account(&s.device.host, &a.kind, Some(&a.id)) {
                            Ok(()) => {
                                s.device.w.bump();
                                refresh_open_projects(&s.device.w, &s.device.host);
                            }
                            Err(err) => s.problem.set(Some(err)),
                        }
                    }));
                }
                if !account.default {
                    let s = this.clone();
                    let a = account.clone();
                    let id = account.id.clone();
                    menu.push(MenuItem::new("Rename…").on_select(move || {
                        s.edit_name(Edit::Rename(a.id.clone(), a.name.clone()), &a.name)
                    }));
                    menu.push(
                        MenuItem::new("Remove…")
                            .on_select(move || edit.set(Some(Edit::Remove(id.clone())))),
                    );
                }
                if !menu.is_empty() {
                    drop(popup_menu(menu));
                }
            }),
    )
}

fn login_card(state: &Accounts, login: &Login) -> AnyElement {
    let open = state.device.w.agent_login;
    let daemon = state.device.daemon.clone();
    let id = login.id.clone();
    let ended = login.ended.get();
    let cancel = move || {
        if ended.is_none() {
            daemon.fire(Call::CloseTerminal {
                terminal: id.clone(),
            });
        }
        open.set(None);
    };
    let card = column()
        .child(widgets::dialog_title(format!("Sign in to {}", login.name)))
        .child(match ended {
            None => view()
                .h(px(340.0))
                .child(login.terminal.view("agent-sign-in-terminal")),
            Some(true) => view().child(muted("Sign-in finished.")),
            Some(false) => view().child(error("Sign-in ended before it completed.")),
        })
        .child(button(
            if ended.is_some() { "Done" } else { "Cancel" },
            cancel.clone(),
        ));
    widgets::dialog_of_width(card, 650.0, cancel)
}
