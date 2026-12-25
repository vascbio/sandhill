use std::{path::Path, time::Duration};

use base64::Engine;
use sandhill_proto::{
    BLOB_KEY, Blob, Call, FileText, SessionInfo, SessionPlots, SessionStatus, Variables,
};
use serde_json::{Value, json};

use super::{
    Agents, Menu,
    composer::{self, ATTACHMENTS, DocCell, Mention},
};
use crate::{
    daemon::Daemon,
    notebook::{CellKind, Format},
    workbench::Workbench,
};

const ASK_LIMIT: Duration = Duration::from_secs(4);
const PLOT_MIMES: [&str; 4] = ["image/png", "image/svg+xml", "image/jpeg", "image/gif"];

impl Agents {
    /// Chunks of the open Quarto page at `path` have other ids (`renames`):
    /// the messages being written name them so.
    pub(crate) fn chips_moved(
        &self,
        wb: &Workbench,
        path: &str,
        renames: &std::collections::HashMap<&str, &str>,
    ) {
        self.chips_now(wb, path, |id| renames.get(id).map(|new| (*new).to_owned()));
    }

    /// The chips of chunks of the page open, as they are now.
    pub(super) fn chips_follow(&self, wb: &Workbench) {
        if let Some(path) = wb.page_path() {
            wb.page.reread(wb);
            self.chips_now(wb, &path, |_| None);
        }
    }

    fn chips_now(&self, wb: &Workbench, path: &str, moved: impl Fn(&str) -> Option<String>) {
        let rel = wb.open_file.get_untracked();
        let Some(rel) = rel.filter(|rel| wb.join(rel).as_deref() == Some(path)) else {
            return;
        };
        let here = |r: &Value| composer::ref_kind(r) == "chunk" && r["path"] == rel.as_str();
        let any = |draft: &super::Draft| draft.refs.iter().any(here);
        if !self.drafts.with_untracked(|all| all.values().any(any)) {
            return;
        }
        let cells = open_cells(wb, path).unwrap_or_default();
        self.drafts.update(|all| {
            for draft in all.values_mut().filter(|draft| any(draft)) {
                composer::chunks_now(&mut draft.refs, &rel, &moved, &cells);
            }
        });
    }

    pub(super) fn mention(&self, wb: &Workbench, sign: char, query: String, typed: bool) {
        if let Some(Menu::Mention {
            sign: open,
            query: old,
            typed: was_typed,
            ..
        }) = self.menu.get_untracked()
            && open == sign
            && was_typed == typed
        {
            if old != query {
                self.menu.set(Some(Menu::Mention {
                    sign,
                    query,
                    typed,
                    active: 0,
                }));
            }
            return;
        }
        let Some(daemon) = wb.daemon() else { return };
        let Some(project) = wb.project_path() else {
            return;
        };
        let refs = self.draft().refs;
        let selected = self.selected.get_untracked();
        let kind = self.provider();
        let convo = self.current();
        let recent = self.mention_request.get_untracked() + 1;
        self.mention_request.set(recent);
        self.mentions.set(None);
        self.menu.set(Some(Menu::Mention {
            sign,
            query,
            typed,
            active: 0,
        }));
        let this = self.clone();
        let workbench = wb.clone();
        wb.task(async move {
            let items = match sign {
                '@' => project_mentions(&daemon, &project).await,
                '#' => notebook_mentions(&workbench, &daemon, &project, &refs).await,
                '/' if !super::turned_off(&kind) => {
                    let mut listed = daemon
                        .call::<Vec<Value>>(Call::AgentCommands { kind, cwd: project })
                        .await
                        .unwrap_or_default();
                    let compact = convo.is_some_and(|c| c.info.running);
                    composer::sandhill_commands(&mut listed, compact);
                    listed.into_iter().map(|item| Mention { detail: item["description"].as_str().map(str::to_owned), item, label: None, source: None, number: None }).collect()
                }
                _ => Vec::new(),
            };
            if this.mention_request.get_untracked() == recent
                && this.selected.get_untracked() == selected
                && matches!(this.menu.get_untracked(), Some(Menu::Mention { sign: current, .. }) if current == sign) {
                this.mentions.set(Some(items));
            }
        });
    }

    pub(super) fn mention_groups(
        items: &[Mention],
        sign: char,
        query: &str,
    ) -> Vec<(String, Vec<Mention>)> {
        let groups = match sign {
            '#' => composer::filter_cells(items, query),
            '/' => composer::filter_commands(items, query),
            _ => composer::filter_mentions(items, query),
        };
        groups
            .into_iter()
            .map(|(group, items)| (group, items.into_iter().cloned().collect()))
            .collect()
    }

    pub(super) fn add_ref(&self, item: Value) {
        self.problem.set(None);
        self.update_draft(|draft| add_ref(&mut draft.refs, item));
    }

    pub(super) fn pick_mention(&self, wb: &Workbench, item: Mention, sign: char) {
        if composer::ref_kind(&item.item) == "compact" {
            self.compact(wb);
        } else if composer::ref_kind(&item.item) == "model" {
            // "/model" opens the model popup, the keyboard on the chosen
            // model; it is no chip.
            self.open_models(wb, true);
        } else if let Some(source) = item.source {
            let name = composer::ref_name(&item.item).to_owned();
            let mime = source["mime"].as_str().unwrap_or_default();
            let ext = match mime {
                "image/svg+xml" => "svg",
                "image/jpeg" => "jpg",
                "image/gif" => "gif",
                _ => "png",
            };
            let run: String = source["run"]
                .as_str()
                .unwrap_or("plot")
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .take(16)
                .collect();
            self.attachment(
                wb,
                format!("plot-{run}.{ext}"),
                name,
                "plot",
                move |daemon| async move {
                    let value = &source["value"];
                    let data = match value.as_str() {
                        Some(data) => data.to_owned(),
                        None => {
                            let hash = value[BLOB_KEY]
                                .as_str()
                                .ok_or_else(|| anyhow::anyhow!("The plot has no image"))?
                                .to_owned();
                            daemon
                                .call::<Blob>(Call::GetBlob { hash, near: None })
                                .await?
                                .data
                        }
                    };
                    Ok((data, ext != "svg"))
                },
            );
        } else {
            if sign == '/' {
                self.update_draft(|draft| {
                    draft.refs.retain(|r| !composer::is_slash(r));
                    draft.refs.insert(0, item.item);
                });
            } else {
                self.add_ref(item.item);
            }
        }
    }

    pub(super) fn compact(&self, wb: &Workbench) {
        let Some(c) = self.current().filter(|c| {
            c.info.running
                && !c.active()
                && c.chart().waiting.is_empty()
                && !super::turned_off(&c.info.kind)
        }) else {
            return;
        };
        if c.info.kind == "claude" {
            let Some(screen) = c.screen.filter(|screen| !screen.asks_trust()) else {
                return;
            };
            let problem = self.problem;
            wb.task(async move {
                if let Err(err) = screen.command("/compact").await {
                    problem.set(Some(format!("{err:#}")));
                }
            });
        } else {
            self.call(
                wb,
                Call::TellTerminal {
                    terminal: c.info.id,
                    command: json!({"kind":"compact"}),
                },
            );
        }
    }

    pub(super) fn attach_summary(&self, wb: &Workbench, title: String, text: String) {
        let file = format!("summary-{}.md", chrono::Utc::now().timestamp_micros());
        self.attachment(
            wb,
            file,
            format!("Summary of {title}"),
            "attach",
            |_| async move { Ok((format!("# {title}\n\n{text}\n"), false)) },
        );
    }

    pub(super) fn paste(&self, wb: &Workbench, file: &nsh_base::rich_editor::view::RichEditorFile) {
        let label = Path::new(&file.name)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("attachment")
            .to_owned();
        let name = format!("{}-{label}", chrono::Utc::now().timestamp_micros());
        let bytes = file.data.clone();
        self.attachment(wb, name, label, "attach", |_| async move {
            Ok((
                base64::engine::general_purpose::STANDARD.encode(bytes),
                true,
            ))
        });
    }

    fn attachment<F: std::future::Future<Output = anyhow::Result<(String, bool)>> + 'static>(
        &self,
        wb: &Workbench,
        file: String,
        label: String,
        kind: &'static str,
        data: impl FnOnce(std::rc::Rc<Daemon>) -> F + 'static,
    ) {
        let (Some(daemon), Some(folder)) = (wb.daemon(), wb.join(ATTACHMENTS)) else {
            return;
        };
        let epoch = self.generation.get_untracked();
        let selected = self.selected.get_untracked();
        let this = self.clone();
        wb.task(async move {
            let result = async {
                let (text, base64) = data(daemon.clone()).await?;
                let _: Value = daemon
                    .call(Call::WriteFile {
                        path: format!("{folder}/.gitignore"),
                        text: "*\n".into(),
                        expected_mtime_ms: None,
                        base64: false,
                        create: false,
                    })
                    .await?;
                let _: Value = daemon
                    .call(Call::WriteFile {
                        path: format!("{folder}/{file}"),
                        text,
                        expected_mtime_ms: None,
                        base64,
                        create: false,
                    })
                    .await?;
                anyhow::Ok(json!({"kind":kind,"name":label,"path":format!("{ATTACHMENTS}/{file}")}))
            }
            .await;
            if this.generation.get_untracked() == epoch {
                match result {
                    Ok(item) => this
                        .drafts
                        .update(|all| add_ref(&mut all.entry(selected).or_default().refs, item)),
                    Err(err) => this
                        .problem
                        .set(Some(format!("Could not attach {label}: {err:#}"))),
                }
            }
        });
    }
}

fn add_ref(refs: &mut Vec<Value>, item: Value) {
    if !refs.iter().any(|r| composer::same_ref(r, &item)) {
        refs.push(item);
    }
}

async fn project_mentions(daemon: &Daemon, project: &str) -> Vec<Mention> {
    let files = daemon.call::<Vec<String>>(Call::ListFiles {
        path: project.into(),
        limit: None,
    });
    let sessions = daemon.call::<Vec<SessionInfo>>(Call::ListSessions);
    let mut result: Vec<_> = files
        .await
        .unwrap_or_default()
        .iter()
        .map(|file| Mention::file(file))
        .collect();
    let requests: Vec<_> = sessions
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|s| s.status == SessionStatus::Running && s.project.as_deref() == Some(project))
        .map(|s| {
            let plots = daemon.call_within::<SessionPlots>(
                Call::SessionPlots {
                    session: s.id.clone(),
                    limit: Some(12),
                },
                ASK_LIMIT,
            );
            let vars = daemon.call_within::<Variables>(
                Call::ListVariables {
                    session: s.id.clone(),
                    path: Vec::new(),
                },
                ASK_LIMIT,
            );
            (s, plots, vars)
        })
        .collect();
    let mut recent = Vec::new();
    for (session, plots, vars) in requests {
        if let Ok(vars) = vars.await {
            result.extend(vars.variables.into_iter().map(|var| Mention {
                item: json!({"kind":"variable", "name":var.name, "session":session.id, "language":session.language}),
                label: None, detail: Some(session.language.clone()), source: None, number: None,
            }));
        }
        if let Ok(plots) = plots.await {
            for plot in plots.plots {
                let Some(mime) = PLOT_MIMES
                    .into_iter()
                    .find(|mime| plot.data.get(*mime).is_some())
                else {
                    continue;
                };
                let name = plot.cell.as_ref().map_or_else(
                    || {
                        format!(
                            "Console plot · {}",
                            chrono::DateTime::from_timestamp_millis(plot.ts_ms)
                                .map(|t| t
                                    .with_timezone(&chrono::Local)
                                    .format("%H:%M")
                                    .to_string())
                                .unwrap_or_default()
                        )
                    },
                    |cell| {
                        format!(
                            "{} · {}",
                            cell.cell_id,
                            crate::welcome::base_name(&cell.file)
                        )
                    },
                );
                recent.push((
                    plot.ts_ms,
                    Mention {
                        item: json!({"kind":"plot", "name":name}),
                        label: None,
                        detail: None,
                        source: Some(json!({"run":plot.run,"mime":mime,"value":plot.data[mime]})),
                        number: None,
                    },
                ));
            }
        }
    }
    recent.sort_by_key(|(time, _)| std::cmp::Reverse(*time));
    result.extend(recent.into_iter().take(12).map(|(_, plot)| plot));
    result
}

pub(super) fn open_cells(wb: &Workbench, path: &str) -> Option<Vec<DocCell>> {
    let notebook = wb.notebook.get_untracked().filter(|nb| nb.path == path)?;
    // A Quarto page: its chunks as its text is now, their code as typed
    // (a chunk has no editor of its own to ask).
    let page = notebook.quarto_source();
    let notebook = if page {
        crate::notebook::parse_as(path, &crate::quarto_page::text(wb), Format::Quarto).ok()?
    } else {
        notebook
    };
    let mut chunk = 0;
    Some(
        notebook
            .cells
            .iter()
            .enumerate()
            .filter(|(_, cell)| cell.kind == CellKind::Code)
            .map(|(index, cell)| {
                chunk += 1;
                let name = match notebook.format {
                    Format::Ipynb => format!("cell {}", index + 1),
                    Format::Quarto => notebook
                        .chunk_label(index)
                        .map_or_else(|| format!("chunk {chunk}"), str::to_string),
                    _ => cell.id.clone(),
                };
                DocCell {
                    id: cell.id.clone(),
                    name,
                    number: match notebook.format {
                        Format::Quarto => chunk,
                        _ => index + 1,
                    },
                    code: if page {
                        cell.source.clone()
                    } else {
                        wb.source_text(&cell.id)
                            .unwrap_or_else(|| cell.source.clone())
                    },
                }
            })
            .collect(),
    )
}

async fn notebook_mentions(
    wb: &Workbench,
    daemon: &Daemon,
    project: &str,
    refs: &[Value],
) -> Vec<Mention> {
    let mut choices = Vec::new();
    for path in composer::cell_documents(refs) {
        let full = if path.starts_with('/') {
            path.clone()
        } else {
            format!("{}/{path}", project.trim_end_matches('/'))
        };
        let cells = if let Some(cells) = open_cells(wb, &full) {
            cells
        } else {
            daemon
                .call::<FileText>(Call::ReadFile { path: full })
                .await
                .map(|file| composer::document_cells(&path, &file.text))
                .unwrap_or_default()
        };
        choices.extend(composer::cell_mentions(
            &path,
            crate::welcome::base_name(&path),
            &cells,
        ));
    }
    choices
}
