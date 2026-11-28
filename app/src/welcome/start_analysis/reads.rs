//! Start an Analysis from FASTQ files (Juanjose, 2026-11-27;
//! `docs/design/fastq-bulk-plan.md`; drawn as `st-from` to `st-place` in
//! `docs/design/ui/fastq-bulk/screens-page.html`): "What do you start
//! from?", then Your reads with "Count on:" (built like GEO's "Download
//! on:"), the reads folder and an optional sample sheet, then Name and
//! place on the device that counts. The background program on that device
//! finds the reads (`find_reads`), reads the sheet (`read_reads_sheet`)
//! and makes the analysis (`create_reads`).

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_link::LOCAL;
use sandhill_proto::{Call, ReadsFound, ReadsOrganism, ReadsSample, ReadsSelection, ReadsSheet};

use super::super::widgets::{self, Kind, wp};
use super::super::{Welcome, host_label, parent_of};
use super::{Stage, button, choice, file_line, heading, muted, row, setup};
use crate::look;
use crate::quick::guided::reads::words;

pub const BULK_LINE: &str =
    "Gene expression across samples, from a count table or from the sequencer’s FASTQ files.";
pub const TABLE_LINE: &str = "One column of counts per sample, from your core facility or a pipeline: CSV, TSV, text or Excel.";
pub const FASTQ_LINE: &str = "A folder of .fastq.gz files on this Mac or a connected server. Sandhill counts them first, with Salmon: a few hours, asked before anything installs or downloads.";
pub const READS_LINE: &str = "The FASTQ files your sequencing facility gave you, in one folder on this Mac or a connected server; they are counted where they are. Sandhill looks in the folder and two folders down, and links to the files without copying them. A sample sheet says which group each sample is in; without one, you name the groups later.";

/// Your reads, as chosen in Start an Analysis.
#[derive(Clone, Debug, PartialEq)]
pub struct ReadsStart {
    /// The device that counts: where the reads are.
    pub host: String,
    pub folder: Option<String>,
    /// The folder is being read.
    pub looking: bool,
    pub found: Option<Result<ReadsFound, String>>,
    /// The sample sheet's path on that device.
    pub sheet: Option<String>,
    pub sheet_read: Option<Result<ReadsSheet, String>>,
    /// Answers for an earlier folder or device are dropped.
    pub generation: u64,
}

impl Default for ReadsStart {
    fn default() -> Self {
        ReadsStart {
            host: LOCAL.to_string(),
            folder: None,
            looking: false,
            found: None,
            sheet: None,
            sheet_read: None,
            generation: 0,
        }
    }
}

impl ReadsStart {
    /// The samples to count: an nf-core sheet's, as written, else those
    /// found in the folder.
    pub fn samples(&self) -> Option<Vec<ReadsSample>> {
        if let Some(Ok(ReadsSheet::NfCore { samples })) = &self.sheet_read {
            return Some(samples.clone());
        }
        match &self.found {
            Some(Ok(found)) if !found.samples.is_empty() => Some(found.samples.clone()),
            _ => None,
        }
    }

    /// What Create sends: human at first (Your reads can change it).
    pub fn selection(&self, single_cell: bool) -> Option<ReadsSelection> {
        let conditions = matches!(self.sheet_read, Some(Ok(ReadsSheet::Conditions { .. })));
        Some(ReadsSelection {
            organism: ReadsOrganism::Human,
            reference: None,
            samples: self.samples()?,
            sample_sheet: self.sheet.clone().filter(|_| {
                conditions || single_cell && self.sheet_read.as_ref().is_some_and(Result::is_ok)
            }),
        })
    }

    /// One line on what was found, and the line under it.
    pub fn found_lines(&self, single_cell: bool) -> Option<(bool, String, Option<String>)> {
        if let (Some(Ok(ReadsSheet::NfCore { samples })), Some(sheet)) =
            (&self.sheet_read, &self.sheet)
        {
            return Some((
                true,
                if single_cell {
                    words::cell_summary(samples, words::file_name(sheet))
                } else {
                    words::sheet_summary(samples, sheet)
                },
                None,
            ));
        }
        let folder = self.folder.as_deref()?;
        if self.looking {
            return Some((
                false,
                if single_cell {
                    format!(
                        "Looking for paired FASTQ files in {folder} and up to four folders down…"
                    )
                } else {
                    words::looking(folder)
                },
                None,
            ));
        }
        match self.found.as_ref()? {
            Ok(found) if found.samples.is_empty() => Some((
                false,
                if single_cell {
                    format!(
                        "No complete read pairs found in {folder}. Each library needs read 1 and read 2."
                    )
                } else {
                    words::nothing_found(folder)
                },
                None,
            )),
            Ok(found) => Some((
                true,
                if single_cell {
                    words::cell_summary(&found.samples, &found.folder)
                } else {
                    words::summary(&found.samples, &found.folder)
                },
                Some(words::found_detail(found)),
            )),
            Err(err) => Some((false, err.clone(), None)),
        }
    }
}

/// Bulk RNA-seq picked: "What do you start from?".
pub fn from_page(page: View) -> View {
    let single_cell = setup().single_cell();
    page.child(heading("What do you start from?"))
        .child(choice(
            "analysis-from-table",
            if single_cell {
                "Cell Ranger output (one folder per sample)"
            } else {
                "A count table"
            },
            if single_cell {
                "Choose a filtered gene expression matrix for each sample."
            } else {
                TABLE_LINE
            },
            move || choose_from(false),
        ))
        .child(choice(
            "analysis-from-fastq",
            "FASTQ files (reads from the sequencer)",
            if single_cell {
                "Choose the paired reads from a 10x Chromium 3′ or 5′ gene expression library."
            } else {
                FASTQ_LINE
            },
            move || choose_from(true),
        ))
        .child(row().child(super::back(Stage::Kind)))
}

/// A count table, or FASTQ files.
pub fn choose_from(fastq: bool) {
    let s = setup();
    batch(|| {
        if s.from_fastq.get_untracked() != fastq {
            s.parent.set(None);
            s.name.set(String::new());
        }
        s.from_fastq.set(fastq);
        s.problem.set(None);
        s.stage.set(if s.single_cell() {
            Stage::Language
        } else if fastq {
            Stage::Reads
        } else {
            Stage::Files
        });
    });
}

/// "Count on:", built like GEO's "Download on:": This Mac first, then the
/// servers; plain words when there is only this Mac.
fn device_row(w: &Welcome, host: &str) -> View {
    let hosts = w.hosts();
    let mut picker = row().gap(px(look::GAP_6)).child(text("Count on:"));
    if matches!(hosts.as_slice(), [only] if only == host) {
        return picker.child(text(host_label(host)));
    }
    for h in hosts {
        let picked = h == host;
        let w = w.clone();
        let id = format!("analysis-count-on-{h}");
        picker = picker.child(
            widgets::enabled(
                widgets::button(
                    &host_label(&h),
                    None,
                    if picked { Kind::Primary } else { Kind::Plain },
                    widgets::Size::Row,
                )
                .test_id(&id),
                true,
            )
            .on_press(move || choose_host(&w, h.clone())),
        );
    }
    picker
}

/// Another device counts: the folder and sheet are chosen again there.
pub fn choose_host(w: &Welcome, host: String) {
    let s = setup();
    if s.reads.with_untracked(|r| r.host == host) {
        return;
    }
    s.reads.update(|r| {
        *r = ReadsStart {
            host,
            generation: r.generation + 1,
            ..ReadsStart::default()
        }
    });
    batch(|| {
        s.parent.set(None);
        s.name.set(String::new());
        s.problem.set(None);
    });
    let _ = w;
}

/// "lab-server isn't connected." with Connect, as GEO's row says it.
fn connection(w: &Welcome, host: &str) -> Option<View> {
    if w.daemon(host).is_some() {
        return None;
    }
    let p = wp();
    let line = row().child(widgets::small(
        format!("{} isn't connected.", host_label(host)),
        p.muted,
    ));
    Some(if host == LOCAL {
        line
    } else {
        line.child(super::super::devices::connection_button(w, host, "Connect"))
    })
}

/// Your reads: where the reads are, the folder, the sheet and what was
/// found.
pub fn reads_page(w: &Welcome, page: View) -> View {
    let p = wp();
    let s = setup();
    // Drawn again as devices connect or go.
    w.machines.with(|_| ());
    let r = s.reads.get();
    let connected = w.daemon(&r.host).is_some();
    let found = r.found_lines(s.single_cell()).map(|(ok, first, detail)| {
        let first: View = if ok {
            view().child(
                text(first)
                    .font_weight(FontWeight::MEDIUM)
                    .test_id("analysis-reads-found"),
            )
        } else if r.looking {
            view().child(muted(&first).test_id("analysis-reads-found"))
        } else {
            view().child(
                text(first)
                    .text_color(p.err)
                    .test_id("analysis-reads-found"),
            )
        };
        view()
            .gap(px(look::GAP_2))
            .child(first)
            .children(detail.map(|d| widgets::small(d, p.muted)))
    });
    let ready = r.samples().is_some() && !r.looking;
    let (folder_w, sheet_w) = (w.clone(), w.clone());
    let has_sheet = r.sheet.is_some();
    page.child(heading("Your reads"))
        .child(muted(if s.single_cell() {
            "Choose the folder holding read 1 and read 2 for each library. A sample sheet can supply the files or name the conditions."
        } else { READS_LINE }))
        .child(device_row(w, &r.host))
        .children(connection(w, &r.host))
        .child(file_line("Reads folder", r.folder.clone()))
        .child(file_line("Sample sheet", r.sheet.clone()))
        .children(found)
        .child(
            row()
                .child(super::back(if s.single_cell() { Stage::Language } else { Stage::From }))
                .child(button(
                    "Choose the Folder…",
                    "analysis-choose-reads",
                    Kind::Plain,
                    connected && !r.looking,
                    move || choose_folder(&folder_w),
                ))
                .child(button(
                    if has_sheet {
                        "Remove the Sample Sheet"
                    } else {
                        "Choose a Sample Sheet…"
                    },
                    "analysis-choose-reads-sheet",
                    Kind::Plain,
                    connected || has_sheet,
                    move || {
                        if setup().reads.with_untracked(|r| r.sheet.is_some()) {
                            setup().reads.update(|r| {
                                r.sheet = None;
                                r.sheet_read = None;
                            });
                        } else {
                            choose_sheet(&sheet_w);
                        }
                    },
                ))
                .child(button(
                    "Continue",
                    "analysis-reads-continue",
                    Kind::Primary,
                    ready,
                    to_place,
                )),
        )
}

/// Choose the Folder…: the Mac's own window on this Mac, Sandhill's
/// chooser on a server.
pub fn choose_folder(w: &Welcome) {
    let host = setup().reads.with_untracked(|r| r.host.clone());
    if host == LOCAL {
        let picked = crate::checks::pick_paths(
            nsh_core::file_dialog::OpenDialog::folders().button_label("Choose"),
        );
        let w2 = w.clone();
        w.task(async move {
            if let Ok(Some(paths)) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                take_folder(&w2, path.to_string_lossy().into_owned());
            }
        });
        return;
    }
    let Some(daemon) = w.daemon(&host) else {
        return;
    };
    let chosen = w.clone();
    let dialog = super::super::folder_dialog::FolderDialog::new(
        daemon,
        format!("Choose the Reads Folder on {}", host_label(&host)),
        "Choose".into(),
        None,
        Vec::new(),
        Rc::new(move |picked: Option<String>| {
            chosen.folder.set(None);
            if let Some(path) = picked {
                take_folder(&chosen, path);
            }
        }),
    );
    w.folder.set(Some(dialog));
}

/// Reads the folder and two folders down on the device that counts.
pub fn take_folder(w: &Welcome, folder: String) {
    let s = setup();
    let host = s.reads.with_untracked(|r| r.host.clone());
    let Some(daemon) = w.daemon(&host) else {
        return;
    };
    let mut generation = 0;
    s.reads.update(|r| {
        r.generation += 1;
        generation = r.generation;
        r.folder = Some(folder.clone());
        r.looking = true;
        r.found = None;
    });
    batch(|| {
        s.parent.set(None);
        s.name.set(String::new());
        s.problem.set(None);
    });
    let found = daemon.call::<ReadsFound>(Call::FindReads {
        folder,
        single_cell: s.single_cell(),
    });
    w.task(async move {
        let found = found.await.map_err(|err| format!("{err:#}"));
        setup().reads.update(|r| {
            if r.generation == generation {
                r.looking = false;
                r.found = Some(found);
            }
        });
    });
}

/// Choose a Sample Sheet…: a table on the device that counts.
pub fn choose_sheet(w: &Welcome) {
    let host = setup().reads.with_untracked(|r| r.host.clone());
    if host == LOCAL {
        let picked = crate::checks::pick_paths(
            nsh_core::file_dialog::OpenDialog::files().button_label("Choose"),
        );
        let w2 = w.clone();
        w.task(async move {
            if let Ok(Some(paths)) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                take_sheet(&w2, path.to_string_lossy().into_owned());
            }
        });
        return;
    }
    let Some(daemon) = w.daemon(&host) else {
        return;
    };
    let chosen = w.clone();
    let start = setup().reads.with_untracked(|r| r.folder.clone());
    let dialog = super::super::folder_dialog::FolderDialog::new(
        daemon,
        format!("Choose a Sample Sheet on {}", host_label(&host)),
        "Choose".into(),
        start,
        Vec::new(),
        Rc::new(move |picked: Option<String>| {
            chosen.folder.set(None);
            if let Some(path) = picked {
                take_sheet(&chosen, path);
            }
        }),
    )
    .files(super::is_table, false);
    w.folder.set(Some(dialog));
}

/// The sheet is read where it is: a conditions sheet goes on to Your
/// samples; an nf-core sheet's samples are used as written.
pub fn take_sheet(w: &Welcome, path: String) {
    let s = setup();
    if !super::is_table(&path) {
        s.problem.set(Some(
            "Choose a table: CSV, TSV, text or Excel, gzipped or not.".into(),
        ));
        return;
    }
    let host = s.reads.with_untracked(|r| r.host.clone());
    let Some(daemon) = w.daemon(&host) else {
        return;
    };
    let mut generation = 0;
    s.reads.update(|r| {
        generation = r.generation;
        r.sheet = Some(path.clone());
        r.sheet_read = None;
    });
    s.problem.set(None);
    let read = daemon.call::<ReadsSheet>(Call::ReadReadsSheet {
        path,
        single_cell: s.single_cell(),
    });
    w.task(async move {
        let read = read.await.map_err(|err| format!("{err:#}"));
        let failed = read.as_ref().err().cloned();
        setup().reads.update(|r| {
            if r.generation == generation {
                r.sheet_read = Some(read);
            }
        });
        if let Some(err) = failed {
            setup().problem.set(Some(err));
        }
    });
}

/// Continue: Name and place, beside the reads folder.
pub fn to_place() {
    let s = setup();
    let r = s.reads.get_untracked();
    if r.samples().is_none() {
        return;
    }
    let base = r
        .folder
        .clone()
        .or_else(|| r.sheet.as_deref().map(parent_of))
        .unwrap_or_default();
    let stem = words::file_name(&base).to_string();
    batch(|| {
        if s.name.get_untracked().trim().is_empty() {
            s.name.set(format!("{stem} analysis"));
        }
        if s.parent.get_untracked().is_none() && !base.is_empty() {
            s.parent.set(Some(parent_of(&base)));
        }
        s.stage.set(Stage::Place);
        s.problem.set(None);
    });
}

/// Change…: the folder the analysis goes in, on the device that counts.
pub fn choose_parent(w: &Welcome) {
    let s = setup();
    let host = s.reads.with_untracked(|r| r.host.clone());
    if host == LOCAL {
        let picked = crate::checks::pick_paths(
            nsh_core::file_dialog::OpenDialog::folders().button_label("Put It Here"),
        );
        w.task(async move {
            if let Ok(Some(paths)) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                setup()
                    .parent
                    .set(Some(path.to_string_lossy().into_owned()));
            }
        });
        return;
    }
    let Some(daemon) = w.daemon(&host) else {
        return;
    };
    let chosen = w.clone();
    let dialog = super::super::folder_dialog::FolderDialog::new(
        daemon,
        format!("Put It Here on {}", host_label(&host)),
        "Choose".into(),
        s.parent.get_untracked(),
        Vec::new(),
        Rc::new(move |picked: Option<String>| {
            chosen.folder.set(None);
            if let Some(path) = picked {
                setup().parent.set(Some(path));
            }
        }),
    );
    w.folder.set(Some(dialog));
}

/// Create: the analysis folder on the device that counts, opened there.
pub fn create(w: &Welcome) {
    let s = setup();
    let host = s.reads.with_untracked(|r| r.host.clone());
    let Some(daemon) = w.daemon(&host) else {
        s.problem.set(Some(format!(
            "{} isn't connected. Connect, then try again.",
            host_label(&host)
        )));
        return;
    };
    let Some(selection) = s.reads.with_untracked(|r| r.selection(s.single_cell())) else {
        return;
    };
    let Some(parent) = s.parent.get_untracked() else {
        return;
    };
    let name = s.name.get_untracked().trim().to_string();
    if name.is_empty() {
        s.problem.set(Some(
            "Give the analysis a name: it is the folder's too.".into(),
        ));
        return;
    }
    if s.creating.get_untracked() {
        return;
    }
    s.creating.set(true);
    s.problem.set(None);
    let created = daemon.call::<String>(Call::CreateReads {
        parent,
        name,
        selection,
        language: s.single_cell().then(|| s.language_made()),
    });
    let w2 = w.clone();
    w.task(async move {
        let created = created.await;
        setup().creating.set(false);
        match created {
            Ok(folder) => {
                setup().clear();
                w2.open_projects_at(host, vec![folder]);
            }
            Err(err) => setup().problem.set(Some(format!("{err:#}"))),
        }
    });
}

/// Name and place for an analysis from reads: today's page, on the
/// device that counts.
pub fn place_page(w: &Welcome, page: View) -> View {
    let s = setup();
    let creating = s.creating.get();
    let has_parent = s.parent.with(Option::is_some);
    let host = s.reads.with(|r| r.host.clone());
    let connected = w.daemon(&host).is_some();
    let (parent_w, create_w) = (w.clone(), w.clone());
    page.child(heading("Name and place"))
        .child(muted(
            "Sandhill makes a folder for the analysis, with links to your files in data/ (your files stay where they are and aren't copied), the results in results/ and the report.",
        ))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(text("Name").w(px(110.0)).flex_shrink_0())
                .child(
                    widgets::field(s.name, "Treated vs control")
                        .flex_1()
                        .test_id("analysis-name"),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(file_line("Goes in", s.parent.get()).flex_1())
                .child(button(
                    "Change…",
                    "analysis-change-parent",
                    Kind::Plain,
                    connected,
                    move || choose_parent(&parent_w),
                )),
        )
        .children((host != LOCAL).then(|| text(format!("Device: {}", host_label(&host)))))
        .child(
            row().child(super::back(Stage::Reads)).child(button(
                if creating { "Creating…" } else { "Create" },
                "analysis-create",
                Kind::Primary,
                !creating && has_parent && connected,
                move || create(&create_w),
            )),
        )
}
