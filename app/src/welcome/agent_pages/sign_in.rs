//! An agent's sign-in from Settings → Agents (Juanjose, 2026-12-16, Q1420 B,
//! Q1422 A; `docs/design/agents-page-plan.md`): Sandhill's own first page,
//! then the agent's own sign-in (Claude Code's screens beside its steps;
//! Codex's page in a browser, or its page and a code for a server), then
//! Sandhill's finish. Claude Code signs itself in, as Anthropic's terms ask
//! (`docs/design.md` §5): Sandhill presses no key for it, offers no field
//! for its code and keeps nothing of the login. Codex signs in through its
//! app-server, which keeps the login.
//!
//! The sign-in is the window's (`Devices::agent_login`), made under the
//! app's own owner, so it outlives the page, which is made again whenever a
//! setting is saved, as Light/Dark does (Q1425).

use std::{cell::Cell, rc::Rc};

use nsh_core::prelude::*;
use sandhill_proto::{
    AgentAccount, AgentInfo, AgentSignIn, Call, TerminalEvent, TerminalInfo, TerminalSubscribed,
};

use super::{Device, claude_steps, column, error, muted, row};
use crate::{
    agents::{self, AgentTerminal},
    daemon::Daemon,
    devices::Devices,
    icons::{agent as agent_mark, icon},
    look::{self, hex},
    settings,
    welcome::widgets::{self, Kind, Size, wp},
};

/// Claude Code's screen in the sheet, in cells.
const SCREEN: (u16, u16) = (92, 24);
/// The width of the sheet with Claude Code's screen beside its steps
/// (`docs/decisions/look.md`, card widths).
const SCREENS_WIDTH: f32 = 940.0;
/// The steps' column beside Claude Code's screen.
const STEPS_WIDTH: f32 = 232.0;
/// The height of Claude Code's screen in the sheet.
const SCREEN_HEIGHT: f32 = 400.0;

/// An agent's sign-in on one device: the account, and where it is.
#[derive(Clone, PartialEq)]
pub(crate) struct Login {
    host: String,
    account: String,
    name: String,
    kind: String,
    /// The agent's own login (its sheet names no account).
    own: bool,
    stage: Signal<Stage>,
}

#[derive(Clone, PartialEq)]
enum Stage {
    /// Sandhill's first page: what the agent will ask, Cancel and Start.
    Ready,
    /// Asked the device to start the agent's own sign-in.
    Starting,
    /// Claude Code's own screens, beside its steps.
    Screens(Screens),
    /// Codex's sign-in, in a browser or with a code.
    Browser(AgentSignIn),
    /// Over: whether it signed in, and why not.
    Ended {
        signed_in: bool,
        problem: Option<String>,
    },
}

#[derive(Clone, PartialEq)]
struct Screens {
    terminal_id: String,
    terminal: AgentTerminal,
    /// The step Claude Code's screen shows (`claude_steps::current`).
    step: Signal<usize>,
    /// Whether the account is being asked if it is signed in.
    asking: Rc<Cell<bool>>,
}

impl Login {
    /// The device it signs in on.
    pub(super) fn host(&self) -> &str {
        &self.host
    }

    /// Whether the agent's own sign-in is under way.
    fn running(&self) -> bool {
        self.stage.with_untracked(|stage| {
            matches!(
                stage,
                Stage::Starting | Stage::Screens(_) | Stage::Browser(_)
            )
        })
    }

    fn agent(&self) -> &'static str {
        agent_name(&self.kind)
    }
}

fn agent_name(kind: &str) -> &'static str {
    agents::kind_of(kind).map_or("the agent", |k| k.name)
}

/// Shows Sandhill's first page for `account`'s sign-in on `device`; one
/// already under way must finish first.
pub(super) fn open(device: &Device, account: &AgentAccount, problem: Signal<Option<String>>) {
    if agents::turned_off(&account.kind) {
        return;
    }
    let devices = &device.w.devices;
    if devices
        .agent_login
        .with_untracked(|login| login.as_ref().is_some_and(Login::running))
    {
        problem.try_set(Some("Finish the current agent sign-in first.".into()));
        return;
    }
    problem.try_set(None);
    let login = devices.own(|| Login {
        host: device.host.clone(),
        account: account.id.clone(),
        name: account.name.clone(),
        kind: account.kind.clone(),
        own: account.default,
        stage: signal(Stage::Ready),
    });
    devices.agent_login.set(Some(login));
}

/// [`open`] from elsewhere on Welcome (a quota card's Sign In…), then shows
/// the Agents page, where the sign-in runs.
pub(super) fn open_from(device: Device, account: AgentAccount, problem: Signal<Option<String>>) {
    open(&device, &account, problem);
    device.w.show_page(crate::welcome::Page::Accounts);
}

/// Whether the window still shows `login`'s sheet.
fn current(devices: &Devices, login: &Login) -> bool {
    devices
        .agent_login
        .with_untracked(|shown| shown.as_ref().is_some_and(|l| l.stage == login.stage))
}

/// Ends the sign-in's sheet's work: over, signed in or not.
fn end(devices: &Devices, login: &Login, signed_in: bool, problem: Option<String>) {
    login.stage.set(Stage::Ended { signed_in, problem });
    refresh_open_projects(devices, &login.host);
    devices.bump();
}

fn refresh_open_projects(devices: &Devices, host: &str) {
    super::accounts::refresh_open_projects(devices, host);
}

/// Start (or Continue in Browser): the agent's own sign-in.
fn start(device: &Device, login: &Login) {
    if !login.stage.with_untracked(|stage| *stage == Stage::Ready) {
        return;
    }
    login.stage.set(Stage::Starting);
    let devices = device.w.devices.clone();
    let daemon = device.daemon.clone();
    let login = login.clone();
    if login.kind == "codex" {
        // A server's Codex can't open this Mac's browser: its page and a
        // code to enter there instead.
        let code = login.host != sandhill_link::LOCAL;
        let started = daemon.call::<AgentSignIn>(Call::StartAgentSignIn {
            id: login.account.clone(),
            code,
        });
        devices.clone().task(async move {
            let sign_in = match started.await {
                Ok(sign_in) => sign_in,
                Err(err) => {
                    if current(&devices, &login) {
                        end(
                            &devices,
                            &login,
                            false,
                            Some(format!("Codex could not start its sign-in: {err:#}")),
                        );
                    }
                    return;
                }
            };
            if !current(&devices, &login) {
                daemon.fire(Call::CancelAgentSignIn {
                    login: sign_in.login,
                });
                return;
            }
            login.stage.set(Stage::Browser(sign_in.clone()));
            if sign_in.code.is_none()
                && let Some(url) = &sign_in.url
            {
                open_page(url);
            }
            wait_for_codex(&devices, &daemon, &login, &sign_in.login).await;
        });
    } else {
        let done = daemon.call::<TerminalInfo>(Call::SignInAgentAccount {
            id: login.account.clone(),
            rows: Some(SCREEN.1),
            cols: Some(SCREEN.0),
        });
        devices.clone().task(async move {
            let result = async {
                let info = done.await?;
                if !current(&devices, &login) {
                    daemon.fire(Call::CloseTerminal { terminal: info.id });
                    return anyhow::Ok(());
                }
                let screens = devices.own(|| -> anyhow::Result<Screens> {
                    Ok(Screens {
                        terminal_id: info.id.clone(),
                        terminal: AgentTerminal::new(&info, daemon.clone(), SCREEN)?,
                        step: signal(0),
                        asking: Rc::default(),
                    })
                })?;
                login.stage.set(Stage::Screens(screens));
                if let Some(exit) = &info.exit {
                    program_ended(&devices, &login.host, &login, exit.code == Some(0));
                    return Ok(());
                }
                daemon
                    .call::<TerminalSubscribed>(Call::SubscribeTerminal {
                        terminal: info.id,
                        from: None,
                        chat_from: None,
                    })
                    .await?;
                Ok(())
            }
            .await;
            if let Err(err) = result
                && current(&devices, &login)
                && login.running()
            {
                end(
                    &devices,
                    &login,
                    false,
                    Some(format!("Could not start the sign-in: {err:#}")),
                );
            }
        });
    }
}

/// Waits for Codex's sign-in to end, then shows Sandhill's finish and
/// reads the account's use for Usage, as a finished sign-in does.
async fn wait_for_codex(devices: &Devices, daemon: &Rc<Daemon>, login: &Login, id: &str) {
    loop {
        let state = daemon
            .call::<AgentSignIn>(Call::AgentSignInState {
                login: id.to_owned(),
                wait_ms: Some(20_000),
            })
            .await;
        // Closed: Cancel has stopped it.
        if !current(devices, login) {
            return;
        }
        match state {
            Ok(AgentSignIn {
                finished: Some(signed_in),
                error,
                ..
            }) => {
                end(devices, login, signed_in, error);
                if signed_in {
                    let usage = daemon.call::<Vec<AgentAccount>>(Call::ListAgentAccounts {
                        refresh: true,
                        ids: Some(vec![login.account.clone()]),
                    });
                    let _ = usage.await;
                    devices.bump();
                }
                return;
            }
            Ok(_) => {}
            Err(err) => {
                end(devices, login, false, Some(format!("{err:#}")));
                return;
            }
        }
    }
}

/// Opens Codex's sign-in page in the browser; never while the check aid
/// drives the app, whose pictures must not open the Mac's browser.
fn open_page(url: &str) {
    if crate::checks::folder().is_some() {
        return;
    }
    drop(open_url(url.to_owned()));
}

/// Cancel, Done, Escape or a click beside the sheet: stops the agent's own
/// sign-in if it is under way, and closes the sheet.
fn close(devices: &Devices, daemon: &Rc<Daemon>, login: &Login) {
    match login.stage.get_untracked() {
        Stage::Screens(screens) => daemon.fire(Call::CloseTerminal {
            terminal: screens.terminal_id,
        }),
        Stage::Browser(sign_in) => daemon.fire(Call::CancelAgentSignIn {
            login: sign_in.login,
        }),
        // Starting: its own task sees the sheet gone and stops what it
        // started.
        _ => {}
    }
    devices.agent_login.set(None);
    devices.bump();
}

/// The sign-in shown, in words, for the check aid's `welcome agents state`.
pub(super) fn stage_words(devices: &Devices) -> String {
    devices.agent_login.with_untracked(|login| {
        let Some(login) = login else {
            return "none".into();
        };
        let stage = login.stage.with_untracked(|stage| match stage {
            Stage::Ready => "ready".to_owned(),
            Stage::Starting => "starting".to_owned(),
            Stage::Screens(screens) => format!("screens, step {}", screens.step.get_untracked()),
            Stage::Browser(sign_in) => format!("browser, code {:?}", sign_in.code),
            Stage::Ended { signed_in, problem } => {
                format!("ended, signed in {signed_in}, {problem:?}")
            }
        });
        format!("{} on {}: {stage}", login.account, login.host)
    })
}

/// Whether this is a test home, where the check aid may start a sign-in
/// or add an account; never this account's own.
pub(super) fn test_home() -> Result<(), String> {
    let home = std::env::var_os("HOME").ok_or("HOME isn't set")?;
    crate::checks::may_install(std::path::Path::new(&home))
        .map_err(|_| "the check aid does this only in a test home".to_owned())
}

/// The check aid's `welcome agents start`: the first page's Start or
/// Continue in Browser, only in a test home, so it never starts a sign-in
/// in this account's own.
pub(super) fn check_start(device: &Device) -> Result<(), String> {
    test_home()?;
    let login = device
        .w
        .devices
        .agent_login
        .get_untracked()
        .filter(|login| login.host == device.host)
        .ok_or("no sign-in is shown")?;
    start(device, &login);
    Ok(())
}

/// The check aid's `welcome agents close`: the sheet's Cancel or Done.
pub(super) fn check_close(device: &Device) -> Result<(), String> {
    let devices = &device.w.devices;
    let login = devices
        .agent_login
        .get_untracked()
        .ok_or("no sign-in is shown")?;
    close(devices, &device.daemon, &login);
    Ok(())
}

/// What Claude Code's sign-in terminal sends: its screen, the step it
/// shows, and its end.
pub(crate) fn login_event(w: &Devices, host: &str, event: &TerminalEvent) {
    let Some(login) = w.agent_login.get_untracked().filter(|l| l.host == host) else {
        return;
    };
    let Stage::Screens(screens) = login.stage.get_untracked() else {
        return;
    };
    if screens.terminal_id != event.terminal {
        return;
    }
    screens.terminal.feed(event);
    let screen = screens.terminal.screen_text();
    screens.step.set(claude_steps::current(&screen));
    if let Some(exit) = &event.exit {
        program_ended(w, host, &login, exit.code == Some(0));
    } else {
        finish_at_the_end(w, host, &login, &screens, &screen);
    }
}

/// Claude Code's sign-in program ended: signed in if it ended well or the
/// account says so, as Claude Code may when its folder question after the
/// sign-in is answered "No, exit".
fn program_ended(w: &Devices, host: &str, login: &Login, exited_well: bool) {
    if !login.running() {
        return;
    }
    let Some(daemon) = w.daemon(host) else {
        end(w, login, exited_well, None);
        return;
    };
    let done = daemon.call::<Vec<AgentAccount>>(Call::ListAgentAccounts {
        refresh: true,
        ids: Some(vec![login.account.clone()]),
    });
    let w = w.clone();
    let login = login.clone();
    spawn(async move {
        let list = done.await;
        let signed_in = exited_well
            || list.as_ref().is_ok_and(|list| {
                list.iter()
                    .any(|a| a.id == login.account && a.signed_in == Some(true))
            });
        if login.running() {
            let problem = (!signed_in)
                .then(|| format!("{} ended before the sign-in finished.", login.agent()));
            end(&w, &login, signed_in, problem);
        }
    });
}

/// Whether Claude Code's `screen` is where its sign-in ends: its question
/// about the folder it runs in, which Sandhill leaves unanswered, so the
/// home folder it starts in is never offered for trust (Juanjose,
/// 2026-12-16, Q1423 A), or its own prompt, where a folder it already
/// trusts goes straight on to.
fn at_the_end(screen: &str) -> bool {
    agents::composer::trust_question(screen).is_some()
        || screen.contains("Accessing workspace")
        || agents::composer::claude_prompt(screen)
}

/// Finishes Claude Code's sign-in once Claude Code shows the folder
/// question or its own prompt (`at_the_end`) and the account says it is
/// signed in, then closes Claude Code there. Sandhill runs Claude Code's
/// whole first run (theme, sign-in, the screens after it), which then waits
/// instead of ending (Juanjose, 2026-12-16). The account is asked again
/// every few seconds while that screen shows, in case the login is saved a
/// moment after it appears.
fn finish_at_the_end(w: &Devices, host: &str, login: &Login, screens: &Screens, screen: &str) {
    if screens.asking.get() || !login.running() || !at_the_end(screen) {
        return;
    }
    let Some(daemon) = w.daemon(host) else {
        return;
    };
    screens.asking.set(true);
    let w = w.clone();
    let login = login.clone();
    let screens = screens.clone();
    spawn(async move {
        for _ in 0..10 {
            let list = daemon
                .call::<Vec<AgentAccount>>(Call::ListAgentAccounts {
                    refresh: true,
                    ids: Some(vec![login.account.clone()]),
                })
                .await;
            if !login.running() {
                return;
            }
            let signed_in = list.is_ok_and(|list| {
                list.iter()
                    .any(|a| a.id == login.account && a.signed_in == Some(true))
            });
            if signed_in {
                end(&w, &login, true, None);
                daemon.fire(Call::CloseTerminal {
                    terminal: screens.terminal_id.clone(),
                });
                return;
            }
            timer(std::time::Duration::from_secs(3)).await;
        }
        screens.asking.set(false);
    });
}

// ---- The sheets ----------------------------------------------------------------

/// The sheet of `login`'s sign-in, as it is now.
pub(super) fn sheet(
    device: &Device,
    login: &Login,
    accounts: &[AgentAccount],
    infos: &[AgentInfo],
) -> AnyElement {
    let closing = {
        let devices = device.w.devices.clone();
        let daemon = device.daemon.clone();
        let login = login.clone();
        move || close(&devices, &daemon, &login)
    };
    match login.stage.get() {
        Stage::Ready | Stage::Starting => first_page(device, login, infos, closing),
        Stage::Screens(screens) => screens_page(login, &screens, closing),
        Stage::Browser(sign_in) => browser_page(device, login, &sign_in, closing),
        Stage::Ended {
            signed_in: true, ..
        } => finish_page(device, login, accounts, closing),
        Stage::Ended {
            signed_in: false,
            problem,
        } => not_signed_in_page(login, problem, closing),
    }
}

fn body(s: impl Into<String>) -> Text {
    text(s.into()).text_size(move || px(look::body()))
}

fn strong(s: impl Into<String>) -> Text {
    body(s).font_weight(FontWeight::SEMIBOLD)
}

fn card_button(label: &str, kind: Kind, action: impl Fn() + 'static) -> View {
    widgets::button(label, None, kind, Size::Card).on_press(action)
}

fn row_button(label: &str, action: impl Fn() + 'static) -> View {
    widgets::button(label, None, Kind::Plain, Size::Row).on_press(action)
}

/// The sheet's head: the agent's mark, its title, and a line under it.
fn header(kind: &str, title: String, under: Option<String>) -> View {
    row()
        .gap(px(look::GAP_12))
        .child(agent_mark(kind, || look::icon_card() * 1.6, wp().text))
        .child(
            column()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(look::GAP_2))
                .child(widgets::dialog_title(title))
                .child(under.map(muted)),
        )
}

/// A numbered line of the first page: what the agent will ask.
fn numbered(n: usize, title: &str, detail: &str) -> View {
    row()
        .items_start()
        .gap(px(look::GAP_8))
        .child(
            view()
                .w(px(20.0))
                .h(px(20.0))
                .flex_shrink_0()
                .rounded_full()
                .bg(wp().ink(10.0))
                .items_center()
                .justify_center()
                .child(text(n.to_string()).text_size(move || px(look::small()))),
        )
        .child(
            column()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(look::GAP_2))
                .child(strong(title.to_owned()))
                .child(muted(detail.to_owned())),
        )
}

/// Sandhill's first page: what the agent will ask, and why its own
/// screens, with Cancel and Start.
fn first_page(
    device: &Device,
    login: &Login,
    infos: &[AgentInfo],
    closing: impl Fn() + Clone + 'static,
) -> AnyElement {
    let version = infos
        .iter()
        .find(|info| info.kind == login.kind)
        .and_then(|info| info.version.clone());
    let place = format!(
        "{}{} on {}",
        login.agent(),
        version.map(|v| format!(" {v}")).unwrap_or_default(),
        crate::welcome::host_label(&device.host)
    );
    let under = if login.own {
        place
    } else {
        format!("{} · {place}", login.name)
    };
    let starting = login.stage.get_untracked() == Stage::Starting;
    let go = {
        let device = device.clone();
        let login = login.clone();
        move || start(&device, &login)
    };
    let card = if login.kind == "codex" {
        column()
            .gap(px(look::GAP_12))
            .child(header(&login.kind, "Sign in to Codex".into(), Some(under)))
            .child(body(
                "Codex signs in with your ChatGPT account, in your browser. Codex keeps the sign-in; Sandhill never sees your password.",
            ))
            .child(widgets::dialog_buttons(vec![
                card_button("Cancel", Kind::Plain, closing.clone()),
                widgets::enabled(
                    card_button("Continue in Browser", Kind::Primary, go),
                    !starting,
                ),
            ]))
    } else {
        column()
            .gap(px(look::GAP_12))
            .child(header(
                &login.kind,
                "Sign in to Claude Code".into(),
                Some(under),
            ))
            .child(body(
                "Claude Code signs in by itself, in its own screens, which Sandhill shows here. Your password goes only to claude.ai, in your browser; Sandhill keeps nothing of the sign-in.",
            ))
            .child(
                column()
                    .gap(px(look::GAP_8))
                    .child(numbered(1, "A colour for its screens", "Any one is fine."))
                    .child(numbered(
                        2,
                        "How to sign in",
                        "Choose “Claude account with subscription”.",
                    ))
                    .child(numbered(
                        3,
                        "Authorize in your browser",
                        "Your browser opens claude.ai: press Authorize there, then come back here.",
                    )),
            )
            .child(muted(
                "Why Claude Code's own screens: Anthropic lets apps run Claude Code with your plan, but not sign you in to Claude themselves.",
            ))
            .child(widgets::dialog_buttons(vec![
                card_button("Cancel", Kind::Plain, closing.clone()),
                widgets::enabled(card_button("Start", Kind::Primary, go), !starting),
            ]))
    };
    widgets::dialog(card.test_id("agent-sign-in-start"), closing)
}

/// The steps beside Claude Code's screen, the current one marked and
/// saying what to do.
fn steps_view(current: usize) -> View {
    let p = wp();
    let mut steps = view()
        .w(px(STEPS_WIDTH))
        .flex_shrink_0()
        .gap(px(look::GAP_12))
        .pt(px(4.0))
        .test_id("agent-sign-in-steps");
    for (i, (title, hint)) in claude_steps::STEPS.iter().enumerate() {
        let n = i + 1;
        let on = n == current;
        let mark = if n < current {
            view()
                .w(px(20.0))
                .h(px(20.0))
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .child(icon("check", look::icon, p.ok))
        } else {
            view()
                .w(px(20.0))
                .h(px(20.0))
                .flex_shrink_0()
                .rounded_full()
                .when(on, |v| v.bg(p.text))
                .when(!on, |v| v.border(px(1.0)).border_color(p.line))
                .items_center()
                .justify_center()
                .child(
                    text(n.to_string())
                        .text_size(move || px(look::small()))
                        .text_color(if on { p.bg } else { p.muted }),
                )
        };
        let mut words = column().flex_1().min_w(px(0.0)).gap(px(look::GAP_4)).child(
            body(title.to_string())
                .text_color(if on { p.text } else { p.muted })
                .font_weight(if on {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                }),
        );
        if on {
            words = words.child(muted(hint.to_string()));
        }
        let mut step = row()
            .items_start()
            .gap(px(look::GAP_8))
            .child(mark)
            .child(words);
        if on {
            step = step.test_id("agent-sign-in-step-now");
        }
        steps = steps.child(step);
    }
    steps
}

/// Claude Code's own screen beside its steps.
fn screens_page(
    login: &Login,
    screens: &Screens,
    closing: impl Fn() + Clone + 'static,
) -> AnyElement {
    let p = wp();
    let step = screens.step;
    let title = if login.own {
        "Sign in to Claude Code".to_owned()
    } else {
        format!("Sign in to Claude Code · {}", login.name)
    };
    let card = column()
        .gap(px(look::GAP_12))
        .child(header(&login.kind, title, None))
        .child(
            row()
                .items_start()
                .gap(px(look::GAP_16))
                .child(dynamic(move || steps_view(step.get())))
                .child(
                    column()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(look::GAP_4))
                        .child(muted("Claude Code's own screen"))
                        .child(
                            view()
                                .h(px(SCREEN_HEIGHT))
                                .rounded(px(8.0))
                                .border(px(look::HAIRLINE))
                                .border_color(p.line)
                                .bg(p.ink(4.0))
                                .overflow_hidden()
                                .child(screens.terminal.view("agent-sign-in-terminal")),
                        ),
                ),
        )
        .child(
            row()
                .child(muted(
                    "In Claude Code's screen: ↑ ↓ choose, Return goes on.",
                ))
                .child(view().flex_1())
                .child(card_button("Cancel", Kind::Plain, closing.clone())),
        );
    widgets::dialog_of_width(card, SCREENS_WIDTH, closing)
}

/// Codex's sign-in under way: in this Mac's browser, or for a server the
/// page and the code to enter there. It closes by itself.
fn browser_page(
    device: &Device,
    login: &Login,
    sign_in: &AgentSignIn,
    closing: impl Fn() + Clone + 'static,
) -> AnyElement {
    let p = wp();
    let url = sign_in.url.clone().unwrap_or_default();
    let open = {
        let url = url.clone();
        move || open_page(&url)
    };
    let middle = if let Some(code) = sign_in.code.clone() {
        let host = crate::welcome::host_label(&device.host);
        let shown = url
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .to_owned();
        column()
            .gap(px(look::GAP_8))
            .child(body(format!(
                "Codex runs on {host}, which can't open your browser. On this Mac, open the page and enter this code:"
            )))
            .child(
                row()
                    .gap(px(look::GAP_12))
                    .child(
                        text(code.clone())
                            .font_family(look::mono_family)
                            .text_size(move || px(look::title() + 6.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .select_text()
                            .test_id("agent-sign-in-code"),
                    )
                    .child(row_button("Copy Code", move || {
                        drop(set_clipboard_text(code.clone()))
                    })),
            )
            .child(
                row()
                    .child(muted(shown).select_text())
                    .child(view().flex_1())
                    .child(row_button("Open the Page", open)),
            )
    } else {
        column()
            .gap(px(look::GAP_8))
            .child(
                row()
                    .items_start()
                    .gap(px(look::GAP_8))
                    .child(icon("globe", look::icon_card, p.muted))
                    .child(
                        column()
                            .flex_1()
                            .min_w(px(0.0))
                            .gap(px(look::GAP_2))
                            .child(strong("Finish signing in in your browser"))
                            .child(muted(
                                "Your browser opened ChatGPT's sign-in page. This closes by itself once you're signed in.",
                            )),
                    ),
            )
            .child(
                row()
                    .pl(px(look::icon_card() + look::GAP_8))
                    .child(row_button("Open the Page Again", open))
                    .child(row_button("Copy Link", move || {
                        drop(set_clipboard_text(url.clone()))
                    })),
            )
    };
    let title = if login.own {
        "Sign in to Codex".to_owned()
    } else {
        format!("Sign in to Codex · {}", login.name)
    };
    let card = column()
        .gap(px(look::GAP_12))
        .child(header(&login.kind, title, None))
        .child(middle)
        .child(widgets::dialog_buttons(vec![card_button(
            "Cancel",
            Kind::Plain,
            closing.clone(),
        )]));
    widgets::dialog(card.test_id("agent-sign-in-browser"), closing)
}

/// A plan as the agent reports it, in words: "Team plan", "Plus plan".
pub(super) fn plan_words(plan: Option<&str>) -> Option<String> {
    let plan = plan?.trim();
    if plan.eq_ignore_ascii_case("unknown") {
        return None;
    }
    let mut words: Vec<&str> = plan
        .split(['_', '-', ' '])
        .filter(|w| !w.is_empty())
        .collect();
    if words.last().is_some_and(|w| w.eq_ignore_ascii_case("plan")) {
        words.pop();
    }
    if words.is_empty() {
        return None;
    }
    let words: Vec<String> = words
        .iter()
        .map(|w| {
            let mut letters = w.chars();
            letters.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(letters).collect()
            })
        })
        .collect();
    Some(format!("{} plan", words.join(" ")))
}

/// Sandhill's finish: the account and its plan, and whether new
/// conversations use it.
fn finish_page(
    device: &Device,
    login: &Login,
    accounts: &[AgentAccount],
    closing: impl Fn() + Clone + 'static,
) -> AnyElement {
    let account = accounts.iter().find(|a| a.id == login.account);
    let who = account
        .and_then(|a| a.identity.clone())
        .unwrap_or_else(|| "Your account".into());
    let line = match plan_words(account.and_then(|a| a.plan.as_deref())) {
        Some(plan) => format!("{who} · {plan}"),
        None => who,
    };
    let used = settings::agent_account(&device.host, &login.kind)
        .unwrap_or_else(|| login.kind.clone())
        == login.account;
    let white = AdaptiveColor::new(hex(0xFFFFFF), hex(0xFFFFFF));
    let card = column()
        .gap(px(look::GAP_12))
        .child(
            row()
                .gap(px(look::GAP_12))
                .child(
                    view()
                        .w(px(36.0))
                        .h(px(36.0))
                        .flex_shrink_0()
                        .rounded_full()
                        .bg(wp().ok)
                        .items_center()
                        .justify_center()
                        .child(icon("check", look::icon_card, white)),
                )
                .child(
                    column()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(look::GAP_2))
                        .child(widgets::dialog_title(format!(
                            "Signed in to {}",
                            login.agent()
                        )))
                        .child(muted(line)),
                ),
        )
        .child(used.then(|| {
            body(format!(
                "New conversations with {} use this account.",
                login.agent()
            ))
        }))
        .child(widgets::dialog_buttons(vec![card_button(
            "Done",
            Kind::Primary,
            closing.clone(),
        )]));
    widgets::dialog_of_width(
        card.test_id("agent-sign-in-done"),
        look::CARD_WIDTH,
        closing,
    )
}

/// The sign-in ended without signing in: why, and Done.
fn not_signed_in_page(
    login: &Login,
    problem: Option<String>,
    closing: impl Fn() + Clone + 'static,
) -> AnyElement {
    let card = column()
        .gap(px(look::GAP_12))
        .child(widgets::dialog_title(format!(
            "Not signed in to {}",
            login.agent()
        )))
        .child(error(problem.unwrap_or_else(|| {
            format!("{} ended before the sign-in finished.", login.agent())
        })))
        .child(widgets::dialog_buttons(vec![card_button(
            "Done",
            Kind::Primary,
            closing.clone(),
        )]));
    widgets::dialog_of_width(
        card.test_id("agent-sign-in-ended"),
        look::CARD_WIDTH,
        closing,
    )
}

#[cfg(test)]
mod tests {
    use super::plan_words;

    #[test]
    fn says_plans_in_words() {
        assert_eq!(plan_words(Some("team")).as_deref(), Some("Team plan"));
        assert_eq!(plan_words(Some("plus")).as_deref(), Some("Plus plan"));
        assert_eq!(
            plan_words(Some("claude_max")).as_deref(),
            Some("Claude Max plan")
        );
        assert_eq!(plan_words(Some("Pro plan")).as_deref(), Some("Pro plan"));
        assert_eq!(plan_words(Some("unknown")), None);
        assert_eq!(plan_words(Some("")), None);
        assert_eq!(plan_words(None), None);
    }
}
