use serde_json::{Value, json};

use super::*;
use crate::agents::composer::{self, known_models, listed_models, model_name};

/// Codex's list as the daemon gives it, from its own catalog (Codex
/// 0.172): Sol, Astra, Terra and Luna, newest first; both Lunas stop at
/// Max; Terra comes with a space ("GPT-6.1 Terra").
fn codex_listing() -> Vec<Value> {
    let six = json!(["low", "medium", "high", "xhigh", "max", "ultra"]);
    let five = json!(["low", "medium", "high", "xhigh", "max"]);
    let model = |id: &str, label: &str, efforts: &Value, effort: &str| {
        json!({"id": id, "label": label, "efforts": efforts, "effort": effort,
            "default": id == "gpt-6.2-sol"})
    };
    vec![
        model("gpt-6.2-sol", "GPT-6.2-Sol", &six, "low"),
        model("gpt-6.2-astra", "GPT-6.2-Astra", &six, "low"),
        model("gpt-6.1-terra", "GPT-6.1 Terra", &six, "low"),
        model("gpt-6.1-sol", "GPT-6.1-Sol", &six, "low"),
        model("gpt-6-astra", "GPT-6-Astra", &six, "low"),
        model("gpt-6-sol", "GPT-6-Sol", &six, "medium"),
        model("gpt-6-luna", "GPT-6-Luna", &five, "medium"),
        model("gpt-5.6-sol", "GPT-5.6-Sol", &six, "low"),
        model("gpt-5.6-terra", "GPT-5.6-Terra", &six, "medium"),
        model("gpt-5.6-luna", "GPT-5.6-Luna", &five, "medium"),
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

fn page_of(offer: &Offer, chosen: (&str, Option<&str>, Option<&str>), older_open: bool) -> Page {
    page(&Ask {
        offer,
        chosen,
        conversation: None,
        older_open,
        pinned: None,
    })
}

fn names(rows: &[Row]) -> Vec<&str> {
    rows.iter().map(|row| row.name.as_str()).collect()
}

fn models_of(ids: &[&str]) -> Vec<composer::ModelChoice> {
    ids.iter()
        .map(|id| composer::ModelChoice::new(Some((*id).into()), *id))
        .collect()
}

#[test]
fn names_are_family_and_version_as_claudes_are() {
    for (kind, id, sent, shown) in [
        ("codex", "gpt-6.2-sol", "GPT-6.2-Sol", "Sol 6.2"),
        ("codex", "gpt-6.1-terra", "GPT-6.1 Terra", "Terra 6.1"),
        ("codex", "gpt-6-luna", "GPT-6-Luna", "Luna 6"),
        (
            "codex",
            "gpt-5.1-codex-max",
            "GPT-5.1-Codex-Max",
            "Codex Max 5.1",
        ),
        ("claude", "claude-opus-5-5", "Opus 5.5", "Opus 5.5"),
        ("claude", "claude-fable-5", "Fable 5", "Fable 5"),
        (
            "claude",
            "claude-haiku-4-5-20251001",
            "Claude Haiku 4.5",
            "Haiku 4.5",
        ),
        (
            "antigravity",
            "gemini-3.6-flash-high",
            "Gemini 3.6 Flash",
            "Flash 3.6",
        ),
        // No family and version: as the agent sends it.
        ("codex", "test-model", "Test Model", "Test Model"),
        ("claude", "opus", "Opus", "Opus"),
        ("codex", "gpt-5", "GPT-5", "GPT-5"),
        (
            "openscience",
            "anthropic/claude-opus-5-5",
            "Claude Opus 5.5 (anthropic)",
            "Claude Opus 5.5 (anthropic)",
        ),
    ] {
        assert_eq!(model_name(kind, id, sent), shown, "{id}");
    }
    // The rows say it too, whatever Codex sends.
    let offer = codex(None);
    let page = page_of(&offer, ("codex", None, None), true);
    assert_eq!(
        names(&page.newest),
        ["Astra 6.2", "Sol 6.2", "Terra 6.1", "Luna 6"]
    );
}

#[test]
fn each_family_shows_its_newest_and_folds_the_rest() {
    let offer = codex(None);
    let folded = page_of(&offer, ("codex", None, None), false);
    assert_eq!(folded.older_count, 6);
    assert!(folded.older.is_empty());
    let open = page_of(&offer, ("codex", None, None), true);
    assert_eq!(
        names(&open.older),
        [
            "Astra 6",
            "Sol 6.1",
            "Sol 6",
            "Sol 5.6",
            "Terra 5.6",
            "Luna 5.6"
        ]
    );
    // Claude Code: the four newest, nine older; Fable 5.2 leads.
    let claude = claude();
    let page = page_of(&claude, ("claude", None, None), false);
    assert_eq!(
        names(&page.newest),
        ["Fable 5.2", "Opus 5.5", "Sonnet 5.5", "Haiku 5.5"]
    );
    assert_eq!(page.older_count, 9);
    // Versions compare number by number; on a tie the first listed wins;
    // a name with no version is a family of its own and always shows.
    let models = models_of(&[
        "gpt-6.9-sol",
        "gpt-6.10-sol",
        "gpt-6-sol",
        "gpt-6.0-sol",
        "test-model",
    ]);
    assert_eq!(newest("codex", &models), [false, true, false, false, true]);
    assert_eq!(
        newest("codex", &models_of(&["gpt-6-sol", "gpt-6.0-sol"])),
        [true, false]
    );
}

#[test]
fn families_go_strongest_first_and_keep_their_colours() {
    // Codex: Astra above Sol (Juanjose, 2026-11-27), then Terra and Luna;
    // a family Sandhill doesn't rank, and a model with none, follow in
    // Codex's own order.
    let listing = vec![
        json!({"id": "gpt-6.2-sol", "label": "GPT-6.2-Sol", "efforts": ["low"], "default": true}),
        json!({"id": "gpt-6.2-nova", "label": "GPT-6.2-Nova", "efforts": ["low"]}),
        json!({"id": "gpt-6.1-terra", "label": "GPT-6.1-Terra", "efforts": ["low"]}),
        json!({"id": "codex-auto", "label": "Codex Auto", "efforts": ["low"]}),
        json!({"id": "gpt-6.2-astra", "label": "GPT-6.2-Astra", "efforts": ["low"]}),
        json!({"id": "gpt-6-astra", "label": "GPT-6-Astra", "efforts": ["low"]}),
        json!({"id": "gpt-6.2-astra-old", "label": "GPT-6.2-Astra-Old", "efforts": ["low"]}),
    ];
    let offer = Offer {
        kind: "codex".into(),
        name: "Codex".into(),
        models: listed_models("codex", &listing, None),
    };
    let page = page_of(&offer, ("codex", None, None), true);
    assert_eq!(
        names(&page.newest),
        [
            "Astra 6.2",
            "Sol 6.2",
            "Terra 6.1",
            "Nova 6.2",
            "Codex Auto",
            "Astra Old 6.2"
        ]
    );
    assert_eq!(names(&page.older), ["Astra 6"]);
    // Colours keep the order Codex lists its families: Sol's first.
    let colour = |name: &str| page.rows().find(|r| r.name == name).unwrap().colour;
    assert_eq!(colour("Sol 6.2"), Some(0));
    assert_eq!(colour("Astra 6.2"), Some(3));
    assert_eq!(colour("Astra 6"), Some(3));
    assert_eq!(colour("Codex Auto"), None);
    // Claude Code's families as Anthropic ranks them, older ones newest
    // first within each.
    let claude = claude();
    let page = page_of(&claude, ("claude", None, None), true);
    assert_eq!(
        names(&page.older),
        [
            "Fable 5.1",
            "Fable 5",
            "Opus 5",
            "Opus 4.8",
            "Opus 4.7",
            "Opus 4.6",
            "Sonnet 5",
            "Sonnet 4.6",
            "Haiku 4.5"
        ]
    );
}

#[test]
fn a_chosen_older_model_keeps_its_row_while_folded() {
    let offer = codex(Some("gpt-5.6-sol"));
    let page = page_of(&offer, ("codex", Some("gpt-5.6-sol"), Some("high")), false);
    assert_eq!(names(&page.older), ["Sol 5.6"]);
    assert_eq!(page.older_count, 6);
    let row = &page.older[0];
    assert!(row.chosen);
    assert_eq!(page.columns[row.level.unwrap()], "high");
    // Its family keeps the newest Sol's colour.
    let sol = page.newest.iter().find(|r| r.name == "Sol 6.2").unwrap();
    assert_eq!(row.colour, sol.colour);
    assert!(!sol.chosen);
    // Kept as the popup opened, its row stays after another is chosen.
    let later = super::page(&Ask {
        offer: &offer,
        chosen: ("codex", Some("gpt-6.2-sol"), Some("high")),
        conversation: None,
        older_open: false,
        pinned: Some("gpt-5.6-sol"),
    });
    assert_eq!(names(&later.older), ["Sol 5.6"]);
    assert!(!later.older[0].chosen);
}

#[test]
fn the_levels_are_columns_every_model_shares() {
    // Codex: six columns; the Lunas have no Ultra dot.
    let offer = codex(None);
    let page = page_of(&offer, ("codex", None, None), true);
    assert_eq!(
        page.columns,
        ["low", "medium", "high", "xhigh", "max", "ultra"]
    );
    let luna = page.rows().find(|r| r.name == "Luna 6").unwrap();
    assert!(luna.has(&page.columns, 4) && !luna.has(&page.columns, 5));
    // Claude Code: the 4.6 models skip Extra high; Haiku 4.5 has none.
    let claude = claude();
    let page = page_of(&claude, ("claude", None, None), true);
    assert_eq!(page.columns, ["low", "medium", "high", "xhigh", "max"]);
    let opus = page.rows().find(|r| r.name == "Opus 4.6").unwrap();
    assert!(!opus.has(&page.columns, 3) && opus.has(&page.columns, 4));
    let haiku = page.rows().find(|r| r.name == "Haiku 4.5").unwrap();
    assert!(haiku.levels.is_empty());
    // None, three and six levels, as an agent might send them: the
    // columns go lightest first, whatever order they came in.
    let listing = vec![
        json!({"id": "gpt-7-sol", "label": "GPT-7-Sol", "efforts": ["low", "medium", "high"],
            "effort": "medium", "default": true}),
        json!({"id": "gpt-7-astra", "label": "GPT-7-Astra",
            "efforts": ["none", "minimal", "low", "medium", "high", "xhigh"], "effort": "medium"}),
        json!({"id": "gpt-7-mini", "label": "GPT-7-Mini", "efforts": []}),
    ];
    let offer = Offer {
        kind: "codex".into(),
        name: "Codex".into(),
        models: listed_models("codex", &listing, None),
    };
    let page = page_of(&offer, ("codex", None, None), false);
    assert_eq!(
        page.columns,
        ["none", "minimal", "low", "medium", "high", "xhigh"]
    );
    // Astra (six levels) above Sol (three); Mini (none) after them.
    let counts: Vec<(&str, usize)> = page
        .newest
        .iter()
        .map(|r| (r.name.as_str(), r.levels.len()))
        .collect();
    assert_eq!(counts, [("Astra 7", 6), ("Sol 7", 3), ("Mini 7", 0)]);
    // Each model starts at its own level: Sol 7, Codex's default, at Medium.
    let sol = page.newest.iter().find(|r| r.name == "Sol 7").unwrap();
    let level = sol.level.map(|c| page.columns[c].as_str());
    assert_eq!(level, Some("medium"));
}

#[test]
fn a_models_usual_level_is_its_own() {
    let offer = codex(None);
    let models = &offer.models;
    let sol = models.models.iter().find(|m| m.label == "Sol 6.2").unwrap();
    assert_eq!(sol.usual.as_deref(), Some("low"));
    assert_eq!(level_of(models, sol, None).as_deref(), Some("low"));
    assert_eq!(level_of(models, sol, Some("max")).as_deref(), Some("max"));
    // A name's click keeps the level when the model has it, else its own.
    let page = page_of(&offer, ("codex", None, Some("ultra")), true);
    let luna = page.rows().find(|r| r.name == "Luna 6").unwrap();
    assert_eq!(carried(luna, Some("ultra")).as_deref(), Some("medium"));
    assert_eq!(carried(luna, Some("high")).as_deref(), Some("high"));
}

fn tabs() -> Vec<String> {
    vec!["claude".into(), "codex".into()]
}

fn dot(id: &str, column: usize) -> Ring {
    Ring::Dot {
        id: Some(id.into()),
        column,
    }
}

#[test]
fn the_keys_move_a_ring_and_return_picks() {
    let offer = codex(Some("gpt-6.2-sol"));
    let page = page_of(&offer, ("codex", Some("gpt-6.2-sol"), Some("high")), false);
    let col = |name: &str| page.columns.iter().position(|c| c == name).unwrap();
    let key = |ring: Option<&Ring>, key: Key| press(ring, key, &page, &tabs(), true);
    // Opened with the mouse, Return closes; Escape always does.
    assert_eq!(key(None, Key::Return), (None, Act::Close));
    // The first arrow rings the chosen model at its level.
    let (ring, act) = key(None, Key::Down);
    assert_eq!(act, Act::Nothing);
    assert_eq!(ring, Some(dot("gpt-6.2-sol", col("high"))));
    // ↑ to Astra, above Sol, keeps the column; → goes along the dots.
    let (ring, _) = key(ring.as_ref(), Key::Up);
    assert_eq!(ring, Some(dot("gpt-6.2-astra", col("high"))));
    let (ring, _) = key(ring.as_ref(), Key::Right);
    assert_eq!(ring, Some(dot("gpt-6.2-astra", col("xhigh"))));
    // Return picks that dot and closes.
    match key(ring.as_ref(), Key::Return).1 {
        Act::Pick { row, level, close } => {
            assert_eq!(row.name, "Astra 6.2");
            assert_eq!(level.as_deref(), Some("xhigh"));
            assert!(close);
        }
        other => panic!("{other:?}"),
    }
    // Luna stops at Max: → there does nothing; ↓ from Ultra takes its
    // nearest.
    let at_max = dot("gpt-6-luna", col("max"));
    assert_eq!(key(Some(&at_max), Key::Right).0, Some(at_max.clone()));
    let terra_ultra = dot("gpt-6.1-terra", col("ultra"));
    assert_eq!(key(Some(&terra_ultra), Key::Down).0, Some(at_max.clone()));
    // ↑ from the first model reaches the tabs; ←→ there show a page.
    let (ring, _) = key(Some(&dot("gpt-6.2-astra", col("high"))), Key::Up);
    assert_eq!(ring, Some(Ring::Tabs));
    assert_eq!(key(ring.as_ref(), Key::Left).1, Act::Page("claude".into()));
    assert_eq!(key(ring.as_ref(), Key::Right).1, Act::Nothing);
    // After the models: Older models, then the account row.
    let (ring, _) = key(Some(&at_max), Key::Down);
    assert_eq!(ring, Some(Ring::Older));
    assert_eq!(key(ring.as_ref(), Key::Return).1, Act::Older);
    let (ring, _) = key(ring.as_ref(), Key::Down);
    assert_eq!(ring, Some(Ring::Account));
    assert_eq!(key(ring.as_ref(), Key::Return).1, Act::Accounts);
    assert_eq!(key(ring.as_ref(), Key::Escape).1, Act::Close);
}

#[test]
fn a_gap_is_skipped_and_a_model_without_levels_is_one_stop() {
    let claude = claude();
    let page = page_of(
        &claude,
        ("claude", Some("claude-opus-4-6"), Some("max")),
        true,
    );
    let col = |name: &str| page.columns.iter().position(|c| c == name).unwrap();
    let at_max = dot("claude-opus-4-6", col("max"));
    assert_eq!(
        press(Some(&at_max), Key::Left, &page, &tabs(), true).0,
        Some(dot("claude-opus-4-6", col("high")))
    );
    let haiku = Ring::Row(Some("claude-haiku-4-5".into()));
    match press(Some(&haiku), Key::Return, &page, &tabs(), true).1 {
        Act::Pick { row, level, close } => {
            assert_eq!(row.name, "Haiku 4.5");
            assert_eq!(level, None);
            assert!(close);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn another_agents_page_in_a_conversation_says_why_and_has_only_tabs() {
    let claude = claude();
    let page = super::page(&Ask {
        offer: &claude,
        chosen: ("codex", Some("gpt-6.2-sol"), None),
        conversation: Some("codex"),
        older_open: false,
        pinned: None,
    });
    assert_eq!(
        page.note.as_deref(),
        Some("Claude Code needs a new conversation; this one is with Codex.")
    );
    assert!(page.rows().all(|r| !r.usable && !r.chosen));
    let (ring, _) = press(None, Key::Down, &page, &tabs(), false);
    assert_eq!(ring, Some(Ring::Tabs));
    // Its account row is there too (Juanjose, 2026-11-27: "every"); the
    // keyboard reaches it after the tabs.
    let (ring, _) = press(Some(&Ring::Tabs), Key::Down, &page, &tabs(), true);
    assert_eq!(ring, Some(Ring::Account));
    assert_eq!(
        press(ring.as_ref(), Key::Return, &page, &tabs(), true).1,
        Act::Accounts
    );
    let posit = Offer {
        kind: "posit".into(),
        name: "Posit Assistant".into(),
        models: known_models("posit"),
    };
    let page = page_of(&posit, ("codex", None, None), false);
    assert_eq!(
        page.note.as_deref(),
        Some("Posit Assistant chooses its model in its own settings.")
    );
    assert!(page.columns.is_empty() && page.newest.is_empty());
}

#[test]
fn the_account_row_names_the_account_in_use() {
    let account = |id: &str, name: &str, signed_in: Option<bool>| -> sandhill_proto::AgentAccount {
        serde_json::from_value(json!({"id": id, "kind": "codex", "name": name,
            "method": "login", "signed_in": signed_in}))
        .unwrap()
    };
    let all = [
        account("codex", "Default", None),
        account("codex:lab", "Lab", None),
        account("codex:teaching", "Teaching", Some(false)),
    ];
    let rows = account_rows(&all, "codex", "codex:lab", "codex");
    assert_eq!(
        account_line("Codex", &rows),
        Some(("Codex account".into(), "Lab".into()))
    );
    assert!(rows[0].for_new_chats && rows[1].chosen && !rows[2].usable);
}

#[test]
fn a_new_conversation_sends_its_code_to_the_console() {
    assert_eq!(
        crate::agents::fresh_options().code.as_deref(),
        Some("console")
    );
}
