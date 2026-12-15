//! Selecting a block of cells in the data explorer and copying it
//! (`docs/design/explorer-copy-plan.md`), with a real Python kernel
//! and a daemon of the test's own: a press and a Shift-press, a drag, the
//! Shift-arrows and ⌘A each select a block; ⌘C and the right-click menu
//! copy it from the rows the explorer holds or from the kernel. Cancel
//! and the size limit keep the clipboard; a pin clears the block; ⌘C goes to
//! the table only while it has the keyboard. The menu bar's Edit ▸ Copy and
//! Select All do what ⌘C and ⌘A do while the table has the keyboard, greyed
//! out when they can't; once it gives it up they are the Console input's
//! (`tests/edit_menu.rs`) while it edits, and macOS's own otherwise.
//!
//! The tables are human: a DESeq2-like result (made-up numbers, human gene
//! symbols as its row names) and a PBMC-like `obs` of 3,000 cells.
//!
//! Skips (with a message) when sandhilld isn't built or the test's Python
//! lacks ipykernel or pandas.

#![cfg(target_os = "macos")]

use std::{
    process::Stdio,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use nsh_core::{
    EventKind, EventPayload, MountItem, PayloadValue, ROOT_ID,
    desktop::{DesktopCommand, MenuAction, MenuItem, MenuRole},
    geometry::{point, px},
    platform::Idiom,
};
use nsh_testing::{DragOptions, Headless};
use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::data_grid::{click_cell, hit_layer};

/// 61 human genes: an odd count, so the table's middle is a row's middle.
const GENES: [&str; 61] = [
    "CD3E", "CD3D", "CD4", "CD8A", "CD8B", "MS4A1", "CD79A", "CD79B", "CD14", "LYZ", "FCGR3A",
    "NKG7", "GNLY", "PPBP", "PF4", "IL7R", "CCR7", "S100A8", "S100A9", "FCER1A", "CST3", "HLA-DRA",
    "HLA-DRB1", "CD74", "GZMB", "GZMA", "GZMK", "PRF1", "KLRD1", "KLRB1", "SELL", "LEF1", "TCF7",
    "FOXP3", "IL2RA", "CTLA4", "MKI67", "TOP2A", "ACTB", "GAPDH", "MALAT1", "B2M", "TMSB4X", "FTL",
    "FTH1", "VIM", "JUN", "FOS", "DUSP1", "IFITM3", "ISG15", "MX1", "IRF7", "CXCR4", "CD69", "TNF",
    "IL1B", "CXCL8", "CCL5", "LTB", "CD247",
];

/// The tables, made in the session: `res` with the genes as its row names
/// (a missing padj, quotes and a tab in `note`), and `obs` with 3,000
/// cells, more than the explorer reads at once.
fn tables_code() -> String {
    let genes = GENES
        .iter()
        .map(|g| format!("'{g}'"))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "import pandas as pd; import numpy as np; \
         SlowLabel = type('SlowLabel', (), {{'__str__': lambda self: (__import__('time').sleep(1), 'AAAC002999-1')[1]}}); \
         res = pd.DataFrame({{\
         'baseMean': [round(100 + 37.5 * i, 2) for i in range(61)], \
         'log2FoldChange': [round((i % 7 - 3) * 0.61, 3) for i in range(61)], \
         'padj': [3.1e-131 if i == 0 else (None if i == 2 else (i + 1) / 1000) for i in range(61)], \
         'note': ['say \"hi\"' if i == 1 else ('a\\tb' if i == 3 else f'n{{i}}') for i in range(61)]}}, \
         index=[{genes}]); \
         obs = pd.DataFrame({{\
         'n_genes': [800 + i % 900 for i in range(3000)], \
         'percent_mt': [round(1 + (i % 50) / 10, 1) for i in range(3000)], \
         'cell_type': pd.Categorical([['CD4 T', 'B', 'CD14 Mono', 'NK'][i % 4] for i in range(3000)])}}, \
         index=[f'AAAC{{i:06d}}-1' for i in range(2999)] + [SlowLabel()]); \
         large = pd.DataFrame(np.ones((250001, 3), dtype=int), columns=['CD3E', 'MS4A1', 'LYZ']); \
         print('tables ' + 'ready')"
    )
}

/// The footer's left: the block's size or what a copy took.
fn block(app: &mut Headless, words: &str, wait: Duration) {
    app.wait_for_within(&format!("text:{words}"), wait)
        .unwrap_or_else(|e| panic!("{words}: {e}"));
}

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

/// Edit ▸ `label` in the menu bar shown now: Sandhill's own item, or
/// macOS's (a role, labelled by the platform).
fn edit_item(bar: &MenuBar, label: &str) -> MenuAction {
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
                Some(action.clone())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("the Edit menu has no {label}"))
}

/// Edit ▸ `label` is Sandhill's own (`true`, with whether it can be
/// chosen: the explorer's, or the code editor's that has the keyboard)
/// or macOS's (`false`).
fn explorers(bar: &MenuBar, label: &str, enabled: bool) -> bool {
    let item = edit_item(bar, label);
    item.id != 0 && item.role.is_none() && item.enabled == enabled
}

/// Edit ▸ `label` is macOS's `role` item, for the text that has the
/// keyboard.
fn macos(bar: &MenuBar, label: &str, role: MenuRole) -> bool {
    let item = edit_item(bar, label);
    (item.id, item.role) == (0, Some(role))
}

/// Chooses Edit ▸ `label` from the menu bar, as a click on it does: the
/// app hears the item's id.
fn choose_edit_item(app: &mut Headless, bar: &MenuBar, label: &str) {
    let item = edit_item(bar, label);
    assert!(item.enabled, "Edit ▸ {label} is greyed out");
    assert!(
        item.id != 0,
        "Edit ▸ {label} is macOS's, not the explorer's"
    );
    app.engine().control().dispatch_event(
        ROOT_ID,
        EventKind::Menu,
        EventPayload::Map(vec![("id", PayloadValue::Number(f64::from(item.id)))]),
    );
}

fn check_numeric_filters(app: &mut Headless, wait: Duration) {
    let wait_menu = |app: &mut Headless| {
        let deadline = Instant::now() + wait;
        while app.menu().is_none() {
            assert!(Instant::now() < deadline, "the menu did not open");
            app.next_change(Duration::from_millis(20)).unwrap();
        }
    };
    let open = |app: &mut Headless, column: &str| {
        app.press("id:data-filter").unwrap();
        wait_menu(app);
        app.choose_menu_item(column).unwrap();
        app.press("id:data-filter-operator").unwrap();
        wait_menu(app);
    };
    open(app, "note");
    assert!(app.menu().unwrap().iter().all(|item| !matches!(
        item.label.as_str(),
        "Not between" | "Absolute value greater than"
    )));
    app.close_menu().unwrap();
    app.press("text:Cancel").unwrap();

    for (operator, input, chip, rows) in [
        (
            "Not between",
            "−0.5, 1",
            "log2FoldChange not between -0.5 and 1",
            43,
        ),
        (
            "Absolute value greater than",
            "1",
            "|log2FoldChange| > 1",
            34,
        ),
    ] {
        open(app, "log2FoldChange");
        app.choose_menu_item(operator).unwrap();
        app.paste("id:data-filter-value", &nsh_core::PasteEvent::new(input))
            .unwrap();
        app.press("id:data-apply-filter").unwrap();
        app.wait_for_within(&format!("text:{chip}"), wait).unwrap();
        app.wait_for_within(&format!("text:{rows} of 61 rows · 4 columns"), wait)
            .unwrap();

        // nsh's headless clipboard lives inside this test process.
        app.set_clipboard(None);
        app.press("id:data-export").unwrap();
        wait_menu(app);
        app.choose_menu_item("Copy Filters as Code").unwrap();
        app.wait_until("copied code", wait, |s| {
            s.clipboard()
                .is_some_and(|code| code.contains("res.loc[") && code.contains(" | "))
        })
        .unwrap();
        app.press("text:Clear all").unwrap();
        app.wait_for_within("text:61 of 61 rows · 4 columns", wait)
            .unwrap();
    }
}

#[test]
fn select_and_copy_a_block_of_cells() {
    let Some(exe) = support::sandhilld() else {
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
    if !support::python_has_pandas(&python, &home) {
        eprintln!("skipping: the test's Python cannot import pandas");
        return;
    }
    support::write_kernelspec(
        &jupyter,
        "copy-test-python",
        json!({"argv": [python, "-m", "ipykernel_launcher", "-f", "{connection_file}"],
               "display_name": "Copy Test Python", "language": "python"}),
    );
    std::fs::create_dir_all(project.join(".sandhill")).unwrap();
    std::fs::write(
        project.join(".sandhill/project.toml"),
        "[kernels]\npython = \"copy-test-python\"\n",
    )
    .unwrap();
    let log = std::fs::File::create(root.join("daemon.log")).unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("JUPYTER_PATH", &jupyter)
            .envs(common::daemon_env(temp.path(), false))
            .stdin(Stdio::null())
            .stderr(log),
        &socket,
    );
    // This is the only test in its process.
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&temp, &exe, &state, false);
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();

    let mut config = support::app_config(1650.0, 962.0);
    // A desktop: a click outside a text field ends its editing.
    config.environment.idiom = Idiom::Desktop;
    let mut app = Headless::start(config).unwrap();
    let bar = watch_menu_bar(&mut app);
    let wait = Duration::from_secs(60);
    app.wait_for_within("id:welcome-sidebar", wait).unwrap();
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", wait).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_gone("id:trust-folder", wait).unwrap();
    app.press("id:tab-console").unwrap();
    app.wait_for_within(
        "id:console-empty >> id:start-offered-kernel >> text:/^Start Python /",
        wait,
    )
    .unwrap();
    app.press("id:console-empty >> id:start-offered-kernel")
        .unwrap();
    app.wait_for_within("id:console-input", wait).unwrap();
    app.press("id:tab-variables").unwrap();
    app.wait_for_within("text:No variables yet.", Duration::from_secs(120))
        .unwrap();
    // Pasted: typing closes brackets and quotes by itself.
    app.paste(
        "id:console-input",
        &nsh_core::PasteEvent::new(tables_code()),
    )
    .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("text:tables ready", Duration::from_secs(120))
        .unwrap();
    app.wait_for_within("id:view-res", wait).unwrap();
    app.press("id:view-res").unwrap();
    // The counts with thousands separators; nothing selected yet.
    app.wait_for_within("text:61 of 61 rows · 4 columns", wait)
        .unwrap();
    app.wait_for_within("id:data-grid >> text:n2", wait)
        .unwrap();
    assert!(!app.screen().matches("id:data-block").unwrap());
    // Edit ▸ Copy and Select All are macOS's until the table has the
    // keyboard.
    assert_eq!(edit_item(&bar, "Copy").role, Some(MenuRole::Copy));
    assert_eq!(
        edit_item(&bar, "Select All").role,
        Some(MenuRole::SelectAll)
    );
    check_numeric_filters(&mut app, wait);

    // A press, then a Shift-press: a block, the row names in it.
    click_cell(&mut app, "CD3E");
    block(&mut app, "1 row × 1 column", wait);
    app.hold_keys("shift", true).unwrap();
    click_cell(&mut app, "n2");
    app.hold_keys("shift", false).unwrap();
    block(&mut app, "3 rows × 5 columns", wait);

    // ⌘C: values only, as shown; a missing value is an empty cell, text
    // with quotes or a tab is quoted.
    let three = "CD3E\t100\t-1.83\t3.1e-131\tn0\nCD3D\t137.5\t-1.22\t0.002\t\"say \"\"hi\"\"\"\nCD4\t175\t-0.61\t\tn2";
    app.set_clipboard(Some("before".into()));
    app.press_key("mod+c").unwrap();
    assert_eq!(app.screen().clipboard(), Some(three));
    block(&mut app, "Copied 15 cells", wait);

    // The menu bar's Edit ▸ Copy, while the table has the keyboard: the
    // explorer's own item, enabled, copying what ⌘C copies.
    app.wait_until("the explorer's Edit ▸ Copy", wait, {
        let bar = bar.clone();
        move |_| explorers(&bar, "Copy", true) && explorers(&bar, "Select All", true)
    })
    .unwrap();
    app.set_clipboard(Some("before".into()));
    choose_edit_item(&mut app, &bar, "Copy");
    app.wait_until("Edit ▸ Copy copied", wait, |s| {
        s.clipboard() != Some("before")
    })
    .unwrap();
    assert_eq!(app.screen().clipboard(), Some(three));
    block(&mut app, "Copied 15 cells", wait);

    // The Shift-arrows move the far corner; ⌘⇧↓ goes to the last row.
    app.press_key("shift+down").unwrap();
    block(&mut app, "4 rows × 5 columns", wait);
    app.press_key("shift+left").unwrap();
    block(&mut app, "4 rows × 4 columns", wait);
    app.press_key("shift+mod+down").unwrap();
    block(&mut app, "61 rows × 4 columns", wait);
    // ⌘A: every cell shown, the row names too.
    app.press_key("mod+a").unwrap();
    block(&mut app, "61 rows × 5 columns", wait);
    app.press_key("mod+c").unwrap();
    let all = app.screen().clipboard().unwrap().to_string();
    assert_eq!(all.lines().count(), 61, "{all}");
    assert!(all.starts_with("CD3E\t100\t"), "{all}");
    assert!(all.ends_with("\nCD247\t2350\t0.61\t0.061\tn60"), "{all}");
    // Edit ▸ Select All, as ⌘A: back to every cell after a smaller block.
    app.press_key("shift+left").unwrap();
    block(&mut app, "61 rows × 4 columns", wait);
    choose_edit_item(&mut app, &bar, "Select All");
    block(&mut app, "61 rows × 5 columns", wait);

    // A right-click in the block: Copy with Names adds the titles, and
    // the row names under an empty corner.
    app.wheel("id:data-grid", point(px(0.0), px(-100_000.0)))
        .unwrap();
    app.wait_for_within("id:data-grid >> text:137.5", wait)
        .unwrap();
    click_cell(&mut app, "137.5");
    app.hold_keys("shift", true).unwrap();
    click_cell(&mut app, "0.002");
    app.hold_keys("shift", false).unwrap();
    block(&mut app, "1 row × 3 columns", wait);
    app.right_click("id:data-grid >> text:-1.22 >> nth=0")
        .unwrap();
    app.choose_menu_item("Copy with Names").unwrap();
    assert_eq!(
        app.screen().clipboard(),
        Some("\tbaseMean\tlog2FoldChange\tpadj\nCD3D\t137.5\t-1.22\t0.002")
    );
    // A right-click outside it selects that cell first: one cell, bare.
    app.right_click("id:data-grid >> text:n5").unwrap();
    block(&mut app, "1 row × 1 column", wait);
    app.choose_menu_item("Copy").unwrap();
    assert_eq!(app.screen().clipboard(), Some("n5"));
    app.right_click("id:data-grid >> text:n5").unwrap();
    app.choose_menu_item("Select Whole Rows").unwrap();
    block(&mut app, "1 row × 5 columns", wait);

    // A Shift-press on another title: every column between, every row.
    app.press("id:data-grid >> text:baseMean").unwrap();
    app.hold_keys("shift", true).unwrap();
    app.press("id:data-grid >> text:padj").unwrap();
    app.hold_keys("shift", false).unwrap();
    block(&mut app, "61 rows × 3 columns", wait);

    // A drag from the middle of the table down two rows: a block of one
    // column. The drag starts in the middle of the view that takes the
    // table's drags, the middle of row 30 of 61.
    let row = {
        let s = app.screen();
        let y = |gene: &str| {
            s.layout(&format!("id:data-grid >> text:{gene}"))
                .unwrap()
                .unwrap()
                .bounds
                .origin
                .y
                .0
        };
        y("CD3D") - y("CD3E")
    };
    // To the top, then twenty rows down: row 30 is in view.
    app.wheel("id:data-grid", point(px(0.0), px(-row * 100.0)))
        .unwrap();
    app.wheel("id:data-grid", point(px(0.0), px(row * 20.0)))
        .unwrap();
    app.wait_for_within("id:data-grid >> text:SELL", wait)
        .unwrap();
    let hit = hit_layer(app.screen());
    app.drag(&hit, point(px(0.0), px(row * 2.0)), DragOptions::default())
        .unwrap();
    block(&mut app, "3 rows × 1 column", wait);

    // A pin moves the columns: the block goes.
    click_cell(&mut app, "SELL");
    block(&mut app, "1 row × 1 column", wait);
    app.press("id:data-column-2").unwrap();
    app.choose_menu_item("Pin").unwrap();
    app.wait_for_gone("id:data-block", wait).unwrap();

    // ⌘C reaches the table only while it has the keyboard: not while the
    // Console's input edits (⌘A and ⌘C are its own there), nor after
    // Escape cleared the block and then gave the keyboard up.
    click_cell(&mut app, "SELL");
    block(&mut app, "1 row × 1 column", wait);
    app.type_text("id:console-input", "typed_in_the_console")
        .unwrap();
    app.press_key("mod+a").unwrap();
    app.press_key("mod+c").unwrap();
    assert_eq!(app.screen().clipboard(), Some("typed_in_the_console"));
    assert!(app.screen().matches("text:1 row × 1 column").unwrap());
    // So are Edit ▸ Copy and Select All: the Console input's own (its
    // code editor's, `src/editor/edit_menu.rs`), for its text, though the
    // table kept its block and the keyboard as it knows it.
    app.wait_until("the Console's Edit items", wait, {
        let bar = bar.clone();
        move |_| explorers(&bar, "Copy", true) && explorers(&bar, "Select All", true)
    })
    .unwrap();
    app.set_clipboard(Some("before".into()));
    choose_edit_item(&mut app, &bar, "Copy");
    app.wait_until("Edit ▸ Copy in the Console", wait, |s| {
        s.clipboard() != Some("before")
    })
    .unwrap();
    assert_eq!(app.screen().clipboard(), Some("typed_in_the_console"));
    assert!(app.screen().matches("text:1 row × 1 column").unwrap());
    click_cell(&mut app, "SELL");
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:data-block", wait).unwrap();
    // Nothing selected: Edit ▸ Copy is greyed out, Select All is not.
    app.wait_until("Edit ▸ Copy greyed out", wait, {
        let bar = bar.clone();
        move |_| explorers(&bar, "Copy", false) && explorers(&bar, "Select All", true)
    })
    .unwrap();
    app.press_key("escape").unwrap();
    app.set_clipboard(Some("before".into()));
    app.press_key("mod+c").unwrap();
    assert_eq!(app.screen().clipboard(), Some("before"));
    // The table gave the keyboard up: macOS's items again, for the text
    // that has it.
    assert!(macos(&bar, "Copy", MenuRole::Copy));
    assert!(macos(&bar, "Select All", MenuRole::SelectAll));

    // A block past those rows copies what the kernel reads in view order.
    app.wait_for_within("id:view-obs", wait).unwrap();
    app.press("id:view-obs").unwrap();
    app.wait_for_within("text:3,000 of 3,000 rows · 3 columns", wait)
        .unwrap();
    app.wait_for_within("id:data-grid >> text:AAAC000000-1", wait)
        .unwrap();
    // Its other columns come in a moment after the first.
    app.wait_for_within("id:data-grid >> text:CD4 T >> nth=0", wait)
        .unwrap();
    click_cell(&mut app, "AAAC000000-1");
    app.press_key("mod+a").unwrap();
    block(&mut app, "3,000 rows × 4 columns", wait);
    app.set_clipboard(Some("before".into()));
    app.press_key("mod+c").unwrap();
    block(&mut app, "Copying 12,000 cells…", wait);
    block(&mut app, "Copied 12,000 cells", wait);
    // Read under the sort, filters and search shown, by the runtime check.
    assert!(
        sandhill_proto::checks::checked(
            "copied rows are the rows shown under the current sort, filters and search"
        ) > 0
    );
    let clipboard = app.screen().clipboard().unwrap();
    assert_eq!(clipboard.lines().count(), 3000);
    assert!(clipboard.starts_with("AAAC000000-1\t800\t1\tCD4 T\n"));
    assert!(clipboard.ends_with("\nAAAC002999-1\t1099\t5.9\tNK"));

    // Cancel while the kernel is still formatting the special last label.
    app.set_clipboard(Some("before".into()));
    app.press_key("mod+c").unwrap();
    block(&mut app, "Copying 12,000 cells…", wait);
    app.press("id:data-copy-cancel").unwrap();
    app.wait_for_gone("id:data-copy-cancel", wait).unwrap();
    // Wait for the same kernel to read the last page, beyond the first
    // request's completion, before checking that it discarded the answer.
    app.wheel("id:data-grid", point(px(0.0), px(1_000_000.0)))
        .unwrap();
    app.wait_for_within("id:data-grid >> text:AAAC002999-1", wait)
        .unwrap();
    assert_eq!(app.screen().clipboard(), Some("before"));

    app.press("id:data-column-0").unwrap();
    app.choose_menu_item("Copy Column").unwrap();
    block(&mut app, "Copied 3,000 cells", wait);
    let column = app.screen().clipboard().unwrap();
    assert_eq!(column.lines().count(), 3001);
    assert!(column.starts_with("n_genes\n800\n801\n"));
    assert!(column.ends_with("\n1099"));
    app.wheel("id:data-grid", point(px(0.0), px(-1_000_000.0)))
        .unwrap();
    app.wait_for_within("id:data-grid >> text:AAAC000001-1", wait)
        .unwrap();
    click_cell(&mut app, "AAAC000001-1");
    // A category copies as its label.
    app.press_key("shift+mod+right").unwrap();
    block(&mut app, "1 row × 4 columns", wait);
    app.press_key("mod+c").unwrap();
    assert_eq!(app.screen().clipboard(), Some("AAAC000001-1\t801\t1.1\tB"));

    app.wait_for_within("id:view-large", wait).unwrap();
    app.press("id:view-large").unwrap();
    app.wait_for_within("text:250,001 of 250,001 rows · 3 columns", wait)
        .unwrap();
    app.wait_for_within("id:data-grid >> text:0", wait).unwrap();
    click_cell(&mut app, "0");
    app.press_key("mod+a").unwrap();
    app.set_clipboard(Some("before".into()));
    app.press_key("mod+c").unwrap();
    block(
        &mut app,
        "Too many cells to copy: 1,000,004. Copy takes 1,000,000 at most. Select fewer, or save the whole table.",
        wait,
    );
    assert!(app.screen().matches("id:data-copy-save").unwrap());
    assert_eq!(app.screen().clipboard(), Some("before"));
    click_cell(&mut app, "0");
    app.wait_for_gone("id:data-copy-note", wait).unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
