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
use sandhill_proto::{
    AtacAssignment, AtacReadsSheet, Call, ChipSuggestion, ReadsFound, ReadsOrganism, ReadsSample,
    ReadsSelection, ReadsSheet,
};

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
pub const ATAC_LINE: &str = "Open chromatin across samples, from the sequencer’s FASTQ files: nf-core/atacseq finds the peaks on a server, and the steps after it are in R.";
const ATAC_READS: &str = "The FASTQ files your sequencing facility gave you, in one folder on a connected server, where the peaks are found. Sandhill looks in the folder and two folders down, and links to the files without copying them. A sample sheet can name each sample’s group and replicate; without one, they are guessed from the names and you confirm them in the first step.";
const ATAC_SERVER: &str = "nf-core/atacseq runs on an Intel or AMD Linux server with Apptainer, Singularity or Docker: the one that holds the reads. This Mac isn’t offered.";
/// The row for ChIP-seq, CUT&RUN and CUT&Tag (drawing `start-one`, Q973).
pub const CHIP_LINE: &str = "Where a protein or a histone mark sits on the DNA, from the sequencer’s FASTQ files: nf-core finds the peaks on a server, and the steps after it are in R.";
const CHIP_READS: &str = "The FASTQ files your sequencing facility gave you, in one folder on a connected server, where the peaks are found. Sandhill looks in the folder and two folders down, and links to the files without copying them. A sample sheet can name each sample’s group, replicate, antibody and control; without one, they are guessed from the names and you confirm them in the first step.";
const CHIP_SERVER: &str = "nf-core/chipseq runs on an Intel or AMD Linux server with Apptainer, Singularity or Docker: the one that holds the reads. This Mac isn’t offered.";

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
    pub atac_sheet_groups: Vec<AtacAssignment>,
    pub atac_guesses: Vec<AtacAssignment>,
    /// ChIP-seq's guesses from the names or the sheet.
    pub chip: Option<ChipSuggestion>,
    /// Bulk RNA-seq: each sample's experiment, guessed when the folder
    /// holds several (`docs/design/experiment-groups-plan.md`, section 3.1).
    pub experiments: sandhill_proto::ExperimentsGuess,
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
            atac_sheet_groups: Vec::new(),
            atac_guesses: Vec::new(),
            chip: None,
            experiments: Default::default(),
            generation: 0,
        }
    }
}

impl ReadsStart {
    /// The samples to count: an nf-core sheet's, as written, else those
    /// found in the folder; each in its guessed experiment.
    pub fn samples(&self) -> Option<Vec<ReadsSample>> {
        let mut samples = if let Some(Ok(ReadsSheet::NfCore { samples })) = &self.sheet_read {
            samples.clone()
        } else {
            match &self.found {
                Some(Ok(found)) if !found.samples.is_empty() => found.samples.clone(),
                _ => return None,
            }
        };
        for sample in &mut samples {
            sample.experiment = self.experiments.samples.get(&sample.name).cloned();
        }
        Some(samples)
    }

    /// The experiments' line under what was found.
    fn experiments_line(&self) -> Option<String> {
        words::experiments_line(&self.samples()?, self.experiments.from)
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

    fn atac_selection(&self) -> Option<ReadsSelection> {
        let mut selection = self.selection(false)?;
        if self.sheet_read.as_ref().is_some_and(Result::is_ok) {
            selection.sample_sheet.clone_from(&self.sheet);
        }
        Some(selection)
    }

    fn atac_sheet_ready(&self) -> bool {
        self.sheet.is_none() || self.sheet_read.as_ref().is_some_and(Result::is_ok)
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
                self.experiments_line(),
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
                    words::summary(&self.samples().unwrap_or_default(), &found.folder)
                },
                Some(match self.experiments_line() {
                    Some(experiments) => format!("{} {experiments}", words::found_detail(found)),
                    None => words::found_detail(found),
                }),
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
pub(super) fn device_row(
    label: &str,
    id: &str,
    host: &str,
    hosts: Vec<String>,
    choose: impl Fn(String) + Clone + 'static,
) -> View {
    let mut picker = row().gap(px(look::GAP_6)).child(text(label.to_string()));
    if hosts.is_empty() {
        return picker.child(muted("no server connected."));
    }
    if matches!(hosts.as_slice(), [only] if only == host) {
        return picker.child(text(host_label(host)));
    }
    for h in hosts {
        let picked = h == host;
        let choose = choose.clone();
        let id = format!("{id}-{h}");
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
            .on_press(move || choose(h.clone())),
        );
    }
    picker
}

fn connected_servers(w: &Welcome) -> Vec<String> {
    w.hosts()
        .into_iter()
        .filter(|host| host != LOCAL && w.daemon(host).is_some())
        .collect()
}

fn selected_server<'a>(hosts: &'a [String], chosen: &str) -> Option<&'a str> {
    hosts
        .iter()
        .find(|host| host.as_str() == chosen)
        .or(hosts.first())
        .map(String::as_str)
}

fn choose_read_host(w: &Welcome) -> Option<String> {
    let s = setup();
    let current = s.reads.with_untracked(|r| r.host.clone());
    if !untracked(|| s.atac()) {
        return Some(current);
    }
    let hosts = untracked(|| connected_servers(w));
    let host = selected_server(&hosts, &current)?.to_owned();
    choose_host(w, host.clone());
    Some(host)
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
    super::clear_place();
    let _ = w;
}

/// "lab-server isn't connected." with Connect, as GEO's row says it.
pub(super) fn connection(w: &Welcome, host: &str) -> Option<View> {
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
    let atac = s.atac();
    let hosts = if atac {
        connected_servers(w)
    } else {
        w.hosts()
    };
    let mut r = s.reads.get();
    if atac {
        let host = selected_server(&hosts, &r.host).unwrap_or("");
        if host != r.host {
            r = ReadsStart {
                host: host.into(),
                ..ReadsStart::default()
            };
        }
    }
    let connected = w.daemon(&r.host).is_some();
    let found = r.found_lines(s.single_cell()).map(|(ok, first, detail)| {
        let detail = if s.chip() && ok {
            chip_found_detail(&r, detail)
        } else if atac && ok {
            atac_found_detail(&r, detail)
        } else {
            detail
        };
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
    let ready = r.samples().is_some() && !r.looking && (!atac || connected && r.atac_sheet_ready());
    let (folder_w, sheet_w) = (w.clone(), w.clone());
    let (device_w, connect_w, continue_w) = (w.clone(), w.clone(), w.clone());
    let has_sheet = r.sheet.is_some();
    page.child(heading("Your reads"))
        .child(muted(if s.single_cell() {
            "Choose the folder holding read 1 and read 2 for each library. A sample sheet can supply the files or name the conditions."
        } else if s.chip() { CHIP_READS } else if atac { ATAC_READS } else { READS_LINE }))
        .child(device_row(
            if atac { "Find the peaks on:" } else { "Count on:" },
            "analysis-count-on",
            &r.host,
            hosts,
            move |host| choose_host(&device_w, host),
        ))
        .children((atac && !connected).then(|| {
            atac_connection(
                if s.chip() { CHIP_SERVER } else { ATAC_SERVER },
                move || connect_w.ask_server(),
            )
        }))
        .children((!atac).then(|| connection(w, &r.host)).flatten())
        .child(file_line("Reads folder", r.folder.clone()))
        .child(file_line("Sample sheet", r.sheet.clone()))
        .children(found)
        .child(
            row()
                .child(super::back(if s.chip() { Stage::Method } else if atac { Stage::Kind } else if s.single_cell() { Stage::Language } else { Stage::From }))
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
                                r.atac_sheet_groups.clear();
                            });
                            setup().problem.set(None);
                            if !setup().atac() && !setup().single_cell() {
                                let host = setup().reads.with_untracked(|r| r.host.clone());
                                if let Some(daemon) = sheet_w.daemon(&host) {
                                    guess_experiments(&sheet_w, daemon);
                                }
                            }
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
                    move || {
                        if choose_read_host(&continue_w).is_some() { to_place(); }
                    },
                )),
        )
}

fn atac_connection(line: &'static str, connect: impl Fn() + 'static) -> View {
    row()
        .child(widgets::small(line, wp().muted).flex_1().min_w(px(0.0)))
        .child(button(
            "Connect to Server…",
            "analysis-atac-connect",
            Kind::Plain,
            true,
            connect,
        ))
}

/// What the names or the sheet gave for ChIP-seq: the antibodies and the
/// controls, checked in the first step.
fn chip_found_detail(r: &ReadsStart, detail: Option<String>) -> Option<String> {
    let chip = r.chip.as_ref()?;
    let controls = chip
        .assignments
        .iter()
        .filter(|row| row.is_control())
        .count();
    let words = crate::quick::guided::reads::pipeline::words::listed(&chip.antibodies);
    let found = match (chip.antibodies.is_empty(), controls) {
        (true, 0) => return detail,
        (true, n) => format!(
            "{n} {} from the names",
            if n == 1 { "control" } else { "controls" }
        ),
        (false, 0) => format!("Antibodies from the names: {words}"),
        (false, n) => format!(
            "Antibodies from the names: {words}; {n} {}",
            if n == 1 { "control" } else { "controls" }
        ),
    };
    Some(format!(
        "{}{found}, checked in the first step.",
        detail.map_or_else(String::new, |line| format!("{line} "))
    ))
}

fn atac_found_detail(r: &ReadsStart, detail: Option<String>) -> Option<String> {
    if r.sheet.is_some() && r.sheet_read.as_ref().is_some_and(Result::is_ok) {
        return detail;
    }
    let mut groups: Vec<_> = r
        .atac_guesses
        .iter()
        .map(|sample| sample.group.clone())
        .collect();
    groups.sort();
    groups.dedup();
    if groups.is_empty() {
        return detail;
    }
    let names = crate::quick::guided::reads::pipeline::words::listed(&groups);
    Some(format!(
        "{}Groups from the names: {names}, confirmed in the first step.",
        detail.map_or_else(String::new, |line| format!("{line} "))
    ))
}

/// Choose the Folder…: the Mac's own window on this Mac, Sandhill's
/// chooser on a server.
pub fn choose_folder(w: &Welcome) {
    let Some(host) = choose_read_host(w) else {
        return;
    };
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
    let picked_host = host.clone();
    let dialog = super::super::folder_dialog::FolderDialog::new(
        daemon,
        format!("Choose the Reads Folder on {}", host_label(&host)),
        "Choose".into(),
        None,
        Vec::new(),
        Rc::new(move |picked: Option<String>| {
            chosen.folder.set(None);
            if let Some(path) = picked
                && setup().reads.with_untracked(|r| r.host == picked_host)
                && chosen.daemon(&picked_host).is_some()
            {
                take_folder(&chosen, path);
            }
        }),
    );
    w.folder.set(Some(dialog));
}

/// Reads the folder and two folders down on the device that counts.
pub fn take_folder(w: &Welcome, folder: String) {
    let s = setup();
    let Some(host) = choose_read_host(w) else {
        return;
    };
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
    super::clear_place();
    let found = daemon.call::<ReadsFound>(Call::FindReads {
        folder,
        single_cell: s.single_cell(),
    });
    let atac = untracked(|| s.atac());
    let chip = untracked(|| s.chip().then(|| s.method.get()));
    let bulk_rna = !atac && !untracked(|| s.single_cell());
    let sheet = s.reads.with_untracked(|r| r.sheet.clone());
    w.task(async move {
        let found = found.await.map_err(|err| format!("{err:#}"));
        let suggestion = match (chip, &found) {
            (Some(method), Ok(found)) => daemon
                .call::<ChipSuggestion>(Call::SuggestChipReads {
                    samples: found.samples.clone(),
                    sample_sheet: None,
                    method,
                    antibody: None,
                })
                .await
                .ok(),
            _ => None,
        };
        let guesses = if atac
            && chip.is_none()
            && let Ok(found) = &found
        {
            daemon
                .call::<Vec<AtacAssignment>>(Call::SuggestAtacGroups {
                    samples: found.samples.clone(),
                    sample_sheet: None,
                })
                .await
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let experiments = match &found {
            Ok(found) if bulk_rna => daemon
                .call::<sandhill_proto::ExperimentsGuess>(Call::SuggestExperiments {
                    samples: found.samples.clone(),
                    sample_sheet: sheet,
                })
                .await
                .unwrap_or_default(),
            _ => Default::default(),
        };
        setup().reads.update(|r| {
            if r.generation == generation {
                r.looking = false;
                r.found = Some(found);
                r.atac_guesses = guesses;
                r.chip = suggestion;
                r.experiments = experiments;
            }
        });
    });
}

/// Bulk RNA-seq's experiments guessed again once a sheet is read: its
/// Experiment, Project or Sample_Project column can name them.
fn guess_experiments(w: &Welcome, daemon: Rc<crate::daemon::Daemon>) {
    let (samples, sheet, generation) = setup().reads.with_untracked(|r| {
        (
            r.samples().map(|samples| {
                samples
                    .into_iter()
                    .map(|sample| ReadsSample {
                        experiment: None,
                        ..sample
                    })
                    .collect::<Vec<_>>()
            }),
            r.sheet.clone(),
            r.generation,
        )
    });
    let Some(samples) = samples else {
        return;
    };
    let guess = daemon.call::<sandhill_proto::ExperimentsGuess>(Call::SuggestExperiments {
        samples,
        sample_sheet: sheet.clone(),
    });
    w.task(async move {
        let guess = guess.await.unwrap_or_default();
        setup().reads.update(|r| {
            if r.generation == generation && r.sheet == sheet {
                r.experiments = guess;
            }
        });
    });
}

/// Choose a Sample Sheet…: a table on the device that counts.
pub fn choose_sheet(w: &Welcome) {
    let Some(host) = choose_read_host(w) else {
        return;
    };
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
    let picked_host = host.clone();
    let start = setup().reads.with_untracked(|r| r.folder.clone());
    let dialog = super::super::folder_dialog::FolderDialog::new(
        daemon,
        format!("Choose a Sample Sheet on {}", host_label(&host)),
        "Choose".into(),
        start,
        Vec::new(),
        Rc::new(move |picked: Option<String>| {
            chosen.folder.set(None);
            if let Some(path) = picked
                && setup().reads.with_untracked(|r| r.host == picked_host)
                && chosen.daemon(&picked_host).is_some()
            {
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
    let Some(host) = choose_read_host(w) else {
        return;
    };
    let Some(daemon) = w.daemon(&host) else {
        return;
    };
    s.reads.update(|r| {
        r.sheet = Some(path.clone());
        r.sheet_read = None;
        r.atac_sheet_groups.clear();
    });
    s.problem.set(None);
    let single_cell = untracked(|| s.single_cell());
    let atac = untracked(|| s.atac());
    let sheet_w = w.clone();
    w.task(async move {
        let read = if atac {
            daemon
                .call::<AtacReadsSheet>(Call::ReadAtacSheet { path: path.clone() })
                .await
        } else {
            daemon
                .call::<ReadsSheet>(Call::ReadReadsSheet {
                    path: path.clone(),
                    single_cell,
                })
                .await
                .map(|sheet| AtacReadsSheet {
                    sheet,
                    assignments: Vec::new(),
                })
        }
        .map_err(|err| format!("{err:#}"));
        if !setup()
            .reads
            .with_untracked(|r| r.host == host && r.sheet.as_deref() == Some(&path))
        {
            return;
        }
        let failed = read.as_ref().err().cloned();
        setup().reads.update(|r| {
            r.sheet_read = Some(read.map(|read| {
                r.atac_sheet_groups = read.assignments;
                read.sheet
            }));
        });
        if let Some(err) = failed {
            setup().problem.set(Some(err));
        } else if !atac && !single_cell {
            guess_experiments(&sheet_w, daemon);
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
    super::choose_parent_on(w, setup().reads.with_untracked(|r| r.host.clone()));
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
    let atac = untracked(|| s.atac());
    let chip = untracked(|| s.chip().then(|| s.method.get()));
    let reads = s.reads.get_untracked();
    let selection = if atac {
        reads.atac_selection()
    } else {
        reads.selection(s.single_cell())
    };
    let Some(selection) = selection else {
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
    let language = s.single_cell().then(|| s.language_made());
    let w2 = w.clone();
    w.task(async move {
        let created = async {
            let call = if let Some(method) = chip {
                // ChIP-seq: the guesses or the sheet's rows, the samples of
                // other antibodies, unused controls and reads too short for
                // BWA unticked; always confirmed in Your reads unless an
                // nf-core sheet names everything.
                let needs_confirmation =
                    !matches!(reads.sheet_read, Some(Ok(ReadsSheet::NfCore { .. })));
                let suggestion = daemon
                    .call::<ChipSuggestion>(Call::SuggestChipReads {
                        samples: selection.samples.clone(),
                        sample_sheet: selection.sample_sheet.clone(),
                        method,
                        antibody: None,
                    })
                    .await?;
                let mut selection = selection;
                for sample in &mut selection.samples {
                    if suggestion
                        .unticked
                        .iter()
                        .any(|(name, _)| *name == sample.name)
                    {
                        sample.included = false;
                    }
                }
                let assignments = suggestion
                    .assignments
                    .iter()
                    .filter(|row| {
                        selection
                            .samples
                            .iter()
                            .any(|s| s.included && s.name == row.sample)
                    })
                    .cloned()
                    .collect();
                Call::CreateAtacReads {
                    parent,
                    name,
                    selection,
                    assignments,
                    needs_confirmation,
                    chip: Some(suggestion.choice),
                }
            } else if atac {
                let needs_confirmation =
                    !matches!(reads.sheet_read, Some(Ok(ReadsSheet::NfCore { .. })));
                let assignments = if needs_confirmation {
                    daemon
                        .call::<Vec<AtacAssignment>>(Call::SuggestAtacGroups {
                            samples: selection.samples.clone(),
                            sample_sheet: selection.sample_sheet.clone(),
                        })
                        .await?
                } else {
                    reads.atac_sheet_groups
                };
                Call::CreateAtacReads {
                    parent,
                    name,
                    selection,
                    assignments,
                    needs_confirmation,
                    chip: None,
                }
            } else {
                Call::CreateReads {
                    parent,
                    name,
                    selection,
                    language,
                }
            };
            daemon.call::<String>(call).await
        }
        .await;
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
    let host = setup().reads.with(|r| r.host.clone());
    let named = host != LOCAL;
    let (parent_w, create_w) = (w.clone(), w.clone());
    super::name_and_place(
        w,
        page,
        "Treated vs control",
        Some((host, named)),
        Stage::Reads,
        move || choose_parent(&parent_w),
        move || create(&create_w),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[component]
    fn AtacServers() -> impl IntoElement {
        view()
            .child(
                view()
                    .test_id("no-server")
                    .child(device_row(
                        "Find the peaks on:",
                        "analysis-count-on",
                        "",
                        vec![],
                        |_| {},
                    ))
                    .child(atac_connection(ATAC_SERVER, || {})),
            )
            .child(view().test_id("one-server").child(device_row(
                "Find the peaks on:",
                "analysis-count-on",
                "lab-server",
                vec!["lab-server".into()],
                |_| {},
            )))
            .child(view().test_id("two-servers").child(device_row(
                "Find the peaks on:",
                "analysis-count-on",
                "lab-server",
                vec!["lab-server".into(), "lab-2".into()],
                |_| {},
            )))
    }

    #[test]
    fn the_atac_picker_shows_the_connection_message_or_connected_servers() {
        let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<AtacServers>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(900.), px(500.));
        let mut app = nsh_testing::Headless::start(config).unwrap();
        app.wait_for_within(
            "id:no-server >> id:analysis-atac-connect",
            std::time::Duration::from_secs(5),
        )
        .unwrap();
        for selector in [
            "id:no-server >> text:no server connected.",
            "id:no-server >> text:/Intel or AMD Linux server/",
            "id:one-server >> text:lab-server",
            "id:two-servers >> id:analysis-count-on-lab-2",
        ] {
            assert!(app.screen().matches(selector).unwrap(), "{selector}");
        }
        assert!(!app.screen().matches("id:analysis-count-on-local").unwrap());
        assert!(selected_server(&[], LOCAL).is_none());
        assert_eq!(
            selected_server(&["lab-server".into()], LOCAL),
            Some("lab-server")
        );
    }

    #[component]
    fn AtacPlace() -> impl IntoElement {
        let s = setup();
        s.choose_kind(sandhill_proto::GuidedKind::BulkAtacseq);
        s.reads.set(ReadsStart {
            host: "lab-server".into(),
            folder: Some("/data/encode-atac".into()),
            sheet: Some("/data/encode-atac/encode-atac.csv".into()),
            sheet_read: Some(Ok(ReadsSheet::NfCore { samples: vec![] })),
            ..ReadsStart::default()
        });
        to_place();
        let r = s.reads.get_untracked();
        view().child(text(format!(
            "{:?} on {}, in {}",
            s.stage.get_untracked(),
            r.host,
            s.parent.get_untracked().unwrap()
        )))
    }

    #[test]
    fn the_atac_analysis_is_named_and_placed_on_the_reads_server() {
        let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<AtacPlace>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(900.), px(500.));
        let mut app = nsh_testing::Headless::start(config).unwrap();
        app.wait_for_within(
            "text:Place on lab-server, in /data",
            std::time::Duration::from_secs(5),
        )
        .unwrap();
    }
}
