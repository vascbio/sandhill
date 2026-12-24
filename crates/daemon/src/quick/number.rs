//! The number an analysis keeps in its folder (Juanjose, 2026-12-23,
//! `docs/design/guide-background-plan.md`). A step, an agent's card and the
//! Guide's R go on in the background, where a path alone can come to mean
//! something else: the folder is renamed or moved, or deleted and an
//! analysis made anew under its name. Where path and number don't both
//! match, nothing is written.
//!
//! A copy of a project (Finder's Duplicate) has the number too, and its own
//! path. An older Sandhill neither makes the number nor minds it, and what
//! it left without one is known by its path, as before.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use anyhow::Result;
use sandhill_proto::GUIDED_RECORD;

use super::guided;
use crate::files::write_atomic;
use crate::projects::settings;

const FILE: &str = ".sandhill/analysis-number";
const NAME: &str = "analysis-number";

/// What is at the path that something was started for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum There {
    Same,
    /// Nothing, or a disk that can't be read now: it may come back.
    Gone,
    /// Another analysis.
    Another,
}

/// The number of the analysis in `project`, made if it has none; `None`
/// where nothing can be written, and for an explored table.
pub(crate) fn of(project: &Path) -> Option<String> {
    if !project.join(GUIDED_RECORD).is_file() {
        return None;
    }
    // One that is there needs no turn with the record, which a step that
    // starts may not wait for.
    if let Ok(Some(number)) = read(project) {
        return Some(number);
    }
    let made = || -> Result<String> {
        let _lock = guided::record_lock(project)?;
        if let Some(number) = read(project)? {
            return Ok(number);
        }
        let number = uuid::Uuid::new_v4().simple().to_string();
        write_atomic(&project.join(FILE), number.as_bytes())?;
        settings::ignore(project, NAME)?;
        Ok(number)
    };
    made()
        .inspect_err(|err| tracing::warn!("{} has no number: {err:#}", project.display()))
        .ok()
}

/// The number that is there.
pub(crate) fn read(project: &Path) -> Result<Option<String>> {
    match fs::read_to_string(project.join(FILE)) {
        Ok(number) => Ok(Some(number.trim().to_owned()).filter(|number| !number.is_empty())),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err.into()),
    }
}

/// Whether the analysis with `number` is still in `project`.
pub(crate) fn there(project: &Path, number: Option<&str>) -> There {
    if !project.join(".sandhill").is_dir() {
        return There::Gone;
    }
    match (number, read(project)) {
        (None, _) => There::Same,
        (Some(_), Err(_)) => There::Gone,
        (Some(number), Ok(now)) if now.as_deref() == Some(number) => There::Same,
        (Some(_), Ok(_)) => There::Another,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_and_a_number_make_an_analysis() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("Blood");
        let made = |at: &Path| {
            fs::create_dir_all(at.join(".sandhill")).unwrap();
            fs::write(at.join(GUIDED_RECORD), "{}").unwrap();
        };
        assert_eq!(of(&project), None, "no analysis, no number");
        made(&project);
        let number = of(&project).unwrap();
        let mine = Some(number.as_str());
        assert_eq!(of(&project).as_deref(), mine, "it keeps it");
        assert_eq!(there(&project, mine), There::Same);
        let ignored = fs::read_to_string(project.join(".sandhill/.gitignore")).unwrap();
        assert!(ignored.lines().any(|line| line == NAME), "{ignored}");

        // Moved away, and an analysis made anew under its name.
        let moved = dir.path().join("Blood, donor 1");
        fs::rename(&project, &moved).unwrap();
        assert_eq!(there(&project, mine), There::Gone);
        assert_eq!(read(&moved).unwrap().as_deref(), mine);
        fs::create_dir(&project).unwrap();
        assert_eq!(there(&project, mine), There::Gone, "only a folder");
        made(&project);
        assert_eq!(there(&project, mine), There::Another);
        assert_ne!(of(&project).as_deref(), mine);
        assert_eq!(there(&project, mine), There::Another);
        // What an older Sandhill started had none.
        assert_eq!(there(&project, None), There::Same);
    }
}
