//! Throwing away the changes to files: what that does now, for the question
//! asked before it.

use std::collections::BTreeSet;

use sandhill_proto::GitDiscardPlan;

use super::*;

/// The names as they are: `qc[1].R` is no pattern for `qc1.R`.
pub(super) const LITERAL: &str = "--literal-pathspecs";

/// What throwing away the changes to some files finds.
struct Found {
    /// Files that Git knows, put back as they are staged or committed.
    changed: Vec<String>,
    /// New files, which are deleted: those in a new folder, and those in a
    /// folder that stands where a file of `changed` was.
    new: BTreeSet<String>,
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
        changed: Vec::new(),
        new: BTreeSet::new(),
    };
    let mut items = status.split('\0');
    while let Some(item) = items.next() {
        let Some((kind, rest)) = item.split_once(' ') else {
            continue;
        };
        let fields = match kind {
            // A repository of its own is left alone, as `git clean` does.
            "?" if rest.ends_with('/') => continue,
            "?" => {
                found.new.insert(rest.to_string());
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
        found.changed.push(path.to_string());
        let now = std::fs::symlink_metadata(dir.join(path));
        if !submodule.starts_with('S') && now.is_ok_and(|now| now.is_dir()) {
            // The file put back takes the folder's place, with all in it.
            let inside = git(dir, &[LITERAL, "ls-files", "-o", "-z", "--", path]).await?;
            let inside = inside.split('\0').filter(|f| !f.is_empty());
            found.new.extend(inside.map(str::to_string));
        }
    }
    Ok(found)
}

pub async fn discard_plan(path: &str, files: &[String]) -> Result<GitDiscardPlan> {
    let repo = need_repo(path).await?;
    let found = find(&repo.root, files).await?;
    Ok(GitDiscardPlan {
        changed: found.changed,
        new_files: found.new.len() as u64,
        new_file: found.new.first().filter(|_| found.new.len() == 1).cloned(),
    })
}
