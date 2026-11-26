use nsh_core::prelude::*;
use sandhill_proto::{AgentAccount, Call, UsageRow, UsageStats, UsageTotals};
use serde_json::Value;

use super::{Device, button, caption, column, error, muted, row};
use crate::{
    agents,
    icons::agent as agent_mark,
    look, settings,
    welcome::widgets::{self, wp},
};

const PERIODS: [(u32, &str); 4] = [
    (7, "7 days"),
    (30, "30 days"),
    (90, "90 days"),
    (365, "1 year"),
];

#[derive(Clone)]
struct Usage {
    device: Device,
    days: Signal<usize>,
    stats: Signal<Option<Result<UsageStats, String>>>,
    accounts: Signal<Vec<AgentAccount>>,
    quota: Signal<Option<String>>,
    confirmation: Signal<Option<String>>,
    problem: Signal<Option<String>>,
    refreshing: Signal<bool>,
}

pub(super) fn page(device: Device) -> AnyElement {
    let state = Usage {
        device,
        days: signal(0),
        stats: signal(None),
        accounts: signal(Vec::new()),
        quota: signal(None),
        confirmation: signal(None),
        problem: signal(None),
        refreshing: signal(false),
    };
    let query = state.clone();
    effect(move || query.load_stats(query.days.get()));
    state.load_quota(false, None);
    dynamic(move || content(&state)).into_element()
}

impl Usage {
    fn load_stats(&self, period: usize) {
        self.stats.set(None);
        let days = PERIODS[period].0;
        let tz_offset_minutes = chrono::Local::now().offset().local_minus_utc() / 60;
        let done = self.device.daemon.call::<UsageStats>(Call::UsageStats {
            days,
            tz_offset_minutes,
        });
        let this = self.clone();
        self.device.task(async move {
            let reply = done.await;
            if this.days.get_untracked() == period {
                this.stats.set(Some(
                    reply.map_err(|err| format!("Could not read usage: {err:#}")),
                ));
            }
        });
    }

    fn load_quota(&self, refresh: bool, kind: Option<String>) {
        if self.refreshing.get_untracked() {
            return;
        }
        if refresh {
            self.refreshing.set(true);
        }
        let ids = if refresh {
            Some(self.accounts.with_untracked(|all| {
                all.iter()
                    .filter(|a| {
                        !agents::turned_off(&a.kind)
                            && kind.as_ref().is_none_or(|kind| a.kind == *kind)
                    })
                    .map(|a| a.id.clone())
                    .collect()
            }))
        } else {
            None
        };
        let asked = if ids.as_ref().is_some_and(Vec::is_empty) {
            self.refreshing.set(false);
            return;
        } else {
            self.device
                .daemon
                .call::<Vec<AgentAccount>>(Call::ListAgentAccounts { refresh, ids })
        };
        let this = self.clone();
        self.device.task(async move {
            match asked.await {
                Ok(accounts) if refresh => this.accounts.update(|all| {
                    for account in accounts {
                        if let Some(old) = all.iter_mut().find(|old| old.id == account.id) {
                            *old = account;
                        } else {
                            all.push(account);
                        }
                    }
                }),
                Ok(accounts) => this.accounts.set(accounts),
                Err(err) => this
                    .problem
                    .set(Some(format!("Could not read plan limits: {err:#}"))),
            }
            if refresh {
                this.refreshing.set(false);
            }
        });
    }

    fn redeem(&self, id: String, credit: Option<String>) {
        if self.refreshing.get_untracked() {
            return;
        }
        self.refreshing.set(true);
        self.problem.set(None);
        self.confirmation.set(None);
        let done = self
            .device
            .daemon
            .call::<Value>(Call::UseAgentReset { id, credit });
        let s = self.clone();
        self.device.task(async move {
            s.refreshing.set(false);
            match done.await {
                Ok(value) => {
                    if let Ok(account) =
                        serde_json::from_value::<AgentAccount>(value["account"].clone())
                    {
                        s.accounts.update(|all| {
                            if let Some(old) = all.iter_mut().find(|old| old.id == account.id) {
                                *old = account;
                            }
                        });
                    }
                    let outcome = match value["outcome"].as_str() {
                        Some("reset") => "Usage reset.",
                        Some("nothingToReset") => "There was no usage to reset.",
                        Some("noCredit" | "alreadyRedeemed") => {
                            "This banked reset is no longer available."
                        }
                        _ => "Codex updated this account.",
                    };
                    s.problem.set(Some(outcome.into()));
                }
                Err(err) => s
                    .problem
                    .set(Some(format!("Could not use the reset: {err:#}"))),
            }
        });
    }
}

fn content(s: &Usage) -> View {
    let refresh = s.clone();
    let days = s.days;
    let mut content = column()
        .test_id("welcome-usage-page")
        .child(super::card().child(quota(s)))
        .child(
            row()
                .flex_wrap()
                .child(widgets::choice_tabs(
                    &PERIODS.map(|(_, label)| label),
                    Some(days.get()),
                    move |n| days.set(n),
                ))
                .child(button("Refresh", move || {
                    refresh.load_stats(days.get_untracked());
                    refresh.load_quota(true, None);
                })),
        );
    if let Some(problem) = s.problem.get() {
        content = content.child(muted(problem));
    }
    content.child(match s.stats.get() {
        None => column().child(muted("Reading…")),
        Some(Err(problem)) => column().child(error(problem)),
        Some(Ok(stats)) if stats.first_ms.is_none() => super::card().child(muted("Nothing recorded yet. Sandhill counts the tokens and cost estimates reported by agents in conversations on this device.")),
        Some(Ok(stats)) => figures(&stats),
    })
}

fn quota(s: &Usage) -> View {
    let now = chrono::Utc::now().timestamp_millis();
    let accounts = s.accounts.get();
    let active = s.quota.get();
    let mut capsules = row().flex_wrap();
    for kind in ["claude", "codex"]
        .into_iter()
        .filter(|kind| !agents::turned_off(kind))
    {
        let preferred = settings::agent_account(&s.device.host, kind);
        let account = accounts
            .iter()
            .find(|a| a.kind == kind && a.id == preferred.as_deref().unwrap_or(kind))
            .or_else(|| accounts.iter().find(|a| a.kind == kind && a.default));
        let windows = account.map(windows).unwrap_or_default();
        let selected = s.quota;
        let name = agents::kind_of(kind).map_or(kind, |k| k.name);
        let mut chip = look::capsule(look::control_card())
            .px(px(look::GAP_8))
            .gap(px(look::GAP_6))
            .role(AccessibilityRole::Button)
            .label(name.to_owned())
            .cursor_pointer()
            .child(agent_mark(kind, look::ICON, wp().text))
            .child(caption(name))
            .on_press(move || {
                selected.set(
                    (selected.get_untracked().as_deref() != Some(kind)).then(|| kind.to_owned()),
                )
            });
        for label in ["5h", "7d"] {
            let left = windows
                .iter()
                .find(|window| window.duration == label)
                .and_then(|window| window.remaining(now));
            chip = chip.child(muted(label)).child(
                widgets::small(
                    left.map_or("–".into(), |value| format!("{value:.0}%")),
                    quota_color(left),
                )
                .tabular_nums(),
            );
        }
        capsules = capsules.child(chip);
    }
    let mut body = column().child(caption("Plan limits")).child(capsules);
    if let Some(kind) = active {
        let refresh = s.clone();
        let latest = accounts
            .iter()
            .filter(|a| a.kind == kind)
            .filter_map(observed)
            .max();
        let again = kind.clone();
        body = body.child(
            row()
                .child(widgets::enabled(
                    button(
                        if s.refreshing.get() {
                            "Refreshing…"
                        } else {
                            "Refresh"
                        },
                        move || refresh.load_quota(true, Some(again.clone())),
                    ),
                    !s.refreshing.get(),
                ))
                .child(muted(latest.map_or_else(
                    || "Not checked yet".into(),
                    |at| {
                        if now - at < 60_000 {
                            "Updated just now".into()
                        } else {
                            format!("Updated {} ago", countdown((now - at) / 1000))
                        }
                    },
                ))),
        );
        for account in accounts.iter().filter(|a| a.kind == kind) {
            body = body.child(quota_account(s, account, now));
        }
    }
    body
}

fn quota_account(s: &Usage, account: &AgentAccount, now: i64) -> View {
    let mut head = row().child(
        column()
            .flex_1()
            .min_w(px(0.0))
            .child(caption(&account.name))
            .child(account.identity.as_ref().map(|id| muted(id.clone()))),
    );
    // A signed-out login account offers Sign In on its card, as today's app.
    if account.method == "login" && account.signed_in != Some(true) {
        let device = s.device.clone();
        let problem = s.problem;
        let account = account.clone();
        head = head.child(
            button("Sign In", move || {
                super::accounts::Accounts::sign_in_from(device.clone(), account.clone(), problem)
            })
            .test_id("quota-sign-in"),
        );
    }
    let mut box_ = super::card().child(head);
    for window in windows(account) {
        let left = window.remaining(now);
        let suffix = match (left, window.reset) {
            (Some(_), Some(reset)) => format!(" · resets in {}", countdown((reset - now) / 1000)),
            (None, _) => " · last known".into(),
            _ => String::new(),
        };
        let label = window
            .used
            .map_or("–".into(), |used| format!("{:.0}% left", 100.0 - used));
        box_ = box_.child(
            row()
                .child(muted(window.label).w(px(106.0)))
                .child(
                    view()
                        .flex_1()
                        .h(px(look::GAP_8))
                        .rounded(px(look::GAP_4))
                        .bg(wp().ink(look::ROW_HOVER))
                        .child(
                            view()
                                .h_full()
                                .rounded(px(look::GAP_4))
                                .w(relative((100.0 - window.used.unwrap_or(100.0)) / 100.0))
                                .bg(quota_color(left)),
                        ),
                )
                .child(muted(format!("{label}{suffix}"))),
        );
    }
    if account.kind == "claude" {
        box_ = box_.child(button("Claude Settings → Usage", || {
            drop(open_url("https://claude.ai/settings/usage"));
        }));
    }
    if let Some(credits) = account
        .usage
        .as_ref()
        .and_then(|u| u["reset_credits"].as_object())
        && let Some(n) = credits.get("available").and_then(Value::as_u64)
    {
        let expires = credits.get("expires_at").and_then(timestamp);
        let time = expires.filter(|at| *at > now).map_or_else(
            || "no upcoming expiry reported".into(),
            |at| format!("next expires in {}", countdown((at - now) / 1000)),
        );
        box_ = box_.child(muted(if n == 0 {
            "No banked resets".into()
        } else {
            format!("{n} banked · {time}")
        }));
        if n > 0 {
            let id = account.id.clone();
            let pick = s.confirmation;
            if pick.get().as_ref() == Some(&id) {
                let state = s.clone();
                let credit = credits
                    .get("next_id")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                // Using a banked reset removes nothing: not the red verb.
                box_ = box_.child(super::confirm_row(
                    "Use this account’s next banked reset now?".into(),
                    "Use Now",
                    false,
                    move || pick.set(None),
                    move || state.redeem(id.clone(), credit.clone()),
                ));
            } else {
                box_ = box_.child(button("Use Now…", move || pick.set(Some(id.clone()))));
            }
        }
    }
    let running = s
        .device
        .w
        .projects_open()
        .into_iter()
        .find(|(wb, host, _)| host == &s.device.host && wb.agents.can_switch(&account.kind))
        .map(|(wb, _, _)| wb);
    if let Some(wb) = running {
        let account = account.clone();
        box_ = box_.child(button("Switch Conversation", move || {
            wb.agents.switch_account(&wb, account.clone())
        }));
    } else if settings::agent_account(&s.device.host, &account.kind)
        .as_deref()
        .unwrap_or(&account.kind)
        != account.id
    {
        let state = s.clone();
        let account = account.clone();
        box_ = box_.child(button("Use for New Chats", move || {
            if let Err(err) =
                settings::set_agent_account(&state.device.host, &account.kind, Some(&account.id))
            {
                state.problem.set(Some(err));
            } else {
                state.accounts.update(|_| {});
            }
        }));
    }
    box_
}

fn observed(account: &AgentAccount) -> Option<i64> {
    account.usage.as_ref()?["observed_at_ms"].as_i64()
}

struct WindowLimit {
    label: String,
    duration: String,
    used: Option<f32>,
    reset: Option<i64>,
    requires_reset: bool,
    observed: i64,
}

impl WindowLimit {
    fn remaining(&self, now: i64) -> Option<f32> {
        if self.observed <= 0
            || self.observed > now
            || self.reset.map_or(self.requires_reset, |at| at <= now)
        {
            return None;
        }
        self.used.map(|used| 100.0 - used)
    }
}

fn windows(account: &AgentAccount) -> Vec<WindowLimit> {
    let Some(raw) = account
        .usage
        .as_ref()
        .and_then(|u| u["rate_limits"].as_object())
    else {
        return Vec::new();
    };
    raw.iter()
        .map(|(key, value)| {
            let minutes = value["window_minutes"].as_u64().or(match key.as_str() {
                "five_hour" => Some(300),
                "seven_day" => Some(10080),
                _ => None,
            });
            let label = value["label"].as_str().unwrap_or(key).to_owned();
            let duration = match minutes {
                Some(n) if n > 0 && n % 1440 == 0 => format!("{}d", n / 1440),
                Some(n) if n > 0 && n % 60 == 0 => format!("{}h", n / 60),
                Some(n) if n > 0 => format!("{n}m"),
                _ => label.clone(),
            };
            WindowLimit {
                label,
                duration,
                used: value["used_percentage"]
                    .as_f64()
                    .filter(|n| (0.0..=100.0).contains(n))
                    .map(|n| n as f32),
                reset: timestamp(&value["resets_at"]),
                requires_reset: !value["resets_at"].is_null(),
                observed: value["observed_at_ms"]
                    .as_i64()
                    .or_else(|| observed(account))
                    .unwrap_or_default(),
            }
        })
        .collect()
}

fn timestamp(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .and_then(|seconds| seconds.checked_mul(1000))
        .or_else(|| {
            chrono::DateTime::parse_from_rfc3339(value.as_str()?)
                .ok()
                .map(|at| at.timestamp_millis())
        })
}

fn countdown(seconds: i64) -> String {
    if seconds >= 86400 {
        format!("{}d {}h", seconds / 86400, seconds % 86400 / 3600)
    } else if seconds >= 3600 {
        format!("{}h {}m", seconds / 3600, seconds % 3600 / 60)
    } else {
        format!("{}m", seconds.max(0).cast_unsigned().div_ceil(60))
    }
}

fn quota_color(left: Option<f32>) -> AdaptiveColor {
    let p = wp();
    match left {
        Some(left) if left >= 30.0 => p.ok,
        Some(left) if left >= 10.0 => p.warn,
        Some(_) => p.err,
        None => p.faint,
    }
}

fn figures(stats: &UsageStats) -> View {
    let t = &stats.totals;
    let active = stats.days.iter().filter(|d| d.totals.requests > 0).count();
    let mut cards = row().flex_wrap();
    for (title, amount) in [
        ("Requests", count(t.requests)),
        ("Tokens in", count(t.input + t.cache_read + t.cache_write)),
        ("Tokens out", count(t.output + t.reasoning)),
        ("Cache rate", format!("{:.0}%", t.cache_rate() * 100.0)),
        ("Estimated cost", dollars(t)),
        ("Active days", active.to_string()),
    ] {
        cards = cards.child(
            super::card()
                .flex_1()
                .min_w(px(83.0))
                .child(caption(amount))
                .child(muted(title)),
        );
    }
    let max = stats
        .days
        .iter()
        .map(|d| d.totals.tokens())
        .max()
        .unwrap_or(0)
        .max(1) as f32;
    let mut chart = row().h(px(104.0)).gap(px(1.0)).items_end();
    for day in &stats.days {
        let label = format!("{} · {} tokens", day.day, count(day.totals.tokens()));
        let mut bar = view().w_full().flex_col_reverse().h_full();
        for (kind, amount) in &day.agents {
            bar = bar.child(
                view()
                    .w_full()
                    .h(relative(*amount as f32 / max))
                    .bg(agent_color(kind)),
            );
        }
        chart = chart.child(
            view()
                .flex_1()
                .h_full()
                .min_w(px(0.0))
                .tooltip(look::tip(&label))
                .child(bar),
        );
    }
    column()
        .child(cards)
        .child(super::card().child(caption("Tokens by day")).child(chart))
        .child(usage_table("By agent and model", &stats.models))
        .child(usage_table("By project", &stats.projects))
}

fn usage_table(title: &str, entries: &[UsageRow]) -> View {
    let mut table = super::card().child(caption(title));
    for item in entries {
        let name = agents::kind_of(&item.agent).map_or_else(
            || item.label.clone(),
            |kind| format!("{} · {}", kind.name, item.label),
        );
        table = table.child(
            row()
                .child(muted(name).flex_1())
                .child(muted(format!("{} requests", count(item.totals.requests))))
                .child(muted(format!("{} tokens", count(item.totals.tokens()))))
                .child(muted(dollars(&item.totals))),
        );
    }
    table
}

fn count(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1_000..=9_999 => format!("{},{:03}", n / 1000, n % 1000),
        10_000..=999_999 => format!("{:.0}K", n as f64 / 1e3),
        1_000_000..=999_999_999 => format!("{:.1}M", n as f64 / 1e6),
        _ => format!("{:.1}B", n as f64 / 1e9),
    }
}

fn dollars(totals: &UsageTotals) -> String {
    if totals.requests > 0 && totals.unpriced == totals.requests {
        return "–".into();
    }
    match totals.cost {
        cost if cost <= 0.0 => "$0".into(),
        cost if cost < 0.01 => "<$0.01".into(),
        cost if cost < 100.0 => format!("${cost:.2}"),
        cost => format!("${}", count(cost.round() as u64)),
    }
}

fn agent_color(agent: &str) -> AdaptiveColor {
    let hex = match agent {
        "claude" => 0xd97757,
        "codex" => 0x10a37f,
        "omp" => 0x8b6cd8,
        "pi" => 0x3b82f6,
        "openscience" => 0xe0a526,
        "antigravity" => 0x4285f4,
        _ => return wp().muted,
    };
    let color = rgb(hex).to_hsla();
    AdaptiveColor::new(color, color)
}
