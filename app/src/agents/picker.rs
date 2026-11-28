//! The model and effort popup that opens from the model pill in the AI
//! pane's message box (Juanjose, 2026-11-27: built as drawn on
//! `docs/design/ui/model-picker-2/picker-page.html`, after the video he
//! liked, with no stars and the accounts in a menu of their own). One page
//! per agent, the agents' tabs at the top; the levels' names across the
//! top and each model a row of dots under them, the chosen one filled in
//! its family's colour up to its level. Each family shows its newest
//! version; the older ones fold under "Older models". A click picks a
//! model and a level and keeps the popup open; Return picks and closes.
//!
//! This file works out each page and what the keys do; `picker/view.rs`
//! draws it.

use sandhill_proto::AgentAccount;

use super::composer::{Family, ModelChoice, Models, family_of};

#[cfg(test)]
mod tests;
pub(super) mod view;

/// An agent that chooses its model itself, in its own settings: its page
/// lists none of its models and says so (Posit Assistant, when it returns).
pub(super) fn chooses_own_model(kind: &str) -> bool {
    kind == "posit"
}

/// The popup's own state while it is open.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct State {
    /// The agent whose page shows; `None`: the chosen model's.
    pub page: Option<String>,
    /// The agents whose Older models are open.
    pub older: Vec<String>,
    /// The chosen model as the popup opened, when it was an older one: its
    /// row stays under Older models while the popup is open.
    pub pinned: Option<String>,
    /// The accounts' menu, over the popup.
    pub accounts: bool,
    /// Where the keyboard is: nowhere until a key is pressed, unless the
    /// popup came from "/model".
    pub ring: Option<Ring>,
    /// The chosen fill has poured in, once, as the popup opened.
    pub poured: bool,
}

/// Where the keyboard's ring is.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum Ring {
    /// The agents' tabs: ←→ switch page.
    Tabs,
    /// A model's dot, in the page's column `column`.
    Dot {
        id: Option<String>,
        column: usize,
    },
    /// A model with no levels.
    Row(Option<String>),
    Older,
    Account,
}

impl Ring {
    /// The same stop, whatever its column.
    fn same_stop(&self, other: &Ring) -> bool {
        match (self, other) {
            (Ring::Dot { id: a, .. }, Ring::Dot { id: b, .. }) | (Ring::Row(a), Ring::Row(b)) => {
                a == b
            }
            (a, b) => a == b,
        }
    }
}

/// An agent the popup has a page for: its kind, its name and its models.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Offer {
    pub kind: String,
    pub name: String,
    pub models: Models,
}

/// A model's row on its page.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Row {
    pub kind: String,
    pub id: Option<String>,
    pub name: String,
    /// Its levels, lowest first (none: it sets its own).
    pub levels: Vec<String>,
    /// The level it starts with.
    pub usual: Option<String>,
    /// The model chosen now.
    pub chosen: bool,
    /// The page's column its fill reaches, when it is chosen.
    pub level: Option<usize>,
    /// Its family's colour, in the order the agent lists its families
    /// (`None`: no family, grey).
    pub colour: Option<usize>,
    /// Can be picked: offered now, and the conversation's agent's.
    pub usable: bool,
    /// "Not offered now": a conversation's model the agent no longer lists.
    pub gone: bool,
}

impl Row {
    /// Whether it has the level of the page's column `column`.
    pub fn has(&self, columns: &[String], column: usize) -> bool {
        columns.get(column).is_some_and(|c| self.levels.contains(c))
    }
}

/// One agent's page.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Page {
    pub kind: String,
    pub name: String,
    /// Why its models can't be picked here, or that it chooses its own.
    pub note: Option<String>,
    /// The levels' names across the top: every level its models have,
    /// lowest first, so opening Older models never moves them.
    pub columns: Vec<String>,
    /// The newest model of each family, and every model with no family.
    pub newest: Vec<Row>,
    /// The older models that show: all of them with Older models open,
    /// else only the chosen one.
    pub older: Vec<Row>,
    /// How many older models there are.
    pub older_count: usize,
    pub older_open: bool,
    /// The chosen model's level, which a click on another model's name (or
    /// the keyboard's first step onto it) keeps when that model has it.
    pub effort: Option<String>,
}

impl Page {
    /// Every row shown, top to bottom.
    pub fn rows(&self) -> impl Iterator<Item = &Row> {
        self.newest.iter().chain(&self.older)
    }

    /// The row of model `id`.
    pub fn row(&self, id: &Option<String>) -> Option<&Row> {
        self.rows().find(|row| &row.id == id)
    }
}

/// What a page is made from.
pub(super) struct Ask<'a> {
    pub offer: &'a Offer,
    /// The agent, model and level chosen now (model `None`: the agent's
    /// own; level `None`: the model's own).
    pub chosen: (&'a str, Option<&'a str>, Option<&'a str>),
    /// The agent of the conversation open, if one is: another agent's
    /// models need a new conversation.
    pub conversation: Option<&'a str>,
    pub older_open: bool,
    /// The older model that keeps its row while Older models is folded.
    pub pinned: Option<&'a str>,
}

/// The levels in their order, lightest first; a name Sandhill doesn't know
/// goes after them, in the agent's order.
const ORDER: [&str; 8] = [
    "none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra",
];

/// The page's columns: every level of `models`, lowest first.
pub(super) fn columns(models: &Models) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for level in models.models.iter().flat_map(|m| &m.efforts) {
        if !seen.contains(level) {
            seen.push(level.clone());
        }
    }
    seen.sort_by_key(|level| ORDER.iter().position(|o| o == level).unwrap_or(ORDER.len()));
    seen
}

/// Which of `models` are the newest of their family: the highest version
/// (the first listed on a tie), and every model with no family (an alias,
/// a model with no version), which always shows.
pub(super) fn newest(kind: &str, models: &[ModelChoice]) -> Vec<bool> {
    let families: Vec<Option<Family>> = models
        .iter()
        .map(|m| m.id.as_deref().and_then(|id| family_of(kind, id)))
        .collect();
    families
        .iter()
        .enumerate()
        .map(|(i, family)| {
            let Some(f) = family else { return true };
            !families.iter().enumerate().any(|(j, other)| {
                other.as_ref().is_some_and(|g| {
                    j != i && g.key == f.key && (g.newer_than(f) || (j < i && !f.newer_than(g)))
                })
            })
        })
        .collect()
}

/// Each model's family colour: its family's place among the agent's
/// families, in the order it lists them (`None`: no family).
pub(super) fn colours(kind: &str, models: &[ModelChoice]) -> Vec<Option<usize>> {
    let mut keys: Vec<String> = Vec::new();
    models
        .iter()
        .map(|m| {
            let family = m.id.as_deref().and_then(|id| family_of(kind, id))?;
            Some(
                keys.iter()
                    .position(|k| *k == family.key)
                    .unwrap_or_else(|| {
                        keys.push(family.key);
                        keys.len() - 1
                    }),
            )
        })
        .collect()
}

/// The level a model shows chosen: the one its ID carries (an Antigravity
/// sibling's), else the one picked when it has it, else its own, else its
/// first; none when it has no levels. The pill shows the same.
pub(super) fn level_of(
    models: &Models,
    model: &ModelChoice,
    picked: Option<&str>,
) -> Option<String> {
    if model.efforts.is_empty() {
        return None;
    }
    let has = |level: &str| model.efforts.iter().any(|e| e == level);
    models
        .variant_effort(model.id.as_deref())
        .filter(|level| has(level))
        .or(picked.filter(|level| has(level)))
        .or(model.usual.as_deref().filter(|level| has(level)))
        .map(str::to_owned)
        .or_else(|| model.efforts.first().cloned())
}

/// The level a pick of `row` by its name, or the keyboard's step onto it,
/// takes: `effort` (the chosen model's level) when it has it, else its own.
pub(super) fn carried(row: &Row, effort: Option<&str>) -> Option<String> {
    let has = |level: &str| row.levels.iter().any(|l| l == level);
    effort
        .filter(|level| has(level))
        .or(row.usual.as_deref().filter(|level| has(level)))
        .map(str::to_owned)
        .or_else(|| row.levels.first().cloned())
}

/// The page `ask` describes.
pub(super) fn page(ask: &Ask) -> Page {
    let offer = ask.offer;
    let kind = offer.kind.as_str();
    let models = &offer.models;
    let open_here = ask.conversation.is_none_or(|open| open == kind);
    let note = if !open_here {
        let open = ask.conversation.unwrap_or_default();
        let with = super::kind_of(open).map_or(open, |k| k.name);
        Some(format!(
            "{} needs a new conversation; this one is with {with}.",
            offer.name
        ))
    } else if chooses_own_model(kind) {
        Some(format!(
            "{} chooses its model in its own settings.",
            offer.name
        ))
    } else {
        None
    };
    let mut out = Page {
        kind: kind.to_owned(),
        name: offer.name.clone(),
        note,
        columns: Vec::new(),
        newest: Vec::new(),
        older: Vec::new(),
        older_count: 0,
        older_open: ask.older_open,
        effort: None,
    };
    if chooses_own_model(kind) {
        return out;
    }
    out.columns = columns(models);
    // Nothing picked: the model the agent starts with.
    let picked = ask.chosen.1.map(str::to_owned).or_else(|| {
        models
            .models
            .get(models.start)
            .and_then(|model| model.id.clone())
    });
    let newest = newest(kind, &models.models);
    let colours = colours(kind, &models.models);
    // Strongest family first, then each family's versions newest first;
    // an unranked family keeps the agent's order.
    let families: Vec<Option<Family>> = models
        .models
        .iter()
        .map(|m| m.id.as_deref().and_then(|id| family_of(kind, id)))
        .collect();
    let mut order: Vec<usize> = (0..models.models.len()).collect();
    let unranked = ranked(kind).len();
    order.sort_by(|&a, &b| {
        let (ra, rb) = (
            rank(kind, families[a].as_ref()),
            rank(kind, families[b].as_ref()),
        );
        ra.cmp(&rb)
            .then_with(|| match (&families[a], &families[b]) {
                (Some(f), Some(g)) if ra < unranked => {
                    if f.newer_than(g) {
                        std::cmp::Ordering::Less
                    } else if g.newer_than(f) {
                        std::cmp::Ordering::Greater
                    } else {
                        std::cmp::Ordering::Equal
                    }
                }
                _ => std::cmp::Ordering::Equal,
            })
            .then(a.cmp(&b))
    });
    for i in order {
        let model = &models.models[i];
        let chosen =
            kind == ask.chosen.0 && models.same_model(model.id.as_deref(), picked.as_deref());
        let level = chosen
            .then(|| level_of(models, model, ask.chosen.2))
            .flatten();
        if chosen {
            out.effort = level.clone();
        }
        let row = Row {
            kind: kind.to_owned(),
            id: model.id.clone(),
            name: model.label.clone(),
            levels: model.efforts.clone(),
            usual: model.usual.clone(),
            chosen,
            level: level.and_then(|level| out.columns.iter().position(|c| *c == level)),
            colour: colours[i],
            usable: open_here && !model.gone,
            gone: model.gone,
        };
        if newest[i] {
            out.newest.push(row);
        } else {
            out.older_count += 1;
            if ask.older_open
                || row.chosen
                || model.id.as_deref() == ask.pinned.filter(|_| open_here)
            {
                out.older.push(row);
            }
        }
    }
    if out.effort.is_none() && kind == ask.chosen.0 {
        out.effort = ask.chosen.2.map(str::to_owned);
    }
    out
}

/// The families each agent's page lists, strongest first (Juanjose,
/// 2026-11-27: "put Astra above sol"): Claude Code's as Anthropic ranks
/// them; Codex's as Codex describes them (Astra its most capable, Sol its
/// go-to, Terra efficient, Luna fast and affordable).
const STRONGEST_FIRST: [(&str, &[&str]); 2] = [
    (
        "claude",
        &[
            "claude-fable",
            "claude-opus",
            "claude-sonnet",
            "claude-haiku",
        ],
    ),
    ("codex", &["gpt-astra", "gpt-sol", "gpt-terra", "gpt-luna"]),
];

/// `kind`'s ranked families, strongest first.
fn ranked(kind: &str) -> &'static [&'static str] {
    STRONGEST_FIRST
        .iter()
        .find(|(k, _)| *k == kind)
        .map_or(&[], |(_, families)| families)
}

/// A family's place on its page: its rank, or after every ranked family
/// (a family Sandhill doesn't rank, or a model with none).
pub(super) fn rank(kind: &str, family: Option<&Family>) -> usize {
    let known = ranked(kind);
    family
        .and_then(|f| known.iter().position(|k| *k == f.key))
        .unwrap_or(known.len())
}

/// The rising bars' heights, 5 points up to 11 (the pill's level where its
/// words don't fit).
pub(super) fn bar_heights(levels: usize) -> Vec<f32> {
    (0..levels)
        .map(|i| (5.0 + 6.0 * i as f32 / (levels.max(2) - 1) as f32).round())
        .collect()
}

/// A key the popup takes while it is open; the caret stays in the message
/// box, as with the @ list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Key {
    Up,
    Down,
    Left,
    Right,
    Return,
    Escape,
}

impl Key {
    /// The key named as the message box's key events name it.
    pub fn named(name: &str) -> Option<Key> {
        Some(match name {
            "ArrowUp" => Key::Up,
            "ArrowDown" => Key::Down,
            "ArrowLeft" => Key::Left,
            "ArrowRight" => Key::Right,
            "Enter" => Key::Return,
            "Escape" => Key::Escape,
            _ => return None,
        })
    }
}

/// What a key does besides moving the ring.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Act {
    Nothing,
    /// Pick this model at this level (`None`: it has none); `close`, as
    /// Return's pick does.
    Pick {
        row: Row,
        level: Option<String>,
        close: bool,
    },
    /// Show this agent's page.
    Page(String),
    /// Open or fold Older models.
    Older,
    /// Open the accounts' menu.
    Accounts,
    /// Close, keeping what was picked.
    Close,
}

/// The ring's stops, top to bottom: the tabs (with more than one agent),
/// the models that can be picked, Older models, the older ones shown and
/// the account row. A page whose models can't be picked has the tabs and
/// its account row only.
fn stops(page: &Page, tabs: bool, account: bool) -> Vec<Ring> {
    let mut out = Vec::new();
    if tabs {
        out.push(Ring::Tabs);
    }
    if page.note.is_some() {
        if account {
            out.push(Ring::Account);
        }
        return out;
    }
    let stop = |row: &Row| {
        if row.levels.is_empty() {
            Ring::Row(row.id.clone())
        } else {
            Ring::Dot {
                id: row.id.clone(),
                column: 0,
            }
        }
    };
    out.extend(page.newest.iter().filter(|r| r.usable).map(stop));
    if page.older_count > 0 {
        out.push(Ring::Older);
    }
    out.extend(page.older.iter().filter(|r| r.usable).map(stop));
    if account {
        out.push(Ring::Account);
    }
    out
}

/// The ring on `stop`, coming from `from`: on a model's dot it keeps the
/// column it was in, or takes the nearest one the model has (the lighter
/// on a tie); from elsewhere, the chosen level when the model has it, else
/// its own.
fn enter(stop: &Ring, from: Option<&Ring>, page: &Page) -> Ring {
    let Ring::Dot { id, .. } = stop else {
        return stop.clone();
    };
    let Some(row) = page.row(id) else {
        return stop.clone();
    };
    let want = match from {
        Some(Ring::Dot { column, .. }) => *column,
        _ => {
            let level = if row.chosen {
                row.level.and_then(|c| page.columns.get(c).cloned())
            } else {
                carried(row, page.effort.as_deref())
            };
            level
                .and_then(|level| page.columns.iter().position(|c| *c == level))
                .unwrap_or(0)
        }
    };
    let column = (0..page.columns.len())
        .filter(|c| row.has(&page.columns, *c))
        .min_by_key(|c| (c.abs_diff(want), *c))
        .unwrap_or(0);
    Ring::Dot {
        id: id.clone(),
        column,
    }
}

/// `key` pressed with the ring at `ring` (`None`: not shown yet) on `page`;
/// `tabs` are the agents' tabs in order, `account` whether the page has
/// its account row. ↑↓ go between the stops, ←→ along a model's dots
/// (skipping levels it doesn't have) or between the tabs; Return picks
/// the ringed dot and closes (before any arrow, as a Mac menu opened with
/// the pointer does, it only closes); Escape closes.
pub(super) fn press(
    ring: Option<&Ring>,
    key: Key,
    page: &Page,
    tabs: &[String],
    account: bool,
) -> (Option<Ring>, Act) {
    let kept = ring.cloned();
    if key == Key::Escape {
        return (kept, Act::Close);
    }
    let stops = stops(page, tabs.len() > 1, account);
    let Some(at) = ring else {
        if key == Key::Return {
            return (None, Act::Close);
        }
        // The first arrow shows the ring, on the chosen model.
        let first = stops
            .iter()
            .find(|s| match s {
                Ring::Dot { id, .. } | Ring::Row(id) => page.row(id).is_some_and(|r| r.chosen),
                _ => false,
            })
            .or_else(|| {
                stops
                    .iter()
                    .find(|s| matches!(s, Ring::Dot { .. } | Ring::Row(_)))
            })
            .or(stops.first());
        return (first.map(|s| enter(s, None, page)), Act::Nothing);
    };
    let index = stops.iter().position(|s| s.same_stop(at));
    match key {
        Key::Up | Key::Down => {
            let next = match index {
                Some(i) if key == Key::Down => stops.get(i + 1),
                Some(i) => i.checked_sub(1).and_then(|i| stops.get(i)),
                None => stops.first(),
            };
            match next {
                Some(stop) => (Some(enter(stop, Some(at), page)), Act::Nothing),
                None => (kept, Act::Nothing),
            }
        }
        Key::Left | Key::Right => {
            let right = key == Key::Right;
            match at {
                Ring::Tabs => {
                    let here = tabs.iter().position(|k| *k == page.kind);
                    let next = here
                        .and_then(|h| {
                            if right {
                                h.checked_add(1)
                            } else {
                                h.checked_sub(1)
                            }
                        })
                        .and_then(|n| tabs.get(n));
                    match next {
                        Some(kind) => (kept, Act::Page(kind.clone())),
                        None => (kept, Act::Nothing),
                    }
                }
                Ring::Dot { id, column } => {
                    let Some(row) = page.row(id) else {
                        return (kept, Act::Nothing);
                    };
                    let next = if right {
                        (column + 1..page.columns.len()).find(|c| row.has(&page.columns, *c))
                    } else {
                        (0..*column).rev().find(|c| row.has(&page.columns, *c))
                    };
                    match next {
                        Some(column) => (
                            Some(Ring::Dot {
                                id: id.clone(),
                                column,
                            }),
                            Act::Nothing,
                        ),
                        None => (kept, Act::Nothing),
                    }
                }
                _ => (kept, Act::Nothing),
            }
        }
        Key::Return => match at {
            Ring::Dot { id, column } => match page.row(id).filter(|r| r.usable) {
                Some(row) => (
                    kept,
                    Act::Pick {
                        row: row.clone(),
                        level: page.columns.get(*column).cloned(),
                        close: true,
                    },
                ),
                None => (kept, Act::Nothing),
            },
            Ring::Row(id) => match page.row(id).filter(|r| r.usable) {
                Some(row) => (
                    kept,
                    Act::Pick {
                        row: row.clone(),
                        level: None,
                        close: true,
                    },
                ),
                None => (kept, Act::Nothing),
            },
            Ring::Older => (kept, Act::Older),
            Ring::Account => (kept, Act::Accounts),
            Ring::Tabs => match stops.get(1) {
                Some(stop) => (Some(enter(stop, Some(at), page)), Act::Nothing),
                None => (kept, Act::Nothing),
            },
        },
        Key::Escape => (kept, Act::Close),
    }
}

/// An account in the accounts' menu.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct AccountRow {
    pub account: AgentAccount,
    /// The account used now: its check.
    pub chosen: bool,
    /// "Default for new chats".
    pub for_new_chats: bool,
    /// Signed in, or not known to be signed out; else "Sign in on Agents".
    pub usable: bool,
}

/// `kind`'s accounts, `current` the one used now and `for_new_chats` the
/// one new conversations start with.
pub(super) fn account_rows(
    accounts: &[AgentAccount],
    kind: &str,
    current: &str,
    for_new_chats: &str,
) -> Vec<AccountRow> {
    accounts
        .iter()
        .filter(|account| account.kind == kind)
        .map(|account| AccountRow {
            chosen: account.id == current,
            for_new_chats: account.id == for_new_chats,
            usable: account.signed_in != Some(false),
            account: account.clone(),
        })
        .collect()
}

/// The account row at the popup's foot: "Codex account" and the name of
/// the account used now; none while the agent has no accounts listed.
pub(super) fn account_line(agent: &str, rows: &[AccountRow]) -> Option<(String, String)> {
    let shown = rows
        .iter()
        .find(|row| row.chosen)
        .or_else(|| rows.iter().find(|row| row.for_new_chats))
        .or_else(|| rows.first())?;
    Some((format!("{agent} account"), shown.account.name.clone()))
}
