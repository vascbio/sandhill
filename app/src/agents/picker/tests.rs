use serde_json::{Value, json};

use super::*;
use crate::agents::composer::{self, known_models, listed_models};

/// Codex's list as the daemon gives it, with levels of every number: three,
/// six, none, and a name with a space (as Codex sends "GPT-6.1 Terra").
fn codex_listing() -> Vec<Value> {
    vec![
        json!({"id": "gpt-6.2-sol", "label": "GPT-6.2-Sol", "default": true, "effort": "medium",
            "efforts": ["low", "medium", "high", "xhigh", "max"]}),
        json!({"id": "gpt-6.2-astra", "label": "GPT-6.2-Astra", "effort": "medium",
            "efforts": ["none", "minimal", "low", "medium", "high", "xhigh"]}),
        json!({"id": "gpt-6.1-terra", "label": "GPT-6.1 Terra", "effort": "medium",
            "efforts": ["low", "medium", "high", "xhigh"]}),
        json!({"id": "gpt-5.6-luna", "label": "GPT-5.6-Luna", "effort": "medium",
            "efforts": ["low", "medium", "high"]}),
        json!({"id": "gpt-5.6-mini", "label": "GPT-5.6-Mini", "efforts": []}),
    ]
}

fn codex(chosen: Option<&str>) -> Offer {
    Offer {
        kind: "codex".into(),
        name: "Codex".into(),
        models: listed_models("codex", &codex_listing(), chosen),
    }
}

fn claude() -> Offer {
    Offer {
        kind: "claude".into(),
        name: "Claude Code".into(),
        models: known_models("claude"),
    }
}

fn rows(lines: &[Line]) -> Vec<&Row> {
    lines
        .iter()
        .filter_map(|line| match line {
            Line::Model(row) => Some(row),
            _ => None,
        })
        .collect()
}

fn names(lines: &[Line]) -> Vec<String> {
    lines
        .iter()
        .map(|line| match line {
            Line::Heading { name, .. } => format!("# {name}"),
            Line::Note(text) => format!("> {text}"),
            Line::Model(row) => row.name.clone(),
        })
        .collect()
}

#[test]
fn favourites_first_then_each_agent_in_its_own_order() {
    let agents = [claude(), codex(None)];
    let favourites = vec![
        "codex:gpt-6.2-astra".to_owned(),
        "claude:claude-opus-5-5".to_owned(),
        // Starred twice, shown once; a paused agent's favourite isn't shown.
        "codex:gpt-6.2-astra".to_owned(),
        "antigravity:gemini-3.8-flash-high".to_owned(),
    ];
    let lines = lines(&Lists {
        agents: &agents,
        favourites: &favourites,
        conversation: None,
        chosen: ("codex", None),
    });
    assert_eq!(
        names(&lines),
        [
            "# Favorites",
            "GPT-6.2-Astra",
            "Opus 5.5",
            "# Claude Code",
            "Fable 5.1",
            "Opus 5.5",
            "Sonnet 5.5",
            "Haiku 5.5",
            "# Codex",
            "GPT-6.2-Sol",
            "GPT-6.2-Astra",
            "GPT-6.1-Terra",
            "GPT-5.6-Luna",
            "GPT-5.6-Mini",
        ]
    );
    let all = rows(&lines);
    // Favorites lead with the agent's mark; the agents' groups don't.
    assert!(
        all[..2]
            .iter()
            .all(|row| row.in_favourites && row.favourite)
    );
    assert_eq!(all[1].kind, "claude");
    // Nothing picked yet: the check is on Codex's own default, which is
    // marked "Default" under Codex only; Claude Code's start is Sandhill's.
    let checked: Vec<_> = all.iter().filter(|row| row.chosen).collect();
    assert_eq!(checked.len(), 1);
    assert_eq!(checked[0].id.as_deref(), Some("gpt-6.2-sol"));
    let defaults: Vec<_> = all.iter().filter(|row| row.default).collect();
    assert_eq!(defaults.len(), 1);
    assert_eq!(defaults[0].id.as_deref(), Some("gpt-6.2-sol"));
    assert!(!defaults[0].in_favourites);
    // Starred models show their star in their agent's group too.
    assert!(
        all.iter()
            .any(|row| !row.in_favourites && row.favourite && row.name == "Opus 5.5")
    );
    // No favourites, no Favorites heading.
    let plain = super::lines(&Lists {
        agents: &agents,
        favourites: &[],
        conversation: None,
        chosen: ("claude", Some("claude-sonnet-5-5")),
    });
    assert_eq!(names(&plain)[0], "# Claude Code");
    assert_eq!(chosen_row(&plain).unwrap().name, "Sonnet 5.5");
}

#[test]
fn codex_names_are_written_like_their_ids_only_when_a_space_is_the_difference() {
    assert_eq!(
        composer::model_name("codex", "gpt-6.1-terra", "GPT-6.1 Terra"),
        "GPT-6.1-Terra"
    );
    // Every space where the ID has a hyphen.
    assert_eq!(
        composer::model_name("codex", "gpt-6.1-terra", "GPT 6.1 Terra"),
        "GPT-6.1-Terra"
    );
    assert_eq!(
        composer::model_name("codex", "gpt-6.2-sol", "GPT-6.2-Sol"),
        "GPT-6.2-Sol"
    );
    // Any other difference, and other agents' names, stay as sent.
    for (kind, id, label) in [
        ("codex", "gpt-6.1-terra", "GPT-6.1 Terra Preview"),
        ("codex", "gpt-6.1-terra", "GPT-6.1 Tera"),
        ("codex", "o9", "Model nine"),
        ("claude", "opus-5.5", "Opus 5.5"),
        ("antigravity", "gemini-3.8-flash", "Gemini 3.8 Flash"),
    ] {
        assert_eq!(composer::model_name(kind, id, label), label, "{label}");
    }
    // The list, the pill and a running conversation's name agree.
    let models = listed_models("codex", &codex_listing(), Some("gpt-6.1-terra"));
    assert_eq!(models.choice("gpt-6.1-terra").label, "GPT-6.1-Terra");
    let running: sandhill_proto::TerminalInfo = serde_json::from_value(json!({
        "id": "t1", "kind": "codex", "title": "Codex", "cwd": "/p",
        "created_ms": 0, "running": true, "end": 0,
        "agent": {"status": {"model_id": "gpt-6.1-terra", "model": "GPT-6.1 Terra"}}
    }))
    .unwrap();
    assert_eq!(composer::model_label(&running), "GPT-6.1-Terra");
}

#[test]
fn the_levels_column_shows_each_models_own_levels() {
    // Three, six, and none: as the model lists them, in its order.
    let three = codex(Some("gpt-5.6-luna"));
    assert_eq!(
        levels(&three, Some("gpt-5.6-luna"), None),
        Levels::List {
            levels: vec!["low".into(), "medium".into(), "high".into()],
            chosen: 1,
        }
    );
    let six = codex(Some("gpt-6.2-astra"));
    let shown = levels(&six, Some("gpt-6.2-astra"), Some("high"));
    assert_eq!(shown.len(), 6);
    assert_eq!(shown.chosen(), Some(4));
    assert_eq!(
        shown.set(),
        Ok(["none", "minimal", "low", "medium", "high", "xhigh"]
            .map(String::from)
            .to_vec())
    );
    // GPT-6.2-Sol stops at Max, not at Extra high.
    let sol = codex(Some("gpt-6.2-sol"));
    assert_eq!(levels(&sol, Some("gpt-6.2-sol"), None).len(), 5);
    let none = codex(Some("gpt-5.6-mini"));
    assert_eq!(
        levels(&none, Some("gpt-5.6-mini"), Some("high")),
        Levels::Own("Codex sets its own effort.".into())
    );
    // A model with no levels starts with none.
    assert_eq!(none.models.start_effort(Some("gpt-5.6-mini"), None), None);
    // A listing that doesn't say keeps the agent's own levels.
    let unsaid = listed_models("codex", &[json!({"id": "a", "label": "A"})], Some("a"));
    assert_eq!(unsaid.efforts, ["low", "medium", "high", "xhigh"]);
    // An agent that chooses its own model chooses its own effort too.
    let posit = Offer {
        kind: "posit".into(),
        name: "Posit Assistant".into(),
        models: known_models("posit"),
    };
    assert_eq!(
        levels(&posit, None, None),
        Levels::Own("Posit Assistant sets its own effort.".into())
    );
    // The set, not the pick, decides whether the column fades across.
    assert_eq!(
        levels(&three, Some("gpt-5.6-luna"), Some("low")).set(),
        levels(&three, Some("gpt-5.6-luna"), Some("high")).set()
    );
}

#[test]
fn bars_rise_and_only_the_picked_strongest_is_warm() {
    assert_eq!(bar_heights(3), [5.0, 8.0, 11.0]);
    assert_eq!(bar_heights(6), [5.0, 6.0, 7.0, 9.0, 10.0, 11.0]);
    assert_eq!(bar_heights(1), [5.0]);
    assert!(warm(4, 5, 4));
    assert!(!warm(4, 5, 3), "the strongest, not picked");
    assert!(!warm(3, 5, 3), "picked, not the strongest");
    assert!(!warm(0, 1, 0), "a single level is never warm");
}

#[test]
fn a_pick_counts_unless_that_level_is_already_picked() {
    // Nothing picked yet (the list still loading shows its first level):
    // picking the level shown records it.
    assert!(level_pick_counts(None, "low"));
    assert!(level_pick_counts(Some("medium"), "low"));
    assert!(!level_pick_counts(Some("low"), "low"));
}

/// The rows of `lines` the keyboard is on after `keys` in turn.
fn walk(lines: &[Line], levels: &Levels, keys: &[Key]) -> (Option<Keys>, Act) {
    let mut at = None;
    let mut act = Act::Nothing;
    for key in keys {
        let (next, done) = press(at.as_ref(), *key, lines, levels);
        at = next;
        act = done;
    }
    (at, act)
}

#[test]
fn the_keyboard_moves_in_both_columns_picks_and_closes() {
    let agents = [claude(), codex(Some("gpt-6.2-sol"))];
    let favourites = vec!["codex:gpt-6.2-astra".to_owned()];
    let lines = lines(&Lists {
        agents: &agents,
        favourites: &favourites,
        conversation: None,
        chosen: ("codex", Some("gpt-6.2-sol")),
    });
    let shown = levels(&agents[1], Some("gpt-6.2-sol"), Some("high"));
    let row = |keys: &Option<Keys>| {
        keys.as_ref()
            .unwrap()
            .model_row(&lines)
            .unwrap()
            .name
            .clone()
    };
    // No ring until a key: then ↓ goes on from the chosen model.
    let (keys, act) = walk(&lines, &shown, &[Key::Down]);
    assert_eq!(act, Act::Nothing);
    assert_eq!(row(&keys), "GPT-6.2-Astra");
    let (keys, _) = walk(&lines, &shown, &[Key::Up]);
    assert_eq!(row(&keys), "Haiku 5.5");
    // Round the column: up from the first row is the last.
    let (keys, _) = walk(
        &lines,
        &shown,
        &[Key::Up, Key::Up, Key::Up, Key::Up, Key::Up, Key::Up],
    );
    assert_eq!(row(&keys), "GPT-5.6-Mini");
    // Return on a model picks it and stays: the ring stays on it.
    let (keys, act) = walk(&lines, &shown, &[Key::Down, Key::Return]);
    let Act::Model(picked) = act else {
        panic!("Return on a model picks it: {act:?}")
    };
    assert_eq!(picked.id.as_deref(), Some("gpt-6.2-astra"));
    assert_eq!(row(&keys), "GPT-6.2-Astra");
    // → goes to the levels, on the one picked; ↓ and ↑ move round them.
    let (keys, _) = walk(&lines, &shown, &[Key::Right]);
    let keys = keys.unwrap();
    assert_eq!(keys.column, Column::Levels);
    assert_eq!(keys.level_row(&shown), Some(2));
    assert!(keys.model_row(&lines).is_none());
    let (keys, _) = walk(
        &lines,
        &shown,
        &[Key::Right, Key::Down, Key::Down, Key::Down],
    );
    assert_eq!(keys.unwrap().level_row(&shown), Some(0));
    // Return on a level picks it (and the popup closes).
    let (_, act) = walk(&lines, &shown, &[Key::Right, Key::Up, Key::Return]);
    assert_eq!(act, Act::Level(1));
    // ← comes back to the same model row.
    let (keys, _) = walk(&lines, &shown, &[Key::Down, Key::Right, Key::Left]);
    assert_eq!(row(&keys), "GPT-6.2-Astra");
    // Escape closes, keeping what was picked; Return with no ring picks
    // nothing and closes, as a Mac menu opened with the pointer does.
    assert_eq!(
        walk(&lines, &shown, &[Key::Down, Key::Escape]).1,
        Act::Close
    );
    assert_eq!(walk(&lines, &shown, &[Key::Return]).1, Act::Close);
    // A model with no levels: → stays in the models column.
    let none = Levels::Own("Codex sets its own effort.".into());
    let (keys, act) = walk(&lines, &none, &[Key::Down, Key::Right]);
    assert_eq!(act, Act::Nothing);
    assert_eq!(keys.unwrap().column, Column::Models);
    // From "/model": the ring starts on the chosen model.
    assert_eq!(
        Keys::on_chosen().model_row(&lines).unwrap().id.as_deref(),
        Some("gpt-6.2-sol")
    );
    assert_eq!(Key::named("ArrowDown"), Some(Key::Down));
    assert_eq!(Key::named("Enter"), Some(Key::Return));
    assert_eq!(Key::named("a"), None);
}

#[test]
fn the_keyboard_passes_over_what_cant_be_picked() {
    // In a Codex conversation, Claude Code's models are faint, and say why.
    let agents = [claude(), codex(Some("gpt-6.2-sol"))];
    let favourites = vec![
        "claude:claude-opus-5-5".to_owned(),
        "codex:gpt-5.5-sol".to_owned(),
    ];
    let lines = lines(&Lists {
        agents: &agents,
        favourites: &favourites,
        conversation: Some("codex"),
        chosen: ("codex", Some("gpt-6.2-sol")),
    });
    assert!(lines.contains(&Line::Note(
        "Claude Code needs a new conversation; this one is with Codex.".into()
    )));
    assert!(
        rows(&lines)
            .iter()
            .filter(|row| row.kind == "claude")
            .all(|row| !row.usable)
    );
    assert!(
        rows(&lines)
            .iter()
            .filter(|row| row.kind == "codex" && !row.gone)
            .all(|row| row.usable)
    );
    let shown = levels(&agents[1], Some("gpt-6.2-sol"), None);
    // Up from the chosen model passes over the faint ones at the top and
    // goes round to the last of Codex's.
    let (keys, _) = walk(&lines, &shown, &[Key::Up, Key::Up]);
    assert_eq!(
        keys.unwrap().model_row(&lines).unwrap().name,
        "GPT-5.6-Luna"
    );
}

#[test]
fn a_favourite_not_offered_now_shows_its_id_faint() {
    let agents = [codex(None)];
    let favourites = vec!["codex:gpt-5.5-sol".to_owned()];
    let lines = lines(&Lists {
        agents: &agents,
        favourites: &favourites,
        conversation: None,
        chosen: ("codex", None),
    });
    let gone = rows(&lines)[0];
    assert!(gone.in_favourites && gone.gone && !gone.usable && gone.favourite);
    assert_eq!(gone.name, "gpt-5.5-sol");
    // Its star still takes it off.
    assert_eq!(gone.favourite_key().as_deref(), Some("codex:gpt-5.5-sol"));
    // While Codex's list is still on its way nothing is "not offered".
    let loading = [Offer {
        kind: "codex".into(),
        name: "Codex".into(),
        models: listed_models("codex", &[], None),
    }];
    let lines = super::lines(&Lists {
        agents: &loading,
        favourites: &favourites,
        conversation: None,
        chosen: ("codex", None),
    });
    let waiting = rows(&lines)[0];
    assert!(!waiting.gone && waiting.usable);
    // A conversation's model the agent no longer lists: under the agent,
    // checked, named by its ID and not offered now.
    let stale = [codex(Some("gpt-4.9"))];
    let lines = super::lines(&Lists {
        agents: &stale,
        favourites: &[],
        conversation: Some("codex"),
        chosen: ("codex", Some("gpt-4.9")),
    });
    let row = chosen_row(&lines).unwrap();
    assert!(row.gone && !row.usable);
    assert_eq!(row.name, "gpt-4.9");
}

#[test]
fn favourites_toggle_and_keep_their_order() {
    let mut list = vec!["codex:a".to_owned(), "claude:b".to_owned()];
    toggle_favourite(&mut list, "codex:c");
    assert_eq!(list, ["codex:a", "claude:b", "codex:c"]);
    toggle_favourite(&mut list, "codex:a");
    assert_eq!(list, ["claude:b", "codex:c"]);
    // A model with no ID can't be starred.
    let agents = [Offer {
        kind: "codex".into(),
        name: "Codex".into(),
        models: known_models("codex"),
    }];
    let lines = lines(&Lists {
        agents: &agents,
        favourites: &[],
        conversation: None,
        chosen: ("codex", None),
    });
    assert_eq!(rows(&lines)[0].favourite_key(), None);
}

#[test]
fn an_agent_that_chooses_its_own_model_lists_none() {
    let agents = [
        codex(None),
        Offer {
            kind: "posit".into(),
            name: "Posit Assistant".into(),
            models: known_models("posit"),
        },
    ];
    let favourites = vec!["posit:anything".to_owned()];
    let lines = lines(&Lists {
        agents: &agents,
        favourites: &favourites,
        conversation: None,
        chosen: ("posit", None),
    });
    let at = lines
        .iter()
        .position(|line| matches!(line, Line::Heading { kind: Some(kind), .. } if kind == "posit"))
        .unwrap();
    assert_eq!(
        lines[at + 1],
        Line::Note("Posit Assistant chooses its model in its own settings.".into())
    );
    assert_eq!(lines.len(), at + 2);
    assert!(rows(&lines).iter().all(|row| row.kind == "codex"));
}

fn account(id: &str, name: &str, signed_in: Option<bool>) -> AgentAccount {
    AgentAccount {
        id: id.into(),
        kind: id.split(':').next().unwrap().into(),
        name: name.into(),
        method: "login".into(),
        default: !id.contains(':'),
        signed_in,
        identity: None,
        usage: None,
    }
}

#[test]
fn the_account_row_names_the_account_and_opens_the_accounts() {
    let accounts = [
        account("codex", "Default", Some(true)),
        account("codex:lab", "Lab", None),
        account("codex:teaching", "Teaching", Some(false)),
        account("claude", "Default", Some(true)),
    ];
    // A conversation on Lab, new chats on the agent's own login.
    let rows = account_rows(&accounts, "codex", "codex:lab", "codex");
    assert_eq!(rows.len(), 3);
    assert_eq!(
        account_line("Codex", &rows),
        Some(("Codex account".into(), "Lab".into()))
    );
    let lab = &rows[1];
    assert!(lab.chosen && !lab.for_new_chats && lab.usable);
    assert!(rows[0].for_new_chats && !rows[0].chosen);
    // Signed out: faint, "Sign in on Agents".
    assert!(!rows[2].usable);
    // An agent with no accounts listed has no account row.
    assert_eq!(account_line("OpenScience", &[]), None);
    // An account no longer there: the one for new chats is named.
    let rows = account_rows(&accounts, "codex", "codex:gone", "codex");
    assert_eq!(account_line("Codex", &rows).unwrap().1, "Default");
}
