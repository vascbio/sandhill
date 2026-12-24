//! Calls that read and write notebooks and files, add, edit and delete cells, and suggest cells.

use super::*;
use anyhow::ensure;
use cells::chunks::Named;
use sandhill_proto::{CellMove, ChunksNow, FileOutputs, FileVersionReason, SavedChunks};

use super::file_history::{before_first_write, is_ipynb, remember, remember_before_write};

pub(super) enum FileSave {
    Create,
    Replace { original: Option<String> },
}

impl Daemon {
    pub(super) async fn suggest_cell(
        &self,
        agent: Option<String>,
        cwd: String,
        language: String,
        cells: Vec<String>,
        output: String,
    ) -> Result<Value> {
        let (kind, program) = crate::ghost::choose(agent.as_deref())?;
        let prompt = crate::ghost::prompt(&language, &cells, &output);
        let reply = crate::ghost::ask(kind, &program, Path::new(&cwd), &prompt).await?;
        Ok(serde_json::to_value(sandhill_proto::CellSuggestion {
            agent: kind.into(),
            code: crate::ghost::parse(&reply),
        })?)
    }

    pub(super) async fn read_notebook(&self, path: String) -> Result<Value> {
        let journal = self.journal.clone();
        let file = blocking(move || {
            let file = notebook::read_notebook(&path, journal.blobs());
            memory::release_free_memory();
            file
        })
        .await?;
        Ok(serde_json::to_value(file)?)
    }

    pub(super) async fn read_document(
        &self,
        path: String,
        max_bytes: Option<u64>,
        project: Option<String>,
    ) -> Result<Value> {
        let journal = self.journal.clone();
        let limits = *self.history_limits.lock().unwrap();
        let file = blocking(move || {
            let is_notebook = is_ipynb(&path);
            let file = if is_notebook {
                notebook::read_notebook(&path, journal.blobs())
            } else if let Some(limit) = max_bytes {
                files::read_text_bounded(&path, limit)
            } else {
                files::read_text(&path)
            };
            if let Ok(file) = &file {
                remember(
                    &journal,
                    limits,
                    project.as_deref(),
                    &path,
                    &file.text,
                    FileVersionReason::Opened,
                );
            }
            if is_notebook {
                memory::release_free_memory();
            }
            file
        })
        .await?;
        Ok(serde_json::to_value(file)?)
    }

    pub(super) async fn write_notebook(
        &self,
        path: String,
        text: String,
        expected_mtime_ms: Option<i64>,
        original: Option<String>,
        project: Option<String>,
    ) -> Result<Value> {
        let journal = self.journal.clone();
        let limits = *self.history_limits.lock().unwrap();
        let written = blocking(move || {
            let prior = before_first_write(&journal, limits, project.as_deref(), &path);
            let target = files::SaveTarget {
                path: &path,
                expected_mtime_ms,
                original: original.as_deref(),
            };
            let written = notebook::write_to(target, &text, journal.blobs());
            if let Ok(written) = &written {
                journal.document_written(&written.path);
                remember_before_write(&journal, limits, prior);
                remember(
                    &journal,
                    limits,
                    project.as_deref(),
                    &path,
                    &text,
                    FileVersionReason::Saved,
                );
            }
            drop(text);
            memory::release_free_memory();
            written
        })
        .await?;
        Ok(serde_json::to_value(written)?)
    }

    pub(super) async fn write_file(
        &self,
        path: String,
        text: String,
        expected_mtime_ms: Option<i64>,
        base64: bool,
        save: FileSave,
        project: Option<String>,
    ) -> Result<Value> {
        let bytes = if base64 {
            sandhill_proto::decode_base64(&text).context("the file's bytes are not valid base64")?
        } else {
            text.into_bytes()
        };
        let journal = self.journal.clone();
        let limits = *self.history_limits.lock().unwrap();
        Ok(serde_json::to_value(
            blocking(move || {
                let text = (!base64)
                    .then(|| std::str::from_utf8(&bytes).ok())
                    .flatten();
                let prior = (!matches!(save, FileSave::Create) && text.is_some())
                    .then(|| before_first_write(&journal, limits, project.as_deref(), &path))
                    .flatten();
                let written = match &save {
                    FileSave::Create => fileops::create_file(&path, &bytes)?,
                    FileSave::Replace { original } => files::SaveTarget {
                        path: &path,
                        expected_mtime_ms,
                        original: original.as_deref(),
                    }
                    .write_bytes(&bytes)?,
                };
                journal.document_written(&written.path);
                if let Some(text) = text {
                    remember_before_write(&journal, limits, prior);
                    remember(
                        &journal,
                        limits,
                        project.as_deref(),
                        &path,
                        text,
                        FileVersionReason::Saved,
                    );
                }
                Ok(written)
            })
            .await?,
        )?)
    }

    pub(super) async fn file_outputs(self: &Arc<Self>, file: String) -> Result<Value> {
        let daemon = self.clone();
        Ok(serde_json::to_value(
            blocking(move || {
                let journal = &daemon.journal;
                let file = journal.file_now(&files::resolve(&file)?.to_string_lossy());
                let open = |path: &Path| {
                    let held = daemon.windows.holding(path);
                    held.open + held.behind > 0
                };
                let renamed_from = sidecar::opened(journal, &file, open);
                let outputs = outputs::file_outputs(journal, &file)?;
                Ok(FileOutputs {
                    renamed_from,
                    ..outputs
                })
            })
            .await?,
        )?)
    }

    pub(super) async fn clear_cell_outputs(
        &self,
        file: String,
        cell_ids: Vec<String>,
    ) -> Result<Value> {
        let journal = self.journal.clone();
        Ok(serde_json::to_value(
            blocking(move || {
                let file = journal.file_now(&files::resolve(&file)?.to_string_lossy());
                sidecar::clear_outputs(&journal, &file, &cell_ids)
            })
            .await?,
        )?)
    }

    pub(super) async fn move_cell_outputs(
        &self,
        file: String,
        moves: Vec<CellMove>,
        saved: Option<SavedChunks>,
    ) -> Result<Value> {
        let journal = self.journal.clone();
        Ok(serde_json::to_value(
            blocking(move || {
                let file = journal.file_now(&files::resolve(&file)?.to_string_lossy());
                sidecar::move_outputs(&journal, &file, &moves, saved.as_ref())
            })
            .await?,
        )?)
    }

    pub(super) async fn let_go_cell_outputs(
        &self,
        file: String,
        cell_ids: Vec<String>,
    ) -> Result<Value> {
        let journal = self.journal.clone();
        Ok(serde_json::to_value(
            blocking(move || {
                let file = journal.file_now(&files::resolve(&file)?.to_string_lossy());
                sidecar::let_go_outputs(&journal, &file, &cell_ids)
            })
            .await?,
        )?)
    }

    /// Whether the document of an edit asked for is a Quarto page in a
    /// window. Refuses one that several windows have, or one in a tab behind
    /// another: its unsaved text would be written over.
    fn held_as_page(&self, path: &Path) -> Result<bool> {
        if cells::kind(path) != Some(cells::Kind::Quarto) {
            return Ok(false);
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let held = self.windows.holding(path);
        ensure!(
            held.open + held.behind < 2,
            "Nothing was changed: {name} is open in more than one Sandhill window, and each may have text of its own that is not saved. Ask the user to close it in all but one, then call again."
        );
        ensure!(
            held.behind == 0,
            "Nothing was changed: {name} is open in a tab behind another in Sandhill, and may have text that is not saved. Ask the user to bring its tab to the front, then call again. Don't write to the file instead."
        );
        Ok(held.page)
    }

    /// An edit's document, and what its window is told of it.
    async fn edit_params(&self, file: &str, mut params: Value) -> Result<(PathBuf, String, Value)> {
        let path = windows::normalize(&files::resolve(file)?);
        let file = path.to_string_lossy().into_owned();
        params["file"] = json!(file);
        if cells::kind(&path) == Some(cells::Kind::Quarto) {
            // Changed on disk since the window read it? It compares.
            let meta = tokio::fs::metadata(&path).await;
            params["mtime_ms"] = json!(meta.ok().map(|meta| files::mtime_ms(&meta)));
        }
        // Left out, not null.
        if let Some(map) = params.as_object_mut() {
            map.retain(|_, v| !v.is_null());
        }
        Ok((path, file, params))
    }

    /// Writes an edit of a document no window has open.
    async fn edit_on_disk(
        &self,
        file: String,
        edit: impl FnOnce(&str) -> Result<cells::Written> + Send + 'static,
    ) -> Result<CellEdited> {
        let journal = self.journal.clone();
        blocking(move || {
            let written = edit(&file)?;
            if let Err(err) = written.move_results(&journal, &file) {
                tracing::warn!("results of {file} were not moved: {err:#}");
            }
            journal.document_written(&file);
            Ok(on_disk(file, written.edited))
        })
        .await
    }

    pub(super) async fn add_cell(&self, call: Call) -> Result<Value> {
        let Call::AddCell {
            file,
            code,
            language,
            after,
            after_code,
            line,
            run,
            project,
            by,
        } = call
        else {
            unreachable!("handled by kind");
        };
        let params = json!({"code": code, "language": language, "after": after, "after_code": after_code, "line": line, "run": run, "by": by});
        let (path, file, mut params) = self.edit_params(&file, params).await?;
        // Where the user is: a page's window knows best, and goes by that.
        let seen = match self.held_as_page(&path)? || after.is_some() {
            true => None,
            false => self.seen_in(&file, project.as_deref()),
        };
        if let Some(seen) = &seen {
            params["after"] = json!(seen);
        }
        let ask = |params| self.ask_window(&path, project.clone(), "add_cell", params);
        let answer = match ask(params.clone()).await {
            // The cell the user was last seen in may be gone.
            Err(err) if seen.is_some() && err.to_string().contains("has no cell") => {
                params.as_object_mut().map(|map| map.remove("after"));
                ask(params.clone()).await
            }
            answer => answer,
        };
        let edited = match answer? {
            Some(mut edited) => {
                let put = params["after"].as_str().map(str::to_owned);
                edited.after = edited.after.or(put);
                edited
            }
            None => {
                self.edit_on_disk(file, move |file| {
                    let after = match (&after, &seen) {
                        (Some(id), _) => cells::After::Named(Named {
                            id,
                            code: after_code.as_deref(),
                            line: line.map(|line| line as usize),
                            asks: "after_code",
                        }),
                        (None, Some(id)) => cells::After::Seen(id),
                        (None, None) => cells::After::Last,
                    };
                    cells::add_cell(file, &code, language.as_deref(), after)
                })
                .await?
            }
        };
        self.windows.moved_to(&path, &edited.cell_id);
        Ok(serde_json::to_value(edited)?)
    }

    /// The cell of `file` the user was last seen in.
    fn seen_in(&self, file: &str, project: Option<&str>) -> Option<String> {
        let focus = self.windows.focus(&projects::normalize(project?).ok()?)?;
        focus.cell.filter(|_| focus.file.as_deref() == Some(file))
    }

    pub(super) async fn edit_cell(&self, call: Call) -> Result<Value> {
        let Call::EditCell {
            file,
            cell_id,
            code,
            old_code,
            line,
            run,
            project,
            by,
        } = call
        else {
            unreachable!("handled by kind");
        };
        let params = json!({"cell_id": cell_id, "code": code, "old_code": old_code, "line": line, "run": run, "by": by});
        let (path, file, params) = self.edit_params(&file, params).await?;
        self.held_as_page(&path)?;
        let edited = match self.ask_window(&path, project, "edit_cell", params).await? {
            Some(edited) => edited,
            None => {
                self.edit_on_disk(file, move |file| {
                    let cell = Named {
                        id: &cell_id,
                        code: old_code.as_deref(),
                        line: line.map(|line| line as usize),
                        asks: "old_code",
                    };
                    cells::edit_cell(file, cell, &code)
                })
                .await?
            }
        };
        Ok(serde_json::to_value(edited)?)
    }

    pub(super) async fn delete_cell(&self, call: Call) -> Result<Value> {
        let Call::DeleteCell {
            file,
            cell_id,
            old_code,
            line,
            project,
            by,
        } = call
        else {
            unreachable!("handled by kind");
        };
        let params = json!({"cell_id": cell_id, "old_code": old_code, "line": line, "by": by});
        let (path, file, params) = self.edit_params(&file, params).await?;
        self.held_as_page(&path)?;
        let asked = self.ask_window(&path, project, "delete_cell", params).await;
        let edited = match asked? {
            Some(edited) => edited,
            None => {
                let edited = blocking({
                    let (file, journal) = (file.clone(), self.journal.clone());
                    move || {
                        let edited = cells::delete_cell(&file, &cell_id)?;
                        journal.document_written(&file);
                        Ok(edited)
                    }
                })
                .await?;
                on_disk(file, edited)
            }
        };
        Ok(serde_json::to_value(edited)?)
    }

    /// The chunks of a Quarto document as its window shows them, else as
    /// they are on disk. Never the file instead of a window that has it and
    /// does not answer.
    pub(super) async fn read_chunks(&self, file: String) -> Result<Value> {
        let path = windows::normalize(&files::resolve(&file)?);
        ensure!(
            cells::kind(&path) == Some(cells::Kind::Quarto),
            "{file} is not a Quarto or R Markdown document"
        );
        if let Some(answer) = self.windows.read_chunks(&path).await {
            let mut now: ChunksNow =
                serde_json::from_value(answer?).context("the window's answer made no sense")?;
            now.in_window = true;
            return Ok(serde_json::to_value(now)?);
        }
        let journal = self.journal.clone();
        let file = path.to_string_lossy().into_owned();
        let now = blocking(move || cells::chunks_on_disk(&journal, &file)).await?;
        Ok(serde_json::to_value(now)?)
    }
}
