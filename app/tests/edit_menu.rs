//! The menu bar's Edit ▸ Cut, Copy and Select All in the code editors,
//! with a real Python kernel and a daemon of the test's own: in an R
//! script, in two notebook cells one after the other, in the Quarto page,
//! at the Console's prompt and in a run's code there they do what ⌘X, ⌘C
//! and ⌘A do. Cut and Copy are macOS's (greyed out) with nothing selected,
//! Cut stays macOS's in a run's code (it can't be edited), and Paste is
//! always macOS's: the editor hears its paste. In a field (the find bar)
//! all of them are macOS's. A press on a data explorer cell and then in an
//! editor or the Console's prompt gives the items back to the editor.
//!
//! nsh's editor takes the keyboard through a hidden native input that
//! holds no text, so macOS's own items acted on that empty input
//! (`src/editor/edit_menu.rs`).
//!
//! The data is human: marker genes. Skips (with a message) when sandhilld
//! isn't built or the test's Python lacks ipykernel; the data explorer's
//! part needs pandas too, and is skipped (with a message) without it.

#![cfg(target_os = "macos")]

use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    time::Duration,
};

use nsh_core::{
    EventKind, EventPayload, MountItem, PayloadValue, ROOT_ID,
    desktop::{DesktopCommand, MenuItem},
    element::Root,
    geometry::{point, px, size},
    platform::{Idiom, Os},
};
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, Screen};
use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

fn sandhilld() -> Option<PathBuf> {
    let path = std::env::var_os("SANDHILL_DAEMON")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/debug/sandhilld")
        });
    path.exists().then_some(path)
}

const SCRIPT: &str = "genes <- c(\"CD3E\", \"MS4A1\", \"CD14\")\nlength(genes)\n";
const CELL_ONE: &str = "markers = ['CD3E', 'CD4']";
const CELL_TWO: &str = "len(markers)";
const PAGE: &str = "---\ntitle: Markers\n---\n\nHuman T cell markers.\n\n```{python}\nmarkers = ['CD3E', 'CD4']\n```\n";
const TYPED: &str = "panel = ['CD3E', 'CD4', 'MS4A1']";
/// 40 human genes, the table's row names: enough rows for the grid to
/// take presses over most of its height.
const GENES: [&str; 40] = [
    "CD3E", "CD3D", "CD4", "CD8A", "CD8B", "MS4A1", "CD79A", "CD79B", "CD14", "LYZ", "FCGR3A",
    "NKG7", "GNLY", "PPBP", "PF4", "IL7R", "CCR7", "S100A8", "S100A9", "FCER1A", "CST3", "HLA-DRA",
    "HLA-DRB1", "CD74", "GZMB", "GZMA", "GZMK", "PRF1", "KLRD1", "KLRB1", "SELL", "LEF1", "TCF7",
    "FOXP3", "IL2RA", "CTLA4", "MKI67", "TOP2A", "ACTB", "GAPDH",
];

/// The menu bar the app put up last (its latest `SetMenu`).
type MenuBar = Arc<Mutex<Option<Arc<[MenuItem]>>>>;

/// Keeps the menu bar the app puts up, as the Mac shows it.
fn watch_menu_bar(app: &mut Headless) -> MenuBar {
    let bar = MenuBar::default();
    let seen = bar.clone();
    app.observe(move |_, batch| {
        for item in &batch.items {
            if let MountItem::Command {
                command: nsh_core::Command::Desktop(desktop),
                ..
            } = item
                && let DesktopCommand::SetMenu(items) = &**desktop
            {
                *seen.lock().unwrap() = items.clone();
            }
        }
    });
    bar
}

/// Who answers an Edit item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    /// macOS's item (a role): its action goes to the view that has the
    /// keyboard, and macOS greys it out when that view can't.
    MacOs,
    /// Sandhill's own, enabled or greyed out.
    Sandhill(bool),
}

/// Edit ▸ `label` in the menu bar shown now, with its id (0 for macOS's).
fn edit_item(bar: &MenuBar, label: &str) -> (Item, u32) {
    let bar = bar.lock().unwrap();
    let edit = bar
        .as_deref()
        .expect("a menu bar")
        .iter()
        .find_map(|item| match item {
            MenuItem::Submenu { label, items, .. } if label == "Edit" => Some(items),
            _ => None,
        })
        .expect("an Edit menu");
    edit.iter()
        .find_map(|item| match item {
            MenuItem::Action(action)
                if action.label == label
                    || (action.label.is_empty()
                        && action.role.is_some_and(|role| role.label() == label)) =>
            {
                let who = match action.role {
                    Some(_) => Item::MacOs,
                    None => Item::Sandhill(action.enabled),
                };
                Some((who, action.id))
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("the Edit menu has no {label}"))
}

/// Waits for Edit ▸ Cut, Copy and Select All to be `items`; Paste is
/// always macOS's.
fn wait_items(app: &mut Headless, bar: &MenuBar, what: &str, items: [Item; 3]) {
    let seen = bar.clone();
    let now = move || ["Cut", "Copy", "Select All", "Paste"].map(|label| edit_item(&seen, label).0);
    let want = [items[0], items[1], items[2], Item::MacOs];
    let check = now.clone();
    if app
        .wait_until(what, Duration::from_secs(30), move |_| check() == want)
        .is_err()
    {
        panic!(
            "{what}: Edit ▸ Cut, Copy, Select All and Paste are {:?}",
            now()
        );
    }
}

/// Chooses Edit ▸ `label` from the menu bar, as a click on it does: the
/// app hears the item's id.
fn choose(app: &mut Headless, bar: &MenuBar, label: &str) {
    let (who, id) = edit_item(bar, label);
    assert_eq!(who, Item::Sandhill(true), "Edit ▸ {label}");
    app.engine().control().dispatch_event(
        ROOT_ID,
        EventKind::Menu,
        EventPayload::Map(vec![("id", PayloadValue::Number(f64::from(id)))]),
    );
}

/// Chooses Edit ▸ `label` and waits for the clipboard to hold `copied`.
fn choose_and_copy(app: &mut Headless, bar: &MenuBar, label: &str, copied: &str) {
    app.set_clipboard(Some("before".into()));
    choose(app, bar, label);
    let want = copied.to_string();
    if app
        .wait_until(
            &format!("Edit ▸ {label} copied"),
            Duration::from_secs(30),
            move |s| s.clipboard() == Some(want.as_str()),
        )
        .is_err()
    {
        panic!(
            "Edit ▸ {label}: the clipboard holds {:?}, not {copied:?}",
            app.screen().clipboard()
        );
    }
}

const NONE_SELECTED: [Item; 3] = [Item::MacOs, Item::MacOs, Item::Sandhill(true)];
const SELECTED: [Item; 3] = [
    Item::Sandhill(true),
    Item::Sandhill(true),
    Item::Sandhill(true),
];
const ALL_MACOS: [Item; 3] = [Item::MacOs, Item::MacOs, Item::MacOs];

/// The view that takes the table's presses (nsh's hit layer): the tallest
/// view in the grid with nothing in it.
fn hit_layer(screen: &Screen) -> String {
    let grid = screen.id("id:data-grid").unwrap();
    let nodes = screen.layout_nodes();
    let inside = |mut at: nsh_core::NodeId| {
        while let Some(node) = nodes.iter().find(|n| n.id == at) {
            if node.parent == grid {
                return true;
            }
            at = node.parent;
        }
        false
    };
    let leaf = |id| !nodes.iter().any(|n| n.parent == id);
    let hit = nodes
        .iter()
        .filter(|n| inside(n.id) && leaf(n.id) && n.text.is_none())
        .max_by(|a, b| a.bounds.size.height.0.total_cmp(&b.bounds.size.height.0))
        .unwrap();
    format!("view:{}", hit.id)
}

/// A click on the table's cell showing `text`, where a pointer lands.
fn click_cell(app: &mut Headless, text: &str) {
    let hit = hit_layer(app.screen());
    let at = {
        let s = app.screen();
        let bounds = |selector: &str| s.layout(selector).unwrap().unwrap().bounds;
        let (layer, cell) = (
            bounds(&hit),
            bounds(&format!("id:data-grid >> text:{text}")),
        );
        point(
            cell.center().x - layer.origin.x,
            cell.center().y - layer.origin.y,
        )
    };
    app.press_at(&hit, at).unwrap();
}

fn kernelspec(jupyter: &Path, name: &str, python: &Path) {
    let dir = jupyter.join("kernels").join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("kernel.json"),
        json!({"argv": [python, "-m", "ipykernel_launcher", "-f", "{connection_file}"],
               "display_name": "Edit Menu Test Python", "language": "python"})
        .to_string(),
    )
    .unwrap();
}

#[test]
fn edit_menu_in_the_editors_and_the_console() {
    let Some(exe) = sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let Some(python) = common::python_with_ipykernel() else {
        eprintln!("skipping: no Python with ipykernel");
        return;
    };
    let temp = common::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let home = root.join("home");
    let project = root.join("project");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let jupyter = root.join("jupyter");
    for folder in [&home, &project, &jupyter] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let pandas = support::python_has_pandas(&python, &home);
    kernelspec(&jupyter, "edit-test-python", &python);
    std::fs::create_dir_all(project.join(".sandhill")).unwrap();
    std::fs::write(
        project.join(".sandhill/project.toml"),
        "[kernels]\npython = \"edit-test-python\"\n",
    )
    .unwrap();
    std::fs::write(project.join("genes.R"), SCRIPT).unwrap();
    std::fs::write(
        project.join("cells.ipynb"),
        json!({
            "cells": [
                {"cell_type": "code", "id": "one", "metadata": {}, "outputs": [],
                 "execution_count": null, "source": CELL_ONE},
                {"cell_type": "code", "id": "two", "metadata": {}, "outputs": [],
                 "execution_count": null, "source": CELL_TWO}
            ],
            "metadata": {"kernelspec": {"name": "edit-test-python", "language": "python"}},
            "nbformat": 4, "nbformat_minor": 5
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(project.join("report.qmd"), PAGE).unwrap();
    let log = std::fs::File::create(root.join("daemon.log")).unwrap();
    let mut serve = Command::new(&exe)
        .arg("--state-dir")
        .arg(&state)
        .arg("serve")
        .env("HOME", &home)
        .env("JUPYTER_PATH", &jupyter)
        .envs(common::daemon_env(temp.path(), false))
        .stdin(Stdio::null())
        .stderr(log)
        .spawn()
        .unwrap();
    support::wait_for_daemon(&socket, &mut serve);
    // This is the only test in its process.
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&temp, &exe, false);
        std::env::set_var("SANDHILL_SOCKET", &socket);
        std::env::set_var("SANDHILL_STATE_DIR", &state);
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();

    let mut config = EngineConfig::new(Root::of::<sandhill::App>());
    config.environment.os = Os::MacOs;
    // A desktop: a click outside a text field ends its editing.
    config.environment.idiom = Idiom::Desktop;
    config.viewport = size(px(1650.0), px(962.0));
    let mut app = Headless::start(config).unwrap();
    let bar = watch_menu_bar(&mut app);
    let wait = Duration::from_secs(60);
    app.wait_for_within("id:start-page", wait).unwrap();
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", wait).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_gone("id:trust-folder", wait).unwrap();

    // An R script: a press puts the caret in; Select All is the editor's,
    // Cut and Copy are macOS's (greyed out: nothing is selected).
    app.wait_for_within("text:genes.R", wait).unwrap();
    app.press("text:genes.R").unwrap();
    app.wait_for_within("id:document", wait).unwrap();
    app.press("id:document >> text:length(genes)").unwrap();
    wait_items(&mut app, &bar, "a caret in the script", NONE_SELECTED);
    // Edit ▸ Select All selects the whole script; Copy copies it.
    choose(&mut app, &bar, "Select All");
    wait_items(&mut app, &bar, "the script selected", SELECTED);
    choose_and_copy(&mut app, &bar, "Copy", SCRIPT);
    // Edit ▸ Cut takes one line out, as ⌘X.
    app.press("id:document >> text:length(genes)").unwrap();
    app.press_key("mod+left").unwrap();
    app.press_key("shift+mod+right").unwrap();
    wait_items(&mut app, &bar, "a line selected", SELECTED);
    choose_and_copy(&mut app, &bar, "Cut", "length(genes)");
    app.wait_for_gone("id:document >> text:length(genes)", wait)
        .unwrap();
    wait_items(&mut app, &bar, "the line cut", NONE_SELECTED);
    app.press_key("mod+z").unwrap();
    app.wait_for_within("id:document >> text:length(genes)", wait)
        .unwrap();

    // The chat box takes the keyboard from the script with its code
    // selected: the items are macOS's again, for the chat box's own text.
    choose(&mut app, &bar, "Select All");
    wait_items(&mut app, &bar, "the script selected again", SELECTED);
    app.press("id:agent-box-text").unwrap();
    wait_items(&mut app, &bar, "the chat box", ALL_MACOS);
    app.press("id:document >> text:length(genes)").unwrap();
    wait_items(
        &mut app,
        &bar,
        "the script after the chat box",
        NONE_SELECTED,
    );

    // A field (the find bar's query): macOS's items, for its text.
    app.press_key("mod+f").unwrap();
    app.wait_for_within("id:find-query", wait).unwrap();
    app.type_text("id:find-query", "CD3E").unwrap();
    wait_items(&mut app, &bar, "the find bar's query", ALL_MACOS);
    app.press("id:find-close").unwrap();
    app.wait_for_gone("id:find-query", wait).unwrap();

    // A notebook: a line of the first cell copied, then a press in the
    // second gives the items to the second (its focus and the first's
    // blur may come in either order).
    app.press("text:cells.ipynb").unwrap();
    app.wait_for_within("id:cell-1", wait).unwrap();
    app.press(&format!("id:cell-0 >> text:{CELL_ONE}")).unwrap();
    app.press_key("mod+left").unwrap();
    app.press_key("shift+mod+right").unwrap();
    wait_items(&mut app, &bar, "the first cell's line selected", SELECTED);
    choose_and_copy(&mut app, &bar, "Copy", CELL_ONE);
    app.press(&format!("id:cell-1 >> text:{CELL_TWO}")).unwrap();
    wait_items(&mut app, &bar, "a caret in the second cell", NONE_SELECTED);
    choose(&mut app, &bar, "Select All");
    wait_items(&mut app, &bar, "the second cell selected", SELECTED);
    choose_and_copy(&mut app, &bar, "Copy", CELL_TWO);

    // The Quarto page: Select All and Copy give the file exactly.
    app.press("text:report.qmd").unwrap();
    app.wait_for_within("id:quarto-page", wait).unwrap();
    app.press("id:quarto-page >> text:Human T cell markers.")
        .unwrap();
    wait_items(&mut app, &bar, "a caret in the Quarto page", NONE_SELECTED);
    choose(&mut app, &bar, "Select All");
    wait_items(&mut app, &bar, "the Quarto page selected", SELECTED);
    choose_and_copy(&mut app, &bar, "Copy", PAGE);

    // The Console's prompt: Select All, Copy and Cut, as ⌘A, ⌘C and ⌘X.
    app.press("id:tab-console").unwrap();
    app.wait_for_within(
        "id:console-empty >> id:start-offered-kernel >> text:/^Start Python /",
        wait,
    )
    .unwrap();
    app.press("id:console-empty >> id:start-offered-kernel")
        .unwrap();
    app.wait_for_within("id:console-input", wait).unwrap();
    // The kernel is ready once the Variables pane says it has none.
    app.press("id:tab-variables").unwrap();
    app.wait_for_within("text:No variables yet.", Duration::from_secs(120))
        .unwrap();
    app.type_text("id:console-input", TYPED).unwrap();
    wait_items(&mut app, &bar, "typed at the prompt", NONE_SELECTED);
    choose(&mut app, &bar, "Select All");
    wait_items(&mut app, &bar, "the prompt selected", SELECTED);
    choose_and_copy(&mut app, &bar, "Copy", TYPED);
    choose_and_copy(&mut app, &bar, "Cut", TYPED);
    app.wait_until("the prompt emptied", wait, |s| {
        s.input_text("id:console-input")
            .ok()
            .flatten()
            .is_some_and(str::is_empty)
    })
    .unwrap();
    // The driver pastes as a step of its own; Enter runs it.
    app.paste("id:console-input", &nsh_core::PasteEvent::new(TYPED))
        .unwrap();
    choose(&mut app, &bar, "Select All");
    wait_items(&mut app, &bar, "the pasted code selected", SELECTED);
    app.press_key("enter").unwrap();
    app.wait_for_within(&format!("id:console-runs >> text:{TYPED}"), wait)
        .unwrap();
    // The run emptied the prompt, which the editor doesn't report as a
    // move of its selection: Cut and Copy are macOS's again.
    wait_items(
        &mut app,
        &bar,
        "the prompt emptied by its run",
        NONE_SELECTED,
    );

    // A run's code: Select All and Copy are the editor's, Cut stays
    // macOS's (the code can't be edited there).
    app.press(&format!("id:console-runs >> text:{TYPED}"))
        .unwrap();
    wait_items(&mut app, &bar, "a caret in a run's code", NONE_SELECTED);
    choose(&mut app, &bar, "Select All");
    wait_items(
        &mut app,
        &bar,
        "a run's code selected",
        [Item::MacOs, Item::Sandhill(true), Item::Sandhill(true)],
    );
    choose_and_copy(&mut app, &bar, "Copy", TYPED);

    if !pandas {
        eprintln!("skipping the data explorer's part: the test's Python cannot import pandas");
    } else {
        // A table: a click on a cell gives the items to the explorer. Back
        // to the document (the table takes the middle), a press in the
        // Quarto page gives them back to the editor; the table again, then
        // the Console's prompt, to the prompt.
        let genes = GENES
            .iter()
            .map(|g| format!("'{g}'"))
            .collect::<Vec<_>>()
            .join(",");
        app.paste(
            "id:console-input",
            &nsh_core::PasteEvent::new(format!(
                "import pandas as pd; res = pd.DataFrame({{'log2FoldChange': \
                 [round(0.25 + i * 0.5, 2) for i in range({})]}}, index=[{genes}]); \
                 print('table ready')",
                GENES.len()
            )),
        )
        .unwrap();
        app.press_key("enter").unwrap();
        app.wait_for_within("text:table ready", Duration::from_secs(120))
            .unwrap();
        app.wait_for_within("id:view-res", wait).unwrap();
        app.press("id:view-res").unwrap();
        app.wait_for_within("id:data-grid >> text:1.75", wait)
            .unwrap();
        let explorer = [Item::MacOs, Item::Sandhill(true), Item::Sandhill(true)];
        click_cell(&mut app, "1.75");
        app.wait_for_within("text:1 row × 1 column", wait).unwrap();
        wait_items(&mut app, &bar, "a table cell clicked", explorer);
        choose_and_copy(&mut app, &bar, "Copy", "1.75");
        // The Quarto page after the table.
        app.press("id:data-tabs >> text:Document").unwrap();
        app.wait_for_within("id:quarto-page >> text:Human T cell markers.", wait)
            .unwrap();
        app.press("id:quarto-page >> text:Human T cell markers.")
            .unwrap();
        wait_items(&mut app, &bar, "the page after the table", NONE_SELECTED);
        choose(&mut app, &bar, "Select All");
        wait_items(&mut app, &bar, "the page selected again", SELECTED);
        choose_and_copy(&mut app, &bar, "Copy", PAGE);
        // The table again, then the Console's prompt.
        app.press("id:data-tabs >> text:res").unwrap();
        app.wait_for_within("id:data-grid >> text:1.75", wait)
            .unwrap();
        click_cell(&mut app, "1.75");
        wait_items(&mut app, &bar, "the table clicked again", explorer);
        // What ⌘C copies there (the block, whatever its shape), then the
        // menu's Copy: the same.
        app.set_clipboard(Some("before".into()));
        app.press_key("mod+c").unwrap();
        app.wait_until("⌘C in the table", wait, |s| {
            s.clipboard() != Some("before")
        })
        .unwrap();
        let block = app.screen().clipboard().unwrap().to_string();
        assert!(block.ends_with("1.75"), "{block}");
        choose_and_copy(&mut app, &bar, "Copy", &block);
        app.type_text("id:console-input", "len(panel)").unwrap();
        wait_items(&mut app, &bar, "the prompt after the table", NONE_SELECTED);
        choose(&mut app, &bar, "Select All");
        wait_items(&mut app, &bar, "the prompt selected again", SELECTED);
        choose_and_copy(&mut app, &bar, "Copy", "len(panel)");
    }

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
