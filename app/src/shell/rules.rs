//! The main window's rules for its open projects and Start pages (stages
//! 2 to 4 of `docs/design/done/welcome-to-main-window-plan.md`), as plain
//! functions over the list of entries, so they are tested on their own.
//!
//! An entry with no folder is a device's Start page: alone while no project
//! is open on its device, else a Start tab after its projects. At most one
//! per device. It never becomes a project: a project opened on its device
//! takes its place in the list.

use std::collections::HashMap;

use sandhill_link::LOCAL;

use super::Entry;
use crate::settings::Places;

/// A tab the main window opens with.
#[derive(Clone, Debug, PartialEq)]
pub struct Opening {
    pub host: String,
    /// The project's folder; `None` for the device's Start page.
    pub folder: Option<String>,
}

impl Opening {
    /// This Mac's Start page.
    pub fn start_page() -> Self {
        Opening {
            host: LOCAL.to_string(),
            folder: None,
        }
    }
}

/// The projects `saved` at the last quit on a server that is `blocked`
/// (Sandhill was uninstalled from it, or it is under maintenance): kept in
/// the saved list, first in Recent, until one opens (question 445). This
/// Mac never is.
pub fn left_out(saved: &Places, blocked: impl Fn(&str) -> bool) -> Vec<crate::settings::Place> {
    saved
        .tabs
        .iter()
        .filter(|p| p.host != LOCAL && blocked(&p.host))
        .cloned()
        .collect()
}

/// Whether `e` is a Start page (or tab).
pub fn is_start(e: &Entry) -> bool {
    e.folder.is_none()
}

/// The device's Start entry, if it has one.
pub fn start_on(entries: &[Entry], host: &str) -> Option<u64> {
    entries
        .iter()
        .find(|e| e.host == host && is_start(e))
        .map(|e| e.id)
}

/// How many projects (not Start pages) are open on `host`.
pub fn projects_on(entries: &[Entry], host: &str) -> usize {
    entries
        .iter()
        .filter(|e| e.host == host && !is_start(e))
        .count()
}

/// The entry on `host` (any, when `None`) used last, among projects only
/// when `projects`.
pub fn last_used(
    entries: &[Entry],
    used: &HashMap<u64, u64>,
    host: Option<&str>,
    projects: bool,
) -> Option<u64> {
    entries
        .iter()
        .filter(|e| host.is_none_or(|h| e.host == h) && !(projects && is_start(e)))
        .max_by_key(|e| used.get(&e.id).copied().unwrap_or(0))
        .map(|e| e.id)
}

/// A project opened: the one open already (found by `opened`), else the
/// device's Start page takes its place, else it goes last. The list as it
/// becomes, and the entry to bring forward.
pub fn open(
    entries: &[Entry],
    host: &str,
    folder: &str,
    opened: impl Fn(&Entry) -> bool,
    new_id: u64,
) -> (Vec<Entry>, u64) {
    if let Some(e) = entries.iter().find(|e| e.host == host && opened(e)) {
        return (entries.to_vec(), e.id);
    }
    let project = Entry {
        id: new_id,
        host: host.to_string(),
        folder: Some(folder.to_string()),
    };
    let mut list = entries.to_vec();
    match start_on(entries, host).and_then(|id| list.iter().position(|e| e.id == id)) {
        Some(at) => list[at] = project,
        None => list.push(project),
    }
    (list, new_id)
}

/// Start an Analysis… (the `+` list) or a device chosen with nothing open:
/// the device's Start page, made after its projects when it has none.
pub fn start(entries: &[Entry], host: &str, new_id: u64) -> (Vec<Entry>, u64) {
    if let Some(id) = start_on(entries, host) {
        return (entries.to_vec(), id);
    }
    let mut list = entries.to_vec();
    list.push(Entry {
        id: new_id,
        host: host.to_string(),
        folder: None,
    });
    (list, new_id)
}

/// A device chosen in the This Mac menu: its entry used last, else its
/// Start page.
pub fn choose_device(
    entries: &[Entry],
    used: &HashMap<u64, u64>,
    host: &str,
    new_id: u64,
) -> (Vec<Entry>, u64) {
    match last_used(entries, used, Some(host), false) {
        Some(id) => (entries.to_vec(), id),
        None => start(entries, host, new_id),
    }
}

/// Whether entry `id` closes: a Start page alone on its device stays, there
/// being nothing to close (⌘W does nothing on it); it goes with the window.
pub fn closes(entries: &[Entry], id: u64) -> bool {
    let Some(entry) = entries.iter().find(|e| e.id == id) else {
        return false;
    };
    !is_start(entry) || projects_on(entries, &entry.host) > 0
}

/// The projects, not Start pages, in the window's order: what closing the
/// window closes one by one.
pub fn projects(entries: &[Entry]) -> Vec<u64> {
    entries
        .iter()
        .filter(|e| !is_start(e))
        .map(|e| e.id)
        .collect()
}

/// Entry `id` closed. The list as it becomes, and what comes forward:
/// another project on the same device, else one on another device
/// (question 441); a closed Start tab gives way to its device's project
/// used last. `None` when no project is left: the main window closes, any
/// Start page with it, and Welcome comes back (stage 3 of
/// `docs/design/welcome-back-plan.md`).
pub fn close(entries: &[Entry], used: &HashMap<u64, u64>, id: u64) -> (Vec<Entry>, Option<u64>) {
    let host = entries
        .iter()
        .find(|e| e.id == id)
        .map(|e| e.host.clone())
        .unwrap_or_else(|| LOCAL.to_string());
    let list: Vec<Entry> = entries.iter().filter(|e| e.id != id).cloned().collect();
    let next =
        last_used(&list, used, Some(&host), true).or_else(|| last_used(&list, used, None, true));
    (list, next)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: u64, host: &str, folder: Option<&str>) -> Entry {
        Entry {
            id,
            host: host.into(),
            folder: folder.map(str::to_string),
        }
    }

    fn ids(list: &[Entry]) -> Vec<u64> {
        list.iter().map(|e| e.id).collect()
    }

    #[test]
    fn a_project_takes_its_devices_start_page_in_place() {
        let list = [
            entry(1, "local", Some("/a")),
            entry(2, "local", None),
            entry(3, "lab", None),
        ];
        let by_folder = |f: &'static str| move |e: &Entry| e.folder.as_deref() == Some(f);
        // On This Mac: the Start tab becomes the project, where it was.
        let (after, front) = open(&list, "local", "/b", by_folder("/b"), 9);
        assert_eq!(ids(&after), [1, 9, 3]);
        assert_eq!(front, 9);
        assert_eq!(after[1].folder.as_deref(), Some("/b"));
        // Open already: it comes forward, nothing changes.
        let (after, front) = open(&list, "local", "/a", by_folder("/a"), 9);
        assert_eq!((ids(&after), front), (vec![1, 2, 3], 1));
        // A device without a Start page: the project goes last.
        let (after, front) = open(&list[..1], "lab", "/x", by_folder("/x"), 9);
        assert_eq!((ids(&after), front), (vec![1, 9], 9));
    }

    #[test]
    fn one_start_tab_per_device_after_its_projects() {
        let list = [entry(1, "local", Some("/a")), entry(2, "lab", Some("/b"))];
        let (after, tab) = start(&list, "local", 7);
        assert_eq!((ids(&after), tab), (vec![1, 2, 7], 7));
        // Again: the same tab, none added.
        let (again, same) = start(&after, "local", 8);
        assert_eq!((ids(&again), same), (vec![1, 2, 7], 7));
        // Another device has its own.
        let (lab, other) = start(&after, "lab", 8);
        assert_eq!((ids(&lab), other), (vec![1, 2, 7, 8], 8));
    }

    #[test]
    fn choosing_a_device_brings_back_its_last_or_its_start_page() {
        let list = [
            entry(1, "local", Some("/a")),
            entry(2, "lab", Some("/b")),
            entry(3, "lab", Some("/c")),
        ];
        let used = [(1, 5), (2, 1), (3, 3)].into();
        assert_eq!(choose_device(&list, &used, "lab", 9).1, 3);
        // Nothing open on cluster: its Start page, made then.
        let (after, front) = choose_device(&list, &used, "cluster", 9);
        assert_eq!(front, 9);
        assert_eq!(after.last(), Some(&entry(9, "cluster", None)));
    }

    #[test]
    fn closing_brings_forward_a_project_else_the_window_closes() {
        let used: HashMap<u64, u64> = [(1, 1), (2, 2), (3, 3), (4, 4)].into();
        let list = [
            entry(1, "local", Some("/a")),
            entry(2, "lab", Some("/b")),
            entry(3, "local", Some("/c")),
            entry(4, "local", None),
        ];
        // A Start tab closes back to its device's project used last.
        assert!(closes(&list, 4));
        assert_eq!(close(&list, &used, 4).1, Some(3));
        // A project: another on its device first.
        let (after, next) = close(&list, &used, 3);
        assert_eq!((ids(&after), next), (vec![1, 2, 4], Some(1)));
        // The last on This Mac: one on another device (question 441).
        let (after, next) = close(
            &[entry(1, "local", Some("/a")), entry(2, "lab", Some("/b"))],
            &used,
            1,
        );
        assert_eq!((ids(&after), next), (vec![2], Some(2)));
        // The very last project: nothing comes forward, a Start tab left
        // or not; the window closes and Welcome comes back.
        let (after, next) = close(&[entry(2, "lab", Some("/b"))], &used, 2);
        assert_eq!((after, next), (vec![], None));
        let with_tab = [entry(2, "lab", Some("/b")), entry(4, "local", None)];
        assert_eq!(close(&with_tab, &used, 2).1, None);
        // A Start page alone on its device stays; it goes with the window.
        let alone = [entry(1, "lab", Some("/b")), entry(5, "local", None)];
        assert!(!closes(&alone, 5));
        assert!(!closes(&[entry(5, "local", None)], 5));
        // Closing the window closes the projects, in order, not the Start
        // pages.
        assert_eq!(projects(&list), [1, 2, 3]);
        assert!(projects(&[entry(5, "local", None)]).is_empty());
    }

    fn place(host: &str, path: &str) -> crate::settings::Place {
        crate::settings::Place {
            host: host.into(),
            path: path.into(),
        }
    }

    #[test]
    fn last_times_projects_on_a_server_left_alone_stay_saved() {
        // This Mac, lab, and cluster (Sandhill was uninstalled from it, or
        // it is under maintenance).
        let saved = Places {
            tabs: vec![
                place("local", "/a"),
                place("cluster", "/c"),
                place("lab", "/b"),
            ],
            current: Some(place("lab", "/b")),
        };
        assert_eq!(
            left_out(&saved, |h| h == "cluster"),
            [place("cluster", "/c")]
        );
        // This Mac never is, even when "blocked"; nothing saved, nothing.
        assert_eq!(left_out(&saved, |_| true).len(), 2);
        assert!(left_out(&Places::default(), |_| true).is_empty());
    }
}
