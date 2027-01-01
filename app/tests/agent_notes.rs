//! The project notes in the AI pane (`docs/design/rho-ideas-plan.md`,
//! Juanjose, 2026-12-17, Q1436–Q1440): the stand-in Codex suggests a
//! section through Sandhill's own `notes_suggest`, and its card writes
//! nothing until Add to Notes; Add writes `.sandhill/notes.md` and has git
//! ignore it; the new conversation page shows the notes, and a Still open
//! row fills the box and sends nothing; the next conversation reads the
//! notes first ("Read the project notes"); a changed file marks its
//! section; Dismiss leaves the notes as they were.
//!
//! General's "Suggest adding to the project notes" turned off (Juanjose,
//! 2027-01-01) takes a waiting card away at once, turned on brings it back,
//! and a conversation begun while it is off has no `notes_suggest`.
//!
//! Against a fresh home, an isolated daemon and the tests' Codex stand-in;
//! it never contacts a provider. The section is GEO's GSE52778 (airway
//! smooth muscle cells from four human donors, treated with dexamethasone).

use std::{os::unix::fs::PermissionsExt as _, path::Path, process::Stdio, time::Duration};

use nsh_testing::Headless;

use crate::{common, support};

/// Sends the check aid a command and returns its answer: the `n`th line
/// holding `answer`, `n` being how often the command was sent.
fn check(checks: &Path, sent: &mut String, command: &str, answer: &str) -> String {
    sent.push_str(command);
    sent.push('\n');
    std::fs::write(checks.join("commands"), sent.as_bytes()).unwrap();
    let asked = sent.lines().filter(|l| *l == command).count();
    let log = checks.join("log");
    for _ in 0..600 {
        let text = std::fs::read_to_string(&log).unwrap_or_default();
        let answers: Vec<&str> = text.lines().filter(|l| l.contains(answer)).collect();
        if answers.len() >= asked {
            return answers[asked - 1].to_string();
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!(
        "the check aid never said {answer:?}: {}",
        std::fs::read_to_string(&log).unwrap_or_default()
    );
}

/// Turns General's "Suggest adding to the project notes" on or off, as its
/// switch does.
fn suggest_notes(checks: &Path, sent: &mut String, on: bool) {
    let word = if on { "on" } else { "off" };
    let command = format!("welcome flag suggestProjectNotes {word}");
    check(checks, sent, &command, &format!("did: {command}"));
}

/// The message box's text, as the check aid's `agent state` quotes it.
fn box_text(checks: &Path, sent: &mut String) -> String {
    let said = check(checks, sent, "agent state", "agent-state:");
    let start = said.find("box \"").expect("no box in the state") + 5;
    let end = start + said[start..].find("\" · ").expect("the box's quote ends");
    said[start..end].to_owned()
}

#[test]
fn notes_are_suggested_added_and_read_first() {
    let (Some(exe), Some(python)) = (support::sandhilld(), common::python()) else {
        return;
    };
    let temp = common::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let home = root.join("home");
    let project = root.join("airway");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let bin = root.join("bin");
    let checks = root.join("checks");
    for folder in [
        &home,
        &project,
        &bin,
        &checks,
        &project.join(".sandhill"),
        &project.join("results"),
    ] {
        std::fs::create_dir_all(folder).unwrap();
    }
    // Stand-ins for both agents come first on PATH, so the daemon never
    // finds a real one.
    support::fake_codex(&bin.join("codex"), &python);
    let claude = bin.join("claude");
    std::fs::write(&claude, "#!/bin/sh\nprintf '1.0.0 (test CLI)\\n'\n").unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o700)).unwrap();
    let search = std::env::join_paths([bin.clone()].into_iter().chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
    .unwrap();
    std::fs::write(
        project.join(".sandhill/project.toml"),
        "[kernels]\npython = \"python3\"\n",
    )
    .unwrap();
    std::fs::write(
        project.join("analysis.qmd"),
        "# Dexamethasone against untreated\n",
    )
    .unwrap();
    let results = project.join("results/deseq2_dex.csv");
    std::fs::write(
        &results,
        "gene,log2FoldChange,padj\nFKBP5,4.1,1e-80\nTSC22D3,3.2,1e-60\n",
    )
    .unwrap();
    let log = std::fs::File::create(root.join("daemon.log")).unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("PATH", search)
            .env("CODEX_HOME", home.join("codex"))
            .env("CLAUDE_CONFIG_DIR", home.join("claude"))
            .env_remove("OPENAI_API_KEY")
            .env_remove("ANTHROPIC_API_KEY")
            .envs(common::daemon_env(temp.path(), false))
            .stdin(Stdio::null())
            .stderr(log),
        &socket,
    );
    // This is the only test in its process.
    unsafe {
        std::env::set_var("HOME", &home);
        std::env::set_var("SANDHILL_CHECKS", &checks);
        support::set_daemon(&temp, &exe, &state, false);
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();

    let mut app = Headless::start(support::app_config(1650.0, 962.0)).unwrap();
    let wait = Duration::from_secs(45);
    let mut sent = String::new();
    app.wait_for_within("id:welcome-sidebar", wait).unwrap();
    app.on_open_dialog(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", wait).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_within("id:agent-composer", wait).unwrap();
    // No notes yet: no block on the new conversation page.
    assert!(!app.screen().matches("id:agent-notes").unwrap());

    // The agent suggests a section: a card, and nothing written (Q1438).
    let notes = project.join(".sandhill/notes.md");
    app.type_text("id:agent-composer", "Note the dexamethasone comparison")
        .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("text:/I suggested a section for the project notes/", wait)
        .unwrap();
    app.wait_for_within("id:agent-notes-card", wait).unwrap();
    for words in [
        "Codex suggests adding to the project notes",
        "Dexamethasone against untreated",
        "Run pathways on the genes that go up",
    ] {
        assert!(
            app.screen()
                .matches(&format!("id:agent-notes-card >> text:{words}"))
                .unwrap(),
            "the card says {words:?}"
        );
    }
    assert!(!notes.exists(), "a suggestion writes nothing");

    // The switch off takes the waiting card away at once; on, it is back.
    suggest_notes(&checks, &mut sent, false);
    app.wait_until("the card goes with the switch", wait, |s| {
        !s.matches("id:agent-notes-card").unwrap_or(true)
    })
    .unwrap();
    assert!(
        app.screen()
            .matches("text:/I suggested a section for the project notes/")
            .unwrap(),
        "the reply stays"
    );
    suggest_notes(&checks, &mut sent, true);
    app.wait_for_within("id:agent-notes-card", wait).unwrap();

    // Add to Notes writes the section, and git ignores it.
    app.press("id:agent-notes-add").unwrap();
    app.wait_for_within("id:agent-notes-added", wait).unwrap();
    assert!(!app.screen().matches("id:agent-notes-card").unwrap());
    // What was added still says so with the switch off.
    suggest_notes(&checks, &mut sent, false);
    assert!(app.screen().matches("id:agent-notes-added").unwrap());
    suggest_notes(&checks, &mut sent, true);
    let written = std::fs::read_to_string(&notes).unwrap();
    assert!(written.starts_with("# Project notes\n"));
    assert!(written.contains("## Dexamethasone against untreated\n\nCodex · "));
    assert!(written.contains(" · from “Note the dexamethasone comparison”\n"));
    assert!(written.contains("\n**Still open**\n\n- Run pathways on the genes that go up\n"));
    let ignored = std::fs::read_to_string(project.join(".sandhill/.gitignore")).unwrap();
    assert!(ignored.lines().any(|l| l == "notes.md"));
    assert!(ignored.lines().any(|l| l == "notes.json"));

    // The new conversation page: the notes, and a Still open row fills
    // the box without sending (Q1439).
    check(&checks, &mut sent, "agent new", "did: agent new");
    app.wait_for_within("id:agent-notes", wait).unwrap();
    app.wait_for_within(
        "id:agent-notes-sections >> text:/^1 section · Codex added it today$/",
        wait,
    )
    .unwrap();
    assert!(!app.screen().matches("id:agent-notes-stale").unwrap());
    app.press("id:agent-notes-item >> nth=0").unwrap();
    for _ in 0..100 {
        if !box_text(&checks, &mut sent).is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(
        box_text(&checks, &mut sent),
        "Run pathways on the genes that go up"
    );
    let status = check(&checks, &mut sent, "agent status", "agent: ");
    assert!(status.contains("agent: new conversation"), "{status}");

    // A new conversation's agent reads the notes first.
    check(
        &checks,
        &mut sent,
        "agent draft Where did we leave the airway analysis?",
        "did: agent draft Where did we leave the airway analysis?",
    );
    check(&checks, &mut sent, "agent send", "did: agent send");
    app.wait_for_within(
        "text:/^The notes say the dexamethasone comparison is done/",
        wait,
    )
    .unwrap();
    check(
        &checks,
        &mut sent,
        "agent work open",
        "did: agent work open",
    );
    app.wait_for_within("text:Read the project notes", wait)
        .unwrap();

    // A file the section names changes: the page says it may be out of
    // date (Q1440).
    std::fs::write(&results, "gene,log2FoldChange,padj\nFKBP5,4.0,1e-79\n").unwrap();
    check(&checks, &mut sent, "agent new", "did: agent new");
    app.wait_for_within("id:agent-notes-stale", wait).unwrap();
    assert!(
        app.screen()
            .matches(
                "id:agent-notes-stale >> text:1 section may be out of date: results/deseq2_dex.csv changed after it was written."
            )
            .unwrap()
    );

    // Suggested again and dismissed: the card goes, the notes stay.
    let before = std::fs::read(&notes).unwrap();
    check(
        &checks,
        &mut sent,
        "agent draft Note the dexamethasone comparison",
        "did: agent draft Note the dexamethasone comparison",
    );
    check(&checks, &mut sent, "agent send", "did: agent send");
    app.wait_for_within("id:agent-notes-card", wait).unwrap();
    assert!(
        app.screen()
            .matches(
                "id:agent-notes-card >> text:Added, it takes the place of the section with the same title."
            )
            .unwrap()
    );
    app.press("id:agent-notes-dismiss").unwrap();
    app.wait_until("the card goes", wait, |s| {
        !s.matches("id:agent-notes-card").unwrap_or(true)
    })
    .unwrap();
    assert!(!app.screen().matches("id:agent-notes-added").unwrap());
    assert_eq!(std::fs::read(&notes).unwrap(), before);

    // A conversation begun with the switch off: its agent has no
    // notes_suggest to call, so turning the switch on shows no card either.
    suggest_notes(&checks, &mut sent, false);
    check(&checks, &mut sent, "agent new", "did: agent new");
    app.wait_for_within("id:agent-notes", wait)
        .expect("the notes stay on the new conversation page");
    check(
        &checks,
        &mut sent,
        "agent draft Note the dexamethasone comparison",
        "did: agent draft Note the dexamethasone comparison",
    );
    check(&checks, &mut sent, "agent send", "did: agent send");
    app.wait_for_within(
        "text:/^Notes problem: .*turned off suggestions for the project notes/",
        wait,
    )
    .unwrap();
    suggest_notes(&checks, &mut sent, true);
    let state = check(&checks, &mut sent, "agent notes state", "agent-notes: ");
    assert!(
        state.contains("cards []") && state.contains("mcp__sandhill__notes_suggest Fail"),
        "{state}"
    );
    assert!(!app.screen().matches("id:agent-notes-card").unwrap());
    assert_eq!(std::fs::read(&notes).unwrap(), before);

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
