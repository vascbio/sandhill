//! The model and effort popup that opens from the model pill in the AI
//! pane's message box (Juanjose, 2026-11-27: direction B of
//! `docs/design/ui/model-picker/picker-page.html`). One list of models,
//! Favorites first and then each agent under its name, its models in the
//! agent's own order; beside it the chosen model's effort levels, each
//! named, with bars that rise to the strongest. Picking a model keeps the
//! popup open so its levels show; picking a level closes it. The account
//! is a row at the foot that opens the accounts in place.
//!
//! This file works out what the popup lists and what its keys do;
//! `picker/view.rs` draws it.

use sandhill_proto::AgentAccount;

use super::composer::{ModelChoice, Models};

#[cfg(test)]
mod tests;
pub(super) mod view;

/// An agent that chooses its model itself, in its own settings: the popup
/// lists none of its models and says so (Posit Assistant, when it returns).
pub(super) fn chooses_own_model(kind: &str) -> bool {
    kind == "posit"
}

/// The popup's own state while it is open.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct State {
    /// The accounts, shown in place of the models.
    pub accounts: bool,
    /// Where the keyboard is: nowhere until a key is pressed, unless the
    /// popup came from "/model".
    pub keys: Option<Keys>,
}

/// An agent the popup lists: its kind, its name and its models (with the
/// levels of the model asked about).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Offer {
    pub kind: String,
    pub name: String,
    pub models: Models,
}

/// What the models column is made from.
pub(super) struct Lists<'a> {
    /// The agents turned on, in the popup's order (alphabetical).
    pub agents: &'a [Offer],
    /// "kind:id", in the order they were starred.
    pub favourites: &'a [String],
    /// The agent of the conversation open, if one is: another agent's
    /// models need a new conversation.
    pub conversation: Option<&'a str>,
    /// The agent and model chosen now (`None`: the agent's own default).
    pub chosen: (&'a str, Option<&'a str>),
}

/// One line of the models column.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum Line {
    /// A group's name: Favorites (no agent), or an agent's, with its mark.
    Heading {
        kind: Option<String>,
        name: String,
    },
    /// A sentence under an agent's name.
    Note(String),
    Model(Row),
}

/// A model's row.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Row {
    /// In Favorites (led by the agent's mark), not under its agent.
    pub in_favourites: bool,
    pub kind: String,
    pub id: Option<String>,
    pub name: String,
    /// The model chosen now: the check before its name.
    pub chosen: bool,
    /// Starred: its star shows, filled.
    pub favourite: bool,
    /// Can be picked: offered now, and not another agent's while a
    /// conversation is open.
    pub usable: bool,
    /// "Not offered now": the agent's list is in and doesn't have it.
    pub gone: bool,
    /// "Default": the model Codex starts with.
    pub default: bool,
}

impl Row {
    /// Where the keyboard is while on this row.
    pub fn at(&self) -> At {
        At {
            in_favourites: self.in_favourites,
            kind: self.kind.clone(),
            id: self.id.clone(),
        }
    }

    /// What picking it chooses.
    pub fn choice(&self) -> ModelChoice {
        ModelChoice {
            id: self.id.clone(),
            label: self.name.clone(),
            gone: self.gone,
        }
    }

    /// Its favourite's key, "kind:id"; a model with no ID (an agent's
    /// default while its list loads) has no star.
    pub fn favourite_key(&self) -> Option<String> {
        self.id.as_ref().map(|id| format!("{}:{id}", self.kind))
    }
}

/// The models column: Favorites (when there are any), then each agent under
/// its name, in its own order. Inside a conversation another agent's models
/// are faint, under a line saying why.
pub(super) fn lines(lists: &Lists) -> Vec<Line> {
    let open_to = |kind: &str| lists.conversation.is_none_or(|open| open == kind);
    // Nothing picked: the model the agent starts with.
    let chosen = |kind: &str, models: &Models, id: Option<&str>| {
        let picked = lists.chosen.1.map(str::to_owned).or_else(|| {
            models
                .models
                .get(models.start)
                .and_then(|model| model.id.clone())
        });
        kind == lists.chosen.0 && models.same_model(id, picked.as_deref())
    };
    let mut out = Vec::new();
    let mut starred: Vec<Row> = Vec::new();
    for key in lists.favourites {
        let Some((kind, id)) = key.split_once(':') else {
            continue;
        };
        let Some(offer) = lists.agents.iter().find(|a| a.kind == kind) else {
            continue;
        };
        if chooses_own_model(kind)
            || starred
                .iter()
                .any(|row| row.kind == kind && row.id.as_deref() == Some(id))
        {
            continue;
        }
        let choice = offer.models.choice(id);
        starred.push(Row {
            in_favourites: true,
            kind: kind.to_owned(),
            id: Some(id.to_owned()),
            name: choice.label,
            chosen: chosen(kind, &offer.models, Some(id)),
            favourite: true,
            usable: open_to(kind) && !choice.gone,
            gone: choice.gone,
            default: false,
        });
    }
    if !starred.is_empty() {
        out.push(Line::Heading {
            kind: None,
            name: "Favorites".into(),
        });
        out.extend(starred.into_iter().map(Line::Model));
    }
    for offer in lists.agents {
        out.push(Line::Heading {
            kind: Some(offer.kind.clone()),
            name: offer.name.clone(),
        });
        if let Some(open) = lists.conversation.filter(|open| *open != offer.kind) {
            let with = super::kind_of(open).map_or(open, |k| k.name);
            out.push(Line::Note(format!(
                "{} needs a new conversation; this one is with {with}.",
                offer.name
            )));
        }
        if chooses_own_model(&offer.kind) {
            out.push(Line::Note(format!(
                "{} chooses its model in its own settings.",
                offer.name
            )));
            continue;
        }
        let models = &offer.models;
        for (i, model) in models.models.iter().enumerate() {
            let key = model.id.as_ref().map(|id| format!("{}:{id}", offer.kind));
            out.push(Line::Model(Row {
                in_favourites: false,
                kind: offer.kind.clone(),
                id: model.id.clone(),
                name: model.label.clone(),
                chosen: chosen(&offer.kind, models, model.id.as_deref()),
                favourite: key.is_some_and(|key| lists.favourites.contains(&key)),
                usable: open_to(&offer.kind) && !model.gone,
                gone: model.gone,
                // Codex says which model it starts with; Claude Code's
                // start is Sandhill's own.
                default: offer.kind == "codex" && models.listed && i == models.start,
            }));
        }
    }
    out
}

/// The rows the keyboard goes through: the models that can be picked.
fn usable(lines: &[Line]) -> Vec<&Row> {
    lines
        .iter()
        .filter_map(|line| match line {
            Line::Model(row) if row.usable => Some(row),
            _ => None,
        })
        .collect()
}

/// The chosen model's row (its Favorites row when it is starred).
pub(super) fn chosen_row(lines: &[Line]) -> Option<&Row> {
    lines.iter().find_map(|line| match line {
        Line::Model(row) if row.chosen => Some(row),
        _ => None,
    })
}

/// The levels column: the chosen model's levels, or why there are none.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum Levels {
    /// "Codex sets its own effort.": a model with no levels, or an agent
    /// that chooses its own model.
    Own(String),
    /// The levels as the agent lists them, lowest first, and the chosen one.
    List { levels: Vec<String>, chosen: usize },
}

impl Levels {
    /// How many there are.
    pub fn len(&self) -> usize {
        match self {
            Levels::Own(_) => 0,
            Levels::List { levels, .. } => levels.len(),
        }
    }

    /// The chosen level, when there are levels.
    pub fn chosen(&self) -> Option<usize> {
        match self {
            Levels::Own(_) => None,
            Levels::List { chosen, .. } => Some(*chosen),
        }
    }

    /// What the column shows, apart from which level is chosen: a change of
    /// it fades the column across.
    pub fn set(&self) -> Result<Vec<String>, String> {
        match self {
            Levels::Own(line) => Err(line.clone()),
            Levels::List { levels, .. } => Ok(levels.clone()),
        }
    }
}

/// The chosen model's levels: the ones `offer` lists for it, in its order,
/// whatever their number.
pub(super) fn levels(offer: &Offer, model: Option<&str>, effort: Option<&str>) -> Levels {
    if chooses_own_model(&offer.kind) || offer.models.efforts.is_empty() {
        return Levels::Own(format!("{} sets its own effort.", offer.name));
    }
    Levels::List {
        levels: offer.models.efforts.clone(),
        chosen: chosen_level(&offer.models, model, effort),
    }
}

/// Which level is chosen: the one the model's ID carries, else the one
/// picked, else the model's own; the first while none of them is listed.
/// The pill's bars show the same.
pub(super) fn chosen_level(models: &Models, model: Option<&str>, effort: Option<&str>) -> usize {
    let chosen = models
        .variant_effort(model)
        .or(effort)
        .unwrap_or(&models.recommended);
    models
        .efforts
        .iter()
        .position(|level| level == chosen)
        .unwrap_or(0)
}

/// Whether picking `level` changes anything: only when it isn't the level
/// already picked. The one shown without a pick (the model's own, or the
/// first while the list loads) counts, so picking it records it: before,
/// picking "Low" while the list loaded did nothing, and "Medium" showed
/// once it arrived.
pub(super) fn level_pick_counts(picked: Option<&str>, level: &str) -> bool {
    picked != Some(level)
}

/// The rising bars' heights, 5 points up to 11.
pub(super) fn bar_heights(levels: usize) -> Vec<f32> {
    (0..levels)
        .map(|i| (5.0 + 6.0 * i as f32 / (levels.max(2) - 1) as f32).round())
        .collect()
}

/// Whether a level row's bars are warm: the strongest level, picked.
pub(super) fn warm(level: usize, levels: usize, chosen: usize) -> bool {
    levels > 1 && level + 1 == levels && level == chosen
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

/// The column the keyboard is in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) enum Column {
    #[default]
    Models,
    Levels,
}

/// A model row's place, whatever else about it changes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct At {
    pub in_favourites: bool,
    pub kind: String,
    pub id: Option<String>,
}

/// Where the keyboard is, shown as a wash and a ring.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Keys {
    pub column: Column,
    /// The model row; `None` is the chosen model's.
    pub model: Option<At>,
    /// The level; `None` is the chosen one.
    pub level: Option<usize>,
}

impl Keys {
    /// On the chosen model, as the popup opens from "/model".
    pub fn on_chosen() -> Keys {
        Keys::default()
    }

    /// The model row the ring is on, in the models column.
    pub fn model_row<'a>(&self, lines: &'a [Line]) -> Option<&'a Row> {
        if self.column != Column::Models {
            return None;
        }
        match &self.model {
            Some(at) => usable(lines).into_iter().find(|row| &row.at() == at),
            None => chosen_row(lines).filter(|row| row.usable),
        }
    }

    /// The level the ring is on, in the levels column.
    pub fn level_row(&self, levels: &Levels) -> Option<usize> {
        let count = levels.len();
        (self.column == Column::Levels && count > 0)
            .then(|| self.level.or(levels.chosen()).unwrap_or(0).min(count - 1))
    }
}

/// What a key does besides moving the ring.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Act {
    Nothing,
    /// Pick this model; the popup stays open with its levels.
    Model(Row),
    /// Pick this level; the popup closes.
    Level(usize),
    /// Close, keeping what was picked.
    Close,
}

/// `key` pressed with the ring at `keys` (`None`: not shown yet): ↑↓ move
/// within a column (round), ←→ go between the models and the levels,
/// Return picks (with no ring yet it closes), Escape closes. The ring
/// shows from the first key; it starts on the chosen model.
pub(super) fn press(
    keys: Option<&Keys>,
    key: Key,
    lines: &[Line],
    levels: &Levels,
) -> (Option<Keys>, Act) {
    let kept = keys.cloned();
    if key == Key::Escape {
        return (kept, Act::Close);
    }
    let rows = usable(lines);
    let count = levels.len();
    let in_levels = keys.is_some_and(|k| k.column == Column::Levels) && count > 0;
    if in_levels {
        let k = keys.expect("in the levels column");
        let at = k.level_row(levels).unwrap_or(0);
        return match key {
            Key::Up | Key::Down => {
                let level = if key == Key::Down {
                    (at + 1) % count
                } else {
                    (at + count - 1) % count
                };
                (
                    Some(Keys {
                        level: Some(level),
                        ..k.clone()
                    }),
                    Act::Nothing,
                )
            }
            Key::Left => (
                Some(Keys {
                    column: Column::Models,
                    ..k.clone()
                }),
                Act::Nothing,
            ),
            Key::Return => (kept, Act::Level(at)),
            Key::Right | Key::Escape => (kept, Act::Nothing),
        };
    }
    // In the models column (or not shown yet).
    let here = keys
        .and_then(|k| k.model.clone())
        .or_else(|| chosen_row(lines).map(Row::at));
    let index = here
        .as_ref()
        .and_then(|at| rows.iter().position(|row| &row.at() == at));
    let model = keys.and_then(|k| k.model.clone());
    match key {
        Key::Up | Key::Down if !rows.is_empty() => {
            let next = match (index, key == Key::Down) {
                (Some(i), true) => (i + 1) % rows.len(),
                (Some(i), false) => (i + rows.len() - 1) % rows.len(),
                (None, true) => 0,
                (None, false) => rows.len() - 1,
            };
            (
                Some(Keys {
                    column: Column::Models,
                    model: Some(rows[next].at()),
                    level: None,
                }),
                Act::Nothing,
            )
        }
        Key::Right if count > 0 => (
            Some(Keys {
                column: Column::Levels,
                model,
                level: None,
            }),
            Act::Nothing,
        ),
        // The ring shows where it is, on the chosen model at first.
        Key::Left if keys.is_none() => (Some(Keys::on_chosen()), Act::Nothing),
        Key::Return => match keys.and_then(|k| k.model_row(lines)) {
            Some(row) => (kept, Act::Model(row.clone())),
            // Nothing under the keyboard yet: it closes, as a Mac menu
            // opened with the pointer does.
            None if keys.is_none() => (kept, Act::Close),
            None => (kept, Act::Nothing),
        },
        _ => (kept, Act::Nothing),
    }
}

/// An account the account row opens, in place of the models.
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

/// Stars or unstars `key` ("kind:id"); a new favourite goes last.
pub(super) fn toggle_favourite(list: &mut Vec<String>, key: &str) {
    if let Some(index) = list.iter().position(|item| item == key) {
        list.remove(index);
    } else {
        list.push(key.to_owned());
    }
}
