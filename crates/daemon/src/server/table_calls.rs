//! Calls that list and find variables and read, summarize and export tables.

use super::*;

pub(super) enum ExportFile {
    Direct(String),
    Chosen {
        file: String,
        replace_mtime_ms: Option<i64>,
    },
}

/// A variable list being read: its answer once the read ends, an error as
/// its message.
pub(super) type VariableRead = tokio::sync::watch::Receiver<Option<Result<Value, String>>>;

/// A read on the daemon's list of those under way, taken off the list
/// however it ends.
struct Reading<'a> {
    daemon: &'a Daemon,
    key: (String, Vec<String>),
    read: VariableRead,
}

impl Drop for Reading<'_> {
    fn drop(&mut self) {
        let mut reads = self.daemon.variable_reads.lock().unwrap();
        if reads
            .get(&self.key)
            .is_some_and(|read| read.same_channel(&self.read))
        {
            reads.remove(&self.key);
        }
    }
}

impl Daemon {
    /// A session's variables at `path`. A list asked for while the same list
    /// is being read waits for that read and gets its answer: after a run
    /// the Variables pane and the new conversation page ask at once, and two
    /// reads kept the kernel busy twice as long, past the second that Enter
    /// in the Console waits before asking whether code is finished, so
    /// unfinished code ran (`app/tests/console_prompt.rs`). A list asked for
    /// after a read has ended is read again.
    pub(super) async fn list_variables(&self, session: String, path: Vec<String>) -> Result<Value> {
        let key = (session.clone(), path.clone());
        let joined = {
            let mut reads = self.variable_reads.lock().unwrap();
            match reads.get(&key) {
                Some(read) => Err(read.clone()),
                None => {
                    let (answer, read) = tokio::sync::watch::channel(None);
                    reads.insert(key.clone(), read.clone());
                    Ok((answer, read))
                }
            }
        };
        let (answer, read) = match joined {
            Ok(own) => own,
            Err(mut read) => {
                let answer = match read.wait_for(Option::is_some).await {
                    Ok(answer) => answer.clone(),
                    Err(_) => None,
                };
                return match answer {
                    Some(answer) => answer.map_err(|error| anyhow!(error)),
                    // That read ended without an answer.
                    None => self.read_variables(session, path).await,
                };
            }
        };
        let reading = Reading {
            daemon: self,
            key,
            read,
        };
        let listed = self.read_variables(session, path).await;
        // Off the list before its answer: a list asked for from now on is
        // read again.
        drop(reading);
        let _ = answer.send(Some(
            listed
                .as_ref()
                .map(Value::clone)
                .map_err(|error| format!("{error:#}")),
        ));
        listed
    }

    async fn read_variables(&self, session: String, path: Vec<String>) -> Result<Value> {
        let printed = self
            .quietly(&session, "list the variables", |language| {
                variables::list_code(language, &path)
            })
            .await?;
        let (list, more) = variables::parse(&printed.stdout);
        Ok(serde_json::to_value(Variables {
            session,
            path,
            variables: list,
            more,
        })?)
    }

    pub(super) async fn find_variables(
        &self,
        session: String,
        query: String,
        root: Vec<String>,
    ) -> Result<Value> {
        let printed = self
            .quietly(&session, "search the variables", |language| {
                crate::variable_search::code(language, &query, &root)
            })
            .await?;
        let (matches, complete) = crate::variable_search::parse(&printed.stdout);
        Ok(serde_json::to_value(sandhill_proto::VariableMatches {
            session,
            matches,
            complete,
        })?)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) async fn table_rows(
        &self,
        session: String,
        path: Vec<String>,
        offset: u64,
        limit: Option<u32>,
        sort: Vec<sandhill_proto::TableSort>,
        filters: Vec<sandhill_proto::TableFilter>,
        search: String,
        columns: Option<Vec<u32>>,
        column_offset: u32,
        column_limit: Option<u32>,
        cells_only: bool,
    ) -> Result<Value> {
        if columns
            .as_ref()
            .is_some_and(|cols| cols.len() > tables::MAX_COLUMNS as usize)
        {
            bail!(
                "at most {} projected columns can be requested",
                tables::MAX_COLUMNS
            );
        }
        let ask = tables::Ask {
            mode: tables::Mode::Rows,
            path: &path,
            sort: &sort,
            filters: &filters,
            search: &search,
            offset,
            limit: limit.unwrap_or(tables::ROWS).min(tables::MAX_ROWS),
            column_offset,
            column_limit: column_limit
                .unwrap_or(tables::COLUMNS)
                .min(tables::MAX_COLUMNS),
            columns: columns.as_deref(),
            headers: !cells_only,
            file: "",
        };
        let printed = self
            .quietly(&session, "read the table", |language| {
                tables::code(language, &ask)
            })
            .await?;
        let rows = tables::parse_rows(&printed.stdout);
        Ok(serde_json::to_value(TableRows {
            session,
            path,
            code: rows.code,
            matrix: rows.matrix,
            columns: rows.columns,
            column_indices: columns,
            column_offset,
            width: rows.width,
            total: rows.total,
            rows: rows.rows,
            offset,
            labels: rows.labels,
            named_rows: rows.named_rows,
            values: rows.values,
        })?)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) async fn table_copy(
        &self,
        session: String,
        path: Vec<String>,
        sort: Vec<sandhill_proto::TableSort>,
        filters: Vec<sandhill_proto::TableFilter>,
        search: String,
        offset: u64,
        limit: u32,
        columns: Vec<u32>,
        titles: bool,
        labels: sandhill_proto::TableCopyLabels,
    ) -> Result<Value> {
        use sandhill_proto::TableCopyLabels;
        let width = columns.len() as u64 + u64::from(labels == TableCopyLabels::Shown);
        // Named labels are checked again in the kernel once it knows the
        // table's index. The row limit also bounds labels-only requests.
        if width > tables::MAX_COPY_CELLS
            || u64::from(limit) * width.max(1) > tables::MAX_COPY_CELLS
        {
            bail!(
                "too many cells to copy: at most {} can be copied",
                tables::MAX_COPY_CELLS
            );
        }
        if self.live(&session).is_err() {
            bail!("the session has ended");
        }
        // A large clipboard would otherwise go through IOPub and the run
        // journal. The kernel and daemon share this temporary directory.
        let scratch = tempfile::tempdir()?;
        let file = scratch.path().join("table");
        // The kernel skips writing a zero-width result.
        std::fs::File::create(&file)?;
        let ask = tables::Ask {
            mode: tables::Mode::Copy(labels),
            path: &path,
            sort: &sort,
            filters: &filters,
            search: &search,
            offset,
            limit,
            column_offset: 0,
            column_limit: 0,
            columns: Some(&columns),
            headers: titles,
            file: file.to_str().context("invalid table copy path")?,
        };
        let printed = self
            .quietly(&session, "copy the table", |language| {
                tables::code(language, &ask)
            })
            .await?;
        tokio::task::spawn_blocking(move || {
            let _scratch = scratch;
            let data = std::io::BufReader::new(std::fs::File::open(file)?);
            let copied = tables::read_copy(data, &printed.stdout, titles)?;
            Ok(serde_json::to_value(copied)?)
        })
        .await?
    }

    pub(super) async fn table_summary(
        &self,
        session: String,
        path: Vec<String>,
        filters: Vec<sandhill_proto::TableFilter>,
        search: String,
        column_offset: u32,
        column_limit: Option<u32>,
    ) -> Result<Value> {
        let ask = tables::Ask {
            mode: tables::Mode::Summary,
            path: &path,
            sort: &[],
            filters: &filters,
            search: &search,
            offset: 0,
            limit: 0,
            column_offset,
            column_limit: column_limit
                .unwrap_or(tables::COLUMNS)
                .min(tables::MAX_COLUMNS),
            columns: None,
            headers: false,
            file: "",
        };
        let printed = self
            .quietly(&session, "summarize the table", |language| {
                tables::code(language, &ask)
            })
            .await?;
        let summary = tables::parse_summary(&printed.stdout);
        Ok(serde_json::to_value(TableSummary {
            session,
            path,
            rows: summary.rows,
            columns: summary.columns,
        })?)
    }

    pub(super) async fn table_export(
        &self,
        session: String,
        path: Vec<String>,
        sort: Vec<sandhill_proto::TableSort>,
        filters: Vec<sandhill_proto::TableFilter>,
        search: String,
        destination: ExportFile,
    ) -> Result<Value> {
        let (file, staged) = match &destination {
            ExportFile::Direct(file) => (file, None),
            ExportFile::Chosen { file, .. } => {
                let path = files::resolve(file)?;
                let dir = path.parent().context("the CSV needs a containing folder")?;
                let staged = files::temporary_file(dir)
                    .with_context(|| format!("cannot write a CSV in {}", dir.display()))?;
                (file, Some(staged))
            }
        };
        let resolved = files::resolve(file)?;
        let output = staged
            .as_ref()
            .map_or(resolved.as_path(), |temp| temp.path());
        let ask = tables::Ask {
            mode: tables::Mode::Export,
            path: &path,
            sort: &sort,
            filters: &filters,
            search: &search,
            offset: 0,
            limit: 0,
            column_offset: 0,
            column_limit: 0,
            columns: None,
            headers: false,
            file: output.to_str().context("the CSV path is not UTF-8")?,
        };
        let printed = self
            .quietly(&session, "export the table", |language| {
                tables::code(language, &ask)
            })
            .await?;
        if tables::parse_written(&printed.stdout).is_none() {
            bail!("could not export the table: nothing was written");
        }
        if let (
            ExportFile::Chosen {
                file,
                replace_mtime_ms,
            },
            Some(staged),
        ) = (&destination, staged)
        {
            let (file, replace_mtime_ms) = (file.clone(), *replace_mtime_ms);
            return blocking(move || {
                let written = if let Some(mtime) = replace_mtime_ms {
                    files::write_with(&file, Some(mtime), |output| {
                        std::io::copy(&mut staged.reopen()?, output)?;
                        Ok(())
                    })?
                } else {
                    staged.as_file().sync_all()?;
                    staged.persist_noclobber(&resolved).map_err(|err| {
                        if err.error.kind() == std::io::ErrorKind::AlreadyExists {
                            anyhow!(
                                "{} {} already exists",
                                sandhill_proto::EXISTS_ERROR,
                                resolved.display()
                            )
                        } else {
                            err.error.into()
                        }
                    })?;
                    fileops::written(&resolved)?
                };
                Ok(serde_json::to_value(written)?)
            })
            .await;
        }
        let meta = std::fs::metadata(&resolved)
            .with_context(|| format!("could not export the table to {file}"))?;
        Ok(serde_json::to_value(FileWritten {
            path: file.clone(),
            mtime_ms: files::mtime_ms(&meta),
            earlier: None,
        })?)
    }
}
