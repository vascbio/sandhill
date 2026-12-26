//! Durable record of sessions, runs and every output, in SQLite.
//!
//! The journal is what lets a client disconnect (laptop closed, network
//! dropped) and later see everything that happened: outputs are written here
//! as they arrive, whether or not anyone is listening.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, Ordering};

use rusqlite::{Connection, OptionalExtension, params};
use sandhill_proto::{CellMove, ChunkPart, Event, SessionInfo, SessionStatus};
use serde_json::Value;

use crate::blobs::BlobStore;

pub(crate) mod file_history;
mod moved;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS sessions (
    id              TEXT PRIMARY KEY,
    kernel          TEXT NOT NULL,
    language        TEXT NOT NULL,
    cwd             TEXT NOT NULL,
    connection_file TEXT NOT NULL,
    client_session  TEXT NOT NULL,
    pid             INTEGER,
    interrupt_mode  TEXT NOT NULL,
    status          TEXT NOT NULL,
    created_ms      INTEGER NOT NULL,
    ended_ms        INTEGER
);
CREATE TABLE IF NOT EXISTS runs (
    id              TEXT PRIMARY KEY,
    session_id      TEXT NOT NULL REFERENCES sessions(id),
    msg_id          TEXT NOT NULL UNIQUE,
    code            TEXT NOT NULL,
    cell_file       TEXT,
    cell_id         TEXT,
    started_ms      INTEGER NOT NULL,
    finished_ms     INTEGER,
    status          TEXT,
    execution_count INTEGER
);
CREATE TABLE IF NOT EXISTS events (
    seq        INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL REFERENCES sessions(id),
    run_id     TEXT,
    msg_type   TEXT NOT NULL,
    ts_ms      INTEGER NOT NULL,
    content    TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS events_by_session ON events(session_id, seq);
CREATE INDEX IF NOT EXISTS events_by_run ON events(run_id, seq);
CREATE INDEX IF NOT EXISTS runs_by_cell ON runs(cell_file, cell_id);
";

/// Changes to the schema after the first release, applied in order. The
/// database's `user_version` records how many have run.
const MIGRATIONS: &[&str] = &[
    // 1: projects, and the project each session belongs to.
    "ALTER TABLE sessions ADD COLUMN project TEXT;
     CREATE TABLE projects (
         path      TEXT PRIMARY KEY,
         opened_ms INTEGER NOT NULL,
         state     TEXT
     );",
    // 2: the language version the kernel reports, like 4.4.1.
    "ALTER TABLE sessions ADD COLUMN language_version TEXT;",
    // 3: quiet runs (tools looking around) and the agent that ran a run,
    // for the Console, which lists a session's runs.
    "ALTER TABLE runs ADD COLUMN quiet INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE runs ADD COLUMN origin TEXT;
     CREATE INDEX runs_by_session ON runs(session_id);",
    // 4: runs whose outputs the user cleared from their cell.
    "ALTER TABLE runs ADD COLUMN cleared INTEGER NOT NULL DEFAULT 0;",
    // 5: records from the former built-in guide tools. Keep the migration
    // and its data so opening an existing journal preserves its history.
    "CREATE TABLE analyses (
         id TEXT PRIMARY KEY, project TEXT NOT NULL, record TEXT NOT NULL
     );
     CREATE TABLE analysis_checks (
         id TEXT PRIMARY KEY, analysis_id TEXT NOT NULL REFERENCES analyses(id),
         run_id TEXT REFERENCES runs(id), record TEXT NOT NULL
     );
     CREATE INDEX analysis_checks_by_analysis ON analysis_checks(analysis_id);",
    // 6: folders the user trusts. Projects opened before trust existed were
    // already used, so they start trusted (Juanjose, 2026-11-12).
    "CREATE TABLE trusted_folders (
         path       TEXT PRIMARY KEY,
         trusted_ms INTEGER NOT NULL
     );
     INSERT INTO trusted_folders (path, trusted_ms) SELECT path, opened_ms FROM projects;",
    "CREATE TABLE IF NOT EXISTS file_versions (
         id INTEGER PRIMARY KEY AUTOINCREMENT,
         project TEXT NOT NULL,
         path TEXT NOT NULL,
         time_ms INTEGER NOT NULL,
         saved INTEGER NOT NULL,
         size INTEGER NOT NULL,
         sha256 TEXT NOT NULL,
         added INTEGER NOT NULL,
         removed INTEGER NOT NULL,
         UNIQUE(project, path, sha256)
     );
     CREATE INDEX IF NOT EXISTS file_versions_by_file ON file_versions(project, path, id DESC);
     CREATE INDEX IF NOT EXISTS file_versions_by_hash ON file_versions(sha256);",
    "ALTER TABLE runs ADD COLUMN quarto_source TEXT;",
    // 9: the sessions that a Guide or an explored table started for itself
    // (`Call::GuideSession`).
    "CREATE TABLE guide_sessions (session_id TEXT PRIMARY KEY);",
    // 10: the number of the analysis that such a session is for
    // (`crate::quick::number`).
    "ALTER TABLE guide_sessions ADD COLUMN number TEXT;",
    // 11: a Quarto chunk's id in `quarto_source` when its result moved to
    // another id since, and the lines run when not the whole chunk
    // (`ChunkPart` as JSON). `cleared` is 2 for a result let go with its
    // deleted chunk.
    "ALTER TABLE runs ADD COLUMN quarto_id TEXT;
     ALTER TABLE runs ADD COLUMN chunk_part TEXT;",
    // 12: which file each document was when Sandhill last read or
    // wrote it, to know one renamed outside Sandhill (`moved`).
    "CREATE TABLE document_files (path TEXT PRIMARY KEY, file TEXT NOT NULL);
     CREATE INDEX document_files_by_file ON document_files(file);",
];

/// A run's cell, as a history names it: a deleted chunk by the id it had.
const NAMED_CELL: &str = "CASE WHEN r.cell_id LIKE 'deleted-chunk/%'
                               THEN COALESCE(r.quarto_id, r.cell_id) ELSE r.cell_id END";

/// Who ran a run that Sandhill made for a Guide or an explored table.
pub const SANDHILL: &str = "Sandhill";

#[derive(Debug, thiserror::Error)]
pub enum JournalError {
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, JournalError>;

/// What the daemon needs to know to reattach to a kernel after a restart.
#[derive(Debug, Clone)]
pub struct SessionRecord {
    pub id: String,
    pub kernel: String,
    pub language: String,
    pub cwd: String,
    pub connection_file: PathBuf,
    /// Jupyter session id and ZeroMQ identity the daemon uses with this kernel.
    pub client_session: String,
    pub pid: Option<u32>,
    pub interrupt_mode: String,
    pub status: SessionStatus,
    pub created_ms: i64,
    pub ended_ms: Option<i64>,
    pub project: Option<String>,
    pub language_version: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RunRecord {
    pub id: String,
    pub session_id: String,
    pub msg_id: String,
    pub finished: bool,
}

/// What starts a run's record.
#[derive(Debug, Clone, Default)]
pub struct NewRun<'a> {
    pub cell: Option<&'a sandhill_proto::CellRef>,
    /// A tool's run, kept out of the Console.
    pub quiet: bool,
    /// The agent that ran it.
    pub by: Option<&'a str>,
    pub quarto_source: Option<&'a str>,
    /// The lines of a Quarto chunk it sent, when not all of it.
    pub part: Option<&'a ChunkPart>,
}

/// One of a session's runs, for its Console.
#[derive(Debug, Clone)]
pub struct ConsoleRun {
    pub run_id: String,
    pub cell: Option<sandhill_proto::CellRef>,
    pub by: Option<String>,
    pub code: String,
    pub started_ms: i64,
    pub finished_ms: Option<i64>,
    pub status: Option<String>,
    pub execution_count: Option<u64>,
}

/// An output with an image, and the run that showed it.
#[derive(Debug, Clone)]
pub struct PlotRecord {
    pub run_id: String,
    pub seq: i64,
    pub ts_ms: i64,
    pub content: Value,
    pub cell: Option<sandhill_proto::CellRef>,
    pub by: Option<String>,
    pub code: String,
}

/// A run that came from a notebook cell.
#[derive(Debug, Clone)]
pub struct CellRun {
    pub cell_file: String,
    pub cell_id: String,
    pub run_id: String,
    pub session_id: String,
    pub language: String,
    pub kernel: String,
    pub code: String,
    pub quarto_source: Option<String>,
    /// The chunk's id in `quarto_source`, when no longer `cell_id`.
    pub quarto_id: Option<String>,
    pub part: Option<ChunkPart>,
    pub started_ms: i64,
    pub finished_ms: Option<i64>,
    pub status: Option<String>,
    pub execution_count: Option<u64>,
}

pub struct Journal {
    conn: Mutex<Connection>,
    blobs: BlobStore,
    db_path: PathBuf,
    db_identity: (u64, u64),
    /// The last position this journal wrote, for the rule that positions
    /// only rise: a client asks for everything since the last one it saw.
    written: AtomicI64,
    /// The files and folders renamed since the daemon started
    /// ([`Journal::file_now`]), the latest last.
    moved: Mutex<Vec<(String, String)>>,
}

impl Journal {
    pub fn open(db_path: &Path, blobs: BlobStore) -> Result<Self> {
        let conn = Connection::open(db_path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.execute_batch(SCHEMA)?;
        migrate(&conn)?;
        use std::os::unix::fs::MetadataExt;
        let metadata = std::fs::metadata(db_path)?;
        Ok(Journal {
            conn: Mutex::new(conn),
            blobs,
            db_path: db_path.to_path_buf(),
            db_identity: (metadata.dev(), metadata.ino()),
            written: AtomicI64::new(0),
            moved: Mutex::default(),
        })
    }

    pub(crate) fn read_sessions(db_path: &Path) -> Result<Vec<SessionRecord>> {
        let conn =
            Connection::open_with_flags(db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        Self::sessions_from(&conn)
    }

    pub fn blobs(&self) -> &BlobStore {
        &self.blobs
    }

    /// Clear explicitly selected history without unlinking the live database.
    /// The lifecycle write lock excludes requests and all resources are stopped.
    /// Project state/settings deliberately survive.
    pub(crate) fn clear_history(&self) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        self.check_history_storage()?;
        let highest = |conn: &Connection| -> i64 {
            conn.query_row(
                "SELECT COALESCE(MAX(seq), 0) FROM sqlite_sequence WHERE name = 'events'",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0)
        };
        let before = if cfg!(debug_assertions) {
            highest(&conn)
        } else {
            0
        };
        let transaction = conn.transaction()?;
        // Old guide checks can still refer to runs in an existing journal.
        transaction.execute_batch("DELETE FROM analysis_checks; DELETE FROM analyses; DELETE FROM events; DELETE FROM runs; DELETE FROM guide_sessions; DELETE FROM sessions; DELETE FROM file_versions; DELETE FROM document_files;")?;
        transaction.commit()?;
        conn.execute_batch(
            "PRAGMA wal_checkpoint(TRUNCATE); VACUUM; PRAGMA wal_checkpoint(TRUNCATE);",
        )?;
        sandhill_proto::rule!(
            "a journal position is never used twice, even after Clear History",
            highest(&conn) >= before,
            "the next position fell below {before}"
        );
        Ok(())
    }

    /// Recheck just before SQL mutation, not only at inventory time: unlinking
    /// a cache link is safe, but DELETE/checkpoint/VACUUM mutate shared inodes.
    pub(crate) fn check_history_storage(&self) -> Result<()> {
        use std::os::unix::fs::MetadataExt;
        let sidecar = |suffix: &str| {
            let mut path = self.db_path.as_os_str().to_os_string();
            path.push(suffix);
            PathBuf::from(path)
        };
        for (path, main) in [
            (self.db_path.clone(), true),
            (sidecar("-wal"), false),
            (sidecar("-shm"), false),
        ] {
            let metadata = match std::fs::symlink_metadata(&path) {
                Ok(metadata) => metadata,
                Err(err) if !main && err.kind() == std::io::ErrorKind::NotFound => continue,
                Err(err) => return Err(err.into()),
            };
            if !metadata.is_file()
                || metadata.nlink() != 1
                || main && (metadata.dev(), metadata.ino()) != self.db_identity
            {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!(
                        "history database is linked or its identity changed; preserved: {}",
                        path.display()
                    ),
                )
                .into());
            }
        }
        Ok(())
    }

    pub fn insert_session(&self, s: &SessionRecord) -> Result<()> {
        self.conn.lock().unwrap().execute(
            "INSERT INTO sessions (id, kernel, language, cwd, connection_file, client_session,
                                   pid, interrupt_mode, status, created_ms, ended_ms, project,
                                   language_version)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                s.id,
                s.kernel,
                s.language,
                s.cwd,
                s.connection_file.to_string_lossy(),
                s.client_session,
                s.pid,
                s.interrupt_mode,
                status_str(s.status),
                s.created_ms,
                s.ended_ms,
                s.project,
                s.language_version,
            ],
        )?;
        Ok(())
    }

    /// The name this daemon goes by to the session's kernel from now on.
    pub(crate) fn set_client_session(&self, id: &str, client_session: &str) -> Result<()> {
        self.conn.lock().unwrap().execute(
            "UPDATE sessions SET client_session = ?2 WHERE id = ?1",
            params![id, client_session],
        )?;
        Ok(())
    }

    pub(crate) fn set_session_pid(&self, id: &str, pid: u32) -> Result<()> {
        self.conn.lock().unwrap().execute(
            "UPDATE sessions SET pid = ?2 WHERE id = ?1",
            params![id, pid],
        )?;
        Ok(())
    }

    pub(crate) fn mark_session_ready(&self, id: &str, version: Option<&str>) -> Result<()> {
        self.conn.lock().unwrap().execute(
            "UPDATE sessions SET status = 'running', language_version = ?2 WHERE id = ?1",
            params![id, version],
        )?;
        Ok(())
    }

    pub fn set_session_status(&self, id: &str, status: SessionStatus) -> Result<()> {
        let ended_ms = (status == SessionStatus::Ended).then(now_ms);
        self.conn.lock().unwrap().execute(
            "UPDATE sessions SET status = ?2, ended_ms = COALESCE(?3, ended_ms) WHERE id = ?1",
            params![id, status_str(status), ended_ms],
        )?;
        Ok(())
    }

    pub fn sessions(&self) -> Result<Vec<SessionRecord>> {
        Self::sessions_from(&self.conn.lock().unwrap())
    }

    fn sessions_from(conn: &Connection) -> Result<Vec<SessionRecord>> {
        let mut stmt = conn.prepare(
            "SELECT id, kernel, language, cwd, connection_file, client_session, pid,
                    interrupt_mode, status, created_ms, ended_ms, project, language_version
             FROM sessions ORDER BY created_ms",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(SessionRecord {
                id: row.get(0)?,
                kernel: row.get(1)?,
                language: row.get(2)?,
                cwd: row.get(3)?,
                connection_file: PathBuf::from(row.get::<_, String>(4)?),
                client_session: row.get(5)?,
                pid: row.get(6)?,
                interrupt_mode: row.get(7)?,
                status: parse_status(&row.get::<_, String>(8)?),
                created_ms: row.get(9)?,
                ended_ms: row.get(10)?,
                project: row.get(11)?,
                language_version: row.get(12)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn session_info(&self, record: &SessionRecord) -> Result<SessionInfo> {
        Ok(SessionInfo {
            id: record.id.clone(),
            kernel: record.kernel.clone(),
            language: record.language.clone(),
            cwd: record.cwd.clone(),
            pid: record.pid,
            status: record.status,
            created_ms: record.created_ms,
            ended_ms: record.ended_ms,
            last_seq: self.last_seq(&record.id)?,
            project: record.project.clone(),
            pending_runs: match record.status {
                SessionStatus::Ended => 0,
                _ => self.unfinished_run_count(&record.id)?,
            },
            language_version: record.language_version.clone(),
            guide: self.guide_session(&record.id)?,
            used: self.used_session(&record.id)?,
        })
    }

    /// Its project goes by another path now ([`crate::projects::normalize`]).
    pub fn set_session_project(&self, id: &str, project: &str) -> Result<()> {
        self.conn.lock().unwrap().execute(
            "UPDATE sessions SET project = ?2 WHERE id = ?1",
            params![id, project],
        )?;
        Ok(())
    }

    /// Marks a session as a Guide's or an explored table's own.
    pub fn mark_guide_session(&self, id: &str) -> Result<()> {
        self.conn.lock().unwrap().execute(
            "INSERT OR IGNORE INTO guide_sessions (session_id) VALUES (?1)",
            [id],
        )?;
        Ok(())
    }

    /// The analysis that a marked session is for.
    pub fn number_guide_session(&self, id: &str, number: &str) -> Result<()> {
        self.conn.lock().unwrap().execute(
            "UPDATE guide_sessions SET number = ?2 WHERE session_id = ?1",
            params![id, number],
        )?;
        Ok(())
    }

    pub fn guide_session_number(&self, id: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT number FROM guide_sessions WHERE session_id = ?1")?;
        let mut numbers = stmt.query_map([id], |row| row.get(0))?;
        Ok(numbers.next().transpose()?.flatten())
    }

    fn guide_session(&self, id: &str) -> Result<bool> {
        Ok(self.conn.lock().unwrap().query_row(
            "SELECT EXISTS (SELECT 1 FROM guide_sessions WHERE session_id = ?1)",
            [id],
            |row| row.get(0),
        )?)
    }

    /// Whether the user or an agent ran something in a session: its runs
    /// name nobody for the user and the agent for an agent's. A tool's quiet
    /// run names nobody either.
    fn used_session(&self, id: &str) -> Result<bool> {
        Ok(self.conn.lock().unwrap().query_row(
            "SELECT EXISTS (SELECT 1 FROM runs
                            WHERE session_id = ?1 AND quiet = 0 AND origin IS NOT ?2)",
            [id, SANDHILL],
            |row| row.get(0),
        )?)
    }

    /// Records that `path` was opened as a project and returns its saved state.
    pub fn open_project(&self, path: &str) -> Result<Value> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO projects (path, opened_ms) VALUES (?1, ?2)
             ON CONFLICT(path) DO UPDATE SET opened_ms = excluded.opened_ms",
            params![path, now_ms()],
        )?;
        let state: Option<String> = conn.query_row(
            "SELECT state FROM projects WHERE path = ?1",
            params![path],
            |row| row.get(0),
        )?;
        Ok(match state {
            Some(text) => serde_json::from_str(&text)?,
            None => Value::Null,
        })
    }

    /// `(path, opened_ms)` of every recorded project, most recent first.
    pub fn recent_projects(&self) -> Result<Vec<(String, i64)>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt =
            conn.prepare("SELECT path, opened_ms FROM projects ORDER BY opened_ms DESC, path")?;
        let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn save_project_state(&self, path: &str, state: &Value) -> Result<()> {
        self.conn.lock().unwrap().execute(
            "INSERT INTO projects (path, opened_ms, state) VALUES (?1, ?2, ?3)
             ON CONFLICT(path) DO UPDATE SET state = excluded.state",
            params![path, now_ms(), serde_json::to_string(state)?],
        )?;
        Ok(())
    }

    pub fn forget_project(&self, path: &str) -> Result<()> {
        self.conn
            .lock()
            .unwrap()
            .execute("DELETE FROM projects WHERE path = ?1", params![path])?;
        Ok(())
    }

    pub fn trust_folder(&self, path: &str) -> Result<()> {
        self.conn.lock().unwrap().execute(
            "INSERT OR IGNORE INTO trusted_folders (path, trusted_ms) VALUES (?1, ?2)",
            params![path, now_ms()],
        )?;
        Ok(())
    }

    pub fn untrust_folder(&self, path: &str) -> Result<()> {
        self.conn
            .lock()
            .unwrap()
            .execute("DELETE FROM trusted_folders WHERE path = ?1", params![path])?;
        Ok(())
    }

    /// `(path, trusted_ms)` of every trusted folder, by path.
    pub fn trusted_folders(&self) -> Result<Vec<(String, i64)>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt =
            conn.prepare("SELECT path, trusted_ms FROM trusted_folders ORDER BY path")?;
        let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn last_seq(&self, session: &str) -> Result<i64> {
        Ok(self.conn.lock().unwrap().query_row(
            "SELECT COALESCE(MAX(seq), 0) FROM events WHERE session_id = ?1",
            [session],
            |row| row.get(0),
        )?)
    }

    pub fn insert_run(
        &self,
        id: &str,
        session_id: &str,
        msg_id: &str,
        code: &str,
        run: NewRun,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let file = run.cell.map(|cell| self.file_now(&cell.file));
        conn.execute(
            "INSERT INTO runs (id, session_id, msg_id, code, cell_file, cell_id, started_ms,
                               quiet, origin, quarto_source, chunk_part)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                id,
                session_id,
                msg_id,
                code,
                file,
                run.cell.map(|c| c.cell_id.as_str()),
                now_ms(),
                run.quiet,
                run.by,
                run.quarto_source,
                run.part.map(serde_json::to_string).transpose()?,
            ],
        )?;
        if let Some(file) = &file {
            moved::know(&conn, file);
        }
        Ok(())
    }

    /// The session's latest `limit` runs that weren't quiet, oldest first.
    pub fn console_runs(&self, session_id: &str, limit: u32) -> Result<Vec<ConsoleRun>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(&format!(
            "SELECT r.id, r.cell_file, {NAMED_CELL}, r.origin, r.code, r.started_ms,
                    r.finished_ms, r.status, r.execution_count
             FROM runs r WHERE r.session_id = ?1 AND r.quiet = 0
             ORDER BY r.rowid DESC LIMIT ?2"
        ))?;
        let rows = stmt.query_map(params![session_id, limit], |row| {
            let file: Option<String> = row.get(1)?;
            let cell_id: Option<String> = row.get(2)?;
            Ok(ConsoleRun {
                run_id: row.get(0)?,
                cell: file
                    .zip(cell_id)
                    .map(|(file, cell_id)| sandhill_proto::CellRef { file, cell_id }),
                by: row.get(3)?,
                code: row.get(4)?,
                started_ms: row.get(5)?,
                finished_ms: row.get(6)?,
                status: row.get(7)?,
                execution_count: row.get::<_, Option<i64>>(8)?.map(|n| n as u64),
            })
        })?;
        let mut runs = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        runs.reverse();
        Ok(runs)
    }

    /// A session's latest outputs that hold an image, oldest first, leaving
    /// out quiet runs. One that its run put another in the place of is that
    /// other, as in the Console: Ark shows a plot that takes a while as far
    /// as it is drawn, and then the whole one.
    pub fn session_plots(&self, session_id: &str, limit: u32) -> Result<Vec<PlotRecord>> {
        let mut plots = self.session_displays(session_id, limit, "e.content LIKE '%\"image/%'")?;
        let conn = self.conn.lock().unwrap();
        let mut last = conn.prepare(
            "SELECT content FROM events
             WHERE run_id = ?1 AND seq > ?2 AND msg_type = 'update_display_data'
               AND json_extract(content, '$.transient.display_id') = ?3
             ORDER BY seq DESC LIMIT 1",
        )?;
        for plot in &mut plots {
            let Some(id) = plot.content["transient"]["display_id"].as_str() else {
                continue;
            };
            let now: Option<String> = last
                .query_row(params![plot.run_id, plot.seq, id], |row| row.get(0))
                .optional()?;
            if let Some(now) = now {
                plot.content = serde_json::from_str(&now)?;
            }
        }
        Ok(plots)
    }

    /// A session's latest outputs that hold HTML, name a page (see
    /// `viewer`) or hold a plotly figure, oldest first, leaving out quiet
    /// runs.
    pub fn session_html(&self, session_id: &str, limit: u32) -> Result<Vec<PlotRecord>> {
        self.session_displays(
            session_id,
            limit,
            "(e.content LIKE '%\"text/html\"%'
              OR e.content LIKE '%\"application/vnd.sandhill.page+json\"%'
              OR e.content LIKE '%\"application/vnd.plotly.v1+json\"%')",
        )
    }

    /// A session's latest display outputs whose content meets `matching`,
    /// a condition on `e.content`.
    fn session_displays(
        &self,
        session_id: &str,
        limit: u32,
        matching: &str,
    ) -> Result<Vec<PlotRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(&format!(
            "SELECT e.run_id, e.seq, e.ts_ms, e.content, r.cell_file, {NAMED_CELL}, r.origin,
                    r.code
             FROM events e JOIN runs r ON r.id = e.run_id
             WHERE e.session_id = ?1 AND r.quiet = 0
               AND e.msg_type IN ('display_data', 'execute_result')
               AND {matching}
             ORDER BY e.seq DESC LIMIT ?2"
        ))?;
        let rows = stmt.query_map(params![session_id, limit], |row| {
            let file: Option<String> = row.get(4)?;
            let cell_id: Option<String> = row.get(5)?;
            Ok((
                PlotRecord {
                    run_id: row.get(0)?,
                    seq: row.get(1)?,
                    ts_ms: row.get(2)?,
                    content: Value::Null,
                    cell: file
                        .zip(cell_id)
                        .map(|(file, cell_id)| sandhill_proto::CellRef { file, cell_id }),
                    by: row.get(6)?,
                    code: row.get(7)?,
                },
                row.get::<_, String>(3)?,
            ))
        })?;
        let mut plots = Vec::new();
        for row in rows {
            let (mut plot, content) = row?;
            plot.content = serde_json::from_str(&content)?;
            plots.push(plot);
        }
        plots.reverse();
        Ok(plots)
    }

    pub fn finish_run(&self, id: &str, status: &str, execution_count: Option<u64>) -> Result<()> {
        self.conn.lock().unwrap().execute(
            "UPDATE runs SET finished_ms = ?2, status = ?3, execution_count = ?4 WHERE id = ?1",
            params![id, now_ms(), status, execution_count.map(|n| n as i64)],
        )?;
        Ok(())
    }

    /// The request a run goes by from now on: the kernel dropped the one it
    /// had, and it is asked again.
    pub fn set_run_request(&self, id: &str, msg_id: &str) -> Result<()> {
        self.conn
            .lock()
            .unwrap()
            .execute("UPDATE runs SET msg_id = ?2 WHERE id = ?1", [id, msg_id])?;
        Ok(())
    }

    /// The latest run of a session whose code holds `token`, and when it
    /// finished.
    pub fn run_with(&self, session_id: &str, token: &str) -> Result<Option<(String, Option<i64>)>> {
        Ok(self
            .conn
            .lock()
            .unwrap()
            .query_row(
                "SELECT id, finished_ms FROM runs
                 WHERE session_id = ?1 AND instr(code, ?2) > 0
                 ORDER BY started_ms DESC LIMIT 1",
                [session_id, token],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?)
    }

    /// The code of `file`'s cells that ran in this session, or is to run
    /// there before anything asked for from now on, where it holds `token`:
    /// in that order, without what failed or was stopped.
    pub fn code_with(&self, session_id: &str, file: &str, token: &str) -> Result<Vec<String>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT code FROM runs
             WHERE session_id = ?1 AND cell_file = ?2 AND quiet = 0 AND instr(code, ?3) > 0
               AND (finished_ms IS NULL OR status = 'ok')
             ORDER BY rowid",
        )?;
        let rows = stmt.query_map([session_id, file, token], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn run_by_msg_id(&self, msg_id: &str) -> Result<Option<RunRecord>> {
        Ok(self
            .conn
            .lock()
            .unwrap()
            .query_row(
                "SELECT id, session_id, msg_id, finished_ms IS NOT NULL FROM runs WHERE msg_id = ?1",
                [msg_id],
                |row| {
                    Ok(RunRecord {
                        id: row.get(0)?,
                        session_id: row.get(1)?,
                        msg_id: row.get(2)?,
                        finished: row.get(3)?,
                    })
                },
            )
            .optional()?)
    }

    /// How many of a session's runs have not finished (running or queued),
    /// leaving out quiet ones: a variable listing doesn't make it busy.
    pub fn unfinished_run_count(&self, session_id: &str) -> Result<u32> {
        Ok(self.conn.lock().unwrap().query_row(
            "SELECT COUNT(*) FROM runs WHERE session_id = ?1 AND finished_ms IS NULL AND quiet = 0",
            [session_id],
            |row| row.get(0),
        )?)
    }

    /// Runs that never got a reply, e.g. because the daemon was down.
    pub fn unfinished_runs(&self, session_id: &str) -> Result<Vec<RunRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, session_id, msg_id FROM runs
             WHERE session_id = ?1 AND finished_ms IS NULL ORDER BY started_ms",
        )?;
        let rows = stmt.query_map([session_id], |row| {
            Ok(RunRecord {
                id: row.get(0)?,
                session_id: row.get(1)?,
                msg_id: row.get(2)?,
                finished: false,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Stores an event, moving large values to the blob store first.
    pub fn append(
        &self,
        session_id: &str,
        run_id: Option<&str>,
        msg_type: &str,
        mut content: Value,
    ) -> Result<Event> {
        if matches!(
            msg_type,
            "display_data" | "update_display_data" | "execute_result"
        ) && let Some(bundle) = content.get_mut("data").and_then(Value::as_object_mut)
        {
            for value in bundle.values_mut() {
                sandhill_proto::escape_mime_value(value);
            }
        }
        self.blobs.externalize(msg_type, &mut content)?;
        let ts_ms = now_ms();
        let text = serde_json::to_string(&content)?;
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO events (session_id, run_id, msg_type, ts_ms, content)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![session_id, run_id, msg_type, ts_ms, text],
        )?;
        let seq = conn.last_insert_rowid();
        if cfg!(debug_assertions) {
            // Under the connection's lock, so rows count in the order written.
            let before = self.written.swap(seq, Ordering::Relaxed);
            sandhill_proto::rule!(
                "journal positions rise in the order rows are written, even after Clear History",
                seq > before,
                "position {seq} after {before}"
            );
        }
        Ok(Event {
            seq,
            session: session_id.to_string(),
            run: run_id.map(str::to_string),
            msg_type: msg_type.to_string(),
            ts_ms,
            content,
        })
    }

    /// The highest position this journal ever gave out, even if its row
    /// has gone since (a forgotten quiet run, Clear History).
    pub fn highest_given(&self) -> Result<i64> {
        Ok(self.conn.lock().unwrap().query_row(
            "SELECT COALESCE(MAX(seq), 0) FROM sqlite_sequence WHERE name = 'events'",
            [],
            |row| row.get(0),
        )?)
    }

    /// Highest sequence number in the whole journal.
    pub fn max_seq(&self) -> Result<i64> {
        Ok(self.conn.lock().unwrap().query_row(
            "SELECT COALESCE(MAX(seq), 0) FROM events",
            [],
            |row| row.get(0),
        )?)
    }

    /// The most recent run of each cell of `file`.
    pub fn latest_cell_runs(&self, file: &str) -> Result<Vec<CellRun>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(&format!(
            "{CELL_RUN_SELECT}
             WHERE r.cell_file = ?1
               AND r.rowid = (SELECT MAX(rowid) FROM runs
                              WHERE cell_file = r.cell_file AND cell_id = r.cell_id)
               AND r.cleared = 0
             ORDER BY r.rowid"
        ))?;
        let rows = stmt.query_map([file], cell_run_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Cleared runs that an older daemon may have left in a sidecar.
    pub(crate) fn cleared_runs(&self, file: &str) -> Result<std::collections::HashSet<String>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id FROM runs WHERE cell_file = ?1 AND cleared = 1")?;
        let rows = stmt.query_map([file], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Clears the outputs of these cells of `file`: their finished runs no
    /// longer show under them. The runs stay in the Console's history.
    /// Returns how many runs were cleared.
    pub fn clear_cell_outputs(&self, file: &str, cell_ids: &[String]) -> Result<usize> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let mut cleared = 0;
        for cell_id in cell_ids {
            cleared += tx.execute(
                "UPDATE runs SET cleared = 1
                 WHERE cell_file = ?1 AND cell_id = ?2
                   AND finished_ms IS NOT NULL AND cleared = 0",
                params![file, cell_id],
            )?;
        }
        tx.commit()?;
        Ok(cleared)
    }

    /// The runs of these cells of `file` move to other ids, all at once:
    /// two can swap. Each keeps the id its chunk has in its own copy of
    /// the document. Returns how many moved.
    pub(crate) fn move_cell_runs(&self, file: &str, moves: &[CellMove]) -> Result<usize> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let between = |i: usize| format!("moving/{i}");
        for (i, cell) in moves.iter().enumerate() {
            tx.execute(
                "UPDATE runs SET cell_id = ?3, quarto_id = COALESCE(quarto_id, cell_id)
                 WHERE cell_file = ?1 AND cell_id = ?2",
                params![file, cell.from, between(i)],
            )?;
        }
        let mut moved = 0;
        for (i, cell) in moves.iter().enumerate() {
            moved += tx.execute(
                "UPDATE runs SET cell_id = ?3, quarto_id = NULLIF(quarto_id, ?3)
                 WHERE cell_file = ?1 AND cell_id = ?2",
                params![file, between(i), cell.to],
            )?;
        }
        tx.commit()?;
        Ok(moved)
    }

    /// The latest runs of these chunks of `file` are results of the
    /// document `source` (its hash), under the ids they have in it.
    pub(crate) fn keep_with_source(
        &self,
        file: &str,
        cell_ids: &[&str],
        source: &str,
    ) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        for cell_id in cell_ids {
            tx.execute(
                "UPDATE runs SET quarto_source = ?3, quarto_id = NULL
                 WHERE rowid = (SELECT MAX(rowid) FROM runs
                                WHERE cell_file = ?1 AND cell_id = ?2)
                   AND cleared = 0",
                params![file, cell_id, source],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The results of these cells of `file` went with their chunks: no
    /// longer shown, and not cleared by anyone, so a results folder that
    /// brings one back (from Git) shows it.
    pub(crate) fn let_go_cell_runs(&self, file: &str, cell_ids: &[String]) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        for cell_id in cell_ids {
            tx.execute(
                "UPDATE runs SET cleared = 2
                 WHERE cell_file = ?1 AND cell_id = ?2 AND cleared = 0",
                params![file, cell_id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn cell_run(&self, run_id: &str) -> Result<Option<CellRun>> {
        let conn = self.conn.lock().unwrap();
        Ok(conn
            .query_row(
                &format!("{CELL_RUN_SELECT} WHERE r.id = ?1 AND r.cell_file IS NOT NULL"),
                [run_id],
                cell_run_from_row,
            )
            .optional()?)
    }

    /// `(msg_type, content)` of a run's events up to and including `max_seq`.
    /// Removes a run and its events, as for a quiet run once its output is read.
    pub fn forget_run(&self, run_id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM events WHERE run_id = ?1", [run_id])?;
        conn.execute("DELETE FROM runs WHERE id = ?1", [run_id])?;
        Ok(())
    }

    /// The session a run ran in, if the journal has the run.
    pub fn run_session(&self, run_id: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().unwrap();
        Ok(conn
            .query_row(
                "SELECT session_id FROM runs WHERE id = ?1",
                [run_id],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn run_events(&self, run_id: &str, max_seq: i64) -> Result<Vec<(String, Value)>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT msg_type, content FROM events
             WHERE run_id = ?1 AND seq <= ?2 ORDER BY seq",
        )?;
        let rows = stmt.query_map(params![run_id, max_seq], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut events = Vec::new();
        for row in rows {
            let (msg_type, content) = row?;
            events.push((msg_type, serde_json::from_str(&content)?));
        }
        Ok(events)
    }

    pub fn events_since(&self, session_id: &str, since_seq: i64, limit: u32) -> Result<Vec<Event>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT seq, run_id, msg_type, ts_ms, content FROM events
             WHERE session_id = ?1 AND seq > ?2 ORDER BY seq LIMIT ?3",
        )?;
        let rows = stmt.query_map(params![session_id, since_seq, limit], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
            ))
        })?;
        let mut events = Vec::new();
        for row in rows {
            let (seq, run, msg_type, ts_ms, content) = row?;
            events.push(Event {
                seq,
                session: session_id.to_string(),
                run,
                msg_type,
                ts_ms,
                content: serde_json::from_str(&content)?,
            });
        }
        Ok(events)
    }
}

const CELL_RUN_SELECT: &str = "
    SELECT r.cell_file, r.cell_id, r.id, r.session_id, s.language, s.kernel, r.code,
           r.started_ms, r.finished_ms, r.status, r.execution_count, r.quarto_source,
           r.quarto_id, r.chunk_part
    FROM runs r JOIN sessions s ON s.id = r.session_id";

fn cell_run_from_row(row: &rusqlite::Row) -> rusqlite::Result<CellRun> {
    Ok(CellRun {
        cell_file: row.get(0)?,
        cell_id: row.get(1)?,
        run_id: row.get(2)?,
        session_id: row.get(3)?,
        language: row.get(4)?,
        kernel: row.get(5)?,
        code: row.get(6)?,
        started_ms: row.get(7)?,
        finished_ms: row.get(8)?,
        status: row.get(9)?,
        execution_count: row.get::<_, Option<i64>>(10)?.map(|n| n as u64),
        quarto_source: row.get(11)?,
        quarto_id: row.get(12)?,
        part: row
            .get::<_, Option<String>>(13)?
            .and_then(|part| serde_json::from_str(&part).ok()),
    })
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn status_str(status: SessionStatus) -> &'static str {
    match status {
        SessionStatus::Starting => "starting",
        SessionStatus::Running => "running",
        SessionStatus::Ended => "ended",
    }
}

fn parse_status(s: &str) -> SessionStatus {
    match s {
        "starting" => SessionStatus::Starting,
        "running" => SessionStatus::Running,
        _ => SessionStatus::Ended,
    }
}

fn migrate(conn: &Connection) -> Result<()> {
    let done: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    for (version, migration) in (1i64..).zip(MIGRATIONS).skip(done.max(0) as usize) {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(migration)?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn journal(dir: &Path) -> Journal {
        Journal::open(&dir.join("j.sqlite"), BlobStore::new(dir.join("blobs"))).unwrap()
    }

    fn session(id: &str) -> SessionRecord {
        SessionRecord {
            id: id.into(),
            kernel: "python3".into(),
            language: "python".into(),
            cwd: "/tmp".into(),
            connection_file: "/tmp/k.json".into(),
            client_session: "c".into(),
            pid: Some(1),
            interrupt_mode: "signal".into(),
            status: SessionStatus::Running,
            created_ms: 0,
            ended_ms: None,
            project: None,
            language_version: None,
        }
    }

    #[test]
    fn projects_are_listed_most_recent_first_with_their_state() {
        let dir = tempfile::tempdir().unwrap();
        let j = journal(dir.path());
        assert_eq!(j.open_project("/w/a").unwrap(), Value::Null);
        j.save_project_state("/w/a", &json!({"tabs": ["/w/a/x.qmd"]}))
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        j.open_project("/w/b").unwrap();
        let paths: Vec<_> = j
            .recent_projects()
            .unwrap()
            .into_iter()
            .map(|p| p.0)
            .collect();
        assert_eq!(paths, ["/w/b", "/w/a"]);
        // Reopening moves it to the top and brings back its state.
        std::thread::sleep(std::time::Duration::from_millis(5));
        assert_eq!(
            j.open_project("/w/a").unwrap(),
            json!({"tabs": ["/w/a/x.qmd"]})
        );
        assert_eq!(j.recent_projects().unwrap()[0].0, "/w/a");
        j.forget_project("/w/a").unwrap();
        assert_eq!(j.recent_projects().unwrap().len(), 1);
    }

    #[test]
    fn document_kernel_history_survives_restart_and_stays_on_its_machine() {
        let local = tempfile::tempdir().unwrap();
        let remote = tempfile::tempdir().unwrap();
        let state = json!({
            "documents": {
                "/work/atlas/qc.py": {"kernel": "conda-env-analysis-py", "scroll": 42},
                "/work/atlas/other.py": {"kernel": "missing"}
            },
            "tabs": ["qc.py"]
        });
        {
            let j = journal(local.path());
            j.save_project_state("/work/atlas", &state).unwrap();
        }
        let reopened = journal(local.path());
        assert_eq!(reopened.open_project("/work/atlas").unwrap(), state);
        let other_machine = journal(remote.path());
        assert_eq!(
            other_machine.open_project("/work/atlas").unwrap(),
            Value::Null
        );
    }

    #[test]
    fn journals_from_before_projects_are_upgraded() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("j.sqlite");
        {
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch(SCHEMA).unwrap();
            conn.execute(
                "INSERT INTO sessions (id, kernel, language, cwd, connection_file,
                                       client_session, pid, interrupt_mode, status, created_ms)
                 VALUES ('old', 'ir', 'R', '/', '/k.json', 'c', 1, 'signal', 'running', 0)",
                [],
            )
            .unwrap();
        }
        let j = journal(dir.path());
        let sessions = j.sessions().unwrap();
        assert_eq!(sessions[0].id, "old");
        assert_eq!(sessions[0].project, None);
        let mut tagged = session("new");
        tagged.project = Some("/w/a".into());
        j.insert_session(&tagged).unwrap();
        assert_eq!(j.sessions().unwrap()[1].project.as_deref(), Some("/w/a"));
        // One from before the Guide marked its own has no mark, so closing
        // its project never ends it.
        let info = |n: usize| j.session_info(&j.sessions().unwrap()[n]).unwrap();
        assert!(!info(0).guide);
        j.mark_guide_session("new").unwrap();
        assert!(info(1).guide && !info(0).guide);
        // Opening again doesn't run the migrations twice.
        drop(j);
        journal(dir.path());
    }

    #[test]
    fn events_replay_in_order_per_session() {
        let dir = tempfile::tempdir().unwrap();
        let j = journal(dir.path());
        j.insert_session(&session("a")).unwrap();
        j.insert_session(&session("b")).unwrap();
        let first = j.append("a", None, "stream", json!({"text": "1"})).unwrap();
        j.append("b", None, "stream", json!({"text": "other"}))
            .unwrap();
        let third = j.append("a", None, "stream", json!({"text": "2"})).unwrap();

        let all = j.events_since("a", 0, 100).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].content["text"], "1");
        assert_eq!(all[1].seq, third.seq);
        assert_eq!(j.events_since("a", first.seq, 100).unwrap().len(), 1);
        assert_eq!(j.last_seq("a").unwrap(), third.seq);
    }

    #[test]
    fn latest_run_per_cell() {
        let dir = tempfile::tempdir().unwrap();
        let j = journal(dir.path());
        j.insert_session(&session("a")).unwrap();
        let cell = |id: &str| sandhill_proto::CellRef {
            file: "/w/a.qmd".into(),
            cell_id: id.into(),
        };
        j.insert_run("r1", "a", "m1", "1", cell_run(&cell("x")))
            .unwrap();
        j.insert_run("r2", "a", "m2", "2", cell_run(&cell("y")))
            .unwrap();
        j.insert_run("r3", "a", "m3", "3", cell_run(&cell("x")))
            .unwrap();
        j.insert_run("r4", "a", "m4", "4", NewRun::default())
            .unwrap();
        j.finish_run("r3", "ok", Some(3)).unwrap();
        let runs = j.latest_cell_runs("/w/a.qmd").unwrap();
        let ids: Vec<_> = runs
            .iter()
            .map(|r| (r.cell_id.as_str(), r.run_id.as_str()))
            .collect();
        assert_eq!(ids, [("y", "r2"), ("x", "r3")]);
        assert_eq!(runs[1].execution_count, Some(3));
        assert_eq!(runs[1].language, "python");
        assert!(j.cell_run("r4").unwrap().is_none());

        j.append("a", Some("r3"), "stream", json!({"text": "early"}))
            .unwrap();
        let cutoff = j.max_seq().unwrap();
        j.append("a", Some("r3"), "stream", json!({"text": "late"}))
            .unwrap();
        let events = j.run_events("r3", cutoff).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].1["text"], "early");
    }

    #[test]
    fn cleared_cells_show_no_outputs_until_they_run_again() {
        let dir = tempfile::tempdir().unwrap();
        let j = journal(dir.path());
        j.insert_session(&session("a")).unwrap();
        let cell = |id: &str| sandhill_proto::CellRef {
            file: "/w/a.ipynb".into(),
            cell_id: id.into(),
        };
        j.insert_run("r1", "a", "m1", "1", cell_run(&cell("x")))
            .unwrap();
        j.insert_run("r2", "a", "m2", "2", cell_run(&cell("y")))
            .unwrap();
        j.finish_run("r1", "ok", Some(1)).unwrap();
        // Only finished runs are cleared: y is still running.
        let cleared = j
            .clear_cell_outputs("/w/a.ipynb", &["x".into(), "y".into()])
            .unwrap();
        assert_eq!(cleared, 1);
        let latest = |j: &Journal| {
            j.latest_cell_runs("/w/a.ipynb")
                .unwrap()
                .into_iter()
                .map(|r| r.run_id)
                .collect::<Vec<_>>()
        };
        assert_eq!(latest(&j), ["r2"]);
        // The Console still has the run.
        assert!(j.cell_run("r1").unwrap().is_some());
        j.insert_run("r3", "a", "m3", "3", cell_run(&cell("x")))
            .unwrap();
        assert_eq!(latest(&j), ["r2", "r3"]);
    }

    fn cell_run(cell: &sandhill_proto::CellRef) -> NewRun<'_> {
        NewRun {
            cell: Some(cell),
            ..Default::default()
        }
    }

    #[test]
    fn the_console_lists_a_sessions_runs_but_not_quiet_ones() {
        let dir = tempfile::tempdir().unwrap();
        let j = journal(dir.path());
        j.insert_session(&session("a")).unwrap();
        j.insert_session(&session("b")).unwrap();
        let cell = sandhill_proto::CellRef {
            file: "/w/a.R".into(),
            cell_id: "console-0".into(),
        };
        j.insert_run("r1", "a", "m1", "x <- 1", cell_run(&cell))
            .unwrap();
        let quiet = NewRun {
            quiet: true,
            ..Default::default()
        };
        j.insert_run("r2", "a", "m2", "ls()", quiet).unwrap();
        let by = NewRun {
            by: Some("Claude"),
            ..Default::default()
        };
        j.insert_run("r3", "a", "m3", "head(x)", by).unwrap();
        j.insert_run("r4", "a", "m4", "y", NewRun::default())
            .unwrap();
        j.insert_run("r5", "b", "m5", "z", NewRun::default())
            .unwrap();
        j.finish_run("r1", "ok", Some(1)).unwrap();
        let runs = j.console_runs("a", 10).unwrap();
        let ids: Vec<_> = runs.iter().map(|r| r.run_id.as_str()).collect();
        assert_eq!(ids, ["r1", "r3", "r4"]);
        assert_eq!(runs[0].cell.as_ref(), Some(&cell));
        assert_eq!(runs[0].execution_count, Some(1));
        assert_eq!(runs[1].by.as_deref(), Some("Claude"));
        let last: Vec<_> = j
            .console_runs("a", 2)
            .unwrap()
            .into_iter()
            .map(|r| r.run_id)
            .collect();
        assert_eq!(last, ["r3", "r4"]);
        // r3 and r4 run; the quiet r2 doesn't count.
        assert_eq!(j.unfinished_run_count("a").unwrap(), 2);
    }

    #[test]
    fn journal_survives_reopen() {
        let dir = tempfile::tempdir().unwrap();
        {
            let j = journal(dir.path());
            j.insert_session(&session("a")).unwrap();
            j.insert_run("r1", "a", "m1", "print(1)", NewRun::default())
                .unwrap();
            j.append("a", Some("r1"), "stream", json!({"text": "1"}))
                .unwrap();
        }
        let j = journal(dir.path());
        assert_eq!(j.sessions().unwrap().len(), 1);
        assert_eq!(j.unfinished_runs("a").unwrap().len(), 1);
        assert_eq!(j.run_by_msg_id("m1").unwrap().unwrap().id, "r1");
        assert_eq!(
            j.events_since("a", 0, 10).unwrap()[0].run.as_deref(),
            Some("r1")
        );
    }

    #[test]
    fn history_purge_refuses_hardlinked_database_without_changing_rows() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let j = journal(dir.path());
        j.insert_session(&session("kept")).unwrap();
        j.insert_run("r-kept", "kept", "m-kept", "saved", NewRun::default())
            .unwrap();
        std::fs::hard_link(
            dir.path().join("j.sqlite"),
            outside.path().join("backup.sqlite"),
        )
        .unwrap();
        assert!(j.clear_history().is_err());
        assert_eq!(j.sessions().unwrap().len(), 1);
        assert!(j.run_by_msg_id("m-kept").unwrap().is_some());
    }

    #[test]
    fn history_purge_rechecks_database_inode_and_wal_links() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let j = journal(dir.path());
        j.insert_session(&session("kept")).unwrap();
        std::fs::hard_link(
            dir.path().join("j.sqlite-wal"),
            outside.path().join("wal-copy"),
        )
        .unwrap();
        assert!(j.clear_history().is_err());
        assert_eq!(j.sessions().unwrap().len(), 1);
        std::fs::remove_file(outside.path().join("wal-copy")).unwrap();
        std::fs::rename(
            dir.path().join("j.sqlite"),
            outside.path().join("original.sqlite"),
        )
        .unwrap();
        std::fs::write(dir.path().join("j.sqlite"), b"replacement").unwrap();
        assert!(j.clear_history().is_err());
        assert_eq!(j.sessions().unwrap().len(), 1);
    }
}
