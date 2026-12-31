//! The phase 1 path on nsh's headless driver, with no window: File → Open
//! Folder… (the dialog answered with a project), Trust Folder, a notebook
//! opened from the tree, its first cell run in a real Python kernel by a
//! test-owned sandhilld, and the cell's text output shown.
//!
//! Skips (with a message) when sandhilld isn't built or no Python kernel is
//! installed, as the workspace's kernel tests do.

use base64::Engine as _;
use std::process::Stdio;
use std::time::Duration;

use nsh_core::geometry::{point, px, size};
use nsh_core::{PasteEvent, ViewKind};
use nsh_testing::Headless;
use sandhill_proto::skips;

use crate::{common, support};

fn at_display_size(selector: &str, screen: &nsh_testing::Screen) -> bool {
    screen
        .layout(selector)
        .ok()
        .flatten()
        .is_some_and(|p| p.bounds.size == size(px(100.0), px(50.0)))
}

/// The pictures that `text` names show as it opens: a file of the project in
/// its own size, 40 by 30, and one that isn't there as its name.
fn shows_its_pictures(app: &mut Headless, text: &str, long: Duration) {
    app.wait_for_within(&format!("{text} >> text:/Gone/"), long)
        .unwrap();
    let here = |s: &nsh_testing::Screen| {
        let mut nodes = s.layout_nodes().into_iter();
        nodes.any(|n| n.kind == ViewKind::Image && n.bounds.size == size(px(40.0), px(30.0)))
    };
    app.wait_until("the picture in its own size", long, here)
        .unwrap();
    let name = format!("{text} >> text:/Here/");
    assert_eq!(app.screen().count(&name), Ok(0));
}

#[test]
fn open_a_folder_open_a_notebook_and_run_a_cell() {
    let Some(exe) = support::sandhilld() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let Some(python) = support::python_kernel(&home) else {
        return;
    };
    let has_pandas = support::python_has_pandas(&python, &home);
    let state = dir.path().join("state");
    let socket = state.join("sandhilld.sock");
    let project = dir.path().join("project");
    let notebook_text = "# A check\n\nText with `notebook_inline`.\n\n![Here](here.png) and ![Gone](gone.png)\n\n```\nnotebook_example\n```";
    std::fs::create_dir_all(project.join(".sandhill")).unwrap();
    std::fs::write(
        project.join(".sandhill/project.toml"),
        "[kernels]\nr = \"detect\"\npython = \"detect\"\n",
    )
    .unwrap();
    std::fs::write(
        project.join("run.sh"),
        "printf 'from a saved script\n' > job-result.txt",
    )
    .unwrap();
    std::fs::write(
        project.join("first.ipynb"),
        serde_json::json!({
            "cells": [
                {"cell_type": "markdown", "id": "intro", "metadata": {}, "source": notebook_text},
                {"cell_type": "code", "id": "hello", "metadata": {}, "outputs": [],
                 "execution_count": null, "source": "x = 41\nprint('hello from nsh')\n6 * 7"},
                {"cell_type": "code", "id": "again", "metadata": {}, "outputs": [],
                 "execution_count": null, "source": "print('x is', x + 1)"}
            ],
            "metadata": {"kernelspec": {"name": "python3", "language": "python", "display_name": "Python 3"}},
            "nbformat": 4, "nbformat_minor": 5
        })
        .to_string(),
    )
    .unwrap();
    let mut plot = resvg::tiny_skia::Pixmap::new(200, 100).unwrap();
    plot.fill(resvg::tiny_skia::Color::BLACK);
    let png = base64::engine::general_purpose::STANDARD.encode(plot.encode_png().unwrap());
    // A script whose one line draws the same picture.
    std::fs::write(
        project.join("draw.py"),
        format!(
            "from IPython.display import Image, display; import base64; \
             display(Image(data=base64.b64decode('{png}'), retina=True))\n"
        ),
    )
    .unwrap();
    std::fs::write(
        project.join("second.ipynb"),
        serde_json::json!({
            "cells": [
                {"cell_type": "markdown", "id": "t", "metadata": {}, "source": "# Second notebook"},
                // A data frame's saved output, drawn as a grid.
                {"cell_type": "code", "id": "df", "metadata": {}, "execution_count": 1,
                 "source": "df", "outputs": [{"output_type": "execute_result", "execution_count": 1,
                    "metadata": {}, "data": {
                        "text/plain": "   gene  count\n0  CD3E     12",
                        "text/html": "<table border=\"1\" class=\"dataframe\"><thead><tr><th></th><th>gene</th><th>count</th></tr></thead><tbody><tr><th>0</th><td>CD3E</td><td>12</td></tr><tr><th>1</th><td>MS4A1</td><td>7</td></tr></tbody></table><p>2 rows × 2 columns</p>"}}]},
                {"cell_type": "code", "id": "saved-plot", "metadata": {}, "execution_count": 2,
                 "source": "figure", "outputs": [{"output_type": "display_data",
                    "data": {"image/png": png}, "metadata": {"image/png": {"width": 100, "height": 50}}}]}
            ],
            "metadata": {"kernelspec": {"name": "python3", "language": "python"}},
            "nbformat": 4, "nbformat_minor": 5
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        project.join("report.qmd"),
        "---\ntitle: A Quarto report\n---\n\n# A Quarto report\n\nSome words.\n\n```{python}\nprint('quarto', 3 + 4)\n```\n\nSome closing words.\n",
    )
    .unwrap();
    std::fs::write(project.join("analysis.R"), "x <- 1\n").unwrap();
    std::fs::write(
        project.join("notes.md"),
        "# Notes\n\nSome *words* and `markdown_inline`.\n\n![Gone](gone.png) and ![Here](there.png)\n\n```\nmarkdown_example\n```\n",
    )
    .unwrap();
    // Each asked for by one document alone: its first opening is the only one.
    let picture = resvg::tiny_skia::Pixmap::new(40, 30).unwrap();
    for name in ["here.png", "there.png"] {
        std::fs::write(project.join(name), picture.encode_png().unwrap()).unwrap();
    }
    std::fs::write(
        project.join("table.xlsx"),
        b"PK\x03\x04 not really a workbook",
    )
    .unwrap();
    // A daemon of the test's own, in its own state folder.
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("JUPYTER_PATH", home.join("jupyter"))
            .envs(common::daemon_env(dir.path(), false))
            .stdin(Stdio::null())
            .stderr(Stdio::null()),
        &socket,
    );
    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&dir, &exe, &state, false);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        // Glass and appearance as the defaults, whatever this Mac has set.
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    support::large_code_setting(&home);
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();

    let config = support::app_config(1400.0, 900.0);
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);

    app.wait_for_within("id:welcome-sidebar", long).unwrap();
    // File → Open Folder…, its dialog answered with the project.
    app.on_open_dialog(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("text:first.ipynb", long).unwrap();
    // Restricted Mode first: the panes say so, and the title bar's chip
    // asks again.
    app.wait_for_within("id:trust-restricted", long).unwrap();
    app.press("id:trust-restricted").unwrap();
    app.wait_for_gone("id:trust-folder", long).unwrap();
    app.wait_for_within("text:Restricted Mode: trust this folder to run code.", long)
        .unwrap();
    app.press("id:restricted-chip").unwrap();
    app.wait_for_within("id:trust-folder", long).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_gone("id:trust-folder", long).unwrap();
    app.wait_for_gone("id:restricted-chip", long).unwrap();

    // Files' sizes have fixed-width digits, so a column of them lines up
    // (look refresh step 21).
    let tabular = nsh_core::FontVariant::TABULAR_NUMS;
    let size = app.screen().span_style("text:7 B").unwrap();
    assert_ne!(size.font_variant.0 & tabular, 0, "{size:?}");
    // The notebook, from the tree.
    app.press("text:first.ipynb").unwrap();
    app.wait_for_within("text:A check", long).unwrap();
    app.wait_for_within("id:run-1", long).unwrap();
    shows_its_pictures(&mut app, "id:text-cell-0", long);
    // Notebook text reads at n + 1 (16 at this test's 15), its code a
    // point under (the Text design). Its lines fill the column, here
    // narrower than GitHub's width (980 at 15, so 1045⅓ at 16), and keep
    // to the left with the code cells (Juanjose, 2026-11-29).
    for word in ["notebook_inline", "notebook_example"] {
        support::code_span(app.screen(), &format!("id:cells >> text:/{word}/"), 15.0);
    }
    let (text_cell, code_cell) = {
        let s = app.screen();
        let b = |id: &str| s.layout(id).unwrap().unwrap().bounds;
        (b("id:text-cell-0"), b("id:cell-1"))
    };
    assert!(text_cell.size.width.0 > 32.0 * 16.0, "{text_cell:?}");
    assert!(
        text_cell.size.width.0 <= 980.0 / 15.0 * 16.0 + 0.5,
        "{text_cell:?}"
    );
    assert!(
        text_cell.origin.x.0 < code_cell.origin.x.0 + 40.0,
        "{text_cell:?} {code_cell:?}"
    );

    // Its code cell, run.
    app.press("id:run-1").unwrap();
    app.wait_for_within("text:hello from nsh", Duration::from_secs(120))
        .unwrap();
    app.wait_for_within("text:42", long).unwrap();
    // The run line counts the run once it has finished.
    app.wait_for_within("text:Output [1]", long).unwrap();

    // A line typed at the top of the next cell, then Shift+Return there: the
    // cell as edited runs, in the same kernel.
    app.type_text("id:cell-2", "print('typed', x + 1)\n")
        .unwrap();
    app.press_key("shift+enter").unwrap();
    app.wait_for_within("text:typed 42\nx is 42", long).unwrap();

    // ⌘S writes the edited cell into the notebook on disk.
    app.press_key("mod+s").unwrap();
    let first = project.join("first.ipynb");
    app.wait_until("the notebook saved", long, |_| {
        std::fs::read_to_string(&first).is_ok_and(|t| t.contains("print('typed', x + 1)"))
    })
    .unwrap();
    let saved: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&first).unwrap()).unwrap();
    assert_eq!(saved["cells"][2]["id"], "again", "cell ids are kept");
    assert_eq!(
        saved["cells"][0]["source"],
        serde_json::json!(notebook_text.split_inclusive('\n').collect::<Vec<_>>())
    );

    // Another notebook: the title bar's tab follows it.
    app.press("text:second.ipynb").unwrap();
    app.wait_for_within("text:Second notebook", long).unwrap();
    app.wait_for_within("id:table", long).unwrap();
    app.wait_for_within("text:MS4A1", long).unwrap();
    app.wait_until("the plot reopened at display size", long, |s| {
        at_display_size("id:output-content-saved-plot >> id:plot", s)
    })
    .unwrap();
    // A plot kept in the notebook, with no session behind it: Copy and Zoom
    // over its corner (question 826) copy it and open it as drawn.
    app.set_clipboard(Some("before".into()));
    app.press("id:output-content-saved-plot >> id:output-plot-copy")
        .unwrap();
    app.wait_until("the kept plot copied", long, |s| s.clipboard().is_none())
        .unwrap();
    app.press("id:output-content-saved-plot >> id:output-plot-zoom")
        .unwrap();
    app.wait_until("the kept plot opened as drawn", long, |s| {
        s.matches("id:plot-zoom-card >> id:plot").unwrap_or(false)
            && s.texts()
                .iter()
                .any(|t| t.starts_with("Saved as drawn. it was kept in the file"))
    })
    .unwrap();
    app.press("id:plot-zoom-close").unwrap();
    app.wait_for_gone("id:plot-zoom-card", long).unwrap();
    let tabs = app
        .screen()
        .texts()
        .iter()
        .filter(|t| **t == "second.ipynb")
        .count();
    // The tree's row, the title bar's tab and the AI pane's "Look over
    // second.ipynb for problems" starter; the editor's bar names no file
    // (Juanjose, 2026-11-29).
    assert_eq!(
        tabs, 3,
        "the tree's row, the title bar's tab and the AI pane's starter"
    );

    // Back to the first: its kernel is still its own, with `x`, and its
    // last cell is as saved.
    app.press("id:file-tab-first.ipynb").unwrap();
    app.wait_for_within("id:run-2", long).unwrap();
    app.wait_for_within("text:typed 42\nx is 42", long).unwrap();
    // A file tab's picture is the text's size, its name 6 from it (the
    // icon gap at this test's Interface size; look refresh step 28).
    {
        let s = app.screen();
        let pic = s
            .layout("id:file-tab-first.ipynb >> id:tab-picture")
            .unwrap()
            .unwrap()
            .bounds;
        let label = s
            .layout("id:file-tab-first.ipynb >> text:first.ipynb")
            .unwrap()
            .unwrap()
            .bounds;
        // Interface size 15 here: a 15-point picture, 6 from its name.
        assert_eq!(pic.size.width.0, 15.0, "{pic:?}");
        let gap = label.origin.x.0 - (pic.origin.x.0 + pic.size.width.0);
        assert!((gap - 6.0).abs() < 0.5, "the name {gap} from its picture");
    }
    // The kernel's next run number: one past the highest shown.
    let next = app
        .screen()
        .texts()
        .iter()
        .filter_map(|t| {
            t.strip_prefix("Output [")?
                .strip_suffix(']')?
                .parse::<u64>()
                .ok()
        })
        .max()
        .unwrap_or(0)
        + 1;
    app.press("id:run-2").unwrap();
    app.wait_for_within(&format!("text:Output [{next}]"), long)
        .unwrap();
    app.wait_for_within("text:typed 42\nx is 42", long).unwrap();

    // Unsaved changes stay in their tab while another document opens;
    // closing the tab asks (its kernel runs, so the close card), and Don't
    // Save leaves the file as it was.
    app.type_text("id:cell-1", "y = 1\n").unwrap();
    app.press("text:report.qmd").unwrap();
    app.wait_for_within("id:quarto-page >> text:# A Quarto report", long)
        .unwrap();
    app.press("id:file-tab-first.ipynb").unwrap();
    app.wait_for_within("text:y = 1", long).unwrap();
    app.press("id:close-first.ipynb").unwrap();
    app.wait_for_within("text:Close first.ipynb?", long)
        .unwrap();
    app.press("id:save-discard").unwrap();
    app.wait_for_gone("id:file-tab-first.ipynb", long).unwrap();
    assert!(!std::fs::read_to_string(&first).unwrap().contains("y = 1"));
    app.press("id:file-tab-report.qmd").unwrap();
    app.wait_for_within("id:quarto-page >> text:# A Quarto report", long)
        .unwrap();

    // A Quarto document, one page since 2026-12-04: a chunk run from its
    // run line, an edit saved with the prose and the chunk's options kept.
    let chunk = "id:run-line-chunk-1 >> id:chunk-run";
    app.wait_for_within(chunk, long).unwrap();
    app.press(chunk).unwrap();
    app.wait_for_within("text:quarto 7", long).unwrap();
    app.press("text:print('quarto', 3 + 4)").unwrap();
    app.press_key("mod+left").unwrap();
    app.type_text("id:quarto-page", "z = 3\n").unwrap();
    app.press_key("mod+s").unwrap();
    let report = project.join("report.qmd");
    app.wait_until("the Quarto document saved", long, |_| {
        std::fs::read_to_string(&report).is_ok_and(|t| t.contains("z = 3"))
    })
    .unwrap();
    let text = std::fs::read_to_string(&report).unwrap();
    assert!(text.starts_with("---\ntitle: A Quarto report\n---\n"));
    assert!(text.contains("```{python}\nz = 3\nprint('quarto', 3 + 4)\n```"));
    // The chunks kept their ids: later saves go on from the file as saved.
    assert!(!app.shows("Saved. The cells changed shape; reopen the file to edit further."));
    assert!(text.ends_with("Some closing words.\n"));

    // Other kinds of file: a script in one editor, edited and saved;
    // Markdown with its rendered view; a binary file offered to its
    // default app (the question answered Cancel).
    app.press("text:analysis.R").unwrap();
    app.wait_for_within("id:document", long).unwrap();
    app.type_text("id:document", "y <- 2\n").unwrap();
    app.press("id:save").unwrap();
    let script = project.join("analysis.R");
    app.wait_until("the script saved", long, |_| {
        std::fs::read_to_string(&script).is_ok_and(|t| t == "y <- 2\nx <- 1\n")
    })
    .unwrap();
    app.press("text:notes.md").unwrap();
    app.wait_for_within("id:markdown-view", long).unwrap();
    app.press("id:markdown-view").unwrap();
    shows_its_pictures(&mut app, "id:markdown-page", long);
    app.wait_for_within("id:markdown-rendered", long).unwrap();
    app.wait_for_within("text:Edit source", long).unwrap();
    for word in ["markdown_inline", "markdown_example"] {
        support::code_span(
            app.screen(),
            &format!("id:markdown-rendered >> text:/{word}/"),
            15.0,
        );
    }
    let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let seen = asked.clone();
    app.on_dialog(move |d| {
        seen.lock()
            .unwrap()
            .push(d.title.clone().unwrap_or_default());
        nsh_testing::DialogAnswer::Press("Cancel".into())
    });
    app.press("text:table.xlsx").unwrap();
    app.wait_until("the default app question", long, |_| {
        !asked.lock().unwrap().is_empty()
    })
    .unwrap();
    assert_eq!(
        asked.lock().unwrap()[0],
        "Open “table.xlsx” with its default app?"
    );

    // The panes: a line dragged, a pane collapsed, maximized and hidden, and
    // each brought back.
    let gap_x = |screen: &nsh_testing::Screen| {
        screen
            .layout_nodes()
            .iter()
            .find(|n| n.test_id.as_deref() == Some("split-left"))
            .map(|n| n.bounds.origin.x.0)
            .expect("the line after the left column")
    };
    let before = gap_x(app.screen());
    app.drag(
        "label:Left panes' width",
        point(px(80.0), px(0.0)),
        nsh_testing::DragOptions::default(),
    )
    .unwrap();
    app.wait_until("the left panes 80 wider", long, |s| {
        (gap_x(s) - before - 80.0).abs() < 2.0
    })
    .unwrap();
    let console = "id:console-input";
    app.wait_for_within(console, long).unwrap();
    // No pane has size buttons (Juanjose's design for the window,
    // 2026-11-28). The window opened with the Console minimized, its tab
    // bar and the Console's one input line (Juanjose, 2026-11-29); the fold
    // button opens the Console, Terminal and Jobs and minimizes them again,
    // and a tab picked in the minimized bar opens them too.
    assert!(!app.screen().matches("id:maximize-editor").unwrap());
    assert!(!app.screen().matches("id:panel-buttons-console").unwrap());
    let minimized = |s: &nsh_testing::Screen| {
        let h = |id: &str| {
            s.layout(&format!("id:{id}"))
                .ok()
                .flatten()
                .map(|n| n.bounds.size.height.0)
        };
        match (
            h("console-panel"),
            h("console-head"),
            h("console-input-box"),
        ) {
            (Some(panel), Some(head), Some(input)) => (panel - (1.0 + head + input)).abs() < 0.5,
            _ => false,
        }
    };
    let open =
        |s: &nsh_testing::Screen| s.matches("id:console-input").unwrap_or(false) && !minimized(s);
    app.wait_until("the Console minimized", long, minimized)
        .unwrap();
    app.press("id:console-fold").unwrap();
    app.wait_until("the Console open", long, open).unwrap();
    app.press("id:console-fold").unwrap();
    app.wait_until("the Console minimized", long, minimized)
        .unwrap();
    app.wait_for_within("id:console-head >> id:tab-console", long)
        .unwrap();
    app.press("id:tab-console").unwrap();
    app.wait_until("the Console open", long, open).unwrap();
    app.press("id:console-fold").unwrap();
    app.wait_until("the Console minimized", long, minimized)
        .unwrap();
    app.press("id:console-fold").unwrap();
    app.wait_until("the Console open", long, open).unwrap();
    // The title bar's right end: plain buttons, the Console's and the
    // right column's, then search and menu, two groups set apart by space
    // (10 between groups, 2 within one); no Home (the ☰ menu's Welcome)
    // and no capsule (Juanjose, 2026-11-29), no theme button; the theme is
    // in the menu (Juanjose, 2026-11-26, question 16).
    assert!(!app.screen().matches("id:theme").unwrap());
    assert!(!app.screen().matches("id:toggle-editor").unwrap());
    assert!(!app.screen().matches("id:welcome").unwrap());
    assert!(!app.screen().matches("id:layout-capsule").unwrap());
    let x = |screen: &nsh_testing::Screen, id: &str| {
        let b = screen.layout(&format!("id:{id}")).unwrap().unwrap().bounds;
        (b.origin.x.0, b.origin.x.0 + b.size.width.0)
    };
    let s = app.screen();
    let gaps: Vec<f32> = [
        ("toggle-console", "toggle-right"),
        ("toggle-right", "palette"),
        ("palette", "main-menu"),
    ]
    .iter()
    .map(|(a, b)| x(s, b).0 - x(s, a).1)
    .collect();
    assert_eq!(gaps, [2.0, 10.0, 2.0], "{gaps:?}");
    app.press("id:main-menu").unwrap();
    app.press("id:mm-appearance").unwrap();
    app.press("id:mm-appearance-dark").unwrap();
    app.wait_until("Dark kept", long, |_| {
        std::fs::read_to_string(home.join(".sandhill/app/gpui.json"))
            .is_ok_and(|t| t.contains("\"appearance\":\"dark\""))
    })
    .unwrap();
    app.press("id:main-menu").unwrap();
    app.press("id:mm-appearance").unwrap();
    app.press("id:mm-appearance-system").unwrap();
    app.wait_until("System kept", long, |_| {
        std::fs::read_to_string(home.join(".sandhill/app/gpui.json"))
            .is_ok_and(|t| !t.contains("\"appearance\":\"dark\""))
    })
    .unwrap();
    // Opening a document shows the middle column again, hidden from the
    // ☰ menu (its title bar button went with the design for the window).
    app.press("id:main-menu").unwrap();
    app.press("id:mm-middle").unwrap();
    app.wait_for_gone(console, long).unwrap();
    app.press("id:file-run.sh").unwrap();
    app.wait_for_within(console, long).unwrap();
    let agents = "id:agent-model";
    app.wait_for_within(agents, long).unwrap();
    app.press("id:toggle-right").unwrap();
    app.wait_for_gone(agents, long).unwrap();
    app.press("id:toggle-right").unwrap();
    app.wait_for_within(agents, long).unwrap();
    // The bottom tabs keep one Console per kernel and let both shells and
    // background jobs use the same project connection.
    app.press("text:first.ipynb").unwrap();
    app.wait_until(
        "the Console follows the notebook's kernel",
        long,
        // The picker names the bound file, then its kernel, in two parts
        // (the file's gives way first in a narrow header).
        |screen| {
            screen
                .matches("id:console-kernel >> text:first.ipynb ·")
                .unwrap_or(false)
        },
    )
    .unwrap();
    app.press("id:tab-console").unwrap();
    app.type_text("id:console-input", "print('bottom console', x + 1)")
        .unwrap();
    // The Console's input has General's code font and size, as the editor
    // does (look refresh step 22; this test's settings pick Menlo at 24).
    support::code_span(
        app.screen(),
        "id:console-input >> text:/bottom console/",
        24.0,
    );
    app.press_key("enter").unwrap();
    app.wait_for_within("text:bottom console 42", long).unwrap();
    // R's console's way (Juanjose, 2026-12-03): Python's own `>>>` before
    // the run's code and at the prompt under its output, bold, in the code
    // font; no `[n]` count. A draft grows with its lines, `...` before the
    // next.
    app.wait_for_within("id:console-runs >> id:console-prompt-mark", long)
        .unwrap();
    // Once the run has finished (its output may come first).
    app.wait_for_within("id:console-input-box >> id:console-prompt-mark", long)
        .unwrap();
    let mark = app
        .screen()
        .span_style("id:console-input-box >> id:console-prompt-mark >> text:/^>/")
        .unwrap();
    assert_eq!(mark.font_weight, 700, "{mark:?}");
    assert_eq!(mark.font_size, px(24.0), "{mark:?}");
    assert!(
        app.screen()
            .matches("id:console-input-box >> text:/^>>>/")
            .unwrap()
    );
    assert!(
        !app.screen()
            .matches("id:console-runs >> text:/\\[\\d+\\]/")
            .unwrap()
    );
    let place =
        |app: &Headless, selector: &str| app.screen().layout(selector).unwrap().unwrap().bounds;
    let (last, prompt) = (
        place(&app, "text:bottom console 42"),
        place(&app, "id:console-input-box"),
    );
    assert!(
        prompt.origin.y.0 >= last.origin.y.0 + last.size.height.0 - 0.5,
        "the prompt follows the output: {last:?} {prompt:?}"
    );
    let one = place(&app, "id:console-input").size.height.0;
    app.paste("id:console-input", &PasteEvent::new("a = 1\nb = 2"))
        .unwrap();
    app.wait_for_within("id:console-input-box >> text:/^\\.\\.\\./", long)
        .unwrap();
    let two = place(&app, "id:console-input").size.height.0;
    assert!((two - 2.0 * one).abs() < 1.0, "{one} {two}");
    app.press_key("mod+a").unwrap();
    app.press_key("backspace").unwrap();
    app.wait_for_gone("id:console-input-box >> text:/^\\.\\.\\./", long)
        .unwrap();
    app.press_key("up").unwrap();
    app.press_key("enter").unwrap();
    app.wait_until("the recalled Console command ran again", long, |screen| {
        screen
            .texts()
            .into_iter()
            .filter(|text| *text == "bottom console 42")
            .count()
            == 2
    })
    .unwrap();

    app.type_text(
        "id:console-input",
        "print('answer:', input('What is the answer?'))",
    )
    .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("text:What is the answer?", long)
        .unwrap();
    app.type_text("id:console-answer", "forty-two").unwrap();
    app.press_key("enter").unwrap();
    app.wait_until("the Console returned the kernel's answer", long, |screen| {
        screen
            .texts()
            .into_iter()
            .any(|text| text.contains("answer: forty-two"))
    })
    .unwrap();

    // Variables and Help follow the current kernel, and the explorer only
    // reads the rows the viewport needs.
    app.press("id:tab-variables").unwrap();
    app.wait_for_within("id:var-x", long).unwrap();
    app.type_text("id:console-input", "?len").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("id:help-document", long).unwrap();
    app.wait_for_within("text:Return the number of items in a container.", long)
        .unwrap();
    // Help reads at the side panes' size (15 here); its code a point under.
    support::code_span(app.screen(), "id:help-document >> text:/len\\(/", 14.0);

    if has_pandas {
        app.type_text(
            "id:console-input",
            "import pandas as pd; df = pd.DataFrame({'number': range(1000000), 'label': ['sample'] * 1000000}); print('table ready')",
        ).unwrap();
        app.press_key("enter").unwrap();
        app.wait_for_within("text:table ready", long).unwrap();
        app.press("id:tab-variables").unwrap();
        app.wait_for_within("id:view-df", long).unwrap();
        app.press("id:view-df").unwrap();
        app.wait_for_within("text:1,000,000 of 1,000,000 rows · 2 columns", long)
            .unwrap();
        // Each type its colour, a category's values the plot's group colours
        // (look refresh step 31; NPG's for the first ten since 2026-12-08,
        // "Use NPG colours for up to ten groups"): `number` is whole numbers,
        // its badge on a tint of the paler teal; `label`'s one value takes
        // the first group colour, NPG's red in light, on its little chart
        // and as a dot before it in the fold.
        const FIRST_GROUP: u32 = 0xe64b35ff;
        app.wait_until("the columns' colours", long, |s| {
            background(s, "id:data-col-badge-0").map(|c| c >> 8) == Some(0x497970)
                && background(s, "id:data-col-bar-1-0") == Some(FIRST_GROUP)
        })
        .unwrap();
        app.press("id:data-col-fold-1").unwrap();
        app.wait_for_within("id:data-col-dot-1-0", long).unwrap();
        assert_eq!(
            background(app.screen(), "id:data-col-dot-1-0"),
            Some(FIRST_GROUP)
        );
        // A value pressed is the filter: raised under its chip and keeping
        // its colour; the chip's × takes the filter away.
        app.press("id:data-col-value-1-0").unwrap();
        app.wait_for_within("id:data-col-chip-1", long).unwrap();
        app.hover("id:data-col-badge-0").unwrap();
        app.wait_until("the filtered value raised", long, |s| {
            background(s, "id:data-col-value-1-0") == support::surfaces::raised()
                && background(s, "id:data-col-dot-1-0") == Some(FIRST_GROUP)
        })
        .unwrap();
        app.press("id:data-col-unfilter-1").unwrap();
        app.wait_for_gone("id:data-col-chip-1", long).unwrap();
        // A hidden column's badge and chart drop to 40%.
        app.press("id:data-col-shown-1").unwrap();
        app.wait_until("label's badge at 40%", long, |s| {
            (opacity(s, "id:data-col-badge-1") - 0.4).abs() < 0.01
        })
        .unwrap();
        app.press("id:data-col-shown-1").unwrap();
        app.wait_until("label's badge shown again", long, |s| {
            (opacity(s, "id:data-col-badge-1") - 1.0).abs() < 0.01
        })
        .unwrap();
        app.press("id:data-col-fold-1").unwrap();
        // The table's own Columns button closes the list (it starts open).
        app.press("id:data-toggle-columns").unwrap();
        app.wait_for_within("id:data-column-0", long).unwrap();
        // The bar is a pane strip; a column's ⋮ always shows, with the
        // pointer away from its header (Juanjose, 2026-11-26).
        app.wait_for_within("id:data-strip >> id:data-search", long)
            .unwrap();
        app.hover("id:data-strip >> id:data-search").unwrap();
        let shown = app
            .screen()
            .view_style("id:data-column-0")
            .unwrap()
            .unwrap();
        assert_eq!(shown.effective_opacity, 1.0, "{shown:?}");
        // The column picked in the table is raised in the column list
        // (opened again for this, then closed).
        app.press("id:data-toggle-columns").unwrap();
        app.wait_for_within("id:data-col-row-0", long).unwrap();
        app.hover("id:data-grid >> text:number").unwrap();
        app.press("id:data-column-0").unwrap();
        app.choose_menu_item("Select").unwrap();
        app.wait_until("number's row raised", long, |s| {
            background(s, "id:data-col-row-0") == support::surfaces::raised()
        })
        .unwrap();
        app.press("id:data-toggle-columns").unwrap();
        app.wait_for_gone("id:data-col-row-0", long).unwrap();
        app.hover("id:data-grid >> text:number").unwrap();
        app.press("id:data-column-0").unwrap();
        app.choose_menu_item("Pin").unwrap();
        app.press("id:data-column-0").unwrap();
        assert!(app.menu().unwrap().iter().any(|item| item.label == "Unpin"));
        app.choose_menu_item("Sort Descending").unwrap();
        app.wait_for_within("text:999999", long).unwrap();
        app.press("id:data-column-0").unwrap();
        app.choose_menu_item("Add Filter").unwrap();
        app.type_text("id:data-filter-value", "700000").unwrap();
        app.press("id:data-apply-filter").unwrap();
        app.wait_for_within("text:1 of 1,000,000 rows · 2 columns", long)
            .unwrap();
        app.wait_for_within("text:700000", long).unwrap();
        // Cells in the interface font at the label size (14 at this
        // test's Interface size of 15) with digits of one width, not the
        // code font (Menlo here); headers medium (the Text design).
        let cell = app
            .screen()
            .span_style("id:data-grid >> text:700000 >> nth=0")
            .unwrap();
        assert_ne!(
            cell.font_family,
            Some(nsh_core::FontFamily::new("Menlo")),
            "{cell:?}"
        );
        assert_eq!(cell.font_size, px(14.0), "{cell:?}");
        assert_ne!(
            cell.font_variant.0 & nsh_core::FontVariant::TABULAR_NUMS,
            0,
            "{cell:?}"
        );
        let header = app
            .screen()
            .span_style("id:data-grid >> text:number")
            .unwrap();
        assert_eq!(header.font_weight, 500, "{header:?}");
        // Filtered to nothing, the table says so and offers Clear Filters
        // (e70c6bcc: it was named Clear All), which takes the filters and
        // the search away.
        app.type_text("id:data-search", "nothing-like-this")
            .unwrap();
        app.wait_for_within(
            "id:data-nothing-matches >> text:No rows match these filters",
            long,
        )
        .unwrap();
        app.wait_for_within("id:data-clear-all >> text:Clear Filters", long)
            .unwrap();
        app.press("id:data-clear-all").unwrap();
        app.wait_for_within("text:1,000,000 of 1,000,000 rows · 2 columns", long)
            .unwrap();
        app.wait_for_gone("id:data-nothing-matches", long).unwrap();
        app.press("text:Clear all").unwrap();
        app.wait_for_within("text:1,000,000 of 1,000,000 rows · 2 columns", long)
            .unwrap();
        // The tables' tab row is the middle's first row while tables are
        // open, in line with the side columns' icon tabs (Juanjose's design
        // for the window, 2026-11-28).
        {
            let s = app.screen();
            let row = s.layout("id:data-tabs").unwrap().unwrap().bounds;
            let tabs = s.layout("id:left-tabs").unwrap().unwrap().bounds;
            assert_eq!(
                (row.origin.y.0, row.size.height.0),
                (tabs.origin.y.0, tabs.size.height.0),
                "{row:?} {tabs:?}"
            );
        }
        app.wheel("id:data-grid", point(px(0.0), px(880_000.0)))
            .unwrap();
        app.wait_until("a far-off row was fetched", long, |screen| {
            screen
                .texts()
                .iter()
                .filter_map(|value| value.parse::<usize>().ok())
                .any(|row| (20_000..1_000_000).contains(&row))
        })
        .unwrap();
        app.press("id:close-data-1").unwrap();
    } else {
        skips::part("the live data table", skips::python_packages("pandas"));
    }

    // An inline PNG in the Console has Zoom and Copy under it, and the plot
    // window saves the original to the project even when it cannot redraw
    // it (no Plots pane since 2026-12-07, question 847).
    app.type_text(
        "id:console-input",
        &format!("from IPython.display import Image, display; import base64; display(Image(data=base64.b64decode('{png}'), retina=True))"),
    ).unwrap();
    app.press_key("enter").unwrap();
    app.wait_until("the Console plot at display size", long, |s| {
        at_display_size("id:console-transcript >> id:plot", s)
    })
    .unwrap();
    // Copy beside the Console plot's Zoom.
    app.set_clipboard(Some("before".into()));
    app.press("id:console-copy-plot").unwrap();
    app.wait_until("the Console plot copied", long, |s| s.clipboard().is_none())
        .unwrap();
    {
        let s = app.screen();
        assert!(!s.matches("id:console-send-plot").unwrap(), "no Send");
        assert!(!s.matches("id:console-plot-options").unwrap(), "no ⋯");
        assert!(!s.matches("id:tab-plots").unwrap(), "no Plots tab");
    }
    app.press("id:console-zoom-plot").unwrap();
    app.wait_until("the zoom card plot at display size", long, |s| {
        at_display_size("id:plot-zoom-card >> id:plot", s)
    })
    .unwrap();
    app.wait_until("plot capabilities loaded", long, |screen| {
        screen
            .texts()
            .iter()
            .any(|text| text.starts_with("Saved as drawn."))
    })
    .unwrap();
    app.press("id:plot-save-file").unwrap();
    app.wait_until("a PNG saved by the plot card", long, |_| {
        std::fs::read(project.join("plot.png")).is_ok_and(|bytes| bytes.starts_with(b"\x89PNG"))
    })
    .unwrap();
    app.press("id:plot-zoom-close").unwrap();
    // A second plot, white.
    let mut second = resvg::tiny_skia::Pixmap::new(120, 80).unwrap();
    second.fill(resvg::tiny_skia::Color::WHITE);
    let second = base64::engine::general_purpose::STANDARD.encode(second.encode_png().unwrap());
    app.type_text(
        "id:console-input",
        &format!("display(Image(data=base64.b64decode('{second}'), retina=True))"),
    )
    .unwrap();
    app.press_key("enter").unwrap();
    // Previous and Next go through every plot of the plot's session,
    // oldest to newest, with where it is in the title (question 823).
    app.wait_for_within("id:console-zoom-plot >> nth=1", long)
        .unwrap();
    app.press("id:console-zoom-plot >> nth=1").unwrap();
    app.wait_for_within("text:2 of 2", long).unwrap();
    app.press("id:plot-previous").unwrap();
    app.wait_for_within("text:1 of 2", long).unwrap();
    app.press("id:plot-next").unwrap();
    app.wait_for_within("text:2 of 2", long).unwrap();
    app.set_clipboard(Some("before".into()));
    app.press("id:plot-window-copy").unwrap();
    app.wait_until("the plot copied from its window", long, |s| {
        s.clipboard().is_none()
    })
    .unwrap();
    app.press("id:plot-zoom-close").unwrap();
    app.wait_for_gone("id:plot-zoom-card", long).unwrap();

    // A script's plot unfolds a folded Console, so it shows (question 824).
    app.press("id:console-fold").unwrap();
    app.wait_until("the Console folded", long, |s| {
        !s.matches("id:console-runs").unwrap_or(true)
    })
    .unwrap();
    app.press("id:tab-files").unwrap();
    app.wait_for_within("id:file-draw.py", long).unwrap();
    app.press("id:file-draw.py").unwrap();
    app.wait_for_within("id:jump-bar >> id:run-line", long)
        .unwrap();
    app.press("id:jump-bar >> id:run-line").unwrap();
    app.wait_until("the Console unfolded with the script's plot", long, |s| {
        s.matches("id:console-runs").unwrap_or(false)
            && s.matches("id:console-runs >> text:draw.py")
                .unwrap_or(false)
    })
    .unwrap();

    app.press("id:tab-terminal").unwrap();
    app.wait_for_within("id:terminal-grid", long).unwrap();
    // One terminal has no tab; with a second, both are in the bar
    // (Juanjose, 2026-12-14, Q1354, Q1355; `tests/terminal_bar.rs`).
    assert_eq!(app.screen().count("id:terminal-1").unwrap(), 0);
    app.press("id:terminal-new").unwrap();
    app.wait_for_within("id:terminal-2", long).unwrap();
    app.press("id:terminal-1").unwrap();
    app.press("id:terminal-close").unwrap();
    app.wait_for_gone("id:terminal-1", long).unwrap();
    app.wait_for_gone("id:terminal-2", long).unwrap();
    assert!(app.screen().matches("id:terminal-grid").unwrap());

    app.press("id:tab-jobs").unwrap();
    app.press("id:job-new").unwrap();
    app.type_text("id:job-command", "printf 'job done\\n'; sleep 1")
        .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("text:Finished", long).unwrap();
    app.wait_for_within("id:job-log", long).unwrap();
    app.press("id:job-rerun").unwrap();
    app.wait_for_within("text:Running", long).unwrap();
    app.wait_for_within("text:Finished", long).unwrap();

    app.press("id:tab-files").unwrap();
    app.press("id:file-run.sh").unwrap();
    // Run as job waits under the editor bar's ⋯ (the drawings have no place
    // for it in the bar).
    app.wait_for_within("id:jump-more", long).unwrap();
    app.press("id:jump-more").unwrap();
    app.choose_menu_item("Run as job").unwrap();
    app.wait_until("the saved script ran as a job", long, |_| {
        std::fs::read_to_string(project.join("job-result.txt"))
            .is_ok_and(|text| text.trim() == "from a saved script")
    })
    .unwrap();

    // Closing the project with its kernels running asks once (window.md):
    // Cancel keeps it open; Close closes it, the kernels left running.
    let close_asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let (seen, answer) = (
        close_asked.clone(),
        std::sync::Arc::new(std::sync::Mutex::new("Cancel".to_string())),
    );
    let pressed = answer.clone();
    app.on_dialog(move |d| {
        seen.lock()
            .unwrap()
            .push(d.title.clone().unwrap_or_default());
        nsh_testing::DialogAnswer::Press(pressed.lock().unwrap().clone())
    });
    app.press("id:close-project-project").unwrap();
    app.wait_until("the close question", long, |_| {
        !close_asked.lock().unwrap().is_empty()
    })
    .unwrap();
    assert_eq!(close_asked.lock().unwrap()[0], "Close project?");
    app.wait_for_within("id:close-project-project", long)
        .unwrap();
    *answer.lock().unwrap() = "Close".to_string();
    app.press("id:close-project-project").unwrap();
    app.wait_for_gone("id:close-project-project", long).unwrap();
    assert_eq!(close_asked.lock().unwrap().len(), 2);

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}

/// The background colour of the view `selector` names, `0xRRGGBBAA`.
fn background(screen: &nsh_testing::Screen, selector: &str) -> Option<u32> {
    screen
        .view_style(selector)
        .ok()
        .flatten()
        .and_then(|s| s.background_color)
}

/// The opacity of the view `selector` names (0 when it isn't there).
fn opacity(screen: &nsh_testing::Screen, selector: &str) -> f32 {
    screen
        .view_style(selector)
        .ok()
        .flatten()
        .map_or(0.0, |s| s.opacity)
}
