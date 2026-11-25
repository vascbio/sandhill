//! The archive checklist (`app/src/view/quick_archive.rs`), the same in
//! Welcome's Explore a Table and an open session: which tables of a ZIP or
//! TAR to copy, or to combine into one counts table. `view::archive` draws
//! it.

use std::rc::Rc;

use sandhill_proto::{Call, QuickArchiveMember, QuickArchiveSelection};

use crate::daemon::Daemon;

pub const TABLE_TYPES: &str = "Sandhill explores CSV, TSV, text and Excel tables, including gzipped tables and tables in ZIP or TAR archives.";

#[derive(Clone)]
pub struct Archive {
    pub path: String,
    pub members: Vec<QuickArchiveMember>,
    pub checked: Vec<bool>,
}

#[derive(Clone)]
pub struct ArchivePicker {
    pub tables: Vec<String>,
    pub sample_sheet: bool,
    pub archives: Vec<Archive>,
}

impl ArchivePicker {
    pub async fn read(
        daemon: Rc<Daemon>,
        tables: Vec<String>,
        paths: Vec<String>,
        sample_sheet: bool,
    ) -> anyhow::Result<Self> {
        let mut archives = Vec::with_capacity(paths.len());
        let mut total = 0;
        for path in paths {
            let members = daemon
                .call::<Vec<QuickArchiveMember>>(Call::QuickListArchive { path: path.clone() })
                .await?;
            total += members.len();
            archives.push(Archive {
                path,
                members,
                checked: Vec::new(),
            });
        }
        if total == 0 && tables.is_empty() {
            anyhow::bail!("The archive has no tables Sandhill can open.");
        }
        let check = total <= if sample_sheet { 1 } else { 12 };
        for archive in &mut archives {
            archive.checked.resize(archive.members.len(), check);
        }
        Ok(Self {
            tables,
            sample_sheet,
            archives,
        })
    }

    pub fn into_selection(self) -> (Vec<String>, Vec<QuickArchiveSelection>, bool) {
        let archives = self
            .archives
            .into_iter()
            .filter_map(|archive| {
                let members: Vec<_> = archive
                    .members
                    .into_iter()
                    .zip(archive.checked)
                    .filter_map(|(m, on)| on.then_some(m))
                    .collect();
                (!members.is_empty()).then_some(QuickArchiveSelection {
                    path: archive.path,
                    members,
                })
            })
            .collect();
        (self.tables, archives, self.sample_sheet)
    }

    pub fn stats(&self) -> (usize, usize, bool) {
        let mut total = 0;
        let mut selected = 0;
        let mut all_counts = true;
        for archive in &self.archives {
            total += archive.members.len();
            for (m, on) in archive.members.iter().zip(&archive.checked) {
                if *on {
                    selected += 1;
                    all_counts &= m.sample_counts;
                }
            }
        }
        (total, selected, all_counts)
    }

    /// Ticks or unticks one member; a sample sheet is one table, so ticking
    /// one unticks the rest.
    pub fn tick(&mut self, archive: usize, member: usize, on: bool) {
        if self.sample_sheet && on {
            for archive in &mut self.archives {
                archive.checked.fill(false);
            }
        }
        if let Some(slot) = self
            .archives
            .get_mut(archive)
            .and_then(|a| a.checked.get_mut(member))
        {
            *slot = on;
        }
    }

    /// Select All, or Clear Selection when all are ticked.
    pub fn tick_all(&mut self, on: bool) {
        for archive in &mut self.archives {
            archive.checked.fill(on);
        }
    }
}
