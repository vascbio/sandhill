//! One name for each folder, however it is reached: `~/data` may be a link
//! to a data disk, and a project opened once by it and once by the disk's
//! own path is still one project, with one run at a time, one R and one
//! place in Recent (`docs/design/done/guide-background-plan.md`, "Old results
//! stay whole"). The name is the path that it was opened by first, so that
//! nothing kept under it before is lost.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

static NAMES: LazyLock<Mutex<Names>> = LazyLock::new(Mutex::default);

#[derive(Default)]
struct Names {
    /// By where the folder really is.
    by_folder: HashMap<PathBuf, String>,
    /// By each other path it was reached by: a folder that has been moved
    /// away can't be asked any more.
    others: HashMap<String, String>,
}

/// The name of the folder at `path`. A disk that doesn't answer keeps only
/// the one who asks for it waiting.
fn named(names: &Mutex<Names>, path: String) -> String {
    let Ok(folder) = Path::new(&path).canonicalize() else {
        return names.lock().unwrap().known(path);
    };
    let name = names.lock().unwrap().by_folder.get(&folder).cloned();
    // A link that leads elsewhere now names that folder.
    let still = name.as_ref().is_some_and(|name| {
        *name == path || Path::new(name).canonicalize().is_ok_and(|at| at == folder)
    });
    let mut names = names.lock().unwrap();
    let now = names.by_folder.get(&folder).cloned();
    let name = match now {
        // The second: somebody else has just named it.
        Some(now) if still || Some(&now) != name.as_ref() => now,
        _ => path.clone(),
    };
    if name == path {
        names.others.remove(&path);
    } else {
        names.others.insert(path, name.clone());
    }
    names.by_folder.insert(folder, name.clone());
    name
}

impl Names {
    fn known(&self, path: String) -> String {
        self.others.get(&path).cloned().unwrap_or(path)
    }
}

/// The name of the folder at `path`, which is absolute and clean.
pub(super) fn of(path: String) -> String {
    named(&NAMES, path)
}

/// The same without looking at the disk: of one that [`of`] has named.
pub(super) fn known(path: String) -> String {
    NAMES.lock().unwrap().known(path)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    #[test]
    fn a_folder_has_one_name_by_whichever_path() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let text = |name: &str| root.join(name).to_string_lossy().into_owned();
        std::fs::create_dir_all(root.join("disk/Blood")).unwrap();
        std::fs::create_dir_all(root.join("other/Blood")).unwrap();
        symlink(root.join("disk"), root.join("data")).unwrap();
        let names = Mutex::new(Names::default());
        // By the link first: what is kept under it stays there.
        assert_eq!(named(&names, text("data/Blood")), text("data/Blood"));
        assert_eq!(named(&names, text("disk/Blood")), text("data/Blood"));
        assert_eq!(named(&names, text("other/Blood")), text("other/Blood"));
        // The folder is renamed: both paths still mean the one that is gone.
        std::fs::rename(root.join("disk/Blood"), root.join("disk/Donor 1")).unwrap();
        for path in ["data/Blood", "disk/Blood"] {
            assert_eq!(named(&names, text(path)), text("data/Blood"));
        }
        assert_eq!(named(&names, text("disk/Donor 1")), text("disk/Donor 1"));
        assert_eq!(named(&names, text("data/Donor 1")), text("disk/Donor 1"));
        // The link leads to another disk.
        std::fs::rename(root.join("disk/Donor 1"), root.join("disk/Blood")).unwrap();
        std::fs::remove_file(root.join("data")).unwrap();
        symlink(root.join("other"), root.join("data")).unwrap();
        assert_eq!(named(&names, text("disk/Blood")), text("disk/Blood"));
        assert_eq!(named(&names, text("data/Blood")), text("other/Blood"));
        // A folder that never was has the path it is asked by.
        assert_eq!(named(&names, text("nowhere")), text("nowhere"));
    }
}
