//! Settings → Agents → Agents: each agent in a box of rows, as General's
//! settings, with its accounts (Juanjose, 2026-12-16, Q1420 B, Q1421 A,
//! Q1424 A; `docs/design/agents-page-plan.md`). The sign-in's sheets are in
//! `sign_in.rs`.

use std::collections::BTreeSet;

use nsh_core::prelude::*;
use sandhill_proto::{AgentAccount, AgentInfo, Call, QuickInstalling, TerminalInfo};
use serde_json::Value;

use super::{Device, button, column, error, inline_confirm, muted, row, sign_in};
use crate::{
    agents,
    icons::agent as agent_mark,
    look, settings,
    welcome::widgets::{self, Kind, Size, wp},
};

pub(super) fn refresh_open_projects(w: &crate::devices::Devices, host: &str) {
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

/// The question open in one of the page's rows (Install…, Add Account,
/// Rename, Remove), the name typed in it, and the devices where a
/// question's action runs. Welcome keeps them, not the page: saving any
/// setting, as Light/Dark does, makes the page again, which closed the
/// question and lost what was typed (Juanjose, 2026-12-17). Leaving the
/// page or its device still closes it, unless its action runs.
#[derive(Clone, Copy)]
pub(crate) struct RowQuestion {
    /// The device it is about, and the question.
    open: Signal<Option<(String, Edit)>>,
    /// The name typed in Add Account or Rename.
    name: Signal<String>,
    /// The devices where Install, Add Account, Save or Remove runs.
    busy: Signal<BTreeSet<String>>,
}

impl RowQuestion {
    pub(crate) fn new() -> Self {
        RowQuestion {
            open: signal(None),
            name: signal(String::new()),
            busy: signal(BTreeSet::new()),
        }
    }

    /// Leaving the page: the question closes, unless its action runs.
    pub(crate) fn leave(&self) {
        let running = self.busy.get_untracked();
        if self.open.with_untracked(|open| {
            open.as_ref()
                .is_some_and(|(host, _)| !running.contains(host))
        }) {
            self.open.set(None);
        }
    }
}

#[derive(Clone)]
pub(super) struct Accounts {
    device: Device,
    agents: Signal<Option<Vec<AgentInfo>>>,
    accounts: Signal<Vec<AgentAccount>>,
    /// Whether the accounts are being asked if they are signed in, as the
    /// page opens (Q1421 A).
    checking: Signal<bool>,
    /// Welcome's ([`RowQuestion`]).
    question: RowQuestion,
    problem: Signal<Option<String>>,
    installed_order: Signal<Vec<String>>,
}

thread_local! {
    /// The Agents page shown, for the check aid's `welcome agents …` and
    /// the end of a question's action.
    static SHOWN: std::cell::RefCell<Option<Accounts>> = const { std::cell::RefCell::new(None) };
}

/// The Agents page shown now for `host`, if it is: a question's action
/// can end after a save has made the page again, or after the page was
/// left.
fn shown(host: &str) -> Option<Accounts> {
    SHOWN
        .with(|shown| shown.borrow().clone())
        .filter(|page| page.device.host == host && page.checking.try_get().is_some())
}

/// The check aid's `welcome agents …` on the page shown, each as its
/// button does (`state`, `sign-in ID`, `start`, `close`, `install-ask
/// KIND`, `add-ask KIND`, `add KIND NAME`, `cancel`); `start` and `add`
/// only in a test home.
pub(crate) fn check(arg: &str) -> Result<String, String> {
    let state = SHOWN
        .with(|shown| shown.borrow().clone())
        .filter(|state| state.accounts.try_get().is_some())
        .ok_or("the Agents page isn't open")?;
    let (cmd, value) = arg.split_once(' ').unwrap_or((arg, ""));
    let value = value.trim();
    match cmd {
        "state" => {
            let accounts = state
                .accounts
                .get_untracked()
                .iter()
                .map(|a| format!("{} {:?} {:?} {:?}", a.id, a.signed_in, a.identity, a.plan))
                .collect::<Vec<_>>();
            return Ok(format!(
                ": checking {}, accounts {accounts:?}, sign-in {}",
                state.checking.get_untracked(),
                sign_in::stage_words(&state.device.w.devices)
            ));
        }
        "sign-in" => {
            let account = state
                .accounts
                .get_untracked()
                .into_iter()
                .find(|a| a.id == value)
                .ok_or(format!("no account {value:?}"))?;
            sign_in::open(&state.device, &account, state.problem);
        }
        "start" => sign_in::check_start(&state.device)?,
        "close" => sign_in::check_close(&state.device)?,
        "install-ask" => state.ask(Edit::Install(value.to_owned())),
        "add-ask" => state.ask_name(Edit::Add(value.to_owned()), ""),
        // Add Account with NAME typed, which goes on to its sign-in.
        "add" => {
            sign_in::test_home()?;
            let (kind, name) = value.split_once(' ').ok_or("agents add KIND NAME")?;
            state.ask_name(Edit::Add(kind.to_owned()), name.trim());
            state.submit(
                Call::AddAgentAccount {
                    kind: kind.to_owned(),
                    name: name.trim().to_owned(),
                },
                true,
            );
        }
        "cancel" => state.close(),
        other => return Err(format!("unknown agents command {other:?}")),
    }
    Ok(String::new())
}

pub(super) fn page(device: Device) -> AnyElement {
    // The agents' order is set when the page opens, the ones that are on
    // first, and Welcome keeps it while the page shows (Juanjose,
    // 2026-11-16): switching an agent off or on, as any save, makes the
    // page again, which sorted them anew and moved the rows (2026-12-17).
    let kept = device.w.agent_order;
    let order = kept.get_untracked().unwrap_or_else(|| {
        let mut order = agents::KINDS
            .iter()
            .map(|k| k.kind.to_owned())
            .collect::<Vec<_>>();
        order.sort_by_key(|kind| (agents::turned_off(kind), kind.clone()));
        kept.set(Some(order.clone()));
        order
    });
    // Another device's page: a question asked on the last one closes, as
    // leaving the page closes it.
    let question = device.w.agent_question;
    if question
        .open
        .with_untracked(|open| open.as_ref().is_some_and(|(host, _)| host != &device.host))
    {
        question.leave();
    }
    let state = Accounts {
        device,
        agents: signal(None),
        accounts: signal(Vec::new()),
        checking: signal(true),
        question,
        problem: signal(None),
        installed_order: signal(order),
    };
    state.open();
    SHOWN.with(|shown| *shown.borrow_mut() = Some(state.clone()));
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
        let order: Vec<&AgentInfo> = state
            .installed_order
            .get()
            .iter()
            .filter_map(|kind| infos.iter().find(|info| &info.kind == kind))
            .collect();
        let main = main_sign_in(&state, &order, &accounts);
        let mut content = column().test_id("welcome-agents-page");
        for info in &order {
            content = content.child(group(&state, info, &accounts, main.as_deref()));
        }
        if let Some(problem) = state.problem.get() {
            content = content.child(error(problem));
        }
        if let Some(login) = state
            .device
            .w
            .agent_login
            .get()
            .filter(|login| login.host() == state.device.host)
        {
            content = content.child(sign_in::sheet(&state.device, &login, &accounts, &infos));
        }
        content
    })
    .into_element()
}

/// The account whose Sign In… is the page's one main button: the first
/// that needs signing in, the agents' own logins before added accounts.
/// None while a question is open in the page (Install… has its Install).
fn main_sign_in(
    state: &Accounts,
    infos: &[&AgentInfo],
    accounts: &[AgentAccount],
) -> Option<String> {
    if state.asking().is_some() || state.checking.get() {
        return None;
    }
    let needs = |a: &&AgentAccount| {
        a.signed_in != Some(true)
            && infos.iter().any(|info| {
                info.kind == a.kind && info.path.is_some() && !agents::turned_off(&info.kind)
            })
    };
    let in_order = |own: bool| {
        infos
            .iter()
            .flat_map(move |info| {
                accounts
                    .iter()
                    .filter(move |a| a.kind == info.kind && a.default == own)
            })
            .find(needs)
            .map(|a| a.id.clone())
    };
    in_order(true).or_else(|| in_order(false))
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

    /// The page as it opens: what was last known at once, then each
    /// account asked whether it is signed in, as whom and on which plan,
    /// never its limits, "Checking…" meanwhile (Juanjose, 2026-12-16,
    /// Q1421 A). The answers are applied in that order, so the list read
    /// before the check finished never hides what the check found.
    fn open(&self) {
        self.checking.set(true);
        let daemon = &self.device.daemon;
        let agents = daemon.call::<Vec<AgentInfo>>(Call::ListAgents);
        let accounts = daemon.call::<Vec<AgentAccount>>(Call::ListAgentAccounts {
            refresh: false,
            ids: None,
        });
        let checked = daemon.call::<Vec<AgentAccount>>(Call::CheckAgentAccounts { ids: None });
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
            if let Ok(accounts) = checked.await {
                state.accounts.set(accounts);
            }
            state.checking.set(false);
        });
    }

    /// The question open in one of this device's rows.
    fn asking(&self) -> Option<Edit> {
        self.question
            .open
            .get()
            .and_then(|(host, edit)| (host == self.device.host).then_some(edit))
    }

    fn ask(&self, edit: Edit) {
        self.question
            .open
            .set(Some((self.device.host.clone(), edit)));
    }

    /// Add Account or Rename, with `name` typed.
    fn ask_name(&self, edit: Edit, name: &str) {
        self.question.name.set(name.to_owned());
        self.problem.set(None);
        self.ask(edit);
    }

    /// Whether the question open on this device is in `kind`'s rows: its
    /// Install…, its Add Account, or one of its accounts' Rename or Remove.
    fn asks_about(&self, kind: &str) -> bool {
        match self.question.open.get_untracked() {
            Some((host, edit)) if host == self.device.host => match edit {
                Edit::Install(of) | Edit::Add(of) => of == kind,
                Edit::Rename(id, _) | Edit::Remove(id) => {
                    self.accounts.with_untracked(|accounts| {
                        accounts.iter().any(|a| a.id == id && a.kind == kind)
                    })
                }
            },
            _ => false,
        }
    }

    /// Cancel, Escape, or its action done: closes this device's question.
    fn close(&self) {
        let host = &self.device.host;
        if self
            .question
            .open
            .with_untracked(|open| open.as_ref().is_some_and(|(on, _)| on == host))
        {
            self.question.open.set(None);
        }
    }

    /// Whether a question's action runs on this device.
    fn busy(&self) -> bool {
        self.question
            .busy
            .with(|busy| busy.contains(&self.device.host))
    }

    fn busy_now(&self) -> bool {
        self.question
            .busy
            .with_untracked(|busy| busy.contains(&self.device.host))
    }

    fn set_busy(&self, on: bool) {
        let host = self.device.host.clone();
        self.question.busy.update(|busy| {
            if on {
                busy.insert(host);
            } else {
                busy.remove(&host);
            }
        });
    }

    /// A question's action, run on Welcome's own, not the page's: a save
    /// makes the page again meanwhile, and the action still ends and
    /// closes its question (Juanjose, 2026-12-17). Its end acts on the page
    /// shown then ([`shown`]).
    fn task(&self, action: impl std::future::Future<Output = ()> + 'static) {
        self.device.w.task(action);
    }

    fn submit(&self, call: Call, sign_in: bool) {
        if self.busy_now() {
            return;
        }
        self.set_busy(true);
        self.problem.set(None);
        let result = self.device.daemon.call::<Value>(call);
        let this = self.clone();
        self.task(async move {
            let result = result.await;
            this.set_busy(false);
            let page = shown(&this.device.host);
            match result {
                Ok(value) => {
                    this.close();
                    if sign_in && let Ok(account) = serde_json::from_value::<AgentAccount>(value) {
                        let problem = page.as_ref().map_or(this.problem, |page| page.problem);
                        sign_in::open(&this.device, &account, problem);
                    }
                    if let Some(page) = page {
                        page.load();
                    }
                    refresh_open_projects(&this.device.w, &this.device.host);
                }
                Err(err) => {
                    if let Some(page) = page {
                        page.problem.set(Some(format!("{err:#}")));
                    }
                }
            }
        });
    }

    fn install(&self, info: AgentInfo) {
        if self.busy_now() {
            return;
        }
        self.set_busy(true);
        self.problem.set(None);
        let done = self
            .device
            .daemon
            .call::<QuickInstalling>(Call::QuickInstallAgent {
                kind: info.kind.clone(),
                command: Some(info.install),
            });
        let this = self.clone();
        self.task(async move {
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
            this.set_busy(false);
            this.close();
            let page = shown(&this.device.host);
            if let Some(page) = &page {
                page.open();
            }
            refresh_open_projects(&this.device.w, &this.device.host);
            if let (Err(err), Some(page)) = (result, page) {
                page.problem.set(Some(format!("{err:#}")));
            }
        });
    }
}

// ---- The rows ------------------------------------------------------------------

/// What the agent runs on, in plain words: "Uses your Claude plan · version
/// 2.1.351", or where it isn't installed.
fn agent_line(state: &Accounts, info: &AgentInfo) -> String {
    let plan = agents::kind_of(&info.kind).map_or("", |k| match k.kind {
        "claude" => "Uses your Claude plan",
        "codex" => "Uses your ChatGPT plan",
        _ => "",
    });
    match (&info.path, &info.version) {
        (Some(_), Some(version)) if !plan.is_empty() => format!("{plan} · version {version}"),
        (Some(_), Some(version)) => format!("Version {version}"),
        (Some(_), None) => plan.to_owned(),
        (None, _) => format!(
            "Not installed on {}",
            crate::welcome::host_label(&state.device.host)
        ),
    }
}

/// A box of rows with half-point lines between them, as General's
/// settings (`widgets::settings_group`, without its heading).
fn rows_box(cells: Vec<View>) -> View {
    let line = widgets::box_line();
    let mut body = widgets::list_box();
    for (i, cell) in cells.into_iter().enumerate() {
        let mut item = view()
            .w_full()
            .px(px(look::PANE_PAD_X))
            .py(px(look::PANE_PAD_Y))
            .min_h(move || px(look::row()));
        if i > 0 {
            item = item.border_t(px(look::HAIRLINE)).border_t_color(line);
        }
        body = body.child(item.child(cell));
    }
    body
}

/// Where an account's words start: under the agent's name, past its mark.
fn indent() -> f32 {
    look::icon_card() + look::GAP_8
}

fn strong(s: impl Into<String>) -> Text {
    text(s.into())
        .text_size(move || px(look::body()))
        .font_weight(FontWeight::SEMIBOLD)
}

fn body(s: impl Into<String>) -> Text {
    text(s.into()).text_size(move || px(look::body()))
}

fn group(
    state: &Accounts,
    info: &AgentInfo,
    accounts: &[AgentAccount],
    main: Option<&str>,
) -> View {
    let kind = info.kind.clone();
    let on = !agents::turned_off(&kind);
    let installed = info.path.is_some();
    let busy = state.busy();
    let asking = state.asking() == Some(Edit::Install(kind.clone()));
    let install = (on && !installed && !info.install.is_empty() && !asking).then(|| {
        let s = state.clone();
        let kind = kind.clone();
        button("Install…", move || s.ask(Edit::Install(kind.clone())))
    });
    let mut cells = vec![agent_row(state, info, install)];
    if on && !installed && asking {
        cells.push(
            view()
                .pl(px(indent()))
                .child(install_ask(state, info, busy)),
        );
    }
    if on && installed {
        let mine: Vec<&AgentAccount> = accounts.iter().filter(|a| a.kind == kind).collect();
        let default =
            settings::agent_account(&state.device.host, &kind).unwrap_or_else(|| kind.clone());
        for account in &mine {
            cells.push(account_row(
                state,
                info,
                account,
                &default,
                mine.len() > 1,
                main == Some(account.id.as_str()),
                busy,
            ));
        }
        cells.push(add_row(state, &kind, busy));
    }
    rows_box(cells).test_id(&format!("welcome-agent-{kind}"))
}

/// The agent's row: its mark, name and line, Install… when it isn't
/// installed, and its switch.
fn agent_row(state: &Accounts, info: &AgentInfo, install: Option<View>) -> View {
    let kind = info.kind.clone();
    let on = !agents::turned_off(&kind);
    let switch = state.clone();
    row()
        .gap(px(look::GAP_8))
        .child(agent_mark(&kind, look::icon_card, wp().text))
        .child(
            column()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(look::GAP_2))
                .child(strong(info.name.clone()))
                .child(muted(agent_line(state, info))),
        )
        .child(install)
        .child(widgets::switch(on, true, &info.name, move |on| {
            // Turned off, the agent's rows go, and so does a question
            // asked in them; read before saving, which makes the page
            // again.
            let goes = !on && switch.asks_about(&kind);
            match settings::set_agent_off(&kind, !on) {
                Ok(()) => {
                    if goes {
                        switch.close();
                    }
                    switch.device.w.bump();
                    refresh_open_projects(&switch.device.w, &switch.device.host);
                }
                Err(err) => switch.problem.set(Some(err)),
            }
        }))
}

/// Install…'s question: the agent's own installer, with Cancel and Install.
fn install_ask(state: &Accounts, info: &AgentInfo, busy: bool) -> View {
    let (s, cancel, escape) = (state.clone(), state.clone(), state.clone());
    // Escape is Cancel (the shared rules).
    look::on_escape(move || escape.close());
    let info = info.clone();
    column()
        .child(muted(format!(
            "Sandhill runs {}'s own installer, as a job you can follow:",
            info.name
        )))
        .child(
            muted(info.install.clone())
                .font_family(look::mono_family)
                .select_text(),
        )
        .child(
            row()
                .child(view().flex_1())
                .child(button("Cancel", move || cancel.close()))
                .child(widgets::enabled(
                    widgets::button("Install", None, Kind::Primary, Size::Row)
                        .on_press(move || s.install(info.clone())),
                    !busy,
                )),
        )
}

/// "+ Add Account…", or the new account's name with Cancel and Add Account.
fn add_row(state: &Accounts, kind: &str, busy: bool) -> View {
    let kind = kind.to_owned();
    if state.asking() == Some(Edit::Add(kind.clone())) {
        let (s, cancel, escape) = (state.clone(), state.clone(), state.clone());
        let field = state.question.name;
        // Escape is Cancel (the shared rules), in the field too.
        look::on_escape(move || escape.close());
        return row()
            .pl(px(indent()))
            .child(
                widgets::field(field, "Account name")
                    .test_id("agent-account-name")
                    .flex_1(),
            )
            .child(button("Cancel", move || cancel.close()))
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
                        true,
                    );
                }),
                !busy,
            ));
    }
    let s = state.clone();
    row()
        .pl(px(indent()))
        .child(button("+ Add Account…", move || {
            s.ask_name(Edit::Add(kind.clone()), "")
        }))
}

/// What an account's row says: on top, and under it.
fn account_words(
    state: &Accounts,
    info: &AgentInfo,
    account: &AgentAccount,
    used: bool,
    many: bool,
) -> (String, Option<String>) {
    let plan = sign_in::plan_words(account.plan.as_deref());
    let checking = state.checking.get();
    if many {
        let mut under = if checking {
            "Checking…".to_owned()
        } else {
            match (account.signed_in, &account.identity) {
                (Some(true), Some(who)) => match &plan {
                    Some(plan) => format!("Signed in as {who} · {plan}"),
                    None => format!("Signed in as {who}"),
                },
                (Some(true), None) => "Signed in".into(),
                (Some(false), _) => "Not signed in".into(),
                (None, _) => format!("Couldn't check: {} didn't answer", info.name),
            }
        };
        if used {
            under.push_str(" · used for new chats");
        }
        return (account.name.clone(), Some(under));
    }
    if checking {
        return ("Checking…".into(), None);
    }
    match (account.signed_in, &account.identity) {
        (Some(true), Some(who)) => (format!("Signed in as {who}"), plan),
        (Some(true), None) => ("Signed in".into(), plan),
        (Some(false), _) => (
            "Not signed in".into(),
            Some(format!("Sign in to use {} in conversations.", info.name)),
        ),
        (None, _) => (
            "Couldn't check whether it's signed in".into(),
            Some(format!("{} didn't answer.", info.name)),
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn account_row(
    state: &Accounts,
    info: &AgentInfo,
    account: &AgentAccount,
    default: &str,
    many: bool,
    main: bool,
    busy: bool,
) -> View {
    let id = account.id.clone();
    let asking = state.asking();
    if asking == Some(Edit::Remove(id.clone())) {
        let (s, cancel) = (state.clone(), state.clone());
        let a = account.clone();
        return view().pl(px(indent())).child(inline_confirm(
            format!("Remove {}?", account.name),
            "Remove",
            move || cancel.close(),
            move || remove(&s, &a),
        ));
    }
    if matches!(asking, Some(Edit::Rename(ref editing, _)) if editing == &id) {
        let field = state.question.name;
        let (s, cancel, escape) = (state.clone(), state.clone(), state.clone());
        // Escape is Cancel (the shared rules), in the field too.
        look::on_escape(move || escape.close());
        return row()
            .pl(px(indent()))
            .child(
                widgets::field(field, "Account name")
                    .test_id("agent-account-name")
                    .flex_1(),
            )
            .child(button("Cancel", move || cancel.close()))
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
    let used = account.id == default;
    let (top, under) = account_words(state, info, account, used, many);
    let mut contents = row().pl(px(indent())).gap(px(look::GAP_8)).child(
        column()
            .flex_1()
            .min_w(px(0.0))
            .gap(px(look::GAP_2))
            .child(body(top))
            .child(under.map(muted)),
    );
    if account.signed_in != Some(true) && !state.checking.get() {
        let s = state.clone();
        let a = account.clone();
        contents = contents.child(widgets::enabled(
            widgets::button(
                "Sign In…",
                None,
                if main { Kind::Primary } else { Kind::Plain },
                Size::Row,
            )
            .on_press(move || sign_in::open(&s.device, &a, s.problem)),
            !busy,
        ));
    }
    // The ⋯ only when its menu has something: Use for New Chats when it
    // isn't the one used, Rename… and Remove… when it isn't the agent's own.
    if used && account.default {
        return contents;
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
                if !used {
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
                    let (s, ask) = (this.clone(), this.clone());
                    let a = account.clone();
                    let id = account.id.clone();
                    menu.push(MenuItem::new("Rename…").on_select(move || {
                        s.ask_name(Edit::Rename(a.id.clone(), a.name.clone()), &a.name)
                    }));
                    menu.push(
                        MenuItem::new("Remove…")
                            .on_select(move || ask.ask(Edit::Remove(id.clone()))),
                    );
                }
                drop(popup_menu(menu));
            }),
    )
}

/// Remove: the account's own folder and login go; new chats go back to the
/// agent's own login if they used it.
fn remove(state: &Accounts, account: &AgentAccount) {
    if state.busy_now() {
        return;
    }
    let done = state.device.daemon.call::<Value>(Call::RemoveAgentAccount {
        id: account.id.clone(),
    });
    let s = state.clone();
    let a = account.clone();
    s.set_busy(true);
    state.task(async move {
        let result = done.await;
        s.set_busy(false);
        match result {
            Ok(_) => {
                // Saving this makes the page again: the page shown is
                // looked for after it.
                let problem = if settings::agent_account(&s.device.host, &a.kind).as_deref()
                    == Some(a.id.as_str())
                {
                    settings::set_agent_account(&s.device.host, &a.kind, None).err()
                } else {
                    None
                };
                s.close();
                if let Some(page) = shown(&s.device.host) {
                    if problem.is_some() {
                        page.problem.set(problem);
                    }
                    page.load();
                }
                refresh_open_projects(&s.device.w, &s.device.host);
            }
            Err(err) => {
                if let Some(page) = shown(&s.device.host) {
                    page.problem.set(Some(format!("{err:#}")));
                }
            }
        }
    });
}
