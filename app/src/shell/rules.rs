//! The main window's rules for its open projects, as plain functions over
//! the list of entries, so they are tested on their own. Every entry is a
//! project: with none, the window closes and Welcome comes back (stages 3
//! and 4 of `docs/design/done/welcome-back-plan.md`).

use std::collections::HashMap;

use sandhill_link::LOCAL;

use super::Entry;
use crate::settings::Places;

/// A project the main window opens with.
#[derive(Clone, Debug, PartialEq)]
pub struct Opening {
    pub host: String,
    pub folder: String,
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

/// The project on `host` (any, when `None`) used last.
pub fn last_used(entries: &[Entry], used: &HashMap<u64, u64>, host: Option<&str>) -> Option<u64> {
    entries
        .iter()
        .filter(|e| host.is_none_or(|h| e.host == h))
        .max_by_key(|e| used.get(&e.id).copied().unwrap_or(0))
        .map(|e| e.id)
}

/// A project opened: the one open already (found by `opened`), else it
/// goes last. The list as it becomes, and the entry to bring forward.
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
    let mut list = entries.to_vec();
    list.push(Entry {
        id: new_id,
        host: host.to_string(),
        folder: folder.to_string(),
    });
    (list, new_id)
}

/// The projects, in the window's order: what closing the window closes one
/// by one.
pub fn projects(entries: &[Entry]) -> Vec<u64> {
    entries.iter().map(|e| e.id).collect()
}

/// Project `id` closed. The list as it becomes, and what comes forward:
/// another project on the same device, else one on another device
/// (question 441). `None` when no project is left: the main window closes
/// and Welcome comes back (stage 3 of `docs/design/done/welcome-back-plan.md`).
pub fn close(entries: &[Entry], used: &HashMap<u64, u64>, id: u64) -> (Vec<Entry>, Option<u64>) {
    let host = entries
        .iter()
        .find(|e| e.id == id)
        .map(|e| e.host.clone())
        .unwrap_or_else(|| LOCAL.to_string());
    let list: Vec<Entry> = entries.iter().filter(|e| e.id != id).cloned().collect();
    let next = last_used(&list, used, Some(&host)).or_else(|| last_used(&list, used, None));
    (list, next)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: u64, host: &str, folder: &str) -> Entry {
        Entry {
            id,
            host: host.into(),
            folder: folder.into(),
        }
    }

    fn ids(list: &[Entry]) -> Vec<u64> {
        list.iter().map(|e| e.id).collect()
    }

    #[test]
    fn a_project_opens_last_or_comes_forward() {
        let list = [entry(1, "local", "/a"), entry(3, "lab", "/c")];
        let by_folder = |f: &'static str| move |e: &Entry| e.folder == f;
        let (after, front) = open(&list, "local", "/b", by_folder("/b"), 9);
        assert_eq!((ids(&after), front), (vec![1, 3, 9], 9));
        assert_eq!(after[2].folder, "/b");
        // Open already: it comes forward, nothing changes.
        let (after, front) = open(&list, "local", "/a", by_folder("/a"), 9);
        assert_eq!((ids(&after), front), (vec![1, 3], 1));
        // The same folder on another device is another project.
        let (after, front) = open(&list, "lab", "/a", by_folder("/a"), 9);
        assert_eq!((ids(&after), front), (vec![1, 3, 9], 9));
    }

    #[test]
    fn a_device_brings_back_its_project_used_last() {
        let list = [
            entry(1, "local", "/a"),
            entry(2, "lab", "/b"),
            entry(3, "lab", "/c"),
        ];
        let used = [(1, 5), (2, 1), (3, 3)].into();
        assert_eq!(last_used(&list, &used, Some("lab")), Some(3));
        assert_eq!(last_used(&list, &used, None), Some(1));
        assert_eq!(last_used(&list, &used, Some("cluster")), None);
    }

    #[test]
    fn closing_brings_forward_a_project_else_the_window_closes() {
        let used: HashMap<u64, u64> = [(1, 1), (2, 2), (3, 3)].into();
        let list = [
            entry(1, "local", "/a"),
            entry(2, "lab", "/b"),
            entry(3, "local", "/c"),
        ];
        // Another on its device first.
        let (after, next) = close(&list, &used, 3);
        assert_eq!((ids(&after), next), (vec![1, 2], Some(1)));
        // The last on This Mac: one on another device (question 441).
        let (after, next) = close(&[entry(1, "local", "/a"), entry(2, "lab", "/b")], &used, 1);
        assert_eq!((ids(&after), next), (vec![2], Some(2)));
        // The very last: nothing comes forward; the window closes and
        // Welcome comes back.
        let (after, next) = close(&[entry(2, "lab", "/b")], &used, 2);
        assert_eq!((after, next), (vec![], None));
        // Closing the window closes them all, in order.
        assert_eq!(projects(&list), [1, 2, 3]);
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
