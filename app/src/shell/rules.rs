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

/// What a project has going on as it is asked to close (Juanjose,
/// 2026-12-23, `docs/design/done/guide-background-plan.md`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Closing {
    /// Files not saved yet.
    pub unsaved: usize,
    /// What runs for its Guide or explored table, and whether it goes on
    /// or stops, in words (`AtWork::closing`).
    pub runs: Option<String>,
    /// Kernels that closing leaves running: all but the Guide's or explored
    /// table's own, unless you or an agent used that one too.
    pub kernels: usize,
    /// The Guide's own is one of `kernels`.
    pub own_stays: bool,
    /// An explored table's working copy, whose kernels all end with it.
    pub scratch: bool,
}

/// "Close PBMC?": its words, and what its buttons say.
#[derive(Clone, Debug, PartialEq)]
pub struct CloseQuestion {
    pub detail: String,
    pub keep: &'static str,
    /// The button that also stops the kernels that would go on.
    pub stop: Option<&'static str>,
}

impl Closing {
    /// `None`: nothing to say, and the project closes.
    pub fn question(&self) -> Option<CloseQuestion> {
        let files = match self.unsaved {
            0 => None,
            1 => Some("1 unsaved file will be saved.".to_string()),
            n => Some(format!("{n} unsaved files will be saved.")),
        };
        let other = if self.runs.is_some() && !self.own_stays {
            "other "
        } else {
            ""
        };
        let kernels = match self.kernels {
            0 => None,
            1 => Some(format!("1 {other}kernel is running.")),
            n => Some(format!("{n} {other}kernels are running.")),
        };
        let ends = (self.scratch && kernels.is_some()).then(|| {
            let what = if self.kernels == 1 { "it" } else { "them" };
            format!("Closing stops {what}.")
        });
        let said: Vec<String> = [files, self.runs.clone(), kernels, ends]
            .into_iter()
            .flatten()
            .collect();
        if said.is_empty() {
            return None;
        }
        let (keep, stop) = if self.unsaved > 0 {
            ("Save and Close", "Save, Stop Kernels and Close")
        } else {
            ("Close", "Stop Kernels and Close")
        };
        let can_stop = !self.scratch && (self.kernels > 0 || self.runs.is_some());
        Some(CloseQuestion {
            detail: said.join(" "),
            keep,
            stop: can_stop.then_some(stop),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOES_ON: &str = "Quality check is running and goes on after you close. Its result will \
                           be here when you open PBMC again.";

    fn asked(closing: Closing) -> Option<(String, Vec<&'static str>)> {
        let q = closing.question()?;
        Some((
            q.detail,
            [Some(q.keep), q.stop].into_iter().flatten().collect(),
        ))
    }

    #[test]
    fn closing_asks_only_about_what_is_lost_or_goes_on() {
        // The Guide's own idle R ends unasked.
        assert_eq!(asked(Closing::default()), None);
        let goes_on = Some(GOES_ON.to_string());
        let close = vec!["Close", "Stop Kernels and Close"];
        assert_eq!(
            asked(Closing {
                runs: goes_on.clone(),
                ..Closing::default()
            }),
            Some((GOES_ON.into(), close.clone()))
        );
        assert_eq!(
            asked(Closing {
                kernels: 1,
                ..Closing::default()
            }),
            Some(("1 kernel is running.".into(), close.clone()))
        );
        // A notebook's beside the step's own; and the Guide's, used by hand.
        let (kernels, own_stays) = (1, false);
        assert_eq!(
            asked(Closing {
                runs: goes_on.clone(),
                kernels,
                ..Closing::default()
            }),
            Some((
                format!("{GOES_ON} 1 other kernel is running."),
                close.clone()
            ))
        );
        assert_eq!(
            asked(Closing {
                runs: goes_on,
                kernels,
                own_stays: !own_stays,
                ..Closing::default()
            }),
            Some((format!("{GOES_ON} 1 kernel is running."), close))
        );
        assert_eq!(
            asked(Closing {
                unsaved: 2,
                ..Closing::default()
            }),
            Some((
                "2 unsaved files will be saved.".into(),
                vec!["Save and Close"]
            ))
        );
        assert_eq!(
            asked(Closing {
                unsaved: 1,
                kernels: 2,
                ..Closing::default()
            }),
            Some((
                "1 unsaved file will be saved. 2 kernels are running.".into(),
                vec!["Save and Close", "Save, Stop Kernels and Close"]
            ))
        );
    }

    /// Every kernel of an explored table's working copy ends with it, so
    /// the question doesn't offer to leave them.
    #[test]
    fn an_explored_tables_working_copy_stops_its_kernels() {
        assert_eq!(
            asked(Closing {
                kernels: 1,
                scratch: true,
                ..Closing::default()
            }),
            Some((
                "1 kernel is running. Closing stops it.".into(),
                vec!["Close"]
            ))
        );
    }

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
