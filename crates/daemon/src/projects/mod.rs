//! Projects: folders the app opens as a unit, like an RStudio project.
//!
//! The daemon remembers which folders were opened, and when, and keeps each
//! project's personal state (open tabs and the like) in its journal rather
//! than in the folder, so opening a shared repository leaves no trace in it.
//! Settings to share with collaborators go in `.sandhill/project.toml`
//! (see [`settings`]).

pub mod envfiles;
pub mod environments;
mod names;
pub mod notes;
pub mod settings;
pub mod trust;

use std::path::{Component, Path, PathBuf};

use anyhow::{Result, bail};
use sandhill_proto::{ProjectInfo, ProjectSettings, ProjectSetup};
use serde_json::Value;

use crate::files;
use crate::journal::Journal;
use crate::kernelspecs::{self, Search};

/// How many projects `list_recent_projects` returns.
const RECENT_LIMIT: usize = 50;

/// The form a project path is stored and compared in: absolute, `~`
/// expanded, without `.` components or a trailing slash, and the same by
/// whichever path the folder is reached ([`names`]).
pub fn normalize(path: &str) -> Result<String> {
    Ok(names::of(written(path)?))
}

/// What the daemon wrote down goes by the name that `path` has now, without
/// a look at the disk, which may not answer as the daemon starts.
pub(crate) fn known(path: &str) -> String {
    names::known(path.to_owned())
}

fn written(path: &str) -> Result<String> {
    let resolved = files::resolve(path)?;
    let clean: PathBuf = resolved
        .components()
        .filter(|c| !matches!(c, Component::CurDir))
        .collect();
    Ok(clean.to_string_lossy().into_owned())
}

pub fn open(journal: &Journal, path: &str) -> Result<ProjectInfo> {
    let path = normalize(path)?;
    if !Path::new(&path).is_dir() {
        bail!("{path} is not a folder");
    }
    let state = journal.open_project(&path)?;
    let mut info = info(&path, crate::journal::now_ms());
    info.state = state;
    info.trusted = trust::is_trusted(journal, &path)?;
    let real = trust::real(&path).to_string_lossy().into_owned();
    info.real_path = (real != path).then_some(real);
    Ok(info)
}

pub fn recent(journal: &Journal) -> Result<Vec<ProjectInfo>> {
    journal
        .recent_projects()?
        .into_iter()
        // One that was also opened by another path is there by its name.
        .filter(|(path, _)| names::of(path.clone()) == *path)
        .take(RECENT_LIMIT)
        .map(|(path, opened_ms)| {
            let mut info = info(&path, opened_ms);
            info.trusted = trust::is_trusted(journal, &path)?;
            Ok(info)
        })
        .collect()
}

/// A project's settings, what its files point to, and so the kernel each
/// language runs in.
pub fn setup(root: &Path) -> ProjectSetup {
    setup_scoped(root, None)
}

pub(crate) fn setup_scoped(root: &Path, own: Option<PathBuf>) -> ProjectSetup {
    let (settings, saved, problem) = match settings::read(root) {
        Ok(Some(settings)) => (settings, true, None),
        Ok(None) => (ProjectSettings::default(), false, None),
        Err(err) => (
            ProjectSettings::default(),
            settings::file(root).exists(),
            Some(format!("{err:#}")),
        ),
    };
    let in_own = own.is_some();
    let search = Search::from_env().in_project(Some(root)).in_own(own);
    let kernels = kernelspecs::list(&search);
    let found = environments::find(root, &kernels, &search);
    let kernel = |language: &str, chosen: &Option<String>| {
        chosen.clone().or_else(|| {
            if in_own {
                return kernels
                    .iter()
                    .find(|k| k.language.to_ascii_lowercase().starts_with(language))
                    .map(|k| k.name.clone());
            }
            found
                .iter()
                .filter(|f| f.language == language)
                .find_map(|f| f.kernel.clone())
        })
    };
    ProjectSetup {
        r: kernel("r", &settings.r),
        python: kernel("python", &settings.python),
        settings,
        saved,
        problem,
        found,
    }
}

/// The variables of the project's env files, which its kernels start with.
pub fn kernel_env(root: &Path) -> Vec<(String, String)> {
    let files = settings::read(root)
        .ok()
        .flatten()
        .unwrap_or_default()
        .env_files;
    envfiles::load(root, &files)
}

fn info(path: &str, opened_ms: i64) -> ProjectInfo {
    let p = Path::new(path);
    ProjectInfo {
        path: path.to_string(),
        real_path: None,
        name: p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string()),
        opened_ms,
        exists: p.is_dir(),
        state: Value::Null,
        trusted: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_compared_in_one_form() {
        assert_eq!(normalize("/data/proj/").unwrap(), "/data/proj");
        assert_eq!(normalize("/data/./proj").unwrap(), "/data/proj");
        assert_eq!(normalize("/").unwrap(), "/");
        assert!(normalize("proj").is_err());
    }

    #[test]
    fn a_folder_opened_through_a_link_says_where_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let (folder, link) = (root.join("disk/project"), root.join("project"));
        std::fs::create_dir_all(&folder).unwrap();
        std::os::unix::fs::symlink(&folder, &link).unwrap();
        let blobs = crate::blobs::BlobStore::new(root.join("blobs"));
        let journal = Journal::open(&root.join("j.sqlite"), blobs).unwrap();
        let open = |path: &Path| open(&journal, path.to_str().unwrap()).unwrap();
        let linked = open(&link);
        assert_eq!(Path::new(&linked.path), link);
        assert_eq!(linked.real_path.as_deref(), folder.to_str());
        assert_eq!(open(folder.parent().unwrap()).real_path, None);
    }
}
