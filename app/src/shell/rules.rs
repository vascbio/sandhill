//! The main window's rules for its open projects and Start pages (stages
//! 2 to 4 of `docs/design/done/welcome-to-main-window-plan.md`), as plain
//! functions over the list of entries, so they are tested on their own.
//!
//! An entry with no folder is a device's Start page: alone while no project
//! is open on its device, else a Start tab after its projects. At most one
//! per device. It never becomes a project: a project opened on its device
//! takes its place in the list.

use std::collections::{BTreeMap, HashMap};

use sandhill_link::LOCAL;

use super::Entry;
use crate::settings::Places;

/// A tab the main window opens with.
#[derive(Clone, Debug, PartialEq)]
pub struct Opening {
    pub host: String,
    /// The project's folder; `None` for the device's Start page.
    pub folder: Option<String>,
    /// A server project reopened while its device's Connect automatically
    /// is off: it connects only when its device is chosen or its Connect
    /// is pressed (question 435).
    pub waiting: bool,
}

impl Opening {
    /// This Mac's Start page.
    pub fn start_page() -> Self {
        Opening {
            host: LOCAL.to_string(),
            folder: None,
            waiting: false,
        }
    }
}

/// What the main window opens with as Sandhill starts, and which of them
/// is in front: the projects `saved` at the last quit, each on its device,
/// in their order, the one in front then in front again; then `folder`
/// (named on the command line, on this Mac), in front. A project on a
/// server that is `blocked` (Sandhill was uninstalled from it, or it is
/// under maintenance) is left out, since connecting would install Sandhill
/// there again; one on a server whose Connect automatically is off comes
/// back waiting (question 435). With none, This Mac's Start page.
pub fn reopen(
    saved: &Places,
    folder: Option<&str>,
    auto: &BTreeMap<String, bool>,
    blocked: impl Fn(&str) -> bool,
) -> (Vec<Opening>, usize) {
    let mut tabs: Vec<Opening> = Vec::new();
    let mut front = None;
    for place in &saved.tabs {
        let server = place.host != LOCAL;
        let twice = tabs
            .iter()
            .any(|t| t.host == place.host && t.folder.as_deref() == Some(place.path.as_str()));
        if twice || place.path.is_empty() || server && blocked(&place.host) {
            continue;
        }
        if saved.current.as_ref() == Some(place) {
            front = Some(tabs.len());
        }
        tabs.push(Opening {
            host: place.host.clone(),
            folder: Some(place.path.clone()),
            waiting: server && !crate::welcome::auto_connect_host(&place.host, auto),
        });
    }
    if let Some(folder) = folder {
        let at = tabs
            .iter()
            .position(|t| t.host == LOCAL && t.folder.as_deref() == Some(folder));
        front = Some(at.unwrap_or_else(|| {
            tabs.push(Opening {
                host: LOCAL.to_string(),
                folder: Some(folder.to_string()),
                waiting: false,
            });
            tabs.len() - 1
        }));
    }
    if tabs.is_empty() {
        return (vec![Opening::start_page()], 0);
    }
    // The one in front at the last quit was left out: the first that
    // connects by itself, else the first.
    let front = front
        .or_else(|| tabs.iter().position(|t| !t.waiting))
        .unwrap_or(0);
    (tabs, front)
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
/// being nothing to close (⌘W does nothing on it). Closing the window
/// closes nothing: it asks the quit question (stage 4).
pub fn closes(entries: &[Entry], id: u64) -> bool {
    let Some(entry) = entries.iter().find(|e| e.id == id) else {
        return false;
    };
    !is_start(entry) || projects_on(entries, &entry.host) > 0
}

/// Entry `id` closed. The list as it becomes, and what comes forward: another
/// project on the same device, else one on another device (question 441),
/// else the device's Start page, made when it has none, so the window is
/// never empty. A closed Start tab gives way to its device's project used
/// last.
pub fn close(
    entries: &[Entry],
    used: &HashMap<u64, u64>,
    id: u64,
    new_id: u64,
) -> (Vec<Entry>, u64) {
    let host = entries
        .iter()
        .find(|e| e.id == id)
        .map(|e| e.host.clone())
        .unwrap_or_else(|| LOCAL.to_string());
    let list: Vec<Entry> = entries.iter().filter(|e| e.id != id).cloned().collect();
    if let Some(next) =
        last_used(&list, used, Some(&host), true).or_else(|| last_used(&list, used, None, true))
    {
        return (list, next);
    }
    start(&list, &host, new_id)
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
    fn closing_brings_forward_a_project_then_the_start_page() {
        let used: HashMap<u64, u64> = [(1, 1), (2, 2), (3, 3), (4, 4)].into();
        let list = [
            entry(1, "local", Some("/a")),
            entry(2, "lab", Some("/b")),
            entry(3, "local", Some("/c")),
            entry(4, "local", None),
        ];
        // A Start tab closes back to its device's project used last.
        assert!(closes(&list, 4));
        assert_eq!(close(&list, &used, 4, 9).1, 3);
        // A project: another on its device first.
        let (after, next) = close(&list, &used, 3, 9);
        assert_eq!((ids(&after), next), (vec![1, 2, 4], 1));
        // The last on This Mac: one on another device (question 441).
        let (after, next) = close(
            &[entry(1, "local", Some("/a")), entry(2, "lab", Some("/b"))],
            &used,
            1,
            9,
        );
        assert_eq!((ids(&after), next), (vec![2], 2));
        // The very last: its device's Start page; the window is never
        // empty.
        let (after, next) = close(&[entry(2, "lab", Some("/b"))], &used, 2, 9);
        assert_eq!((after, next), (vec![entry(9, "lab", None)], 9));
        // A Start page alone on its device stays.
        let alone = [entry(1, "lab", Some("/b")), entry(5, "local", None)];
        assert!(!closes(&alone, 5));
        assert!(!closes(&[entry(5, "local", None)], 5));
    }

    fn place(host: &str, path: &str) -> crate::settings::Place {
        crate::settings::Place {
            host: host.into(),
            path: path.into(),
        }
    }

    fn tab(host: &str, folder: &str, waiting: bool) -> Opening {
        Opening {
            host: host.into(),
            folder: Some(folder.into()),
            waiting,
        }
    }

    #[test]
    fn the_last_quits_projects_reopen_but_not_on_a_server_left_alone() {
        // This Mac, lab (Connect automatically on), cluster (Sandhill was
        // uninstalled from it, or it is under maintenance) and hpc
        // (Connect automatically off); lab's project was in front.
        let saved = Places {
            tabs: vec![
                place("local", "/a"),
                place("cluster", "/c"),
                place("lab", "/b"),
                place("hpc", "/h"),
                place("local", "/a"),
            ],
            current: Some(place("lab", "/b")),
        };
        let auto: BTreeMap<String, bool> = [("hpc".to_string(), false)].into();
        let blocked = |h: &str| h == "cluster";
        let (tabs, front) = reopen(&saved, None, &auto, blocked);
        assert_eq!(
            tabs,
            [
                tab("local", "/a", false),
                tab("lab", "/b", false),
                tab("hpc", "/h", true),
            ]
        );
        assert_eq!(front, 1);
        // This Mac is never left out, even when "blocked".
        let (tabs, _) = reopen(&saved, None, &auto, |_| true);
        assert_eq!(tabs, [tab("local", "/a", false)]);
    }

    #[test]
    fn the_folder_named_comes_in_front_and_nothing_gives_the_start_page() {
        let saved = Places {
            tabs: vec![place("local", "/a"), place("hpc", "/h")],
            current: Some(place("hpc", "/h")),
        };
        let auto: BTreeMap<String, bool> = [("hpc".to_string(), false)].into();
        let never = |_: &str| false;
        // A new folder goes last, in front.
        let (tabs, front) = reopen(&saved, Some("/n"), &auto, never);
        assert_eq!(tabs.len(), 3);
        assert_eq!((&tabs[2], front), (&tab("local", "/n", false), 2));
        // One already reopened comes in front, once.
        let (tabs, front) = reopen(&saved, Some("/a"), &auto, never);
        assert_eq!((tabs.len(), front), (2, 0));
        // The one in front at quit, waiting, stays in front, waiting.
        assert_eq!(reopen(&saved, None, &auto, never).1, 1);
        // The one in front at quit left out: the first that connects.
        let (_, front) = reopen(
            &Places {
                tabs: vec![
                    place("hpc", "/h"),
                    place("local", "/a"),
                    place("cluster", "/c"),
                ],
                current: Some(place("cluster", "/c")),
            },
            None,
            &auto,
            |h| h == "cluster",
        );
        assert_eq!(front, 1);
        // Nothing saved (a quit with nothing open), or only left out:
        // This Mac's Start page.
        let start = (vec![Opening::start_page()], 0);
        assert_eq!(reopen(&Places::default(), None, &auto, never), start);
        let gone = Places {
            tabs: vec![place("cluster", "/c")],
            current: None,
        };
        assert_eq!(reopen(&gone, None, &auto, |h| h == "cluster"), start);
    }
}
