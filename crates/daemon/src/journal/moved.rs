//! Files renamed in Sandhill, for the runs that show under them.

use std::path::Path;

use anyhow::Result;
use rusqlite::params;

use super::Journal;

/// The runs of `?1`, or of a document in the folder `?1`: by the index, and
/// by the characters themselves (`_` and `%` are characters like others).
const WITHIN: &str = "(cell_file = ?1 OR (cell_file > ?1 || '/' AND cell_file < ?1 || '0'))";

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
        let found = format!("SELECT EXISTS(SELECT 1 FROM runs WHERE {WITHIN})");
        Ok(conn.query_row(&found, [path], |row| row.get(0))?)
    }

    /// The file or folder `from` is at `to` now, with the runs that show
    /// under it. The runs of `aside`, an earlier file at `to`, go to the
    /// other path given. All of it or nothing.
    pub(crate) fn file_moved(&self, from: &str, to: &str, aside: Option<&str>) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        for (from, to) in aside
            .map(|aside| (to, aside))
            .into_iter()
            .chain([(from, to)])
        {
            let moved = format!(
                "UPDATE runs SET cell_file = ?2 || substr(cell_file, length(?1) + 1)
                 WHERE {WITHIN}"
            );
            tx.execute(&moved, params![from, to])?;
        }
        tx.commit()?;
        // While no run can start: `insert_run` asks `file_now`.
        let mut moved = self.moved.lock().unwrap();
        moved.retain(|(old, _)| rest_within(old, to).is_none());
        moved.push((from.to_owned(), to.to_owned()));
        Ok(())
    }
}

/// What follows `folder` in `path`: nothing for itself, `/…` for what is in
/// it, `None` for any other path.
fn rest_within<'a>(path: &'a str, folder: &str) -> Option<&'a str> {
    let rest = path.strip_prefix(folder)?;
    (rest.is_empty() || rest.starts_with('/')).then_some(rest)
}
