//! Follow changes on the machine that holds the project, through the same
//! daemon on This Mac and on a server.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use nsh_core::prelude::{spawn, untracked};
use sandhill_proto::{Call, FileStat};

use crate::daemon::{Daemon, runtime};
use crate::layout::LeftTab;
use crate::workbench::{Folder, Link, Workbench};

const EVERY: Duration = Duration::from_secs(1);
const FOLDERS_PER_CHECK: usize = 128;
const RECHECK: Duration = Duration::from_secs(30);

/// Lives with the Files pane. One stat request covers a batch of visible
/// folders. Even a burst of thousands of writes only asks for one listing
/// of the folder on that pass, and listing requests never pile up.
pub(crate) fn watch(wb: &Workbench) {
    let wb = wb.clone();
    spawn(async move {
        let mut current: Option<(String, Rc<Daemon>)> = None;
        let mut seen = HashMap::<String, (FileStat, Instant)>::new();
        let mut cursor = 0;
        let rt = runtime();
        loop {
            let _ = rt.spawn(async { tokio::time::sleep(EVERY).await }).await;
            if !untracked(|| wb.layout.showing(LeftTab::Files)) {
                continue;
            }
            let connected = wb
                .daemon()
                .zip(wb.project_path())
                .filter(|_| wb.link.get_untracked() == Link::Ready);
            let Some((daemon, root)) = connected else {
                current = None;
                seen.clear();
                continue;
            };
            if !current
                .as_ref()
                .is_some_and(|(path, link)| *path == root && Rc::ptr_eq(link, &daemon))
            {
                current = Some((root.clone(), Rc::clone(&daemon)));
                seen.clear();
                cursor = 0;
            }
            let dirs = crate::tree::loaded(&wb);
            seen.retain(|rel, _| dirs.binary_search(rel).is_ok());
            if cursor >= dirs.len() {
                cursor = 0;
            }
            let end = (cursor + FOLDERS_PER_CHECK).min(dirs.len());
            let checked = &dirs[cursor..end];
            cursor = end;
            if checked.is_empty() {
                continue;
            }
            let paths: Vec<_> = checked
                .iter()
                .map(|rel| {
                    if rel.is_empty() {
                        root.clone()
                    } else {
                        super::names::join_path(&root, rel)
                    }
                })
                .collect();
            let Ok(stats) = daemon
                .call::<Vec<FileStat>>(Call::StatFiles {
                    paths: paths.clone(),
                    pixels: false,
                })
                .await
            else {
                continue;
            };
            for ((rel, path), stat) in checked.iter().zip(paths).zip(stats) {
                if !wb.is_current_daemon(&daemon) || wb.project_path().as_deref() != Some(&root) {
                    break;
                }
                if stat.path != path {
                    continue;
                }
                let now = Instant::now();
                let listed = wb
                    .folders
                    .with_untracked(|folders| matches!(folders.get(rel), Some(Folder::Ready(_))));
                // Recheck a failed listing or a legacy daemon's lower
                // resolution stamp periodically even if the stat matches.
                let unchanged = seen.get(rel).is_some_and(|(old, at)| {
                    *old == stat
                        && (listed && stat.directory_revision.is_some() || now - *at < RECHECK)
                });
                if !unchanged {
                    // Compare the stamp taken before listing on the next
                    // pass, so a write during the listing can be picked up.
                    wb.load_folder(rel.clone()).await;
                    seen.insert(rel.clone(), (stat, now));
                }
            }
        }
    });
}
