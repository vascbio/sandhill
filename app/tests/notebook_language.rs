#![cfg(target_os = "macos")]

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use nsh_base::{EditorDiagnosticSeverity, EditorPosition, EditorRange};
use nsh_core::prelude::*;
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, windowed_root};
use sandhill::{cells::editor_pane, workbench::Workbench};
use sandhill_proto::{Call, ProjectInfo, SessionInfo};
use serde_json::{Value, json};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::recovery;

const CODE_CELLS: usize = 44;
const WAIT: Duration = Duration::from_secs(20);

fn source(index: usize) -> String {
    format!("sample_{index:02} = 1\nsample_{index:02}")
}

fn write_notebook(path: &Path) {
    let cells: Vec<_> = (0..CODE_CELLS)
        .flat_map(|i| {
            [
                json!({"cell_type": "markdown", "id": format!("note-{i}"),
                       "source": "A sample", "metadata": {}}),
                json!({"cell_type": "code", "id": format!("code-{i}"), "source": source(i),
                       "metadata": {}, "outputs": [], "execution_count": null}),
            ]
        })
        .collect();
    fs::write(
        path,
        json!({"nbformat": 4, "nbformat_minor": 5, "cells": cells,
               "metadata": {"language_info": {"name": "python"}}})
        .to_string(),
    )
    .unwrap();
}

#[component]
fn NotebookEditor() -> impl IntoElement {
    let wb = Workbench::new("local".into());
    provide_context(wb.clone());
    wb.connect(Some(
        std::env::var("SANDHILL_NOTEBOOK_TEST_PROJECT").unwrap(),
    ));
    sandhill::editor::keys::bind(&wb);
    let diagnostics = wb.language.diagnostics.clone();
    let notebook = wb.notebook;
    let other = wb.clone();
    view()
        .child(
            view()
                .h(px(30.0))
                .test_id("open-checked-notebook")
                .child(text("Open checked notebook"))
                .on_press(move || other.open_file("checked.ipynb".into())),
        )
        .child(text(move || {
            let Some(path) = notebook.with(|nb| nb.as_ref().map(|nb| nb.path.clone())) else {
                return String::new();
            };
            if !path.ends_with("/checked.ipynb") {
                return String::new();
            }
            let checked = (0..CODE_CELLS)
                .filter(|i| {
                    let marks = diagnostics.of(&path, i * 2 + 1);
                    matches!(marks.as_slice(), [mark]
                        if mark.message.as_ref() == format!("Check sample_{i:02}")
                        && mark.severity == EditorDiagnosticSeverity::Warning
                        && mark.range == EditorRange::new(EditorPosition::new(1, 0), EditorPosition::new(1, 9)))
                        && diagnostics.of(&path, i * 2).is_empty()
                })
                .count();
            format!("Checked cells: {checked}")
        }))
        .child(editor_pane(&wb))
}

fn calls(root: &Path) -> Vec<Value> {
    fs::read_to_string(root.join("language.jsonl"))
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn opening_a_notebook_sends_one_document_and_checks_all_its_cells() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (home, state, project) = (root.join("home"), root.join("state"), root.join("project"));
    fs::create_dir(&home).unwrap();
    fs::create_dir(&project).unwrap();
    write_notebook(&project.join("restored.ipynb"));
    write_notebook(&project.join("checked.ipynb"));
    let launcher = root.join(".app-sandhilld");
    common::write_python_script(
        &launcher,
        Path::new("/usr/bin/python3"),
        include_str!("fixtures/notebook-language.py"),
    );

    let mut serve = recovery::serve(&exe, &home, &state, None);
    let socket = state.join("sandhilld.sock");
    let path = project.to_str().unwrap().to_string();
    recovery::call::<Value>(&socket, Call::TrustFolder { path: path.clone() });
    recovery::call::<ProjectInfo>(&socket, Call::OpenProject { path: path.clone() });
    recovery::call::<Value>(
        &socket,
        Call::SaveProjectState {
            path: path.clone(),
            state: json!({"editor": {"tabs": ["restored.ipynb"], "shown": "restored.ipynb"}}),
        },
    );

    support::settings_already_asked(&home, &project);
    // SAFETY: this is the only test in its process and the app has not started.
    unsafe {
        std::env::set_var("HOME", &home);
        std::env::set_var("PATH", "/usr/bin:/bin");
        std::env::set_var("SANDHILL_DAEMON", launcher);
        std::env::set_var("SANDHILL_SOCKET", &socket);
        std::env::set_var("SANDHILL_STATE_DIR", state);
        std::env::set_var("SANDHILL_NOTEBOOK_TEST_DAEMON", exe.canonicalize().unwrap());
        std::env::set_var("SANDHILL_NOTEBOOK_TEST_ROOT", &root);
        std::env::set_var("SANDHILL_NOTEBOOK_TEST_PROJECT", path);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
    }
    sandhill::init().unwrap();
    let mut config = EngineConfig::new(windowed_root::<NotebookEditor>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = size(px(1650.0), px(962.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_for_within("id:cell-1", WAIT).unwrap();

    // A missing language server used to trigger a new start for each cell.
    let started = Instant::now();
    while calls(&root).is_empty() {
        assert!(
            started.elapsed() < WAIT,
            "opening never attempted the language server"
        );
        app.next_change(Duration::from_millis(20)).unwrap();
    }
    let settled = Instant::now() + Duration::from_millis(500);
    while Instant::now() < settled {
        app.next_change(Duration::from_millis(20)).unwrap();
    }
    let unavailable = calls(&root);
    assert_eq!(
        unavailable.len(),
        1,
        "calls while the server was unavailable"
    );
    assert_eq!(unavailable[0]["method"], "lsp_start");

    fs::write(root.join("language-ready"), "").unwrap();
    app.press("id:open-checked-notebook").unwrap();
    app.wait_for_within("text:Checked cells: 44", WAIT).unwrap();
    let ready = calls(&root);
    assert_eq!(
        ready.len(),
        3,
        "one start and one document for the next notebook"
    );
    assert_eq!(ready[1]["method"], "lsp_start");
    assert_eq!(
        ready[2]["params"]["message"]["method"],
        "textDocument/didOpen"
    );
    assert_eq!(
        ready[2]["params"]["message"]["params"]["textDocument"]["text"],
        (0..CODE_CELLS).map(source).collect::<Vec<_>>().join("\n\n")
    );

    app.type_text("id:cell-1", "").unwrap();
    app.press_key("mod+down").unwrap();
    app.press_key("tab").unwrap();
    app.wait_for_within("text:sample_00_checked", WAIT).unwrap();
    let completion = calls(&root)
        .into_iter()
        .find(|call| call["params"]["message"]["method"] == "textDocument/completion")
        .unwrap();
    assert_eq!(
        completion["params"]["message"]["params"]["position"],
        json!({"line": 1, "character": 9})
    );

    assert!(recovery::call::<Vec<SessionInfo>>(&socket, Call::ListSessions).is_empty());
    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
