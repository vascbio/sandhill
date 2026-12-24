//! Files renamed, in Sandhill or outside it, for the runs that show under
//! them.

use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::UNIX_EPOCH;

use rusqlite::{Connection, Transaction, params};

use super::{Journal, Result};

/// The rows whose `path` is `?1`, or in the folder `?1`: by the index, and
/// by the characters themselves (`_` and `%` are characters like others).
fn within(path: &str) -> String {
    format!("({path} = ?1 OR ({path} > ?1 || '/' AND {path} < ?1 || '0'))")
}

/// Which file is at `path`: its number on its disk and, as numbers are used
/// again, when it was made, to the nanosecond. It keeps both when it is
/// renamed; a copy, or a file written in its place, has others.
fn identity(path: &str) -> Option<String> {
    let meta = Path::new(path).symlink_metadata().ok()?;
    let made = meta.created().ok()?.duration_since(UNIX_EPOCH).ok()?;
    (meta.is_file()).then(|| format!("{}:{}", meta.ino(), made.as_nanos()))
}

/// The document at `path` is the file that is there now. Without this only
/// a rename outside Sandhill goes unnoticed, so nothing fails for it.
pub(super) fn know(conn: &Connection, path: &str) {
    let Some(file) = identity(path) else { return };
    let known = conn.execute(
        "INSERT INTO document_files (path, file) VALUES (?1, ?2)
         ON CONFLICT(path) DO UPDATE SET file = ?2",
        [path, &file],
    );
    if let Err(err) = known {
        tracing::warn!("which file {path} is was not kept: {err}");
    }
}

impl Journal {
    /// Where the document last known at `file` is now. Something that is at
    /// `file` is what it means; else, once renamed, what was there. A window
    /// says the old name until it hears of the rename.
    pub fn file_now(&self, file: &str) -> String {
        let moved = self.moved.lock().unwrap();
        let mut now = file.to_owned();
        for _ in moved.iter() {
            if Path::new(&now).symlink_metadata().is_ok() {
                break;
            }
            // The latest rename that took it along.
            let next = moved.iter().rev().find_map(|(from, to)| {
                let rest = rest_within(&now, from)?;
                Some(format!("{to}{rest}"))
            });
            let Some(next) = next else { break };
            now = next;
        }
        now
    }

    /// Whether `path`, or a document in the folder `path`, has runs.
    pub(crate) fn has_runs_within(&self, path: &str) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let within = within("cell_file");
        let found = format!("SELECT EXISTS(SELECT 1 FROM runs WHERE {within})");
        Ok(conn.query_row(&found, [path], |row| row.get(0))?)
    }

    /// The document at `path` was opened.
    pub(crate) fn document_read(&self, path: &str) {
        know(&self.conn.lock().unwrap(), path);
    }

    /// Sandhill wrote the file at `path`, which makes it another one.
    pub(crate) fn document_written(&self, path: &str) {
        let conn = self.conn.lock().unwrap();
        let known = "SELECT EXISTS(SELECT 1 FROM document_files WHERE path = ?1)";
        if conn.query_row(known, [path], |row| row.get(0)) == Ok(true) {
            know(&conn, path);
        }
    }

    /// The one other path that the file at `path` had when Sandhill last
    /// read or wrote it, when nothing is there any more.
    pub(crate) fn renamed_from(&self, path: &str) -> Result<Option<String>> {
        let Some(file) = identity(path) else {
            return Ok(None);
        };
        let conn = self.conn.lock().unwrap();
        let mut find =
            conn.prepare("SELECT path FROM document_files WHERE file = ?1 AND path <> ?2")?;
        let known = find.query_map([&file, path], |row| row.get(0))?;
        let known: Vec<String> = known.collect::<rusqlite::Result<_>>()?;
        Ok(match &known[..] {
            [old] if Path::new(old).symlink_metadata().is_err() => Some(old.clone()),
            _ => None,
        })
    }

    /// The file or folder `from` is at `to` now, with the runs that show
    /// under it. Those of an earlier file at `to` go to `aside`. All of it
    /// or nothing. When Sandhill renamed it, windows may say the old name a
    /// little longer (`file_now`).
    pub(crate) fn file_moved(
        &self,
        from: &str,
        to: &str,
        aside: Option<&str>,
        by_sandhill: bool,
    ) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute(
            &format!("DELETE FROM document_files WHERE {}", within("path")),
            [to],
        )?;
        if let Some(aside) = aside {
            move_rows(&tx, "runs", "cell_file", to, aside)?;
        }
        move_rows(&tx, "runs", "cell_file", from, to)?;
        move_rows(&tx, "document_files", "path", from, to)?;
        tx.commit()?;
        if by_sandhill {
            // While no run can start: `insert_run` asks `file_now`.
            let mut moved = self.moved.lock().unwrap();
            moved.retain(|(old, _)| rest_within(old, to).is_none());
            moved.push((from.to_owned(), to.to_owned()));
        }
        Ok(())
    }
}

fn move_rows(tx: &Transaction, table: &str, path: &str, from: &str, to: &str) -> Result<()> {
    let within = within(path);
    tx.execute(
        &format!("UPDATE {table} SET {path} = ?2 || substr({path}, length(?1) + 1) WHERE {within}"),
        params![from, to],
    )?;
    Ok(())
}

/// What follows `folder` in `path`: nothing for itself, `/…` for what is in
/// it, `None` for any other path.
fn rest_within<'a>(path: &'a str, folder: &str) -> Option<&'a str> {
    let rest = path.strip_prefix(folder)?;
    (rest.is_empty() || rest.starts_with('/')).then_some(rest)
}
