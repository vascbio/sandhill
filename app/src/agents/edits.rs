//! The existing daemon tools use this window for edits to its open document.

use nsh_base::text_view::{Inline, Table};
use nsh_core::{
    element::desktop::{MenuItem, popup_menu, popup_menu_at},
    prelude::*,
};
use sandhill_daemon::line_ends::{kept, shown};
use sandhill_proto::{AppRequest, Call, Focus, RunStarted, Variables};
use serde_json::{Value, json};

use super::composer;
use crate::{
    daemon::Daemon,
    layout::ConsoleTab,
    notebook::{CellKind, Format},
    welcome::widgets::{self, Kind, Size},
    workbench::Workbench,
};

pub fn watch_focus(wb: &Workbench) {
    let wb = wb.clone();
    // `Some` in a project with a Guide; inside it, the step its Guide
    // shows in a guided analysis. On its own, so the Guide's progress
    // doesn't report the place again.
    let guide = {
        let wb = wb.clone();
        computed(move || {
            wb.quick.with(|quick| {
                quick.as_ref().map(|q| {
                    q.analysis
                        .as_ref()
                        .and_then(|analysis| crate::quick::guided::open_step(analysis, q.step_open))
                })
            })
        })
    };
    let notebook = wb.notebook;
    let page = computed(move || {
        notebook.with(|nb| {
            nb.as_ref()
                .is_some_and(crate::notebook::Notebook::quarto_source)
        })
    });
    effect(move || {
        let project = wb.project.get();
        let rel = wb.open_file.get();
        let cell = wb.focused_cell.get();
        // Tabs closed behind it.
        wb.tabs.with(|_| ());
        // The window says that it holds the project's Explore or guided
        // session, and which step its Guide shows: the daemon passes the
        // agent's Explore tools only to such a window (it said neither
        // from the move to nsh on 2026-11-26 until 2026-12-13, so those
        // tools never arrived: Q1330), and `guide_state` gives the open
        // step (`docs/design/ai-guide-plan.md`).
        let guide = guide.get();
        if let Some(project) = project.filter(|p| p.trusted) {
            let mut focus = focus_now(&wb, rel, cell);
            focus.page = page.get();
            focus.behind = wb.quarto_behind();
            if let Some(step) = guide {
                focus.explore = true;
                focus.guide_step = step;
            }
            if wb.agents.focus_report.get_untracked().as_ref() != Some(&focus) {
                wb.agents.focus_report.set(Some(focus.clone()));
                if let Some(daemon) = wb.daemon() {
                    let _done = daemon.call_in_order::<Value>(Call::SetFocus {
                        project: project.path,
                        focus,
                    });
                }
            }
        }
    });
}

fn focus_now(wb: &Workbench, rel: Option<String>, cell: Option<String>) -> Focus {
    let file = rel.and_then(|path| {
        if path.starts_with('/') {
            Some(path)
        } else {
            wb.join(&path)
        }
    });
    let previous = wb
        .agents
        .focus_report
        .get_untracked()
        .filter(|focus| focus.file == file);
    // The daemon asks the window for a page's chunk at the caret.
    let cell = match wb.page_path() {
        Some(_) => None,
        None => cell.or_else(|| previous.as_ref().and_then(|f| f.cell.clone())),
    };
    let editor = wb.find.focused_editor();
    let line = editor
        .as_ref()
        .and_then(|a| a.selections().first().map(|s| s.head.line + 1));
    let selection = editor.map(|a| a.selected_text()).filter(|s| !s.is_empty());
    Focus {
        open: file.iter().cloned().collect(),
        file,
        cell,
        line,
        selection,
        ..Focus::default()
    }
}

pub(crate) fn on_request(wb: &Workbench, request: AppRequest) {
    // Another window added to the project notes, or dismissed a card.
    if request.method == sandhill_proto::NOTES_CHANGED {
        if wb.project_path().as_deref() == Some(&request.project) {
            super::notes::load(wb);
        }
        return;
    }
    // The step that the daemon carries began, is stopping or has ended.
    if request.method == sandhill_proto::STEP_RUN {
        if wb.project_path().as_deref() == Some(&request.project)
            && let Ok(run) = serde_json::from_value(request.params)
        {
            wb.guided_follow(run);
        }
        return;
    }
    // An agent's card waits for the analyst, or doesn't any more.
    if request.method == sandhill_proto::GUIDE_ASKED {
        if wb.project_path().as_deref() == Some(&request.project)
            && let Ok(card) = serde_json::from_value(request.params)
        {
            crate::quick::guided::ai_work::on_asked(wb, card);
        }
        return;
    }
    // The steps of an agent's approved card went on.
    if request.method == sandhill_proto::GUIDE_APPROVED {
        if wb.project_path().as_deref() == Some(&request.project)
            && let Ok(card) = serde_json::from_value(request.params)
        {
            crate::quick::guided::ai_work::on_approved(wb, card);
        }
        return;
    }
    // One of them couldn't begin with the project closed.
    if request.method == sandhill_proto::GUIDE_NOT_BEGUN {
        if wb.project_path().as_deref() == Some(&request.project)
            && let Ok(step) = serde_json::from_value(request.params)
        {
            crate::quick::guided::ai_work::on_not_begun(wb, step);
        }
        return;
    }
    // The daemon kept or decided a suggestion to a step: the Guide reads
    // them again (`docs/design/ai-guide-plan.md`).
    if request.method == sandhill_proto::GUIDE_SUGGESTED {
        if wb.project_path().as_deref() == Some(&request.project) {
            wb.guide_suggestions_load();
        }
        return;
    }
    if wb.project_path().as_deref() == Some(&request.project)
        && let Some(tool) = sandhill_proto::QuickAgentTool::from_method(&request.method)
    {
        return super::quick::on_quick_request(wb, tool, request);
    }
    if wb.project_path().as_deref() != Some(&request.project)
        || !matches!(
            request.method.as_str(),
            "add_cell" | "edit_cell" | "delete_cell" | "read_chunks"
        )
    {
        return;
    }
    let Some(daemon) = wb.daemon() else { return };
    let file = request.params["file"].as_str().unwrap_or_default();
    if request.method == "read_chunks" || wb.shows_page(file) {
        return on_page_request(wb, &daemon, &request, file);
    }
    let held = held(wb, &request);
    let result = make_edit(wb, &request.method, &request.params);
    let id = request.id;
    match result {
        Ok((cell_id, language)) => {
            let wb = wb.clone();
            let run = request.params["run"] == true;
            let code = request.params["code"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            let file = request.params["file"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            wb.clone().autosave_then(move |saved| {
                let (result, error) = if saved {
                    let mut told = json!({"cell_id": cell_id, "language": language});
                    if let Some(held) = held {
                        told["held"] = json!(held);
                    }
                    (Some(told), None)
                } else {
                    (None, Some("Sandhill could not save the edit".into()))
                };
                daemon.fire(Call::Answer { id, result, error });
                if saved {
                    crate::cells::follow_agent(&wb, &cell_id);
                }
                if saved
                    && run
                    && wb
                        .notebook
                        .with_untracked(|nb| nb.as_ref().is_some_and(|nb| nb.path == file))
                {
                    if wb.notebook.with_untracked(|nb| {
                        nb.as_ref().is_some_and(|nb| nb.format == Format::Script)
                    }) {
                        wb.run_script_code(code);
                    } else {
                        wb.agents.cell_ai.agent_runs(&cell_id);
                        wb.run_cell(cell_id);
                    }
                }
            });
        }
        Err(err) => daemon.fire(Call::Answer {
            id,
            result: None,
            error: Some(format!("{err:#}")),
        }),
    }
}

/// What the notebook's cell that an agent deletes holds, unsaved typing
/// too: the answer says it, and the conversation counts its lines.
fn held(wb: &Workbench, request: &AppRequest) -> Option<String> {
    if request.method != "delete_cell" {
        return None;
    }
    let id = request.params["cell_id"].as_str()?;
    let held = wb.notebook.with_untracked(|nb| {
        let nb = nb.as_ref().filter(|nb| nb.format == Format::Ipynb)?;
        let cell = nb.cells.iter().find(|cell| cell.id == id)?;
        Some(cell.source.clone())
    })?;
    Some(wb.source_text(id).unwrap_or(held))
}

/// The same for a Quarto page: its chunks as they are now, or an edit of
/// its text, which stays unsaved for the user to look first (Q622).
fn on_page_request(wb: &Workbench, daemon: &Daemon, request: &AppRequest, file: &str) {
    use crate::quarto_page::{self, agent};
    let id = request.id;
    let answer = |result: anyhow::Result<Value>| {
        let (result, error) = match result {
            Ok(result) => (Some(result), None),
            Err(err) => (None, Some(format!("{err:#}"))),
        };
        daemon.fire(Call::Answer { id, result, error });
    };
    if request.method == "read_chunks" {
        let now = match wb.shows_page(file) {
            true => agent::read(wb),
            false => wb.chunks_behind(file),
        };
        return answer(now.and_then(|now| Ok(serde_json::to_value(now)?)));
    }
    let edit = || {
        anyhow::ensure!(wb.trusted(), "Trust this folder before editing it");
        agent::check_disk(wb, &request.params)?;
        agent::edit(wb, &request.method, &request.params)
    };
    let edited = match edit() {
        Ok(edited) => edited,
        Err(err) => return answer(Err(err)),
    };
    let mut told = json!({
        "cell_id": edited.cell_id,
        "language": edited.language,
        "unsaved": wb.dirty.get_untracked(),
    });
    if let Some(after) = edited.after {
        told["after"] = json!(after);
    }
    answer(Ok(told));
    let Some(key) = edited.key else { return };
    agent::follow(wb, key);
    if request.params["run"] == true {
        quarto_page::run_keys(wb, &[key]);
    }
}

pub(crate) fn selection_menu(
    wb: &Workbench,
    api: ComponentRef<nsh_base::Editor>,
    at: Point<Points>,
) {
    let Some(api) = api.api::<nsh_base::EditorApi>() else {
        return;
    };
    let Some(path) = wb
        .open_file
        .get_untracked()
        .filter(|rel| !rel.starts_with('/'))
    else {
        return;
    };
    let text = api.selected_text();
    if text.trim().is_empty() {
        return;
    }
    let Some(selection) = api.selections().first().copied() else {
        return;
    };
    let first = selection.anchor.line.min(selection.head.line) + 1;
    let last = selection.anchor.line.max(selection.head.line) + 1 - u32::from(text.ends_with('\n'));
    let lines = if first == last {
        first.to_string()
    } else {
        format!("{first}–{last}")
    };
    let file = crate::welcome::base_name(&path);
    let mut chip =
        json!({"kind":"selection", "path":path, "name":format!("{file}:{lines}"), "text":text});
    if wb.page_path().is_some() {
        // The chunk it is in, all of it.
        wb.page.reread(wb);
        let chunk = wb.page.chunks.with_untracked(|chunks| {
            let holds =
                |chunk: &&crate::quarto_page::Chunk| chunk.open < first && last <= chunk.close + 1;
            chunks.iter().find(holds).map(|chunk| chunk.id.clone())
        });
        if let Some(id) = chunk
            && let Some(item) = cell_mention(wb, &id)
        {
            let name = item["name"].as_str().unwrap_or(file);
            chip["name"] = json!(format!("{name}:{lines}"));
            chip["cell"] = json!(id);
        }
    } else if let Some(focus) = wb.agents.focus_report.get_untracked()
        && let Some(id) = focus.cell
        && let Some(file_path) = focus.file
        && let Some(cells) = super::mentions::open_cells(wb, &file_path)
        && let Some(cell) = cells.iter().find(|cell| cell.id == id)
    {
        chip["name"] = json!(format!("{file} › {}:{lines}", cell.name));
        chip["cell"] = json!(id);
    }
    let wb = wb.clone();
    drop(popup_menu_at(
        vec![
            MenuItem::new("Copy").on_select(move || {
                drop(set_clipboard_text(text.clone()));
            }),
            MenuItem::new("Ask AI About Selection").on_select(move || {
                if wb.trusted() {
                    wb.layout.open(crate::layout::RightTab::Ai);
                    wb.agents.add_ref(chip.clone());
                }
            }),
        ],
        at,
    ));
}

pub(crate) fn make_edit(
    wb: &Workbench,
    method: &str,
    params: &Value,
) -> anyhow::Result<(String, String)> {
    use anyhow::{Context as _, ensure};
    ensure!(wb.trusted(), "Trust this folder before editing it");
    ensure!(
        !wb.saving.get_untracked(),
        "Wait for the open file to finish saving"
    );
    // While the linked file's card waits, the edit it asks about is the
    // one Save Original writes: a change made now would be undone by it.
    ensure!(
        !wb.linked.asking(),
        "Wait for the person to answer whether to save the linked file"
    );
    let file = params["file"].as_str().context("No file was given")?;
    let mut nb = wb
        .notebook
        .get_untracked()
        .filter(|nb| nb.path == file)
        .context("This file is no longer open")?;
    if nb.quarto_source() {
        let edited = crate::quarto_page::agent::edit(wb, method, params)?;
        return Ok((edited.cell_id, edited.language));
    }
    let mut code = params["code"].as_str().unwrap_or_default().to_owned();
    // Who made the edit, as its tools name it, for "Changed by Claude".
    let by = params["by"].as_str().unwrap_or("the agent");
    let ai = wb.agents.cell_ai;
    let by_id = |nb: &crate::notebook::Notebook, id: &str| nb.cells.iter().position(|c| c.id == id);
    let language = |nb: &crate::notebook::Notebook, i: usize| {
        nb.cell_language(i)
            .or(nb.language.as_deref())
            .unwrap_or("python")
            .to_owned()
    };
    if matches!(nb.format, Format::Script) {
        ensure!(
            method == "add_cell" && nb.language.is_some(),
            "This document has no editable code cells"
        );
        let cell = nb.cells.first().context("This script has no editor")?;
        let before = wb
            .source_text(&cell.id)
            .unwrap_or_else(|| cell.source.clone());
        let mut text = shown(&before).into_owned();
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(code.trim_end());
        text.push('\n');
        // With the script's own line ends.
        wb.edited(&cell.id, &kept(&before, &text, None));
        if let Some((api, _)) = wb.find.editor(0) {
            api.set_value(text);
        }
        return Ok((cell.id.clone(), language(&nb, 0)));
    }
    let (id, lang) = match method {
        "add_cell" => {
            ensure!(
                nb.can_add_cells(),
                "This document has no editable code cells"
            );
            // The daemon names the cell the user is in, without its code.
            if nb.format == Format::Quarto && params["after_code"].is_string() {
                same_chunk(wb, &nb, "after", "after_code", params)?;
            }
            let at = match params["after"].as_str() {
                Some(id) => by_id(&nb, id).with_context(|| format!("{file} has no cell {id}"))? + 1,
                None => nb.cells.len(),
            };
            let lang = sandhill_daemon::cells::normalize_language(
                params["language"]
                    .as_str()
                    .unwrap_or(&language(&nb, at.saturating_sub(1))),
            );
            let index = if nb.format == Format::Quarto {
                let sources = nb
                    .cells
                    .iter()
                    .map(|cell| {
                        wb.source_text(&cell.id)
                            .unwrap_or_else(|| cell.source.clone())
                    })
                    .collect::<Vec<_>>();
                nb.insert_quarto_cell(at, CellKind::Code, Some(&lang), &sources)?
                    .0
            } else {
                nb.insert_cell(at, CellKind::Code);
                at
            };
            nb.cells[index].source.clone_from(&code);
            ai.added(file, index);
            (nb.cells[index].id.clone(), lang)
        }
        "edit_cell" => {
            let id = params["cell_id"].as_str().context("No cell was given")?;
            let at = by_id(&nb, id).context("This document has no cell with that name")?;
            ensure!(nb.cells[at].kind == CellKind::Code, "This is a text cell");
            let lang = language(&nb, at);
            // The text before the agent's first change, for its diff.
            let before = wb
                .source_text(id)
                .unwrap_or_else(|| nb.cells[at].source.clone());
            // With the cell's own line ends.
            code = kept(&before, &code, nb.text_read(id));
            let texts = match nb.format {
                // With its last line break, as on the document's page.
                Format::Quarto => {
                    same_chunk(wb, &nb, "cell_id", "old_code", params)?;
                    [&before, &code].map(|code| format!("{}\n", code.trim_end_matches('\n')))
                }
                _ => [before, code.clone()],
            };
            let [before, after] = texts;
            ai.edited(file, id, by, before, after);
            nb.cells[at].source.clone_from(&code);
            (id.into(), lang)
        }
        "delete_cell" => {
            ensure!(
                nb.can_delete_cells(),
                "This document does not support deleting cells"
            );
            let id = params["cell_id"].as_str().context("No cell was given")?;
            let at = by_id(&nb, id).context("This document has no cell with that name")?;
            let lang = language(&nb, at);
            // Shown where it was, with Undo.
            let gone = nb.cells[at].clone();
            let gone_source = wb.source_text(id).unwrap_or_else(|| gone.source.clone());
            if nb.format == Format::Quarto {
                same_chunk(wb, &nb, "cell_id", "old_code", params)?;
            }
            if nb.format == Format::Quarto {
                let sources = nb
                    .cells
                    .iter()
                    .map(|cell| {
                        wb.source_text(&cell.id)
                            .unwrap_or_else(|| cell.source.clone())
                    })
                    .collect::<Vec<_>>();
                nb.remove_quarto_cell(at, &sources)?;
            } else {
                nb.remove_cell(at);
            }
            ai.deleted(file, at, gone, gone_source, lang.clone(), by);
            (id.into(), lang)
        }
        _ => anyhow::bail!("Unknown editor action"),
    };
    // Preserve unsaved edits in all sibling cells when remounting editors.
    for cell in nb.cells.iter_mut().filter(|cell| cell.id != id) {
        if let Some(text) = wb.source_text(&cell.id) {
            cell.source = text;
        }
    }
    if method != "delete_cell" {
        wb.edited(&id, &code);
    }
    wb.cells_changed(nb);
    Ok((id, lang))
}

/// Refuses an agent's change of a Quarto document shown as cells when the
/// chunk it names is not the one it read any more, as its page does.
fn same_chunk(
    wb: &Workbench,
    nb: &crate::notebook::Notebook,
    cell: &str,
    code: &str,
    params: &Value,
) -> anyhow::Result<()> {
    use sandhill_daemon::{cells::chunks, line_ends, qmd};
    let (Some(id), false) = (params[cell].as_str(), params["by"].is_null()) else {
        return Ok(());
    };
    let named = chunks::Named {
        id,
        code: params[code].as_str(),
        line: params["line"].as_u64().map(|line| line as usize),
        asks: if code == "old_code" {
            "old_code"
        } else {
            "after_code"
        },
    };
    let text = |cell: &crate::notebook::Cell| {
        let now = wb.source_text(&cell.id);
        now.unwrap_or_else(|| cell.source.clone())
    };
    let sources: Vec<String> = nb.cells.iter().map(text).collect();
    let text = nb.render(&sources)?;
    let found = qmd::parse_chunks(&line_ends::shown(&text));
    let name = crate::welcome::base_name(&nb.path);
    chunks::find(&found, &named, name)?;
    Ok(())
}

pub(super) fn code_menu(wb: &Workbench, code: String, language: Option<&str>) {
    let language = language.map(str::to_owned);
    drop(popup_menu(
        CODE_ACTIONS
            .iter()
            .map(|&label| {
                // Greyed out when it can't be done now, as today's app.
                let unusable = match label {
                    "Add Cell Below" => wb.notebook.with_untracked(Option::is_none),
                    "Run in Console" => wb.bottom.console.kernel().is_none(),
                    "New File" => wb.project_path().is_none(),
                    _ => false,
                };
                let (wb, code, language) = (wb.clone(), code.clone(), language.clone());
                MenuItem::new(label)
                    .disabled(unusable)
                    .on_select(move || code_action(&wb, label, &code, language.as_deref()))
            })
            .collect(),
    ));
}

/// A reply's code block's ⋯ menu (docs/decisions/agents.md, Juanjose, 2026-11-16).
pub(super) const CODE_ACTIONS: [&str; 4] = [
    "Insert at Cursor",
    "Add Cell Below",
    "Run in Console",
    "New File",
];

/// What one of [`CODE_ACTIONS`] does with `code`.
pub(super) fn code_action(wb: &Workbench, action: &str, code: &str, language: Option<&str>) {
    let language = language.map(sandhill_daemon::cells::normalize_language);
    match action {
        "Insert at Cursor" => {
            let at = wb
                .focused_cell
                .get_untracked()
                .and_then(|id| {
                    wb.notebook
                        .with_untracked(|nb| nb.as_ref()?.cells.iter().position(|c| c.id == id))
                })
                .unwrap_or(0);
            if let Some((api, _)) = wb.find.editor(at) {
                api.insert(code.to_owned());
            } else {
                wb.notice
                    .problem("Open a code document to insert this code.");
            }
        }
        "Add Cell Below" => {
            let Some(file) = wb
                .notebook
                .with_untracked(|nb| nb.as_ref().map(|n| n.path.clone()))
            else {
                return;
            };
            if let Err(err) = make_edit(
                wb,
                "add_cell",
                &json!({"file":file,"after":wb.focused_cell.get_untracked(),"code":code,"language":language}),
            ) {
                wb.notice.problem(format!("{err:#}"));
            }
        }
        "Run in Console" => {
            wb.bottom.choose(wb, ConsoleTab::Console);
            wb.bottom.console.submit(wb, code.to_owned());
        }
        "New File" => new_file(wb, code, language.as_deref()),
        _ => {}
    }
}

fn new_file(wb: &Workbench, code: &str, lang: Option<&str>) {
    if !wb.trusted() {
        return;
    }
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let ext = extension_for(lang);
    let code = code.to_owned();
    let wb = wb.clone();
    wb.clone().task(async move {
        for i in 0..1000 {
            let rel = if i == 0 {
                format!("untitled.{ext}")
            } else {
                format!("untitled-{i}.{ext}")
            };
            let path = format!("{}/{rel}", project.trim_end_matches('/'));
            let result = daemon
                .call_in_project::<Value>(
                    Some(project.clone()),
                    Call::WriteFile {
                        path,
                        text: code.clone(),
                        expected_mtime_ms: None,
                        base64: false,
                        create: true,
                    },
                )
                .await;
            match result {
                Ok(_) => {
                    if wb.project_path().as_deref() == Some(&project) {
                        wb.read_folder(String::new());
                        wb.open_file(rel);
                    }
                    return;
                }
                Err(err) if format!("{err:#}").contains("already exists") => {}
                Err(err) => {
                    wb.notice
                        .problem(format!("Could not create a file: {err:#}"));
                    return;
                }
            }
        }
    });
}

pub(super) fn table_actions(wb: &Workbench, table: &Table) -> View {
    let row = |cells: &[nsh_base::text_view::TableCell]| {
        cells
            .iter()
            .map(|cell| {
                cell.content
                    .iter()
                    .map(Inline::plain_text)
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
    };
    let mut cells = vec![row(&table.head)];
    cells.extend(table.rows.iter().map(|r| row(r)));
    let csv = cells
        .iter()
        .map(|r| {
            r.iter()
                .map(|cell| format!("\"{}\"", cell.replace('"', "\"\"")))
                .collect::<Vec<_>>()
                .join(",")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let tsv = cells
        .iter()
        .map(|row| row.join("\t"))
        .collect::<Vec<_>>()
        .join("\n");
    let save = csv.clone();
    let save_wb = wb.clone();
    let explore = wb.clone();
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(crate::look::GAP_4))
        .child(
            widgets::button("Copy", None, Kind::Plain, Size::Row).on_press(move || {
                drop(set_clipboard_text(tsv.clone()));
            }),
        )
        .child(
            widgets::button("Save as CSV…", None, Kind::Plain, Size::Row).on_press(move || {
                if save_wb.host != sandhill_link::LOCAL {
                    let csv = save.clone();
                    crate::welcome::folder_dialog::save_csv(
                        &save_wb,
                        save_wb.project_chooser,
                        "ai-table.csv".into(),
                        move |path, expected_mtime_ms| Call::WriteFile {
                            path,
                            text: csv.clone(),
                            expected_mtime_ms,
                            base64: false,
                            create: expected_mtime_ms.is_none(),
                        },
                    );
                    return;
                }
                let result = file_dialog().file_name("ai-table.csv").save_file();
                let csv = save.clone();
                // The save dialog can stay open while the reply grows.
                crate::tasks::lasting(async move {
                    if let Ok(Some(path)) = result.await
                        && let Err(err) = std::fs::write(path, csv)
                    {
                        tracing::warn!("{err}");
                    }
                });
            }),
        )
        .child(
            widgets::button("Open in Data Explorer", None, Kind::Plain, Size::Row)
                .on_press(move || explore_table(&explore, &csv)),
        )
}

/// The code that makes `name` from `csv` in one assignment, leaving no other
/// names in the user's session, with base R's reader (no extra package) or
/// pandas, as today's app (`app/src/agents/table_actions.rs`).
fn table_code(name: &str, csv: &str, python: bool) -> String {
    // A JSON string is also a valid R and Python string.
    let text = serde_json::to_string(csv).unwrap_or_default();
    if python {
        format!("{name} = __import__(\"pandas\").read_csv(__import__(\"io\").StringIO({text}))")
    } else {
        format!(
            "{name} <- utils::read.csv(text = {text}, check.names = FALSE, stringsAsFactors = FALSE)"
        )
    }
}

/// Puts a reply's table into the Console's session as the first free
/// `ai_table_N`, in a run shown as "run by Sandhill", and opens it in the
/// Data Explorer (docs/decisions/agents.md, Juanjose, 2026-11-16).
/// A new file's extension for a code block's language, as today's app
/// (`app/src/agents/code_actions.rs`).
fn extension_for(language: Option<&str>) -> &'static str {
    match language.map(str::to_lowercase).as_deref() {
        Some("r") => "R",
        Some("python" | "py" | "python3") => "py",
        Some("bash" | "sh" | "shell" | "zsh" | "console") => "sh",
        Some("sql") => "sql",
        Some("markdown" | "md") => "md",
        Some("quarto" | "qmd") => "qmd",
        Some("yaml" | "yml") => "yaml",
        Some("json") => "json",
        Some("nextflow" | "nf") => "nf",
        Some("julia" | "jl") => "jl",
        _ => "txt",
    }
}

pub(super) fn explore_table(wb: &Workbench, csv: &str) {
    let (Some(daemon), Some((session, language))) = (wb.daemon(), wb.bottom.console.kernel())
    else {
        wb.notice
            .problem("Choose an R or Python kernel in the Console first.");
        return;
    };
    let python = language.eq_ignore_ascii_case("python");
    let csv = csv.to_owned();
    let wb = wb.clone();
    wb.clone().task(async move {
        let names = |vars: Result<Variables, _>| -> Vec<String> {
            vars.map(|v| v.variables.into_iter().map(|v| v.name).collect())
                .unwrap_or_default()
        };
        let taken = names(
            daemon
                .call::<Variables>(Call::ListVariables {
                    session: session.clone(),
                    path: Vec::new(),
                })
                .await,
        );
        let name = (1..)
            .map(|n| format!("ai_table_{n}"))
            .find(|n| !taken.contains(n))
            .unwrap_or_default();
        let run = daemon
            .call::<RunStarted>(Call::Execute {
                session: session.clone(),
                code: table_code(&name, &csv, python),
                cell: None,
                quiet: false,
                by: Some("Sandhill".into()),
                quarto_text: None,
                chunk_lines: None,
            })
            .await;
        let run = match run {
            Ok(run) => run,
            Err(err) => {
                let why = crate::quick::plain_error(&err);
                wb.notice
                    .problem(format!("Could not open the table: {why}"));
                return;
            }
        };
        tracing::debug!(run = %run.run, "collecting the imported table");
        for _ in 0..100 {
            let vars = daemon
                .call::<Variables>(Call::ListVariables {
                    session: session.clone(),
                    path: Vec::new(),
                })
                .await;
            if names(vars).contains(&name) {
                wb.layout.pick(crate::layout::LeftTab::Variables);
                wb.side.data.open(&wb, session, vec![name]);
                return;
            }
            timer(std::time::Duration::from_millis(100)).await;
        }
        wb.notice
            .problem(format!("Could not make {name}: the Console shows why."));
    });
}

/// Cell `id` of the document in front as a # chip ("file › cell 3"), which
/// brings its latest output to the agent.
pub(super) fn cell_mention(wb: &Workbench, id: &str) -> Option<Value> {
    let rel = wb
        .open_file
        .get_untracked()
        .filter(|r| !r.starts_with('/'))?;
    let file = wb.join(&rel)?;
    let cells = super::mentions::open_cells(wb, &file)?;
    composer::cell_mentions(&rel, crate::welcome::base_name(&rel), &cells)
        .into_iter()
        .find(|item| item.item["cell"] == id)
        .map(|item| item.item)
}

pub fn ask_cell(wb: &Workbench, id: &str) {
    if let Some(item) = cell_mention(wb, id) {
        wb.layout.open(crate::layout::RightTab::Ai);
        wb.agents.add_ref(item);
    }
}

#[cfg(test)]
mod tests {
    use super::{extension_for, table_code};

    #[test]
    fn new_files_take_their_languages_extension() {
        assert_eq!(extension_for(Some("r")), "R");
        assert_eq!(extension_for(Some("bash")), "sh");
        assert_eq!(extension_for(Some("YAML")), "yaml");
        assert_eq!(extension_for(None), "txt");
    }

    #[test]
    fn tables_go_in_with_one_assignment_and_no_extra_package() {
        let csv = "gene,note\nTP53,\"up, \"\"strongly\"\"\"\n";
        let r = table_code("ai_table_1", csv, false);
        assert!(r.starts_with("ai_table_1 <- utils::read.csv(text = \"gene,note\\nTP53,"));
        assert!(!r.contains("base64"));
        let python = table_code("ai_table_1", csv, true);
        assert!(python.starts_with("ai_table_1 = __import__(\"pandas\").read_csv("));
        assert!(!python.contains('\n') && !python.contains(" import "));
    }
}
