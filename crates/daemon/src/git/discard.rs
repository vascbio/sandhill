//! Throwing away the changes to files: what that does now, for the question
//! asked before it, and doing that and nothing else. A file that changed
//! since the question is left alone (Juanjose, 2026-12-26): a new file can't be
//! brought back, nor can changes that were never staged.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::Metadata;
use std::os::unix::fs::MetadataExt;

use sandhill_proto::GitDiscardPlan;
use sha2::{Digest, Sha256};

use super::*;

/// The names as they are: `qc[1].R` is no pattern for `qc1.R`.
pub(super) const LITERAL: &str = "--literal-pathspecs";

/// Files are read to tell whether they changed up to this many bytes in
/// all; after that, their sizes and times say it.
const READ_MAX: u64 = 256 * 1024 * 1024;

/// A file's inode, size and time, by which it is known again.
type Known = Option<(u64, u64, i64, i64)>;

fn known(file: &Metadata) -> Known {
    Some((file.ino(), file.size(), file.mtime(), file.mtime_nsec()))
}

fn known_now(path: &Path) -> Known {
    path.symlink_metadata().ok().as_ref().and_then(known)
}

/// What throwing away the changes to some files finds.
struct Found {
    /// Files that Git knows, put back as they are staged or committed.
    changed: BTreeMap<String, Known>,
    /// Those of `changed` whose place is taken: by a folder, or by a file or
    /// a link where their folder was.
    taken: Vec<String>,
    /// New files, which are deleted: those in a new folder, and what takes
    /// the place of those in `taken`.
    new: BTreeMap<String, Known>,
    /// Differs once any of them has changed.
    seen: String,
}

async fn find(dir: &Path, files: &[String]) -> Result<Found> {
    check_files(files)?;
    if files.is_empty() {
        bail!("name the files to throw away");
    }
    let (status, all) = ("--porcelain=v2", "--untracked-files=all");
    let mut args = vec![LITERAL, "status", status, "-z", all, "--"];
    args.extend(files.iter().map(String::as_str));
    let status = git(dir, &args).await?;
    let mut found = Found {
        changed: BTreeMap::new(),
        taken: Vec::new(),
        new: BTreeMap::new(),
        seen: String::new(),
    };
    // What each would be put back to.
    let mut staged: BTreeMap<String, String> = BTreeMap::new();
    let mut items = status.split('\0');
    while let Some(item) = items.next() {
        let Some((kind, rest)) = item.split_once(' ') else {
            continue;
        };
        let fields = match kind {
            // A repository of its own is left alone, as `git clean` does.
            "?" if rest.ends_with('/') => continue,
            "?" => {
                found.new.insert(rest.to_string(), None);
                continue;
            }
            "1" => 8,
            "2" => {
                // What it was called.
                items.next();
                9
            }
            "u" => 10,
            _ => continue,
        };
        let fields: Vec<&str> = rest.splitn(fields, ' ').collect();
        let [change, submodule, .., path] = fields[..] else {
            continue;
        };
        if change.ends_with('.') {
            continue;
        }
        found.changed.insert(path.to_string(), None);
        // The kind of change, and the staged file's mode and contents.
        let back = match kind {
            "u" => rest.to_string(),
            _ => format!("{} {} {}", &change[1..], fields[3], fields[6]),
        };
        staged.insert(path.to_string(), back);
        if let Some(instead) = instead_of_folder(dir, path) {
            found.new.insert(instead, None);
            found.taken.push(path.to_string());
            continue;
        }
        let now = std::fs::symlink_metadata(dir.join(path));
        if !submodule.starts_with('S') && now.is_ok_and(|now| now.is_dir()) {
            // The file put back takes the folder's place, with all in it.
            let inside = git(dir, &[LITERAL, "ls-files", "-o", "-z", "--", path]).await?;
            let inside = inside.split('\0').filter(|f| !f.is_empty());
            found.new.extend(inside.map(|f| (f.to_string(), None)));
            found.taken.push(path.to_string());
        }
    }
    let dir = dir.to_path_buf();
    let look = move || {
        let mut hash = Sha256::new();
        let mut left = READ_MAX;
        for ((path, known), staged) in found.changed.iter_mut().zip(staged.values()) {
            hash.update(format!("{path}\0{staged}\0"));
            *known = look_at(&dir.join(path), &mut hash, &mut left);
        }
        for (path, known) in &mut found.new {
            hash.update(format!("new {path}\0"));
            *known = look_at(&dir.join(path), &mut hash, &mut left);
        }
        for byte in hash.finalize() {
            let _ = write!(found.seen, "{byte:02x}");
        }
        found
    };
    Ok(tokio::task::spawn_blocking(look).await?)
}

/// What stands where a folder that `path` is in was: a file, or a link.
/// Git deletes it to put the file back.
fn instead_of_folder(dir: &Path, path: &str) -> Option<String> {
    let folders = path.match_indices('/').map(|(end, _)| &path[..end]);
    for folder in folders {
        match dir.join(folder).symlink_metadata() {
            Ok(now) if now.is_dir() => {}
            Ok(_) => return Some(folder.to_string()),
            Err(_) => return None,
        }
    }
    None
}

/// Adds what tells a file from itself changed: its size and times, and what
/// is in it while there are bytes `left` to read.
fn look_at(path: &Path, hash: &mut Sha256, left: &mut u64) -> Known {
    let Ok(file) = path.symlink_metadata() else {
        hash.update("gone\0");
        return None;
    };
    let changed = (file.ctime(), file.ctime_nsec(), file.mode());
    hash.update(format!("{:?} {changed:?}\0", known(&file)));
    if file.is_file() && file.size() <= COUNT_MAX.min(*left) {
        *left -= file.size();
        hash.update(std::fs::read(path).unwrap_or_default());
    }
    known(&file)
}

pub async fn discard_plan(path: &str, files: &[String]) -> Result<GitDiscardPlan> {
    let repo = need_repo(path).await?;
    let found = find(&repo.root, files).await?;
    Ok(GitDiscardPlan {
        changed: found.changed.into_keys().collect(),
        new_files: found.new.len() as u64,
        new_file: match found.new.len() {
            1 => found.new.into_keys().next(),
            _ => None,
        },
        seen: found.seen,
    })
}

/// Throws away the changes to `files` if they are as [`discard_plan`] saw
/// them, and otherwise nothing.
pub(super) async fn discard(dir: &Path, files: &[String], seen: &str) -> Result<GitDone> {
    let found = find(dir, files).await?;
    // Reading them took a moment: each is looked at once more.
    let as_seen = |(path, then): (&String, &Known)| known_now(&dir.join(path)) == *then;
    if found.seen != seen || !found.changed.iter().chain(&found.new).all(as_seen) {
        return Ok(GitDone {
            changed: true,
            ..GitDone::default()
        });
    }
    let is_taken = |path: &&String| found.taken.contains(path);
    let (taken, changed): (Vec<_>, Vec<_>) = found.changed.keys().partition(is_taken);
    let mut output = put_back(dir, &changed).await?;
    let mut emptied: Vec<String> = found.taken.clone();
    emptied.extend(files.iter().filter(|f| f.ends_with('/')).cloned());
    let (root, new) = (dir.to_path_buf(), found.new);
    tokio::task::spawn_blocking(move || delete(&root, &new, &emptied)).await??;
    for folder in &taken {
        if dir.join(folder).is_dir() {
            bail!("{folder} is a folder now, and something is left in it, so it was kept");
        }
    }
    output.push_str(&put_back(dir, &taken).await?);
    Ok(GitDone {
        output,
        ..GitDone::default()
    })
}

async fn put_back(dir: &Path, files: &[&String]) -> Result<String> {
    if files.is_empty() {
        return Ok(String::new());
    }
    let mut args = vec![LITERAL, "checkout", "-q", "--"];
    args.extend(files.iter().map(|f| f.as_str()));
    change(dir, &args, None).await
}

/// Deletes new files, looking at each once more, and then the folders left
/// with nothing in them. `git clean` would delete a folder with whatever
/// had been put into it by then.
fn delete(dir: &Path, new: &BTreeMap<String, Known>, folders: &[String]) -> Result<()> {
    let mut kept = None;
    for (file, then) in new {
        let path = dir.join(file);
        if known_now(&path) != *then {
            kept.get_or_insert(anyhow!("{file} changed just then, so it was kept"));
        } else if let Err(err) = std::fs::remove_file(&path) {
            kept.get_or_insert(anyhow!("could not delete {file}: {err}"));
        }
    }
    if let Some(kept) = kept {
        return Err(kept);
    }
    for folder in folders {
        remove_empty(&dir.join(folder));
    }
    Ok(())
}

/// Removes a folder, and those in it, that have nothing in them. A
/// repository of its own is left alone.
fn remove_empty(folder: &Path) {
    if folder.join(".git").symlink_metadata().is_ok() {
        return;
    }
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            remove_empty(&entry.path());
        }
    }
    let _ = std::fs::remove_dir(folder);
}
